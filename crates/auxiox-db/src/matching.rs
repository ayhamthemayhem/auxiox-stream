//! Matching state of local albums (§6.4), review candidates (§6.5) and progress (SRC-002).

use auxiox_core::new_id;

use crate::{Db, Result, Tx};

/// A local album with what the matcher needs to know about it.
#[derive(Debug, Clone)]
pub struct MatchAlbum {
    pub id: String,
    pub folder: String,
    pub title: Option<String>,
    pub artist_name: Option<String>,
    pub year: Option<i64>,
    pub disc_count: i64,
    pub is_unsorted: bool,
    pub tag_summary: String,
    pub match_status: String,
    pub match_by_user: bool,
    pub release_id: Option<String>,
    pub match_source: Option<String>,
}

pub async fn match_album(db: &Db, id: &str) -> Result<Option<MatchAlbum>> {
    Ok(sqlx::query_as!(
        MatchAlbum,
        r#"SELECT id, folder, title, artist_name, year, disc_count, is_unsorted AS "is_unsorted: bool", tag_summary,
                  match_status, match_by_user AS "match_by_user: bool", release_id, match_source
           FROM local_album WHERE id = ?1"#,
        id
    )
    .fetch_optional(&db.pool)
    .await?)
}

/// The next album waiting for the matcher (highest priority first, then oldest request), with
/// the time it was requested.
pub async fn next_pending(db: &Db) -> Result<Option<(String, i64)>> {
    Ok(sqlx::query!(
        r#"SELECT id, match_requested_at AS "requested_at!: i64" FROM local_album
         WHERE match_requested_at IS NOT NULL AND (match_checked_at IS NULL OR match_checked_at < match_requested_at)
         ORDER BY match_priority DESC, match_requested_at, id LIMIT 1"#
    )
    .fetch_optional(&db.pool)
    .await?
    .map(|r| (r.id, r.requested_at)))
}

/// Asks for (another) match of an album. `priority` > 0 moves it forward (SRC-003).
pub async fn request_match(db: &Db, id: &str, priority: i64, now: i64) -> Result<bool> {
    let res = sqlx::query!(
        "UPDATE local_album SET match_requested_at = ?2, match_priority = MAX(match_priority, ?3) WHERE id = ?1",
        id,
        now,
        priority
    )
    .execute(&db.pool)
    .await?;
    Ok(res.rows_affected() == 1)
}

/// Moves the pending albums of a release group to the front (the user opened the album).
pub async fn prioritise_release_group(db: &Db, release_group_id: &str, now: i64) -> Result<u64> {
    let res = sqlx::query!(
        "UPDATE local_album SET match_priority = ?2
         WHERE release_id IN (SELECT id FROM release WHERE release_group_id = ?1)
           AND match_requested_at IS NOT NULL AND (match_checked_at IS NULL OR match_checked_at < match_requested_at)",
        release_group_id,
        now
    )
    .execute(&db.pool)
    .await?;
    Ok(res.rows_affected())
}

/// Requests a new match of every album (admin "refresh all"), optionally only of albums that
/// are not matched or whose last attempt failed.
pub async fn request_all(db: &Db, only_unmatched: bool, now: i64) -> Result<u64> {
    let res = if only_unmatched {
        sqlx::query!(
            "UPDATE local_album SET match_requested_at = ?1
             WHERE match_by_user = 0 AND (match_status IN ('unmatched', 'review') OR match_error IS NOT NULL)",
            now
        )
        .execute(&db.pool)
        .await?
    } else {
        sqlx::query!("UPDATE local_album SET match_requested_at = ?1", now).execute(&db.pool).await?
    };
    Ok(res.rows_affected())
}

/// The outcome of one matcher run for an album.
#[derive(Debug, Clone, Default)]
pub struct MatchOutcome<'a> {
    pub status: &'a str,
    pub release_id: Option<&'a str>,
    pub source: Option<&'a str>,
    pub score: Option<f64>,
    pub summary: Option<&'a str>,
    pub error: Option<&'a str>,
    pub by_user: bool,
}

