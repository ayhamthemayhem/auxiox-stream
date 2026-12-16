//! `audio_file` rows: the scanner's index, inserts/updates, moves and soft deletes.

use crate::{Db, Result, Tx};

/// What the scanner needs to decide whether a file changed (SCAN-005).
#[derive(Debug, Clone)]
pub struct IndexEntry {
    pub id: String,
    pub path: String,
    pub size: i64,
    pub mtime_ns: i64,
}

/// Everything the tag scan learns about one file.
#[derive(Debug, Clone, Default)]
pub struct FileRecord {
    pub path: String,
    pub folder: String,
    pub library_root: String,
    pub size: i64,
    pub mtime_ns: i64,
    pub fingerprint: String,
    pub payload_size: i64,
    pub container: String,
    pub codec: Option<String>,
    pub sample_rate: Option<i64>,
    pub bit_depth: Option<i64>,
    pub channels: Option<i64>,
    pub channel_layout: Option<String>,
    pub duration_ms: i64,
    pub bitrate: Option<i64>,
    pub is_lossless: bool,
    pub is_dsd: bool,
    pub dsd_rate: Option<i64>,
    pub encoder_delay: Option<i64>,
    pub encoder_padding: Option<i64>,
    pub rg_track_gain: Option<f64>,
    pub rg_track_peak: Option<f64>,
    pub rg_album_gain: Option<f64>,
    pub rg_album_peak: Option<f64>,
    pub raw_tags: String,
    pub picture_hash: Option<String>,
    pub picture_mime: Option<String>,
    pub disc_number: Option<i64>,
    pub track_number: Option<i64>,
    /// Tempo and key a tagger wrote (SCAN-009); the key as `auxiox_audio::Key::code`.
    pub tag_bpm: Option<f64>,
    pub tag_key: Option<i64>,
}

/// A stored file that has the same audio as a newly found one.
#[derive(Debug, Clone)]
pub struct SameAudio {
    pub id: String,
    pub path: String,
    pub deleted_at: Option<i64>,
}

/// A file with the fields the album builder needs.
#[derive(Debug, Clone)]
pub struct AlbumFile {
    pub id: String,
    pub path: String,
    pub folder: String,
    pub raw_tags: String,
    pub duration_ms: i64,
    pub is_lossless: bool,
    pub is_dsd: bool,
    pub dsd_rate: Option<i64>,
    pub sample_rate: Option<i64>,
    pub bit_depth: Option<i64>,
    pub container: String,
    pub picture_hash: Option<String>,
    pub picture_mime: Option<String>,
    pub local_album_id: Option<String>,
    pub created_at: i64,
}

/// Live files whose path starts with `prefix` (use "" for all).
pub async fn index(db: &Db, prefix: &str) -> Result<Vec<IndexEntry>> {
    let like = format!("{}%", escape_like(prefix));
    Ok(sqlx::query_as!(
        IndexEntry,
        r#"SELECT id, path, size, mtime_ns FROM audio_file
           WHERE deleted_at IS NULL AND path LIKE ?1 ESCAPE '\'"#,
        like
    )
    .fetch_all(&db.pool)
    .await?)
}

pub async fn same_audio(tx: &mut Tx, fingerprint: &str, duration_ms: i64) -> Result<Vec<SameAudio>> {
    Ok(sqlx::query_as!(
        SameAudio,
        "SELECT id, path, deleted_at FROM audio_file WHERE fingerprint = ?1 AND duration_ms = ?2",
        fingerprint,
        duration_ms
    )
    .fetch_all(&mut **tx)
    .await?)
}

