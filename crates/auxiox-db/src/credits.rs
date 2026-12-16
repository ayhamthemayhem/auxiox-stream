//! Stored credits (§6.2): merged per release, one row per target, role and instrument
//! (docs/decisions/0005-credits-per-release.md).

use std::collections::HashMap;

use auxiox_core::new_id;

use crate::{Db, Result, Tx};

/// A merged credit ready to store. Exactly one of `artist_id`, `label_id`, `place_id` is
/// the credited target; studio credits ("recorded at") name the place.
#[derive(Debug, Clone, Default)]
pub struct NewCredit {
    pub credit_key: String,
    pub origin: String,
    pub artist_id: Option<String>,
    pub label_id: Option<String>,
    pub place_id: Option<String>,
    pub credited_as: Option<String>,
    pub role: String,
    pub category: String,
    pub role_raw: String,
    pub instrument_id: Option<String>,
    pub instrument: Option<String>,
    pub attributes: Vec<String>,
    pub note: Option<String>,
    pub date_begin: Option<String>,
    pub date_end: Option<String>,
    pub unresolved_tracks: Option<String>,
    /// JSON list of `{source, ref, role_raw}`.
    pub sources: String,
    pub confidence: f64,
    /// Empty: the whole release.
    pub track_ids: Vec<String>,
}

/// Replaces the credits of a release. Rows whose `credit_key` stays keep their ID and their
/// `hidden` flag (DM-001: user decisions survive a refresh).
pub async fn replace_release_credits(tx: &mut Tx, release_id: &str, credits: &[NewCredit]) -> Result<()> {
    let existing: HashMap<String, String> =
        sqlx::query!("SELECT id, credit_key FROM credit WHERE release_id = ?1", release_id)
            .fetch_all(&mut **tx)
            .await?
            .into_iter()
            .map(|r| (r.credit_key, r.id))
            .collect();
    let mut kept: Vec<&str> = Vec::with_capacity(credits.len());
    for (pos, c) in credits.iter().enumerate() {
        let pos = pos as i64;
        let attrs = serde_json::to_string(&c.attributes)?;
        let scope = if c.track_ids.is_empty() { "release" } else { "tracks" };
        let id = match existing.get(&c.credit_key) {
            Some(id) => {
                sqlx::query!(
                    "UPDATE credit SET scope_type = ?2, origin = ?3, artist_id = ?4, label_id = ?5, place_id = ?6,
                            credited_as = ?7, role = ?8, category = ?9, role_raw = ?10, instrument_id = ?11,
                            instrument = ?12, attributes = ?13, note = ?14, date_begin = ?15, date_end = ?16,
                            unresolved_tracks = ?17, sources = ?18, confidence = ?19, position = ?20
                     WHERE id = ?1",
                    id,
                    scope,
                    c.origin,
                    c.artist_id,
                    c.label_id,
                    c.place_id,
                    c.credited_as,
                    c.role,
                    c.category,
                    c.role_raw,
                    c.instrument_id,
                    c.instrument,
                    attrs,
                    c.note,
                    c.date_begin,
                    c.date_end,
                    c.unresolved_tracks,
                    c.sources,
                    c.confidence,
                    pos
                )
                .execute(&mut **tx)
                .await?;
                sqlx::query!("DELETE FROM credit_track WHERE credit_id = ?1", id).execute(&mut **tx).await?;
                id.clone()
            }
            None => {
                let id = new_id();
                sqlx::query!(
                    "INSERT INTO credit (id, release_id, credit_key, scope_type, origin, artist_id, label_id, place_id,
                                         credited_as, role, category, role_raw, instrument_id, instrument, attributes,
                                         note, date_begin, date_end, unresolved_tracks, sources, confidence, position)
                     VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15, ?16, ?17, ?18, ?19, ?20,
                             ?21, ?22)",
                    id,
                    release_id,
                    c.credit_key,
                    scope,
                    c.origin,
                    c.artist_id,
                    c.label_id,
                    c.place_id,
                    c.credited_as,
                    c.role,
                    c.category,
                    c.role_raw,
                    c.instrument_id,
                    c.instrument,
                    attrs,
                    c.note,
                    c.date_begin,
                    c.date_end,
                    c.unresolved_tracks,
                    c.sources,
                    c.confidence,
                    pos
                )
                .execute(&mut **tx)
                .await?;
                id
            }
        };
        for t in &c.track_ids {
            sqlx::query!("INSERT OR IGNORE INTO credit_track (credit_id, track_id) VALUES (?1, ?2)", id, t)
                .execute(&mut **tx)
                .await?;
        }
        kept.push(&c.credit_key);
    }
    for (k, id) in &existing {
        if !kept.contains(&k.as_str()) {
            sqlx::query!("DELETE FROM credit WHERE id = ?1", id).execute(&mut **tx).await?;
        }
    }
    Ok(())
}

