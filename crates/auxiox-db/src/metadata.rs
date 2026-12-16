//! Writes for entities that come from MusicBrainz and the other metadata sources (M2).
//!
//! Tag-derived rows are converted in place when MusicBrainz identifies them, so the IDs the
//! API has handed out stay valid (ARCH-004).

use auxiox_core::new_id;
use auxiox_core::normalize::{artist_key, default_sort_name, key, sort_key};

use crate::{Db, Result, Tx};

// -----------------------------------------------------------------------------------------
// Artists
// -----------------------------------------------------------------------------------------

/// An artist as a MusicBrainz response describes it. Light references (inside a release)
/// carry fewer fields than a full lookup; missing fields never erase stored ones.
#[derive(Debug, Clone, Default)]
pub struct MbArtist {
    pub mbid: String,
    pub name: String,
    pub sort_name: Option<String>,
    pub disambiguation: Option<String>,
    pub kind: Option<String>,
    pub gender: Option<String>,
    pub country: Option<String>,
    pub area: Option<String>,
    pub begin_date: Option<String>,
    pub end_date: Option<String>,
    pub ended: Option<bool>,
}

/// Finds or creates the artist for a MusicBrainz artist. With `merge_by_name`, a tag
/// artist with the same normalised name and no MBID becomes this artist (MATCH-005); use it
/// only for the artists credited on a matched album, never for other credited people.
pub async fn upsert_mb_artist(tx: &mut Tx, a: &MbArtist, merge_by_name: bool, now: i64) -> Result<String> {
    let name_key = artist_key(&a.name);
    let existing =
        match sqlx::query_scalar!("SELECT id FROM artist WHERE mbid = ?1", a.mbid).fetch_optional(&mut **tx).await? {
            Some(id) => Some(id),
            None if merge_by_name => {
                sqlx::query_scalar!(
                    "SELECT id FROM artist WHERE name_key = ?1 AND mbid IS NULL AND source = 'tags'
                 ORDER BY created_at LIMIT 1",
                    name_key
                )
                .fetch_optional(&mut **tx)
                .await?
            }
            None => None,
        };
    let sort = a.sort_name.clone().filter(|s| !s.is_empty());
    let disamb = a.disambiguation.clone().filter(|s| !s.is_empty());
    let ended = a.ended.map(i64::from);
    match existing {
        Some(id) => {
            sqlx::query!(
                "UPDATE artist SET mbid = ?2, name = ?3, name_key = ?4, sort_name = COALESCE(?5, sort_name),
                        disambiguation = COALESCE(?6, disambiguation), type = COALESCE(?7, type),
                        gender = COALESCE(?8, gender), country = COALESCE(?9, country), area = COALESCE(?10, area),
                        begin_date = COALESCE(?11, begin_date), end_date = COALESCE(?12, end_date),
                        ended = COALESCE(?13, ended),
                        source = CASE WHEN source = 'musicbrainz' THEN source ELSE 'musicbrainz' END,
                        updated_at = ?14
                 WHERE id = ?1",
                id,
                a.mbid,
                a.name,
                name_key,
                sort,
                disamb,
                a.kind,
                a.gender,
                a.country,
                a.area,
                a.begin_date,
                a.end_date,
                ended,
                now
            )
            .execute(&mut **tx)
            .await?;
            Ok(id)
        }
        None => {
            let id = new_id();
            let sort = sort.unwrap_or_else(|| default_sort_name(&a.name));
            let ended = ended.unwrap_or(0);
            sqlx::query!(
                "INSERT INTO artist (id, name, sort_name, name_key, disambiguation, type, gender, country, area,
                                     begin_date, end_date, ended, mbid, source, in_library, created_at, updated_at)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, 'musicbrainz', 0, ?14, ?14)",
                id,
                a.name,
                sort,
                name_key,
                disamb,
                a.kind,
                a.gender,
                a.country,
                a.area,
                a.begin_date,
                a.end_date,
                ended,
                a.mbid,
                now
            )
            .execute(&mut **tx)
            .await?;
            Ok(id)
        }
    }
}

/// The artist with this Discogs ID, or a new Discogs-only artist (CR-006, last step).
pub async fn discogs_artist(tx: &mut Tx, discogs_id: i64, name: &str, now: i64) -> Result<String> {
    if let Some(id) =
        sqlx::query_scalar!("SELECT id FROM artist WHERE discogs_id = ?1 ORDER BY mbid IS NULL LIMIT 1", discogs_id)
            .fetch_optional(&mut **tx)
            .await?
    {
        return Ok(id);
    }
    let id = new_id();
    let name_key = artist_key(name);
    let sort = default_sort_name(name);
    sqlx::query!(
        "INSERT INTO artist (id, name, sort_name, name_key, discogs_id, source, in_library, created_at, updated_at)
         VALUES (?1, ?2, ?3, ?4, ?5, 'discogs', 0, ?6, ?6)",
        id,
        name,
        sort,
        name_key,
        discogs_id,
        now
    )
    .execute(&mut **tx)
    .await?;
    Ok(id)
}

pub async fn artist_by_discogs_id(tx: &mut Tx, discogs_id: i64) -> Result<Option<String>> {
    Ok(sqlx::query_scalar!("SELECT id FROM artist WHERE discogs_id = ?1 ORDER BY mbid IS NULL LIMIT 1", discogs_id)
        .fetch_optional(&mut **tx)
        .await?)
}

/// Records the Discogs ID of an artist unless another artist already has it.
pub async fn set_artist_discogs_id(tx: &mut Tx, artist_id: &str, discogs_id: i64) -> Result<()> {
    sqlx::query!(
        "UPDATE artist SET discogs_id = ?2 WHERE id = ?1 AND discogs_id IS NULL
           AND NOT EXISTS (SELECT 1 FROM artist a WHERE a.discogs_id = ?2 AND a.id <> ?1 AND a.mbid IS NOT NULL)",
        artist_id,
        discogs_id
    )
    .execute(&mut **tx)
    .await?;
    Ok(())
}

/// A tag artist (by name) for a credit found only in tags.
pub async fn artist_id_by_name_key(tx: &mut Tx, name: &str) -> Result<Option<String>> {
    let k = artist_key(name);
    let by_name =
        sqlx::query_scalar!("SELECT id FROM artist WHERE name_key = ?1 ORDER BY (mbid IS NULL), created_at LIMIT 1", k)
            .fetch_optional(&mut **tx)
            .await?;
    if by_name.is_some() {
        return Ok(by_name);
    }
    Ok(sqlx::query_scalar!("SELECT artist_id FROM artist_alias WHERE name_key = ?1 LIMIT 1", k)
        .fetch_optional(&mut **tx)
        .await?)
}

