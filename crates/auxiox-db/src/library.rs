//! Writes for the library entities (§4.2). In M1 they are derived from tags; IDs are
//! reused across rescans so that API IDs stay stable (ARCH-004).

use auxiox_core::artist_split::DEFAULT_NEVER_SPLIT;
use auxiox_core::new_id;
use auxiox_core::normalize::{artist_key, key};

use crate::{Db, Result, Tx};

/// MusicBrainz's special "Various Artists" artist (MATCH-003).
pub const VARIOUS_ARTISTS_MBID: &str = "89ad4ac3-39f7-470e-963a-56509c546377";

// -----------------------------------------------------------------------------------------
// Never-split list and known artists (MATCH-004)
// -----------------------------------------------------------------------------------------

pub async fn seed_never_split(db: &Db) -> Result<()> {
    for name in DEFAULT_NEVER_SPLIT {
        let k = artist_key(name);
        sqlx::query!("INSERT OR IGNORE INTO artist_nosplit (name_key, name) VALUES (?1, ?2)", k, name)
            .execute(&db.pool)
            .await?;
    }
    Ok(())
}

pub async fn never_split(db: &Db) -> Result<Vec<String>> {
    Ok(sqlx::query_scalar!("SELECT name FROM artist_nosplit ORDER BY name").fetch_all(&db.pool).await?)
}

pub async fn add_never_split(db: &Db, name: &str) -> Result<()> {
    let k = artist_key(name);
    sqlx::query!(
        "INSERT INTO artist_nosplit (name_key, name) VALUES (?1, ?2) ON CONFLICT (name_key) DO UPDATE SET name = excluded.name",
        k,
        name
    )
    .execute(&db.pool)
    .await?;
    Ok(())
}

pub async fn remove_never_split(db: &Db, name: &str) -> Result<bool> {
    let k = artist_key(name);
    let res = sqlx::query!("DELETE FROM artist_nosplit WHERE name_key = ?1", k).execute(&db.pool).await?;
    Ok(res.rows_affected() == 1)
}

/// Normalised names of every artist already in the database.
pub async fn artist_keys(db: &Db) -> Result<Vec<String>> {
    Ok(sqlx::query_scalar!("SELECT DISTINCT name_key FROM artist").fetch_all(&db.pool).await?)
}

// -----------------------------------------------------------------------------------------
// Artists and artist credits
// -----------------------------------------------------------------------------------------

/// Finds or creates the artist for a tag name (MATCH-005): by MBID when tagged, else by
/// normalised name. A name-only artist gains the MBID the first time one is seen, so its
/// ID stays the same.
pub async fn resolve_artist(
    tx: &mut Tx,
    name: &str,
    sort_name: Option<&str>,
    mbid: Option<&str>,
    now: i64,
) -> Result<String> {
    let name_key = artist_key(name);
    if let Some(mbid) = mbid {
        if let Some(id) =
            sqlx::query_scalar!("SELECT id FROM artist WHERE mbid = ?1", mbid).fetch_optional(&mut **tx).await?
        {
            return Ok(id);
        }
        if let Some(id) = sqlx::query_scalar!(
            "SELECT id FROM artist WHERE name_key = ?1 AND mbid IS NULL ORDER BY created_at LIMIT 1",
            name_key
        )
        .fetch_optional(&mut **tx)
        .await?
        {
            sqlx::query!("UPDATE artist SET mbid = ?2, updated_at = ?3 WHERE id = ?1", id, mbid, now)
                .execute(&mut **tx)
                .await?;
            return Ok(id);
        }
    } else {
        // Prefer a name-only artist; then the one an admin merged this name into ("Same
        // person as…", merge.rs); otherwise the oldest artist with this name.
        if let Some(id) = sqlx::query_scalar!(
            "SELECT id FROM artist WHERE name_key = ?1 AND mbid IS NULL ORDER BY created_at LIMIT 1",
            name_key
        )
        .fetch_optional(&mut **tx)
        .await?
        {
            return Ok(id);
        }
        if let Some(id) = sqlx::query_scalar!(
            "SELECT artist_id FROM artist_alias WHERE name_key = ?1 AND source = 'merge' ORDER BY id LIMIT 1",
            name_key
        )
        .fetch_optional(&mut **tx)
        .await?
        {
            return Ok(id);
        }
        if let Some(id) =
            sqlx::query_scalar!("SELECT id FROM artist WHERE name_key = ?1 ORDER BY created_at LIMIT 1", name_key)
                .fetch_optional(&mut **tx)
                .await?
        {
            return Ok(id);
        }
    }

    let id = new_id();
    let sort = sort_name.map(str::to_string).unwrap_or_else(|| auxiox_core::normalize::default_sort_name(name));
    let kind = (mbid == Some(VARIOUS_ARTISTS_MBID) || name_key == "various artists").then_some("other");
    sqlx::query!(
        "INSERT INTO artist (id, name, sort_name, name_key, type, mbid, source, created_at, updated_at)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, 'tags', ?7, ?7)",
        id,
        name,
        sort,
        name_key,
        kind,
        mbid,
        now
    )
    .execute(&mut **tx)
    .await?;
    Ok(id)
}

