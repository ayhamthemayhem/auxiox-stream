//! Minimal writers for the containers the scanner reads. They produce valid files from
//! generated signals without any external encoder:
//!
//! - FLAC with CONSTANT (silence) and VERBATIM (tone) subframes, Vorbis comments and pictures
//! - WAV (PCM)
//! - MP3 made of silent MPEG-1 Layer III frames with a LAME/Info header (gapless values)
//! - DSF and DFF (DSDIFF) with DSD silence
//! - Ogg Opus with silent packets and a pre-skip

use crate::bits::{BitWriter, Rng, crc8, crc16, crc32_ogg};

pub type Tags = Vec<(String, String)>;

#[derive(Debug, Clone, Copy)]
pub enum Signal {
    /// Digital silence, with a seed-dependent inaudible signal at the start so every file
    /// has a distinct audio payload (file identity is based on it, ID-002).
    Silence,
    /// A sine wave. `offset` is the index of the first sample in a longer continuous
    /// signal, so consecutive tracks join without a gap (gapless fixtures).
    Tone { freq: f64, amplitude: f64, offset: u64 },
}

#[derive(Debug, Clone, Copy)]
pub struct Pcm {
    pub rate: u32,
    pub channels: u8,
    pub bits: u8,
    /// Samples per channel.
    pub frames: u64,
    pub signal: Signal,
    pub seed: u64,
}

impl Pcm {
    pub fn cd(secs: f64, signal: Signal, seed: u64) -> Self {
        Pcm { rate: 44_100, channels: 2, bits: 16, frames: (secs * 44_100.0) as u64, signal, seed }
    }

    fn max(&self) -> f64 {
        ((1i64 << (self.bits - 1)) - 1) as f64
    }

    /// Fills `out` (interleaved) with samples `start..start + n`.
    fn block(&self, start: u64, n: usize, rng: &mut Rng, out: &mut Vec<i32>) {
        out.clear();
        let ch = self.channels as usize;
        match self.signal {
            Signal::Silence => {
                for i in 0..n as u64 {
                    let s = if start + i < DITHER_SAMPLES { (rng.next_u64() % 3) as i32 - 1 } else { 0 };
                    out.extend(std::iter::repeat_n(s, ch));
                }
            }
            Signal::Tone { freq, amplitude, offset } => {
                let max = self.max();
                for i in 0..n as u64 {
                    let t = (offset + start + i) as f64 / self.rate as f64;
                    let v = (amplitude * max * (2.0 * std::f64::consts::PI * freq * t).sin()).round() as i32;
                    out.extend(std::iter::repeat_n(v, ch));
                }
            }
        }
    }
}

const DITHER_SAMPLES: u64 = 512;
const BLOCK: usize = 4096;

pub struct Picture<'a> {
    pub mime: &'a str,
    pub data: &'a [u8],
    pub width: u32,
    pub height: u32,
}

// ---- FLAC ---------------------------------------------------------------------------

fn flac_rate_code(rate: u32) -> u64 {
    match rate {
        88_200 => 0b0001,
        176_400 => 0b0010,
        192_000 => 0b0011,
        8_000 => 0b0100,
        16_000 => 0b0101,
        22_050 => 0b0110,
        24_000 => 0b0111,
        32_000 => 0b1000,
        44_100 => 0b1001,
        48_000 => 0b1010,
        96_000 => 0b1011,
        _ => 0b0000, // from STREAMINFO
    }
}

fn flac_bits_code(bits: u8) -> u64 {
    match bits {
        8 => 0b001,
        12 => 0b010,
        16 => 0b100,
        20 => 0b101,
        24 => 0b110,
        32 => 0b111,
        _ => 0b000,
    }
}

/// FLAC's UTF-8-like coding of the frame number.
fn utf8_number(w: &mut BitWriter, n: u64) {
    if n < 0x80 {
        w.put(8, n);
        return;
    }
    let mut bytes = 2;
    while n >= 1u64 << (5 * bytes + 1) {
        bytes += 1;
    }
    let lead_bits = 7 - bytes;
    let lead_mask = (0xFFu64 << (8 - bytes)) & 0xFF;
    w.put(8, lead_mask | (n >> (6 * (bytes - 1))) & ((1 << lead_bits) - 1));
    for i in (0..bytes - 1).rev() {
        w.put(8, 0x80 | ((n >> (6 * i)) & 0x3F));
    }
}

