//! Tag and property reading with lofty (SCAN-002, SCAN-003).
//!
//! Every tag value is kept. Items lofty knows are stored under their Vorbis-comment
//! name (the names Picard uses, e.g. `MUSICBRAINZ_ALBUMID`), so tags from FLAC, MP3,
//! MP4 and APE files look the same. Items lofty cannot map (custom TXXX frames, MP4
//! freeform atoms, unknown Vorbis keys, ID3 TIPL/TMCL) are read through the concrete
//! file types and stored under their own names.

use std::fs::File;
use std::io::BufReader;
use std::path::Path;

use auxiox_core::tags::{RawTags, TagView, key};
use auxiox_db::files::FileRecord;
use lofty::config::{ParseOptions, ParsingMode};
use lofty::file::{AudioFile, FileType, TaggedFileExt};
use lofty::id3::v2::{Frame, Id3v2Tag};
use lofty::picture::PictureType;
use lofty::probe::Probe;
use lofty::tag::{ItemKey, ItemValue, TagType};
use xxhash_rust::xxh3::xxh3_128;

use crate::gapless;
use crate::payload;

/// Audio file extensions the scanner picks up (SCAN-001).
pub const AUDIO_EXTENSIONS: &[&str] = &[
    "flac", "m4a", "m4b", "mp4", "alac", "mp3", "ogg", "oga", "opus", "wav", "wave", "aif", "aiff", "aifc", "wv",
    "ape", "dsf", "dff", "mpc", "aac",
];

pub fn is_audio_path(path: &Path) -> bool {
    path.extension()
        .and_then(|e| e.to_str())
        .is_some_and(|e| AUDIO_EXTENSIONS.iter().any(|x| x.eq_ignore_ascii_case(e)))
}

