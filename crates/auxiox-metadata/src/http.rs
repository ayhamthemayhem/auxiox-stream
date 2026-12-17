//! The single HTTP client layer for every metadata provider (ARCH-005, SRC-001, SRC-004).
//!
//! Every call goes through [`Metadata::fetch`]:
//!
//! 1. The canonical request key is built: method, URL with sorted query pairs and without
//!    secret parameters, and the SHA-256 of a POST body. Secrets never reach the cache or the logs.
//! 2. A fresh cache entry is returned without a request (unless the handle is [`Metadata::refreshing`]).
//!    Offline mode, disabled sources and sticky errors serve cached entries of any age and
//!    otherwise fail without a request.
//! 3. The request waits for its source's limiter (one request in flight, minimum spacing, provider
//!    rate-limit windows), then goes to the [`Transport`]. 429/502/503/504 and network errors are
//!    retried up to 4 times with `max(Retry-After, 1 s/2 s/4 s/8 s)`, capped at 60 s.
//! 4. 2xx and 404 answers are cached; a failure falls back to a stale entry when there is one.

use std::fmt;
use std::future::Future;
use std::path::PathBuf;
use std::pin::Pin;
use std::str::FromStr;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, RwLock};
use std::time::Duration;

use serde::de::DeserializeOwned;
use sha2::{Digest, Sha256};
use tokio::time::Instant;
use tracing::{debug, warn};

use crate::cache::{Cache, Entry};
use crate::util::now_ms;

/// Default MusicBrainz web service root, used when `Settings::musicbrainz_base_url` is empty.
pub const DEFAULT_MUSICBRAINZ_BASE_URL: &str = "https://musicbrainz.org/ws/2";

const DAY_MS: i64 = 24 * 60 * 60 * 1000;
const MAX_RETRIES: u32 = 4;
const MAX_RETRY_WAIT: Duration = Duration::from_secs(60);
/// Discogs reports how many requests are left in its window but not when the window resets.
const DISCOGS_WINDOW: Duration = Duration::from_secs(60);
/// Longest error body kept in [`FetchError::Status`].
const ERROR_BODY_LIMIT: usize = 512;

/// Query parameters that carry credentials. They are left out of cache keys, recordings and logs.
pub const SECRET_PARAMS: [&str; 5] = ["api_key", "token", "client", "user", "key"];
/// Request headers that carry credentials. They are never cached, recorded or logged.
pub const SECRET_HEADERS: [&str; 3] = ["authorization", "acoustid-app-key", "acoustid-user-key"];

// ---------------------------------------------------------------------------------------------
// Sources
// ---------------------------------------------------------------------------------------------

/// A metadata provider. Each has its own limiter, cache directory, TTL and enable switch (SRC-001).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Source {
    MusicBrainz,
    #[serde(rename = "coverartarchive")]
    CoverArt,
    Discogs,
    AcoustId,
    Wikipedia,
    Wikidata,
    Commons,
    LastFm,
    ListenBrainz,
}

impl Source {
    pub const ALL: [Source; 9] = [
        Source::MusicBrainz,
        Source::CoverArt,
        Source::Discogs,
        Source::AcoustId,
        Source::Wikipedia,
        Source::Wikidata,
        Source::Commons,
        Source::LastFm,
        Source::ListenBrainz,
    ];

    /// Stable machine name; also the cache sub-directory.
    pub fn as_str(self) -> &'static str {
        match self {
            Source::MusicBrainz => "musicbrainz",
            Source::CoverArt => "coverartarchive",
            Source::Discogs => "discogs",
            Source::AcoustId => "acoustid",
            Source::Wikipedia => "wikipedia",
            Source::Wikidata => "wikidata",
            Source::Commons => "commons",
            Source::LastFm => "lastfm",
            Source::ListenBrainz => "listenbrainz",
        }
    }

    /// Human-readable name.
    pub fn label(self) -> &'static str {
        match self {
            Source::MusicBrainz => "MusicBrainz",
            Source::CoverArt => "Cover Art Archive",
            Source::Discogs => "Discogs",
            Source::AcoustId => "AcoustID",
            Source::Wikipedia => "Wikipedia",
            Source::Wikidata => "Wikidata",
            Source::Commons => "Wikimedia Commons",
            Source::LastFm => "Last.fm",
            Source::ListenBrainz => "ListenBrainz",
        }
    }

    fn index(self) -> usize {
        self as usize
    }

    /// Minimum spacing between two requests to this source (docs/external-apis.md).
    pub fn min_interval(self) -> Duration {
        Duration::from_millis(match self {
            Source::MusicBrainz | Source::CoverArt | Source::Discogs | Source::ListenBrainz => 1000,
            Source::AcoustId => 334,
            Source::Wikipedia | Source::Wikidata | Source::Commons => 200,
            Source::LastFm => 500,
        })
    }

    /// Cache TTL for JSON answers (SRC-001).
    pub fn ttl(self) -> Duration {
        let days = match self {
            Source::LastFm | Source::ListenBrainz => 7,
            _ => 30,
        };
        Duration::from_secs(days * 24 * 60 * 60)
    }
}

impl fmt::Display for Source {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

impl FromStr for Source {
    type Err = String;