fn metadata_block(out: &mut Vec<u8>, kind: u8, last: bool, body: &[u8]) {
    out.push(if last { 0x80 | kind } else { kind });
    let len = body.len() as u32;
    out.extend_from_slice(&len.to_be_bytes()[1..]);
    out.extend_from_slice(body);
}

pub fn vorbis_comment(tags: &Tags) -> Vec<u8> {
    let vendor = b"auxiox-fixtures";
    let mut b = Vec::new();
    b.extend_from_slice(&(vendor.len() as u32).to_le_bytes());
    b.extend_from_slice(vendor);
    b.extend_from_slice(&(tags.len() as u32).to_le_bytes());
    for (k, v) in tags {
        let entry = format!("{k}={v}");
        b.extend_from_slice(&(entry.len() as u32).to_le_bytes());
        b.extend_from_slice(entry.as_bytes());
    }
    b
}

pub fn flac(pcm: &Pcm, tags: &Tags, picture: Option<&Picture>) -> Vec<u8> {
    let mut out = b"fLaC".to_vec();

    let mut si = BitWriter::new();
    si.put(16, BLOCK as u64);
    si.put(16, BLOCK as u64);
    si.put(24, 0);
    si.put(24, 0);
    si.put(20, pcm.rate as u64);
    si.put(3, (pcm.channels - 1) as u64);
    si.put(5, (pcm.bits - 1) as u64);
    si.put(4, pcm.frames >> 32);
    si.put(32, pcm.frames & 0xFFFF_FFFF);
    let mut streaminfo = si.finish();
    streaminfo.extend_from_slice(&[0u8; 16]); // MD5 unknown
    metadata_block(&mut out, 0, false, &streaminfo);
    metadata_block(&mut out, 4, picture.is_none(), &vorbis_comment(tags));
    if let Some(p) = picture {
        let mut b = Vec::new();
        b.extend_from_slice(&3u32.to_be_bytes()); // front cover
        b.extend_from_slice(&(p.mime.len() as u32).to_be_bytes());
        b.extend_from_slice(p.mime.as_bytes());
        b.extend_from_slice(&0u32.to_be_bytes()); // description
        b.extend_from_slice(&p.width.to_be_bytes());
        b.extend_from_slice(&p.height.to_be_bytes());
        b.extend_from_slice(&24u32.to_be_bytes());
        b.extend_from_slice(&0u32.to_be_bytes());
        b.extend_from_slice(&(p.data.len() as u32).to_be_bytes());
        b.extend_from_slice(p.data);
        metadata_block(&mut out, 6, true, &b);
    }

    let mut rng = Rng::new(pcm.seed);
    let mut samples = Vec::with_capacity(BLOCK * pcm.channels as usize);
    let bits = pcm.bits as u32;
    let ch = pcm.channels as usize;
    let mut start = 0u64;
    let mut frame_no = 0u64;
    while start < pcm.frames {
        let n = ((pcm.frames - start) as usize).min(BLOCK);
        // Silence is written as CONSTANT subframes. The first frames carry a tiny DC
        // offset derived from the seed (inaudible, about -70 dBFS) so each file's audio
        // payload, and so its identity (ID-002), is unique.
        let silent = matches!(pcm.signal, Signal::Silence);
        if silent {
            samples.clear();
            for _ in 0..ch {
                let v = if frame_no < 4 { (rng.next_u64() % 31) as i32 - 15 } else { 0 };
                samples.push(v);
            }
        } else {
            pcm.block(start, n, &mut rng, &mut samples);
        }

        let mut w = BitWriter::new();
        w.put(14, 0b11_1111_1111_1110);
        w.put(1, 0);
        w.put(1, 0); // fixed block size
        w.put(4, 0b0111); // block size: 16 bits at the end of the header
        w.put(4, flac_rate_code(pcm.rate));
        w.put(4, (pcm.channels - 1) as u64); // independent channels
        w.put(3, flac_bits_code(pcm.bits));
        w.put(1, 0);
        utf8_number(&mut w, frame_no);
        w.put(16, (n - 1) as u64);
        let header = w.finish();
        let mut w = BitWriter::new();
        for &b in &header {
            w.put(8, b as u64);
        }
        w.put(8, crc8(&header) as u64);

        for c in 0..ch {
            let first = samples[c];
            let constant = silent || (0..n).all(|i| samples[i * ch + c] == first);
            w.put(1, 0);
            if constant {
                w.put(6, 0b000000);
                w.put(1, 0);
                w.put_signed(bits, first);
            } else {
                w.put(6, 0b000001);
                w.put(1, 0);
                for i in 0..n {
                    w.put_signed(bits, samples[i * ch + c]);
                }
            }
        }
        let mut frame = w.finish();
        let crc = crc16(&frame);
        frame.extend_from_slice(&crc.to_be_bytes());
        out.extend_from_slice(&frame);

        start += n as u64;
        frame_no += 1;
    }
    out
}

