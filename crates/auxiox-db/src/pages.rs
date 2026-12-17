//! Reads for the album, person, label, studio and work pages (§6.7, §6.8), overrides
//! (DM-001) and preferred editions (ED-003).

use auxiox_core::new_id;

use crate::{Db, Result};

// -----------------------------------------------------------------------------------------
// Descriptions, links, tags, listener data, images
// -----------------------------------------------------------------------------------------

#[derive(Debug, Clone)]
pub struct DescriptionRow {
    pub language: String,
    pub text: String,
    pub source: String,
    pub source_url: Option<String>,
    pub license: Option<String>,
    pub fetched_at: i64,
}

pub async fn descriptions(db: &Db, entity_type: &str, entity_id: &str) -> Result<Vec<DescriptionRow>> {
    Ok(sqlx::query_as!(
        DescriptionRow,
        "SELECT language, text, source, source_url, license, fetched_at FROM description
         WHERE entity_type = ?1 AND entity_id = ?2",
        entity_type,
        entity_id
    )
    .fetch_all(&db.pool)
    .await?)
}

#[derive(Debug, Clone)]
pub struct LinkRow {
    pub kind: String,
    pub url: String,
    pub source: String,
}

pub async fn links(db: &Db, entity_type: &str, entity_id: &str) -> Result<Vec<LinkRow>> {
    Ok(sqlx::query_as!(
        LinkRow,
        "SELECT kind, url, source FROM external_link WHERE entity_type = ?1 AND entity_id = ?2 ORDER BY kind, url",
        entity_type,
        entity_id
    )
    .fetch_all(&db.pool)
    .await?)
}

#[derive(Debug, Clone)]
pub struct WeightedName {
    pub name: String,
    pub source: String,
    pub weight: f64,
}

/// Genres (MusicBrainz first, then tags from files) with weights.
pub async fn genres(db: &Db, entity_type: &str, entity_id: &str) -> Result<Vec<WeightedName>> {
    Ok(sqlx::query_as!(
        WeightedName,
        "SELECT g.name, eg.source, eg.weight FROM entity_genre eg JOIN genre g ON g.id = eg.genre_id
         WHERE eg.entity_type = ?1 AND eg.entity_id = ?2
         ORDER BY CASE eg.source WHEN 'musicbrainz' THEN 0 ELSE 1 END, eg.weight DESC, g.name",
        entity_type,
        entity_id
    )
    .fetch_all(&db.pool)
    .await?)
}

pub async fn tags(db: &Db, entity_type: &str, entity_id: &str) -> Result<Vec<WeightedName>> {
    Ok(sqlx::query_as!(
        WeightedName,
        "SELECT name, source, weight FROM entity_tag WHERE entity_type = ?1 AND entity_id = ?2 ORDER BY weight DESC, name",
        entity_type,
        entity_id
    )
    .fetch_all(&db.pool)
    .await?)
}

#[derive(Debug, Clone)]
pub struct StatRow {
    pub source: String,
    pub listeners: Option<i64>,
    pub plays: Option<i64>,
    pub fetched_at: i64,
}

pub async fn listener_stats(db: &Db, entity_type: &str, entity_id: &str) -> Result<Vec<StatRow>> {
    Ok(sqlx::query_as!(
        StatRow,
        "SELECT source, listeners, plays, fetched_at FROM listener_stat WHERE entity_type = ?1 AND entity_id = ?2 ORDER BY source",
        entity_type,
        entity_id
    )
    .fetch_all(&db.pool)
    .await?)
}

#[derive(Debug, Clone)]
pub struct ImageRow {
    pub id: String,
    pub kind: String,
    pub source: String,
    pub source_url: Option<String>,
    pub attribution: Option<String>,
    pub license: Option<String>,
    pub comment: Option<String>,
    pub width: Option<i64>,
    pub height: Option<i64>,
}

/// Every image of an entity: local covers first, then by kind and position.
pub async fn images(db: &Db, entity_type: &str, entity_id: &str) -> Result<Vec<ImageRow>> {
    Ok(sqlx::query_as!(
        ImageRow,
        "SELECT id, kind, source, source_url, attribution, license, comment, width, height FROM image
         WHERE entity_type = ?1 AND entity_id = ?2
         ORDER BY CASE kind WHEN 'front' THEN 0 WHEN 'back' THEN 1 WHEN 'booklet' THEN 2 WHEN 'medium' THEN 3 ELSE 4 END,
                  CASE source WHEN 'folder' THEN 0 WHEN 'embedded' THEN 1 ELSE 2 END, position",
        entity_type,
        entity_id
    )
    .fetch_all(&db.pool)
    .await?)
}