    /// Parses [`Source::as_str`] names.
    fn from_str(s: &str) -> Result<Self, Self::Err> {
        Source::ALL.into_iter().find(|src| src.as_str() == s).ok_or_else(|| format!("unknown metadata source {s:?}"))
    }
}

/// TTL of a cached answer, in milliseconds.
fn ttl_ms(source: Source, binary: bool, status: u16) -> i64 {
    if status == 404 {
        DAY_MS
    } else if binary {
        365 * DAY_MS
    } else {
        source.ttl().as_millis() as i64
    }
}

// ---------------------------------------------------------------------------------------------
// Settings
// ---------------------------------------------------------------------------------------------

/// The `[metadata]` settings the client layer needs. Changeable at runtime with [`Metadata::set_settings`].
#[derive(Clone, Default)]
pub struct Settings {
    /// `Auxiox/<version> ( <contact url> )`, sent on every request. See [`Settings::user_agent_for`].
    pub user_agent: String,
    /// No outbound calls at all; answers come from the cache only.
    pub offline: bool,
    /// MusicBrainz web service root; [`DEFAULT_MUSICBRAINZ_BASE_URL`] when empty.
    pub musicbrainz_base_url: String,
    pub discogs_token: Option<String>,
    /// AcoustID application key (`metadata.acoustid_api_key`, ADR 0004).
    pub acoustid_app_key: Option<String>,
    /// AcoustID user key (`metadata.acoustid_user_key`, ADR 0004).
    pub acoustid_user_key: Option<String>,
    pub lastfm_api_key: Option<String>,
    pub listenbrainz_enabled: bool,
    /// Sources switched off by the admin (SRC-001).
    pub disabled_sources: Vec<Source>,
}

impl fmt::Debug for Settings {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        fn secret(v: &Option<String>) -> &'static str {
            if secret_value(v).is_some() { "<set>" } else { "<unset>" }
        }
        f.debug_struct("Settings")
            .field("user_agent", &self.user_agent)
            .field("offline", &self.offline)
            .field("musicbrainz_base_url", &self.musicbrainz_base_url)
            .field("discogs_token", &secret(&self.discogs_token))
            .field("acoustid_app_key", &secret(&self.acoustid_app_key))
            .field("acoustid_user_key", &secret(&self.acoustid_user_key))
            .field("lastfm_api_key", &secret(&self.lastfm_api_key))
            .field("listenbrainz_enabled", &self.listenbrainz_enabled)
            .field("disabled_sources", &self.disabled_sources)
            .finish()
    }
}

fn secret_value(v: &Option<String>) -> Option<&str> {
    v.as_deref().map(str::trim).filter(|s| !s.is_empty())
}

impl Settings {
    /// The User-Agent MusicBrainz and the other providers ask for: `Auxiox/<version> ( <contact url> )`.
    pub fn user_agent_for(contact_url: &str) -> String {
        format!("Auxiox/{} ( {} )", env!("CARGO_PKG_VERSION"), contact_url.trim())
    }

    /// The MusicBrainz web service root without a trailing slash.
    pub fn musicbrainz_base(&self) -> &str {
        let base = self.musicbrainz_base_url.trim().trim_end_matches('/');
        if base.is_empty() { DEFAULT_MUSICBRAINZ_BASE_URL } else { base }
    }

    pub fn discogs_token(&self) -> Option<&str> {
        secret_value(&self.discogs_token)
    }

    pub fn acoustid_app_key(&self) -> Option<&str> {
        secret_value(&self.acoustid_app_key)
    }

    pub fn acoustid_user_key(&self) -> Option<&str> {
        secret_value(&self.acoustid_user_key)
    }

    pub fn lastfm_api_key(&self) -> Option<&str> {
        secret_value(&self.lastfm_api_key)
    }

    /// Why `source` is switched off by these settings, if it is (offline mode aside).
    /// Whether the source lacks a key or token it cannot work without (Discogs, AcoustID
    /// and Last.fm).
    pub fn needs_key(&self, source: Source) -> bool {
        match source {
            Source::Discogs => self.discogs_token().is_none(),
            Source::AcoustId => self.acoustid_app_key().is_none() || self.acoustid_user_key().is_none(),
            Source::LastFm => self.lastfm_api_key().is_none(),
            _ => false,
        }
    }

    pub fn disabled_reason(&self, source: Source) -> Option<String> {
        if self.disabled_sources.contains(&source) {
            return Some(format!("{} is switched off in the settings", source.as_str()));
        }
        match source {
            Source::Discogs if self.discogs_token().is_none() => {
                Some("set metadata.discogs_token to enable Discogs".into())
            }
            Source::AcoustId => match (self.acoustid_app_key(), self.acoustid_user_key()) {
                (Some(_), Some(_)) => None,
                (None, Some(_)) => Some("set metadata.acoustid_api_key (application key) to enable AcoustID".into()),
                (Some(_), None) => Some("set metadata.acoustid_user_key to enable AcoustID".into()),
                (None, None) => {
                    Some("set metadata.acoustid_api_key and metadata.acoustid_user_key to enable AcoustID".into())
                }
            },
            Source::LastFm if self.lastfm_api_key().is_none() => {
                Some("set metadata.lastfm_api_key to enable Last.fm".into())
            }
            Source::ListenBrainz if !self.listenbrainz_enabled => {
                Some("ListenBrainz is off (metadata.listenbrainz_enabled = false)".into())
            }
            _ => None,
        }
    }

    fn effective_user_agent(&self) -> String {
        let ua = self.user_agent.trim();
        if ua.is_empty() { format!("Auxiox/{}", env!("CARGO_PKG_VERSION")) } else { ua.to_owned() }
    }
}

// ---------------------------------------------------------------------------------------------
// Errors
// ---------------------------------------------------------------------------------------------