/// One resolved entry of an artist credit.
#[derive(Debug, Clone)]
pub struct CreditName {
    pub artist_id: String,
    pub credited_as: String,
    pub join_phrase: String,
}

/// Finds or creates the artist credit with exactly these entries.
pub async fn resolve_credit(tx: &mut Tx, names: &[CreditName]) -> Result<String> {
    let credit_key: String = names
        .iter()
        .map(|n| format!("{}\u{1f}{}\u{1f}{}", n.artist_id, n.credited_as, n.join_phrase))
        .collect::<Vec<_>>()
        .join("\u{1e}");
    if let Some(id) = sqlx::query_scalar!("SELECT id FROM artist_credit WHERE credit_key = ?1", credit_key)
        .fetch_optional(&mut **tx)
        .await?
    {
        return Ok(id);
    }
    let id = new_id();
    let display: String = names.iter().map(|n| format!("{}{}", n.credited_as, n.join_phrase)).collect();
    sqlx::query!("INSERT INTO artist_credit (id, credit_key, name) VALUES (?1, ?2, ?3)", id, credit_key, display)
        .execute(&mut **tx)
        .await?;
    for (pos, n) in names.iter().enumerate() {
        let pos = pos as i64;
        sqlx::query!(
            "INSERT INTO artist_credit_name (artist_credit_id, position, artist_id, credited_as, join_phrase)
             VALUES (?1, ?2, ?3, ?4, ?5)",
            id,
            pos,
            n.artist_id,
            n.credited_as,
            n.join_phrase
        )
        .execute(&mut **tx)
        .await?;
    }
    Ok(id)
}

// -----------------------------------------------------------------------------------------
// Release groups, releases, labels, media, recordings, tracks
// -----------------------------------------------------------------------------------------

pub struct ReleaseGroupData<'a> {
    pub group_key: &'a str,
    pub title: &'a str,
    pub primary_type: Option<&'a str>,
    pub secondary_types: &'a str,
    pub first_release_date: Option<&'a str>,
    pub artist_credit_id: &'a str,
    pub mbid: Option<&'a str>,
}

pub async fn upsert_release_group(tx: &mut Tx, d: &ReleaseGroupData<'_>, now: i64) -> Result<String> {
    let id = new_id();
    let sort_title = auxiox_core::normalize::sort_key(d.title);
    Ok(sqlx::query_scalar!(
        r#"INSERT INTO release_group (id, title, sort_title, primary_type, secondary_types, first_release_date,
                                      artist_credit_id, mbid, group_key, source, created_at, updated_at)
           VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, 'tags', ?10, ?10)
           ON CONFLICT (group_key) DO UPDATE SET
               title = excluded.title, sort_title = excluded.sort_title, primary_type = excluded.primary_type,
               secondary_types = excluded.secondary_types,
               first_release_date = COALESCE(excluded.first_release_date, release_group.first_release_date),
               artist_credit_id = excluded.artist_credit_id, updated_at = excluded.updated_at
           RETURNING id AS "id!""#,
        id,
        d.title,
        sort_title,
        d.primary_type,
        d.secondary_types,
        d.first_release_date,
        d.artist_credit_id,
        d.mbid,
        d.group_key,
        now
    )
    .fetch_one(&mut **tx)
    .await?)
}

pub struct ReleaseData<'a> {
    pub release_group_id: &'a str,
    pub title: &'a str,
    pub disambiguation: Option<&'a str>,
    pub status: Option<&'a str>,
    pub date: Option<&'a str>,
    pub country: Option<&'a str>,
    pub barcode: Option<&'a str>,
    pub artist_credit_id: &'a str,
    pub mbid: Option<&'a str>,
    pub discogs_release_id: Option<i64>,
    pub format: Option<&'a str>,
}

