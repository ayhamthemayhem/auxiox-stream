//! Read queries behind the library API. List queries use keyset (cursor) pagination
//! over a stable sort key plus the ID (API-002).

use crate::{Db, Result};

// -----------------------------------------------------------------------------------------
// Release groups ("albums")
// -----------------------------------------------------------------------------------------

#[derive(Debug, Clone)]
pub struct ReleaseGroupItem {
    pub id: String,
    pub title: String,
    pub artist_credit: Option<String>,
    pub first_artist_id: Option<String>,
    pub year: Option<i64>,
    pub primary_type: Option<String>,
    pub secondary_types: String,
    pub edition_count: i64,
    pub cover_image_id: Option<String>,
    pub quality: Option<String>,
    pub added_at: Option<i64>,
    pub sort_key: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AlbumSort {
    Title,
    Artist,
    Year,
    /// Most recently added first.
    Added,
}

/// One page of in-library release groups after the cursor `(sort_key, id)`.
pub async fn release_groups(
    db: &Db,
    sort: AlbumSort,
    after: Option<(&str, &str)>,
    limit: i64,
) -> Result<Vec<ReleaseGroupItem>> {
    let (k, id) = after.unwrap_or(("", ""));
    let has_cursor = after.is_some();
    // The sort key is an expression so that one cursor shape works for every sort.
    let rows = match sort {
        AlbumSort::Title => {
            sqlx::query_as!(
                ReleaseGroupItem,
                r#"SELECT rg.id AS "id!", rg.title AS "title!", ac.name AS artist_credit,
                          (SELECT acn.artist_id FROM artist_credit_name acn WHERE acn.artist_credit_id = rg.artist_credit_id
                           ORDER BY acn.position LIMIT 1) AS first_artist_id,
                          rg.year, rg.primary_type, rg.secondary_types AS "secondary_types!", rg.edition_count AS "edition_count!",
                          rg.cover_image_id, rg.quality, rg.added_at, rg.sort_title AS "sort_key!"
                   FROM release_group rg LEFT JOIN artist_credit ac ON ac.id = rg.artist_credit_id
                   WHERE rg.in_library = 1 AND (NOT ?1 OR (rg.sort_title, rg.id) > (?2, ?3))
                   ORDER BY rg.sort_title, rg.id LIMIT ?4"#,
                has_cursor,
                k,
                id,
                limit
            )
            .fetch_all(&db.pool)
            .await?
        }
        AlbumSort::Artist => {
            sqlx::query_as!(
                ReleaseGroupItem,
                r#"SELECT id AS "id!", title AS "title!", artist_credit, first_artist_id, year, primary_type,
                          secondary_types AS "secondary_types!", edition_count AS "edition_count!", cover_image_id, quality,
                          added_at, sort_key AS "sort_key!: String"
                   FROM (
                     SELECT rg.id, rg.title, ac.name AS artist_credit,
                            (SELECT acn.artist_id FROM artist_credit_name acn WHERE acn.artist_credit_id = rg.artist_credit_id
                             ORDER BY acn.position LIMIT 1) AS first_artist_id,
                            rg.year, rg.primary_type, rg.secondary_types, rg.edition_count, rg.cover_image_id, rg.quality,
                            rg.added_at,
                            lower(COALESCE(rg.artist_sort, '')) || char(31) || printf('%04d', COALESCE(rg.year, 0))
                              || char(31) || rg.sort_title AS sort_key
                     FROM release_group rg LEFT JOIN artist_credit ac ON ac.id = rg.artist_credit_id
                     WHERE rg.in_library = 1)
                   WHERE NOT ?1 OR (sort_key, id) > (?2, ?3)
                   ORDER BY sort_key, id LIMIT ?4"#,
                has_cursor,
                k,
                id,
                limit
            )
            .fetch_all(&db.pool)
            .await?
        }
        AlbumSort::Year => {
            sqlx::query_as!(
                ReleaseGroupItem,
                r#"SELECT id AS "id!", title AS "title!", artist_credit, first_artist_id, year, primary_type,
                          secondary_types AS "secondary_types!", edition_count AS "edition_count!", cover_image_id, quality,
                          added_at, sort_key AS "sort_key!: String"
                   FROM (
                     SELECT rg.id, rg.title, ac.name AS artist_credit,
                            (SELECT acn.artist_id FROM artist_credit_name acn WHERE acn.artist_credit_id = rg.artist_credit_id
                             ORDER BY acn.position LIMIT 1) AS first_artist_id,
                            rg.year, rg.primary_type, rg.secondary_types, rg.edition_count, rg.cover_image_id, rg.quality,
                            rg.added_at,
                            printf('%04d', COALESCE(rg.year, 0)) || char(31) || rg.sort_title AS sort_key
                     FROM release_group rg LEFT JOIN artist_credit ac ON ac.id = rg.artist_credit_id
                     WHERE rg.in_library = 1)
                   WHERE NOT ?1 OR (sort_key, id) > (?2, ?3)
                   ORDER BY sort_key, id LIMIT ?4"#,
                has_cursor,
                k,
                id,
                limit
            )
            .fetch_all(&db.pool)
            .await?
        }
        AlbumSort::Added => {
            // Newest first: compare with "<".
            sqlx::query_as!(
                ReleaseGroupItem,
                r#"SELECT id AS "id!", title AS "title!", artist_credit, first_artist_id, year, primary_type,
                          secondary_types AS "secondary_types!", edition_count AS "edition_count!", cover_image_id, quality,
                          added_at, sort_key AS "sort_key!: String"
                   FROM (
                     SELECT rg.id, rg.title, ac.name AS artist_credit,
                            (SELECT acn.artist_id FROM artist_credit_name acn WHERE acn.artist_credit_id = rg.artist_credit_id
                             ORDER BY acn.position LIMIT 1) AS first_artist_id,
                            rg.year, rg.primary_type, rg.secondary_types, rg.edition_count, rg.cover_image_id, rg.quality,
                            rg.added_at, printf('%015d', COALESCE(rg.added_at, 0)) AS sort_key
                     FROM release_group rg LEFT JOIN artist_credit ac ON ac.id = rg.artist_credit_id
                     WHERE rg.in_library = 1)
                   WHERE NOT ?1 OR (sort_key, id) < (?2, ?3)
                   ORDER BY sort_key DESC, id DESC LIMIT ?4"#,
                has_cursor,
                k,
                id,
                limit
            )
            .fetch_all(&db.pool)
            .await?
        }
    };
    Ok(rows)
}

#[derive(Debug, Clone)]
pub struct ReleaseGroupRow {
    pub id: String,
    pub title: String,
    pub primary_type: Option<String>,
    pub secondary_types: String,
    pub first_release_date: Option<String>,
    pub year: Option<i64>,
    pub artist_credit_id: Option<String>,
    pub mbid: Option<String>,
    pub cover_image_id: Option<String>,
    pub quality: Option<String>,
    pub edition_count: i64,
    pub disambiguation: Option<String>,
}

pub async fn release_group(db: &Db, id: &str) -> Result<Option<ReleaseGroupRow>> {
    Ok(sqlx::query_as!(
        ReleaseGroupRow,
        "SELECT id, title, primary_type, secondary_types, first_release_date, year, artist_credit_id, mbid,
                cover_image_id, quality, edition_count, disambiguation
         FROM release_group WHERE id = ?1",
        id
    )
    .fetch_optional(&db.pool)
    .await?)
}

/// Editions of a release group, in-library first, then by date.
#[derive(Debug, Clone)]
pub struct EditionRow {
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
    pub labels: Option<String>,
}

pub async fn editions(db: &Db, release_group_id: &str) -> Result<Vec<EditionRow>> {
    Ok(sqlx::query_as!(
        EditionRow,
        r#"SELECT r.id, r.title, r.disambiguation, r.date, r.country, r.status, r.barcode, r.format,
                  r.track_count, r.local_track_count, r.duration_ms, r.quality, r.cover_image_id,
                  r.in_library AS "in_library: bool", r.mbid,
                  (SELECT group_concat(COALESCE(l.id, '') || char(31) || COALESCE(l.name, '') || char(31)
                                       || COALESCE(rl.catalog_number, ''), char(30))
                   FROM release_label rl LEFT JOIN label l ON l.id = rl.label_id
                   WHERE rl.release_id = r.id ORDER BY rl.position) AS labels
           FROM release r WHERE r.release_group_id = ?1
           ORDER BY r.in_library DESC, r.date IS NULL, r.date, r.id"#,
        release_group_id
    )
    .fetch_all(&db.pool)
    .await?)
}

// -----------------------------------------------------------------------------------------
// Releases (editions) with tracklists
// -----------------------------------------------------------------------------------------

#[derive(Debug, Clone)]
pub struct ReleaseRow {
    pub id: String,
    pub release_group_id: String,
    pub title: String,
    pub disambiguation: Option<String>,
    pub status: Option<String>,
    pub date: Option<String>,
    pub country: Option<String>,
    pub barcode: Option<String>,
    pub packaging: Option<String>,
    pub artist_credit_id: Option<String>,
    pub mbid: Option<String>,
    pub discogs_release_id: Option<i64>,
    pub format: Option<String>,
    pub track_count: i64,
    pub local_track_count: i64,
    pub duration_ms: i64,
    pub quality: Option<String>,
    pub cover_image_id: Option<String>,
    pub source: String,
    pub rg_title: String,
    pub rg_primary_type: Option<String>,
    pub rg_secondary_types: String,
    pub rg_first_release_date: Option<String>,
    pub rg_year: Option<i64>,
}

pub async fn release(db: &Db, id: &str) -> Result<Option<ReleaseRow>> {
    Ok(sqlx::query_as!(
        ReleaseRow,
        r#"SELECT r.id, r.release_group_id, r.title, r.disambiguation, r.status, r.date, r.country, r.barcode,
                  r.packaging, r.artist_credit_id, r.mbid, r.discogs_release_id, r.format, r.track_count,
                  r.local_track_count, r.duration_ms, r.quality, r.cover_image_id, r.source,
                  rg.title AS rg_title, rg.primary_type AS rg_primary_type,
                  rg.secondary_types AS rg_secondary_types, rg.first_release_date AS rg_first_release_date,
                  rg.year AS rg_year
           FROM release r JOIN release_group rg ON rg.id = r.release_group_id
           WHERE r.id = ?1"#,
        id
    )
    .fetch_optional(&db.pool)
    .await?)
}

#[derive(Debug, Clone)]
pub struct LabelRow {
    pub label_id: Option<String>,
    pub name: Option<String>,
    pub catalog_number: Option<String>,
}

pub async fn release_labels(db: &Db, release_id: &str) -> Result<Vec<LabelRow>> {
    Ok(sqlx::query_as!(
        LabelRow,
        "SELECT rl.label_id, l.name, rl.catalog_number
         FROM release_label rl LEFT JOIN label l ON l.id = rl.label_id
         WHERE rl.release_id = ?1 ORDER BY rl.position",
        release_id
    )
    .fetch_all(&db.pool)
    .await?)
}

#[derive(Debug, Clone)]
pub struct MediumRow {
    pub id: String,
    pub position: i64,
    pub format: Option<String>,
    pub title: Option<String>,
    pub track_count: i64,
}

pub async fn media(db: &Db, release_id: &str) -> Result<Vec<MediumRow>> {
    Ok(sqlx::query_as!(
        MediumRow,
        "SELECT id, position, format, title, track_count FROM medium WHERE release_id = ?1 ORDER BY position",
        release_id
    )
    .fetch_all(&db.pool)
    .await?)
}

/// One track of a release joined with (at most) one of its live files per row.
#[derive(Debug, Clone)]
pub struct TrackFileRow {
    pub track_id: String,
    pub medium_id: String,
    pub position: i64,
    pub number: String,
    pub title: String,
    pub artist_credit_id: Option<String>,
    pub artist_credit: Option<String>,
    pub length_ms: Option<i64>,
    pub recording_id: Option<String>,
    pub file_id: Option<String>,
    pub container: Option<String>,
    pub codec: Option<String>,
    pub sample_rate: Option<i64>,
    pub bit_depth: Option<i64>,
    pub channels: Option<i64>,
    pub bitrate: Option<i64>,
    pub is_lossless: Option<bool>,
    pub is_dsd: Option<bool>,
    pub dsd_rate: Option<i64>,
    pub duration_ms: Option<i64>,
    pub size: Option<i64>,
    pub bpm: Option<f64>,
    pub tag_bpm: Option<f64>,
    pub musical_key: Option<i64>,
    pub tag_key: Option<i64>,
}

pub async fn release_tracks(db: &Db, release_id: &str) -> Result<Vec<TrackFileRow>> {
    Ok(sqlx::query_as!(
        TrackFileRow,
        r#"SELECT t.id AS "track_id!", t.medium_id AS "medium_id!", t.position AS "position!", t.number AS "number!",
                  t.title AS "title!", t.artist_credit_id, ac.name AS "artist_credit?", t.length_ms, t.recording_id,
                  f.id AS "file_id?", f.container AS "container?", f.codec, f.sample_rate, f.bit_depth, f.channels,
                  f.bitrate, f.is_lossless AS "is_lossless?: bool", f.is_dsd AS "is_dsd?: bool", f.dsd_rate,
                  f.duration_ms AS "duration_ms?", f.size AS "size?", COALESCE(f.bpm, mix.bpm) AS "bpm?: f64",
                  COALESCE(f.tag_bpm, mix.tag_bpm) AS "tag_bpm?: f64",
                  COALESCE(f.musical_key, mix.musical_key) AS "musical_key?: i64",
                  COALESCE(f.tag_key, mix.tag_key) AS "tag_key?: i64"
           FROM medium m
           JOIN track t ON t.medium_id = m.id
           LEFT JOIN artist_credit ac ON ac.id = t.artist_credit_id
           LEFT JOIN file_track_link l ON l.track_id = t.id
           LEFT JOIN audio_file f ON f.id = l.audio_file_id AND f.deleted_at IS NULL
           LEFT JOIN (
               SELECT l2.track_id, max(x.bpm) AS bpm, max(x.tag_bpm) AS tag_bpm, max(x.musical_key) AS musical_key,
                      max(x.tag_key) AS tag_key
               FROM medium m2 JOIN track t2 ON t2.medium_id = m2.id
               JOIN file_track_link l2 ON l2.track_id = t2.id JOIN audio_file x ON x.id = l2.audio_file_id
               WHERE m2.release_id = ?1 AND x.deleted_at IS NULL
               GROUP BY l2.track_id) mix ON mix.track_id = t.id
           WHERE m.release_id = ?1
           ORDER BY m.position, t.position, t.id, f.is_lossless DESC, f.bit_depth DESC"#,
        release_id
    )
    .fetch_all(&db.pool)
    .await?)
}

// -----------------------------------------------------------------------------------------
// Artist credits, genres
// -----------------------------------------------------------------------------------------

#[derive(Debug, Clone)]
pub struct CreditNameRow {
    pub artist_credit_id: String,
    pub artist_id: String,
    pub name: String,
    pub credited_as: String,
    pub join_phrase: String,
}

pub async fn credit_names(db: &Db, artist_credit_id: &str) -> Result<Vec<CreditNameRow>> {
    Ok(sqlx::query_as!(
        CreditNameRow,
        "SELECT acn.artist_credit_id, acn.artist_id, a.name, acn.credited_as, acn.join_phrase
         FROM artist_credit_name acn JOIN artist a ON a.id = acn.artist_id
         WHERE acn.artist_credit_id = ?1 ORDER BY acn.position",
        artist_credit_id
    )
    .fetch_all(&db.pool)
    .await?)
}

/// Credit names for every artist credit used by the tracks of a release.
pub async fn release_track_credit_names(db: &Db, release_id: &str) -> Result<Vec<CreditNameRow>> {
    Ok(sqlx::query_as!(
        CreditNameRow,
        r#"SELECT acn.artist_credit_id AS "artist_credit_id!", acn.artist_id AS "artist_id!", a.name AS "name!",
                  acn.credited_as AS "credited_as!", acn.join_phrase AS "join_phrase!"
           FROM artist_credit_name acn JOIN artist a ON a.id = acn.artist_id
           WHERE acn.artist_credit_id IN (
               SELECT DISTINCT t.artist_credit_id FROM track t JOIN medium m ON m.id = t.medium_id WHERE m.release_id = ?1)
           ORDER BY acn.artist_credit_id, acn.position"#,
        release_id
    )
    .fetch_all(&db.pool)
    .await?)
}

pub async fn genres(db: &Db, entity_type: &str, entity_id: &str) -> Result<Vec<String>> {
    Ok(sqlx::query_scalar!(
        r#"SELECT g.name AS "name!" FROM entity_genre eg JOIN genre g ON g.id = eg.genre_id
           WHERE eg.entity_type = ?1 AND eg.entity_id = ?2
           GROUP BY g.id ORDER BY MAX(eg.weight) DESC, g.name"#,
        entity_type,
        entity_id
    )
    .fetch_all(&db.pool)
    .await?)
}

/// Raw tags of the first file of a release (shown as "release facts" for tag-only albums).
pub async fn first_file_tags(db: &Db, release_id: &str) -> Result<Option<String>> {
    Ok(sqlx::query_scalar!(
        r#"SELECT f.raw_tags AS "raw_tags!" FROM medium m JOIN track t ON t.medium_id = m.id
           JOIN file_track_link l ON l.track_id = t.id JOIN audio_file f ON f.id = l.audio_file_id
           WHERE m.release_id = ?1 AND f.deleted_at IS NULL ORDER BY m.position, t.position LIMIT 1"#,
        release_id
    )
    .fetch_optional(&db.pool)
    .await?)
}

// -----------------------------------------------------------------------------------------
// Artists
// -----------------------------------------------------------------------------------------

#[derive(Debug, Clone)]
pub struct ArtistItem {
    pub id: String,
    pub name: String,
    pub sort_name: String,
    pub disambiguation: Option<String>,
    pub album_count: i64,
    pub track_count: i64,
    /// Albums with a credit for the artist (as player, producer, writer…), for people who
    /// have none of their own.
    pub credited_album_count: i64,
    pub cover_image_id: Option<String>,
    /// Known only from file tags: no MusicBrainz identity to tell same-named people apart.
    pub from_tags: bool,
}

/// Artists by sort name. `own_only` leaves out people who are only credited on tracks;
/// `letter` keeps names starting with that letter (A–Z), or with anything else for `#`.
pub async fn artists(
    db: &Db,
    after: Option<(&str, &str)>,
    limit: i64,
    own_only: bool,
    letter: Option<&str>,
) -> Result<Vec<ArtistItem>> {
    let (k, id) = after.unwrap_or(("", ""));
    let has_cursor = after.is_some();
    Ok(sqlx::query_as!(
        ArtistItem,
        r#"SELECT a.id, a.name, a.sort_name, a.disambiguation, a.album_count, a.track_count,
                  (SELECT COUNT(DISTINCT r.release_group_id) FROM credit c JOIN release r ON r.id = c.release_id
                   WHERE c.artist_id = a.id) AS "credited_album_count!: i64",
                  (SELECT rg.cover_image_id FROM artist_credit_name acn
                   JOIN release_group rg ON rg.artist_credit_id = acn.artist_credit_id
                   WHERE acn.artist_id = a.id AND rg.in_library = 1 AND rg.cover_image_id IS NOT NULL
                   ORDER BY rg.year DESC LIMIT 1) AS "cover_image_id?: String",
                  a.mbid IS NULL AS "from_tags!: bool"
           FROM artist a
           WHERE a.in_library = 1 AND (NOT ?1 OR (a.sort_name, a.id) > (?2, ?3))
             AND (NOT ?5 OR a.album_count > 0 OR a.track_count > 0)
             AND (?6 IS NULL OR ?6 = CASE WHEN upper(substr(a.sort_name, 1, 1)) BETWEEN 'A' AND 'Z'
                                         THEN upper(substr(a.sort_name, 1, 1)) ELSE '#' END)
           ORDER BY a.sort_name, a.id LIMIT ?4"#,
        has_cursor,
        k,
        id,
        limit,
        own_only,
        letter
    )
    .fetch_all(&db.pool)
    .await?)
}

/// The letters names start with (by sort name; `#` for anything but A–Z), for the A–Z strip.
pub async fn artist_letters(db: &Db, own_only: bool) -> Result<Vec<String>> {
    Ok(sqlx::query_scalar!(
        r#"SELECT DISTINCT CASE WHEN upper(substr(sort_name, 1, 1)) BETWEEN 'A' AND 'Z'
                                THEN upper(substr(sort_name, 1, 1)) ELSE '#' END AS "letter!: String"
           FROM artist
           WHERE in_library = 1 AND (NOT ?1 OR album_count > 0 OR track_count > 0)
           ORDER BY 1"#,
        own_only
    )
    .fetch_all(&db.pool)
    .await?)
}

#[derive(Debug, Clone)]
pub struct ArtistRow {
    pub id: String,
    pub name: String,
    pub sort_name: String,
    pub disambiguation: Option<String>,
    pub r#type: Option<String>,
    pub country: Option<String>,
    pub begin_date: Option<String>,
    pub end_date: Option<String>,
    pub mbid: Option<String>,
    pub album_count: i64,
    pub track_count: i64,
}

pub async fn artist(db: &Db, id: &str) -> Result<Option<ArtistRow>> {
    Ok(sqlx::query_as!(
        ArtistRow,
        r#"SELECT id, name, sort_name, disambiguation, type AS "type", country, begin_date, end_date, mbid,
                  album_count, track_count
           FROM artist WHERE id = ?1"#,
        id
    )
    .fetch_optional(&db.pool)
    .await?)
}

/// Release groups credited to the artist (`main = true`) or on which the artist appears
/// only through track credits (`main = false`, "Appears on").
pub async fn artist_release_groups(db: &Db, artist_id: &str) -> Result<Vec<(bool, ReleaseGroupItem)>> {
    let rows = sqlx::query!(
        r#"SELECT rg.id AS "id!", rg.title AS "title!", ac.name AS "artist_credit?",
                  rg.year, rg.primary_type, rg.secondary_types AS "secondary_types!", rg.edition_count AS "edition_count!",
                  rg.cover_image_id, rg.quality, rg.added_at, rg.sort_title AS "sort_key!",
                  EXISTS (SELECT 1 FROM artist_credit_name x WHERE x.artist_credit_id = rg.artist_credit_id
                          AND x.artist_id = ?1) AS "main!: bool"
           FROM release_group rg LEFT JOIN artist_credit ac ON ac.id = rg.artist_credit_id
           WHERE rg.in_library = 1 AND (
               rg.artist_credit_id IN (SELECT artist_credit_id FROM artist_credit_name WHERE artist_id = ?1)
               OR rg.id IN (
                   SELECT r.release_group_id FROM release r JOIN medium m ON m.release_id = r.id
                   JOIN track t ON t.medium_id = m.id
                   WHERE t.artist_credit_id IN (SELECT artist_credit_id FROM artist_credit_name WHERE artist_id = ?1)))
           ORDER BY rg.year IS NULL, rg.year, rg.sort_title"#,
        artist_id
    )
    .fetch_all(&db.pool)
    .await?;
    Ok(rows
        .into_iter()
        .map(|r| {
            (
                r.main,
                ReleaseGroupItem {
                    id: r.id,
                    title: r.title,
                    artist_credit: r.artist_credit,
                    first_artist_id: None,
                    year: r.year,
                    primary_type: r.primary_type,
                    secondary_types: r.secondary_types,
                    edition_count: r.edition_count,
                    cover_image_id: r.cover_image_id,
                    quality: r.quality,
                    added_at: r.added_at,
                    sort_key: r.sort_key,
                },
            )
        })
        .collect())
}

/// The artist's own albums in the library (main credit), oldest first by original release
/// date: what "play all" on the artist page plays.
pub async fn artist_album_ids(db: &Db, artist_id: &str) -> Result<Vec<String>> {
    Ok(sqlx::query_scalar!(
        r#"SELECT rg.id AS "id!" FROM release_group rg
           WHERE rg.in_library = 1
             AND rg.artist_credit_id IN (SELECT artist_credit_id FROM artist_credit_name WHERE artist_id = ?1)
           ORDER BY COALESCE(rg.first_release_date, CAST(rg.year AS TEXT)) IS NULL,
                    COALESCE(rg.first_release_date, CAST(rg.year AS TEXT)), rg.sort_title, rg.id"#,
        artist_id
    )
    .fetch_all(&db.pool)
    .await?)
}

/// The tracks of an edition that have a live file, in disc and track order, each with its
/// best file (chosen as the track list chooses) and its recording.
pub async fn release_playable_tracks(
    db: &Db,
    release_id: &str,
) -> Result<Vec<(Option<String>, crate::credits::CreditedTrack)>> {
    let rows = sqlx::query!(
        r#"SELECT t.id AS "track_id!", m.release_id AS "release_id!", t.title AS "title!",
                  m.position AS "medium_position!", t.position AS "position!", t.length_ms, t.artist_credit_id,
                  t.recording_id,
                  (SELECT l.audio_file_id FROM file_track_link l JOIN audio_file f ON f.id = l.audio_file_id
                   WHERE l.track_id = t.id AND f.deleted_at IS NULL
                   ORDER BY f.is_lossless DESC, f.sample_rate DESC, f.id LIMIT 1) AS "audio_file_id!: String"
           FROM medium m JOIN track t ON t.medium_id = m.id
           WHERE m.release_id = ?1
             AND EXISTS (SELECT 1 FROM file_track_link l JOIN audio_file f ON f.id = l.audio_file_id
                         WHERE l.track_id = t.id AND f.deleted_at IS NULL)
           ORDER BY m.position, t.position, t.id"#,
        release_id
    )
    .fetch_all(&db.pool)
    .await?;
    Ok(rows
        .into_iter()
        .map(|r| {
            (
                r.recording_id,
                crate::credits::CreditedTrack {
                    track_id: r.track_id,
                    release_id: r.release_id,
                    title: r.title,
                    medium_position: r.medium_position,
                    position: r.position,
                    length_ms: r.length_ms,
                    artist_credit_id: r.artist_credit_id,
                    audio_file_id: Some(r.audio_file_id),
                },
            )
        })
        .collect())
}

// -----------------------------------------------------------------------------------------
// Tracks
// -----------------------------------------------------------------------------------------

#[derive(Debug, Clone)]
pub struct TrackItem {
    pub id: String,
    pub title: String,
    pub artist_credit: Option<String>,
    /// The first artist in the track's credit.
    pub artist_id: Option<String>,
    pub release_id: String,
    pub release_title: String,
    pub release_group_id: String,
    pub cover_image_id: Option<String>,
    pub length_ms: Option<i64>,
    pub disc: i64,
    pub position: i64,
    /// The track's best file (lossless and highest rate first). Its tempo and key are the
    /// track's: a copy that lacks them takes them from another copy of the recording.
    pub file: FileTech,
    pub sort_key: String,
}

/// Order of the track list.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum TrackSort {
    #[default]
    Title,
    /// Slowest first; tracks without a tempo last.
    Bpm,
    /// Round the Camelot wheel (1A, 1B, 2A, …), then by tempo; tracks without a key last.
    Key,
}