#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
pub enum FetchError {
    /// Offline mode and nothing cached.
    #[error("offline mode: not in the metadata cache")]
    Offline,
    /// The source is switched off by the settings, e.g. "set metadata.discogs_token to enable Discogs".
    #[error("{0}")]
    Disabled(String),
    /// A sticky error (AcoustID key refused, …) until the settings change.
    #[error("unavailable: {0}")]
    Unavailable(String),
    #[error("not found")]
    NotFound,
    /// Provider-level JSON error (AcoustID, Last.fm).
    #[error("provider error {code}: {message}")]
    Provider { code: i64, message: String },
    /// An HTTP status the client does not handle; `body` is truncated.
    #[error("HTTP {status}: {body}")]
    Status { status: u16, body: String },
    #[error("network error: {0}")]
    Network(String),
    #[error("unexpected response: {0}")]
    Decode(String),
    /// The replay transport had no recording for this request (tests).
    #[error("no recording for {0}")]
    NotRecorded(String),
}

#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
pub enum TransportError {
    #[error("network error: {0}")]
    Network(String),
    #[error("no recording for {0}")]
    NotRecorded(String),
}

// ---------------------------------------------------------------------------------------------
// Transport
// ---------------------------------------------------------------------------------------------

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Method {
    Get,
    Post,
}

impl Method {
    pub fn as_str(self) -> &'static str {
        match self {
            Method::Get => "GET",
            Method::Post => "POST",
        }
    }
}

impl fmt::Display for Method {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

/// One outgoing request, as a [`Transport`] sees it. Headers include credentials; the `Debug`
/// output redacts them.
#[derive(Clone)]
pub struct HttpRequest {
    pub source: Source,
    pub method: Method,
    pub url: String,
    pub headers: Vec<(String, String)>,
    pub body: Option<Vec<u8>>,
}

impl HttpRequest {
    /// The first header with this name (case-insensitive).
    pub fn header(&self, name: &str) -> Option<&str> {
        self.headers.iter().find(|(k, _)| k.eq_ignore_ascii_case(name)).map(|(_, v)| v.as_str())
    }
}

impl fmt::Debug for HttpRequest {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let headers: Vec<(&str, &str)> = self
            .headers
            .iter()
            .map(|(k, v)| (k.as_str(), if is_secret_header(k) { "<redacted>" } else { v.as_str() }))
            .collect();
        f.debug_struct("HttpRequest")
            .field("source", &self.source)
            .field("method", &self.method)
            .field("url", &redact_url(&self.url))
            .field("headers", &headers)
            .field("body_len", &self.body.as_ref().map(Vec::len))
            .finish()
    }
}

#[derive(Clone)]
pub struct HttpResponse {
    pub status: u16,
    /// Header names are lower-case.
    pub headers: Vec<(String, String)>,
    pub body: Vec<u8>,
}

impl HttpResponse {
    /// The first header with this name (case-insensitive).
    pub fn header(&self, name: &str) -> Option<&str> {
        self.headers.iter().find(|(k, _)| k.eq_ignore_ascii_case(name)).map(|(_, v)| v.as_str())
    }
}

impl fmt::Debug for HttpResponse {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("HttpResponse")
            .field("status", &self.status)
            .field("headers", &self.headers)
            .field("body_len", &self.body.len())
            .finish()
    }
}

/// Sends one HTTP request. [`LiveTransport`] is the network; [`crate::replay::ReplayTransport`]
/// serves recordings. Implementations must not retry or cache: [`Metadata`] does that.
pub trait Transport: Send + Sync + 'static {
    fn send(&self, req: HttpRequest)
    -> Pin<Box<dyn Future<Output = Result<HttpResponse, TransportError>> + Send + '_>>;

    /// Whether requests through this transport are spaced by the sources' rate limits.
    /// Only an in-process fake provider (tests, demo data) may answer `false`.
    fn paced(&self) -> bool {
        true
    }
}

/// The network, through `reqwest` (rustls): redirects followed, 30 s timeout.
pub struct LiveTransport {
    client: Result<reqwest::Client, String>,
}

impl LiveTransport {
    pub fn new() -> Self {
        // reqwest is built with `rustls-no-provider`: make sure a provider is installed. The server
        // installs ring at startup; this covers other entry points (tools, tests).
        // ring, like the server (static musl builds); it lacks post-quantum key exchange.
        if rustls::crypto::CryptoProvider::get_default().is_none() {
            #[allow(deprecated)]
            let _ = rustls::crypto::ring::default_provider().install_default();
        }
        let client = reqwest::Client::builder()
            .timeout(Duration::from_secs(30))
            .connect_timeout(Duration::from_secs(10))
            .redirect(reqwest::redirect::Policy::limited(10))
            .build()
            .map_err(|e| describe_reqwest_error(&e));
        if let Err(e) = &client {
            warn!(error = %e, "metadata: HTTP client could not be built");
        }
        LiveTransport { client }
    }
}

impl Default for LiveTransport {
    fn default() -> Self {
        Self::new()
    }
}

fn describe_reqwest_error(e: &reqwest::Error) -> String {
    // `reqwest::Error`'s Display contains the URL, which can carry `api_key`. Leave it out.
    let mut msg = if e.is_timeout() {
        "timed out".to_owned()
    } else if e.is_connect() {
        "connection failed".to_owned()
    } else if e.is_redirect() {
        "too many redirects".to_owned()
    } else if e.is_body() || e.is_decode() {
        "reading the response failed".to_owned()
    } else if e.is_builder() {
        "invalid request".to_owned()
    } else {
        "request failed".to_owned()
    };
    let mut source = std::error::Error::source(e);
    while let Some(s) = source {
        let text = redact_text(&s.to_string());
        if !msg.contains(&text) {
            msg.push_str(": ");
            msg.push_str(&text);
        }
        source = s.source();
    }
    msg
}