/// The release a local album was matched to (MusicBrainz or Discogs), if any.
pub async fn matched_release_of_local_album(tx: &mut Tx, local_album_id: &str) -> Result<Option<String>> {
    Ok(sqlx::query_scalar!(
        r#"SELECT r.id AS "id!" FROM local_album la JOIN release r ON r.id = la.release_id
           WHERE la.id = ?1 AND r.source <> 'tags' AND la.match_status = 'matched'"#,
        local_album_id
    )
    .fetch_optional(&mut **tx)
    .await?)
}

/// The tag-derived release owned by a local album, if any.
pub async fn release_of_local_album(tx: &mut Tx, local_album_id: &str) -> Result<Option<String>> {
    Ok(sqlx::query_scalar!(
        r#"SELECT r.id AS "id!" FROM local_album la JOIN release r ON r.id = la.release_id
           WHERE la.id = ?1 AND r.source = 'tags'"#,
        local_album_id
    )
    .fetch_optional(&mut **tx)
    .await?)
}

pub async fn insert_release(tx: &mut Tx, d: &ReleaseData<'_>, now: i64) -> Result<String> {
    let id = new_id();
    // A tagged release MBID can only belong to one release row; a second copy of the same
    // edition (e.g. a FLAC and an MP3 rip) stays a separate tag release without the MBID.
    let mbid = match d.mbid {
        Some(m) => sqlx::query_scalar!("SELECT id FROM release WHERE mbid = ?1", m)
            .fetch_optional(&mut **tx)
            .await?
            .is_none()
            .then_some(m),
        None => None,
    };
    sqlx::query!(
        "INSERT INTO release (id, release_group_id, title, disambiguation, status, date, country, barcode,
                              artist_credit_id, mbid, discogs_release_id, format, source, created_at, updated_at)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, 'tags', ?13, ?13)",
        id,
        d.release_group_id,
        d.title,
        d.disambiguation,
        d.status,
        d.date,
        d.country,
        d.barcode,
        d.artist_credit_id,
        mbid,
        d.discogs_release_id,
        d.format,
        now
    )
    .execute(&mut **tx)
    .await?;
    Ok(id)
}

pub async fn update_release(tx: &mut Tx, id: &str, d: &ReleaseData<'_>, now: i64) -> Result<()> {
    sqlx::query!(
        "UPDATE release SET release_group_id = ?2, title = ?3, disambiguation = ?4, status = ?5, date = ?6,
                country = ?7, barcode = ?8, artist_credit_id = ?9, discogs_release_id = ?10, format = ?11,
                updated_at = ?12
         WHERE id = ?1",
        id,
        d.release_group_id,
        d.title,
        d.disambiguation,
        d.status,
        d.date,
        d.country,
        d.barcode,
        d.artist_credit_id,
        d.discogs_release_id,
        d.format,
        now
    )
    .execute(&mut **tx)
    .await?;
    Ok(())
}

pub async fn resolve_label(tx: &mut Tx, name: &str, now: i64) -> Result<String> {
    let k = key(name);
    if let Some(id) = sqlx::query_scalar!("SELECT id FROM label WHERE name_key = ?1 AND mbid IS NULL", k)
        .fetch_optional(&mut **tx)
        .await?
    {
        return Ok(id);
    }
    let id = new_id();
    sqlx::query!(
        "INSERT INTO label (id, name, name_key, source, created_at, updated_at) VALUES (?1, ?2, ?3, 'tags', ?4, ?4)",
        id,
        name,
        k,
        now
    )
    .execute(&mut **tx)
    .await?;
    Ok(id)
}

/// Replaces the label/catalogue-number list of a release.
pub async fn set_release_labels(
    tx: &mut Tx,
    release_id: &str,
    labels: &[(Option<String>, Option<String>)],
) -> Result<()> {
    sqlx::query!("DELETE FROM release_label WHERE release_id = ?1", release_id).execute(&mut **tx).await?;
    for (pos, (label_id, catno)) in labels.iter().enumerate() {
        let pos = pos as i64;
        sqlx::query!(
            "INSERT INTO release_label (release_id, position, label_id, catalog_number) VALUES (?1, ?2, ?3, ?4)",
            release_id,
            pos,
            label_id,
            catno
        )
        .execute(&mut **tx)
        .await?;
    }
    Ok(())
}