/// Details from a full artist lookup.
#[derive(Debug, Clone, Default)]
pub struct ArtistDetails {
    pub wikidata_id: Option<String>,
    pub discogs_id: Option<i64>,
}

pub async fn set_artist_details(tx: &mut Tx, id: &str, d: &ArtistDetails, now: i64) -> Result<()> {
    sqlx::query!(
        "UPDATE artist SET wikidata_id = COALESCE(?2, wikidata_id), fetched_at = ?3, enrich_priority = 0, updated_at = ?3
         WHERE id = ?1",
        id,
        d.wikidata_id,
        now
    )
    .execute(&mut **tx)
    .await?;
    if let Some(did) = d.discogs_id {
        set_artist_discogs_id(tx, id, did).await?;
    }
    Ok(())
}

pub async fn mark_artist_fetched(tx: &mut Tx, id: &str, now: i64) -> Result<()> {
    sqlx::query!("UPDATE artist SET fetched_at = ?2, enrich_priority = 0 WHERE id = ?1", id, now)
        .execute(&mut **tx)
        .await?;
    Ok(())
}

pub async fn set_artist_image(tx: &mut Tx, id: &str, image_id: Option<&str>) -> Result<()> {
    sqlx::query!("UPDATE artist SET image_id = ?2 WHERE id = ?1", id, image_id).execute(&mut **tx).await?;
    Ok(())
}

#[derive(Debug, Clone)]
pub struct Alias {
    pub name: String,
    pub sort_name: Option<String>,
    pub locale: Option<String>,
    pub primary: bool,
    pub kind: Option<String>,
}

pub async fn replace_aliases(tx: &mut Tx, artist_id: &str, source: &str, aliases: &[Alias]) -> Result<()> {
    sqlx::query!("DELETE FROM artist_alias WHERE artist_id = ?1 AND source = ?2", artist_id, source)
        .execute(&mut **tx)
        .await?;
    for a in aliases {
        let id = new_id();
        let k = artist_key(&a.name);
        sqlx::query!(
            "INSERT OR IGNORE INTO artist_alias (id, artist_id, name, sort_name, name_key, locale, is_primary, type, source)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)",
            id,
            artist_id,
            a.name,
            a.sort_name,
            k,
            a.locale,
            a.primary,
            a.kind,
            source
        )
        .execute(&mut **tx)
        .await?;
    }
    Ok(())
}

#[derive(Debug, Clone)]
pub struct Membership {
    pub group_id: String,
    pub member_id: String,
    pub roles: Vec<String>,
    pub begin_date: Option<String>,
    pub end_date: Option<String>,
    pub ended: bool,
    pub original: bool,
}

/// Replaces the memberships that involve `artist_id` (as group or member) from `source`.
pub async fn replace_memberships(tx: &mut Tx, artist_id: &str, source: &str, rows: &[Membership]) -> Result<()> {
    sqlx::query!(
        "DELETE FROM artist_member WHERE (group_id = ?1 OR member_id = ?1) AND source = ?2",
        artist_id,
        source
    )
    .execute(&mut **tx)
    .await?;
    for m in rows {
        let id = new_id();
        let roles = serde_json::to_string(&m.roles)?;
        sqlx::query!(
            "INSERT OR IGNORE INTO artist_member (id, group_id, member_id, roles, begin_date, end_date, ended, original, source)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)",
            id,
            m.group_id,
            m.member_id,
            roles,
            m.begin_date,
            m.end_date,
            m.ended,
            m.original,
            source
        )
        .execute(&mut **tx)
        .await?;
    }
    Ok(())
}

// -----------------------------------------------------------------------------------------
// Labels, places, instruments, works
// -----------------------------------------------------------------------------------------

#[derive(Debug, Clone, Default)]
pub struct MbLabel {
    pub mbid: String,
    pub name: String,
    pub disambiguation: Option<String>,
    pub kind: Option<String>,
    pub country: Option<String>,
    pub label_code: Option<i64>,
}

/// MusicBrainz label: by MBID, else the tag label of the same name, else new.
pub async fn upsert_mb_label(tx: &mut Tx, l: &MbLabel, now: i64) -> Result<String> {
    let k = key(&l.name);
    let existing =
        match sqlx::query_scalar!("SELECT id FROM label WHERE mbid = ?1", l.mbid).fetch_optional(&mut **tx).await? {
            Some(id) => Some(id),
            None => {
                sqlx::query_scalar!("SELECT id FROM label WHERE name_key = ?1 AND mbid IS NULL", k)
                    .fetch_optional(&mut **tx)
                    .await?
            }
        };
    let disamb = l.disambiguation.clone().filter(|s| !s.is_empty());
    match existing {
        Some(id) => {
            sqlx::query!(
                "UPDATE label SET mbid = ?2, name = ?3, name_key = ?4, disambiguation = COALESCE(?5, disambiguation),
                        type = COALESCE(?6, type), country = COALESCE(?7, country), label_code = COALESCE(?8, label_code),
                        source = 'musicbrainz', updated_at = ?9
                 WHERE id = ?1",
                id,
                l.mbid,
                l.name,
                k,
                disamb,
                l.kind,
                l.country,
                l.label_code,
                now
            )
            .execute(&mut **tx)
            .await?;
            Ok(id)
        }
        None => {
            let id = new_id();
            sqlx::query!(
                "INSERT INTO label (id, name, name_key, disambiguation, type, country, label_code, mbid, source,
                                    created_at, updated_at)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, 'musicbrainz', ?9, ?9)",
                id,
                l.name,
                k,
                disamb,
                l.kind,
                l.country,
                l.label_code,
                l.mbid,
                now
            )
            .execute(&mut **tx)
            .await?;
            Ok(id)
        }
    }
}

/// A label known only by name from Discogs (business credits such as ℗ holders).
pub async fn discogs_label(tx: &mut Tx, discogs_id: Option<i64>, name: &str, now: i64) -> Result<String> {
    if let Some(did) = discogs_id
        && let Some(id) = sqlx::query_scalar!("SELECT id FROM label WHERE discogs_id = ?1 LIMIT 1", did)
            .fetch_optional(&mut **tx)
            .await?
    {
        return Ok(id);
    }
    let k = key(name);
    if let Some(id) = sqlx::query_scalar!("SELECT id FROM label WHERE name_key = ?1 ORDER BY mbid IS NULL LIMIT 1", k)
        .fetch_optional(&mut **tx)
        .await?
    {
        if let Some(did) = discogs_id {
            sqlx::query!("UPDATE label SET discogs_id = COALESCE(discogs_id, ?2) WHERE id = ?1", id, did)
                .execute(&mut **tx)
                .await?;
        }
        return Ok(id);
    }
    let id = new_id();
    sqlx::query!(
        "INSERT INTO label (id, name, name_key, discogs_id, source, created_at, updated_at)
         VALUES (?1, ?2, ?3, ?4, 'discogs', ?5, ?5)",
        id,
        name,
        k,
        discogs_id,
        now
    )
    .execute(&mut **tx)
    .await?;
    Ok(id)
}