/// Removes anything that looks like a URL from an error message (URLs can carry keys).
fn redact_text(s: &str) -> String {
    s.split(' ')
        .map(|w| {
            let t = w.trim_matches(|c| c == '(' || c == ')' || c == '"' || c == '\'');
            if t.starts_with("http://") || t.starts_with("https://") { redact_url(t) } else { w.to_owned() }
        })
        .collect::<Vec<_>>()
        .join(" ")
}

impl Transport for LiveTransport {
    fn send(
        &self,
        req: HttpRequest,
    ) -> Pin<Box<dyn Future<Output = Result<HttpResponse, TransportError>> + Send + '_>> {
        Box::pin(async move {
            let client = self.client.as_ref().map_err(|e| TransportError::Network(e.clone()))?;
            let method = match req.method {
                Method::Get => reqwest::Method::GET,
                Method::Post => reqwest::Method::POST,
            };
            let mut builder = client.request(method, &req.url);
            for (k, v) in &req.headers {
                builder = builder.header(k.as_str(), v.as_str());
            }
            if let Some(body) = req.body {
                builder = builder.body(body);
            }
            let resp = builder.send().await.map_err(|e| TransportError::Network(describe_reqwest_error(&e)))?;
            let status = resp.status().as_u16();
            let headers = resp
                .headers()
                .iter()
                .map(|(k, v)| (k.as_str().to_ascii_lowercase(), String::from_utf8_lossy(v.as_bytes()).into_owned()))
                .collect();
            let body = resp.bytes().await.map_err(|e| TransportError::Network(describe_reqwest_error(&e)))?;
            Ok(HttpResponse { status, headers, body: body.to_vec() })
        })
    }
}

// ---------------------------------------------------------------------------------------------
// Canonical request keys
// ---------------------------------------------------------------------------------------------

pub(crate) fn is_secret_param(name: &str) -> bool {
    SECRET_PARAMS.iter().any(|s| s.eq_ignore_ascii_case(name))
}

pub(crate) fn is_secret_header(name: &str) -> bool {
    SECRET_HEADERS.iter().any(|s| s.eq_ignore_ascii_case(name))
}

/// The URL with its query pairs decoded, sorted and re-encoded, secret parameters
/// ([`SECRET_PARAMS`]) removed and the fragment dropped. Two URLs that differ only in parameter
/// order, `%20` versus `+`, or credentials have the same canonical form.
pub fn canonical_url(url: &str) -> String {
    let Ok(mut u) = reqwest::Url::parse(url) else {
        return url.to_owned();
    };
    u.set_fragment(None);
    let mut pairs: Vec<(String, String)> =
        u.query_pairs().filter(|(k, _)| !is_secret_param(k)).map(|(k, v)| (k.into_owned(), v.into_owned())).collect();
    pairs.sort();
    if pairs.is_empty() {
        u.set_query(None);
    } else {
        u.query_pairs_mut().clear().extend_pairs(pairs);
    }
    u.to_string()
}

/// The URL with secret parameters removed, other parameters in their original order. For logs.
pub fn redact_url(url: &str) -> String {
    let Ok(mut u) = reqwest::Url::parse(url) else {
        return url.to_owned();
    };
    if u.query().is_none() {
        return u.to_string();
    }
    let pairs: Vec<(String, String)> = u.query_pairs().map(|(k, v)| (k.into_owned(), v.into_owned())).collect();
    if !pairs.iter().any(|(k, _)| is_secret_param(k)) {
        return u.to_string();
    }
    let kept: Vec<_> = pairs.into_iter().filter(|(k, _)| !is_secret_param(k)).collect();
    if kept.is_empty() {
        u.set_query(None);
    } else {
        u.query_pairs_mut().clear().extend_pairs(kept);
    }
    u.to_string()
}

/// Cache and replay key: `"<METHOD> <canonical url>"`, plus `" sha256:<hex>"` of the body when there is one.
pub fn canonical_key(method: Method, url: &str, body: Option<&[u8]>) -> String {
    let mut key = format!("{} {}", method.as_str(), canonical_url(url));
    if let Some(body) = body {
        key.push_str(" sha256:");
        key.push_str(&hex::encode(Sha256::digest(body)));
    }
    key
}

// ---------------------------------------------------------------------------------------------
// Requests through the client layer
// ---------------------------------------------------------------------------------------------

/// A request for [`Metadata::fetch`]. Provider modules build these; other crates can too, for
/// endpoints without a typed client.
#[derive(Clone, Debug)]
pub struct FetchRequest {
    pub source: Source,
    pub method: Method,
    pub url: String,
    /// Extra headers (credentials included). `User-Agent` and `Accept` are added by the client layer.
    pub headers: Vec<(String, String)>,
    pub body: Option<Vec<u8>>,
    /// A binary download (image): cached for a year, stored base64, no JSON check.
    pub binary: bool,
}

impl FetchRequest {
    /// A JSON `GET`.
    pub fn get(source: Source, url: impl Into<String>) -> Self {
        FetchRequest { source, method: Method::Get, url: url.into(), headers: Vec::new(), body: None, binary: false }
    }

