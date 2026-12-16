//! ID-002 file identity: xxh3-128 over the first and last 64 KiB of the *audio payload*
//! plus the payload length. Tags are excluded, so editing tags (ID-003) or writing tags
//! back (TAGW-005) never changes a file's fingerprint. See docs/decisions/0001.
//!
//! The payload is found per container: FLAC frames after the metadata blocks, MP4 `mdat`,
//! WAV `data`, AIFF `SSND`, DSF `data`, DFF `DSD `; Ogg uses page bodies of audio pages
//! (page headers carry sequence numbers that change when tags grow). Everything else
//! (MP3, AAC, WavPack, APE, MPC) is the file minus leading ID3v2 and trailing
//! ID3v1/APEv2/Lyrics3 tags.

use std::fs::File;
use std::io::{self, Read, Seek, SeekFrom};
use std::path::Path;

use xxhash_rust::xxh3::Xxh3;

const EDGE: u64 = 64 * 1024;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Fingerprint {
    /// 32 hex characters.
    pub hash: String,
    pub payload_size: u64,
}

/// Container families that need their own payload rules.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Container {
    Flac,
    Mp4,
    Wav,
    Aiff,
    Dsf,
    Dff,
    Ogg,
    /// MP3, ADTS AAC, WavPack, APE, Musepack, unknown.
    Raw,
}

impl Container {
    pub fn from_extension(ext: &str) -> Self {
        match ext.to_ascii_lowercase().as_str() {
            "flac" => Container::Flac,
            "m4a" | "m4b" | "mp4" | "alac" => Container::Mp4,
            "wav" | "wave" => Container::Wav,
            "aif" | "aiff" | "aifc" => Container::Aiff,
            "dsf" => Container::Dsf,
            "dff" => Container::Dff,
            "ogg" | "oga" | "opus" | "spx" => Container::Ogg,
            _ => Container::Raw,
        }
    }
}

pub fn fingerprint_path(path: &Path) -> io::Result<Fingerprint> {
    let ext = path.extension().and_then(|e| e.to_str()).unwrap_or("");
    let mut f = File::open(path)?;
    fingerprint(&mut f, Container::from_extension(ext))
}

pub fn fingerprint<R: Read + Seek>(r: &mut R, container: Container) -> io::Result<Fingerprint> {
    let len = r.seek(SeekFrom::End(0))?;
    if container == Container::Ogg
        && let Some(fp) = ogg_fingerprint(r, len)?
    {
        return Ok(fp);
    }
    let (start, end) = match payload_range(r, len, container) {
        Ok(Some(range)) if range.0 < range.1 && range.1 <= len => range,
        // Unparseable container: fall back to the whole file minus common tags.
        _ => raw_range(r, len)?,
    };
    hash_range(r, start, end)
}

fn hash_range<R: Read + Seek>(r: &mut R, start: u64, end: u64) -> io::Result<Fingerprint> {
    let size = end.saturating_sub(start);
    let mut h = Xxh3::new();
    if size <= 2 * EDGE {
        r.seek(SeekFrom::Start(start))?;
        copy_into(r, size, &mut h)?;
    } else {
        r.seek(SeekFrom::Start(start))?;
        copy_into(r, EDGE, &mut h)?;
        r.seek(SeekFrom::Start(end - EDGE))?;
        copy_into(r, EDGE, &mut h)?;
    }
    h.update(&size.to_le_bytes());
    Ok(Fingerprint { hash: format!("{:032x}", h.digest128()), payload_size: size })
}

fn copy_into<R: Read>(r: &mut R, mut n: u64, h: &mut Xxh3) -> io::Result<()> {
    let mut buf = vec![0u8; 16 * 1024];
    while n > 0 {
        let want = n.min(buf.len() as u64) as usize;
        let got = r.read(&mut buf[..want])?;
        if got == 0 {
            break;
        }
        h.update(&buf[..got]);
        n -= got as u64;
    }
    Ok(())
}