#[derive(Debug, Clone, Default)]
pub struct MbPlace {
    pub mbid: Option<String>,
    pub discogs_id: Option<i64>,
    pub name: String,
    pub kind: Option<String>,
    pub address: Option<String>,
    pub area: Option<String>,
    pub coordinates: Option<String>,
    pub disambiguation: Option<String>,
    pub begin_date: Option<String>,
    pub end_date: Option<String>,
}

/// A place by MBID, else by Discogs ID, else by name among places without an MBID.
pub async fn upsert_place(tx: &mut Tx, p: &MbPlace, source: &str, now: i64) -> Result<String> {
    let k = key(&p.name);
    let mut existing = None;
    if let Some(m) = &p.mbid {
        existing = sqlx::query_scalar!("SELECT id FROM place WHERE mbid = ?1", m).fetch_optional(&mut **tx).await?;
    }
    if existing.is_none()
        && let Some(d) = p.discogs_id
    {
        existing =
            sqlx::query_scalar!("SELECT id FROM place WHERE discogs_id = ?1", d).fetch_optional(&mut **tx).await?;
    }
    if existing.is_none() && p.mbid.is_none() {
        existing =
            sqlx::query_scalar!("SELECT id FROM place WHERE name_key = ?1 ORDER BY mbid IS NULL DESC LIMIT 1", k)
                .fetch_optional(&mut **tx)
                .await?;
    }
    let disamb = p.disambiguation.clone().filter(|s| !s.is_empty());
    match existing {
        Some(id) => {
            sqlx::query!(
                "UPDATE place SET mbid = COALESCE(mbid, ?2), discogs_id = COALESCE(discogs_id, ?3), name = ?4, name_key = ?5,
                        type = COALESCE(?6, type), address = COALESCE(?7, address), area = COALESCE(?8, area),
                        coordinates = COALESCE(?9, coordinates), disambiguation = COALESCE(?10, disambiguation),
                        begin_date = COALESCE(?11, begin_date), end_date = COALESCE(?12, end_date), updated_at = ?13
                 WHERE id = ?1",
                id,
                p.mbid,
                p.discogs_id,
                p.name,
                k,
                p.kind,
                p.address,
                p.area,
                p.coordinates,
                disamb,
                p.begin_date,
                p.end_date,
                now
            )
            .execute(&mut **tx)
            .await?;
            Ok(id)
        }
        None => {
            let id = new_id();
            sqlx::query!(
                "INSERT INTO place (id, name, name_key, type, address, area, coordinates, disambiguation, begin_date,
                                    end_date, mbid, discogs_id, source, created_at, updated_at)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?14)",
                id,
                p.name,
                k,
                p.kind,
                p.address,
                p.area,
                p.coordinates,
                disamb,
                p.begin_date,
                p.end_date,
                p.mbid,
                p.discogs_id,
                source,
                now
            )
            .execute(&mut **tx)
            .await?;
            Ok(id)
        }
    }
}

pub async fn mark_place_fetched(tx: &mut Tx, id: &str, now: i64) -> Result<()> {
    sqlx::query!("UPDATE place SET fetched_at = ?2 WHERE id = ?1", id, now).execute(&mut **tx).await?;
    Ok(())
}

pub async fn mark_label_fetched(tx: &mut Tx, id: &str, now: i64) -> Result<()> {
    sqlx::query!("UPDATE label SET fetched_at = ?2 WHERE id = ?1", id, now).execute(&mut **tx).await?;
    Ok(())
}

/// Instrument by name (and MBID when MusicBrainz names it).
pub async fn upsert_instrument(tx: &mut Tx, name: &str, mbid: Option<&str>) -> Result<String> {
    let k = key(name);
    let id = new_id();
    Ok(sqlx::query_scalar!(
        r#"INSERT INTO instrument (id, name, name_key, mbid) VALUES (?1, ?2, ?3, ?4)
           ON CONFLICT (name_key) DO UPDATE SET mbid = COALESCE(instrument.mbid, excluded.mbid)
           RETURNING id AS "id!""#,
        id,
        name,
        k,
        mbid
    )
    .fetch_one(&mut **tx)
    .await?)
}

#[derive(Debug, Clone, Default)]
pub struct MbWork {
    pub mbid: String,
    pub title: String,
    pub kind: Option<String>,
    pub iswcs: Vec<String>,
    pub languages: Vec<String>,
    pub disambiguation: Option<String>,
}

pub async fn upsert_work(tx: &mut Tx, w: &MbWork, now: i64) -> Result<String> {
    let id = new_id();
    let iswcs = serde_json::to_string(&w.iswcs)?;
    let langs = serde_json::to_string(&w.languages)?;
    let disamb = w.disambiguation.clone().filter(|s| !s.is_empty());
    Ok(sqlx::query_scalar!(
        r#"INSERT INTO work (id, title, type, iswcs, languages, disambiguation, mbid, source, created_at, updated_at)
           VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, 'musicbrainz', ?8, ?8)
           ON CONFLICT (mbid) DO UPDATE SET title = excluded.title, type = excluded.type, iswcs = excluded.iswcs,
               languages = excluded.languages, disambiguation = excluded.disambiguation, updated_at = excluded.updated_at
           RETURNING id AS "id!""#,
        id,
        w.title,
        w.kind,
        iswcs,
        langs,
        disamb,
        w.mbid,
        now
    )
    .fetch_one(&mut **tx)
    .await?)
}

/// Replaces the works a recording performs.
pub async fn set_recording_works(tx: &mut Tx, recording_id: &str, works: &[(String, Vec<String>)]) -> Result<()> {
    sqlx::query!("DELETE FROM recording_work WHERE recording_id = ?1", recording_id).execute(&mut **tx).await?;
    for (work_id, attrs) in works {
        let attrs = serde_json::to_string(attrs)?;
        sqlx::query!(
            "INSERT OR IGNORE INTO recording_work (recording_id, work_id, attributes) VALUES (?1, ?2, ?3)",
            recording_id,
            work_id,
            attrs
        )
        .execute(&mut **tx)
        .await?;
    }
    Ok(())
}

#[derive(Debug, Clone)]
pub struct WorkCredit {
    pub artist_id: String,
    pub role: String,
    pub role_raw: String,
    pub credited_as: Option<String>,
    pub attributes: Vec<String>,
}