    /// A JSON `POST` with a JSON body.
    pub fn post_json(source: Source, url: impl Into<String>, body: &serde_json::Value) -> Self {
        FetchRequest {
            source,
            method: Method::Post,
            url: url.into(),
            headers: vec![("Content-Type".into(), "application/json".into())],
            body: Some(serde_json::to_vec(body).unwrap_or_default()),
            binary: false,
        }
    }

    /// A JSON `POST` with an `application/x-www-form-urlencoded` body.
    pub fn post_form(source: Source, url: impl Into<String>, pairs: &[(&str, &str)]) -> Self {
        FetchRequest {
            source,
            method: Method::Post,
            url: url.into(),
            headers: vec![("Content-Type".into(), "application/x-www-form-urlencoded".into())],
            body: Some(crate::util::form_encode(pairs).into_bytes()),
            binary: false,
        }
    }

    /// A binary `GET` (image download).
    pub fn download(source: Source, url: impl Into<String>) -> Self {
        FetchRequest { binary: true, ..FetchRequest::get(source, url) }
    }

    pub fn header(mut self, name: impl Into<String>, value: impl Into<String>) -> Self {
        self.headers.push((name.into(), value.into()));
        self
    }
}

/// A successful (2xx) answer, live or from the cache.
#[derive(Clone, Debug)]
pub struct Fetched {
    pub status: u16,
    pub content_type: Option<String>,
    pub body: Vec<u8>,
    /// When the answer was fetched from the provider (Unix ms): provenance for ARCH-006.
    pub fetched_at_ms: i64,
    pub from_cache: bool,
    /// Served from an expired cache entry (offline, source disabled or the live request failed).
    pub stale: bool,
}

/// Per-source counters and state for the admin "Sources" panel.
#[derive(Clone, Debug, serde::Serialize)]
pub struct SourceStatus {
    pub source: Source,
    pub enabled: bool,
    /// Why the source is off (offline, disabled, sticky error).
    pub reason: Option<String>,
    /// Requests sent (retries included) since start.
    pub requests: u64,
    /// Answers served from the cache since start.
    pub cache_hits: u64,
    pub last_error: Option<String>,
    pub last_error_at_ms: Option<i64>,
}

// ---------------------------------------------------------------------------------------------
// Metadata
// ---------------------------------------------------------------------------------------------

/// The metadata client layer. Cheap to clone; clones share limiters, cache, counters and settings.
#[derive(Clone)]
pub struct Metadata {
    inner: Arc<Inner>,
    refresh: bool,
}

struct Inner {
    settings: RwLock<Settings>,
    /// Bumped by `set_settings`; a request started under older settings does not set sticky errors.
    generation: AtomicU64,
    cache: Option<Cache>,
    transport: Arc<dyn Transport>,
    sources: Vec<SourceState>,
}

#[derive(Default)]
struct SourceState {
    /// Held while a request is in flight: one request at a time per source.
    gate: tokio::sync::Mutex<Gate>,
    stats: Mutex<Stats>,
}

#[derive(Default)]
struct Gate {
    next: Option<Instant>,
}

#[derive(Default)]
struct Stats {
    requests: u64,
    cache_hits: u64,
    last_error: Option<String>,
    last_error_at_ms: Option<i64>,
    sticky: Option<String>,
}

impl fmt::Debug for Metadata {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Metadata").field("settings", &self.settings()).field("refreshing", &self.refresh).finish()
    }
}

enum Attempt {
    Done(Result<HttpResponse, FetchError>),
    Retry,
}

impl Metadata {
    /// `cache_dir` `None` means no disk cache.
    pub fn new(settings: Settings, cache_dir: Option<PathBuf>, transport: Arc<dyn Transport>) -> Self {
        let inner = Inner {
            settings: RwLock::new(settings),
            generation: AtomicU64::new(0),
            cache: cache_dir.map(Cache::new),
            transport,
            sources: Source::ALL.iter().map(|_| SourceState::default()).collect(),
        };
        Metadata { inner: Arc::new(inner), refresh: false }
    }

    /// With the network ([`LiveTransport`]).
    pub fn live(settings: Settings, cache_dir: Option<PathBuf>) -> Self {
        Self::new(settings, cache_dir, Arc::new(LiveTransport::new()))
    }

    pub fn settings(&self) -> Settings {
        self.inner.settings.read().unwrap_or_else(|e| e.into_inner()).clone()
    }

    /// Runtime change (admin UI). Clears sticky source errors.
    pub fn set_settings(&self, s: Settings) {
        *self.inner.settings.write().unwrap_or_else(|e| e.into_inner()) = s;
        self.inner.generation.fetch_add(1, Ordering::SeqCst);
        for state in &self.inner.sources {
            state.stats.lock().unwrap_or_else(|e| e.into_inner()).sticky = None;
        }
    }

    /// The same client, except that fresh cache entries are bypassed (and rewritten): "Refresh metadata".
    pub fn refreshing(&self) -> Metadata {
        Metadata { inner: self.inner.clone(), refresh: true }
    }

    /// `Ok` if calls to `source` may go out now.
    pub fn check(&self, source: Source) -> Result<(), FetchError> {
        self.availability(source, &self.settings())
    }

