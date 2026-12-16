//! Job kinds and lanes of the persistent queue (ARCH-002).

/// Scan the library (payload: [`ScanPayload`]).
pub const SCAN: &str = "library.scan";
/// Loudness + Chromaprint analysis of pending files (SCAN-007).
pub const ANALYZE: &str = "library.analyze";
/// Match albums and enrich entities from the metadata sources (§6.4, SRC-002).
pub const METADATA: &str = "metadata.sync";

/// Lanes run independently; each has its own concurrency.
pub mod lane {
    pub const SCAN: &str = "scan";
    pub const ANALYSIS: &str = "analysis";
    /// Rate-limited network lookups: one job at a time.
    pub const METADATA: &str = "metadata";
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