/// A remote image's source for the image endpoint.
#[derive(Debug, Clone)]
pub struct ImageSource {
    pub source: String,
    pub source_ref: String,
}

// -----------------------------------------------------------------------------------------
// Releases
// -----------------------------------------------------------------------------------------

#[derive(Debug, Clone)]
pub struct ReleaseExtra {
    pub script: Option<String>,
    pub language: Option<String>,
    pub discogs_extras: Option<String>,
    pub fetched_at: Option<i64>,
    pub discogs_fetched_at: Option<i64>,
    pub mb_quality: Option<String>,
}

pub async fn release_extra(db: &Db, id: &str) -> Result<Option<ReleaseExtra>> {
    Ok(sqlx::query_as!(
        ReleaseExtra,
        "SELECT script, language, discogs_extras, fetched_at, discogs_fetched_at, mb_quality FROM release WHERE id = ?1",
        id
    )
    .fetch_optional(&db.pool)
    .await?)
}

/// The local albums playing a release, with their match state.
#[derive(Debug, Clone)]
pub struct ReleaseMatch {
    pub local_album_id: String,
    pub folder: String,
    pub match_status: String,
    pub match_source: Option<String>,
    pub match_score: Option<f64>,
    pub match_summary: Option<String>,
    pub match_by_user: bool,
}

pub async fn release_matches(db: &Db, release_id: &str) -> Result<Vec<ReleaseMatch>> {
    Ok(sqlx::query_as!(
        ReleaseMatch,
        r#"SELECT id AS local_album_id, folder, match_status, match_source, match_score, match_summary,
                  match_by_user AS "match_by_user: bool"
           FROM local_album WHERE release_id = ?1 ORDER BY folder"#,
        release_id
    )
    .fetch_all(&db.pool)
    .await?)
}

/// MATCH-002: files of the release's local albums that align to no track.
#[derive(Debug, Clone)]
pub struct ExtraFile {
    pub id: String,
    pub path: String,
    pub duration_ms: i64,
    pub title: Option<String>,
}

pub async fn extra_files(db: &Db, release_id: &str) -> Result<Vec<ExtraFile>> {
    Ok(sqlx::query_as!(
        ExtraFile,
        r#"SELECT f.id, f.path, f.duration_ms, json_extract(f.raw_tags, '$.TITLE[0]') AS "title?: String"
           FROM audio_file f JOIN local_album la ON la.id = f.local_album_id
           WHERE la.release_id = ?1 AND f.match_flag = 'extra' AND f.deleted_at IS NULL ORDER BY f.path"#,
        release_id
    )
    .fetch_all(&db.pool)
    .await?)
}

// -----------------------------------------------------------------------------------------
// Artists
// -----------------------------------------------------------------------------------------

#[derive(Debug, Clone)]
pub struct ArtistMore {
    pub area: Option<String>,
    pub gender: Option<String>,
    pub ended: bool,
    pub discogs_id: Option<i64>,
    pub wikidata_id: Option<String>,
    pub image_id: Option<String>,
    pub credit_count: i64,
    pub fetched_at: Option<i64>,
    pub source: String,
}

pub async fn artist_more(db: &Db, id: &str) -> Result<Option<ArtistMore>> {
    Ok(sqlx::query_as!(
        ArtistMore,
        r#"SELECT area, gender, ended AS "ended: bool", discogs_id, wikidata_id, image_id, credit_count, fetched_at, source
           FROM artist WHERE id = ?1"#,
        id
    )
    .fetch_optional(&db.pool)
    .await?)
}

#[derive(Debug, Clone)]
pub struct AliasRow {
    pub name: String,
    pub sort_name: Option<String>,
    pub locale: Option<String>,
    pub is_primary: bool,
    pub kind: Option<String>,
}

pub async fn aliases(db: &Db, artist_id: &str) -> Result<Vec<AliasRow>> {
    Ok(sqlx::query_as!(
        AliasRow,
        r#"SELECT name, sort_name, locale, is_primary AS "is_primary: bool", type AS kind FROM artist_alias
           WHERE artist_id = ?1
             -- A merged-in tag artist of the same spelling is no other name.
             AND NOT (source = 'merge' AND name_key = (SELECT name_key FROM artist WHERE id = ?1))
           ORDER BY is_primary DESC, locale IS NULL, name"#,
        artist_id
    )
    .fetch_all(&db.pool)
    .await?)
}

#[derive(Debug, Clone)]
pub struct MemberRow {
    pub artist_id: String,
    pub name: String,
    pub roles: String,
    pub begin_date: Option<String>,
    pub end_date: Option<String>,
    pub ended: bool,
    pub original: bool,
}