/// Stores the outcome. `release_id = None` keeps the album's current (tag) release.
pub async fn set_outcome(tx: &mut Tx, id: &str, o: &MatchOutcome<'_>, checked_at: i64) -> Result<()> {
    sqlx::query!(
        "UPDATE local_album SET match_status = ?2, release_id = COALESCE(?3, release_id), match_source = ?4,
                match_score = ?5, match_summary = ?6, match_error = ?7, match_by_user = ?8, match_checked_at = ?9,
                match_priority = 0
         WHERE id = ?1",
        id,
        o.status,
        o.release_id,
        o.source,
        o.score,
        o.summary,
        o.error,
        o.by_user,
        checked_at
    )
    .execute(&mut **tx)
    .await?;
    Ok(())
}

/// Marks an attempt as done without changing the match (e.g. the source was offline).
pub async fn set_checked(db: &Db, id: &str, error: Option<&str>, checked_at: i64) -> Result<()> {
    sqlx::query!(
        "UPDATE local_album SET match_error = ?2, match_checked_at = ?3, match_priority = 0 WHERE id = ?1",
        id,
        error,
        checked_at
    )
    .execute(&db.pool)
    .await?;
    Ok(())
}

/// Albums whose last attempt failed because a source was unreachable: retried when the
/// sources come back (offline switched off, keys added).
pub async fn request_failed(db: &Db, now: i64) -> Result<u64> {
    let res = sqlx::query!(
        "UPDATE local_album SET match_requested_at = ?1 WHERE match_error IS NOT NULL AND match_by_user = 0",
        now
    )
    .execute(&db.pool)
    .await?;
    Ok(res.rows_affected())
}

// -----------------------------------------------------------------------------------------
// Candidates
// -----------------------------------------------------------------------------------------

#[derive(Debug, Clone)]
pub struct NewCandidate<'a> {
    pub source: &'a str,
    pub source_id: &'a str,
    pub found_by: &'a str,
    pub score: f64,
    pub explanation: &'a str,
    pub summary: &'a str,
}

pub async fn replace_candidates(tx: &mut Tx, local_album_id: &str, cands: &[NewCandidate<'_>], now: i64) -> Result<()> {
    sqlx::query!("DELETE FROM match_candidate WHERE local_album_id = ?1 AND found_by <> 'manual'", local_album_id)
        .execute(&mut **tx)
        .await?;
    for c in cands {
        add_candidate(tx, local_album_id, c, now).await?;
    }
    Ok(())
}

pub async fn add_candidate(tx: &mut Tx, local_album_id: &str, c: &NewCandidate<'_>, now: i64) -> Result<String> {
    let id = new_id();
    Ok(sqlx::query_scalar!(
        r#"INSERT INTO match_candidate (id, local_album_id, source, source_id, found_by, score, explanation, summary, created_at)
           VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)
           ON CONFLICT (local_album_id, source, source_id) DO UPDATE SET score = excluded.score,
               explanation = excluded.explanation, summary = excluded.summary
           RETURNING id AS "id!""#,
        id,
        local_album_id,
        c.source,
        c.source_id,
        c.found_by,
        c.score,
        c.explanation,
        c.summary,
        now
    )
    .fetch_one(&mut **tx)
    .await?)
}

#[derive(Debug, Clone)]
pub struct CandidateRow {
    pub id: String,
    pub local_album_id: String,
    pub source: String,
    pub source_id: String,
    pub found_by: String,
    pub score: f64,
    pub explanation: String,
    pub summary: String,
}

pub async fn candidates(db: &Db, local_album_id: &str) -> Result<Vec<CandidateRow>> {
    Ok(sqlx::query_as!(
        CandidateRow,
        "SELECT id, local_album_id, source, source_id, found_by, score, explanation, summary
         FROM match_candidate WHERE local_album_id = ?1 ORDER BY score DESC, id",
        local_album_id
    )
    .fetch_all(&db.pool)
    .await?)
}

pub async fn candidate(db: &Db, id: &str) -> Result<Option<CandidateRow>> {
    Ok(sqlx::query_as!(
        CandidateRow,
        "SELECT id, local_album_id, source, source_id, found_by, score, explanation, summary
         FROM match_candidate WHERE id = ?1",
        id
    )
    .fetch_optional(&db.pool)
    .await?)
}