pub async fn upsert_medium(
    tx: &mut Tx,
    release_id: &str,
    position: i64,
    format: Option<&str>,
    title: Option<&str>,
    track_count: i64,
) -> Result<String> {
    let id = new_id();
    Ok(sqlx::query_scalar!(
        r#"INSERT INTO medium (id, release_id, position, format, title, track_count) VALUES (?1, ?2, ?3, ?4, ?5, ?6)
           ON CONFLICT (release_id, position) DO UPDATE SET
               format = excluded.format, title = excluded.title, track_count = excluded.track_count
           RETURNING id AS "id!""#,
        id,
        release_id,
        position,
        format,
        title,
        track_count
    )
    .fetch_one(&mut **tx)
    .await?)
}

/// Deletes media of `release_id` that are not in `keep` (and their tracks).
pub async fn delete_other_media(tx: &mut Tx, release_id: &str, keep: &[String]) -> Result<()> {
    let ids =
        sqlx::query_scalar!("SELECT id FROM medium WHERE release_id = ?1", release_id).fetch_all(&mut **tx).await?;
    for id in ids.into_iter().filter(|id| !keep.contains(id)) {
        sqlx::query!("DELETE FROM medium WHERE id = ?1", id).execute(&mut **tx).await?;
    }
    Ok(())
}

/// The track a file is linked to, with the release it belongs to.
pub async fn track_of_file(tx: &mut Tx, audio_file_id: &str) -> Result<Option<(String, String, Option<String>)>> {
    let row = sqlx::query!(
        r#"SELECT t.id AS "track_id!", m.release_id AS "release_id!", t.recording_id
           FROM file_track_link l JOIN track t ON t.id = l.track_id JOIN medium m ON m.id = t.medium_id
           WHERE l.audio_file_id = ?1"#,
        audio_file_id
    )
    .fetch_optional(&mut **tx)
    .await?;
    Ok(row.map(|r| (r.track_id, r.release_id, r.recording_id)))
}

pub struct RecordingData<'a> {
    pub title: &'a str,
    pub artist_credit_id: &'a str,
    pub length_ms: i64,
    pub isrcs: &'a str,
    pub mbid: Option<&'a str>,
}

/// Updates `existing` (a tag recording) or creates a recording; tagged recording MBIDs are shared.
pub async fn upsert_recording(tx: &mut Tx, existing: Option<&str>, d: &RecordingData<'_>, now: i64) -> Result<String> {
    if let Some(mbid) = d.mbid
        && let Some(id) =
            sqlx::query_scalar!("SELECT id FROM recording WHERE mbid = ?1", mbid).fetch_optional(&mut **tx).await?
    {
        return Ok(id);
    }
    if let Some(id) = existing {
        let res = sqlx::query!(
            "UPDATE recording SET title = ?2, artist_credit_id = ?3, length_ms = ?4, isrcs = ?5,
                    mbid = COALESCE(mbid, ?6), updated_at = ?7
             WHERE id = ?1 AND source = 'tags'",
            id,
            d.title,
            d.artist_credit_id,
            d.length_ms,
            d.isrcs,
            d.mbid,
            now
        )
        .execute(&mut **tx)
        .await?;
        if res.rows_affected() == 1 {
            return Ok(id.to_string());
        }
    }
    let id = new_id();
    sqlx::query!(
        "INSERT INTO recording (id, title, artist_credit_id, length_ms, isrcs, mbid, source, created_at, updated_at)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, 'tags', ?7, ?7)",
        id,
        d.title,
        d.artist_credit_id,
        d.length_ms,
        d.isrcs,
        d.mbid,
        now
    )
    .execute(&mut **tx)
    .await?;
    Ok(id)
}

pub struct TrackData<'a> {
    pub medium_id: &'a str,
    pub position: i64,
    pub number: &'a str,
    pub title: &'a str,
    pub artist_credit_id: &'a str,
    pub length_ms: i64,
    pub recording_id: &'a str,
    pub mbid: Option<&'a str>,
}

pub async fn insert_track(tx: &mut Tx, d: &TrackData<'_>, now: i64) -> Result<String> {
    let id = new_id();
    sqlx::query!(
        "INSERT INTO track (id, medium_id, position, number, title, artist_credit_id, length_ms, recording_id, mbid,
                            created_at, updated_at)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?10)",
        id,
        d.medium_id,
        d.position,
        d.number,
        d.title,
        d.artist_credit_id,
        d.length_ms,
        d.recording_id,
        d.mbid,
        now
    )
    .execute(&mut **tx)
    .await?;
    Ok(id)
}