fn read_exact_at<R: Read + Seek>(r: &mut R, pos: u64, buf: &mut [u8]) -> io::Result<bool> {
    r.seek(SeekFrom::Start(pos))?;
    match r.read_exact(buf) {
        Ok(()) => Ok(true),
        Err(e) if e.kind() == io::ErrorKind::UnexpectedEof => Ok(false),
        Err(e) => Err(e),
    }
}

/// Size of a leading ID3v2 tag (0 if none).
fn id3v2_size<R: Read + Seek>(r: &mut R, at: u64) -> io::Result<u64> {
    let mut h = [0u8; 10];
    if !read_exact_at(r, at, &mut h)? || &h[0..3] != b"ID3" {
        return Ok(0);
    }
    let size = h[6..10].iter().fold(0u64, |acc, b| (acc << 7) | u64::from(b & 0x7f));
    let footer = if h[5] & 0x10 != 0 { 10 } else { 0 };
    Ok(10 + size + footer)
}

/// Start of trailing tags (ID3v1, Lyrics3v2, APEv2), i.e. the end of the audio.
fn trailing_tags_start<R: Read + Seek>(r: &mut R, len: u64) -> io::Result<u64> {
    let mut end = len;
    // Loop because the order of APEv2 / Lyrics3 / ID3v1 varies.
    for _ in 0..3 {
        let before = end;
        if end >= 128 {
            let mut t = [0u8; 3];
            if read_exact_at(r, end - 128, &mut t)? && &t == b"TAG" {
                end -= 128;
            }
        }
        if end >= 15 {
            let mut t = [0u8; 15];
            if read_exact_at(r, end - 15, &mut t)? && &t[6..15] == b"LYRICS200" {
                let size: u64 = std::str::from_utf8(&t[0..6]).ok().and_then(|s| s.parse().ok()).unwrap_or(0);
                if size + 15 <= end {
                    end -= size + 15;
                }
            }
        }
        if end >= 32 {
            let mut t = [0u8; 32];
            if read_exact_at(r, end - 32, &mut t)? && &t[0..8] == b"APETAGEX" {
                let size = u64::from(u32::from_le_bytes([t[12], t[13], t[14], t[15]]));
                let flags = u32::from_le_bytes([t[20], t[21], t[22], t[23]]);
                let header = if flags & 0x8000_0000 != 0 { 32 } else { 0 };
                if size + header <= end {
                    end -= size + header;
                }
            }
        }
        if end == before {
            break;
        }
    }
    Ok(end)
}

fn raw_range<R: Read + Seek>(r: &mut R, len: u64) -> io::Result<(u64, u64)> {
    let start = id3v2_size(r, 0)?.min(len);
    let end = trailing_tags_start(r, len)?.max(start);
    Ok((start, end))
}

fn payload_range<R: Read + Seek>(r: &mut R, len: u64, c: Container) -> io::Result<Option<(u64, u64)>> {
    match c {
        Container::Flac => flac_range(r, len),
        Container::Mp4 => mp4_range(r, len),
        Container::Wav => riff_range(r, len),
        Container::Aiff => aiff_range(r, len),
        Container::Dsf => dsf_range(r, len),
        Container::Dff => dff_range(r, len),
        Container::Ogg | Container::Raw => raw_range(r, len).map(Some),
    }
}

fn flac_range<R: Read + Seek>(r: &mut R, len: u64) -> io::Result<Option<(u64, u64)>> {
    let mut pos = id3v2_size(r, 0)?;
    let mut magic = [0u8; 4];
    if !read_exact_at(r, pos, &mut magic)? || &magic != b"fLaC" {
        return Ok(None);
    }
    pos += 4;
    loop {
        let mut h = [0u8; 4];
        if !read_exact_at(r, pos, &mut h)? {
            return Ok(None);
        }
        let last = h[0] & 0x80 != 0;
        let size = u64::from(u32::from_be_bytes([0, h[1], h[2], h[3]]));
        pos += 4 + size;
        if last || pos >= len {
            break;
        }
    }
    let end = trailing_tags_start(r, len)?;
    Ok(Some((pos.min(end), end)))
}

