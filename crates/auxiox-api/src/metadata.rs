//! The metadata side of the server (§6): the enricher shared with the job runtime, the
//! settings it runs with (config file, then secrets and switches set in the admin UI) and
//! the helper that queues the metadata worker.

use std::collections::BTreeMap;
use std::sync::Mutex;

use auxiox_core::jobs::{self, lane};
use auxiox_core::new_id;
use auxiox_core::time::now_ms;
use auxiox_db::Db;
use auxiox_db::jobs::NewJob;
use auxiox_enrich::Enricher;
use auxiox_metadata::{Settings, Source};

use crate::secrets::{NAMES, SecretBox, SecretError};

/// kv key: JSON list of sources the admin switched off (SRC-001).
pub const DISABLED_SOURCES_KEY: &str = "metadata.disabled_sources";

/// Where the value of a secret comes from, for the admin page.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SecretOrigin {
    /// Set in the admin UI (stored encrypted); `updated_at` in Unix ms.
    Settings(i64),
    Config,
    Unset,
}

pub struct MetadataState {
    pub enricher: Enricher,
    /// Settings from the config file and environment.
    base: Settings,
    secrets: SecretBox,
    origins: Mutex<BTreeMap<String, SecretOrigin>>,
    /// Sources switched off in the admin UI (in addition to the config file).
    switched_off: Mutex<Vec<Source>>,
}

fn field<'a>(s: &'a mut Settings, name: &str) -> Option<&'a mut Option<String>> {
    match name {
        "discogs_token" => Some(&mut s.discogs_token),
        "acoustid_api_key" => Some(&mut s.acoustid_app_key),
        "acoustid_user_key" => Some(&mut s.acoustid_user_key),
        "lastfm_api_key" => Some(&mut s.lastfm_api_key),
        _ => None,
    }
}

impl MetadataState {
    pub fn new(enricher: Enricher, base: Settings, secrets: SecretBox) -> Self {
        MetadataState {
            enricher,
            base,
            secrets,
            origins: Mutex::new(BTreeMap::new()),
            switched_off: Mutex::new(Vec::new()),
        }
    }

    pub fn db(&self) -> &Db {
        &self.enricher.db
    }

    /// Applies the stored secrets and switches on top of the config. A secret set in the
    /// admin UI wins over the config file (CFG-002).
    pub async fn reload(&self) -> Result<(), SecretError> {
        let db = self.db().clone();
        let stored = self.secrets.load_all(&db).await?;
        let mut s = self.base.clone();
        let mut origins = BTreeMap::new();
        for (name, _) in NAMES {
            let slot = field(&mut s, name).expect("every known secret has a settings field");
            let origin = if let Some((value, at)) = stored.get(*name) {
                *slot = Some(value.clone());
                SecretOrigin::Settings(*at)
            } else if slot.as_deref().is_some_and(|v| !v.trim().is_empty()) {
                SecretOrigin::Config
            } else {
                SecretOrigin::Unset
            };
            origins.insert((*name).to_string(), origin);
        }
        let off: Vec<Source> = auxiox_db::kv::get(&db, DISABLED_SOURCES_KEY)
            .await?
            .and_then(|v| serde_json::from_str(&v).ok())
            .unwrap_or_default();
        for src in &off {
            if !s.disabled_sources.contains(src) {
                s.disabled_sources.push(*src);
            }
        }
        self.enricher.md.set_settings(s);
        if let Ok(mut g) = self.origins.lock() {
            *g = origins;
        }
        if let Ok(mut g) = self.switched_off.lock() {
            *g = off;
        }
        Ok(())
    }

    pub fn origins(&self) -> BTreeMap<String, SecretOrigin> {
        self.origins.lock().map(|g| g.clone()).unwrap_or_default()
    }

    /// Sources switched off in the config file.
    pub fn off_in_config(&self) -> &[Source] {
        &self.base.disabled_sources
    }

    /// Sources switched off in the admin UI.
    pub fn switched_off(&self) -> Vec<Source> {
        self.switched_off.lock().map(|g| g.clone()).unwrap_or_default()
    }

    pub async fn set_secret(&self, name: &str, value: Option<&str>) -> Result<(), SecretError> {
        let db = self.db().clone();
        match value.map(str::trim).filter(|v| !v.is_empty()) {
            Some(v) => self.secrets.store(&db, name, v, now_ms()).await?,
            None => {
                auxiox_db::secrets::delete(&db, name).await?;
            }
        }
        self.after_settings_change().await
    }

    pub async fn set_source_enabled(&self, source: Source, enabled: bool) -> Result<(), SecretError> {
        let mut off = self.switched_off();
        off.retain(|s| *s != source);
        if !enabled {
            off.push(source);
        }
        let json = serde_json::to_string(&off).unwrap_or_else(|_| "[]".into());
        auxiox_db::kv::set(self.db(), DISABLED_SOURCES_KEY, &json).await?;
        self.after_settings_change().await
    }

    /// New settings: albums that failed because a source was missing are tried again.
    async fn after_settings_change(&self) -> Result<(), SecretError> {
        self.reload().await?;
        auxiox_db::matching::request_failed(self.db(), now_ms()).await?;
        Ok(())
    }
}

/// Queues the metadata worker (matching, then enrichment) unless a run is already queued.
/// `delay_ms` postpones it (retry after a source was unavailable).
pub async fn queue_worker(db: &Db, delay_ms: i64) -> auxiox_db::Result<bool> {
    let id = new_id();
    let now = now_ms();
    auxiox_db::jobs::enqueue(
        db,
        NewJob {
            id: &id,
            kind: jobs::METADATA,
            lane: lane::METADATA,
            payload: "{}",
            priority: 0,
            max_attempts: 3,
            dedupe_key: Some("metadata"),
            run_after: now + delay_ms.max(0),
            now,
        },
    )
    .await
}
