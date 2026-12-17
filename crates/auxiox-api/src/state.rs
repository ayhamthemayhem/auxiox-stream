//! Shared application state.

use std::net::IpAddr;
use std::num::NonZeroU32;
use std::path::PathBuf;
use std::pin::Pin;
use std::sync::Arc;

use auxiox_core::events::Event;
use auxiox_db::Db;
use governor::{DefaultKeyedRateLimiter, Quota, RateLimiter};
use serde::Serialize;
use tokio::sync::broadcast;
use utoipa::ToSchema;

pub type BoxFuture<T> = Pin<Box<dyn Future<Output = T> + Send + 'static>>;

/// When to set the `Secure` attribute on cookies (AUTH-003, docs/decisions/0002).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CookieSecure {
    /// Secure when the request reached us over HTTPS (`X-Forwarded-Proto: https`
    /// from `tailscale serve` or another proxy).
    Auto,
    Always,
}

#[derive(Debug, Clone)]
pub struct ApiConfig {
    pub cache_dir: PathBuf,
    pub cookie_secure: CookieSecure,
    pub library_paths: Vec<String>,
    pub watch: bool,
    pub config_path: Option<String>,
}

/// State of the self-updater (docs/updates.md).
#[derive(Debug, Clone, Serialize, ToSchema)]
pub struct UpdateStatus {
    pub current_version: String,
    /// False when updates are disabled in the config, in Docker, or no repository is set.
    pub enabled: bool,
    pub auto_install: bool,
    /// `owner/name` of the GitHub repository releases come from.
    pub repo: Option<String>,
    /// `idle`, `checking`, `downloading`, `installed`, `up_to_date`, `error`, `disabled`.
    pub state: String,
    pub latest_version: Option<String>,
    pub update_available: bool,
    pub release_url: Option<String>,
    pub release_notes: Option<String>,
    pub last_checked_at: Option<String>,
    pub error: Option<String>,
    /// True when a new version has been installed and takes effect on restart.
    pub restart_pending: bool,
}

/// What the server found when it last ran the configured ffmpeg (SCAN-007).
#[derive(Debug, Clone, Serialize, ToSchema)]
pub struct FfmpegStatus {
    /// The configured command or path (`transcode.ffmpeg_path`).
    pub path: String,
    /// The version it reports; absent when it did not run.
    pub version: Option<String>,
    /// Why it did not run ("not found", …).
    pub error: Option<String>,
}

/// Operations implemented by the server binary.
pub trait ServerControl: Send + Sync + 'static {
    /// Wake the job workers (a job was queued).
    fn wake_jobs(&self);
    /// The last ffmpeg check; `None` before the first.
    fn ffmpeg(&self) -> Option<FfmpegStatus>;
    fn update_status(&self) -> UpdateStatus;
    fn check_update(&self) -> BoxFuture<UpdateStatus>;
    /// Download and install the latest release, then restart.
    fn install_update(&self) -> BoxFuture<Result<UpdateStatus, String>>;
}

pub struct Inner {
    pub db: Db,
    pub config: ApiConfig,
    pub events: broadcast::Sender<Event>,
    pub control: Arc<dyn ServerControl>,
    pub login_by_ip: DefaultKeyedRateLimiter<IpAddr>,
    pub login_by_user: DefaultKeyedRateLimiter<String>,
    pub web: crate::web::WebAssets,
    /// Matching, enrichment and the metadata sources (§6).
    pub metadata: Arc<crate::metadata::MetadataState>,
}

#[derive(Clone)]
pub struct AppState(pub Arc<Inner>);

impl std::ops::Deref for AppState {
    type Target = Inner;
    fn deref(&self) -> &Inner {
        &self.0
    }
}

impl AppState {
    pub fn new(
        db: Db,
        config: ApiConfig,
        events: broadcast::Sender<Event>,
        control: Arc<dyn ServerControl>,
        metadata: Arc<crate::metadata::MetadataState>,
    ) -> Self {
        // AUTH-005: at most 10 attempts per minute per IP, 5 per username.
        let per_ip = Quota::per_minute(NonZeroU32::new(10).expect("non-zero"));
        let per_user = Quota::per_minute(NonZeroU32::new(5).expect("non-zero"));
        AppState(Arc::new(Inner {
            db,
            config,
            events,
            control,
            login_by_ip: RateLimiter::keyed(per_ip),
            login_by_user: RateLimiter::keyed(per_user),
            web: crate::web::WebAssets::load(),
            metadata,
        }))
    }
}