pub async fn insert(tx: &mut Tx, id: &str, r: &FileRecord, now: i64) -> Result<()> {
    sqlx::query!(
        "INSERT INTO audio_file (
            id, path, folder, library_root, size, mtime_ns, fingerprint, payload_size, container, codec,
            sample_rate, bit_depth, channels, channel_layout, duration_ms, bitrate, is_lossless, is_dsd, dsd_rate,
            encoder_delay, encoder_padding, rg_track_gain, rg_track_peak, rg_album_gain, rg_album_peak,
            raw_tags, picture_hash, picture_mime, disc_number, track_number, tag_bpm, tag_key, created_at, updated_at)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15, ?16, ?17, ?18, ?19,
                 ?20, ?21, ?22, ?23, ?24, ?25, ?26, ?27, ?28, ?29, ?30, ?32, ?33, ?31, ?31)",
        id,
        r.path,
        r.folder,
        r.library_root,
        r.size,
        r.mtime_ns,
        r.fingerprint,
        r.payload_size,
        r.container,
        r.codec,
        r.sample_rate,
        r.bit_depth,
        r.channels,
        r.channel_layout,
        r.duration_ms,
        r.bitrate,
        r.is_lossless,
        r.is_dsd,
        r.dsd_rate,
        r.encoder_delay,
        r.encoder_padding,
        r.rg_track_gain,
        r.rg_track_peak,
        r.rg_album_gain,
        r.rg_album_peak,
        r.raw_tags,
        r.picture_hash,
        r.picture_mime,
        r.disc_number,
        r.track_number,
        now,
        r.tag_bpm,
        r.tag_key,
    )
    .execute(&mut **tx)
    .await?;
    Ok(())
}

/// Rewrites everything the tag scan knows about an existing file (same ID), including
/// its path for moved files. Clears `deleted_at`. Analysis results are reset only when
/// the audio itself changed.
pub async fn update(tx: &mut Tx, id: &str, r: &FileRecord, now: i64) -> Result<()> {
    sqlx::query!(
        "UPDATE audio_file SET
            analyzed_at = CASE WHEN fingerprint = ?7 THEN analyzed_at ELSE NULL END,
            lufs = CASE WHEN fingerprint = ?7 THEN lufs ELSE NULL END,
            true_peak_db = CASE WHEN fingerprint = ?7 THEN true_peak_db ELSE NULL END,
            chromaprint = CASE WHEN fingerprint = ?7 THEN chromaprint ELSE NULL END,
            analysis_error = CASE WHEN fingerprint = ?7 THEN analysis_error ELSE NULL END,
            bpm = CASE WHEN fingerprint = ?7 THEN bpm ELSE NULL END,
            bpm_confidence = CASE WHEN fingerprint = ?7 THEN bpm_confidence ELSE NULL END,
            musical_key = CASE WHEN fingerprint = ?7 THEN musical_key ELSE NULL END,
            key_confidence = CASE WHEN fingerprint = ?7 THEN key_confidence ELSE NULL END,
            analysis_revision = CASE WHEN fingerprint = ?7 THEN analysis_revision ELSE 0 END,
            tag_bpm = ?32, tag_key = ?33,
            path = ?2, folder = ?3, library_root = ?4, size = ?5, mtime_ns = ?6, fingerprint = ?7,
            payload_size = ?8, container = ?9, codec = ?10, sample_rate = ?11, bit_depth = ?12, channels = ?13,
            channel_layout = ?14, duration_ms = ?15, bitrate = ?16, is_lossless = ?17, is_dsd = ?18,
            dsd_rate = ?19, encoder_delay = ?20, encoder_padding = ?21, rg_track_gain = ?22, rg_track_peak = ?23,
            rg_album_gain = ?24, rg_album_peak = ?25, raw_tags = ?26, picture_hash = ?27, picture_mime = ?28,
            disc_number = ?29, track_number = ?30, deleted_at = NULL, updated_at = ?31
         WHERE id = ?1",
        id,
        r.path,
        r.folder,
        r.library_root,
        r.size,
        r.mtime_ns,
        r.fingerprint,
        r.payload_size,
        r.container,
        r.codec,
        r.sample_rate,
        r.bit_depth,
        r.channels,
        r.channel_layout,
        r.duration_ms,
        r.bitrate,
        r.is_lossless,
        r.is_dsd,
        r.dsd_rate,
        r.encoder_delay,
        r.encoder_padding,
        r.rg_track_gain,
        r.rg_track_peak,
        r.rg_album_gain,
        r.rg_album_peak,
        r.raw_tags,
        r.picture_hash,
        r.picture_mime,
        r.disc_number,
        r.track_number,
        now,
        r.tag_bpm,
        r.tag_key,
    )
    .execute(&mut **tx)
    .await?;
    Ok(())
}

