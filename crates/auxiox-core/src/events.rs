//! Typed events pushed to clients over the WebSocket hub (API-005).

use serde::Serialize;

#[derive(Debug, Clone, Serialize)]
#[serde(tag = "type", content = "data")]
pub enum Event {
    /// A job's progress or status changed.
    #[serde(rename = "job.progress")]
    JobProgress(JobProgress),
    /// Library content changed (scan finished, files added/removed).
    #[serde(rename = "library.changed")]
    LibraryChanged(LibraryChanged),
    /// The self-updater's state changed.
    #[serde(rename = "server.update")]
    ServerUpdate(serde_json::Value),
}

#[derive(Debug, Clone, Serialize)]
pub struct JobProgress {
    pub id: String,
    pub kind: String,
    pub status: String,
    pub phase: Option<String>,
    pub done: Option<i64>,
    pub total: Option<i64>,
}

#[derive(Debug, Clone, Default, Serialize)]
pub struct LibraryChanged {
    pub added: usize,
    pub updated: usize,
    pub moved: usize,
    pub removed: usize,
    pub albums_rebuilt: usize,
}