    pub fn status(&self) -> Vec<SourceStatus> {
        let settings = self.settings();
        Source::ALL
            .iter()
            .map(|&source| {
                let reason = self.availability(source, &settings).err().map(|e| match e {
                    FetchError::Offline => "offline mode".to_owned(),
                    FetchError::Disabled(r) | FetchError::Unavailable(r) => r,
                    other => other.to_string(),
                });
                let stats = self.stats(source);
                SourceStatus {
                    source,
                    enabled: reason.is_none(),
                    reason,
                    requests: stats.requests,
                    cache_hits: stats.cache_hits,
                    last_error: stats.last_error.clone(),
                    last_error_at_ms: stats.last_error_at_ms,
                }
            })
            .collect()
    }

    /// A JSON `GET` through the client layer, decoded into `T`.
    pub async fn get_json<T: DeserializeOwned>(&self, source: Source, url: &str) -> Result<T, FetchError> {
        self.fetch_json(FetchRequest::get(source, url)).await
    }

    /// A binary download (cached for a year). Redirects are followed.
    pub async fn download(&self, source: Source, url: &str) -> Result<Vec<u8>, FetchError> {
        Ok(self.fetch(FetchRequest::download(source, url)).await?.body)
    }

    /// [`Metadata::fetch`], then JSON-decodes the body.
    pub async fn fetch_json<T: DeserializeOwned>(&self, req: FetchRequest) -> Result<T, FetchError> {
        let source = req.source;
        let fetched = self.fetch(req).await?;
        serde_json::from_slice(&fetched.body).map_err(|e| {
            let err = FetchError::Decode(format!("{}: {e}", source.label()));
            self.note_error(source, &err);
            err
        })
    }

    /// Sends a request through the client layer: cache, offline mode, enable switches, rate limit,
    /// retries, sticky errors. `Ok` is a 2xx answer; 404 is [`FetchError::NotFound`].
    pub async fn fetch(&self, req: FetchRequest) -> Result<Fetched, FetchError> {
        let source = req.source;
        let key = canonical_key(req.method, &req.url, req.body.as_deref());
        let (settings, generation) = {
            let guard = self.inner.settings.read().unwrap_or_else(|e| e.into_inner());
            (guard.clone(), self.inner.generation.load(Ordering::SeqCst))
        };
        let cached = match &self.inner.cache {
            Some(cache) => cache.read(source, &key).await,
            None => None,
        };
        let now = now_ms();
        let fresh =
            cached.as_ref().is_some_and(|e| now.saturating_sub(e.fetched_at) < ttl_ms(source, req.binary, e.status));

        if settings.offline {
            return match cached {
                Some(entry) => self.serve_cached(source, entry, !fresh),
                None => Err(FetchError::Offline),
            };
        }
        if fresh
            && !self.refresh
            && let Some(entry) = cached
        {
            return self.serve_cached(source, entry, false);
        }
        if let Err(err) = self.availability(source, &settings) {
            return match cached {
                Some(entry) => self.serve_cached(source, entry, !fresh),
                None => Err(err),
            };
        }

        let result = self.send_with_retries(&req, &key, &settings).await.and_then(|resp| self.interpret(&req, resp));
        match result {
            Ok(resp) => {
                let fetched_at = now_ms();
                let content_type = resp.header("content-type").map(str::to_owned);
                if let Some(cache) = &self.inner.cache {
                    let entry =
                        Entry::new(&key, source, resp.status, fetched_at, content_type.clone(), &resp.body, req.binary);
                    cache.write(&entry).await;
                }
                if resp.status == 404 {
                    return Err(FetchError::NotFound);
                }
                Ok(Fetched {
                    status: resp.status,
                    content_type,
                    body: resp.body,
                    fetched_at_ms: fetched_at,
                    from_cache: false,
                    stale: false,
                })
            }
            Err(err) => {
                if let Some(reason) = sticky_reason(source, &err, &settings)
                    && self.inner.generation.load(Ordering::SeqCst) == generation
                {
                    warn!(source = source.as_str(), reason = %reason, "metadata source unavailable until the settings change");
                    self.stats_mut(source, |s| s.sticky = Some(reason));
                }
                if !matches!(err, FetchError::NotFound | FetchError::NotRecorded(_)) {
                    self.note_error(source, &err);
                    if let Some(entry) = cached {
                        warn!(source = source.as_str(), url = %redact_url(&req.url), error = %err, "metadata request failed; using the cached answer");
                        return self.serve_cached(source, entry, !fresh);
                    }
                }
                Err(err)
            }
        }
    }

    /// Turns a final transport answer into what gets cached (2xx, 404) or an error.
    fn interpret(&self, req: &FetchRequest, resp: HttpResponse) -> Result<HttpResponse, FetchError> {
        let source = req.source;
        match provider_error(source, &resp) {
            // A provider-level "not found" is cached like a 404.
            Some(FetchError::NotFound) => return Ok(HttpResponse { status: 404, ..resp }),
            Some(err) => return Err(err),
            None => {}
        }
        match resp.status {
            200..=299 => {
                if !req.binary && serde_json::from_slice::<serde::de::IgnoredAny>(&resp.body).is_err() {
                    return Err(FetchError::Decode(format!("{}: the answer is not JSON", source.label())));
                }
                Ok(resp)
            }
            404 => Ok(resp),
            status => Err(FetchError::Status { status, body: truncate_body(&resp.body) }),
        }
    }