pub async fn replace_work_credits(tx: &mut Tx, work_id: &str, source: &str, credits: &[WorkCredit]) -> Result<()> {
    sqlx::query!("DELETE FROM work_credit WHERE work_id = ?1 AND source = ?2", work_id, source)
        .execute(&mut **tx)
        .await?;
    for c in credits {
        let attrs = serde_json::to_string(&c.attributes)?;
        sqlx::query!(
            "INSERT OR IGNORE INTO work_credit (work_id, artist_id, role, role_raw, credited_as, attributes, source)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
            work_id,
            c.artist_id,
            c.role,
            c.role_raw,
            c.credited_as,
            attrs,
            source
        )
        .execute(&mut **tx)
        .await?;
    }
    Ok(())
}

// -----------------------------------------------------------------------------------------
// Release groups, releases, recordings
// -----------------------------------------------------------------------------------------

#[derive(Debug, Clone, Default)]
pub struct MbReleaseGroup {
    pub mbid: String,
    pub title: String,
    pub disambiguation: Option<String>,
    pub primary_type: Option<String>,
    pub secondary_types: Vec<String>,
    pub first_release_date: Option<String>,
    pub artist_credit_id: String,
}

/// The release group with this MBID; else `convert` (a tag release group used only by the
/// release being matched) becomes it; else a new row.
pub async fn upsert_mb_release_group(
    tx: &mut Tx,
    d: &MbReleaseGroup,
    convert: Option<&str>,
    now: i64,
) -> Result<String> {
    let existing = match sqlx::query_scalar!("SELECT id FROM release_group WHERE mbid = ?1", d.mbid)
        .fetch_optional(&mut **tx)
        .await?
    {
        Some(id) => Some(id),
        None => convert.map(str::to_string),
    };
    let secondary = serde_json::to_string(&d.secondary_types)?;
    let sort = sort_key(&d.title);
    let group_key = format!("mb:{}", d.mbid);
    let primary = d.primary_type.as_deref().map(str::to_lowercase);
    let disamb = d.disambiguation.clone().filter(|s| !s.is_empty());
    match existing {
        Some(id) => {
            // Free the group key if a stale tag group holds it.
            sqlx::query!(
                "UPDATE release_group SET group_key = group_key || ':' || id WHERE group_key = ?1 AND id <> ?2",
                group_key,
                id
            )
            .execute(&mut **tx)
            .await?;
            sqlx::query!(
                "UPDATE release_group SET mbid = ?2, group_key = ?3, title = ?4, sort_title = ?5, disambiguation = ?6,
                        primary_type = ?7, secondary_types = ?8, first_release_date = COALESCE(?9, first_release_date),
                        artist_credit_id = ?10, source = 'musicbrainz', updated_at = ?11
                 WHERE id = ?1",
                id,
                d.mbid,
                group_key,
                d.title,
                sort,
                disamb,
                primary,
                secondary,
                d.first_release_date,
                d.artist_credit_id,
                now
            )
            .execute(&mut **tx)
            .await?;
            Ok(id)
        }
        None => {
            let id = new_id();
            sqlx::query!("UPDATE release_group SET group_key = group_key || ':' || id WHERE group_key = ?1", group_key)
                .execute(&mut **tx)
                .await?;
            sqlx::query!(
                "INSERT INTO release_group (id, title, sort_title, disambiguation, primary_type, secondary_types,
                                           first_release_date, artist_credit_id, mbid, group_key, source, in_library,
                                           created_at, updated_at)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, 'musicbrainz', 0, ?11, ?11)",
                id,
                d.title,
                sort,
                disamb,
                primary,
                secondary,
                d.first_release_date,
                d.artist_credit_id,
                d.mbid,
                group_key,
                now
            )
            .execute(&mut **tx)
            .await?;
            Ok(id)
        }
    }
}

/// How many releases besides `release_id` belong to a release group.
pub async fn other_releases_in_group(tx: &mut Tx, release_group_id: &str, release_id: &str) -> Result<i64> {
    Ok(sqlx::query_scalar!(
        r#"SELECT COUNT(*) AS "n!: i64" FROM release WHERE release_group_id = ?1 AND id <> ?2"#,
        release_group_id,
        release_id
    )
    .fetch_one(&mut **tx)
    .await?)
}

pub async fn mark_release_group_fetched(tx: &mut Tx, id: &str, now: i64) -> Result<()> {
    sqlx::query!("UPDATE release_group SET fetched_at = ?2, enrich_priority = 0 WHERE id = ?1", id, now)
        .execute(&mut **tx)
        .await?;
    Ok(())
}

#[derive(Debug, Clone, Default)]
pub struct MbRelease {
    pub mbid: String,
    pub release_group_id: String,
    pub title: String,
    pub disambiguation: Option<String>,
    pub status: Option<String>,
    pub date: Option<String>,
    pub country: Option<String>,
    pub script: Option<String>,
    pub language: Option<String>,
    pub barcode: Option<String>,
    pub packaging: Option<String>,
    pub artist_credit_id: String,
    pub mb_quality: Option<String>,
    pub format: Option<String>,
}

#[derive(Debug, Clone)]
pub struct ReleaseRef {
    pub id: String,
    pub source: String,
    pub release_group_id: String,
}

pub async fn release_by_mbid(tx: &mut Tx, mbid: &str) -> Result<Option<ReleaseRef>> {
    Ok(sqlx::query_as!(ReleaseRef, "SELECT id, source, release_group_id FROM release WHERE mbid = ?1", mbid)
        .fetch_optional(&mut **tx)
        .await?)
}

pub async fn release_ref(tx: &mut Tx, id: &str) -> Result<Option<ReleaseRef>> {
    Ok(sqlx::query_as!(ReleaseRef, "SELECT id, source, release_group_id FROM release WHERE id = ?1", id)
        .fetch_optional(&mut **tx)
        .await?)
}

/// Local albums whose files play this release.
pub async fn local_albums_of_release(tx: &mut Tx, release_id: &str) -> Result<Vec<String>> {
    Ok(sqlx::query_scalar!("SELECT id FROM local_album WHERE release_id = ?1", release_id).fetch_all(&mut **tx).await?)
}