/// First top-level `mdat` box.
fn mp4_range<R: Read + Seek>(r: &mut R, len: u64) -> io::Result<Option<(u64, u64)>> {
    let mut pos = 0u64;
    while pos + 8 <= len {
        let mut h = [0u8; 16];
        if !read_exact_at(r, pos, &mut h[..8])? {
            break;
        }
        let mut size = u64::from(u32::from_be_bytes([h[0], h[1], h[2], h[3]]));
        let kind = [h[4], h[5], h[6], h[7]];
        let mut header = 8u64;
        if size == 1 {
            if !read_exact_at(r, pos + 8, &mut h[8..16])? {
                break;
            }
            size = u64::from_be_bytes([h[8], h[9], h[10], h[11], h[12], h[13], h[14], h[15]]);
            header = 16;
        } else if size == 0 {
            size = len - pos;
        }
        if size < header {
            break;
        }
        if &kind == b"mdat" {
            return Ok(Some((pos + header, (pos + size).min(len))));
        }
        pos += size;
    }
    Ok(None)
}

/// RIFF/RF64 WAV `data` chunk.
fn riff_range<R: Read + Seek>(r: &mut R, len: u64) -> io::Result<Option<(u64, u64)>> {
    let mut h = [0u8; 12];
    if !read_exact_at(r, 0, &mut h)? || !(&h[0..4] == b"RIFF" || &h[0..4] == b"RF64") || &h[8..12] != b"WAVE" {
        return Ok(None);
    }
    let rf64 = &h[0..4] == b"RF64";
    let mut ds64_data: Option<u64> = None;
    let mut pos = 12u64;
    while pos + 8 <= len {
        let mut c = [0u8; 8];
        if !read_exact_at(r, pos, &mut c)? {
            break;
        }
        let size = u64::from(u32::from_le_bytes([c[4], c[5], c[6], c[7]]));
        if rf64 && &c[0..4] == b"ds64" {
            let mut d = [0u8; 16];
            if read_exact_at(r, pos + 8, &mut d)? {
                ds64_data = Some(u64::from_le_bytes([d[8], d[9], d[10], d[11], d[12], d[13], d[14], d[15]]));
            }
        }
        if &c[0..4] == b"data" {
            let size = if size == 0xFFFF_FFFF { ds64_data.unwrap_or(len - pos - 8) } else { size };
            return Ok(Some((pos + 8, (pos + 8 + size).min(len))));
        }
        pos += 8 + size + (size & 1);
    }
    Ok(None)
}

/// AIFF/AIFC `SSND` chunk (big-endian sizes).
fn aiff_range<R: Read + Seek>(r: &mut R, len: u64) -> io::Result<Option<(u64, u64)>> {
    let mut h = [0u8; 12];
    if !read_exact_at(r, 0, &mut h)? || &h[0..4] != b"FORM" {
        return Ok(None);
    }
    let mut pos = 12u64;
    while pos + 8 <= len {
        let mut c = [0u8; 8];
        if !read_exact_at(r, pos, &mut c)? {
            break;
        }
        let size = u64::from(u32::from_be_bytes([c[4], c[5], c[6], c[7]]));
        if &c[0..4] == b"SSND" {
            return Ok(Some((pos + 8, (pos + 8 + size).min(len))));
        }
        pos += 8 + size + (size & 1);
    }
    Ok(None)
}

/// DSF: `DSD ` (28 bytes), `fmt `, then `data` with an 8-byte little-endian size.
fn dsf_range<R: Read + Seek>(r: &mut R, len: u64) -> io::Result<Option<(u64, u64)>> {
    let mut pos = 0u64;
    for _ in 0..4 {
        let mut c = [0u8; 12];
        if !read_exact_at(r, pos, &mut c)? {
            return Ok(None);
        }
        let size = u64::from_le_bytes([c[4], c[5], c[6], c[7], c[8], c[9], c[10], c[11]]);
        if &c[0..4] == b"data" {
            return Ok(Some((pos + 12, (pos + size).min(len))));
        }
        if size < 12 {
            return Ok(None);
        }
        pos += size;
    }
    Ok(None)
}