pub async fn update_track(tx: &mut Tx, id: &str, d: &TrackData<'_>, now: i64) -> Result<()> {
    sqlx::query!(
        "UPDATE track SET medium_id = ?2, position = ?3, number = ?4, title = ?5, artist_credit_id = ?6,
                length_ms = ?7, recording_id = ?8, mbid = ?9, updated_at = ?10
         WHERE id = ?1",
        id,
        d.medium_id,
        d.position,
        d.number,
        d.title,
        d.artist_credit_id,
        d.length_ms,
        d.recording_id,
        d.mbid,
        now
    )
    .execute(&mut **tx)
    .await?;
    Ok(())
}

pub async fn link_file(tx: &mut Tx, audio_file_id: &str, track_id: &str, link_source: &str) -> Result<()> {
    sqlx::query!(
        "INSERT INTO file_track_link (audio_file_id, track_id, link_source, confidence) VALUES (?1, ?2, ?3, 1.0)
         ON CONFLICT (audio_file_id) DO UPDATE SET track_id = excluded.track_id, link_source = excluded.link_source",
        audio_file_id,
        track_id,
        link_source
    )
    .execute(&mut **tx)
    .await?;
    Ok(())
}

/// Removes tracks of a tag release that no file plays any more.
pub async fn delete_unlinked_tracks(tx: &mut Tx, release_id: &str) -> Result<()> {
    sqlx::query!(
        "DELETE FROM track WHERE medium_id IN (SELECT id FROM medium WHERE release_id = ?1)
           AND NOT EXISTS (SELECT 1 FROM file_track_link l WHERE l.track_id = track.id)",
        release_id
    )
    .execute(&mut **tx)
    .await?;
    sqlx::query!(
        "DELETE FROM medium WHERE release_id = ?1 AND NOT EXISTS (SELECT 1 FROM track t WHERE t.medium_id = medium.id)",
        release_id
    )
    .execute(&mut **tx)
    .await?;
    Ok(())
}

// -----------------------------------------------------------------------------------------
// Genres and images
// -----------------------------------------------------------------------------------------

pub async fn set_genres(tx: &mut Tx, entity_type: &str, entity_id: &str, source: &str, names: &[String]) -> Result<()> {
    sqlx::query!(
        "DELETE FROM entity_genre WHERE entity_type = ?1 AND entity_id = ?2 AND source = ?3",
        entity_type,
        entity_id,
        source
    )
    .execute(&mut **tx)
    .await?;
    for name in names {
        let k = key(name);
        if k.is_empty() {
            continue;
        }
        let new = new_id();
        let genre_id = sqlx::query_scalar!(
            r#"INSERT INTO genre (id, name, name_key) VALUES (?1, ?2, ?3)
               ON CONFLICT (name_key) DO UPDATE SET name = genre.name
               RETURNING id AS "id!""#,
            new,
            name,
            k
        )
        .fetch_one(&mut **tx)
        .await?;
        sqlx::query!(
            "INSERT OR IGNORE INTO entity_genre (entity_type, entity_id, genre_id, source, weight) VALUES (?1, ?2, ?3, ?4, 1.0)",
            entity_type,
            entity_id,
            genre_id,
            source
        )
        .execute(&mut **tx)
        .await?;
    }
    Ok(())
}

pub struct ImageData<'a> {
    pub entity_type: &'a str,
    pub entity_id: &'a str,
    pub kind: &'a str,
    pub source: &'a str,
    pub source_ref: &'a str,
    pub hash: Option<&'a str>,
    pub mime: Option<&'a str>,
}

/// Sets the one image of `kind` for an entity from a local source, replacing other local
/// sources. When the image content changes it gets a new ID, so image URLs can be cached
/// as immutable (API-004).
pub async fn set_local_image(
    tx: &mut Tx,
    d: Option<&ImageData<'_>>,
    entity_type: &str,
    entity_id: &str,
    kind: &str,
    now: i64,
) -> Result<Option<String>> {
    let keep = d.map(|d| d.source).unwrap_or("");
    sqlx::query!(
        "DELETE FROM image WHERE entity_type = ?1 AND entity_id = ?2 AND kind = ?3
           AND source IN ('embedded', 'folder') AND source <> ?4",
        entity_type,
        entity_id,
        kind,
        keep
    )
    .execute(&mut **tx)
    .await?;
    let Some(d) = d else { return Ok(None) };
    let existing = sqlx::query!(
        "SELECT id, hash FROM image WHERE entity_type = ?1 AND entity_id = ?2 AND kind = ?3 AND source = ?4",
        d.entity_type,
        d.entity_id,
        d.kind,
        d.source
    )
    .fetch_optional(&mut **tx)
    .await?;
    if let Some(row) = existing {
        if row.hash.as_deref() == d.hash {
            sqlx::query!(
                "UPDATE image SET source_ref = ?2, mime = ?3, updated_at = ?4 WHERE id = ?1",
                row.id,
                d.source_ref,
                d.mime,
                now
            )
            .execute(&mut **tx)
            .await?;
            return Ok(Some(row.id));
        }
        sqlx::query!("DELETE FROM image WHERE id = ?1", row.id).execute(&mut **tx).await?;
    }
    let id = new_id();
    sqlx::query!(
        "INSERT INTO image (id, entity_type, entity_id, kind, source, source_ref, hash, mime, created_at, updated_at)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?9)",
        id,
        d.entity_type,
        d.entity_id,
        d.kind,
        d.source,
        d.source_ref,
        d.hash,
        d.mime,
        now
    )
    .execute(&mut **tx)
    .await?;
    Ok(Some(id))
}