/// Writes a MusicBrainz release: the row with this MBID, else `convert` (the tag release of
/// the local album being matched), else a new row.
pub async fn upsert_mb_release(tx: &mut Tx, d: &MbRelease, convert: Option<&str>, now: i64) -> Result<String> {
    let existing = match release_by_mbid(tx, &d.mbid).await? {
        Some(r) => Some(r.id),
        None => convert.map(str::to_string),
    };
    let status = d.status.as_deref().map(str::to_lowercase);
    let disamb = d.disambiguation.clone().filter(|s| !s.is_empty());
    match existing {
        Some(id) => {
            sqlx::query!(
                "UPDATE release SET mbid = ?2, release_group_id = ?3, title = ?4, disambiguation = ?5, status = ?6,
                        date = ?7, country = ?8, script = ?9, language = ?10, barcode = ?11, packaging = ?12,
                        artist_credit_id = ?13, mb_quality = ?14, format = COALESCE(?15, format),
                        source = 'musicbrainz', fetched_at = ?16, updated_at = ?16
                 WHERE id = ?1",
                id,
                d.mbid,
                d.release_group_id,
                d.title,
                disamb,
                status,
                d.date,
                d.country,
                d.script,
                d.language,
                d.barcode,
                d.packaging,
                d.artist_credit_id,
                d.mb_quality,
                d.format,
                now
            )
            .execute(&mut **tx)
            .await?;
            Ok(id)
        }
        None => {
            let id = new_id();
            sqlx::query!(
                "INSERT INTO release (id, release_group_id, title, disambiguation, status, date, country, script, language,
                                     barcode, packaging, artist_credit_id, mbid, mb_quality, format, source, in_library,
                                     fetched_at, created_at, updated_at)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15, 'musicbrainz', 0, ?16, ?16, ?16)",
                id,
                d.release_group_id,
                d.title,
                disamb,
                status,
                d.date,
                d.country,
                d.script,
                d.language,
                d.barcode,
                d.packaging,
                d.artist_credit_id,
                d.mbid,
                d.mb_quality,
                d.format,
                now
            )
            .execute(&mut **tx)
            .await?;
            Ok(id)
        }
    }
}

/// A release of another edition known only from a browse (ED-004): summary fields only.
#[derive(Debug, Clone, Default)]
pub struct EditionStub {
    pub mbid: String,
    pub release_group_id: String,
    pub title: String,
    pub disambiguation: Option<String>,
    pub status: Option<String>,
    pub date: Option<String>,
    pub country: Option<String>,
    pub barcode: Option<String>,
    pub format: Option<String>,
    pub track_count: i64,
    pub artist_credit_id: String,
    pub labels: Vec<(Option<String>, Option<String>)>,
}

/// Inserts a not-in-library edition if no release has this MBID yet; returns its ID.
pub async fn ensure_edition_stub(tx: &mut Tx, e: &EditionStub, now: i64) -> Result<String> {
    if let Some(r) = release_by_mbid(tx, &e.mbid).await? {
        return Ok(r.id);
    }
    let id = new_id();
    let status = e.status.as_deref().map(str::to_lowercase);
    let disamb = e.disambiguation.clone().filter(|s| !s.is_empty());
    sqlx::query!(
        "INSERT INTO release (id, release_group_id, title, disambiguation, status, date, country, barcode, format,
                             track_count, artist_credit_id, mbid, source, in_library, created_at, updated_at)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, 'musicbrainz', 0, ?13, ?13)",
        id,
        e.release_group_id,
        e.title,
        disamb,
        status,
        e.date,
        e.country,
        e.barcode,
        e.format,
        e.track_count,
        e.artist_credit_id,
        e.mbid,
        now
    )
    .execute(&mut **tx)
    .await?;
    crate::library::set_release_labels(tx, &id, &e.labels).await?;
    Ok(id)
}

pub async fn set_release_discogs(
    tx: &mut Tx,
    release_id: &str,
    discogs_release_id: Option<i64>,
    extras: Option<&str>,
    now: i64,
) -> Result<()> {
    sqlx::query!(
        "UPDATE release SET discogs_release_id = ?2, discogs_extras = ?3, discogs_fetched_at = ?4 WHERE id = ?1",
        release_id,
        discogs_release_id,
        extras,
        now
    )
    .execute(&mut **tx)
    .await?;
    Ok(())
}

#[derive(Debug, Clone, Default)]
pub struct MbRecording {
    pub mbid: String,
    pub title: String,
    pub artist_credit_id: String,
    pub length_ms: Option<i64>,
    pub isrcs: Vec<String>,
    pub video: bool,
    pub disambiguation: Option<String>,
    pub first_release_date: Option<String>,
}

/// The recording with this MBID; else `convert` (the tag recording of the file aligned to
/// this track) becomes it; else a new row. Same recording across editions = same row (ED-005).
pub async fn upsert_mb_recording(tx: &mut Tx, r: &MbRecording, convert: Option<&str>, now: i64) -> Result<String> {
    let existing = match sqlx::query_scalar!("SELECT id FROM recording WHERE mbid = ?1", r.mbid)
        .fetch_optional(&mut **tx)
        .await?
    {
        Some(id) => Some(id),
        None => match convert {
            Some(c) => {
                sqlx::query_scalar!("SELECT id FROM recording WHERE id = ?1 AND (mbid IS NULL OR mbid = ?2)", c, r.mbid)
                    .fetch_optional(&mut **tx)
                    .await?
            }
            None => None,
        },
    };
    let isrcs = serde_json::to_string(&r.isrcs)?;
    let disamb = r.disambiguation.clone().filter(|s| !s.is_empty());
    match existing {
        Some(id) => {
            sqlx::query!(
                "UPDATE recording SET mbid = ?2, title = ?3, artist_credit_id = ?4, length_ms = COALESCE(?5, length_ms),
                        isrcs = ?6, video = ?7, disambiguation = ?8, first_release_date = ?9, source = 'musicbrainz',
                        updated_at = ?10
                 WHERE id = ?1",
                id,
                r.mbid,
                r.title,
                r.artist_credit_id,
                r.length_ms,
                isrcs,
                r.video,
                disamb,
                r.first_release_date,
                now
            )
            .execute(&mut **tx)
            .await?;
            Ok(id)
        }
        None => {
            let id = new_id();
            sqlx::query!(
                "INSERT INTO recording (id, title, artist_credit_id, length_ms, isrcs, mbid, video, disambiguation,
                                       first_release_date, source, created_at, updated_at)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, 'musicbrainz', ?10, ?10)",
                id,
                r.title,
                r.artist_credit_id,
                r.length_ms,
                isrcs,
                r.mbid,
                r.video,
                disamb,
                r.first_release_date,
                now
            )
            .execute(&mut **tx)
            .await?;
            Ok(id)
        }
    }
}

/// A track of a release with the files that play it.
#[derive(Debug, Clone)]
pub struct ReleaseTrack {
    pub id: String,
    pub medium_position: i64,
    pub position: i64,
    pub mbid: Option<String>,
    pub recording_id: Option<String>,
}