/// PER-002: members of a group.
pub async fn members(db: &Db, group_id: &str) -> Result<Vec<MemberRow>> {
    Ok(sqlx::query_as!(
        MemberRow,
        r#"SELECT a.id AS artist_id, a.name, m.roles, m.begin_date, m.end_date, m.ended AS "ended: bool",
                  m.original AS "original: bool"
           FROM artist_member m JOIN artist a ON a.id = m.member_id
           WHERE m.group_id = ?1 ORDER BY m.ended, m.begin_date IS NULL, m.begin_date, a.sort_name"#,
        group_id
    )
    .fetch_all(&db.pool)
    .await?)
}

/// PER-002: groups a person was in.
pub async fn member_of(db: &Db, member_id: &str) -> Result<Vec<MemberRow>> {
    Ok(sqlx::query_as!(
        MemberRow,
        r#"SELECT a.id AS artist_id, a.name, m.roles, m.begin_date, m.end_date, m.ended AS "ended: bool",
                  m.original AS "original: bool"
           FROM artist_member m JOIN artist a ON a.id = m.group_id
           WHERE m.member_id = ?1 ORDER BY m.begin_date IS NULL, m.begin_date, a.sort_name"#,
        member_id
    )
    .fetch_all(&db.pool)
    .await?)
}

/// Release groups by an artist that are not in the library (DM-003), for the discography
/// with "in my library only" off.
#[derive(Debug, Clone)]
pub struct DiscographyItem {
    pub id: String,
    pub title: String,
    pub primary_type: Option<String>,
    pub secondary_types: String,
    pub first_release_date: Option<String>,
    pub mbid: Option<String>,
    pub in_library: bool,
}

pub async fn discography_outside_library(db: &Db, artist_id: &str) -> Result<Vec<DiscographyItem>> {
    Ok(sqlx::query_as!(
        DiscographyItem,
        r#"SELECT DISTINCT rg.id AS "id!", rg.title AS "title!", rg.primary_type, rg.secondary_types AS "secondary_types!",
                  rg.first_release_date, rg.mbid, rg.in_library AS "in_library!: bool"
           FROM release_group rg JOIN artist_credit_name acn ON acn.artist_credit_id = rg.artist_credit_id
           WHERE acn.artist_id = ?1 AND rg.in_library = 0
           ORDER BY rg.first_release_date IS NULL, rg.first_release_date, rg.title"#,
        artist_id
    )
    .fetch_all(&db.pool)
    .await?)
}

/// PER-003 Credits tab summary: per role, how many releases and tracks.
#[derive(Debug, Clone)]
pub struct RoleSummary {
    pub role: String,
    pub category: String,
    pub instrument: Option<String>,
    pub releases: i64,
    pub tracks: i64,
}

pub async fn credit_summary(db: &Db, artist_id: &str) -> Result<Vec<RoleSummary>> {
    Ok(sqlx::query_as!(
        RoleSummary,
        r#"SELECT c.role AS "role!", c.category AS "category!", c.instrument,
                  COUNT(DISTINCT c.release_id) AS "releases!: i64",
                  COALESCE(SUM(CASE WHEN c.scope_type = 'release' THEN r.track_count
                                    ELSE (SELECT COUNT(*) FROM credit_track ct WHERE ct.credit_id = c.id) END), 0) AS "tracks!: i64"
           FROM credit c JOIN release r ON r.id = c.release_id AND r.in_library = 1
           WHERE c.artist_id = ?1 AND c.hidden = 0
           GROUP BY c.role, c.category, c.instrument
           ORDER BY 4 DESC, c.role"#,
        artist_id
    )
    .fetch_all(&db.pool)
    .await?)
}

// -----------------------------------------------------------------------------------------
// Labels, places, works
// -----------------------------------------------------------------------------------------

#[derive(Debug, Clone)]
pub struct LabelDetailRow {
    pub id: String,
    pub name: String,
    pub kind: Option<String>,
    pub country: Option<String>,
    pub disambiguation: Option<String>,
    pub label_code: Option<i64>,
    pub mbid: Option<String>,
    pub discogs_id: Option<i64>,
}

pub async fn label(db: &Db, id: &str) -> Result<Option<LabelDetailRow>> {
    Ok(sqlx::query_as!(
        LabelDetailRow,
        "SELECT id, name, type AS kind, country, disambiguation, label_code, mbid, discogs_id FROM label WHERE id = ?1",
        id
    )
    .fetch_optional(&db.pool)
    .await?)
}