// -----------------------------------------------------------------------------------------
// Local albums
// -----------------------------------------------------------------------------------------

#[derive(Debug, Clone)]
pub struct LocalAlbumRow {
    pub id: String,
    pub folder: String,
    pub group_key: String,
    pub release_id: Option<String>,
}

/// Local albums whose folder is `folder` or below it.
pub async fn local_albums_under(tx: &mut Tx, folder: &str) -> Result<Vec<LocalAlbumRow>> {
    let sep = std::path::MAIN_SEPARATOR;
    let next = char::from_u32(sep as u32 + 1).unwrap_or('0');
    let lo = format!("{folder}{sep}");
    let hi = format!("{folder}{next}");
    Ok(sqlx::query_as!(
        LocalAlbumRow,
        "SELECT id, folder, group_key, release_id FROM local_album
         WHERE folder = ?1 OR (folder >= ?2 AND folder < ?3)",
        folder,
        lo,
        hi
    )
    .fetch_all(&mut **tx)
    .await?)
}

pub struct LocalAlbumData<'a> {
    pub folder: &'a str,
    pub group_key: &'a str,
    pub title: Option<&'a str>,
    pub artist_name: Option<&'a str>,
    pub year: Option<i64>,
    pub file_count: i64,
    pub disc_count: i64,
    pub is_unsorted: bool,
    pub tag_summary: &'a str,
}

pub async fn insert_local_album(tx: &mut Tx, d: &LocalAlbumData<'_>, now: i64) -> Result<String> {
    let id = new_id();
    sqlx::query!(
        "INSERT INTO local_album (id, folder, group_key, title, artist_name, year, file_count, disc_count, is_unsorted,
                                  tag_summary, match_requested_at, created_at, updated_at)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?11, ?11)",
        id,
        d.folder,
        d.group_key,
        d.title,
        d.artist_name,
        d.year,
        d.file_count,
        d.disc_count,
        d.is_unsorted,
        d.tag_summary,
        now
    )
    .execute(&mut **tx)
    .await?;
    Ok(id)
}

pub async fn update_local_album(tx: &mut Tx, id: &str, d: &LocalAlbumData<'_>, now: i64) -> Result<()> {
    sqlx::query!(
        // Its files changed: the matcher looks at it again (and re-aligns a matched album).
        "UPDATE local_album SET folder = ?2, group_key = ?3, title = ?4, artist_name = ?5, year = ?6, file_count = ?7,
                disc_count = ?8, is_unsorted = ?9, tag_summary = ?10, updated_at = ?11, match_requested_at = ?11
         WHERE id = ?1",
        id,
        d.folder,
        d.group_key,
        d.title,
        d.artist_name,
        d.year,
        d.file_count,
        d.disc_count,
        d.is_unsorted,
        d.tag_summary,
        now
    )
    .execute(&mut **tx)
    .await?;
    Ok(())
}

pub async fn set_local_album_release(tx: &mut Tx, id: &str, release_id: &str) -> Result<()> {
    sqlx::query!("UPDATE local_album SET release_id = ?2 WHERE id = ?1", id, release_id).execute(&mut **tx).await?;
    Ok(())
}

pub async fn delete_local_album(tx: &mut Tx, id: &str) -> Result<()> {
    sqlx::query!("UPDATE audio_file SET local_album_id = NULL WHERE local_album_id = ?1", id)
        .execute(&mut **tx)
        .await?;
    sqlx::query!("DELETE FROM local_album WHERE id = ?1", id).execute(&mut **tx).await?;
    Ok(())
}

// -----------------------------------------------------------------------------------------
// Summaries and cleanup
// -----------------------------------------------------------------------------------------

