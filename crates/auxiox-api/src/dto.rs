//! Request and response bodies. These types define the OpenAPI document from which the
//! web client's TypeScript types are generated (API-007).

use serde::{Deserialize, Serialize};
use utoipa::{IntoParams, ToSchema};

pub use crate::dto_meta::*;

// ---------------------------------------------------------------------------------------
// Auth, users, devices
// ---------------------------------------------------------------------------------------

#[derive(Debug, Serialize, ToSchema)]
pub struct Me {
    pub id: String,
    pub username: String,
    pub display_name: String,
    /// `admin` or `member`.
    pub role: String,
    pub device_id: String,
    /// Send as `X-CSRF-Token` on state-changing requests when using cookie auth.
    pub csrf_token: String,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct AuthStatus {
    /// True until the first admin has been created (AUTH-001).
    pub setup_required: bool,
    pub user: Option<Me>,
    pub version: String,
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct SetupRequest {
    pub username: String,
    pub password: String,
    pub display_name: Option<String>,
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct ChangePassword {
    pub current_password: String,
    pub new_password: String,
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct LoginRequest {
    pub username: String,
    pub password: String,
    /// Device name shown in the device list; defaults to one derived from the User-Agent.
    pub device_name: Option<String>,
    /// Return a bearer token in the response (for non-browser clients).
    #[serde(default)]
    pub issue_token: bool,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct LoginResponse {
    pub user: Me,
    pub token: Option<String>,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct User {
    pub id: String,
    pub username: String,
    pub display_name: String,
    pub role: String,
    pub created_at: String,
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct CreateUser {
    pub username: String,
    pub password: String,
    pub display_name: Option<String>,
    /// `admin` or `member` (default).
    pub role: Option<String>,
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct UpdateUser {
    pub display_name: Option<String>,
    pub role: Option<String>,
    pub password: Option<String>,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct Device {
    pub id: String,
    pub name: String,
    pub user_agent: Option<String>,
    pub last_ip: Option<String>,
    pub created_at: String,
    pub last_seen_at: String,
    /// The device making this request.
    pub current: bool,
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct RenameDevice {
    pub name: String,
}

// ---------------------------------------------------------------------------------------
// Library
// ---------------------------------------------------------------------------------------

#[derive(Debug, Serialize, ToSchema)]
pub struct LibraryStats {
    pub files: i64,
    pub tracks: i64,
    pub albums: i64,
    pub artists: i64,
    pub total_duration_ms: i64,
    pub total_size_bytes: i64,
    pub pending_analysis: i64,
    pub last_scan_at: Option<String>,
}

#[derive(Debug, Deserialize, IntoParams)]
#[into_params(parameter_in = Query)]
pub struct PageQuery {
    /// Cursor from a previous page's `next_cursor`.
    pub cursor: Option<String>,
    /// Page size, 1–500 (default 100).
    pub limit: Option<i64>,
}

#[derive(Debug, Clone, Copy, Deserialize, ToSchema, Default)]
#[serde(rename_all = "lowercase")]
pub enum AlbumSort {
    #[default]
    Title,
    Artist,
    Year,
    Added,
}

#[derive(Debug, Clone, Copy, Deserialize, ToSchema, Default, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum TrackSort {
    #[default]
    Title,
    /// Slowest first.
    Bpm,
    /// Round the Camelot wheel, then by tempo.
    Key,
}

#[derive(Debug, Deserialize, IntoParams)]
#[into_params(parameter_in = Query)]
pub struct TrackListQuery {
    /// Cursor from a previous page's `next_cursor`.
    pub cursor: Option<String>,
    /// Page size, 1–500 (default 100).
    pub limit: Option<i64>,
    /// `title` (default), `bpm` or `key`.
    pub sort: Option<TrackSort>,
    /// Only tracks at least this fast.
    pub bpm_min: Option<f64>,
    /// Only tracks at most this fast.
    pub bpm_max: Option<f64>,
    /// Only tracks in this key: Camelot ("8A"), Open Key ("1m") or a name ("Am").
    pub key: Option<String>,
    /// With `key`: also the keys that mix with it (relative key, one step either way on
    /// the Camelot wheel).
    pub mix: Option<bool>,
}

#[derive(Debug, Deserialize, IntoParams)]
#[into_params(parameter_in = Query)]
pub struct AlbumListQuery {
    pub cursor: Option<String>,
    pub limit: Option<i64>,
    /// `title` (default), `artist`, `year` or `added` (newest first).
    pub sort: Option<AlbumSort>,
}

/// One name in an artist credit, with the text that joins it to the next.
#[derive(Debug, Clone, Serialize, ToSchema)]
pub struct CreditName {
    pub artist_id: String,
    pub name: String,
    pub credited_as: String,
    pub join_phrase: String,
}

/// An album (release group) in lists.
#[derive(Debug, Clone, Serialize, ToSchema)]
pub struct AlbumCard {
    pub id: String,
    pub title: String,
    pub artist_credit: Option<String>,
    pub artist_id: Option<String>,
    pub year: Option<i64>,
    pub primary_type: Option<String>,
    pub secondary_types: Vec<String>,
    /// Editions of this album in the library (ED-001).
    pub edition_count: i64,
    pub cover_image_id: Option<String>,
    /// "Lossless 16/44.1", "Hi-Res 24/96", "DSD64", "Lossy" or "Mixed".
    pub quality: Option<String>,
    pub added_at: Option<String>,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct AlbumPage {
    pub items: Vec<AlbumCard>,
    pub next_cursor: Option<String>,
}

#[derive(Debug, Clone, Serialize, ToSchema)]
pub struct LabelRef {
    pub id: Option<String>,
    pub name: Option<String>,
    pub catalog_number: Option<String>,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct Edition {
    pub id: String,
    pub title: String,
    pub disambiguation: Option<String>,
    pub date: Option<String>,
    pub country: Option<String>,
    pub status: Option<String>,
    pub barcode: Option<String>,
    pub format: Option<String>,
    pub track_count: i64,
    pub local_track_count: i64,
    pub duration_ms: i64,
    pub quality: Option<String>,
    pub cover_image_id: Option<String>,
    pub in_library: bool,
    pub mbid: Option<String>,
    pub labels: Vec<LabelRef>,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct AlbumDetail {
    pub id: String,
    pub title: String,
    pub artist_credit: Vec<CreditName>,
    pub primary_type: Option<String>,
    pub secondary_types: Vec<String>,
    pub first_release_date: Option<String>,
    pub year: Option<i64>,
    pub mbid: Option<String>,
    pub cover_image_id: Option<String>,
    pub quality: Option<String>,
    pub genres: Vec<String>,
    pub editions: Vec<Edition>,
    /// The edition "play the album" uses (ED-003).
    pub preferred_edition_id: Option<String>,
    /// The user's own choice of edition, and the admin's choice for everyone (ED-003).
    pub preferred_edition_choice: Option<String>,
    pub preferred_edition_global: Option<String>,
    pub disambiguation: Option<String>,
    pub about: AlbumAbout,
    pub overrides: Vec<OverrideInfo>,
}

#[derive(Debug, Clone, Serialize, ToSchema)]
pub struct FileInfo {
    pub id: String,
    pub container: String,
    pub codec: Option<String>,
    pub sample_rate: Option<i64>,
    pub bit_depth: Option<i64>,
    pub channels: Option<i64>,
    pub bitrate: Option<i64>,
    pub lossless: bool,
    pub dsd_rate: Option<i64>,
    pub duration_ms: i64,
    pub size: i64,
    pub quality: String,
    /// Tempo and key are the recording's (SCAN-009): when this file has none, they come
    /// from another copy of the same track. A tagged value on any copy wins.
    pub tempo: Option<TempoInfo>,
    pub key: Option<KeyInfo>,
}

/// Where a tempo or key comes from (SCAN-009): a tagger's value wins over detection.
#[derive(Debug, Clone, Copy, Serialize, ToSchema, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum MeasureSource {
    Tags,
    Analysis,
}

/// A file's tempo.
#[derive(Debug, Clone, Serialize, ToSchema)]
pub struct TempoInfo {
    pub bpm: f64,
    pub source: MeasureSource,
}

/// A file's musical key, in the notations DJs and musicians use.
#[derive(Debug, Clone, Serialize, ToSchema)]
pub struct KeyInfo {
    /// 0–11 are C…B major, 12–23 C…B minor.
    pub code: i64,
    /// Camelot wheel code: "8A" is A minor, "8B" C major.
    pub camelot: String,
    /// Open Key code: "1m" is A minor.
    pub open_key: String,
    /// "A minor".
    pub name: String,
    /// "Am".
    pub short_name: String,
    pub source: MeasureSource,
}

impl TempoInfo {
    pub fn pick(detected: Option<f64>, tagged: Option<f64>) -> Option<TempoInfo> {
        match (tagged, detected) {
            (Some(bpm), _) => Some(TempoInfo { bpm, source: MeasureSource::Tags }),
            (None, Some(bpm)) => Some(TempoInfo { bpm, source: MeasureSource::Analysis }),
            (None, None) => None,
        }
    }
}

impl KeyInfo {
    pub fn pick(detected: Option<i64>, tagged: Option<i64>) -> Option<KeyInfo> {
        let (code, source) = match (tagged, detected) {
            (Some(c), _) => (c, MeasureSource::Tags),
            (None, Some(c)) => (c, MeasureSource::Analysis),
            (None, None) => return None,
        };
        let key = auxiox_audio::Key::from_code(code)?;
        Some(KeyInfo {
            code,
            camelot: key.camelot(),
            open_key: key.open_key(),
            name: key.name(),
            short_name: key.short_name(),
            source,
        })
    }
}

impl From<auxiox_db::browse::FileTech> for FileInfo {
    fn from(f: auxiox_db::browse::FileTech) -> Self {
        let q = auxiox_core::quality::FileQuality {
            lossless: f.is_lossless,
            dsd_rate: f.dsd_rate.filter(|_| f.is_dsd).map(|v| v as u32),
            sample_rate: f.sample_rate.map(|v| v as u32),
            bit_depth: f.bit_depth.map(|v| v as u32),
        };
        FileInfo {
            id: f.id,
            container: f.container,
            codec: f.codec,
            sample_rate: f.sample_rate,
            bit_depth: f.bit_depth,
            channels: f.channels,
            bitrate: f.bitrate,
            lossless: q.lossless,
            dsd_rate: q.dsd_rate.map(i64::from),
            duration_ms: f.duration_ms,
            size: f.size,
            quality: auxiox_core::quality::file_label(&q),
            tempo: TempoInfo::pick(f.bpm, f.tag_bpm),
            key: KeyInfo::pick(f.musical_key, f.tag_key),
        }
    }
}

#[derive(Debug, Serialize, ToSchema)]
pub struct Track {
    pub id: String,
    pub position: i64,
    /// As printed, e.g. "A1" on vinyl.
    pub number: String,
    pub title: String,
    /// Empty when the track artist is the album artist.
    pub artist_credit: Vec<CreditName>,
    pub length_ms: Option<i64>,
    pub recording_id: Option<String>,
    /// Local files that play this track (best first). Empty = missing (DM-002).
    pub files: Vec<FileInfo>,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct Medium {
    pub id: String,
    pub position: i64,
    pub format: Option<String>,
    pub title: Option<String>,
    pub tracks: Vec<Track>,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct AlbumSummary {
    pub id: String,
    pub title: String,
    pub primary_type: Option<String>,
    pub secondary_types: Vec<String>,
    pub first_release_date: Option<String>,
    pub year: Option<i64>,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct ReleaseDetail {
    pub id: String,
    pub title: String,
    pub disambiguation: Option<String>,
    pub status: Option<String>,
    pub date: Option<String>,
    pub country: Option<String>,
    pub barcode: Option<String>,
    pub packaging: Option<String>,
    pub artist_credit: Vec<CreditName>,
    pub mbid: Option<String>,
    pub discogs_release_id: Option<i64>,
    pub format: Option<String>,
    pub track_count: i64,
    pub local_track_count: i64,
    pub duration_ms: i64,
    pub quality: Option<String>,
    pub cover_image_id: Option<String>,
    /// Where the data comes from: `tags` until matched (M2).
    pub source: String,
    pub album: AlbumSummary,
    pub labels: Vec<LabelRef>,
    pub genres: Vec<String>,
    pub copyright: Option<String>,
    pub language: Option<String>,
    pub script: Option<String>,
    pub media: Vec<Medium>,
    /// Liner notes (§6.7 section 4), in display order.
    pub credits: Vec<CreditEntry>,
    /// Cover gallery: front, back, booklet, medium (§6.7 header).
    pub images: Vec<ImageInfo>,
    pub discogs: Option<DiscogsExtras>,
    pub links: Vec<ExternalLink>,
    /// Local folders that play this release (admin "Fix match").
    pub matches: Vec<LocalMatch>,
    /// Local files that fit no track of the release.
    pub extra_files: Vec<ExtraFile>,
    pub overrides: Vec<OverrideInfo>,
    /// When MusicBrainz was last read for this release.
    pub fetched_at: Option<String>,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct ArtistCard {
    pub id: String,
    pub name: String,
    pub sort_name: String,
    pub disambiguation: Option<String>,
    pub album_count: i64,
    pub track_count: i64,
    pub image_id: Option<String>,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct ArtistPage {
    pub items: Vec<ArtistCard>,
    pub next_cursor: Option<String>,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct ArtistDetail {
    pub id: String,
    pub name: String,
    pub sort_name: String,
    pub disambiguation: Option<String>,
    #[serde(rename = "type")]
    pub kind: Option<String>,
    pub country: Option<String>,
    pub begin_date: Option<String>,
    pub end_date: Option<String>,
    pub mbid: Option<String>,
    pub album_count: i64,
    pub track_count: i64,
    /// Albums credited to the artist.
    pub albums: Vec<AlbumCard>,
    /// Albums the artist appears on through track credits only.
    pub appears_on: Vec<AlbumCard>,
    pub about: ArtistAbout,
    pub overrides: Vec<OverrideInfo>,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct TrackItem {
    pub id: String,
    pub title: String,
    pub artist_credit: Option<String>,
    pub release_id: String,
    pub release_title: String,
    pub album_id: String,
    pub cover_image_id: Option<String>,
    pub length_ms: Option<i64>,
    pub disc: i64,
    pub position: i64,
    /// The track's best file: what plays, with its format, tempo and key.
    pub file: FileInfo,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct TrackPage {
    pub items: Vec<TrackItem>,
    pub next_cursor: Option<String>,
}

#[derive(Debug, Deserialize, IntoParams)]
#[into_params(parameter_in = Query)]
pub struct ImageQuery {
    /// 64, 128, 256, 512, 1024 or `original` (default 512).
    pub size: Option<String>,
    /// `jpeg` (default), `webp` or `avif`. See docs/decisions/0003.
    pub format: Option<String>,
}

// ---------------------------------------------------------------------------------------
// Admin and jobs
// ---------------------------------------------------------------------------------------

#[derive(Debug, Serialize, ToSchema)]
pub struct Job {
    pub id: String,
    pub kind: String,
    pub lane: String,
    /// `queued`, `running`, `done`, `failed` or `cancelled`.
    pub status: String,
    pub attempts: i64,
    pub max_attempts: i64,
    pub progress_done: Option<i64>,
    pub progress_total: Option<i64>,
    pub progress_message: Option<String>,
    pub result: Option<serde_json::Value>,
    pub error: Option<String>,
    pub created_at: String,
    pub started_at: Option<String>,
    pub finished_at: Option<String>,
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct ScanRequest {
    /// Re-read every file and rebuild every album.
    #[serde(default)]
    pub force: bool,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct Queued {
    pub job_id: String,
    /// False if an identical job was already waiting.
    pub queued: bool,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct LibrarySettings {
    pub paths: Vec<String>,
    pub watch: bool,
    /// The config file the paths come from, if any.
    pub config_path: Option<String>,
    pub last_scan_at: Option<String>,
    /// The ffmpeg the analysis pass falls back to (SCAN-007); absent before the first check.
    pub ffmpeg: Option<crate::state::FfmpegStatus>,
    /// Files whose last analysis failed, by error, most files first. They are analysed
    /// again once a day, and as soon as the server or its ffmpeg changes.
    pub analysis_failures: Vec<AnalysisFailure>,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct AnalysisFailure {
    pub error: String,
    pub files: i64,
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct NameBody {
    pub name: String,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct Health {
    pub status: String,
    pub version: String,
}