/// Narrows the track list by tempo and key (SCAN-009). Tempo and key are the recording's:
/// a file without them takes them from another copy of the same track, and a tagged value
/// on any copy wins over detection.
#[derive(Debug, Clone, Default)]
pub struct TrackFilter {
    pub bpm_min: Option<f64>,
    pub bpm_max: Option<f64>,
    /// Key codes (`auxiox_audio::Key::code`); empty means any key.
    pub keys: Vec<i64>,
}

pub async fn tracks(
    db: &Db,
    sort: TrackSort,
    filter: &TrackFilter,
    after: Option<(&str, &str)>,
    limit: i64,
) -> Result<Vec<TrackItem>> {
    let (k, id) = after.unwrap_or(("", ""));
    let has_cursor = after.is_some();
    let sort = sort as i64;
    let keys = (!filter.keys.is_empty()).then(|| serde_json::to_string(&filter.keys).unwrap_or_default());
    let rows = sqlx::query!(
        r#"WITH mix AS (
             SELECT l.track_id, max(x.bpm) AS bpm, max(x.tag_bpm) AS tag_bpm, max(x.musical_key) AS musical_key,
                    max(x.tag_key) AS tag_key
             FROM file_track_link l JOIN audio_file x ON x.id = l.audio_file_id
             WHERE x.deleted_at IS NULL
             GROUP BY l.track_id
           ), q AS (
             SELECT t.id, t.title, ac.name AS artist_credit, (SELECT acn.artist_id FROM artist_credit_name acn WHERE acn.artist_credit_id = t.artist_credit_id ORDER BY acn.position LIMIT 1) AS artist_id,
                    r.id AS release_id, r.title AS release_title,
                    r.release_group_id, r.cover_image_id, t.length_ms, m.position AS disc, t.position,
                    f.id AS file_id, f.container, f.codec, f.sample_rate, f.bit_depth, f.channels, f.bitrate,
                    f.is_lossless, f.is_dsd, f.dsd_rate, f.duration_ms, f.size, COALESCE(f.bpm, mix.bpm) AS bpm,
                    COALESCE(f.tag_bpm, mix.tag_bpm) AS tag_bpm, COALESCE(f.musical_key, mix.musical_key) AS musical_key,
                    COALESCE(f.tag_key, mix.tag_key) AS tag_key,
                    COALESCE(f.tag_bpm, mix.tag_bpm, f.bpm, mix.bpm) AS eff_bpm,
                    COALESCE(f.tag_key, mix.tag_key, f.musical_key, mix.musical_key) AS eff_key
             FROM track t
             JOIN medium m ON m.id = t.medium_id
             JOIN release r ON r.id = m.release_id
             LEFT JOIN artist_credit ac ON ac.id = t.artist_credit_id
             JOIN audio_file f ON f.id = (
                 SELECT l.audio_file_id FROM file_track_link l JOIN audio_file x ON x.id = l.audio_file_id
                 WHERE l.track_id = t.id AND x.deleted_at IS NULL
                 ORDER BY x.is_lossless DESC, x.sample_rate DESC, x.id LIMIT 1)
             LEFT JOIN mix ON mix.track_id = t.id
             WHERE r.in_library = 1
           ), s AS (
             SELECT q.*,
                    CASE ?1
                      WHEN 1 THEN printf('%09.3f', COALESCE(eff_bpm, 99999.0))
                      WHEN 2 THEN CASE WHEN eff_key IS NULL THEN 'zz' ELSE printf('%02d%s',
                                    (7 * ((eff_key % 12 + (eff_key >= 12) * 3) % 12) + 7) % 12 + 1,
                                    CASE WHEN eff_key >= 12 THEN 'A' ELSE 'B' END) END
                                  || printf('%09.3f', COALESCE(eff_bpm, 99999.0))
                      ELSE lower(title)
                    END AS sort_key
             FROM q
             WHERE (?2 IS NULL OR eff_bpm >= ?2) AND (?3 IS NULL OR eff_bpm <= ?3)
               AND (?4 IS NULL OR eff_key IN (SELECT value FROM json_each(?4)))
           )
           SELECT id AS "id!", title AS "title!", artist_credit AS "artist_credit?", artist_id AS "artist_id?",
                  release_id AS "release_id!",
                  release_title AS "release_title!", release_group_id AS "release_group_id!",
                  cover_image_id AS "cover_image_id?", length_ms AS "length_ms?: i64", disc AS "disc!: i64",
                  position AS "position!: i64", file_id AS "file_id!", container AS "container!",
                  codec AS "codec?", sample_rate AS "sample_rate?: i64", bit_depth AS "bit_depth?: i64",
                  channels AS "channels?: i64", bitrate AS "bitrate?: i64", is_lossless AS "is_lossless!: bool",
                  is_dsd AS "is_dsd!: bool", dsd_rate AS "dsd_rate?: i64", duration_ms AS "duration_ms!: i64",
                  size AS "size!: i64", bpm AS "bpm?: f64", tag_bpm AS "tag_bpm?: f64",
                  musical_key AS "musical_key?: i64", tag_key AS "tag_key?: i64", sort_key AS "sort_key!: String"
           FROM s
           WHERE (NOT ?5 OR (sort_key, id) > (?6, ?7))
           ORDER BY sort_key, id LIMIT ?8"#,
        sort,
        filter.bpm_min,
        filter.bpm_max,
        keys,
        has_cursor,
        k,
        id,
        limit
    )
    .fetch_all(&db.pool)
    .await?;
    Ok(rows
        .into_iter()
        .map(|r| TrackItem {
            file: FileTech {
                id: r.file_id,
                container: r.container,
                codec: r.codec,
                sample_rate: r.sample_rate,
                bit_depth: r.bit_depth,
                channels: r.channels,
                bitrate: r.bitrate,
                is_lossless: r.is_lossless,
                is_dsd: r.is_dsd,
                dsd_rate: r.dsd_rate,
                duration_ms: r.duration_ms,
                size: r.size,
                bpm: r.bpm,
                tag_bpm: r.tag_bpm,
                musical_key: r.musical_key,
                tag_key: r.tag_key,
            },
            id: r.id,
            title: r.title,
            artist_credit: r.artist_credit,
            artist_id: r.artist_id,
            release_id: r.release_id,
            release_title: r.release_title,
            release_group_id: r.release_group_id,
            cover_image_id: r.cover_image_id,
            length_ms: r.length_ms,
            disc: r.disc,
            position: r.position,
            sort_key: r.sort_key,
        })
        .collect())
}

