//! Bodies for the metadata milestone (M2): album and person page sections (§6.7, §6.8),
//! labels, studios and works, overrides (DM-001), the review queue (§6.5), search (§6.10)
//! and the metadata admin panel. Re-exported from [`crate::dto`].

use serde::{Deserialize, Serialize};
use utoipa::{IntoParams, ToSchema};

use crate::dto::AlbumCard;

// ---------------------------------------------------------------------------------------
// Shared page sections
// ---------------------------------------------------------------------------------------

/// A Wikipedia (or other) description with its source and licence line (§6.7 "About").
#[derive(Debug, Clone, Serialize, ToSchema)]
pub struct Description {
    pub language: String,
    pub text: String,
    pub source: String,
    pub source_url: Option<String>,
    pub license: Option<String>,
    pub fetched_at: String,
}

#[derive(Debug, Clone, Serialize, ToSchema)]
pub struct ExternalLink {
    /// `musicbrainz`, `discogs`, `wikipedia`, `wikidata`, `official`, `bandcamp`, …
    pub kind: String,
    pub url: String,
    pub source: String,
}

#[derive(Debug, Clone, Serialize, ToSchema)]
pub struct WeightedTag {
    pub name: String,
    /// `musicbrainz`, `discogs`, `tags`, `lastfm`, `listenbrainz`.
    pub source: String,
    pub weight: f64,
}

/// Global listener numbers from Last.fm or ListenBrainz, labelled with source and date.
#[derive(Debug, Clone, Serialize, ToSchema)]
pub struct ListenerStat {
    pub source: String,
    pub listeners: Option<i64>,
    pub plays: Option<i64>,
    pub fetched_at: String,
}

#[derive(Debug, Clone, Serialize, ToSchema)]
pub struct ImageInfo {
    pub id: String,
    /// `front`, `back`, `booklet`, `medium`, `photo`, …
    pub kind: String,
    /// `folder`, `embedded`, `coverartarchive`, `commons`.
    pub source: String,
    pub source_url: Option<String>,
    pub attribution: Option<String>,
    pub license: Option<String>,
    pub comment: Option<String>,
    pub width: Option<i64>,
    pub height: Option<i64>,
}

/// A field the user (or the admin, for everyone) changed (DM-001). The value shown in the
/// page already includes it.
#[derive(Debug, Clone, Serialize, ToSchema)]
pub struct OverrideInfo {
    pub entity_type: String,
    pub entity_id: String,
    pub field: String,
    pub value: String,
    /// `user` or `global`.
    pub scope: String,
}

// ---------------------------------------------------------------------------------------
// Album page (§6.7)
// ---------------------------------------------------------------------------------------

/// One credit on a release (§6.7 section 4).
#[derive(Debug, Clone, Serialize, ToSchema)]
pub struct CreditEntry {
    pub id: String,
    /// `main_artists`, `writing`, `performance`, `production`, `engineering`, `studios`,
    /// `artwork`, `business`, `other` (§6.3).
    pub category: String,
    pub category_label: String,
    pub role: String,
    pub role_label: String,
    pub instrument: Option<String>,
    /// `lead`, `additional`, `guest`, `solo`, `assistant`, `co`, `executive`, …
    pub attributes: Vec<String>,
    pub note: Option<String>,
    /// One of artist, label or place is set.
    pub artist_id: Option<String>,
    pub label_id: Option<String>,
    pub place_id: Option<String>,
    pub name: String,
    /// The name as printed on this release, when it differs.
    pub credited_as: Option<String>,
    /// Empty: the whole release.
    pub track_ids: Vec<String>,
    /// The same tracks as printed ("2", "A1", "2-5" on multi-disc releases).
    pub track_numbers: Vec<String>,
    /// A Discogs track range that matched no track (CR-004).
    pub unresolved_tracks: Option<String>,
    /// Studio dates.
    pub date_begin: Option<String>,
    pub date_end: Option<String>,
    /// `musicbrainz`, `discogs`, `tags`, `user`.
    pub sources: Vec<String>,
    /// Hidden by an admin; only admins see hidden credits.
    pub hidden: bool,
}