// -----------------------------------------------------------------------------------------
// Review list and progress
// -----------------------------------------------------------------------------------------

#[derive(Debug, Clone)]
pub struct ReviewItem {
    pub id: String,
    pub folder: String,
    pub title: Option<String>,
    pub artist_name: Option<String>,
    pub year: Option<i64>,
    pub file_count: i64,
    pub match_status: String,
    pub match_score: Option<f64>,
    pub match_summary: Option<String>,
    pub match_error: Option<String>,
    pub release_id: Option<String>,
    pub cover_image_id: Option<String>,
    pub created_at: i64,
    pub candidate_count: i64,
}

/// REV-001: albums that need a decision. `statuses`: any of review, unmatched,
/// not_on_musicbrainz, matched. `sort`: score, artist or added.
pub async fn review_list(db: &Db, statuses: &[&str], sort: &str, limit: i64, offset: i64) -> Result<Vec<ReviewItem>> {
    list(db, statuses, sort, limit, offset, None).await
}

/// One local album as a review item, whatever its status.
pub async fn review_item(db: &Db, id: &str) -> Result<Option<ReviewItem>> {
    let all = ["review", "unmatched", "not_on_musicbrainz", "matched"];
    Ok(list(db, &all, "score", 1, 0, Some(id)).await?.into_iter().next())
}

async fn list(
    db: &Db,
    statuses: &[&str],
    sort: &str,
    limit: i64,
    offset: i64,
    only: Option<&str>,
) -> Result<Vec<ReviewItem>> {
    let review = statuses.contains(&"review");
    let unmatched = statuses.contains(&"unmatched");
    let nomb = statuses.contains(&"not_on_musicbrainz");
    let matched = statuses.contains(&"matched");
    let rows = sqlx::query_as!(
        ReviewItem,
        r#"SELECT la.id, la.folder, la.title, la.artist_name, la.year, la.file_count, la.match_status, la.match_score,
                  la.match_summary, la.match_error, la.release_id, r.cover_image_id, la.created_at,
                  (SELECT COUNT(*) FROM match_candidate c WHERE c.local_album_id = la.id) AS "candidate_count!: i64"
           FROM local_album la LEFT JOIN release r ON r.id = la.release_id
           WHERE la.file_count > 0 AND (?6 IS NULL OR la.id = ?6)
             AND ((?1 AND la.match_status = 'review') OR (?2 AND la.match_status = 'unmatched')
                  OR (?7 AND la.match_status = 'not_on_musicbrainz') OR (?8 AND la.match_status = 'matched'))
           ORDER BY CASE ?3 WHEN 'score' THEN -COALESCE(la.match_score, 0) ELSE 0 END,
                    CASE ?3 WHEN 'artist' THEN la.artist_name COLLATE NOCASE ELSE '' END,
                    CASE ?3 WHEN 'added' THEN -la.created_at ELSE 0 END,
                    la.id
           LIMIT ?4 OFFSET ?5"#,
        review,
        unmatched,
        sort,
        limit,
        offset,
        only,
        nomb,
        matched
    )
    .fetch_all(&db.pool)
    .await?;
    Ok(rows)
}

#[derive(Debug, Clone, Default)]
pub struct Progress {
    pub total: i64,
    pub checked: i64,
    pub matched: i64,
    pub review: i64,
    pub unmatched: i64,
    pub not_on_musicbrainz: i64,
    pub pending: i64,
}