// -----------------------------------------------------------------------------------------
// Stats
// -----------------------------------------------------------------------------------------

#[derive(Debug, Clone)]
pub struct Stats {
    pub files: i64,
    pub tracks: i64,
    pub albums: i64,
    pub artists: i64,
    pub own_artists: i64,
    pub total_duration_ms: i64,
    pub total_size: i64,
    pub pending_analysis: i64,
    pub local_albums: i64,
}

/// Library totals. `analysis_revision` is the scanner's current analysis revision: files
/// analysed by an older one count as pending.
pub async fn stats(db: &Db, analysis_revision: i64) -> Result<Stats> {
    Ok(sqlx::query_as!(
        Stats,
        r#"SELECT
             (SELECT COUNT(*) FROM audio_file WHERE deleted_at IS NULL) AS "files!: i64",
             (SELECT COUNT(DISTINCT l.track_id) FROM file_track_link l JOIN audio_file f ON f.id = l.audio_file_id
              WHERE f.deleted_at IS NULL) AS "tracks!: i64",
             (SELECT COUNT(*) FROM release_group WHERE in_library = 1) AS "albums!: i64",
             (SELECT COUNT(*) FROM artist WHERE in_library = 1) AS "artists!: i64",
             (SELECT COUNT(*) FROM artist WHERE in_library = 1 AND (album_count > 0 OR track_count > 0))
               AS "own_artists!: i64",
             (SELECT COALESCE(SUM(duration_ms), 0) FROM audio_file WHERE deleted_at IS NULL) AS "total_duration_ms!: i64",
             (SELECT COALESCE(SUM(size), 0) FROM audio_file WHERE deleted_at IS NULL) AS "total_size!: i64",
             (SELECT COUNT(*) FROM audio_file WHERE deleted_at IS NULL AND analysis_revision < ?1) AS "pending_analysis!: i64",
             (SELECT COUNT(*) FROM local_album) AS "local_albums!: i64""#,
        analysis_revision
    )
    .fetch_one(&db.pool)
    .await?)
}