/// Discogs-only facts (CR-008): format descriptions, matrix/runout and other identifiers,
/// notes.
#[derive(Debug, Clone, Serialize, ToSchema)]
pub struct DiscogsExtras {
    pub url: Option<String>,
    pub formats: Vec<DiscogsFormat>,
    pub identifiers: Vec<DiscogsIdentifier>,
    pub notes: Option<String>,
    pub styles: Vec<String>,
    pub fetched_at: Option<String>,
}

#[derive(Debug, Clone, Serialize, ToSchema)]
pub struct DiscogsFormat {
    pub name: String,
    pub qty: Option<String>,
    pub descriptions: Vec<String>,
    pub text: Option<String>,
}

#[derive(Debug, Clone, Serialize, ToSchema)]
pub struct DiscogsIdentifier {
    /// e.g. `Matrix / Runout`, `Rights Society`.
    #[serde(rename = "type")]
    pub kind: String,
    pub value: String,
    pub description: Option<String>,
}

/// A local folder that plays this release, and how it was matched (admin "Fix match").
#[derive(Debug, Clone, Serialize, ToSchema)]
pub struct LocalMatch {
    pub local_album_id: String,
    pub folder: String,
    /// `matched`, `review`, `unmatched`, `not_on_musicbrainz`.
    pub status: String,
    /// `tag_mbid`, `discogs_id`, `search`, `fingerprint`, `user`.
    pub source: Option<String>,
    pub score: Option<f64>,
    pub by_user: bool,
}

/// A local file of a matched album that fits no track of the release (MATCH-002).
#[derive(Debug, Clone, Serialize, ToSchema)]
pub struct ExtraFile {
    pub id: String,
    pub file_name: String,
    pub duration_ms: i64,
    pub title: Option<String>,
}