// ---- WAV ----------------------------------------------------------------------------

pub fn wav(pcm: &Pcm) -> Vec<u8> {
    let bytes_per = (pcm.bits as usize).div_ceil(8);
    let data_len = pcm.frames as usize * pcm.channels as usize * bytes_per;
    let mut out = Vec::with_capacity(44 + data_len);
    out.extend_from_slice(b"RIFF");
    out.extend_from_slice(&((36 + data_len) as u32).to_le_bytes());
    out.extend_from_slice(b"WAVEfmt ");
    out.extend_from_slice(&16u32.to_le_bytes());
    out.extend_from_slice(&1u16.to_le_bytes());
    out.extend_from_slice(&(pcm.channels as u16).to_le_bytes());
    out.extend_from_slice(&pcm.rate.to_le_bytes());
    out.extend_from_slice(&(pcm.rate * (pcm.channels as u32) * bytes_per as u32).to_le_bytes());
    out.extend_from_slice(&((pcm.channels as usize * bytes_per) as u16).to_le_bytes());
    out.extend_from_slice(&(pcm.bits as u16).to_le_bytes());
    out.extend_from_slice(b"data");
    out.extend_from_slice(&(data_len as u32).to_le_bytes());
    let mut rng = Rng::new(pcm.seed);
    let mut samples = Vec::new();
    let mut start = 0u64;
    while start < pcm.frames {
        let n = ((pcm.frames - start) as usize).min(BLOCK);
        pcm.block(start, n, &mut rng, &mut samples);
        for &s in &samples {
            out.extend_from_slice(&s.to_le_bytes()[..bytes_per]);
        }
        start += n as u64;
    }
    out
}

// ---- ID3v2.4 (MP3, DSF, DFF) --------------------------------------------------------

fn syncsafe(n: u32) -> [u8; 4] {
    [((n >> 21) & 0x7F) as u8, ((n >> 14) & 0x7F) as u8, ((n >> 7) & 0x7F) as u8, (n & 0x7F) as u8]
}

/// Picard's ID3 names for MusicBrainz and related TXXX fields.
fn txxx_name(key: &str) -> String {
    match key {
        "MUSICBRAINZ_ALBUMID" => "MusicBrainz Album Id".into(),
        "MUSICBRAINZ_ARTISTID" => "MusicBrainz Artist Id".into(),
        "MUSICBRAINZ_ALBUMARTISTID" => "MusicBrainz Album Artist Id".into(),
        "MUSICBRAINZ_RELEASEGROUPID" => "MusicBrainz Release Group Id".into(),
        "MUSICBRAINZ_RELEASETRACKID" => "MusicBrainz Release Track Id".into(),
        "RELEASETYPE" => "MusicBrainz Album Type".into(),
        "RELEASESTATUS" => "MusicBrainz Album Status".into(),
        "RELEASECOUNTRY" => "MusicBrainz Album Release Country".into(),
        "ARTISTS" => "ARTISTS".into(),
        other => other.into(),
    }
}

