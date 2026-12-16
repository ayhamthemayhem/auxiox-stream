//! MusicBrainz releases as matcher candidates, and the edition summary the review UI shows
//! for each candidate (REV-002).

use auxiox_core::tags::year_of;
use auxiox_match::{Candidate, CandidateTrack, Score};
use auxiox_metadata::musicbrainz::{self as mb, Release, credit_text};
use serde::{Deserialize, Serialize};

/// Edition details of a candidate, stored as `match_candidate.summary`.
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct CandidateSummary {
    pub title: String,
    pub disambiguation: Option<String>,
    pub artist: String,
    pub date: Option<String>,
    pub country: Option<String>,
    pub labels: Vec<LabelLine>,
    pub barcode: Option<String>,
    pub formats: Vec<String>,
    pub track_count: usize,
    pub status: Option<String>,
    pub release_group_id: Option<String>,
    /// Front cover thumbnail (Cover Art Archive), if the release has one.
    pub cover_url: Option<String>,
    pub url: String,
    /// Tracklist for the alignment view (REV-003).
    pub tracks: Vec<SummaryTrack>,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct LabelLine {
    pub name: Option<String>,
    pub catalog_number: Option<String>,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct SummaryTrack {
    pub disc: u32,
    pub position: u32,
    pub number: String,
    pub title: String,
    pub artist: String,
    pub length_ms: Option<i64>,
}

fn nonempty(s: &Option<String>) -> Option<String> {
    s.as_ref().map(|s| s.trim().to_string()).filter(|s| !s.is_empty())
}

/// The release's tracks in order, with their medium position (1-based).
pub fn release_tracks(r: &Release) -> impl Iterator<Item = (u32, &mb::Medium, &mb::Track)> {
    r.media.iter().enumerate().flat_map(|(i, m)| {
        let disc = m.position.unwrap_or(i as u32 + 1);
        m.tracks.iter().map(move |t| (disc, m, t))
    })
}

pub fn from_release(r: &Release) -> Candidate {
    let tracks = release_tracks(r)
        .map(|(disc, _, t)| CandidateTrack {
            disc,
            position: t.position,
            number: t.number.clone(),
            title: t.title.clone(),
            length_ms: t.length.or_else(|| t.recording.as_ref().and_then(|r| r.length)).map(|l| l as i64),
            recording_id: t.recording.as_ref().map(|r| r.id.clone()).unwrap_or_default(),
        })
        .collect();
    Candidate {
        id: r.id.clone(),
        title: r.title.clone(),
        artist: credit_text(&r.artist_credit),
        tracks,
        media_formats: r.media.iter().map(|m| m.format.clone().unwrap_or_default()).collect(),
        barcode: nonempty(&r.barcode),
        catalog_numbers: r.label_info.iter().filter_map(|li| nonempty(&li.catalog_number)).collect(),
        labels: r.label_info.iter().filter_map(|li| li.label.as_ref().map(|l| l.name.clone())).collect(),
        year: r.date.as_deref().and_then(year_of),
        country: nonempty(&r.country),
        search_score: None,
    }
}

pub fn summary_of(r: &Release, musicbrainz_web: &str) -> CandidateSummary {
    let has_front = r.cover_art_archive.as_ref().is_some_and(|c| c.front);
    CandidateSummary {
        title: r.title.clone(),
        disambiguation: Some(r.disambiguation.clone()).filter(|s| !s.is_empty()),
        artist: credit_text(&r.artist_credit),
        date: nonempty(&r.date),
        country: nonempty(&r.country),
        labels: r
            .label_info
            .iter()
            .map(|li| LabelLine {
                name: li.label.as_ref().map(|l| l.name.clone()),
                catalog_number: nonempty(&li.catalog_number),
            })
            .collect(),
        barcode: nonempty(&r.barcode),
        formats: r.media.iter().map(|m| m.format.clone().unwrap_or_else(|| "Unknown".into())).collect(),
        track_count: r.media.iter().map(|m| m.tracks.len()).sum(),
        status: r.status.clone(),
        release_group_id: r.release_group.as_ref().map(|g| g.id.clone()),
        cover_url: has_front.then(|| format!("https://coverartarchive.org/release/{}/front-250", r.id)),
        url: format!("{}/release/{}", musicbrainz_web.trim_end_matches('/'), r.id),
        tracks: release_tracks(r)
            .map(|(disc, _, t)| SummaryTrack {
                disc,
                position: t.position,
                number: t.number.clone(),
                title: t.title.clone(),
                artist: credit_text(&t.artist_credit),
                length_ms: t.length.map(|l| l as i64),
            })
            .collect(),
    }
}

/// One scored candidate, ready to store.
#[derive(Clone, Debug)]
pub struct Scored {
    pub source: &'static str,
    pub source_id: String,
    pub found_by: &'static str,
    pub score: Score,
    pub summary: CandidateSummary,
}
