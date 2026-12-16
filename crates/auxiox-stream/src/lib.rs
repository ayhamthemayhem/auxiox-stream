//! STR-001 for the original file: byte ranges, entity tags and conditional requests.
//!
//! Transcoding profiles, the transcode cache and loudness headers (STR-002..005) come with
//! playback (M3); until then only `profile=original` is served.

use std::io::SeekFrom;
use std::path::Path;

use tokio::fs::File;
use tokio::io::{AsyncReadExt, AsyncSeekExt, Take};

/// What a `Range` header asks for, for a body of `len` bytes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Range {
    /// No usable range: send the whole body (also for several ranges, which a server may
    /// answer with the full representation).
    Full,
    /// One range, `start..=end`.
    Partial { start: u64, end: u64 },
    /// The range lies outside the body: 416.
    Unsatisfiable,
}

impl Range {
    /// Parses a `Range` header value (RFC 9110 §14.2) for a body of `len` bytes.
    pub fn parse(header: &str, len: u64) -> Range {
        let Some(spec) = header.trim().strip_prefix("bytes=") else {
            return Range::Full;
        };
        if spec.contains(',') {
            return Range::Full;
        }
        let Some((first, last)) = spec.trim().split_once('-') else {
            return Range::Full;
        };
        let (first, last) = (first.trim(), last.trim());
        let num =
            |s: &str| (!s.is_empty() && s.bytes().all(|b| b.is_ascii_digit())).then(|| s.parse::<u64>().ok()).flatten();
        match (first.is_empty(), last.is_empty()) {
            // bytes=-N: the last N bytes.
            (true, false) => match num(last) {
                Some(0) => Range::Unsatisfiable,
                Some(_) if len == 0 => Range::Unsatisfiable,
                Some(n) => Range::Partial { start: len.saturating_sub(n), end: len - 1 },
                None => Range::Full,
            },
            // bytes=N-: from N to the end.
            (false, true) => match num(first) {
                Some(start) if start < len => Range::Partial { start, end: len - 1 },
                Some(_) => Range::Unsatisfiable,
                None => Range::Full,
            },
            (false, false) => match (num(first), num(last)) {
                (Some(start), Some(end)) if start <= end => {
                    if start >= len {
                        Range::Unsatisfiable
                    } else {
                        Range::Partial { start, end: end.min(len - 1) }
                    }
                }
                // A last position before the first one makes the header invalid: ignore it.
                _ => Range::Full,
            },
            (true, true) => Range::Full,
        }
    }
}

/// A strong entity tag for a file: its ID with the size and modification time, which change
/// whenever its bytes do.
pub fn etag(file_id: &str, size: u64, mtime_ns: i128) -> String {
    format!("\"{file_id}-{size:x}-{mtime_ns:x}\"")
}

/// `If-None-Match` (weak comparison): true when the client's copy is current (304).
pub fn none_match_hits(header: &str, etag: &str) -> bool {
    let bare = |t: &str| t.trim().trim_start_matches("W/").to_owned();
    header.trim() == "*" || header.split(',').any(|t| bare(t) == bare(etag))
}

/// `If-Range` (strong comparison): true when the range may be served. A date validator never
/// matches, since files carry entity tags; the client then gets the whole body.
pub fn if_range_holds(header: &str, etag: &str) -> bool {
    let h = header.trim();
    !h.starts_with("W/") && h == etag
}

/// The media type for a container (the file extension the scanner recorded).
pub fn content_type(container: &str) -> &'static str {
    match container.to_ascii_lowercase().as_str() {
        "flac" => "audio/flac",
        "mp3" => "audio/mpeg",
        "m4a" | "m4b" | "mp4" | "alac" | "aac" => "audio/mp4",
        "ogg" | "oga" | "opus" => "audio/ogg",
        "wav" => "audio/wav",
        "aif" | "aiff" | "aifc" => "audio/aiff",
        "wv" => "audio/x-wavpack",
        "ape" => "audio/x-ape",
        "dsf" => "audio/x-dsf",
        "dff" => "audio/x-dff",
        "wma" => "audio/x-ms-wma",
        _ => "application/octet-stream",
    }
}