#[derive(Debug, Clone)]
pub struct LabelRelease {
    pub release_id: String,
    pub release_group_id: String,
    pub title: String,
    pub date: Option<String>,
    pub catalog_number: Option<String>,
    pub cover_image_id: Option<String>,
    pub artist_credit_id: Option<String>,
    pub in_library: bool,
}

/// PER-005: releases on a label with catalogue numbers.
pub async fn label_releases(db: &Db, label_id: &str) -> Result<Vec<LabelRelease>> {
    Ok(sqlx::query_as!(
        LabelRelease,
        r#"SELECT r.id AS release_id, r.release_group_id, r.title, r.date, rl.catalog_number,
                  COALESCE(r.cover_image_id, rg.cover_image_id) AS cover_image_id, r.artist_credit_id,
                  r.in_library AS "in_library: bool"
           FROM release_label rl JOIN release r ON r.id = rl.release_id JOIN release_group rg ON rg.id = r.release_group_id
           WHERE rl.label_id = ?1
           ORDER BY r.in_library DESC, rl.catalog_number, r.date"#,
        label_id
    )
    .fetch_all(&db.pool)
    .await?)
}

#[derive(Debug, Clone)]
pub struct PlaceRow {
    pub id: String,
    pub name: String,
    pub kind: Option<String>,
    pub address: Option<String>,
    pub area: Option<String>,
    pub coordinates: Option<String>,
    pub disambiguation: Option<String>,
    pub begin_date: Option<String>,
    pub end_date: Option<String>,
    pub mbid: Option<String>,
}

pub async fn place(db: &Db, id: &str) -> Result<Option<PlaceRow>> {
    Ok(sqlx::query_as!(
        PlaceRow,
        "SELECT id, name, type AS kind, address, area, coordinates, disambiguation, begin_date, end_date, mbid
         FROM place WHERE id = ?1",
        id
    )
    .fetch_optional(&db.pool)
    .await?)
}

#[derive(Debug, Clone)]
pub struct WorkRow {
    pub id: String,
    pub title: String,
    pub kind: Option<String>,
    pub iswcs: String,
    pub languages: String,
    pub disambiguation: Option<String>,
    pub mbid: Option<String>,
}

pub async fn work(db: &Db, id: &str) -> Result<Option<WorkRow>> {
    Ok(sqlx::query_as!(
        WorkRow,
        "SELECT id, title, type AS kind, iswcs, languages, disambiguation, mbid FROM work WHERE id = ?1",
        id
    )
    .fetch_optional(&db.pool)
    .await?)
}

#[derive(Debug, Clone)]
pub struct WorkWriter {
    pub artist_id: String,
    pub name: String,
    pub role: String,
    pub credited_as: Option<String>,
}

pub async fn work_writers(db: &Db, work_id: &str) -> Result<Vec<WorkWriter>> {
    Ok(sqlx::query_as!(
        WorkWriter,
        "SELECT a.id AS artist_id, a.name, wc.role, wc.credited_as FROM work_credit wc JOIN artist a ON a.id = wc.artist_id
         WHERE wc.work_id = ?1 ORDER BY wc.role, a.sort_name",
        work_id
    )
    .fetch_all(&db.pool)
    .await?)
}

// -----------------------------------------------------------------------------------------
// Overrides (DM-001) and preferred editions (ED-003)
// -----------------------------------------------------------------------------------------

#[derive(Debug, Clone)]
pub struct OverrideRow {
    pub id: String,
    pub entity_type: String,
    pub entity_id: String,
    pub field: String,
    pub value: String,
    pub user_id: Option<String>,
    pub created_at: i64,
}

/// Overrides that apply to a user: their own and the global ones.
pub async fn overrides_for(
    db: &Db,
    entity_type: &str,
    entity_ids: &[String],
    user_id: &str,
) -> Result<Vec<OverrideRow>> {
    let ids = serde_json::to_string(entity_ids)?;
    Ok(sqlx::query_as!(
        OverrideRow,
        "SELECT id, entity_type, entity_id, field, value, user_id, created_at FROM field_override
         WHERE entity_type = ?1 AND entity_id IN (SELECT value FROM json_each(?2)) AND (user_id IS NULL OR user_id = ?3)",
        entity_type,
        ids,
        user_id
    )
    .fetch_all(&db.pool)
    .await?)
}