/// SCAN-006: removed files are kept (with history) until pruned.
pub async fn soft_delete(tx: &mut Tx, id: &str, now: i64) -> Result<Option<String>> {
    Ok(sqlx::query_scalar!(
        "UPDATE audio_file SET deleted_at = ?2, local_album_id = NULL, updated_at = ?2
         WHERE id = ?1 AND deleted_at IS NULL
         RETURNING folder",
        id,
        now
    )
    .fetch_optional(&mut **tx)
    .await?)
}

/// Permanently removes files soft-deleted before `before`.
pub async fn prune_deleted(db: &Db, before: i64) -> Result<u64> {
    let res = sqlx::query!("DELETE FROM audio_file WHERE deleted_at IS NOT NULL AND deleted_at < ?1", before)
        .execute(&db.pool)
        .await?;
    Ok(res.rows_affected())
}

/// Live files in `folder` and every folder below it.
pub async fn album_files_under(tx: &mut Tx, folder: &str) -> Result<Vec<AlbumFile>> {
    // Paths are compared as text: every descendant starts with "folder" + separator, and
    // sorts below "folder" + the next character ('/' → '0' on Unix, '\' → ']' on Windows).
    let sep = std::path::MAIN_SEPARATOR;
    let next = char::from_u32(sep as u32 + 1).unwrap_or('0');
    let lo = format!("{folder}{sep}");
    let hi = format!("{folder}{next}");
    Ok(sqlx::query_as!(
        AlbumFile,
        r#"SELECT id, path, folder, raw_tags, duration_ms, is_lossless AS "is_lossless: bool",
                  is_dsd AS "is_dsd: bool", dsd_rate, sample_rate, bit_depth, container, picture_hash,
                  picture_mime, local_album_id, created_at
           FROM audio_file
           WHERE deleted_at IS NULL AND (folder = ?1 OR (folder >= ?2 AND folder < ?3))
           ORDER BY path"#,
        folder,
        lo,
        hi,
    )
    .fetch_all(&mut **tx)
    .await?)
}

/// Distinct folders that hold live files.
pub async fn live_folders(db: &Db) -> Result<Vec<String>> {
    Ok(sqlx::query_scalar!("SELECT DISTINCT folder FROM audio_file WHERE deleted_at IS NULL ORDER BY folder")
        .fetch_all(&db.pool)
        .await?)
}

pub async fn set_album(tx: &mut Tx, id: &str, local_album_id: Option<&str>) -> Result<()> {
    sqlx::query!("UPDATE audio_file SET local_album_id = ?2 WHERE id = ?1", id, local_album_id)
        .execute(&mut **tx)
        .await?;
    Ok(())
}

pub async fn path_of(db: &Db, id: &str) -> Result<Option<String>> {
    Ok(sqlx::query_scalar!("SELECT path FROM audio_file WHERE id = ?1 AND deleted_at IS NULL", id)
        .fetch_optional(&db.pool)
        .await?)
}

/// A file waiting for the analysis pass.
#[derive(Debug, Clone)]
pub struct PendingAnalysis {
    pub id: String,
    pub path: String,
    pub raw_tags: String,
}

/// Files whose stored analysis is older than `revision` (SCAN-007, SCAN-009).
pub async fn pending_analysis(db: &Db, revision: i64, limit: i64) -> Result<Vec<PendingAnalysis>> {
    Ok(sqlx::query_as!(
        PendingAnalysis,
        "SELECT id, path, raw_tags FROM audio_file
         WHERE analysis_revision < ?1 AND deleted_at IS NULL ORDER BY created_at LIMIT ?2",
        revision,
        limit
    )
    .fetch_all(&db.pool)
    .await?)
}