/// Technical info and path of one live file (streaming and pictures look files up by ID only, AUTH-006).
#[derive(Debug, Clone)]
pub struct FileRow {
    pub id: String,
    pub path: String,
    pub container: String,
    pub size: i64,
    pub mtime_ns: i64,
    pub picture_hash: Option<String>,
}

pub async fn file(db: &Db, id: &str) -> Result<Option<FileRow>> {
    Ok(sqlx::query_as!(
        FileRow,
        "SELECT id, path, container, size, mtime_ns, picture_hash FROM audio_file WHERE id = ?1 AND deleted_at IS NULL",
        id
    )
    .fetch_optional(&db.pool)
    .await?)
}

/// Format details of one live file: what "now playing" shows about the stream.
#[derive(Debug, Clone)]
pub struct FileTech {
    pub id: String,
    pub container: String,
    pub codec: Option<String>,
    pub sample_rate: Option<i64>,
    pub bit_depth: Option<i64>,
    pub channels: Option<i64>,
    pub bitrate: Option<i64>,
    pub is_lossless: bool,
    pub is_dsd: bool,
    pub dsd_rate: Option<i64>,
    pub duration_ms: i64,
    pub size: i64,
    pub bpm: Option<f64>,
    pub tag_bpm: Option<f64>,
    pub musical_key: Option<i64>,
    pub tag_key: Option<i64>,
}

