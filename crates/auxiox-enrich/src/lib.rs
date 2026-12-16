//! The metadata pipeline (§6): matching local albums to MusicBrainz releases (§6.4),
//! building entities and merged credits from MusicBrainz, Discogs and tags (§6.2), enriching
//! artists, albums, labels and studios, and the review actions (§6.5).
//!
//! Network calls go through `auxiox-metadata` (rate limits, cache, offline mode); database
//! writes for one album happen in one transaction after its data has been fetched.

pub mod candidate;
pub mod discogs;
pub mod enrich;
pub mod ingest;
pub mod local;
pub mod mbclaims;
pub mod pipeline;
pub mod review;
pub mod worker;

use std::sync::{Arc, RwLock};

use auxiox_db::{Db, DbError};
use auxiox_match::Weights;
use auxiox_metadata::{FetchError, Metadata};

#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error(transparent)]
    Db(#[from] DbError),
    #[error("{0}")]
    Fetch(#[from] FetchError),
    #[error("{0}")]
    Invalid(String),
    #[error("not found: {0}")]
    NotFound(String),
}

pub type Result<T, E = Error> = std::result::Result<T, E>;

impl From<sqlx::Error> for Error {
    fn from(e: sqlx::Error) -> Self {
        Error::Db(DbError::from(e))
    }
}

impl Error {
    /// True when the failure is about reaching a source (offline, network, rate limit),
    /// not about the album: the album is retried when the sources come back.
    pub fn is_source_unavailable(&self) -> bool {
        matches!(
            self,
            Error::Fetch(
                FetchError::Offline
                    | FetchError::Disabled(_)
                    | FetchError::Network(_)
                    | FetchError::Status { .. }
                    | FetchError::Unavailable(_)
                    | FetchError::NotRecorded(_)
            )
        )
    }
}

/// Matching options from the config (§3 `[metadata]`).
#[derive(Debug, Clone)]
pub struct Options {
    pub auto_accept: f64,
    pub review: f64,
    pub weights: Weights,
    /// Ordered preference for Wikipedia text.
    pub languages: Vec<String>,
    /// How many search results the spec's step 3 takes (§6.4: top 10).
    pub search_candidates: usize,
    /// Of those, how many get a full lookup and a score: each lookup is one MusicBrainz
    /// request (1/s), so this bounds the time per album.
    pub max_lookups: usize,
    /// Two different releases scoring within this margin of each other cannot be told
    /// apart (same tracklist, other edition): the album goes to review.
    pub ambiguity_margin: f64,
    /// Tracks fingerprinted per album (§6.4 step 4).
    pub fingerprint_tracks: usize,
}

impl Default for Options {
    fn default() -> Self {
        Options {
            auto_accept: 0.90,
            review: 0.60,
            weights: Weights::default(),
            languages: vec!["en".into()],
            search_candidates: 10,
            max_lookups: 5,
            ambiguity_margin: 0.02,
            fingerprint_tracks: 5,
        }
    }
}

/// Shared handle used by the job runtime and the API.
#[derive(Clone)]
pub struct Enricher(Arc<Inner>);

pub struct Inner {
    pub db: Db,
    pub md: Metadata,
    opts: RwLock<Options>,
}

impl std::ops::Deref for Enricher {
    type Target = Inner;
    fn deref(&self) -> &Inner {
        &self.0
    }
}

impl Enricher {
    pub fn new(db: Db, md: Metadata, opts: Options) -> Self {
        Enricher(Arc::new(Inner { db, md, opts: RwLock::new(opts) }))
    }

    pub fn options(&self) -> Options {
        self.opts.read().map(|o| o.clone()).unwrap_or_default()
    }

    pub fn set_options(&self, o: Options) {
        if let Ok(mut g) = self.opts.write() {
            *g = o;
        }
    }
}