#[derive(Debug, thiserror::Error)]
pub enum ReadError {
    #[error("io: {0}")]
    Io(#[from] std::io::Error),
    #[error("tags: {0}")]
    Tags(#[from] lofty::error::FileParseError),
}

/// Reads one file. `size`/`mtime_ns` come from the directory walk.
pub fn read_file(path: &Path, root: &Path, size: u64, mtime_ns: i64) -> Result<FileRecord, ReadError> {
    let ext = path.extension().and_then(|e| e.to_str()).unwrap_or("").to_ascii_lowercase();
    let fp = payload::fingerprint_path(path)?;

    let opts = ParseOptions::new().parsing_mode(ParsingMode::Relaxed).read_cover_art(true);
    let tagged = Probe::open(path)?.options(opts).guess_file_type()?.read()?;
    let file_type = tagged.file_type();
    let props = tagged.properties();

    // Canonical items from every tag, primary tag first; later tags only fill gaps
    // (an ID3v1 tag must not add truncated duplicates of ID3v2 values).
    let mut tags = RawTags::new();
    let mut ordered: Vec<&lofty::tag::Tag> = Vec::new();
    if let Some(p) = tagged.primary_tag() {
        ordered.push(p);
    }
    for t in tagged.tags() {
        if t.tag_type() != tagged.primary_tag_type() {
            ordered.push(t);
        }
    }
    let mut picture: Option<(String, String)> = None;
    for (i, tag) in ordered.iter().enumerate() {
        let mut from_this: RawTags = RawTags::new();
        for item in tag.items() {
            let Some(name) = canonical_name(item.key(), tag.tag_type()) else { continue };
            let value = match item.value() {
                ItemValue::Text(s) | ItemValue::Locator(s) => s.as_str(),
                ItemValue::Binary(_) => continue,
            };
            let entry = from_this.entry(name).or_default();
            // ID3v2.4 and some writers pack multiple values into one field with NULs.
            entry.extend(value.split('\0').filter(|v| !v.is_empty()).map(str::to_string));
        }
        for (k, v) in from_this {
            if i == 0 || !tags.contains_key(&k) {
                tags.insert(k, v);
            }
        }
        if picture.is_none() {
            let pic = tag.get_picture_type(PictureType::CoverFront).or_else(|| tag.pictures().first());
            if let Some(p) = pic {
                let mime = p.mime_type().map(|m| m.as_str().to_string()).unwrap_or_else(|| "image/jpeg".into());
                picture = Some((format!("{:032x}", xxh3_128(p.data())), mime));
            }
        }
    }
    add_unmapped_items(path, file_type, &mut tags);
    normalise(&mut tags);

    let view = TagView(&tags);
    let (track_number, _) = view.track();
    let (disc_number, _) = view.disc();
    let gap = gapless::read(path, &ext, &tags);

    let is_dsd = matches!(file_type, FileType::Dsf | FileType::Dff);
    let sample_rate = props.sample_rate().map(i64::from);
    let (codec, is_lossless) = codec_of(path, file_type);
    let bit_depth = if is_dsd { Some(1) } else { props.bit_depth().map(i64::from) };
    let parent = path.parent().unwrap_or(root);

    let rg = |k: &str| view.get(k).and_then(parse_gain);
    let (tag_bpm, tag_key) = crate::analysis::tagged_tempo_key(&tags);
    Ok(FileRecord {
        path: path_string(path),
        folder: path_string(parent),
        library_root: path_string(root),
        size: size as i64,
        mtime_ns,
        fingerprint: fp.hash,
        payload_size: fp.payload_size as i64,
        container: ext,
        codec: Some(codec.to_string()),
        sample_rate: if is_dsd { Some(44_100) } else { sample_rate },
        bit_depth,
        channels: props.channels().map(i64::from),
        channel_layout: props.channel_mask().map(|m| format!("0x{:x}", m.bits())),
        duration_ms: props.duration().as_millis() as i64,
        bitrate: props.audio_bitrate().or(props.overall_bitrate()).map(i64::from),
        is_lossless,
        is_dsd,
        dsd_rate: if is_dsd { sample_rate } else { None },
        encoder_delay: gap.map(|g| g.delay),
        encoder_padding: gap.map(|g| g.padding),
        rg_track_gain: rg("REPLAYGAIN_TRACK_GAIN"),
        rg_track_peak: rg("REPLAYGAIN_TRACK_PEAK"),
        rg_album_gain: rg("REPLAYGAIN_ALBUM_GAIN"),
        rg_album_peak: rg("REPLAYGAIN_ALBUM_PEAK"),
        raw_tags: serde_json::to_string(&tags).unwrap_or_else(|_| "{}".into()),
        picture_hash: picture.as_ref().map(|p| p.0.clone()),
        picture_mime: picture.map(|p| p.1),
        disc_number: disc_number.map(i64::from),
        track_number: track_number.map(i64::from),
        tag_bpm,
        tag_key,
    })
}

pub fn path_string(p: &Path) -> String {
    p.to_string_lossy().into_owned()
}

fn canonical_name(key: ItemKey, tag_type: TagType) -> Option<String> {
    key.map_key(TagType::VorbisComments).or_else(|| key.map_key(tag_type)).map(|s| s.to_ascii_uppercase())
}

/// "-6.20 dB" → -6.2
fn parse_gain(s: &str) -> Option<f64> {
    s.trim().trim_end_matches("dB").trim_end_matches("db").trim().parse().ok()
}

fn codec_of(path: &Path, ft: FileType) -> (&'static str, bool) {
    match ft {
        FileType::Flac => ("flac", true),
        FileType::Mpeg => ("mp3", false),
        FileType::Opus => ("opus", false),
        FileType::Vorbis => ("vorbis", false),
        FileType::Speex => ("speex", false),
        FileType::Wav => ("pcm", true),
        FileType::Aiff => ("pcm", true),
        FileType::Ape => ("ape", true),
        FileType::WavPack => {
            let lossless = File::open(path)
                .ok()
                .and_then(|f| lofty::wavpack::WavPackFile::read_from(&mut BufReader::new(f), ParseOptions::new()).ok())
                .is_none_or(|w| w.properties().is_lossless());
            ("wavpack", lossless)
        }
        FileType::Mpc => ("musepack", false),
        FileType::Aac => ("aac", false),
        FileType::Dsf | FileType::Dff => ("dsd", true),
        FileType::Mp4 => {
            let codec = File::open(path)
                .ok()
                .and_then(|f| {
                    lofty::mp4::Mp4File::read_from(&mut BufReader::new(f), ParseOptions::new().read_tags(false)).ok()
                })
                .and_then(|m| m.properties().codec());
            match codec {
                Some(lofty::mp4::Mp4Codec::ALAC) => ("alac", true),
                Some(lofty::mp4::Mp4Codec::FLAC) => ("flac", true),
                Some(lofty::mp4::Mp4Codec::MP3) => ("mp3", false),
                _ => ("aac", false),
            }
        }
        _ => ("unknown", false),
    }
}

/// Adds items lofty's generic tag cannot represent (see module docs).
fn add_unmapped_items(path: &Path, ft: FileType, tags: &mut RawTags) {
    let Ok(f) = File::open(path) else { return };
    let mut r = BufReader::new(f);
    let opts = ParseOptions::new().read_properties(false).read_cover_art(false).parsing_mode(ParsingMode::Relaxed);
    let mut add = |k: String, v: String| {
        let k = k.to_ascii_uppercase();
        if k.is_empty() || v.is_empty() {
            return;
        }
        let entry = tags.entry(k).or_default();
        if !entry.contains(&v) {
            entry.push(v);
        }
    };
    let add_vorbis = |items: &mut dyn Iterator<Item = (&str, &str)>, add: &mut dyn FnMut(String, String)| {
        for (k, v) in items {
            add(k.to_string(), v.to_string());
        }
    };
    let add_id3 = |tag: &Id3v2Tag, add: &mut dyn FnMut(String, String)| {
        for frame in tag {
            match frame {
                Frame::UserText(t) => {
                    if ItemKey::from_key(TagType::VorbisComments, &t.description).is_none() {
                        add(t.description.to_string(), t.content.to_string());
                    }
                }
                Frame::Comment(c) if !c.description.is_empty() => {
                    add(c.description.to_string(), c.content.to_string());
                }
                Frame::KeyValue(kv) => {
                    // TIPL (involved people) / TMCL (musicians): role → name pairs (CR-009).
                    for (role, name) in kv.key_value_pairs.iter() {
                        add(format!("{}:{}", frame.id_str(), role), name.to_string());
                    }
                }
                Frame::Text(t) if ItemKey::from_key(TagType::Id3v2, frame.id_str()).is_none() => {
                    add(format!("ID3:{}", frame.id_str()), t.value.to_string());
                }
                _ => {}
            }
        }
    };
    match ft {
        FileType::Flac => {
            if let Ok(file) = lofty::flac::FlacFile::read_from(&mut r, opts)
                && let Some(vc) = file.vorbis_comments()
            {
                add_vorbis(&mut vc.items(), &mut add);
            }
        }
        FileType::Vorbis => {
            if let Ok(file) = lofty::ogg::VorbisFile::read_from(&mut r, opts) {
                add_vorbis(&mut file.vorbis_comments().items(), &mut add);
            }
        }
        FileType::Opus => {
            if let Ok(file) = lofty::ogg::OpusFile::read_from(&mut r, opts) {
                add_vorbis(&mut file.vorbis_comments().items(), &mut add);
            }
        }
        FileType::Mpeg => {
            if let Ok(file) = lofty::mpeg::MpegFile::read_from(&mut r, opts) {
                if let Some(t) = file.id3v2() {
                    add_id3(t, &mut add);
                }
                if let Some(ape) = file.ape() {
                    for item in ape {
                        if let ItemValue::Text(v) = item.value() {
                            add(item.key().to_string(), v.clone());
                        }
                    }
                }
            }
        }
        FileType::Mp4 => {
            if let Ok(file) = lofty::mp4::Mp4File::read_from(&mut r, opts)
                && let Some(ilst) = file.ilst()
            {
                for atom in ilst {
                    if let lofty::mp4::AtomIdent::Freeform { name, .. } = atom.ident() {
                        for d in atom.data() {
                            if let lofty::mp4::AtomData::UTF8(s) | lofty::mp4::AtomData::UTF16(s) = d {
                                let k = name.to_string();
                                if ItemKey::from_key(TagType::VorbisComments, &k).is_none() {
                                    add(k, s.clone());
                                }
                            }
                        }
                    }
                }
            }
        }
        FileType::WavPack => {
            if let Ok(file) = lofty::wavpack::WavPackFile::read_from(&mut r, opts)
                && let Some(ape) = file.ape()
            {
                for item in ape {
                    if let ItemValue::Text(v) = item.value() {
                        add(item.key().to_string(), v.clone());
                    }
                }
            }
        }
        FileType::Ape => {
            if let Ok(file) = lofty::ape::ApeFile::read_from(&mut r, opts)
                && let Some(ape) = file.ape()
            {
                for item in ape {
                    if let ItemValue::Text(v) = item.value() {
                        add(item.key().to_string(), v.clone());
                    }
                }
            }
        }
        FileType::Dsf => {
            if let Ok(file) = lofty::dsf::DsfFile::read_from(&mut r, opts)
                && let Some(t) = file.id3v2()
            {
                add_id3(t, &mut add);
            }
        }
        FileType::Wav => {
            if let Ok(file) = lofty::iff::wav::WavFile::read_from(&mut r, opts)
                && let Some(t) = file.id3v2()
            {
                add_id3(t, &mut add);
            }
        }
        FileType::Aiff => {
            if let Ok(file) = lofty::iff::aiff::AiffFile::read_from(&mut r, opts)
                && let Some(t) = file.id3v2()
            {
                add_id3(t, &mut add);
            }
        }
        _ => {}
    }
}

/// Fixes common variations so later stages can rely on one spelling.
fn normalise(tags: &mut RawTags) {
    // ID3v2.3 files often have only a year.
    if !tags.contains_key(key::DATE)
        && let Some(y) = tags.get("YEAR").cloned()
    {
        tags.insert(key::DATE.to_string(), y);
    }
    // Some taggers write "ALBUM ARTIST" or "ALBUM_ARTIST".
    for alt in ["ALBUM ARTIST", "ALBUM_ARTIST"] {
        if !tags.contains_key(key::ALBUM_ARTIST)
            && let Some(v) = tags.get(alt).cloned()
        {
            tags.insert(key::ALBUM_ARTIST.to_string(), v);
        }
    }
    for k in ["DISCOGS_RELEASE_ID", "DISCOGS RELEASE ID", "DISCOGS_RELEASE"] {
        if k != key::DISCOGS_RELEASE_ID
            && !tags.contains_key(key::DISCOGS_RELEASE_ID)
            && let Some(v) = tags.get(k).cloned()
        {
            tags.insert(key::DISCOGS_RELEASE_ID.to_string(), v);
        }
    }
}

/// The front cover embedded in a file (for image serving).
pub fn embedded_picture(path: &Path) -> Option<(Vec<u8>, String)> {
    let opts = ParseOptions::new().read_properties(false).parsing_mode(ParsingMode::Relaxed);
    let tagged = Probe::open(path).ok()?.options(opts).guess_file_type().ok()?.read().ok()?;
    for tag in tagged.tags() {
        let pic = tag.get_picture_type(PictureType::CoverFront).or_else(|| tag.pictures().first());
        if let Some(p) = pic {
            let mime = p.mime_type().map(|m| m.as_str().to_string()).unwrap_or_else(|| "image/jpeg".into());
            return Some((p.data().to_vec(), mime));
        }
    }
    None
}