pub async fn release_track_ids(tx: &mut Tx, release_id: &str) -> Result<Vec<ReleaseTrack>> {
    Ok(sqlx::query_as!(
        ReleaseTrack,
        r#"SELECT t.id AS "id!", m.position AS medium_position, t.position, t.mbid, t.recording_id
           FROM track t JOIN medium m ON m.id = t.medium_id
           WHERE m.release_id = ?1 ORDER BY m.position, t.position"#,
        release_id
    )
    .fetch_all(&mut **tx)
    .await?)
}

/// Deletes tracks (and then media) of a release that are not in `keep`.
pub async fn delete_tracks_except(tx: &mut Tx, release_id: &str, keep: &[String]) -> Result<()> {
    let all = release_track_ids(tx, release_id).await?;
    for t in all.into_iter().filter(|t| !keep.contains(&t.id)) {
        sqlx::query!("DELETE FROM track WHERE id = ?1", t.id).execute(&mut **tx).await?;
    }
    sqlx::query!(
        "DELETE FROM medium WHERE release_id = ?1 AND NOT EXISTS (SELECT 1 FROM track t WHERE t.medium_id = medium.id)",
        release_id
    )
    .execute(&mut **tx)
    .await?;
    Ok(())
}

/// Removes a release that nothing plays any more (a tag release replaced by a match).
pub async fn delete_release(tx: &mut Tx, release_id: &str) -> Result<()> {
    sqlx::query!("UPDATE local_album SET release_id = NULL WHERE release_id = ?1", release_id)
        .execute(&mut **tx)
        .await?;
    sqlx::query!("DELETE FROM release WHERE id = ?1", release_id).execute(&mut **tx).await?;
    Ok(())
}

pub async fn link_file_with(
    tx: &mut Tx,
    audio_file_id: &str,
    track_id: &str,
    link_source: &str,
    confidence: f64,
) -> Result<()> {
    sqlx::query!(
        "INSERT INTO file_track_link (audio_file_id, track_id, link_source, confidence) VALUES (?1, ?2, ?3, ?4)
         ON CONFLICT (audio_file_id) DO UPDATE SET track_id = excluded.track_id, link_source = excluded.link_source,
             confidence = excluded.confidence",
        audio_file_id,
        track_id,
        link_source,
        confidence
    )
    .execute(&mut **tx)
    .await?;
    sqlx::query!("UPDATE audio_file SET match_flag = NULL WHERE id = ?1", audio_file_id).execute(&mut **tx).await?;
    Ok(())
}

/// MATCH-002: a file that aligns to no track of its album's release.
pub async fn flag_extra_file(tx: &mut Tx, audio_file_id: &str) -> Result<()> {
    sqlx::query!("DELETE FROM file_track_link WHERE audio_file_id = ?1", audio_file_id).execute(&mut **tx).await?;
    sqlx::query!("UPDATE audio_file SET match_flag = 'extra' WHERE id = ?1", audio_file_id).execute(&mut **tx).await?;
    Ok(())
}

// -----------------------------------------------------------------------------------------
// Descriptions, links, tags, listener data, remote images
// -----------------------------------------------------------------------------------------

#[derive(Debug, Clone)]
pub struct Description {
    pub language: String,
    pub text: String,
    pub source: String,
    pub source_url: Option<String>,
    pub license: Option<String>,
}

pub async fn set_description(tx: &mut Tx, entity_type: &str, entity_id: &str, d: &Description, now: i64) -> Result<()> {
    sqlx::query!(
        "INSERT INTO description (entity_type, entity_id, language, text, source, source_url, license, fetched_at)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)
         ON CONFLICT (entity_type, entity_id, language, source) DO UPDATE SET text = excluded.text,
             source_url = excluded.source_url, license = excluded.license, fetched_at = excluded.fetched_at",
        entity_type,
        entity_id,
        d.language,
        d.text,
        d.source,
        d.source_url,
        d.license,
        now
    )
    .execute(&mut **tx)
    .await?;
    Ok(())
}

/// Replaces the links of an entity from one source.
pub async fn replace_links(
    tx: &mut Tx,
    entity_type: &str,
    entity_id: &str,
    source: &str,
    links: &[(String, String)],
) -> Result<()> {
    sqlx::query!(
        "DELETE FROM external_link WHERE entity_type = ?1 AND entity_id = ?2 AND source = ?3",
        entity_type,
        entity_id,
        source
    )
    .execute(&mut **tx)
    .await?;
    for (kind, url) in links {
        sqlx::query!(
            "INSERT OR IGNORE INTO external_link (entity_type, entity_id, kind, url, source) VALUES (?1, ?2, ?3, ?4, ?5)",
            entity_type,
            entity_id,
            kind,
            url,
            source
        )
        .execute(&mut **tx)
        .await?;
    }
    Ok(())
}

/// Replaces weighted genres from one source (MusicBrainz genres carry vote counts).
pub async fn set_weighted_genres(
    tx: &mut Tx,
    entity_type: &str,
    entity_id: &str,
    source: &str,
    genres: &[(String, f64)],
) -> Result<()> {
    let names: Vec<String> = genres.iter().map(|(n, _)| n.clone()).collect();
    crate::library::set_genres(tx, entity_type, entity_id, source, &names).await?;
    for (name, w) in genres {
        let k = key(name);
        sqlx::query!(
            "UPDATE entity_genre SET weight = ?5 WHERE entity_type = ?1 AND entity_id = ?2 AND source = ?3
               AND genre_id = (SELECT id FROM genre WHERE name_key = ?4)",
            entity_type,
            entity_id,
            source,
            k,
            w
        )
        .execute(&mut **tx)
        .await?;
    }
    Ok(())
}

pub async fn set_tags(
    tx: &mut Tx,
    entity_type: &str,
    entity_id: &str,
    source: &str,
    tags: &[(String, f64)],
) -> Result<()> {
    sqlx::query!(
        "DELETE FROM entity_tag WHERE entity_type = ?1 AND entity_id = ?2 AND source = ?3",
        entity_type,
        entity_id,
        source
    )
    .execute(&mut **tx)
    .await?;
    for (name, w) in tags {
        sqlx::query!(
            "INSERT OR IGNORE INTO entity_tag (entity_type, entity_id, name, source, weight) VALUES (?1, ?2, ?3, ?4, ?5)",
            entity_type,
            entity_id,
            name,
            source,
            w
        )
        .execute(&mut **tx)
        .await?;
    }
    Ok(())
}

pub async fn set_listener_stat(
    tx: &mut Tx,
    entity_type: &str,
    entity_id: &str,
    source: &str,
    listeners: Option<i64>,
    plays: Option<i64>,
    now: i64,
) -> Result<()> {
    sqlx::query!(
        "INSERT INTO listener_stat (entity_type, entity_id, source, listeners, plays, fetched_at) VALUES (?1, ?2, ?3, ?4, ?5, ?6)
         ON CONFLICT (entity_type, entity_id, source) DO UPDATE SET listeners = excluded.listeners, plays = excluded.plays,
             fetched_at = excluded.fetched_at",
        entity_type,
        entity_id,
        source,
        listeners,
        plays,
        now
    )
    .execute(&mut **tx)
    .await?;
    Ok(())
}