pub async fn set_hidden(db: &Db, credit_id: &str, hidden: bool) -> Result<bool> {
    let res = sqlx::query!("UPDATE credit SET hidden = ?2 WHERE id = ?1", credit_id, hidden).execute(&db.pool).await?;
    Ok(res.rows_affected() == 1)
}

/// CR-003: counts a role string no mapping table knows.
pub async fn note_unmapped_role(tx: &mut Tx, source: &str, role_raw: &str, example: &str, now: i64) -> Result<()> {
    sqlx::query!(
        "INSERT INTO unmapped_role (source, role_raw, count, example, first_seen, last_seen) VALUES (?1, ?2, 1, ?3, ?4, ?4)
         ON CONFLICT (source, role_raw) DO UPDATE SET count = unmapped_role.count + 1, example = excluded.example,
             last_seen = excluded.last_seen",
        source,
        role_raw,
        example,
        now
    )
    .execute(&mut **tx)
    .await?;
    Ok(())
}

#[derive(Debug, Clone)]
pub struct UnmappedRole {
    pub source: String,
    pub role_raw: String,
    pub count: i64,
    pub example: Option<String>,
    pub last_seen: i64,
}

pub async fn unmapped_roles(db: &Db) -> Result<Vec<UnmappedRole>> {
    Ok(sqlx::query_as!(
        UnmappedRole,
        "SELECT source, role_raw, count, example, last_seen FROM unmapped_role ORDER BY count DESC, role_raw"
    )
    .fetch_all(&db.pool)
    .await?)
}

// -----------------------------------------------------------------------------------------
// Reading
// -----------------------------------------------------------------------------------------

/// One stored credit with its target's display data.
#[derive(Debug, Clone)]
pub struct CreditRow {
    pub id: String,
    pub release_id: String,
    pub scope_type: String,
    pub origin: String,
    pub artist_id: Option<String>,
    pub artist_name: Option<String>,
    pub artist_mbid: Option<String>,
    pub label_id: Option<String>,
    pub label_name: Option<String>,
    pub place_id: Option<String>,
    pub place_name: Option<String>,
    pub credited_as: Option<String>,
    pub role: String,
    pub category: String,
    pub role_raw: String,
    pub instrument: Option<String>,
    pub attributes: String,
    pub note: Option<String>,
    pub date_begin: Option<String>,
    pub date_end: Option<String>,
    pub unresolved_tracks: Option<String>,
    pub sources: String,
    pub confidence: f64,
    pub hidden: bool,
    /// Comma-separated track IDs for `scope_type = 'tracks'`.
    pub track_ids: Option<String>,
}

/// Every credit of a release, in stored order.
pub async fn release_credits(db: &Db, release_id: &str) -> Result<Vec<CreditRow>> {
    Ok(sqlx::query_as!(
        CreditRow,
        r#"SELECT c.id, c.release_id, c.scope_type, c.origin, c.artist_id, a.name AS "artist_name?", a.mbid AS artist_mbid,
                  c.label_id, l.name AS "label_name?", c.place_id, p.name AS "place_name?", c.credited_as, c.role,
                  c.category, c.role_raw, c.instrument, c.attributes, c.note, c.date_begin, c.date_end,
                  c.unresolved_tracks, c.sources, c.confidence, c.hidden AS "hidden: bool",
                  (SELECT group_concat(ct.track_id) FROM credit_track ct WHERE ct.credit_id = c.id) AS track_ids
           FROM credit c
           LEFT JOIN artist a ON a.id = c.artist_id
           LEFT JOIN label l ON l.id = c.label_id
           LEFT JOIN place p ON p.id = c.place_id
           WHERE c.release_id = ?1
           ORDER BY c.position"#,
        release_id
    )
    .fetch_all(&db.pool)
    .await?)
}

/// A person's credits in the library (PER-003 Credits tab): one row per credit, with the
/// release and how many of its tracks the credit covers.
#[derive(Debug, Clone)]
pub struct PersonCreditRow {
    pub credit_id: String,
    pub role: String,
    pub category: String,
    pub instrument: Option<String>,
    pub attributes: String,
    pub credited_as: Option<String>,
    pub scope_type: String,
    pub release_id: String,
    pub release_title: String,
    pub release_group_id: String,
    pub date: Option<String>,
    pub year: Option<i64>,
    pub cover_image_id: Option<String>,
    pub artist_credit_id: Option<String>,
    pub track_count: i64,
    pub local_track_count: i64,
    pub credited_tracks: i64,
}