    async fn send_with_retries(
        &self,
        req: &FetchRequest,
        key: &str,
        settings: &Settings,
    ) -> Result<HttpResponse, FetchError> {
        let source = req.source;
        let state = &self.inner.sources[source.index()];
        let mut attempt = 0u32;
        loop {
            let step = {
                let mut gate = state.gate.lock().await;
                let paced = self.inner.transport.paced();
                if paced
                    && let Some(next) = gate.next
                    && next > Instant::now()
                {
                    tokio::time::sleep_until(next).await;
                }
                if paced {
                    gate.next = Some(Instant::now() + source.min_interval());
                }
                self.stats_mut(source, |s| s.requests += 1);
                debug!(source = source.as_str(), key = %key, attempt, "metadata request");
                let result = self.inner.transport.send(build_http_request(req, settings)).await;
                if let Ok(resp) = &result
                    && let Some(pause) = rate_window_pause(source, resp)
                {
                    debug!(
                        source = source.as_str(),
                        pause_ms = pause.as_millis() as u64,
                        "rate-limit window exhausted"
                    );
                    push_next(&mut gate, Instant::now() + pause);
                }
                let (retry_after, why) = match &result {
                    // A test transport without a recording: never retried.
                    Err(TransportError::NotRecorded(url)) => return Err(FetchError::NotRecorded(url.clone())),
                    Err(TransportError::Network(msg)) => (None, Some(msg.clone())),
                    Ok(resp) if matches!(resp.status, 429 | 502 | 503 | 504) => {
                        (retry_after(resp), Some(format!("HTTP {}", resp.status)))
                    }
                    Ok(_) => (None, None),
                };
                match why {
                    None => Attempt::Done(result.map_err(transport_to_fetch_error)),
                    Some(_) if attempt >= MAX_RETRIES => Attempt::Done(result.map_err(transport_to_fetch_error)),
                    Some(why) => {
                        attempt += 1;
                        let backoff = Duration::from_secs(1 << (attempt - 1));
                        let wait = retry_after.unwrap_or_default().max(backoff).min(MAX_RETRY_WAIT);
                        warn!(
                            source = source.as_str(),
                            url = %redact_url(&req.url),
                            attempt,
                            wait_ms = wait.as_millis() as u64,
                            "metadata request failed ({why}); retrying"
                        );
                        push_next(&mut gate, Instant::now() + wait);
                        Attempt::Retry
                    }
                }
            };
            if let Attempt::Done(result) = step {
                return result;
            }
        }
    }

    fn serve_cached(&self, source: Source, entry: Entry, stale: bool) -> Result<Fetched, FetchError> {
        self.stats_mut(source, |s| s.cache_hits += 1);
        if entry.status == 404 {
            return Err(FetchError::NotFound);
        }
        let body = entry.body_bytes();
        Ok(Fetched {
            status: entry.status,
            content_type: entry.content_type,
            body,
            fetched_at_ms: entry.fetched_at,
            from_cache: true,
            stale,
        })
    }

    fn availability(&self, source: Source, settings: &Settings) -> Result<(), FetchError> {
        if settings.offline {
            return Err(FetchError::Offline);
        }
        if let Some(reason) = settings.disabled_reason(source) {
            return Err(FetchError::Disabled(reason));
        }
        if let Some(sticky) = self.stats(source).sticky {
            return Err(FetchError::Unavailable(sticky));
        }
        Ok(())
    }

    fn note_error(&self, source: Source, err: &FetchError) {
        let msg = err.to_string();
        self.stats_mut(source, |s| {
            s.last_error = Some(msg);
            s.last_error_at_ms = Some(now_ms());
        });
    }

    fn stats(&self, source: Source) -> StatsSnapshot {
        let s = self.inner.sources[source.index()].stats.lock().unwrap_or_else(|e| e.into_inner());
        StatsSnapshot {
            requests: s.requests,
            cache_hits: s.cache_hits,
            last_error: s.last_error.clone(),
            last_error_at_ms: s.last_error_at_ms,
            sticky: s.sticky.clone(),
        }
    }

    fn stats_mut(&self, source: Source, f: impl FnOnce(&mut Stats)) {
        f(&mut self.inner.sources[source.index()].stats.lock().unwrap_or_else(|e| e.into_inner()));
    }
}

struct StatsSnapshot {
    requests: u64,
    cache_hits: u64,
    last_error: Option<String>,
    last_error_at_ms: Option<i64>,
    sticky: Option<String>,
}

fn transport_to_fetch_error(e: TransportError) -> FetchError {
    match e {
        TransportError::Network(m) => FetchError::Network(m),
        TransportError::NotRecorded(u) => FetchError::NotRecorded(u),
    }
}

fn push_next(gate: &mut Gate, at: Instant) {
    gate.next = Some(gate.next.map_or(at, |n| n.max(at)));
}

fn build_http_request(req: &FetchRequest, settings: &Settings) -> HttpRequest {
    let mut headers = vec![("User-Agent".to_owned(), settings.effective_user_agent())];
    if !req.binary {
        headers.push(("Accept".to_owned(), "application/json".to_owned()));
    }
    headers.extend(req.headers.iter().cloned());
    HttpRequest { source: req.source, method: req.method, url: req.url.clone(), headers, body: req.body.clone() }
}

fn header_u64(resp: &HttpResponse, name: &str) -> Option<u64> {
    resp.header(name)
        .and_then(|v| v.trim().parse::<f64>().ok())
        .filter(|v| v.is_finite() && *v >= 0.0)
        .map(|v| v as u64)
}

/// `Retry-After` in seconds (the HTTP-date form is ignored; the backoff applies then).
fn retry_after(resp: &HttpResponse) -> Option<Duration> {
    header_u64(resp, "retry-after").map(Duration::from_secs)
}

