//! External tools the server runs: ffmpeg (SCAN-007). Checked at startup and again before
//! each scan and analysis pass, so installing it while the server runs is noticed.

use std::sync::RwLock;

use auxiox_api::FfmpegStatus;
use auxiox_scanner::ffmpeg::{self, Ffmpeg};
use tracing::{info, warn};

pub struct Tools {
    ffmpeg_path: String,
    ffmpeg: RwLock<Option<Ffmpeg>>,
}

impl Tools {
    pub fn new(ffmpeg_path: String) -> Tools {
        Tools { ffmpeg_path, ffmpeg: RwLock::new(None) }
    }

    /// Runs ffmpeg once more and returns what it showed. Logs the first result and every
    /// change: a warning when it is missing, since some formats then cannot be analysed.
    pub async fn check_ffmpeg(&self) -> Ffmpeg {
        let path = self.ffmpeg_path.clone();
        let found = tokio::task::spawn_blocking(move || ffmpeg::probe(&path)).await.unwrap_or_else(|e| Ffmpeg {
            path: self.ffmpeg_path.clone(),
            version: None,
            error: Some(e.to_string()),
        });
        let previous = match self.ffmpeg.write() {
            Ok(mut last) => last.replace(found.clone()),
            Err(_) => None,
        };
        if previous.as_ref() != Some(&found) {
            log(&found);
        }
        found
    }

    pub fn ffmpeg_status(&self) -> Option<FfmpegStatus> {
        let last = self.ffmpeg.read().ok()?.clone()?;
        Some(FfmpegStatus { path: last.path, version: last.version, error: last.error })
    }
}

fn log(f: &Ffmpeg) {
    match &f.version {
        Some(version) => info!(path = %f.path, version = %version, "ffmpeg found"),
        None => warn!(
            path = %f.path,
            error = f.error.as_deref().unwrap_or("unknown"),
            "ffmpeg is not available: Opus, DSD, WavPack, APE and Musepack files cannot be analysed until it is. \
             Install ffmpeg, or set transcode.ffmpeg_path to its full path; files that failed are analysed again \
             at the next scan"
        ),
    }
}