/// An ID3v2.4 tag with UTF-8 text frames. Unknown keys become TXXX frames; repeated
/// keys become one frame with NUL-separated values.
pub fn id3v2(tags: &Tags) -> Vec<u8> {
    let get = |k: &str| tags.iter().filter(|(t, _)| t == k).map(|(_, v)| v.as_str()).collect::<Vec<_>>();
    let mut frames: Vec<(String, Option<String>, Vec<String>)> = Vec::new();
    let mut seen = std::collections::BTreeSet::new();
    for (k, _) in tags {
        if !seen.insert(k.clone()) {
            continue;
        }
        let values: Vec<String> = get(k).into_iter().map(String::from).collect();
        let simple = match k.as_str() {
            "TITLE" => Some("TIT2"),
            "ARTIST" => Some("TPE1"),
            "ALBUMARTIST" => Some("TPE2"),
            "ALBUM" => Some("TALB"),
            "DATE" => Some("TDRC"),
            "ORIGINALDATE" => Some("TDOR"),
            "GENRE" => Some("TCON"),
            "COMPOSER" => Some("TCOM"),
            "LABEL" => Some("TPUB"),
            "ARTISTSORT" => Some("TSOP"),
            "ALBUMARTISTSORT" => Some("TSO2"),
            "COMPILATION" => Some("TCMP"),
            "MEDIA" => Some("TMED"),
            "ISRC" => Some("TSRC"),
            _ => None,
        };
        match (k.as_str(), simple) {
            ("TRACKNUMBER", _) => {
                let total = get("TOTALTRACKS").first().map(|t| format!("/{t}")).unwrap_or_default();
                frames.push(("TRCK".into(), None, vec![format!("{}{total}", values[0])]));
            }
            ("DISCNUMBER", _) => {
                let total = get("TOTALDISCS").first().map(|t| format!("/{t}")).unwrap_or_default();
                frames.push(("TPOS".into(), None, vec![format!("{}{total}", values[0])]));
            }
            ("TOTALTRACKS" | "TOTALDISCS", _) => {}
            ("MUSICBRAINZ_TRACKID", _) => {
                // UFID frame, as Picard writes it.
                frames.push(("UFID".into(), Some("http://musicbrainz.org".into()), values));
            }
            (_, Some(id)) => frames.push((id.into(), None, values)),
            (_, None) => frames.push(("TXXX".into(), Some(txxx_name(k)), values)),
        }
    }
    let mut body = Vec::new();
    for (id, desc, values) in frames {
        let mut data = Vec::new();
        if id == "UFID" {
            data.extend_from_slice(desc.unwrap_or_default().as_bytes());
            data.push(0);
            data.extend_from_slice(values.first().map(String::as_str).unwrap_or("").as_bytes());
        } else {
            data.push(3); // UTF-8
            if let Some(d) = desc {
                data.extend_from_slice(d.as_bytes());
                data.push(0);
            }
            data.extend_from_slice(values.join("\0").as_bytes());
        }
        body.extend_from_slice(id.as_bytes());
        body.extend_from_slice(&syncsafe(data.len() as u32));
        body.extend_from_slice(&[0, 0]);
        body.extend_from_slice(&data);
    }
    let mut out = b"ID3\x04\x00\x00".to_vec();
    out.extend_from_slice(&syncsafe(body.len() as u32));
    out.extend_from_slice(&body);
    out
}

// ---- MP3 ----------------------------------------------------------------------------

const MP3_FRAME_SAMPLES: u64 = 1152;
/// MPEG-1 Layer III, 128 kbit/s, 44.1 kHz, joint stereo, no CRC, no padding.
const MP3_HEADER: [u8; 4] = [0xFF, 0xFB, 0x90, 0x40];
const MP3_FRAME_LEN: usize = 417;

/// Silent MP3 with an ID3v2.4 tag and a LAME "Info" header carrying encoder delay and
/// padding, as LAME writes them.
pub fn mp3(secs: f64, tags: &Tags) -> Vec<u8> {
    let samples = (secs * 44_100.0) as u64;
    // LAME stores its encoder delay and the padding; decoders skip a further 529 samples
    // of decoder delay, so delay + samples + padding = frames × 1152 with padding ≥ 529.
    let delay = 576u64;
    let frames = (samples + delay + 529).div_ceil(MP3_FRAME_SAMPLES);
    let padding = frames * MP3_FRAME_SAMPLES - samples - delay;
    let mut out = id3v2(tags);

    // Info frame.
    let mut info = vec![0u8; MP3_FRAME_LEN];
    info[..4].copy_from_slice(&MP3_HEADER);
    let mut p = 4 + 32;
    info[p..p + 4].copy_from_slice(b"Info");
    info[p + 4..p + 8].copy_from_slice(&0x0Fu32.to_be_bytes());
    info[p + 8..p + 12].copy_from_slice(&((frames + 1) as u32).to_be_bytes());
    info[p + 12..p + 16].copy_from_slice(&(((frames + 1) as usize * MP3_FRAME_LEN) as u32).to_be_bytes());
    for i in 0..100 {
        info[p + 16 + i] = (i * 256 / 100) as u8;
    }
    p += 120;
    info[p..p + 9].copy_from_slice(b"LAME3.100");
    let (d, pd) = (delay.min(4095), padding.min(4095));
    info[p + 21] = (d >> 4) as u8;
    info[p + 22] = (((d & 0xF) << 4) | (pd >> 8)) as u8;
    info[p + 23] = (pd & 0xFF) as u8;
    out.extend_from_slice(&info);

    let mut frame = vec![0u8; MP3_FRAME_LEN];
    frame[..4].copy_from_slice(&MP3_HEADER);
    for _ in 0..frames {
        out.extend_from_slice(&frame);
    }
    out
}