/// SRC-002: "Matched 3,120 of 5,480 editions" (one per album folder).
pub async fn progress(db: &Db) -> Result<Progress> {
    let r = sqlx::query!(
        r#"SELECT COUNT(*) AS "total!: i64",
                  COALESCE(SUM(match_checked_at IS NOT NULL), 0) AS "checked!: i64",
                  COALESCE(SUM(match_status = 'matched'), 0) AS "matched!: i64",
                  COALESCE(SUM(match_status = 'review'), 0) AS "review!: i64",
                  COALESCE(SUM(match_status = 'unmatched'), 0) AS "unmatched!: i64",
                  COALESCE(SUM(match_status = 'not_on_musicbrainz'), 0) AS "nomb!: i64",
                  COALESCE(SUM(match_requested_at IS NOT NULL
                               AND (match_checked_at IS NULL OR match_checked_at < match_requested_at)), 0) AS "pending!: i64"
           FROM local_album WHERE file_count > 0"#
    )
    .fetch_one(&db.pool)
    .await?;
    Ok(Progress {
        total: r.total,
        checked: r.checked,
        matched: r.matched,
        review: r.review,
        unmatched: r.unmatched,
        not_on_musicbrainz: r.nomb,
        pending: r.pending,
    })
}

/// Files of a local album in disc/track order, with what matching needs.
#[derive(Debug, Clone)]
pub struct MatchFile {
    pub id: String,
    pub path: String,
    pub duration_ms: i64,
    pub disc_number: Option<i64>,
    pub track_number: Option<i64>,
    pub raw_tags: String,
    pub chromaprint: Option<String>,
    pub acoustid_recordings: Option<String>,
    pub track_id: Option<String>,
    pub recording_id: Option<String>,
    pub link_source: Option<String>,
    pub is_lossless: bool,
    pub sample_rate: Option<i64>,
    pub bit_depth: Option<i64>,
    pub is_dsd: bool,
    pub dsd_rate: Option<i64>,
}

pub async fn album_files(db: &Db, local_album_id: &str) -> Result<Vec<MatchFile>> {
    Ok(sqlx::query_as!(
        MatchFile,
        r#"SELECT f.id, f.path, f.duration_ms, f.disc_number, f.track_number, f.raw_tags, f.chromaprint,
                  f.acoustid_recordings, l.track_id AS "track_id?", t.recording_id AS "recording_id?",
                  l.link_source AS "link_source?", f.is_lossless AS "is_lossless: bool", f.sample_rate, f.bit_depth,
                  f.is_dsd AS "is_dsd: bool", f.dsd_rate
           FROM audio_file f
           LEFT JOIN file_track_link l ON l.audio_file_id = f.id
           LEFT JOIN track t ON t.id = l.track_id
           WHERE f.local_album_id = ?1 AND f.deleted_at IS NULL
           ORDER BY f.disc_number, f.track_number, f.path"#,
        local_album_id
    )
    .fetch_all(&db.pool)
    .await?)
}

pub async fn set_acoustid(db: &Db, audio_file_id: &str, recordings: &str, now: i64) -> Result<()> {
    sqlx::query!(
        "UPDATE audio_file SET acoustid_recordings = ?2, acoustid_at = ?3 WHERE id = ?1",
        audio_file_id,
        recordings,
        now
    )
    .execute(&db.pool)
    .await?;
    Ok(())
}

/// "Rematch": the album goes back to automatic matching.
pub async fn clear_user_decision(db: &Db, id: &str, now: i64) -> Result<bool> {
    let res = sqlx::query!(
        "UPDATE local_album SET match_by_user = 0, match_requested_at = ?2, match_priority = ?2 WHERE id = ?1",
        id,
        now
    )
    .execute(&db.pool)
    .await?;
    Ok(res.rows_affected() == 1)
}

/// Detaches a matched album from its release so the scanner builds it from tags again
/// ("Not on MusicBrainz" on an album that was matched). Returns the album folder.
pub async fn detach(tx: &mut Tx, id: &str) -> Result<Option<String>> {
    sqlx::query!(
        "DELETE FROM file_track_link WHERE audio_file_id IN (SELECT id FROM audio_file WHERE local_album_id = ?1)",
        id
    )
    .execute(&mut **tx)
    .await?;
    sqlx::query!("UPDATE audio_file SET match_flag = NULL WHERE local_album_id = ?1", id).execute(&mut **tx).await?;
    sqlx::query!("UPDATE local_album SET release_id = NULL WHERE id = ?1", id).execute(&mut **tx).await?;
    Ok(sqlx::query_scalar!("SELECT folder FROM local_album WHERE id = ?1", id).fetch_optional(&mut **tx).await?)
}
