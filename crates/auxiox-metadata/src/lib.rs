//! Metadata providers for Auxiox (spec §6.1).
//!
//! [`http`] is the single client layer every external metadata call goes through (ARCH-005):
//! per-source rate limits, a meaningful `User-Agent`, retries with backoff, an on-disk response
//! cache with TTLs (SRC-001, SRC-004), offline mode, enable switches and sticky errors.
//! The provider modules are thin typed clients on top of it. [`replay`] serves recorded
//! exchanges instead of the network, for tests (§13.1).

pub mod acoustid;
mod cache;
pub mod coverart;
pub mod discogs;
pub mod http;
pub mod lastfm;
pub mod listenbrainz;
pub mod musicbrainz;
pub mod replay;
mod util;
pub mod wikimedia;

pub use http::{
    FetchError, HttpRequest, HttpResponse, LiveTransport, Metadata, Method, Settings, Source, SourceStatus, Transport,
    TransportError,
};