// ---- DSD ----------------------------------------------------------------------------

/// DSD silence pattern.
const DSD_SILENCE: u8 = 0x69;

/// DSF (Sony) with `secs` of stereo DSD silence at `rate` (2 822 400 for DSD64) and an
/// ID3v2 tag at the end.
pub fn dsf(rate: u32, secs: f64, tags: &Tags, seed: u64) -> Vec<u8> {
    let channels = 2u32;
    let block = 4096usize;
    let samples = (rate as f64 * secs) as u64; // 1-bit samples per channel
    let bytes_per_channel = samples.div_ceil(8) as usize;
    let blocks = bytes_per_channel.div_ceil(block);
    let data_len = blocks * block * channels as usize;
    let id3 = id3v2(tags);
    let total = 28 + 52 + 12 + data_len + id3.len();

    let mut out = Vec::with_capacity(total);
    out.extend_from_slice(b"DSD ");
    out.extend_from_slice(&28u64.to_le_bytes());
    out.extend_from_slice(&(total as u64).to_le_bytes());
    out.extend_from_slice(&((28 + 52 + 12 + data_len) as u64).to_le_bytes());
    out.extend_from_slice(b"fmt ");
    out.extend_from_slice(&52u64.to_le_bytes());
    out.extend_from_slice(&1u32.to_le_bytes()); // version
    out.extend_from_slice(&0u32.to_le_bytes()); // DSD raw
    out.extend_from_slice(&2u32.to_le_bytes()); // stereo
    out.extend_from_slice(&channels.to_le_bytes());
    out.extend_from_slice(&rate.to_le_bytes());
    out.extend_from_slice(&1u32.to_le_bytes()); // LSB first
    out.extend_from_slice(&samples.to_le_bytes());
    out.extend_from_slice(&(block as u32).to_le_bytes());
    out.extend_from_slice(&0u32.to_le_bytes());
    out.extend_from_slice(b"data");
    out.extend_from_slice(&((12 + data_len) as u64).to_le_bytes());
    let start = out.len();
    out.resize(start + data_len, DSD_SILENCE);
    // A unique first block makes the payload fingerprint unique.
    let mut rng = Rng::new(seed);
    for b in out[start..start + 64].iter_mut() {
        *b = rng.next_u64() as u8;
    }
    out.extend_from_slice(&id3);
    out
}

fn iff_chunk(out: &mut Vec<u8>, id: &[u8; 4], body: &[u8]) {
    out.extend_from_slice(id);
    out.extend_from_slice(&(body.len() as u64).to_be_bytes());
    out.extend_from_slice(body);
    if body.len() % 2 == 1 {
        out.push(0);
    }
}

/// DSDIFF (Philips) with uncompressed stereo DSD silence and an `ID3 ` chunk.
pub fn dff(rate: u32, secs: f64, tags: &Tags, seed: u64) -> Vec<u8> {
    let channels = 2usize;
    let bytes_per_channel = ((rate as f64 * secs) as u64).div_ceil(8) as usize;

    let mut prop = b"SND ".to_vec();
    iff_chunk(&mut prop, b"FS  ", &rate.to_be_bytes());
    let mut chnl = (channels as u16).to_be_bytes().to_vec();
    chnl.extend_from_slice(b"SLFTSRGT");
    iff_chunk(&mut prop, b"CHNL", &chnl);
    let mut cmpr = b"DSD ".to_vec();
    let name = b"not compressed";
    cmpr.push(name.len() as u8);
    cmpr.extend_from_slice(name);
    if (name.len() + 1) % 2 == 1 {
        cmpr.push(0);
    }
    iff_chunk(&mut prop, b"CMPR", &cmpr);

    let mut data = vec![DSD_SILENCE; bytes_per_channel * channels];
    let mut rng = Rng::new(seed);
    for b in data[..64].iter_mut() {
        *b = rng.next_u64() as u8;
    }

    let mut body = b"DSD ".to_vec();
    iff_chunk(&mut body, b"FVER", &0x0105_0000u32.to_be_bytes());
    iff_chunk(&mut body, b"PROP", &prop);
    iff_chunk(&mut body, b"DSD ", &data);
    iff_chunk(&mut body, b"ID3 ", &id3v2(tags));
    let mut out = Vec::with_capacity(body.len() + 12);
    iff_chunk(&mut out, b"FRM8", &body);
    out
}

