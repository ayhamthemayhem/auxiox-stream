//! Helpers shared by the integration tests.
#![allow(dead_code)]

use std::path::{Path, PathBuf};
use std::sync::Arc;

use auxiox_metadata::replay::{Exchange, ReplayTransport};
use auxiox_metadata::{Metadata, Settings};

pub const DISCOGS_TOKEN: &str = "discogs-SECRET-token-1234";
pub const LASTFM_KEY: &str = "lastfm-SECRET-key-5678";
pub const ACOUSTID_APP_KEY: &str = "acoustid-SECRET-app-key";
pub const ACOUSTID_USER_KEY: &str = "acoustid-SECRET-user-key";
pub const DAY_MS: i64 = 24 * 60 * 60 * 1000;

/// Every source enabled, all keys set.
pub fn settings() -> Settings {
    Settings {
        user_agent: Settings::user_agent_for("https://example.invalid/auxiox"),
        offline: false,
        musicbrainz_base_url: String::new(),
        discogs_token: Some(DISCOGS_TOKEN.into()),
        acoustid_app_key: Some(ACOUSTID_APP_KEY.into()),
        acoustid_user_key: Some(ACOUSTID_USER_KEY.into()),
        lastfm_api_key: Some(LASTFM_KEY.into()),
        listenbrainz_enabled: true,
        disabled_sources: vec![],
    }
}

pub fn real_dir() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../fixtures/http/real")
}

pub fn data_dir() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/data")
}

pub fn load_exchange(path: &Path) -> Exchange {
    serde_json::from_slice(&std::fs::read(path).unwrap()).unwrap()
}

/// A client over `transport`; the transport handle stays available for assertions.
pub fn client(
    transport: ReplayTransport,
    settings: Settings,
    cache: Option<&Path>,
) -> (Metadata, Arc<ReplayTransport>) {
    let t = Arc::new(transport);
    (Metadata::new(settings, cache.map(Path::to_path_buf), t.clone()), t)
}

pub fn cache_files(dir: &Path) -> Vec<PathBuf> {
    let mut out = Vec::new();
    if let Ok(entries) = std::fs::read_dir(dir) {
        for e in entries.flatten() {
            let p = e.path();
            if p.is_dir() {
                out.extend(cache_files(&p));
            } else {
                out.push(p);
            }
        }
    }
    out
}

/// Makes every cache entry under `dir` look `ms` milliseconds older.
pub fn age_cache(dir: &Path, ms: i64) {
    for file in cache_files(dir) {
        let mut v: serde_json::Value = serde_json::from_slice(&std::fs::read(&file).unwrap()).unwrap();
        let at = v["fetched_at"].as_i64().unwrap();
        v["fetched_at"] = serde_json::json!(at - ms);
        std::fs::write(&file, serde_json::to_vec(&v).unwrap()).unwrap();
    }
}