/// A remote image (Cover Art Archive, Wikimedia Commons).
#[derive(Debug, Clone, Default)]
pub struct RemoteImage {
    pub kind: String,
    pub source: String,
    /// URL of the full image; also the cache key of its bytes.
    pub source_ref: String,
    pub source_url: Option<String>,
    pub attribution: Option<String>,
    pub license: Option<String>,
    pub comment: Option<String>,
    pub width: Option<i64>,
    pub height: Option<i64>,
}

/// Replaces an entity's images from one source, keeping the IDs of images that stay.
/// Returns the image IDs in order.
pub async fn replace_remote_images(
    tx: &mut Tx,
    entity_type: &str,
    entity_id: &str,
    source: &str,
    images: &[RemoteImage],
    now: i64,
) -> Result<Vec<String>> {
    let existing = sqlx::query!(
        "SELECT id, source_ref FROM image WHERE entity_type = ?1 AND entity_id = ?2 AND source = ?3",
        entity_type,
        entity_id,
        source
    )
    .fetch_all(&mut **tx)
    .await?;
    let mut ids = Vec::with_capacity(images.len());
    for (pos, img) in images.iter().enumerate() {
        let pos = pos as i64;
        match existing.iter().find(|e| e.source_ref == img.source_ref) {
            Some(e) => {
                sqlx::query!(
                    "UPDATE image SET kind = ?2, position = ?3, source_url = ?4, attribution = ?5, license = ?6, comment = ?7,
                            width = COALESCE(?8, width), height = COALESCE(?9, height), updated_at = ?10
                     WHERE id = ?1",
                    e.id,
                    img.kind,
                    pos,
                    img.source_url,
                    img.attribution,
                    img.license,
                    img.comment,
                    img.width,
                    img.height,
                    now
                )
                .execute(&mut **tx)
                .await?;
                ids.push(e.id.clone());
            }
            None => {
                let id = new_id();
                sqlx::query!(
                    "INSERT INTO image (id, entity_type, entity_id, kind, source, source_ref, source_url, attribution,
                                        license, comment, width, height, position, created_at, updated_at)
                     VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?14)",
                    id,
                    entity_type,
                    entity_id,
                    img.kind,
                    img.source,
                    img.source_ref,
                    img.source_url,
                    img.attribution,
                    img.license,
                    img.comment,
                    img.width,
                    img.height,
                    pos,
                    now
                )
                .execute(&mut **tx)
                .await?;
                ids.push(id);
            }
        }
    }
    for e in existing.iter().filter(|e| !images.iter().any(|i| i.source_ref == e.source_ref)) {
        sqlx::query!("DELETE FROM image WHERE id = ?1", e.id).execute(&mut **tx).await?;
    }
    Ok(ids)
}

/// The front cover to show for a release: a local image first (the user's own scan), then
/// the Cover Art Archive.
pub async fn best_front_cover(tx: &mut Tx, release_id: &str) -> Result<Option<String>> {
    Ok(sqlx::query_scalar!(
        "SELECT id FROM image WHERE entity_type = 'release' AND entity_id = ?1 AND kind = 'front'
         ORDER BY CASE source WHEN 'folder' THEN 0 WHEN 'embedded' THEN 1 ELSE 2 END, position LIMIT 1",
        release_id
    )
    .fetch_optional(&mut **tx)
    .await?)
}

/// Records where a field came from (ARCH-006).
pub async fn set_provenance(
    tx: &mut Tx,
    entity_type: &str,
    entity_id: &str,
    fields: &[&str],
    source: &str,
    source_id: Option<&str>,
    fetched_at: i64,
) -> Result<()> {
    for f in fields {
        sqlx::query!(
            "INSERT INTO provenance (entity_type, entity_id, field, source, source_id, fetched_at) VALUES (?1, ?2, ?3, ?4, ?5, ?6)
             ON CONFLICT (entity_type, entity_id, field, source) DO UPDATE SET source_id = excluded.source_id,
                 fetched_at = excluded.fetched_at",
            entity_type,
            entity_id,
            f,
            source,
            source_id,
            fetched_at
        )
        .execute(&mut **tx)
        .await?;
    }
    Ok(())
}

/// Artist IDs a release credits as its main artists (album and track artist credits).
pub async fn main_artists_of_release(tx: &mut Tx, release_id: &str) -> Result<Vec<String>> {
    Ok(sqlx::query_scalar!(
        r#"SELECT DISTINCT acn.artist_id AS "id!" FROM artist_credit_name acn
           WHERE acn.artist_credit_id IN (
               SELECT artist_credit_id FROM release WHERE id = ?1
               UNION SELECT t.artist_credit_id FROM track t JOIN medium m ON m.id = t.medium_id WHERE m.release_id = ?1)"#,
        release_id
    )
    .fetch_all(&mut **tx)
    .await?)
}

/// Where a release group's data came from ('tags', 'musicbrainz').
pub async fn release_group_source(tx: &mut Tx, id: &str) -> Result<Option<String>> {
    Ok(sqlx::query_scalar!("SELECT source FROM release_group WHERE id = ?1", id).fetch_optional(&mut **tx).await?)
}

