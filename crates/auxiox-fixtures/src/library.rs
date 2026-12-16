//! The fixture library of §13.2. Artists, albums and IDs are invented, except the names
//! fixture 7 needs to prove that known names are never split. MBIDs are deterministic
//! fake UUIDs; M2's recorded API responses will be keyed by them.

use std::io;
use std::path::{Path, PathBuf};

use crate::audio::{self, Pcm, Picture, Signal, Tags};

/// Deterministic UUID-shaped ID from a label.
pub fn fake_mbid(label: &str) -> String {
    let mut h: u128 = 0x6c62_272e_07bb_0142_62b8_2175_6295_c58d;
    for b in label.bytes() {
        h ^= b as u128;
        h = h.wrapping_mul(0x0000_0000_0100_0000_0000_0000_0000_013B);
    }
    let x = format!("{h:032x}");
    format!("{}-{}-4{}-a{}-{}", &x[0..8], &x[8..12], &x[13..16], &x[17..20], &x[20..32])
}

/// A small JPEG cover with a colour per album.
pub fn cover_jpeg(seed: u64, size: u32) -> Vec<u8> {
    let (r, g, b) = ((seed * 67 % 200 + 40) as u8, (seed * 131 % 200 + 40) as u8, (seed * 197 % 200 + 40) as u8);
    let img = image::RgbImage::from_fn(size, size, |x, y| {
        let t = (x + y) as f32 / (2 * size) as f32;
        image::Rgb([
            (r as f32 * (1.0 - t * 0.6)) as u8,
            (g as f32 * (1.0 - t * 0.4)) as u8,
            (b as f32 * (0.6 + t * 0.4)) as u8,
        ])
    });
    let mut out = Vec::new();
    let enc = image::codecs::jpeg::JpegEncoder::new_with_quality(&mut out, 80);
    img.write_with_encoder(enc).expect("encode jpeg");
    out
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Format {
    Flac,
    FlacHiRes,
    Flac51,
    Wav,
    Mp3,
    Opus,
    Dsf64,
    Dff128,
}

impl Format {
    fn ext(self) -> &'static str {
        match self {
            Format::Flac | Format::FlacHiRes | Format::Flac51 => "flac",
            Format::Wav => "wav",
            Format::Mp3 => "mp3",
            Format::Opus => "opus",
            Format::Dsf64 => "dsf",
            Format::Dff128 => "dff",
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Cover {
    None,
    Folder,
    Embedded,
}

pub struct Track {
    pub title: String,
    pub secs: f64,
    /// Extra or overriding tags (ARTIST for a compilation track, …).
    pub tags: Vec<(String, String)>,
    /// File name without extension; default `NN Title`.
    pub file: Option<String>,
    pub number: Option<String>,
    pub signal: Option<Signal>,
}

pub fn t(title: &str, secs: f64) -> Track {
    Track { title: title.into(), secs, tags: vec![], file: None, number: None, signal: None }
}

impl Track {
    pub fn tag(mut self, k: &str, v: &str) -> Self {
        self.tags.push((k.into(), v.into()));
        self
    }
    pub fn number(mut self, n: &str) -> Self {
        self.number = Some(n.into());
        self
    }
    pub fn file(mut self, f: &str) -> Self {
        self.file = Some(f.into());
        self
    }
    pub fn signal(mut self, s: Signal) -> Self {
        self.signal = Some(s);
        self
    }
}

pub struct Album {
    pub dir: PathBuf,
    pub tags: Vec<(String, String)>,
    pub tracks: Vec<Track>,
    pub format: Format,
    pub cover: Cover,
    /// Write no tags at all (fixture 2).
    pub untagged: bool,
    pub disc: Option<(u32, u32)>,
}

pub fn album(dir: &str, artist: &str, title: &str, date: &str) -> Album {
    let mut tags = vec![("ALBUM".into(), title.into()), ("DATE".into(), date.into())];
    if !artist.is_empty() {
        tags.push(("ALBUMARTIST".into(), artist.into()));
        tags.push(("ARTIST".into(), artist.into()));
    }
    Album {
        dir: dir.into(),
        tags,
        tracks: vec![],
        format: Format::Flac,
        cover: Cover::Folder,
        untagged: false,
        disc: None,
    }
}

impl Album {
    pub fn tag(mut self, k: &str, v: &str) -> Self {
        self.tags.retain(|(key, _)| key != k || k == "GENRE" || k == "ARTISTS");
        self.tags.push((k.into(), v.into()));
        self
    }
    pub fn tracks(mut self, t: Vec<Track>) -> Self {
        self.tracks = t;
        self
    }
    pub fn format(mut self, f: Format) -> Self {
        self.format = f;
        self
    }
    pub fn cover(mut self, c: Cover) -> Self {
        self.cover = c;
        self
    }
    pub fn untagged(mut self) -> Self {
        self.untagged = true;
        self
    }
    pub fn disc(mut self, n: u32, of: u32) -> Self {
        self.disc = Some((n, of));
        self
    }

    /// Writes the album under `root`. `seed` makes audio payloads unique.
    pub fn write(&self, root: &Path, seed: &mut u64) -> io::Result<Vec<PathBuf>> {
        let dir = root.join(&self.dir);
        std::fs::create_dir_all(&dir)?;
        *seed += 1;
        let cover = (self.cover != Cover::None).then(|| cover_jpeg(*seed, 320));
        if let (Cover::Folder, Some(c)) = (self.cover, &cover) {
            std::fs::write(dir.join("cover.jpg"), c)?;
        }
        let total = self.tracks.len();
        let mut written = Vec::new();
        for (i, tr) in self.tracks.iter().enumerate() {
            *seed += 1;
            let number = tr.number.clone().unwrap_or_else(|| (i + 1).to_string());
            let mut tags: Tags = Vec::new();
            if !self.untagged {
                tags.extend(self.tags.iter().cloned());
                tags.push(("TITLE".into(), tr.title.clone()));
                tags.push(("TRACKNUMBER".into(), number.clone()));
                tags.push(("TOTALTRACKS".into(), total.to_string()));
                if let Some((n, of)) = self.disc {
                    tags.push(("DISCNUMBER".into(), n.to_string()));
                    tags.push(("TOTALDISCS".into(), of.to_string()));
                }
                for (k, v) in &tr.tags {
                    // A track tag replaces the album-wide value, except multi-value keys.
                    if !matches!(k.as_str(), "ARTISTS" | "GENRE" | "PERFORMER" | "COMPOSER") {
                        tags.retain(|(key, _)| key != k);
                    }
                    tags.push((k.clone(), v.clone()));
                }
                tags.retain(|(_, v)| !v.is_empty());
            }
            let file = tr.file.clone().unwrap_or_else(|| {
                let n: String = number.chars().filter(char::is_ascii_alphanumeric).collect();
                let n = if n.chars().all(|c| c.is_ascii_digit()) {
                    format!("{:02}", n.parse::<u32>().unwrap_or(0))
                } else {
                    n
                };
                format!("{n} {}", sanitize(&tr.title))
            });
            let path = dir.join(format!("{file}.{}", self.format.ext()));
            let signal = tr.signal.unwrap_or(Signal::Silence);
            let embedded = match (&cover, self.cover) {
                (Some(c), Cover::Embedded) => Some(Picture { mime: "image/jpeg", data: c, width: 320, height: 320 }),
                _ => None,
            };
            let bytes = match self.format {
                Format::Flac => audio::flac(&Pcm::cd(tr.secs, signal, *seed), &tags, embedded.as_ref()),
                Format::FlacHiRes => audio::flac(
                    &Pcm {
                        rate: 192_000,
                        channels: 2,
                        bits: 24,
                        frames: (tr.secs * 192_000.0) as u64,
                        signal,
                        seed: *seed,
                    },
                    &tags,
                    embedded.as_ref(),
                ),
                Format::Flac51 => audio::flac(
                    &Pcm {
                        rate: 48_000,
                        channels: 6,
                        bits: 24,
                        frames: (tr.secs * 48_000.0) as u64,
                        signal,
                        seed: *seed,
                    },
                    &tags,
                    embedded.as_ref(),
                ),
                Format::Wav => audio::wav(&Pcm::cd(tr.secs, signal, *seed)),
                Format::Mp3 => audio::mp3(tr.secs, &tags),
                Format::Opus => audio::opus(tr.secs, &tags, *seed),
                Format::Dsf64 => audio::dsf(2_822_400, tr.secs, &tags, *seed),
                Format::Dff128 => audio::dff(5_644_800, tr.secs, &tags, *seed),
            };
            std::fs::write(&path, bytes)?;
            written.push(path);
        }
        Ok(written)
    }
}

pub fn sanitize(s: &str) -> String {
    s.chars().map(|c| if matches!(c, '/' | '\\' | ':' | '*' | '?' | '"' | '<' | '>' | '|') { '-' } else { c }).collect()
}

fn mb(a: Album, key: &str) -> Album {
    a.tag("MUSICBRAINZ_ALBUMID", &fake_mbid(&format!("release:{key}")))
        .tag("MUSICBRAINZ_RELEASEGROUPID", &fake_mbid(&format!("rg:{key}")))
}

fn picard_tracks(key: &str, titles: &[(&str, f64)]) -> Vec<Track> {
    titles
        .iter()
        .map(|(title, secs)| {
            t(title, *secs)
                .tag("MUSICBRAINZ_TRACKID", &fake_mbid(&format!("recording:{key}:{title}")))
                .tag("MUSICBRAINZ_RELEASETRACKID", &fake_mbid(&format!("track:{key}:{title}")))
        })
        .collect()
}

const HOLLOW_COAST: &[(&str, f64)] = &[
    ("Tidewater", 214.0),
    ("Salt in the Lamps", 187.0),
    ("Breakwater Hymn", 263.0),
    ("Low Tide Radio", 198.0),
    ("Cormorant", 241.0),
    ("The Long Pier", 305.0),
    ("Harbour Lights Out", 176.0),
    ("Hollow Coast", 322.0),
];

/// Tempo and key as a DJ tagger writes them on fixture 1 (SCAN-009): Camelot codes and
/// key names, whole and decimal BPM, one track without a key.
const HOLLOW_COAST_MIX: [(&str, Option<&str>); 8] = [
    ("124", Some("8A")),
    ("122", Some("9A")),
    ("96", Some("8B")),
    ("128", Some("7A")),
    ("118.5", Some("Em")),
    ("84", Some("F#m")),
    ("140", Some("Am")),
    ("72", None),
];

/// Every album of the fixture library.
pub fn fixture_albums() -> Vec<Album> {
    let lanterns = fake_mbid("artist:the-lanterns");
    let mut v = Vec::new();

    // 1. Picard-tagged album with all MBIDs.
    v.push(
        mb(
            album("01 Picard tagged/The Lanterns - Hollow Coast (2011)", "The Lanterns", "Hollow Coast", "2011-04-18"),
            "hollow-coast",
        )
        .tag("MUSICBRAINZ_ARTISTID", &lanterns)
        .tag("MUSICBRAINZ_ALBUMARTISTID", &lanterns)
        .tag("ARTISTSORT", "Lanterns, The")
        .tag("ALBUMARTISTSORT", "Lanterns, The")
        .tag("LABEL", "Driftwood Records")
        .tag("CATALOGNUMBER", "DW-041")
        .tag("BARCODE", "5060000000417")
        .tag("RELEASETYPE", "album")
        .tag("RELEASESTATUS", "official")
        .tag("RELEASECOUNTRY", "GB")
        .tag("MEDIA", "CD")
        .tag("ORIGINALDATE", "2011-04-18")
        .tag("GENRE", "Indie Folk")
        .tag("SCRIPT", "Latn")
        .tracks(
            picard_tracks("hollow-coast", HOLLOW_COAST)
                .into_iter()
                .zip(HOLLOW_COAST_MIX)
                .map(|(t, (bpm, key))| match key {
                    Some(k) => t.tag("BPM", bpm).tag("INITIALKEY", k),
                    None => t.tag("BPM", bpm),
                })
                .collect(),
        ),
    );

    // 2. The same album, untagged: only folder and file names.
    v.push(
        album("02 Untagged/The Lanterns - Hollow Coast", "", "", "").untagged().cover(Cover::None).tracks(
            HOLLOW_COAST
                .iter()
                .enumerate()
                .map(|(i, (title, secs))| t(title, *secs).file(&format!("{:02} - {title}", i + 1)))
                .collect(),
        ),
    );

    // 3. Two editions: original and deluxe remaster with a bonus disc.
    let meridian: Vec<(&str, f64)> = vec![
        ("First Light", 201.0),
        ("Parallax", 233.0),
        ("Meridian", 287.0),
        ("Glass Weather", 219.0),
        ("Northbound", 245.0),
        ("Equinox", 268.0),
    ];
    let artist = "Vela Quartet";
    v.push(
        mb(album("03 Editions/Vela Quartet - Meridian (1998)", artist, "Meridian", "1998-09-07"), "meridian-1998")
            .tag("MUSICBRAINZ_RELEASEGROUPID", &fake_mbid("rg:meridian"))
            .tag("LABEL", "Northlight")
            .tracks(meridian.iter().map(|(n, s)| t(n, *s)).collect()),
    );
    let deluxe = |disc: u32, tracks: Vec<Track>| {
        mb(
            album(
                &format!("03 Editions/Vela Quartet - Meridian (2018 Deluxe Remaster)/CD{disc}"),
                artist,
                "Meridian (Deluxe Remaster)",
                "2018-10-12",
            ),
            "meridian-2018",
        )
        .tag("MUSICBRAINZ_RELEASEGROUPID", &fake_mbid("rg:meridian"))
        .tag("ORIGINALDATE", "1998-09-07")
        .tag("LABEL", "Northlight")
        .disc(disc, 2)
        .tracks(tracks)
    };
    v.push(deluxe(1, meridian.iter().map(|(n, s)| t(&format!("{n} (2018 Remaster)"), *s)).collect()));
    v.push(deluxe(
        2,
        vec![t("Parallax (Demo)", 212.0), t("Undertow (Outtake)", 194.0), t("Meridian (Live in Oslo)", 341.0)],
    ));

    // 4. Various-artists compilation with featured artists.
    v.push(
        album("04 Compilation/Summer Sessions", "Various Artists", "Summer Sessions", "2015-06-01")
            .tag("COMPILATION", "1")
            .tag("RELEASETYPE", "album;compilation")
            .tag("MUSICBRAINZ_ALBUMARTISTID", "89ad4ac3-39f7-470e-963a-56509c546377")
            .tracks(vec![
                t("Heatwave", 203.0)
                    .tag("ARTIST", "Mira Sol feat. Dax Rowan")
                    .tag("ARTISTS", "Mira Sol")
                    .tag("ARTISTS", "Dax Rowan"),
                t("Open Windows", 188.0).tag("ARTIST", "The Lanterns"),
                t("Paper Boats", 226.0).tag("ARTIST", "Kite Theory & June Hale"),
                t("Late Bus Home", 241.0).tag("ARTIST", "Oskar Bell x Nia Vale"),
                t("Citrus", 195.0).tag("ARTIST", "Dax Rowan (featuring Mira Sol)"),
            ]),
    );

    // 5. Multi-disc box set split over CD folders.
    for disc in 1..=3u32 {
        v.push(
            mb(
                album(
                    &format!("05 Box set/Harbor Lights - The Archive Years/CD{disc}"),
                    "Harbor Lights",
                    "The Archive Years",
                    "2020-11-20",
                ),
                "archive-years",
            )
            .disc(disc, 3)
            .tag("MEDIA", "CD")
            .tracks((1..=4).map(|n| t(&format!("Archive {disc}.{n}"), 150.0 + n as f64 * 10.0)).collect()),
        );
    }

    // 6. Vinyl rip with A/B side numbering.
    v.push(
        album("06 Vinyl/Nightjar - Night Shift (Vinyl Rip)", "Nightjar", "Night Shift", "1979")
            .tag("MEDIA", "12\" Vinyl")
            .tracks(vec![
                t("Neon Gutter", 245.0).number("A1"),
                t("Overpass", 212.0).number("A2"),
                t("Graveyard Shift", 287.0).number("A3"),
                t("Dawn Patrol", 233.0).number("B1"),
                t("Last Train", 301.0).number("B2"),
            ]),
    );

    // 7. Names that must never be split.
    v.push(album("07 No split/AC-DC - Volt Lines", "AC/DC", "Volt Lines", "1990").tracks(vec![
        t("Volt Lines", 240.0),
        t("High Wire", 222.0),
        t("Live Rail", 251.0),
    ]));
    v.push(album("07 No split/Earth, Wind & Fire - Golden Hour", "Earth, Wind & Fire", "Golden Hour", "1977").tracks(
        vec![
            t("Golden Hour", 236.0),
            t("Sunward", 219.0),
            t("Ember", 248.0).tag("ARTIST", "Earth, Wind & Fire feat. June Hale"),
        ],
    ));

    // 8. Non-Latin script with a transliterated sort name.
    v.push(
        album("08 Japanese/星野アカリ - 夜明けの街", "星野アカリ", "夜明けの街", "2019-03-06")
            .tag("ALBUMARTISTSORT", "Hoshino Akari")
            .tag("ARTISTSORT", "Hoshino Akari")
            .tag("SCRIPT", "Jpan")
            .tracks(vec![t("夜明け", 212.0), t("街灯", 198.0), t("始発電車", 243.0), t("さよなら東京", 276.0)]),
    );

    // 9. Hi-res stereo, 5.1, DSD64 (DSF) and DSD128 (DFF).
    v.push(
        album("09 Hi-res/Aster Ensemble - Stellar Drift (24-192)", "Aster Ensemble", "Stellar Drift", "2021")
            .format(Format::FlacHiRes)
            .cover(Cover::Embedded)
            .tracks(vec![t("Perihelion", 30.0), t("Aphelion", 30.0)]),
    );
    v.push(
        album("09 Hi-res/Aster Ensemble - Surround Sessions (5.1)", "Aster Ensemble", "Surround Sessions", "2022")
            .format(Format::Flac51)
            .tracks(vec![t("Centre Channel", 20.0), t("Rear Field", 20.0)]),
    );
    v.push(
        album("09 Hi-res/Aster Ensemble - Quiet Rooms (DSD64)", "Aster Ensemble", "Quiet Rooms", "2017")
            .format(Format::Dsf64)
            .tracks(vec![t("Room One", 2.0), t("Room Two", 2.0)]),
    );
    v.push(
        album("09 Hi-res/Aster Ensemble - Quiet Rooms (DSD128)", "Aster Ensemble", "Quiet Rooms (DSD128)", "2017")
            .format(Format::Dff128)
            .tracks(vec![t("Room One", 1.0), t("Room Two", 1.0)]),
    );

    // 10. Gapless: a continuous 440 Hz tone across track boundaries (FLAC), plus MP3 and
    //     Opus with encoder delay/padding metadata. AAC needs ffmpeg (see `encode_with_ffmpeg`).
    let lens = [7.0, 5.5, 8.25];
    let mut offset = 0u64;
    let mut tone_tracks = Vec::new();
    for (i, secs) in lens.iter().enumerate() {
        tone_tracks.push(t(&format!("Continuum Part {}", i + 1), *secs).signal(Signal::Tone {
            freq: 440.0,
            amplitude: 0.25,
            offset,
        }));
        offset += (secs * 44_100.0) as u64;
    }
    v.push(album("10 Gapless/Continuum - Continuum (FLAC)", "Continuum", "Continuum", "2023").tracks(tone_tracks));
    v.push(
        album("10 Gapless/Continuum - Continuum (MP3)", "Continuum", "Continuum (MP3)", "2023")
            .format(Format::Mp3)
            .tracks(lens.iter().enumerate().map(|(i, s)| t(&format!("Continuum Part {}", i + 1), *s)).collect()),
    );
    v.push(
        album("10 Gapless/Continuum - Continuum (Opus)", "Continuum", "Continuum (Opus)", "2023")
            .format(Format::Opus)
            .tracks(lens.iter().enumerate().map(|(i, s)| t(&format!("Continuum Part {}", i + 1), *s)).collect()),
    );

    // 11. Partial album: tracks 1, 2 and 5 of 8.
    v.push(album("11 Partial/Fen Lights - Half Light", "Fen Lights", "Half Light", "2009").tracks(vec![
        t("Marsh", 201.0).number("1").tag("TOTALTRACKS", "8"),
        t("Reeds", 189.0).number("2").tag("TOTALTRACKS", "8"),
        t("Will-o'-the-Wisp", 233.0).number("5").tag("TOTALTRACKS", "8"),
    ]));

    // 12. Mismatched release MBIDs between tracks.
    v.push(mb(album("12 Mismatched MBIDs/Kite Theory - Lift", "Kite Theory", "Lift", "2013"), "lift").tracks(vec![
        t("Updraft", 210.0),
        t("Thermal", 225.0),
        t("Crosswind", 198.0).tag("MUSICBRAINZ_ALBUMID", &fake_mbid("release:lift-japan")),
        t("Landing", 240.0),
    ]));

    // 13. Discogs credits with track ranges and ANVs: the recorded Discogs response comes
    //     with M2; the tags carry the release ID.
    v.push(
        album("13 Discogs credits/June Hale - Slow Orbit", "June Hale", "Slow Orbit", "2004")
            .tag("DISCOGS_RELEASE_ID", "990001")
            .tag("LABEL", "Orbit Sound")
            .tracks(vec![
                t("Slow Orbit", 254.0).tag("PERFORMER", "Dax Rowan (bass)"),
                t("Apogee", 231.0).tag("PERFORMER", "D. Rowan (bass)"),
                t("Perigee", 246.0),
                t("Re-entry", 289.0),
            ]),
    );

    // 14. A soundtrack and a DJ mix.
    v.push(
        album(
            "14 Soundtrack and mix/Glass Harbor (Original Score)",
            "Oskar Bell",
            "Glass Harbor (Original Score)",
            "2016",
        )
        .tag("RELEASETYPE", "album;soundtrack")
        .tag("COMPOSER", "Oskar Bell")
        .tracks(vec![
            t("Main Title", 132.0),
            t("The Lighthouse Keeper", 187.0),
            t("Fog Bank", 164.0),
            t("End Credits", 241.0),
        ]),
    );
    v.push(
        album("14 Soundtrack and mix/Late Transit (DJ Mix)", "Nia Vale", "Late Transit (DJ Mix)", "2022")
            .tag("RELEASETYPE", "album;compilation;dj-mix")
            .tag("COMPILATION", "1")
            .tracks(vec![
                t("Platform 9 (Mixed)", 301.0).tag("ARTIST", "Mira Sol"),
                t("Night Bus (Mixed)", 276.0).tag("ARTIST", "Kite Theory"),
                t("Terminus (Mixed)", 322.0).tag("ARTIST", "Dax Rowan"),
            ]),
    );

    // Loose singles in one folder: grouped as "Unsorted".
    v.push(album("Singles", "", "", "").cover(Cover::None).tracks(vec![
        t("Fireflies", 199.0).tag("ARTIST", "Mira Sol").file("Mira Sol - Fireflies"),
        t("Coastline", 207.0).tag("ARTIST", "June Hale").file("June Hale - Coastline"),
    ]));
    v
}

/// Writes the fixture library to `root` and returns the files written.
pub fn write_fixture_library(root: &Path) -> io::Result<Vec<PathBuf>> {
    let mut seed = 1000;
    let mut all = Vec::new();
    for a in fixture_albums() {
        all.extend(a.write(root, &mut seed)?);
    }
    Ok(all)
}

/// With ffmpeg available, encodes the gapless tone into MP3 (LAME), AAC (iTunSMPB) and
/// Opus too, so gapless playback can be checked on real lossy streams (M3).
pub fn encode_with_ffmpeg(root: &Path, ffmpeg: &str) -> io::Result<usize> {
    let src = root.join("10 Gapless/Continuum - Continuum (FLAC)");
    let mut n = 0;
    for (dir, ext, args) in [
        ("Continuum - Continuum (LAME MP3)", "mp3", &["-c:a", "libmp3lame", "-b:a", "192k"][..]),
        ("Continuum - Continuum (AAC)", "m4a", &["-c:a", "aac", "-b:a", "192k"][..]),
        ("Continuum - Continuum (libopus)", "opus", &["-c:a", "libopus", "-b:a", "128k"][..]),
    ] {
        let out_dir = root.join("10 Gapless").join(dir);
        std::fs::create_dir_all(&out_dir)?;
        for entry in std::fs::read_dir(&src)? {
            let p = entry?.path();
            if p.extension().and_then(|e| e.to_str()) != Some("flac") {
                continue;
            }
            let out = out_dir.join(p.with_extension(ext).file_name().unwrap_or_default());
            let album_tag = format!("album=Continuum ({dir})");
            let status = std::process::Command::new(ffmpeg)
                .args(["-y", "-loglevel", "error", "-i"])
                .arg(&p)
                .args(args)
                .args(["-metadata", &album_tag])
                .arg(&out)
                .status()?;
            if status.success() {
                n += 1;
            }
        }
    }
    Ok(n)
}