/// A pause the provider asks for through its rate-limit headers.
fn rate_window_pause(source: Source, resp: &HttpResponse) -> Option<Duration> {
    match source {
        Source::Discogs if header_u64(resp, "x-discogs-ratelimit-remaining") == Some(0) => Some(DISCOGS_WINDOW),
        Source::ListenBrainz if header_u64(resp, "x-ratelimit-remaining") == Some(0) => Some(
            header_u64(resp, "x-ratelimit-reset-in")
                .map(Duration::from_secs)
                .unwrap_or(Duration::from_secs(10))
                .min(MAX_RETRY_WAIT),
        ),
        _ => None,
    }
}

/// Provider-level JSON errors: AcoustID `{"status":"error","error":{"code":N,"message":…}}`,
/// Last.fm `{"error":N,"message":…}` (6 = not found).
fn provider_error(source: Source, resp: &HttpResponse) -> Option<FetchError> {
    let parse = || serde_json::from_slice::<serde_json::Value>(&resp.body).ok();
    match source {
        Source::AcoustId => {
            let v = parse()?;
            if v.get("status").and_then(|s| s.as_str()) != Some("error") {
                return None;
            }
            let err = v.get("error");
            let code = err.and_then(|e| e.get("code")).and_then(|c| c.as_i64()).unwrap_or(0);
            let message =
                err.and_then(|e| e.get("message")).and_then(|m| m.as_str()).unwrap_or("unknown error").to_owned();
            Some(FetchError::Provider { code, message })
        }
        Source::LastFm => {
            let v = parse()?;
            let code = v.get("error").and_then(|c| c.as_i64())?;
            if code == 6 {
                return Some(FetchError::NotFound);
            }
            let message = v.get("message").and_then(|m| m.as_str()).unwrap_or("unknown error").to_owned();
            Some(FetchError::Provider { code, message })
        }
        _ => None,
    }
}

/// Errors that switch a source off until the settings change (ADR 0004 for AcoustID).
fn sticky_reason(source: Source, err: &FetchError, settings: &Settings) -> Option<String> {
    match (source, err) {
        (Source::AcoustId, FetchError::Provider { code: code @ (4 | 6 | 21), message }) => {
            Some(format!("AcoustID refused the keys (error {code}): {message}"))
        }
        (Source::LastFm, FetchError::Provider { code: code @ (10 | 26), message }) => {
            Some(format!("Last.fm refused the API key (error {code}): {message}"))
        }
        (Source::Discogs, FetchError::Status { status: 401, .. }) if settings.discogs_token().is_some() => {
            Some("Discogs refused the token (HTTP 401)".to_owned())
        }
        _ => None,
    }
}

fn truncate_body(body: &[u8]) -> String {
    let text = String::from_utf8_lossy(body);
    let text = text.trim();
    match text.char_indices().nth(ERROR_BODY_LIMIT) {
        Some((i, _)) => format!("{}…", &text[..i]),
        None => text.to_owned(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn source_serde_names_match_as_str() {
        for s in Source::ALL {
            assert_eq!(serde_json::to_value(s).unwrap(), serde_json::Value::from(s.as_str()));
        }
    }

    #[test]
    fn switched_off_sources_are_disabled() {
        let s = Settings { disabled_sources: vec![Source::Wikipedia], ..Settings::default() };
        assert!(s.disabled_reason(Source::Wikipedia).is_some());
        assert!(s.disabled_reason(Source::MusicBrainz).is_none());
    }

    #[test]
    fn keyless_sources_need_a_key() {
        let s = Settings::default();
        for source in [Source::Discogs, Source::AcoustId, Source::LastFm] {
            assert!(s.needs_key(source), "{source:?}");
        }
        assert!(!s.needs_key(Source::MusicBrainz) && !s.needs_key(Source::Wikipedia));
    }

    #[test]
    fn canonical_url_sorts_and_drops_secrets() {
        let a = canonical_url("https://x.org/2.0/?method=album.getinfo&api_key=SECRET&artist=A%20B&format=json#frag");
        let b = canonical_url("https://x.org/2.0/?format=json&artist=A+B&method=album.getinfo");
        assert_eq!(a, b);
        assert!(!a.contains("SECRET"));
        assert_eq!(canonical_url("https://x.org/a?api_key=1"), "https://x.org/a");
        assert_eq!(
            canonical_key(Method::Post, "https://x.org/a", Some(b"{}")),
            format!("POST https://x.org/a sha256:{}", hex::encode(Sha256::digest(b"{}")))
        );
    }

    #[test]
    fn redact_url_keeps_order() {
        assert_eq!(redact_url("https://x.org/?b=2&api_key=S&a=1"), "https://x.org/?b=2&a=1");
        assert_eq!(redact_url("https://x.org/?b=2"), "https://x.org/?b=2");
    }

    #[test]
    fn source_names_round_trip() {
        for s in Source::ALL {
            assert_eq!(s.as_str().parse::<Source>().unwrap(), s);
            assert_eq!(Source::ALL[s.index()], s);
        }
    }

    #[test]
    fn settings_debug_hides_secrets() {
        let s = Settings { discogs_token: Some("TOPSECRET".into()), ..Settings::default() };
        let dbg = format!("{s:?}");
        assert!(!dbg.contains("TOPSECRET"));
        assert!(dbg.contains("<set>"));
    }

    #[test]
    fn redacts_urls_in_error_text() {
        assert_eq!(
            redact_text("error sending request for url (https://x.org/?api_key=K&a=1)"),
            "error sending request for url https://x.org/?a=1"
        );
    }
}