/// Recomputes the stored summary of a release from its tracks and live files.
pub async fn refresh_release_summary(
    tx: &mut Tx,
    release_id: &str,
    quality: Option<&str>,
    cover_image_id: Option<&str>,
) -> Result<()> {
    sqlx::query!(
        "UPDATE release SET
            track_count = (SELECT COUNT(*) FROM track t JOIN medium m ON m.id = t.medium_id WHERE m.release_id = ?1),
            local_track_count = (
                SELECT COUNT(DISTINCT t.id) FROM track t
                JOIN medium m ON m.id = t.medium_id
                JOIN file_track_link l ON l.track_id = t.id
                JOIN audio_file f ON f.id = l.audio_file_id AND f.deleted_at IS NULL
                WHERE m.release_id = ?1),
            duration_ms = (SELECT COALESCE(SUM(t.length_ms), 0) FROM track t JOIN medium m ON m.id = t.medium_id
                           WHERE m.release_id = ?1),
            added_at = (
                SELECT MIN(f.created_at) FROM track t
                JOIN medium m ON m.id = t.medium_id
                JOIN file_track_link l ON l.track_id = t.id
                JOIN audio_file f ON f.id = l.audio_file_id AND f.deleted_at IS NULL
                WHERE m.release_id = ?1),
            quality = ?2,
            cover_image_id = ?3
         WHERE id = ?1",
        release_id,
        quality,
        cover_image_id
    )
    .execute(&mut **tx)
    .await?;
    sqlx::query!("UPDATE release SET in_library = (local_track_count > 0) WHERE id = ?1", release_id)
        .execute(&mut **tx)
        .await?;
    Ok(())
}

/// Recomputes the stored summary of a release group from its in-library editions.
pub async fn refresh_release_group_summary(tx: &mut Tx, release_group_id: &str) -> Result<()> {
    sqlx::query!(
        "UPDATE release_group SET
            edition_count = (SELECT COUNT(*) FROM release r WHERE r.release_group_id = ?1 AND r.in_library = 1),
            year = COALESCE(
                CAST(substr(first_release_date, 1, 4) AS INTEGER),
                (SELECT MIN(CAST(substr(r.date, 1, 4) AS INTEGER)) FROM release r
                 WHERE r.release_group_id = ?1 AND r.in_library = 1 AND r.date IS NOT NULL)),
            added_at = (SELECT MIN(r.added_at) FROM release r WHERE r.release_group_id = ?1 AND r.in_library = 1),
            cover_image_id = (SELECT r.cover_image_id FROM release r WHERE r.release_group_id = ?1 AND r.in_library = 1
                              ORDER BY r.cover_image_id IS NULL, r.local_track_count DESC, r.date, r.id LIMIT 1),
            quality = (SELECT r.quality FROM release r WHERE r.release_group_id = ?1 AND r.in_library = 1
                       ORDER BY r.local_track_count DESC, r.date, r.id LIMIT 1),
            artist_sort = (SELECT a.sort_name FROM artist_credit_name acn JOIN artist a ON a.id = acn.artist_id
                           WHERE acn.artist_credit_id = release_group.artist_credit_id ORDER BY acn.position LIMIT 1)
         WHERE id = ?1",
        release_group_id
    )
    .execute(&mut **tx)
    .await?;
    sqlx::query!("UPDATE release_group SET in_library = (edition_count > 0) WHERE id = ?1", release_group_id)
        .execute(&mut **tx)
        .await?;
    Ok(())
}

pub async fn release_group_of(tx: &mut Tx, release_id: &str) -> Result<Option<String>> {
    Ok(sqlx::query_scalar!("SELECT release_group_id FROM release WHERE id = ?1", release_id)
        .fetch_optional(&mut **tx)
        .await?)
}