/// Album page sections that need the metadata sources: ED-004 other editions are in
/// `AlbumDetail.editions` with `in_library = false`.
#[derive(Debug, Clone, Serialize, ToSchema)]
pub struct AlbumAbout {
    /// Preferred language first.
    pub descriptions: Vec<Description>,
    /// MusicBrainz genres first, then Discogs styles and tag genres.
    pub genres: Vec<WeightedTag>,
    /// Last.fm and ListenBrainz tags with weights.
    pub tags: Vec<WeightedTag>,
    pub listeners: Vec<ListenerStat>,
    pub links: Vec<ExternalLink>,
    pub more_by_artist: Vec<AlbumCard>,
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct PreferredEditionBody {
    /// `null` clears the choice.
    pub release_id: Option<String>,
    /// The admin's choice for everyone (ED-003) instead of the user's own.
    #[serde(default)]
    pub global: bool,
}

/// "Same person as…": the artist a tag-only artist is folded into.
#[derive(Debug, Deserialize, ToSchema)]
pub struct MergeArtistBody {
    pub into: String,
}

// ---------------------------------------------------------------------------------------
// Person page (§6.8)
// ---------------------------------------------------------------------------------------

#[derive(Debug, Clone, Serialize, ToSchema)]
pub struct Alias {
    pub name: String,
    pub sort_name: Option<String>,
    pub locale: Option<String>,
    pub primary: bool,
    #[serde(rename = "type")]
    pub kind: Option<String>,
}

/// A group member (on a group's page) or a group (on a member's page) (PER-002).
#[derive(Debug, Clone, Serialize, ToSchema)]
pub struct Membership {
    pub artist_id: String,
    pub name: String,
    /// Instruments and roles, e.g. "bass guitar, vocals".
    pub roles: Vec<String>,
    pub begin_date: Option<String>,
    pub end_date: Option<String>,
    pub ended: bool,
    pub original: bool,
}

/// A release group of the artist that is not in the library (PER-003 toggle off).
#[derive(Debug, Clone, Serialize, ToSchema)]
pub struct DiscographyEntry {
    pub id: String,
    pub title: String,
    pub primary_type: Option<String>,
    pub secondary_types: Vec<String>,
    pub first_release_date: Option<String>,
    pub mbid: Option<String>,
}

/// "Producer — 34 albums", "Bass — 112 tracks" (PER-003 Credits).
#[derive(Debug, Clone, Serialize, ToSchema)]
pub struct RoleCount {
    pub role: String,
    pub role_label: String,
    pub category: String,
    pub instrument: Option<String>,
    pub releases: i64,
    pub tracks: i64,
}

#[derive(Debug, Clone, Serialize, ToSchema)]
pub struct Collaborator {
    pub artist_id: String,
    pub name: String,
    /// Releases on which both have a credit.
    pub shared: i64,
}

/// The parts of the person page that come from the metadata sources.
#[derive(Debug, Clone, Serialize, ToSchema)]
pub struct ArtistAbout {
    pub image_id: Option<String>,
    pub image: Option<ImageInfo>,
    pub area: Option<String>,
    pub gender: Option<String>,
    pub ended: bool,
    pub aliases: Vec<Alias>,
    pub members: Vec<Membership>,
    pub member_of: Vec<Membership>,
    pub descriptions: Vec<Description>,
    pub genres: Vec<WeightedTag>,
    pub tags: Vec<WeightedTag>,
    pub listeners: Vec<ListenerStat>,
    pub links: Vec<ExternalLink>,
    /// Release groups as main artist that are not in the library.
    pub discography_elsewhere: Vec<DiscographyEntry>,
    /// Releases in the library that credit this artist (any role); `roles` counts per role.
    pub credit_count: i64,
    pub roles: Vec<RoleCount>,
    pub collaborators: Vec<Collaborator>,
    /// When the sources were last read; `null` while waiting in the queue.
    pub fetched_at: Option<String>,
}

/// One release on which the person has a credit (PER-003 Credits tab).
#[derive(Debug, Clone, Serialize, ToSchema)]
pub struct PersonCredit {
    pub credit_id: String,
    pub role: String,
    pub role_label: String,
    pub category: String,
    pub instrument: Option<String>,
    pub attributes: Vec<String>,
    pub credited_as: Option<String>,
    pub release_id: String,
    pub release_title: String,
    pub album_id: String,
    pub artist_credit: Option<String>,
    pub date: Option<String>,
    pub year: Option<i64>,
    pub cover_image_id: Option<String>,
    /// True when the credit covers the whole release.
    pub whole_release: bool,
    /// Tracks of the release the credit covers, and how many of those are on disk.
    pub credited_tracks: i64,
    pub track_count: i64,
    pub local_track_count: i64,
}

#[derive(Debug, Deserialize, IntoParams)]
pub struct CreditTracksQuery {
    /// Only this role (e.g. `producer`, `performer`).
    pub role: Option<String>,
    /// Only this instrument (with `role = performer`).
    pub instrument: Option<String>,
    pub year_from: Option<i64>,
    pub year_to: Option<i64>,
}

/// A track that can be played: the result of "play all" lists.
#[derive(Debug, Clone, Serialize, ToSchema)]
pub struct PlayableTrack {
    pub track_id: String,
    pub release_id: String,
    /// The album (release group) and edition the track is on, for "now playing".
    pub album_id: String,
    pub release_title: String,
    pub cover_image_id: Option<String>,
    pub title: String,
    pub artist_credit: Option<String>,
    /// The first artist in the track's credit, for a link from "now playing".
    pub artist_id: Option<String>,
    pub disc: i64,
    pub position: i64,
    pub length_ms: Option<i64>,
    /// The best local file for the track.
    pub file_id: Option<String>,
    /// That file's format, for the player's quality line.
    pub file: Option<crate::dto::FileInfo>,
}

#[derive(Debug, Clone, Serialize, ToSchema)]
pub struct WrittenWork {
    pub work_id: String,
    pub title: String,
    /// composer, lyricist, writer, …
    pub roles: Vec<String>,
    pub recordings_in_library: i64,
}

// ---------------------------------------------------------------------------------------
// Labels, studios, works (PER-005)
// ---------------------------------------------------------------------------------------

#[derive(Debug, Clone, Serialize, ToSchema)]
pub struct EntityRelease {
    pub release_id: String,
    pub album_id: String,
    pub title: String,
    pub artist_credit: Option<String>,
    pub date: Option<String>,
    pub cover_image_id: Option<String>,
    pub in_library: bool,
    /// Label pages: the catalogue number.
    pub catalog_number: Option<String>,
    /// Studio pages: recorded at, mixed at, …
    pub roles: Vec<String>,
}

#[derive(Debug, Clone, Serialize, ToSchema)]
pub struct LabelDetail {
    pub id: String,
    pub name: String,
    #[serde(rename = "type")]
    pub kind: Option<String>,
    pub country: Option<String>,
    pub disambiguation: Option<String>,
    pub label_code: Option<i64>,
    pub mbid: Option<String>,
    pub discogs_id: Option<i64>,
    pub descriptions: Vec<Description>,
    pub links: Vec<ExternalLink>,
    pub releases: Vec<EntityRelease>,
}

#[derive(Debug, Clone, Serialize, ToSchema)]
pub struct PlaceDetail {
    pub id: String,
    pub name: String,
    #[serde(rename = "type")]
    pub kind: Option<String>,
    pub address: Option<String>,
    pub area: Option<String>,
    pub coordinates: Option<String>,
    pub disambiguation: Option<String>,
    pub begin_date: Option<String>,
    pub end_date: Option<String>,
    pub mbid: Option<String>,
    pub descriptions: Vec<Description>,
    pub links: Vec<ExternalLink>,
    pub releases: Vec<EntityRelease>,
}

#[derive(Debug, Clone, Serialize, ToSchema)]
pub struct WorkWriter {
    pub artist_id: String,
    pub name: String,
    pub role: String,
    pub role_label: String,
    pub credited_as: Option<String>,
}

#[derive(Debug, Clone, Serialize, ToSchema)]
pub struct WorkDetail {
    pub id: String,
    pub title: String,
    #[serde(rename = "type")]
    pub kind: Option<String>,
    pub iswcs: Vec<String>,
    pub languages: Vec<String>,
    pub disambiguation: Option<String>,
    pub mbid: Option<String>,
    pub writers: Vec<WorkWriter>,
    /// Recordings of the work in the library (covers included).
    pub tracks: Vec<PlayableTrack>,
}

// ---------------------------------------------------------------------------------------
// Edits
// ---------------------------------------------------------------------------------------

#[derive(Debug, Deserialize, ToSchema)]
pub struct OverrideBody {
    /// `release`, `release_group`, `track`, `artist`.
    pub entity_type: String,
    pub entity_id: String,
    pub field: String,
    pub value: String,
    /// For everyone (admins only) instead of just this user.
    #[serde(default)]
    pub global: bool,
}

#[derive(Debug, Deserialize, IntoParams)]
pub struct OverrideKey {
    pub entity_type: String,
    pub entity_id: String,
    pub field: String,
    #[serde(default)]
    pub global: bool,
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct CreditPatch {
    pub hidden: bool,
}

// ---------------------------------------------------------------------------------------
// Review queue (§6.5)
// ---------------------------------------------------------------------------------------

#[derive(Debug, Deserialize, IntoParams)]
pub struct ReviewQuery {
    /// `review` (default), `unmatched`, `not_on_musicbrainz`, `matched`; comma-separated.
    pub status: Option<String>,
    /// `score` (default, highest first), `artist`, `added`.
    pub sort: Option<String>,
    pub limit: Option<i64>,
    pub offset: Option<i64>,
}

/// "Matched 3,120 of 5,480 editions" (SRC-002).
#[derive(Debug, Clone, Serialize, ToSchema)]
pub struct MatchProgress {
    pub text: String,
    pub total: i64,
    pub checked: i64,
    pub matched: i64,
    pub review: i64,
    pub unmatched: i64,
    pub not_on_musicbrainz: i64,
    /// Albums waiting for the matcher.
    pub pending: i64,
    /// Artists and albums waiting for enrichment.
    pub enrich_pending: i64,
}

#[derive(Debug, Clone, Serialize, ToSchema)]
pub struct ReviewItem {
    pub id: String,
    pub folder: String,
    pub title: Option<String>,
    pub artist: Option<String>,
    pub year: Option<i64>,
    pub file_count: i64,
    pub status: String,
    pub score: Option<f64>,
    pub error: Option<String>,
    pub release_id: Option<String>,
    pub cover_image_id: Option<String>,
    pub added_at: String,
    pub candidate_count: i64,
}

#[derive(Debug, Clone, Serialize, ToSchema)]
pub struct ReviewPage {
    pub items: Vec<ReviewItem>,
    pub progress: MatchProgress,
}

/// A local file in the review view (left side).
#[derive(Debug, Clone, Serialize, ToSchema)]
pub struct ReviewFile {
    pub id: String,
    pub file_name: String,
    pub disc: Option<i64>,
    pub track_number: Option<i64>,
    pub title: Option<String>,
    pub duration_ms: i64,
    pub quality: String,
}

/// One track of a candidate release.
#[derive(Debug, Clone, Serialize, ToSchema)]
pub struct CandidateTrack {
    pub disc: i64,
    pub number: String,
    pub title: String,
    pub artist: Option<String>,
    pub length_ms: Option<i64>,
}

/// File ↔ track pairing proposed by the matcher (REV-003). Indices point into
/// `ReviewDetail.files` and `Candidate.tracks`.
#[derive(Debug, Clone, Serialize, ToSchema)]
pub struct AlignedPair {
    pub file: usize,
    pub track: usize,
    pub duration_diff_ms: Option<i64>,
    pub title_similarity: f64,
}

/// Score breakdown (REV-002 "score with explanation").
#[derive(Debug, Clone, Serialize, ToSchema)]
pub struct ScorePart {
    /// `track_count`, `durations`, `track_titles`, `album_title`, `album_artist`,
    /// `identifiers`, `year`, `format`, `disc_count`, `fingerprints`.
    pub key: String,
    /// E.g. "Track lengths".
    pub label: String,
    /// 0..1.
    pub value: f64,
    /// Effective weight; 0 for a part without data.
    pub weight: f64,
    /// E.g. "8 of 8 within 3 s".
    pub detail: String,
}

#[derive(Debug, Clone, Serialize, ToSchema)]
pub struct Candidate {
    pub id: String,
    /// `musicbrainz` or `discogs`.
    pub source: String,
    pub source_id: String,
    /// `tag_mbid`, `discogs_id`, `search`, `fingerprint`, `manual`.
    pub found_by: String,
    pub score: f64,
    pub parts: Vec<ScorePart>,
    /// One line, e.g. "8/8 tracks aligned, lengths within 3 s, titles 98 % similar".
    pub summary: Option<String>,
    pub title: String,
    pub disambiguation: Option<String>,
    pub artist: Option<String>,
    pub date: Option<String>,
    pub country: Option<String>,
    /// "Label · cat. no." entries.
    pub labels: Vec<String>,
    pub barcode: Option<String>,
    pub formats: Vec<String>,
    pub track_count: i64,
    pub status: Option<String>,
    /// The front cover, served by this server (`/api/v1/review/{id}/candidates/{candidate_id}/cover`).
    pub cover_url: Option<String>,
    pub url: Option<String>,
    pub tracks: Vec<CandidateTrack>,
    pub alignment: Vec<AlignedPair>,
}

#[derive(Debug, Clone, Serialize, ToSchema)]
pub struct ReviewDetail {
    pub item: ReviewItem,
    pub files: Vec<ReviewFile>,
    pub candidates: Vec<Candidate>,
    /// The match decision was made by a user (REV-006).
    pub by_user: bool,
    pub source: Option<String>,
}

#[derive(Debug, Default, Deserialize, ToSchema)]
pub struct ReviewSearch {
    pub title: Option<String>,
    pub artist: Option<String>,
    pub barcode: Option<String>,
    /// A pasted MusicBrainz or Discogs URL (REV-004).
    pub url: Option<String>,
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct FileAssignment {
    pub file_id: String,
    /// Index into the candidate's `tracks`; `null` marks the file as extra.
    pub track: Option<usize>,
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct AcceptBody {
    pub candidate_id: String,
    /// The user's pairing (REV-003). Omit to keep the matcher's.
    pub assignments: Option<Vec<FileAssignment>>,
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct NotOnMusicBrainzBody {
    /// Link this Discogs release for credits and facts (REV-005).
    pub discogs_id: Option<u64>,
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct BulkAcceptBody {
    pub min_score: f64,
}

#[derive(Debug, Clone, Serialize, ToSchema)]
pub struct MatchResult {
    /// `matched`, `review`, `unmatched`, `skipped`, `not_on_musicbrainz`.
    pub status: String,
    pub release_id: Option<String>,
    pub album_id: Option<String>,
    pub score: Option<f64>,
}

#[derive(Debug, Clone, Serialize, ToSchema)]
pub struct Count {
    pub count: u64,
}

// ---------------------------------------------------------------------------------------
// Search (§6.10)
// ---------------------------------------------------------------------------------------

#[derive(Debug, Deserialize, IntoParams)]
pub struct SearchQuery {
    /// Free text with optional filters: `artist:`, `album:`, `year:1970..1979`, `label:`,
    /// `role:producer`, `genre:`, `format:dsd`, `quality:hires`.
    pub q: String,
    /// Results per type (default 8, at most 50).
    pub limit: Option<usize>,
}

#[derive(Debug, Clone, Serialize, ToSchema)]
pub struct SearchHit {
    pub id: String,
    pub name: String,
    /// Playlists: "12 tracks", or "Owner name · 12 tracks" for one shared by another user.
    pub subtitle: Option<String>,
    pub image_id: Option<String>,
    pub score: f64,
    /// Tracks: the album (release group) to open.
    pub album_id: Option<String>,
    /// Tracks: the edition the track is on.
    pub release_id: Option<String>,
    /// Why it matched when the name doesn't show it: `other_text` (an alias or a sort name; a
    /// playlist's description) or `spelling` (a close spelling of the query).
    pub matched: Option<String>,
}

#[derive(Debug, Clone, Serialize, ToSchema)]
pub struct SearchGroup {
    /// `artist`, `person`, `release_group`, `track`, `work`, `label`, `place`, `playlist`.
    #[serde(rename = "type")]
    pub kind: String,
    pub hits: Vec<SearchHit>,
}

#[derive(Debug, Clone, Serialize, ToSchema)]
pub struct SearchResults {
    /// Best group first.
    pub groups: Vec<SearchGroup>,
}

// ---------------------------------------------------------------------------------------
// Admin: sources, secrets, unmapped roles
// ---------------------------------------------------------------------------------------

#[derive(Debug, Clone, Serialize, ToSchema)]
pub struct SourceInfo {
    pub source: String,
    pub enabled: bool,
    pub reason: Option<String>,
    /// Switched off in the admin UI (can be switched back on there).
    pub switched_off: bool,
    /// Switched off in the config file.
    pub off_in_config: bool,
    /// Lacks a key or token it cannot work without (set one under API keys).
    pub needs_key: bool,
    pub requests: u64,
    pub cache_hits: u64,
    pub last_error: Option<String>,
    pub last_error_at: Option<String>,
}

#[derive(Debug, Clone, Serialize, ToSchema)]
pub struct SecretInfo {
    pub name: String,
    pub config_key: String,
    /// `settings` (set here, stored encrypted), `config` or `unset`.
    pub origin: String,
    pub updated_at: Option<String>,
}

#[derive(Debug, Clone, Serialize, ToSchema)]
pub struct UnmappedRole {
    pub source: String,
    pub role_raw: String,
    pub count: i64,
    pub example: Option<String>,
    pub last_seen: String,
}

#[derive(Debug, Clone, Serialize, ToSchema)]
pub struct MetadataAdmin {
    pub offline: bool,
    pub auto_accept_threshold: f64,
    pub review_threshold: f64,
    pub sources: Vec<SourceInfo>,
    pub secrets: Vec<SecretInfo>,
    pub progress: MatchProgress,
    pub unmapped_roles: Vec<UnmappedRole>,
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct SecretBody {
    /// Empty or `null` removes the stored value (the config file's applies again).
    pub value: Option<String>,
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct SourceBody {
    pub enabled: bool,
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct RematchAllBody {
    /// Only albums that are not matched yet.
    #[serde(default = "yes")]
    pub only_unmatched: bool,
}

fn yes() -> bool {
    true
}

#[derive(Debug, Deserialize, IntoParams)]
pub struct StreamQuery {
    /// `original` (the default; transcoding profiles come with playback).
    pub profile: Option<String>,
}