/// An opened original file and the facts its response needs.
#[derive(Debug)]
pub struct Original {
    pub file: File,
    pub len: u64,
    pub mtime_ns: i128,
}

impl Original {
    pub async fn open(path: &Path) -> std::io::Result<Original> {
        let file = File::open(path).await?;
        let meta = file.metadata().await?;
        if !meta.is_file() {
            return Err(std::io::Error::new(std::io::ErrorKind::NotFound, "not a file"));
        }
        let mtime_ns = meta
            .modified()
            .ok()
            .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
            .map_or(0, |d| d.as_nanos() as i128);
        Ok(Original { file, len: meta.len(), mtime_ns })
    }

    /// The bytes `start..=end`.
    pub async fn slice(mut self, start: u64, end: u64) -> std::io::Result<Take<File>> {
        self.file.seek(SeekFrom::Start(start)).await?;
        Ok(self.file.take(end - start + 1))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ranges() {
        let p = |h| Range::parse(h, 1000);
        assert_eq!(p("bytes=0-99"), Range::Partial { start: 0, end: 99 });
        assert_eq!(p("bytes=900-"), Range::Partial { start: 900, end: 999 });
        assert_eq!(p("bytes=-100"), Range::Partial { start: 900, end: 999 });
        assert_eq!(p("bytes=-5000"), Range::Partial { start: 0, end: 999 });
        assert_eq!(p("bytes=500-5000"), Range::Partial { start: 500, end: 999 });
        assert_eq!(p("bytes=999-999"), Range::Partial { start: 999, end: 999 });
        assert_eq!(p("bytes=1000-"), Range::Unsatisfiable);
        assert_eq!(p("bytes=1000-1100"), Range::Unsatisfiable);
        assert_eq!(p("bytes=-0"), Range::Unsatisfiable);
        // Ignored: invalid, other units, several ranges.
        assert_eq!(p("bytes=99-0"), Range::Full);
        assert_eq!(p("bytes=a-b"), Range::Full);
        assert_eq!(p("bytes=-"), Range::Full);
        assert_eq!(p("items=0-1"), Range::Full);
        assert_eq!(p("bytes=0-1,5-6"), Range::Full);
        assert_eq!(p("bytes=+1-2"), Range::Full);
        assert_eq!(Range::parse("bytes=-10", 0), Range::Unsatisfiable);
        assert_eq!(Range::parse("bytes=0-", 0), Range::Unsatisfiable);
    }

    #[test]
    fn validators() {
        let tag = etag("01J", 255, 16);
        assert_eq!(tag, "\"01J-ff-10\"");
        assert!(none_match_hits(&tag, &tag));
        assert!(none_match_hits(&format!("\"x\", W/{tag}"), &tag));
        assert!(none_match_hits("*", &tag));
        assert!(!none_match_hits("\"x\"", &tag));
        assert!(if_range_holds(&tag, &tag));
        assert!(!if_range_holds(&format!("W/{tag}"), &tag));
        assert!(!if_range_holds("Wed, 21 Oct 2015 07:28:00 GMT", &tag));
    }

    #[test]
    fn media_types() {
        assert_eq!(content_type("FLAC"), "audio/flac");
        assert_eq!(content_type("m4a"), "audio/mp4");
        assert_eq!(content_type("dsf"), "audio/x-dsf");
        assert_eq!(content_type("xyz"), "application/octet-stream");
    }

    #[tokio::test]
    async fn slices() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("a.flac");
        std::fs::write(&path, b"0123456789").unwrap();
        let o = Original::open(&path).await.unwrap();
        assert_eq!(o.len, 10);
        let mut s = String::new();
        o.slice(3, 6).await.unwrap().read_to_string(&mut s).await.unwrap();
        assert_eq!(s, "3456");
        assert!(Original::open(dir.path()).await.is_err());
    }
}