/// Removes tag-derived entities nothing points to any more. Returns the number of rows deleted.
pub async fn cleanup_orphans(db: &Db) -> Result<u64> {
    let mut tx = db.begin().await?;
    let mut n = 0;
    n += sqlx::query!(
        "DELETE FROM release WHERE source = 'tags' AND NOT EXISTS (SELECT 1 FROM local_album la WHERE la.release_id = release.id)"
    )
    .execute(&mut *tx)
    .await?
    .rows_affected();
    let empty_groups = sqlx::query_scalar!(
        "SELECT id FROM release_group WHERE source = 'tags' AND NOT EXISTS (SELECT 1 FROM release r WHERE r.release_group_id = release_group.id)"
    )
    .fetch_all(&mut *tx)
    .await?;
    for id in &empty_groups {
        sqlx::query!("DELETE FROM entity_genre WHERE entity_type = 'release_group' AND entity_id = ?1", id)
            .execute(&mut *tx)
            .await?;
        n += sqlx::query!("DELETE FROM release_group WHERE id = ?1", id).execute(&mut *tx).await?.rows_affected();
    }
    n += sqlx::query!(
        "DELETE FROM recording WHERE source = 'tags' AND NOT EXISTS (SELECT 1 FROM track t WHERE t.recording_id = recording.id)"
    )
    .execute(&mut *tx)
    .await?
    .rows_affected();
    n += sqlx::query!(
        "DELETE FROM artist_credit WHERE
            NOT EXISTS (SELECT 1 FROM release_group x WHERE x.artist_credit_id = artist_credit.id) AND
            NOT EXISTS (SELECT 1 FROM release x WHERE x.artist_credit_id = artist_credit.id) AND
            NOT EXISTS (SELECT 1 FROM track x WHERE x.artist_credit_id = artist_credit.id) AND
            NOT EXISTS (SELECT 1 FROM recording x WHERE x.artist_credit_id = artist_credit.id)"
    )
    .execute(&mut *tx)
    .await?
    .rows_affected();
    n += sqlx::query!(
        "DELETE FROM artist WHERE source = 'tags'
           AND NOT EXISTS (SELECT 1 FROM artist_credit_name a WHERE a.artist_id = artist.id)
           AND NOT EXISTS (SELECT 1 FROM credit c WHERE c.artist_id = artist.id)
           AND NOT EXISTS (SELECT 1 FROM work_credit w WHERE w.artist_id = artist.id)
           AND NOT EXISTS (SELECT 1 FROM artist_member m WHERE m.group_id = artist.id OR m.member_id = artist.id)"
    )
    .execute(&mut *tx)
    .await?
    .rows_affected();
    n += sqlx::query!(
        "DELETE FROM label WHERE source = 'tags' AND NOT EXISTS (SELECT 1 FROM release_label rl WHERE rl.label_id = label.id)
           AND NOT EXISTS (SELECT 1 FROM credit c WHERE c.label_id = label.id)"
    )
    .execute(&mut *tx)
    .await?
    .rows_affected();
    n += sqlx::query!(
        "DELETE FROM image WHERE
            (entity_type = 'release' AND NOT EXISTS (SELECT 1 FROM release r WHERE r.id = image.entity_id)) OR
            (entity_type = 'release_group' AND NOT EXISTS (SELECT 1 FROM release_group g WHERE g.id = image.entity_id)) OR
            (entity_type = 'artist' AND NOT EXISTS (SELECT 1 FROM artist a WHERE a.id = image.entity_id))"
    )
    .execute(&mut *tx)
    .await?
    .rows_affected();
    n += sqlx::query!(
        "DELETE FROM entity_genre WHERE entity_type = 'release' AND NOT EXISTS (SELECT 1 FROM release r WHERE r.id = entity_genre.entity_id)"
    )
    .execute(&mut *tx)
    .await?
    .rows_affected();
    tx.commit().await?;
    Ok(n)
}

/// Recomputes per-artist counts of in-library albums and tracks.
pub async fn refresh_artist_counts(db: &Db) -> Result<()> {
    sqlx::query!(
        "UPDATE artist SET
            album_count = (
                SELECT COUNT(DISTINCT rg.id) FROM artist_credit_name acn
                JOIN release_group rg ON rg.artist_credit_id = acn.artist_credit_id
                WHERE acn.artist_id = artist.id AND rg.in_library = 1),
            track_count = (
                SELECT COUNT(DISTINCT t.id) FROM artist_credit_name acn
                JOIN track t ON t.artist_credit_id = acn.artist_credit_id
                JOIN file_track_link l ON l.track_id = t.id
                JOIN audio_file f ON f.id = l.audio_file_id AND f.deleted_at IS NULL
                WHERE acn.artist_id = artist.id),
            credit_count = (
                SELECT COUNT(DISTINCT c.release_id) FROM credit c JOIN release r ON r.id = c.release_id AND r.in_library = 1
                WHERE c.artist_id = artist.id AND c.hidden = 0)"
    )
    .execute(&db.pool)
    .await?;
    sqlx::query!("UPDATE artist SET in_library = (album_count > 0 OR track_count > 0 OR credit_count > 0)")
        .execute(&db.pool)
        .await?;
    Ok(())
}
