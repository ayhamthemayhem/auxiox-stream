//! On-disk response cache (SRC-001, SRC-004): one JSON file per request under
//! `<cache_dir>/<source>/<2 hex>/<sha256 of the canonical key>.json`.
//!
//! The key is the canonical request key, which never contains secrets; request headers are
//! not stored at all.

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

use base64::Engine as _;
use base64::engine::general_purpose::STANDARD as BASE64;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use tracing::{debug, warn};

use crate::http::Source;

/// One cached response.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub(crate) struct Entry {
    /// Canonical request key (method, URL without secret parameters, body hash).
    pub key: String,
    pub source: Source,
    pub status: u16,
    /// Unix milliseconds.
    pub fetched_at: i64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub content_type: Option<String>,
    /// The body as text, when it is UTF-8 and not a binary download.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub body: Option<String>,
    /// The body in base64, for binary downloads.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub body_base64: Option<String>,
}

impl Entry {
    pub fn new(
        key: &str,
        source: Source,
        status: u16,
        fetched_at: i64,
        content_type: Option<String>,
        body: &[u8],
        binary: bool,
    ) -> Self {
        let (text, b64) = match (binary, std::str::from_utf8(body)) {
            (false, Ok(s)) => (Some(s.to_owned()), None),
            _ => (None, Some(BASE64.encode(body))),
        };
        Entry { key: key.to_owned(), source, status, fetched_at, content_type, body: text, body_base64: b64 }
    }

    pub fn body_bytes(&self) -> Vec<u8> {
        if let Some(b) = &self.body_base64 {
            return BASE64.decode(b).unwrap_or_default();
        }
        self.body.clone().unwrap_or_default().into_bytes()
    }
}

pub(crate) struct Cache {
    dir: PathBuf,
}

static TMP_COUNTER: AtomicU64 = AtomicU64::new(0);

impl Cache {
    pub fn new(dir: PathBuf) -> Self {
        Cache { dir }
    }

    pub fn path(&self, source: Source, key: &str) -> PathBuf {
        let hash = hex::encode(Sha256::digest(key.as_bytes()));
        self.dir.join(source.as_str()).join(&hash[..2]).join(format!("{hash}.json"))
    }

    /// The cached entry for `key`, if there is a readable one.
    pub async fn read(&self, source: Source, key: &str) -> Option<Entry> {
        let path = self.path(source, key);
        let bytes = match tokio::fs::read(&path).await {
            Ok(b) => b,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return None,
            Err(e) => {
                warn!(path = %path.display(), error = %e, "metadata cache: unreadable entry");
                return None;
            }
        };
        match serde_json::from_slice::<Entry>(&bytes) {
            // A different key in the file would be a hash collision; treat it as a miss.
            Ok(entry) if entry.key == key => Some(entry),
            Ok(_) => None,
            Err(e) => {
                debug!(path = %path.display(), error = %e, "metadata cache: corrupt entry ignored");
                None
            }
        }
    }

    /// Writes the entry atomically (temporary file, then rename). Failures are logged, not returned:
    /// the cache is an optimisation.
    pub async fn write(&self, entry: &Entry) {
        let path = self.path(entry.source, &entry.key);
        if let Err(e) = write_atomic(&path, entry).await {
            warn!(path = %path.display(), error = %e, "metadata cache: write failed");
        }
    }
}

async fn write_atomic(path: &Path, entry: &Entry) -> std::io::Result<()> {
    let dir = path.parent().ok_or_else(|| std::io::Error::other("cache path has no parent"))?;
    tokio::fs::create_dir_all(dir).await?;
    let json = serde_json::to_vec(entry).map_err(std::io::Error::other)?;
    let n = TMP_COUNTER.fetch_add(1, Ordering::Relaxed);
    let name = path.file_name().and_then(|n| n.to_str()).unwrap_or("entry");
    let tmp = dir.join(format!(".{name}.{}.{n}.tmp", std::process::id()));
    if let Err(e) = tokio::fs::write(&tmp, &json).await {
        let _ = tokio::fs::remove_file(&tmp).await;
        return Err(e);
    }
    if let Err(e) = tokio::fs::rename(&tmp, path).await {
        let _ = tokio::fs::remove_file(&tmp).await;
        return Err(e);
    }
    Ok(())
}