/// How many media a release has (0 for an edition known only from a browse).
pub async fn media_count(tx: &mut Tx, release_id: &str) -> Result<i64> {
    Ok(sqlx::query_scalar!(r#"SELECT COUNT(*) AS "n!: i64" FROM medium WHERE release_id = ?1"#, release_id)
        .fetch_one(&mut **tx)
        .await?)
}

/// Moves the local (folder, embedded) images of one release to another, e.g. when a tag
/// release is replaced by a release another copy of the album already matched.
pub async fn move_local_images(tx: &mut Tx, from: &str, to: &str) -> Result<()> {
    sqlx::query!(
        "UPDATE OR IGNORE image SET entity_id = ?2
         WHERE entity_type = 'release' AND entity_id = ?1 AND source IN ('folder', 'embedded')",
        from,
        to
    )
    .execute(&mut **tx)
    .await?;
    Ok(())
}

/// Deletes a release group no release belongs to any more.
pub async fn delete_release_group_if_empty(tx: &mut Tx, id: &str) -> Result<bool> {
    let res = sqlx::query!(
        "DELETE FROM release_group WHERE id = ?1 AND NOT EXISTS (SELECT 1 FROM release r WHERE r.release_group_id = ?1)",
        id
    )
    .execute(&mut **tx)
    .await?;
    Ok(res.rows_affected() > 0)
}

/// Quality facts of the files that play a release.
#[derive(Debug, Clone)]
pub struct FileQualityRow {
    pub is_lossless: bool,
    pub is_dsd: bool,
    pub dsd_rate: Option<i64>,
    pub sample_rate: Option<i64>,
    pub bit_depth: Option<i64>,
}

pub async fn release_file_qualities(tx: &mut Tx, release_id: &str) -> Result<Vec<FileQualityRow>> {
    Ok(sqlx::query_as!(
        FileQualityRow,
        r#"SELECT f.is_lossless AS "is_lossless: bool", f.is_dsd AS "is_dsd: bool", f.dsd_rate, f.sample_rate, f.bit_depth
           FROM audio_file f
           JOIN file_track_link l ON l.audio_file_id = f.id
           JOIN track t ON t.id = l.track_id
           JOIN medium m ON m.id = t.medium_id
           WHERE m.release_id = ?1 AND f.deleted_at IS NULL"#,
        release_id
    )
    .fetch_all(&mut **tx)
    .await?)
}

// -----------------------------------------------------------------------------------------
// Enrichment queue (SRC-002, SRC-003)
// -----------------------------------------------------------------------------------------

/// The next entity whose own details (links, description, members, editions) are wanted.
#[derive(Debug, Clone)]
pub struct EnrichTask {
    /// "release_group", "artist", "label" or "place".
    pub entity_type: String,
    pub id: String,
    pub mbid: String,
    pub name: String,
    /// Albums in the library with this artist as main artist (0 for other kinds).
    pub album_count: i64,
}

pub async fn next_enrich(db: &Db) -> Result<Option<EnrichTask>> {
    Ok(sqlx::query_as!(
        EnrichTask,
        r#"SELECT entity_type AS "entity_type!: String", id AS "id!: String", mbid AS "mbid!: String",
                  name AS "name!: String", album_count AS "album_count!: i64"
           FROM (
             SELECT 'release_group' AS entity_type, id, mbid, title AS name, 0 AS album_count, enrich_priority AS p, 0 AS k
               FROM release_group WHERE mbid IS NOT NULL AND fetched_at IS NULL AND in_library = 1
             UNION ALL
             SELECT 'artist', id, mbid, name, album_count, enrich_priority, 1
               FROM artist WHERE mbid IS NOT NULL AND fetched_at IS NULL AND in_library = 1
             UNION ALL
             SELECT 'label', id, mbid, name, 0, 0, 2
               FROM label WHERE mbid IS NOT NULL AND fetched_at IS NULL
                AND (EXISTS (SELECT 1 FROM release_label rl JOIN release r ON r.id = rl.release_id
                             WHERE rl.label_id = label.id AND r.in_library = 1)
                     OR EXISTS (SELECT 1 FROM credit c WHERE c.label_id = label.id))
             UNION ALL
             SELECT 'place', id, mbid, name, 0, 0, 3
               FROM place WHERE mbid IS NOT NULL AND fetched_at IS NULL
                AND EXISTS (SELECT 1 FROM credit c WHERE c.place_id = place.id)
           )
           ORDER BY p DESC, k, id
           LIMIT 1"#
    )
    .fetch_optional(&db.pool)
    .await?)
}

/// How many entities still wait for enrichment.
pub async fn enrich_pending(db: &Db) -> Result<i64> {
    Ok(sqlx::query_scalar!(
        r#"SELECT (SELECT COUNT(*) FROM release_group WHERE mbid IS NOT NULL AND fetched_at IS NULL AND in_library = 1)
                + (SELECT COUNT(*) FROM artist WHERE mbid IS NOT NULL AND fetched_at IS NULL AND in_library = 1)
           AS "n!: i64""#
    )
    .fetch_one(&db.pool)
    .await?)
}

/// SRC-003: an artist or album the user opens is enriched next. Returns whether it was
/// still waiting.
pub async fn prioritise_entity(db: &Db, entity_type: &str, id: &str, priority: i64) -> Result<bool> {
    let res = match entity_type {
        "artist" => {
            sqlx::query!("UPDATE artist SET enrich_priority = ?2 WHERE id = ?1 AND fetched_at IS NULL", id, priority)
                .execute(&db.pool)
                .await?
        }
        "release_group" => {
            sqlx::query!(
                "UPDATE release_group SET enrich_priority = ?2 WHERE id = ?1 AND fetched_at IS NULL",
                id,
                priority
            )
            .execute(&db.pool)
            .await?
        }
        _ => return Ok(false),
    };
    Ok(res.rows_affected() > 0)
}

/// Forced refresh: everything is fetched again (the HTTP cache decides what is re-downloaded).
pub async fn reset_enrichment(db: &Db) -> Result<()> {
    sqlx::query!("UPDATE artist SET fetched_at = NULL WHERE mbid IS NOT NULL").execute(&db.pool).await?;
    sqlx::query!("UPDATE release_group SET fetched_at = NULL WHERE mbid IS NOT NULL").execute(&db.pool).await?;
    sqlx::query!("UPDATE label SET fetched_at = NULL WHERE mbid IS NOT NULL").execute(&db.pool).await?;
    sqlx::query!("UPDATE place SET fetched_at = NULL WHERE mbid IS NOT NULL").execute(&db.pool).await?;
    Ok(())
}

pub async fn release_group_id_by_mbid(tx: &mut Tx, mbid: &str) -> Result<Option<String>> {
    Ok(sqlx::query_scalar!("SELECT id FROM release_group WHERE mbid = ?1", mbid).fetch_optional(&mut **tx).await?)
}

pub async fn release_discogs_id(tx: &mut Tx, release_id: &str) -> Result<Option<i64>> {
    Ok(sqlx::query_scalar!("SELECT discogs_release_id FROM release WHERE id = ?1", release_id)
        .fetch_optional(&mut **tx)
        .await?
        .flatten())
}

pub async fn artist_name(tx: &mut Tx, id: &str) -> Result<Option<String>> {
    Ok(sqlx::query_scalar!("SELECT name FROM artist WHERE id = ?1", id).fetch_optional(&mut **tx).await?)
}

pub async fn release_mbid(tx: &mut Tx, id: &str) -> Result<Option<String>> {
    Ok(sqlx::query_scalar!("SELECT mbid FROM release WHERE id = ?1", id).fetch_optional(&mut **tx).await?.flatten())
}

/// Track ID → track MBID for the tracks of a release that have one.
pub async fn release_track_mbids(tx: &mut Tx, release_id: &str) -> Result<std::collections::HashMap<String, String>> {
    Ok(release_track_ids(tx, release_id).await?.into_iter().filter_map(|t| Some((t.id, t.mbid?))).collect())
}