/// DFF (DSDIFF): `FRM8` form with 8-byte big-endian chunk sizes; audio in `DSD ` or `DST `.
fn dff_range<R: Read + Seek>(r: &mut R, len: u64) -> io::Result<Option<(u64, u64)>> {
    let mut h = [0u8; 16];
    if !read_exact_at(r, 0, &mut h)? || &h[0..4] != b"FRM8" || &h[12..16] != b"DSD " {
        return Ok(None);
    }
    let mut pos = 16u64;
    while pos + 12 <= len {
        let mut c = [0u8; 12];
        if !read_exact_at(r, pos, &mut c)? {
            break;
        }
        let size = u64::from_be_bytes([c[4], c[5], c[6], c[7], c[8], c[9], c[10], c[11]]);
        if &c[0..4] == b"DSD " || &c[0..4] == b"DST " {
            return Ok(Some((pos + 12, (pos + 12 + size).min(len))));
        }
        pos += 12 + size + (size & 1);
    }
    Ok(None)
}

// -----------------------------------------------------------------------------------------
// Ogg: hash the bodies of audio pages (granule position != 0), skipping page headers.
// -----------------------------------------------------------------------------------------

struct OggPage {
    offset: u64,
    header_len: u64,
    body_len: u64,
    granule: u64,
}

fn parse_ogg_page<R: Read + Seek>(r: &mut R, offset: u64) -> io::Result<Option<OggPage>> {
    let mut h = [0u8; 27];
    if !read_exact_at(r, offset, &mut h)? || &h[0..4] != b"OggS" || h[4] != 0 {
        return Ok(None);
    }
    let granule = u64::from_le_bytes([h[6], h[7], h[8], h[9], h[10], h[11], h[12], h[13]]);
    let nseg = h[26] as usize;
    let mut segs = vec![0u8; nseg];
    if !read_exact_at(r, offset + 27, &mut segs)? {
        return Ok(None);
    }
    let body_len: u64 = segs.iter().map(|&s| u64::from(s)).sum();
    Ok(Some(OggPage { offset, header_len: 27 + nseg as u64, body_len, granule }))
}

