//! Whether the configured ffmpeg runs (SCAN-007). The analysis pass needs it for the
//! formats symphonia cannot decode (Opus, DSD, WavPack, APE, Musepack), and streaming will
//! need it to transcode. The server checks it at startup and before scans and analysis.

use std::io::Read;
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

/// What running `<path> -version` showed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Ffmpeg {
    /// The configured command or path (`transcode.ffmpeg_path`).
    pub path: String,
    /// The version it reports ("7.1.1"), when it ran.
    pub version: Option<String>,
    /// Why it did not run, when it did not.
    pub error: Option<String>,
}

impl Ffmpeg {
    pub fn available(&self) -> bool {
        self.version.is_some()
    }
}

/// Runs `<path> -version` and reads the version from its first line. Gives up after 5 s.
pub fn probe(path: &str) -> Ffmpeg {
    probe_within(path, Duration::from_secs(5))
}

fn probe_within(path: &str, timeout: Duration) -> Ffmpeg {
    let fail = |error: String| Ffmpeg { path: path.to_owned(), version: None, error: Some(error) };
    let mut child = match Command::new(path)
        .arg("-version")
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
    {
        Ok(child) => child,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return fail("not found".into()),
        Err(e) => return fail(e.to_string()),
    };
    // `-version` prints a few hundred bytes, well within a pipe's buffer, so waiting for
    // the exit before reading cannot block it.
    let deadline = Instant::now() + timeout;
    let status = loop {
        match child.try_wait() {
            Ok(Some(status)) => break status,
            Ok(None) if Instant::now() < deadline => std::thread::sleep(Duration::from_millis(10)),
            Ok(None) => {
                let _ = child.kill();
                let _ = child.wait();
                return fail(format!("no answer within {} s", timeout.as_secs_f32()));
            }
            Err(e) => return fail(e.to_string()),
        }
    };
    let mut out = String::new();
    if let Some(mut stdout) = child.stdout.take() {
        let _ = stdout.read_to_string(&mut out);
    }
    if !status.success() {
        return fail(format!("exited with {status}"));
    }
    match parse_version(&out) {
        Some(version) => Ffmpeg { path: path.to_owned(), version: Some(version), error: None },
        None => fail("does not look like ffmpeg: no version line".into()),
    }
}

/// "ffmpeg version 7.1.1 Copyright (c) …" → "7.1.1".
fn parse_version(out: &str) -> Option<String> {
    let rest = out.lines().next()?.trim().strip_prefix("ffmpeg version ")?;
    rest.split_whitespace().next().map(str::to_owned)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_the_version_line() {
        assert_eq!(parse_version("ffmpeg version 7.1.1 Copyright (c) 2000-2025\nbuilt with").as_deref(), Some("7.1.1"));
        assert_eq!(parse_version("ffmpeg version n6.1-12-gabc Copyright").as_deref(), Some("n6.1-12-gabc"));
        assert_eq!(parse_version("ffprobe version 7.1"), None);
        assert_eq!(parse_version(""), None);
    }

    #[test]
    fn a_missing_ffmpeg_says_so() {
        let f = probe("/nonexistent/auxiox-test/ffmpeg");
        assert!(!f.available());
        assert_eq!(f.error.as_deref(), Some("not found"));
        assert_eq!(f.path, "/nonexistent/auxiox-test/ffmpeg");
    }

    #[cfg(unix)]
    fn script(dir: &std::path::Path, body: &str) -> String {
        use std::os::unix::fs::PermissionsExt;
        let path = dir.join("ffmpeg");
        std::fs::write(&path, format!("#!/bin/sh\n{body}\n")).unwrap();
        std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o755)).unwrap();
        path.to_string_lossy().into_owned()
    }

    /// Runs a script just written. Another test thread forking at that moment can briefly
    /// hold the file open for writing ("Text file busy" on Linux): try again then.
    #[cfg(unix)]
    fn probe_script(path: &str, timeout: Duration) -> Ffmpeg {
        for _ in 0..50 {
            let f = probe_within(path, timeout);
            if !f.error.as_deref().is_some_and(|e| e.contains("os error 26")) {
                return f;
            }
            std::thread::sleep(Duration::from_millis(20));
        }
        panic!("{path} stayed busy");
    }

    #[cfg(unix)]
    #[test]
    fn a_working_ffmpeg_reports_its_version() {
        let dir = tempfile::tempdir().unwrap();
        let ok = script(dir.path(), "echo 'ffmpeg version 9.1 Copyright (c) 2000-2026 the FFmpeg developers'");
        assert_eq!(probe_script(&ok, Duration::from_secs(5)).version.as_deref(), Some("9.1"));
    }

    #[cfg(unix)]
    #[test]
    fn a_broken_or_hanging_ffmpeg_is_unavailable() {
        let dir = tempfile::tempdir().unwrap();
        let broken = script(dir.path(), "exit 3");
        assert!(probe_script(&broken, Duration::from_secs(5)).error.unwrap().starts_with("exited with"));
        let other = tempfile::tempdir().unwrap();
        let hangs = script(other.path(), "sleep 5");
        let f = probe_script(&hangs, Duration::from_millis(200));
        assert_eq!((f.available(), f.error.as_deref()), (false, Some("no answer within 0.2 s")));
    }
}
