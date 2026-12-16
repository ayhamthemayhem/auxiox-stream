//! SCAN-003: encoder delay and padding for gapless playback.
//!
//! Values are stored as the number of samples (per channel) a decoder must *drop*
//! at the start (`delay`) and end (`padding`) of the decoded stream:
//! - MP3 (LAME/Info tag): LAME's encoder delay + 529 decoder delay, padding − 529
//!   (the convention used by ffmpeg and mpg123).
//! - AAC (iTunSMPB): delay and padding as written by iTunes.
//! - Opus: the `OpusHead` pre-skip (at 48 kHz); the end trim comes from the granule position.

use std::fs::File;
use std::io::{Read, Seek, SeekFrom};
use std::path::Path;

use auxiox_core::tags::RawTags;

const MP3_DECODER_DELAY: i64 = 529;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Gapless {
    pub delay: i64,
    pub padding: i64,
}

/// Gapless info for a file, if its format carries any.
pub fn read(path: &Path, container_ext: &str, raw_tags: &RawTags) -> Option<Gapless> {
    if let Some(g) = raw_tags.get("ITUNSMPB").and_then(|v| v.first()).and_then(|v| parse_itunsmpb(v)) {
        return Some(g);
    }
    match container_ext {
        "mp3" | "mp2" => File::open(path).ok().and_then(|mut f| lame_gapless(&mut f)),
        "opus" => {
            File::open(path).ok().and_then(|mut f| opus_pre_skip(&mut f)).map(|d| Gapless { delay: d, padding: 0 })
        }
        _ => None,
    }
}

/// `" 00000000 00000840 000001CA 00000000003F31F6 ..."` → delay 0x840, padding 0x1CA.
pub fn parse_itunsmpb(v: &str) -> Option<Gapless> {
    let mut it = v.split_whitespace();
    let _ = it.next()?;
    let delay = i64::from_str_radix(it.next()?, 16).ok()?;
    let padding = i64::from_str_radix(it.next()?, 16).ok()?;
    Some(Gapless { delay, padding })
}

fn lame_gapless<R: Read + Seek>(r: &mut R) -> Option<Gapless> {
    // Skip ID3v2.
    let mut h = [0u8; 10];
    r.read_exact(&mut h).ok()?;
    let mut pos = 0u64;
    if &h[0..3] == b"ID3" {
        let size = h[6..10].iter().fold(0u64, |acc, b| (acc << 7) | u64::from(b & 0x7f));
        pos = 10 + size + if h[5] & 0x10 != 0 { 10 } else { 0 };
    }
    // Find the first frame sync within a small window.
    r.seek(SeekFrom::Start(pos)).ok()?;
    let mut buf = vec![0u8; 8192];
    let n = r.read(&mut buf).ok()?;
    buf.truncate(n);
    let start = (0..buf.len().saturating_sub(4)).find(|&i| buf[i] == 0xFF && buf[i + 1] & 0xE0 == 0xE0)?;
    let b1 = buf[start + 1];
    let b3 = buf[start + 3];
    let version_bits = (b1 >> 3) & 0x03; // 3 = MPEG1, 2 = MPEG2, 0 = MPEG2.5
    let mono = (b3 >> 6) == 3;
    let side_info = match (version_bits == 3, mono) {
        (true, false) => 32,
        (true, true) => 17,
        (false, false) => 17,
        (false, true) => 9,
    };
    let xing = start + 4 + side_info;
    let tag = buf.get(xing..xing + 4)?;
    if tag != b"Xing" && tag != b"Info" {
        return None;
    }
    let flags = u32::from_be_bytes(buf.get(xing + 4..xing + 8)?.try_into().ok()?);
    let mut off = xing + 8;
    if flags & 0x1 != 0 {
        off += 4;
    }
    if flags & 0x2 != 0 {
        off += 4;
    }
    if flags & 0x4 != 0 {
        off += 100;
    }
    if flags & 0x8 != 0 {
        off += 4;
    }
    // LAME extension: 9-byte encoder string, delays at +21.
    let lame = buf.get(off..off + 24)?;
    if !(lame.starts_with(b"LAME")
        || lame.starts_with(b"Lavc")
        || lame.starts_with(b"Lavf")
        || lame.starts_with(b"L3.99"))
    {
        return None;
    }
    let d = &lame[21..24];
    let enc_delay = (i64::from(d[0]) << 4) | (i64::from(d[1]) >> 4);
    let enc_padding = ((i64::from(d[1]) & 0x0F) << 8) | i64::from(d[2]);
    Some(Gapless { delay: enc_delay + MP3_DECODER_DELAY, padding: (enc_padding - MP3_DECODER_DELAY).max(0) })
}

fn opus_pre_skip<R: Read + Seek>(r: &mut R) -> Option<i64> {
    let mut h = [0u8; 27];
    r.read_exact(&mut h).ok()?;
    if &h[0..4] != b"OggS" {
        return None;
    }
    let nseg = h[26] as usize;
    let mut segs = vec![0u8; nseg];
    r.read_exact(&mut segs).ok()?;
    let mut head = [0u8; 19];
    r.read_exact(&mut head).ok()?;
    if &head[0..8] != b"OpusHead" {
        return None;
    }
    Some(i64::from(u16::from_le_bytes([head[10], head[11]])))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Cursor;

    #[test]
    fn itunsmpb() {
        let g = parse_itunsmpb(" 00000000 00000840 000001CA 00000000003F31F6 00000000 00000000").unwrap();
        assert_eq!(g, Gapless { delay: 0x840, padding: 0x1CA });
        assert!(parse_itunsmpb("garbage").is_none());
    }

    #[test]
    fn lame_header() {
        // MPEG1 Layer III, 128 kbps, 44.1 kHz, joint stereo.
        let mut f = vec![0xFF, 0xFB, 0x90, 0x44];
        f.extend_from_slice(&[0u8; 32]); // side info
        f.extend_from_slice(b"Info");
        f.extend_from_slice(&0x0Fu32.to_be_bytes()); // frames, bytes, toc, quality
        f.extend_from_slice(&[0u8; 4 + 4 + 100 + 4]);
        let mut lame = b"LAME3.100".to_vec();
        lame.extend_from_slice(&[0u8; 12]);
        // delay 576 (0x240), padding 1152 (0x480): 24 00 04 80 -> 0x24, 0x04, 0x80
        lame.extend_from_slice(&[0x24, 0x04, 0x80]);
        f.extend_from_slice(&lame);
        f.resize(f.len() + 400, 0);
        let g = lame_gapless(&mut Cursor::new(f)).unwrap();
        assert_eq!(g, Gapless { delay: 576 + 529, padding: 1152 - 529 });
    }

    #[test]
    fn opus_head() {
        let mut v = b"OggS".to_vec();
        v.extend_from_slice(&[0, 2]);
        v.extend_from_slice(&[0u8; 20]);
        v.push(1); // one segment
        v.push(19);
        v.extend_from_slice(b"OpusHead");
        v.extend_from_slice(&[1, 2]);
        v.extend_from_slice(&312u16.to_le_bytes());
        v.extend_from_slice(&[0u8; 7]);
        assert_eq!(opus_pre_skip(&mut Cursor::new(v)), Some(312));
    }
}