fn ogg_fingerprint<R: Read + Seek>(r: &mut R, len: u64) -> io::Result<Option<Fingerprint>> {
    // Walk from the start to the first audio page.
    let mut pos = 0u64;
    let first_audio = loop {
        let Some(p) = parse_ogg_page(r, pos)? else { return Ok(None) };
        if p.granule != 0 && p.granule != u64::MAX {
            break p.offset;
        }
        pos = p.offset + p.header_len + p.body_len;
        if pos >= len {
            return Ok(None);
        }
    };
    let payload_size = len - first_audio;
    let mut h = Xxh3::new();

    // Head: bodies of pages from the first audio page until EDGE bytes are hashed.
    let mut hashed = 0u64;
    let mut pos = first_audio;
    while hashed < EDGE && pos < len {
        let Some(p) = parse_ogg_page(r, pos)? else { break };
        let take = p.body_len.min(EDGE - hashed);
        r.seek(SeekFrom::Start(p.offset + p.header_len))?;
        copy_into(r, take, &mut h)?;
        hashed += take;
        pos = p.offset + p.header_len + p.body_len;
    }

    // Tail: page bodies from the first page found in the last ~2*EDGE bytes, last EDGE of them.
    let window_start = len.saturating_sub(2 * EDGE).max(first_audio);
    let mut window = vec![0u8; (len - window_start) as usize];
    read_exact_at(r, window_start, &mut window)?;
    let mut bodies: Vec<(u64, u64)> = Vec::new();
    let mut i = 0usize;
    while i + 4 <= window.len() {
        if &window[i..i + 4] == b"OggS"
            && let Some(p) = parse_ogg_page(r, window_start + i as u64)?
            && p.offset + p.header_len + p.body_len <= len
        {
            if p.granule != 0 {
                bodies.push((p.offset + p.header_len, p.body_len));
            }
            i += (p.header_len + p.body_len) as usize;
            continue;
        }
        i += 1;
    }
    let total: u64 = bodies.iter().map(|b| b.1).sum();
    let mut skip = total.saturating_sub(EDGE);
    for (start, blen) in bodies {
        if skip >= blen {
            skip -= blen;
            continue;
        }
        r.seek(SeekFrom::Start(start + skip))?;
        copy_into(r, blen - skip, &mut h)?;
        skip = 0;
    }
    h.update(&payload_size.to_le_bytes());
    Ok(Some(Fingerprint { hash: format!("{:032x}", h.digest128()), payload_size }))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Cursor;

    fn flac_with_tags(comment: &[u8], audio: &[u8]) -> Vec<u8> {
        let mut v = b"fLaC".to_vec();
        // STREAMINFO (34 bytes), not last
        v.extend_from_slice(&[0x00, 0, 0, 34]);
        v.extend_from_slice(&[7u8; 34]);
        // VORBIS_COMMENT, last
        let n = comment.len() as u32;
        v.extend_from_slice(&[0x84, (n >> 16) as u8, (n >> 8) as u8, n as u8]);
        v.extend_from_slice(comment);
        v.extend_from_slice(audio);
        v
    }

    #[test]
    fn flac_fingerprint_ignores_tags() {
        let audio: Vec<u8> = (0..300_000u32).map(|i| (i % 251) as u8).collect();
        let a = flac_with_tags(b"short", &audio);
        let b = flac_with_tags(b"a much longer comment block after a tag edit", &audio);
        let fa = fingerprint(&mut Cursor::new(a), Container::Flac).unwrap();
        let fb = fingerprint(&mut Cursor::new(b), Container::Flac).unwrap();
        assert_eq!(fa, fb);
        assert_eq!(fa.payload_size, audio.len() as u64);

        let mut other = audio.clone();
        other[299_999] ^= 1;
        let fc = fingerprint(&mut Cursor::new(flac_with_tags(b"short", &other)), Container::Flac).unwrap();
        assert_ne!(fa, fc, "changed audio changes the fingerprint");
    }

    #[test]
    fn mp3_fingerprint_ignores_id3_tags() {
        let audio: Vec<u8> = (0..1000u32).map(|i| (i * 7 % 256) as u8).collect();
        let mut with_tags = Vec::new();
        // ID3v2 header, 20-byte body
        with_tags.extend_from_slice(&[b'I', b'D', b'3', 4, 0, 0, 0, 0, 0, 20]);
        with_tags.extend_from_slice(&[1u8; 20]);
        with_tags.extend_from_slice(&audio);
        let mut v1 = b"TAG".to_vec();
        v1.resize(128, b' ');
        with_tags.extend_from_slice(&v1);
        let fa = fingerprint(&mut Cursor::new(audio.clone()), Container::Raw).unwrap();
        let fb = fingerprint(&mut Cursor::new(with_tags), Container::Raw).unwrap();
        assert_eq!(fa, fb);
    }

    #[test]
    fn wav_data_chunk() {
        let mut v = b"RIFF\0\0\0\0WAVE".to_vec();
        v.extend_from_slice(b"fmt \x10\0\0\0");
        v.extend_from_slice(&[0u8; 16]);
        v.extend_from_slice(b"data\x04\0\0\0");
        v.extend_from_slice(&[1, 2, 3, 4]);
        v.extend_from_slice(b"LIST\x02\0\0\0ab");
        let mut c = Cursor::new(v);
        let len = c.seek(SeekFrom::End(0)).unwrap();
        assert_eq!(riff_range(&mut c, len).unwrap(), Some((44, 48)));
    }
}
