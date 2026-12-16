//! Job kinds and lanes of the persistent queue (ARCH-002).

/// Scan the library (payload: [`ScanPayload`]).
pub const SCAN: &str = "library.scan";
/// Loudness + Chromaprint analysis of pending files (SCAN-007).
pub const ANALYZE: &str = "library.analyze";

/// Lanes run independently; each has its own concurrency.
pub mod lane {
    pub const SCAN: &str = "scan";
    pub const ANALYSIS: &str = "analysis";
}

#[derive(Debug, Clone, Default, serde::Serialize, serde::Deserialize)]
pub struct ScanPayload {
    /// Re-read every file and rebuild every album.
    #[serde(default)]
    pub force: bool,
    /// Only these folders (watcher); empty means the whole library.
    #[serde(default)]
    pub only: Vec<String>,
}