pub async fn count_pending_analysis(db: &Db, revision: i64) -> Result<i64> {
    Ok(sqlx::query_scalar!(
        r#"SELECT COUNT(*) AS "n!: i64" FROM audio_file WHERE analysis_revision < ?1 AND deleted_at IS NULL"#,
        revision
    )
    .fetch_one(&db.pool)
    .await?)
}

/// What one run of the analysis pass found; `None` fields were not measurable.
#[derive(Debug, Clone, Default)]
pub struct AnalysisResult {
    pub lufs: Option<f64>,
    pub true_peak_db: Option<f64>,
    pub chromaprint: Option<String>,
    pub bpm: Option<f64>,
    pub bpm_confidence: Option<f64>,
    /// `auxiox_audio::Key::code`.
    pub musical_key: Option<i64>,
    pub key_confidence: Option<f64>,
    /// Tag values, re-read with the analysis so files scanned before SCAN-009 get them.
    pub tag_bpm: Option<f64>,
    pub tag_key: Option<i64>,
    pub error: Option<String>,
}

pub async fn set_analysis(db: &Db, id: &str, a: &AnalysisResult, revision: i64, now: i64) -> Result<()> {
    sqlx::query!(
        "UPDATE audio_file SET lufs = ?2, true_peak_db = ?3, chromaprint = ?4, bpm = ?5, bpm_confidence = ?6,
            musical_key = ?7, key_confidence = ?8, tag_bpm = ?9, tag_key = ?10, analysis_error = ?11,
            analysis_revision = ?12, analyzed_at = ?13
         WHERE id = ?1",
        id,
        a.lufs,
        a.true_peak_db,
        a.chromaprint,
        a.bpm,
        a.bpm_confidence,
        a.musical_key,
        a.key_confidence,
        a.tag_bpm,
        a.tag_key,
        a.error,
        revision,
        now
    )
    .execute(&db.pool)
    .await?;
    Ok(())
}

fn escape_like(s: &str) -> String {
    s.replace('\\', "\\\\").replace('%', "\\%").replace('_', "\\_")
}

/// ID of the live file at `path`.
pub async fn live_id_by_path(tx: &mut Tx, path: &str) -> Result<Option<String>> {
    Ok(sqlx::query_scalar!("SELECT id FROM audio_file WHERE path = ?1 AND deleted_at IS NULL", path)
        .fetch_optional(&mut **tx)
        .await?)
}

/// Folders with live files that belong to no local album (e.g. after an interrupted scan).
pub async fn ungrouped_folders(db: &Db) -> Result<Vec<String>> {
    Ok(sqlx::query_scalar!(
        "SELECT DISTINCT folder FROM audio_file WHERE deleted_at IS NULL AND local_album_id IS NULL"
    )
    .fetch_all(&db.pool)
    .await?)
}

/// Local albums without any live file.
pub async fn delete_empty_local_albums(db: &Db) -> Result<u64> {
    let res = sqlx::query!(
        "DELETE FROM local_album WHERE NOT EXISTS (
            SELECT 1 FROM audio_file f WHERE f.local_album_id = local_album.id AND f.deleted_at IS NULL)"
    )
    .execute(&db.pool)
    .await?;
    Ok(res.rows_affected())
}

/// Names known to denote a single artist (MATCH-004): album artists and the entries of
/// multi-value artist tags, plus artists that already head an album.
pub async fn known_artist_names(db: &Db) -> Result<Vec<String>> {
    Ok(sqlx::query_scalar!(
        r#"SELECT DISTINCT v AS "v!: String" FROM (
             SELECT j.value AS v FROM audio_file f, json_each(f.raw_tags, '$.ALBUMARTIST') j WHERE f.deleted_at IS NULL
             UNION SELECT j.value FROM audio_file f, json_each(f.raw_tags, '$.ALBUMARTISTS') j WHERE f.deleted_at IS NULL
             UNION SELECT j.value FROM audio_file f, json_each(f.raw_tags, '$.ARTISTS') j WHERE f.deleted_at IS NULL
             UNION SELECT name FROM artist WHERE album_count > 0)
           WHERE v IS NOT NULL"#
    )
    .fetch_all(&db.pool)
    .await?)
}