pub async fn set_override(
    db: &Db,
    entity_type: &str,
    entity_id: &str,
    field: &str,
    value: &str,
    user_id: Option<&str>,
    now: i64,
) -> Result<String> {
    let id = new_id();
    let mut tx = db.begin().await?;
    sqlx::query!(
        "DELETE FROM field_override WHERE entity_type = ?1 AND entity_id = ?2 AND field = ?3 AND IFNULL(user_id, '') = IFNULL(?4, '')",
        entity_type,
        entity_id,
        field,
        user_id
    )
    .execute(&mut *tx)
    .await?;
    sqlx::query!(
        "INSERT INTO field_override (id, entity_type, entity_id, field, value, user_id, created_at)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
        id,
        entity_type,
        entity_id,
        field,
        value,
        user_id,
        now
    )
    .execute(&mut *tx)
    .await?;
    tx.commit().await?;
    Ok(id)
}

pub async fn delete_override(
    db: &Db,
    entity_type: &str,
    entity_id: &str,
    field: &str,
    user_id: Option<&str>,
) -> Result<bool> {
    let res = sqlx::query!(
        "DELETE FROM field_override WHERE entity_type = ?1 AND entity_id = ?2 AND field = ?3 AND IFNULL(user_id, '') = IFNULL(?4, '')",
        entity_type,
        entity_id,
        field,
        user_id
    )
    .execute(&db.pool)
    .await?;
    Ok(res.rows_affected() > 0)
}

/// ED-003: the user's choice, else the admin's global choice.
pub async fn preferred_edition(
    db: &Db,
    release_group_id: &str,
    user_id: &str,
) -> Result<(Option<String>, Option<String>)> {
    let rows = sqlx::query!(
        "SELECT user_id, release_id FROM preferred_edition WHERE release_group_id = ?1 AND user_id IN (?2, '')",
        release_group_id,
        user_id
    )
    .fetch_all(&db.pool)
    .await?;
    let user = rows.iter().find(|r| r.user_id == user_id && !user_id.is_empty()).map(|r| r.release_id.clone());
    let global = rows.iter().find(|r| r.user_id.is_empty()).map(|r| r.release_id.clone());
    Ok((user, global))
}

/// `user_id = ""` sets the global choice; `release_id = None` clears it.
pub async fn set_preferred_edition(
    db: &Db,
    release_group_id: &str,
    user_id: &str,
    release_id: Option<&str>,
) -> Result<()> {
    match release_id {
        Some(r) => {
            sqlx::query!(
                "INSERT INTO preferred_edition (release_group_id, user_id, release_id) VALUES (?1, ?2, ?3)
                 ON CONFLICT (release_group_id, user_id) DO UPDATE SET release_id = excluded.release_id",
                release_group_id,
                user_id,
                r
            )
            .execute(&db.pool)
            .await?;
        }
        None => {
            sqlx::query!(
                "DELETE FROM preferred_edition WHERE release_group_id = ?1 AND user_id = ?2",
                release_group_id,
                user_id
            )
            .execute(&db.pool)
            .await?;
        }
    }
    Ok(())
}

/// MusicBrainz ID of a release group's or artist's first known MBID (for "More by this artist").
pub async fn more_by_artist(db: &Db, artist_id: &str, except_release_group: &str, limit: i64) -> Result<Vec<String>> {
    Ok(sqlx::query_scalar!(
        r#"SELECT DISTINCT rg.id AS "id!" FROM release_group rg
           JOIN artist_credit_name acn ON acn.artist_credit_id = rg.artist_credit_id
           WHERE acn.artist_id = ?1 AND rg.id <> ?2 AND rg.in_library = 1
           ORDER BY rg.year LIMIT ?3"#,
        artist_id,
        except_release_group,
        limit
    )
    .fetch_all(&db.pool)
    .await?)
}

/// Album cards for a list of release group IDs, in the given order.
pub async fn release_group_items(db: &Db, ids: &[String]) -> Result<Vec<crate::browse::ReleaseGroupItem>> {
    let list = serde_json::to_string(ids)?;
    let mut rows = sqlx::query_as!(
        crate::browse::ReleaseGroupItem,
        r#"SELECT rg.id AS "id!", rg.title AS "title!", ac.name AS artist_credit,
                  (SELECT acn.artist_id FROM artist_credit_name acn WHERE acn.artist_credit_id = rg.artist_credit_id
                   ORDER BY acn.position LIMIT 1) AS first_artist_id,
                  rg.year, rg.primary_type, rg.secondary_types AS "secondary_types!", rg.edition_count AS "edition_count!",
                  rg.cover_image_id, rg.quality, rg.added_at, rg.sort_title AS "sort_key!"
           FROM release_group rg LEFT JOIN artist_credit ac ON ac.id = rg.artist_credit_id
           WHERE rg.id IN (SELECT value FROM json_each(?1))"#,
        list
    )
    .fetch_all(&db.pool)
    .await?;
    rows.sort_by_key(|r| ids.iter().position(|i| *i == r.id));
    Ok(rows)
}