pub async fn file_tech(db: &Db, id: &str) -> Result<Option<FileTech>> {
    Ok(sqlx::query_as!(
        FileTech,
        r#"SELECT f.id, f.container, f.codec, f.sample_rate, f.bit_depth, f.channels, f.bitrate,
                  f.is_lossless AS "is_lossless: bool", f.is_dsd AS "is_dsd: bool", f.dsd_rate, f.duration_ms, f.size,
                  COALESCE(f.bpm, mix.bpm) AS "bpm?: f64", COALESCE(f.tag_bpm, mix.tag_bpm) AS "tag_bpm?: f64",
                  COALESCE(f.musical_key, mix.musical_key) AS "musical_key?: i64",
                  COALESCE(f.tag_key, mix.tag_key) AS "tag_key?: i64"
           FROM audio_file f, (
               SELECT max(x.bpm) AS bpm, max(x.tag_bpm) AS tag_bpm, max(x.musical_key) AS musical_key,
                      max(x.tag_key) AS tag_key
               FROM file_track_link a JOIN file_track_link b ON b.track_id = a.track_id
               JOIN audio_file x ON x.id = b.audio_file_id
               WHERE a.audio_file_id = ?1 AND x.deleted_at IS NULL) mix
           WHERE f.id = ?1 AND f.deleted_at IS NULL"#,
        id
    )
    .fetch_optional(&db.pool)
    .await?)
}

/// The album (release group) and edition a track belongs to: where a track search hit leads.
pub async fn track_album(db: &Db, track_id: &str) -> Result<Option<(String, String)>> {
    Ok(sqlx::query!(
        r#"SELECT r.release_group_id AS "release_group_id!", r.id AS "release_id!"
           FROM track t JOIN medium m ON m.id = t.medium_id JOIN release r ON r.id = m.release_id
           WHERE t.id = ?1"#,
        track_id
    )
    .fetch_optional(&db.pool)
    .await?
    .map(|r| (r.release_group_id, r.release_id)))
}