pub async fn person_credits(db: &Db, artist_id: &str) -> Result<Vec<PersonCreditRow>> {
    Ok(sqlx::query_as!(
        PersonCreditRow,
        r#"SELECT c.id AS credit_id, c.role, c.category, c.instrument, c.attributes, c.credited_as, c.scope_type,
                  r.id AS release_id, r.title AS release_title, r.release_group_id, r.date,
                  rg.year, COALESCE(r.cover_image_id, rg.cover_image_id) AS cover_image_id, r.artist_credit_id,
                  r.track_count, r.local_track_count,
                  (SELECT COUNT(*) FROM credit_track ct WHERE ct.credit_id = c.id) AS "credited_tracks!: i64"
           FROM credit c
           JOIN release r ON r.id = c.release_id AND r.in_library = 1
           JOIN release_group rg ON rg.id = r.release_group_id
           WHERE c.artist_id = ?1 AND c.hidden = 0
           ORDER BY c.category, c.role, rg.year, r.date, r.id"#,
        artist_id
    )
    .fetch_all(&db.pool)
    .await?)
}

/// Tracks (with files) a set of credits covers: "play everything X engineered".
#[derive(Debug, Clone)]
pub struct CreditedTrack {
    pub track_id: String,
    pub release_id: String,
    pub title: String,
    pub medium_position: i64,
    pub position: i64,
    pub length_ms: Option<i64>,
    pub artist_credit_id: Option<String>,
    pub audio_file_id: Option<String>,
}

pub async fn person_credit_tracks(
    db: &Db,
    artist_id: &str,
    role: Option<&str>,
    instrument: Option<&str>,
    year_from: Option<i64>,
    year_to: Option<i64>,
) -> Result<Vec<CreditedTrack>> {
    Ok(sqlx::query_as!(
        CreditedTrack,
        r#"SELECT DISTINCT t.id AS "track_id!", m.release_id AS "release_id!", t.title AS "title!",
                  m.position AS "medium_position!", t.position AS "position!", t.length_ms, t.artist_credit_id,
                  (SELECT l.audio_file_id FROM file_track_link l JOIN audio_file f ON f.id = l.audio_file_id
                   WHERE l.track_id = t.id AND f.deleted_at IS NULL ORDER BY f.is_lossless DESC LIMIT 1) AS audio_file_id
           FROM credit c
           JOIN release r ON r.id = c.release_id AND r.in_library = 1
           JOIN release_group rg ON rg.id = r.release_group_id
           JOIN medium m ON m.release_id = r.id
           JOIN track t ON t.medium_id = m.id
           WHERE c.artist_id = ?1 AND c.hidden = 0 AND (?2 IS NULL OR c.role = ?2)
             AND (?3 IS NULL OR rg.year >= ?3) AND (?4 IS NULL OR rg.year <= ?4)
             AND (?5 IS NULL OR c.instrument = ?5)
             AND (c.scope_type = 'release' OR EXISTS (SELECT 1 FROM credit_track ct WHERE ct.credit_id = c.id AND ct.track_id = t.id))
             AND EXISTS (SELECT 1 FROM file_track_link l JOIN audio_file f ON f.id = l.audio_file_id
                         WHERE l.track_id = t.id AND f.deleted_at IS NULL)
           ORDER BY rg.year, r.date, r.id, m.position, t.position"#,
        artist_id,
        role,
        year_from,
        year_to,
        instrument
    )
    .fetch_all(&db.pool)
    .await?)
}

/// Works a person wrote, with how many library recordings perform them (PER-003 Writing).
#[derive(Debug, Clone)]
pub struct WrittenWork {
    pub work_id: String,
    pub title: String,
    pub roles: String,
    pub recordings_in_library: i64,
}

pub async fn person_works(db: &Db, artist_id: &str) -> Result<Vec<WrittenWork>> {
    Ok(sqlx::query_as!(
        WrittenWork,
        r#"SELECT w.id AS work_id, w.title, group_concat(DISTINCT wc.role) AS "roles!: String",
                  (SELECT COUNT(DISTINCT rw.recording_id) FROM recording_work rw
                   JOIN track t ON t.recording_id = rw.recording_id
                   JOIN file_track_link l ON l.track_id = t.id
                   JOIN audio_file f ON f.id = l.audio_file_id AND f.deleted_at IS NULL
                   WHERE rw.work_id = w.id) AS "recordings_in_library!: i64"
           FROM work_credit wc JOIN work w ON w.id = wc.work_id
           WHERE wc.artist_id = ?1
           GROUP BY w.id ORDER BY w.title"#,
        artist_id
    )
    .fetch_all(&db.pool)
    .await?)
}

