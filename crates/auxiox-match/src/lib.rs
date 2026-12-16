//! Release matching (§6.4): scores candidate releases against a local album and aligns
//! local files to release tracks (MATCH-001, MATCH-002).
//!
//! Everything here is pure: no I/O, no async, no logging. The caller gathers the local
//! album and the candidates, calls [`score`] for each candidate and [`decide`] on the best
//! total. A [`Score`] carries one explained part per signal and the track [`Alignment`], so
//! the review queue can show why a candidate scored as it did (REV-002, REV-003).

mod align;
mod hungarian;
mod score;
mod similarity;

pub use align::align;
pub use hungarian::hungarian;
pub use score::score;
pub use similarity::{jaro_winkler, title_similarity};

use serde::{Deserialize, Serialize};

/// One local file.
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct LocalTrack {
    /// DISCNUMBER or the CD1/CD2 folder; `None` (or 0) means unknown.
    pub disc: Option<u32>,
    /// Numeric track number if known.
    pub position: Option<u32>,
    /// The number as tagged or printed, e.g. "A1" or "3".
    pub number: Option<String>,
    /// Tag title, or the title parsed from the file name for untagged files.
    pub title: String,
    pub duration_ms: Option<i64>,
    /// MusicBrainz recording IDs from tags or AcoustID for this file.
    pub recording_ids: Vec<String>,
}

/// The local album as the scanner grouped it.
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct LocalAlbum {
    pub title: Option<String>,
    pub artist: Option<String>,
    pub tracks: Vec<LocalTrack>,
    /// TOTALTRACKS (summed over discs if tagged per disc), so partial albums can say how
    /// many tracks the full album has.
    pub total_tracks: Option<u32>,
    pub disc_count: Option<u32>,
    pub barcode: Option<String>,
    pub catalog_number: Option<String>,
    pub label: Option<String>,
    pub year: Option<i32>,
    /// E.g. "CD", "12\" Vinyl", "Digital Media".
    pub format: Option<String>,
}

/// One track of a candidate release.
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct CandidateTrack {
    /// Medium position, 1-based.
    pub disc: u32,
    pub position: u32,
    pub number: String,
    pub title: String,
    pub length_ms: Option<i64>,
    pub recording_id: String,
}

/// A candidate release from a search, a fingerprint lookup or a tag ID.
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct Candidate {
    /// Release MBID, or "discogs:<id>".
    pub id: String,
    pub title: String,
    /// Artist credit as one string.
    pub artist: String,
    pub tracks: Vec<CandidateTrack>,
    /// One per medium.
    pub media_formats: Vec<String>,
    pub barcode: Option<String>,
    pub catalog_numbers: Vec<String>,
    pub labels: Vec<String>,
    pub year: Option<i32>,
    pub country: Option<String>,
    /// The provider's own score, 0..1. Informative only: not used by [`score`].
    pub search_score: Option<f64>,
}

/// Relative weights of the score parts. They need not sum to 1: the parts that have data
/// are renormalised. Negative or non-finite weights count as 0.
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct Weights {
    pub track_count: f64,
    pub durations: f64,
    pub track_titles: f64,
    pub album_title: f64,
    pub album_artist: f64,
    pub identifiers: f64,
    pub year: f64,
    pub format: f64,
    pub disc_count: f64,
    pub fingerprints: f64,
}

impl Default for Weights {
    fn default() -> Self {
        Self {
            track_count: 0.14,
            durations: 0.24,
            track_titles: 0.20,
            album_title: 0.08,
            album_artist: 0.08,
            identifiers: 0.07,
            year: 0.05,
            format: 0.03,
            disc_count: 0.05,
            fingerprints: 0.06,
        }
    }
}

/// One explained part of a [`Score`].
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct ScorePart {
    /// "track_count", "durations", "track_titles", "album_title", "album_artist",
    /// "identifiers", "year", "format", "disc_count" or "fingerprints".
    pub key: String,
    /// Human label, e.g. "Track lengths".
    pub label: String,
    /// 0..1.
    pub value: f64,
    /// Effective weight after renormalising; 0 for a part without data.
    pub weight: f64,
    /// E.g. "8 of 8 within 3 s", or "no data".
    pub detail: String,
}

/// A local file linked to a release track.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Pair {
    /// Index into the local tracks.
    pub local: usize,
    /// Index into the candidate tracks.
    pub candidate: usize,
    /// Local duration minus release length, when both are known.
    pub duration_diff_ms: Option<i64>,
    /// [`title_similarity`] of the two titles; 0 when either title is empty.
    pub title_similarity: f64,
}

/// Files linked to release tracks (MATCH-001), sorted by candidate index.
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct Alignment {
    pub pairs: Vec<Pair>,
    /// Local files that align to nothing (flagged, MATCH-002).
    pub extra_local: Vec<usize>,
    /// Candidate tracks without a file.
    pub missing: Vec<usize>,
}

/// The result of scoring one candidate.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Score {
    /// 0..1.
    pub total: f64,
    /// Every part, in a fixed order; parts without data have weight 0.
    pub parts: Vec<ScorePart>,
    pub alignment: Alignment,
    /// One line for the review list, e.g. "8/8 tracks aligned, lengths within 3 s, titles 98 % similar".
    pub summary: String,
}

/// What to do with the best candidate (§6.4 step 6).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Decision {
    Accept,
    Review,
    Reject,
}

/// `total >= auto_accept` → accept, `total >= review` → review, otherwise reject.
/// A NaN total is rejected.
pub fn decide(total: f64, auto_accept: f64, review: f64) -> Decision {
    if total >= auto_accept {
        Decision::Accept
    } else if total >= review {
        Decision::Review
    } else {
        Decision::Reject
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn decide_uses_inclusive_thresholds() {
        assert_eq!(decide(0.95, 0.90, 0.60), Decision::Accept);
        assert_eq!(decide(0.90, 0.90, 0.60), Decision::Accept);
        assert_eq!(decide(0.89, 0.90, 0.60), Decision::Review);
        assert_eq!(decide(0.60, 0.90, 0.60), Decision::Review);
        assert_eq!(decide(0.59, 0.90, 0.60), Decision::Reject);
        assert_eq!(decide(f64::NAN, 0.90, 0.60), Decision::Reject);
    }

    #[test]
    fn decision_serialises_snake_case() {
        assert_eq!(serde_json::to_string(&Decision::Accept).unwrap(), "\"accept\"");
        assert_eq!(serde_json::from_str::<Decision>("\"review\"").unwrap(), Decision::Review);
    }

    #[test]
    fn weights_deserialise_with_defaults() {
        let w: Weights = serde_json::from_str(r#"{"durations": 0.5}"#).unwrap();
        assert_eq!(w.durations, 0.5);
        assert_eq!(w.track_titles, Weights::default().track_titles);
    }
}