// ---- Ogg Opus -----------------------------------------------------------------------

struct OggWriter {
    out: Vec<u8>,
    serial: u32,
    seq: u32,
}

impl OggWriter {
    fn page(&mut self, packets: &[&[u8]], granule: u64, flags: u8) {
        let mut segments = Vec::new();
        for p in packets {
            let mut left = p.len();
            loop {
                let s = left.min(255);
                segments.push(s as u8);
                left -= s;
                if s < 255 {
                    break;
                }
            }
        }
        let start = self.out.len();
        self.out.extend_from_slice(b"OggS");
        self.out.push(0);
        self.out.push(flags);
        self.out.extend_from_slice(&granule.to_le_bytes());
        self.out.extend_from_slice(&self.serial.to_le_bytes());
        self.out.extend_from_slice(&self.seq.to_le_bytes());
        self.out.extend_from_slice(&[0; 4]);
        self.out.push(segments.len() as u8);
        self.out.extend_from_slice(&segments);
        for p in packets {
            self.out.extend_from_slice(p);
        }
        let crc = crc32_ogg(&self.out[start..]);
        self.out[start + 22..start + 26].copy_from_slice(&crc.to_le_bytes());
        self.seq += 1;
    }
}

/// Ogg Opus of silent 20 ms packets with the usual 312-sample pre-skip.
pub fn opus(secs: f64, tags: &Tags, seed: u64) -> Vec<u8> {
    const PRE_SKIP: u16 = 312;
    const FRAME: u64 = 960; // 20 ms at 48 kHz
    let mut w = OggWriter { out: Vec::new(), serial: (seed as u32) | 1, seq: 0 };

    let mut head = b"OpusHead".to_vec();
    head.push(1);
    head.push(2);
    head.extend_from_slice(&PRE_SKIP.to_le_bytes());
    head.extend_from_slice(&44_100u32.to_le_bytes());
    head.extend_from_slice(&0i16.to_le_bytes());
    head.push(0);
    w.page(&[&head], 0, 0x02);

    let mut opus_tags = b"OpusTags".to_vec();
    opus_tags.extend_from_slice(&vorbis_comment(tags));
    w.page(&[&opus_tags], 0, 0);

    let samples = (secs * 48_000.0) as u64 + PRE_SKIP as u64;
    let packets = samples.div_ceil(FRAME);
    // Silent CELT frame (mono-coded; decoders upmix); a few vary per file for identity.
    let mut rng = Rng::new(seed);
    let mut all: Vec<Vec<u8>> = (0..packets).map(|_| vec![0xF8, 0xFF, 0xFE]).collect();
    for p in all.iter_mut().take(8) {
        p.push(rng.next_u64() as u8);
    }
    let per_page = 50;
    let mut done = 0u64;
    for (i, chunk) in all.chunks(per_page).enumerate() {
        done += chunk.len() as u64;
        let last = (i + 1) * per_page >= all.len();
        let granule = if last { samples } else { done * FRAME };
        let refs: Vec<&[u8]> = chunk.iter().map(Vec::as_slice).collect();
        w.page(&refs, granule, if last { 0x04 } else { 0 });
    }
    w.out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn frame_numbers_use_utf8_coding() {
        let enc = |n| {
            let mut w = BitWriter::new();
            utf8_number(&mut w, n);
            w.finish()
        };
        assert_eq!(enc(0x7F), vec![0x7F]);
        assert_eq!(enc(0x80), vec![0xC2, 0x80]);
        assert_eq!(enc(0x800), vec![0xE0, 0xA0, 0x80]);
    }
}