/// Tracks in the library that perform a work (covers included).
pub async fn work_tracks(db: &Db, work_id: &str) -> Result<Vec<CreditedTrack>> {
    Ok(sqlx::query_as!(
        CreditedTrack,
        r#"SELECT DISTINCT t.id AS "track_id!", m.release_id AS "release_id!", t.title AS "title!",
                  m.position AS "medium_position!", t.position AS "position!", t.length_ms, t.artist_credit_id,
                  (SELECT l.audio_file_id FROM file_track_link l JOIN audio_file f ON f.id = l.audio_file_id
                   WHERE l.track_id = t.id AND f.deleted_at IS NULL ORDER BY f.is_lossless DESC LIMIT 1) AS audio_file_id
           FROM recording_work rw
           JOIN track t ON t.recording_id = rw.recording_id
           JOIN medium m ON m.id = t.medium_id
           WHERE rw.work_id = ?1
             AND EXISTS (SELECT 1 FROM file_track_link l JOIN audio_file f ON f.id = l.audio_file_id
                         WHERE l.track_id = t.id AND f.deleted_at IS NULL)
           ORDER BY m.release_id, m.position, t.position"#,
        work_id
    )
    .fetch_all(&db.pool)
    .await?)
}

/// PER-004: people who share the most credited releases with this person.
#[derive(Debug, Clone)]
pub struct Collaborator {
    pub artist_id: String,
    pub name: String,
    pub shared: i64,
}

pub async fn collaborators(db: &Db, artist_id: &str, limit: i64) -> Result<Vec<Collaborator>> {
    Ok(sqlx::query_as!(
        Collaborator,
        r#"SELECT a.id AS artist_id, a.name, COUNT(DISTINCT c2.release_id) AS "shared!: i64"
           FROM credit c1
           JOIN credit c2 ON c2.release_id = c1.release_id AND c2.artist_id IS NOT NULL AND c2.artist_id <> c1.artist_id
                         AND c2.hidden = 0
           JOIN artist a ON a.id = c2.artist_id AND (a.mbid IS NULL OR a.mbid <> '89ad4ac3-39f7-470e-963a-56509c546377')
           JOIN release r ON r.id = c1.release_id AND r.in_library = 1
           WHERE c1.artist_id = ?1 AND c1.hidden = 0
           GROUP BY a.id ORDER BY 3 DESC, a.sort_name LIMIT ?2"#,
        artist_id,
        limit
    )
    .fetch_all(&db.pool)
    .await?)
}

/// Refreshes `artist.credit_count` (releases in the library where the artist has a credit).
pub async fn refresh_credit_counts(db: &Db) -> Result<()> {
    sqlx::query!(
        "UPDATE artist SET credit_count = (
            SELECT COUNT(DISTINCT c.release_id) FROM credit c JOIN release r ON r.id = c.release_id AND r.in_library = 1
            WHERE c.artist_id = artist.id AND c.hidden = 0)"
    )
    .execute(&db.pool)
    .await?;
    sqlx::query!("UPDATE artist SET in_library = 1 WHERE in_library = 0 AND credit_count > 0")
        .execute(&db.pool)
        .await?;
    Ok(())
}

/// Releases recorded (mixed, mastered, …) at a place (PER-005).
#[derive(Debug, Clone)]
pub struct PlaceRelease {
    pub release_id: String,
    pub release_group_id: String,
    pub title: String,
    pub date: Option<String>,
    pub cover_image_id: Option<String>,
    pub artist_credit_id: Option<String>,
    pub roles: String,
    pub in_library: bool,
}

pub async fn place_releases(db: &Db, place_id: &str) -> Result<Vec<PlaceRelease>> {
    Ok(sqlx::query_as!(
        PlaceRelease,
        r#"SELECT r.id AS release_id, r.release_group_id, r.title, r.date,
                  COALESCE(r.cover_image_id, rg.cover_image_id) AS cover_image_id, r.artist_credit_id,
                  group_concat(DISTINCT c.role) AS "roles!: String", r.in_library AS "in_library: bool"
           FROM credit c JOIN release r ON r.id = c.release_id JOIN release_group rg ON rg.id = r.release_group_id
           WHERE c.place_id = ?1 AND c.hidden = 0
           GROUP BY r.id ORDER BY r.in_library DESC, r.date, r.id"#,
        place_id
    )
    .fetch_all(&db.pool)
    .await?)
}
