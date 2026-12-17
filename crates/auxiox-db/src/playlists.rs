//! Playlists (§4.3, AUTH-007): owned by one user, private or shared with every user of the
//! server, read-only or editable.
//!
//! An entry points at a file, the stable reference (ID-002), with its track as a hint and a
//! snapshot of what it showed. The `playlist_entry` view (migration 0005) decides what an
//! entry plays now: its own file, else the best live copy of its track, else nothing, and
//! then the entry stays in place, greyed (DM-002).
//!
//! Positions are 0-based and dense, and unique per playlist. SQLite checks a unique index row
//! by row during an `UPDATE`, so moves go through negative positions (`-1 - position`), which
//! never collide with each other or with the entries that stay.

use std::collections::{HashMap, HashSet};

use auxiox_core::normalize::fold;

use crate::browse::FileTech;
use crate::search::{self, Hit};
use crate::{Db, Result, Tx};

/// The most entries a playlist holds.
pub const MAX_ITEMS: i64 = 10_000;

/// What a user may do with a playlist (AUTH-007). Admins get nothing extra.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Access {
    /// Another user's private playlist: for this user it does not exist.
    None,
    /// Shared read-only: play it, copy it.
    Read,
    /// Shared editable: also add, remove and reorder entries.
    Edit,
    /// Everything, including renaming, sharing and deleting.
    Owner,
}

impl Access {
    pub fn of(owner_id: &str, sharing: &str, user_id: &str) -> Access {
        if owner_id == user_id {
            return Access::Owner;
        }
        match sharing {
            "edit" => Access::Edit,
            "read" => Access::Read,
            _ => Access::None,
        }
    }

    /// May add, remove and reorder entries.
    pub fn can_edit_items(self) -> bool {
        self >= Access::Edit
    }
}

// -----------------------------------------------------------------------------------------
// Reading
// -----------------------------------------------------------------------------------------

#[derive(Debug, Clone)]
pub struct PlaylistRow {
    pub id: String,
    pub owner_id: String,
    pub owner_name: String,
    pub name: String,
    pub description: Option<String>,
    /// `private`, `read` or `edit`.
    pub sharing: String,
    pub created_at: i64,
    pub updated_at: i64,
}

pub async fn get(db: &Db, id: &str) -> Result<Option<PlaylistRow>> {
    Ok(sqlx::query_as!(
        PlaylistRow,
        r#"SELECT p.id, p.owner_id, u.display_name AS owner_name, p.name, p.description, p.sharing, p.created_at,
                  p.updated_at
           FROM playlist p JOIN user u ON u.id = p.owner_id WHERE p.id = ?1"#,
        id
    )
    .fetch_optional(&db.pool)
    .await?)
}

/// The playlists a user sees: their own, most recently changed first, then the ones other
/// users share, also most recently changed first.
pub async fn visible(db: &Db, user_id: &str) -> Result<Vec<PlaylistRow>> {
    Ok(sqlx::query_as!(
        PlaylistRow,
        r#"SELECT p.id, p.owner_id, u.display_name AS owner_name, p.name, p.description, p.sharing, p.created_at,
                  p.updated_at
           FROM playlist p JOIN user u ON u.id = p.owner_id
           WHERE p.owner_id = ?1 OR p.sharing <> 'private'
           ORDER BY p.owner_id = ?1 DESC, p.updated_at DESC, p.id"#,
        user_id
    )
    .fetch_all(&db.pool)
    .await?)
}

/// Of the playlists a user sees, the ones that hold any of these tracks and how many of
/// them each holds: by the track an entry plays now or the one it was added with, so the
/// "Add to playlist" picker can mark where they are already.
pub async fn holding(db: &Db, user_id: &str, track_ids: &[String]) -> Result<Vec<(String, i64)>> {
    let ids = serde_json::to_string(track_ids)?;
    let rows = sqlx::query!(
        r#"SELECT i.playlist_id AS "playlist_id!", COUNT(DISTINCT t.value) AS "n!: i64"
           FROM playlist p
           JOIN playlist_item i ON i.playlist_id = p.id
           LEFT JOIN audio_file f ON f.id = i.audio_file_id AND f.deleted_at IS NULL
           LEFT JOIN file_track_link l ON l.audio_file_id = f.id
           JOIN json_each(?2) t ON t.value = i.track_id OR t.value = l.track_id
           WHERE p.owner_id = ?1 OR p.sharing <> 'private'
           GROUP BY i.playlist_id"#,
        user_id,
        ids
    )
    .fetch_all(&db.pool)
    .await?;
    Ok(rows.into_iter().map(|r| (r.playlist_id, r.n)).collect())
}

/// Totals of a playlist as it plays now.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct PlaylistStats {
    /// Every entry, playable or not.
    pub track_count: i64,
    /// Entries that nothing on disk plays now (shown greyed).
    pub missing_count: i64,
    /// Total length of the playable entries.
    pub duration_ms: i64,
    /// Up to four distinct album covers, in entry order (a 2×2 mosaic).
    pub cover_image_ids: Vec<String>,
}

/// How many covers a playlist's mosaic shows.
const MOSAIC: usize = 4;

impl PlaylistStats {
    /// The totals of entries already read with [`entries`] (the same numbers as [`stats`]).
    pub fn of_entries(entries: &[EntryRow]) -> PlaylistStats {
        let mut s = PlaylistStats { track_count: entries.len() as i64, ..Default::default() };
        for e in entries {
            let Some(p) = &e.play else {
                s.missing_count += 1;
                continue;
            };
            s.duration_ms += p.length_ms.unwrap_or(p.file.duration_ms);
            if let Some(c) = &p.cover_image_id
                && s.cover_image_ids.len() < MOSAIC
                && !s.cover_image_ids.contains(c)
            {
                s.cover_image_ids.push(c.clone());
            }
        }
        s
    }
}

/// Totals of several playlists in two queries. Playlists without entries are absent.
pub async fn stats(db: &Db, ids: &[String]) -> Result<HashMap<String, PlaylistStats>> {
    let ids = serde_json::to_string(ids)?;
    let mut out: HashMap<String, PlaylistStats> = HashMap::new();
    for r in sqlx::query!(
        r#"SELECT playlist_id AS "playlist_id!", COUNT(*) AS "n!: i64" FROM playlist_item
           WHERE playlist_id IN (SELECT value FROM json_each(?1)) GROUP BY playlist_id"#,
        ids
    )
    .fetch_all(&db.pool)
    .await?
    {
        out.insert(r.playlist_id, PlaylistStats { track_count: r.n, missing_count: r.n, ..Default::default() });
    }
    // One row per playlist and album cover, with the first position it appears at.
    let groups = sqlx::query!(
        r#"SELECT e.playlist_id AS "playlist_id!", r.cover_image_id AS "cover_image_id?", COUNT(*) AS "n!: i64",
                  SUM(COALESCE(t.length_ms, f.duration_ms)) AS "duration_ms!: i64", MIN(e.position) AS "first!: i64"
           FROM playlist_entry e
           JOIN audio_file f ON f.id = e.play_file_id
           JOIN file_track_link l ON l.audio_file_id = f.id
           JOIN track t ON t.id = l.track_id
           JOIN medium m ON m.id = t.medium_id
           JOIN release r ON r.id = m.release_id
           WHERE e.playlist_id IN (SELECT value FROM json_each(?1))
           GROUP BY e.playlist_id, r.cover_image_id
           ORDER BY e.playlist_id, MIN(e.position)"#,
        ids
    )
    .fetch_all(&db.pool)
    .await?;
    for g in groups {
        let Some(s) = out.get_mut(&g.playlist_id) else { continue };
        s.missing_count -= g.n;
        s.duration_ms += g.duration_ms;
        if let Some(c) = g.cover_image_id
            && s.cover_image_ids.len() < MOSAIC
        {
            s.cover_image_ids.push(c);
        }
    }
    Ok(out)
}

/// One entry of a playlist, in order.
#[derive(Debug, Clone)]
pub struct EntryRow {
    pub id: String,
    pub position: i64,
    pub added_at: i64,
    /// Display name of the user who added it (gone when that user was deleted).
    pub added_by_name: Option<String>,
    /// What the entry showed when it was added.
    pub snapshot_title: String,
    pub snapshot_artist_credit: Option<String>,
    pub snapshot_length_ms: Option<i64>,
    /// What plays the entry now; `None` when nothing does (missing, DM-002).
    pub play: Option<EntryPlay>,
}

/// The track and file that play an entry now.
#[derive(Debug, Clone)]
pub struct EntryPlay {
    pub track_id: String,
    pub title: String,
    pub artist_credit: Option<String>,
    /// The first artist in the track's credit.
    pub artist_id: Option<String>,
    /// The track's length, else the file's duration.
    pub length_ms: Option<i64>,
    pub track_length_ms: Option<i64>,
    pub disc: i64,
    pub position: i64,
    pub release_id: String,
    pub release_title: String,
    pub release_group_id: String,
    pub cover_image_id: Option<String>,
    /// The file, with the tempo and key of the recording (SCAN-009: from any copy).
    pub file: FileTech,
}

pub async fn entries(db: &Db, playlist_id: &str) -> Result<Vec<EntryRow>> {
    let rows = sqlx::query!(
        r#"SELECT e.id AS "id!", e.position AS "position!: i64", e.added_at AS "added_at!: i64",
                  u.display_name AS "added_by_name?", e.title AS "snapshot_title!",
                  e.artist_credit AS "snapshot_artist_credit?", e.length_ms AS "snapshot_length_ms?: i64",
                  t.id AS "track_id?", t.title AS "track_title?", ac.name AS "artist_credit?",
                  (SELECT acn.artist_id FROM artist_credit_name acn WHERE acn.artist_credit_id = t.artist_credit_id ORDER BY acn.position LIMIT 1) AS "artist_id?",
                  t.length_ms AS "track_length_ms?: i64", m.position AS "disc?: i64", t.position AS "track_position?: i64",
                  r.id AS "release_id?", r.title AS "release_title?", r.release_group_id AS "release_group_id?",
                  r.cover_image_id AS "cover_image_id?",
                  f.id AS "file_id?", f.container AS "container?", f.codec AS "codec?", f.sample_rate AS "sample_rate?: i64",
                  f.bit_depth AS "bit_depth?: i64", f.channels AS "channels?: i64", f.bitrate AS "bitrate?: i64",
                  f.is_lossless AS "is_lossless?: bool", f.is_dsd AS "is_dsd?: bool", f.dsd_rate AS "dsd_rate?: i64",
                  f.duration_ms AS "duration_ms?: i64", f.size AS "size?: i64",
                  COALESCE(f.bpm, (SELECT max(x.bpm) FROM file_track_link b JOIN audio_file x ON x.id = b.audio_file_id
                                   WHERE b.track_id = t.id AND x.deleted_at IS NULL)) AS "bpm?: f64",
                  COALESCE(f.tag_bpm, (SELECT max(x.tag_bpm) FROM file_track_link b JOIN audio_file x ON x.id = b.audio_file_id
                                       WHERE b.track_id = t.id AND x.deleted_at IS NULL)) AS "tag_bpm?: f64",
                  COALESCE(f.musical_key, (SELECT max(x.musical_key) FROM file_track_link b
                                           JOIN audio_file x ON x.id = b.audio_file_id
                                           WHERE b.track_id = t.id AND x.deleted_at IS NULL)) AS "musical_key?: i64",
                  COALESCE(f.tag_key, (SELECT max(x.tag_key) FROM file_track_link b JOIN audio_file x ON x.id = b.audio_file_id
                                       WHERE b.track_id = t.id AND x.deleted_at IS NULL)) AS "tag_key?: i64"
           FROM playlist_entry e
           LEFT JOIN user u ON u.id = e.added_by
           LEFT JOIN audio_file f ON f.id = e.play_file_id
           LEFT JOIN file_track_link l ON l.audio_file_id = f.id
           LEFT JOIN track t ON t.id = l.track_id
           LEFT JOIN medium m ON m.id = t.medium_id
           LEFT JOIN release r ON r.id = m.release_id
           LEFT JOIN artist_credit ac ON ac.id = t.artist_credit_id
           WHERE e.playlist_id = ?1
           ORDER BY e.position"#,
        playlist_id
    )
    .fetch_all(&db.pool)
    .await?;
    Ok(rows
        .into_iter()
        .map(|r| {
            let play = match (r.file_id, r.track_id, r.release_id, r.release_group_id) {
                (Some(file_id), Some(track_id), Some(release_id), Some(release_group_id)) => Some(EntryPlay {
                    track_id,
                    title: r.track_title.unwrap_or_default(),
                    artist_credit: r.artist_credit,
                    artist_id: r.artist_id,
                    length_ms: r.track_length_ms.or(r.duration_ms),
                    track_length_ms: r.track_length_ms,
                    disc: r.disc.unwrap_or(1),
                    position: r.track_position.unwrap_or(0),
                    release_id,
                    release_title: r.release_title.unwrap_or_default(),
                    release_group_id,
                    cover_image_id: r.cover_image_id,
                    file: FileTech {
                        id: file_id,
                        container: r.container.unwrap_or_default(),
                        codec: r.codec,
                        sample_rate: r.sample_rate,
                        bit_depth: r.bit_depth,
                        channels: r.channels,
                        bitrate: r.bitrate,
                        is_lossless: r.is_lossless.unwrap_or(false),
                        is_dsd: r.is_dsd.unwrap_or(false),
                        dsd_rate: r.dsd_rate,
                        duration_ms: r.duration_ms.unwrap_or(0),
                        size: r.size.unwrap_or(0),
                        bpm: r.bpm,
                        tag_bpm: r.tag_bpm,
                        musical_key: r.musical_key,
                        tag_key: r.tag_key,
                    },
                }),
                _ => None,
            };
            EntryRow {
                id: r.id,
                position: r.position,
                added_at: r.added_at,
                added_by_name: r.added_by_name,
                snapshot_title: r.snapshot_title,
                snapshot_artist_credit: r.snapshot_artist_credit,
                snapshot_length_ms: r.snapshot_length_ms,
                play,
            }
        })
        .collect())
}

/// A track about to be added: what its entry snapshots, and the file it plays by default.
#[derive(Debug, Clone)]
pub struct TrackRef {
    pub id: String,
    pub title: String,
    pub artist_credit: Option<String>,
    pub length_ms: Option<i64>,
    /// The best live copy, chosen as the track list chooses; `None` when the track has no file.
    pub best_file_id: Option<String>,
    pub best_file_duration_ms: Option<i64>,
}

/// The tracks among `ids` that exist.
pub async fn track_refs(db: &Db, ids: &[&str]) -> Result<Vec<TrackRef>> {
    let ids = serde_json::to_string(ids)?;
    let rows = sqlx::query!(
        r#"SELECT t.id AS "id!", t.title AS "title!", ac.name AS "artist_credit?", t.length_ms AS "length_ms?: i64",
                  f.id AS "file_id?", f.duration_ms AS "duration_ms?: i64"
           FROM track t
           LEFT JOIN artist_credit ac ON ac.id = t.artist_credit_id
           LEFT JOIN audio_file f ON f.id = (
               SELECT l.audio_file_id FROM file_track_link l JOIN audio_file x ON x.id = l.audio_file_id
               WHERE l.track_id = t.id AND x.deleted_at IS NULL
               ORDER BY x.is_lossless DESC, x.sample_rate DESC, x.id LIMIT 1)
           WHERE t.id IN (SELECT value FROM json_each(?1))"#,
        ids
    )
    .fetch_all(&db.pool)
    .await?;
    Ok(rows
        .into_iter()
        .map(|r| TrackRef {
            id: r.id,
            title: r.title,
            artist_credit: r.artist_credit,
            length_ms: r.length_ms,
            best_file_id: r.file_id,
            best_file_duration_ms: r.duration_ms,
        })
        .collect())
}

/// A live file named by a client, with the track it plays (if any).
#[derive(Debug, Clone)]
pub struct FileRef {
    pub id: String,
    pub track_id: Option<String>,
    pub duration_ms: i64,
}

/// The live files among `ids`.
pub async fn file_refs(db: &Db, ids: &[&str]) -> Result<Vec<FileRef>> {
    let ids = serde_json::to_string(ids)?;
    Ok(sqlx::query_as!(
        FileRef,
        r#"SELECT f.id AS "id!", l.track_id AS "track_id?", f.duration_ms AS "duration_ms!: i64"
           FROM audio_file f LEFT JOIN file_track_link l ON l.audio_file_id = f.id
           WHERE f.id IN (SELECT value FROM json_each(?1)) AND f.deleted_at IS NULL"#,
        ids
    )
    .fetch_all(&db.pool)
    .await?)
}

// -----------------------------------------------------------------------------------------
// Search (SRCH-001)
// -----------------------------------------------------------------------------------------

/// Playlists matching a search, as hits of type `playlist`: the caller's own and the ones
/// shared with them, never another user's private ones.
///
/// They are read per request rather than kept in `search_doc`: that index is shared by
/// every user and rebuilt after scans and matching, while playlists change with every edit
/// and who may see one depends on who asks. A household server has a few hundred
/// playlists at most, so folding and scoring the visible ones is cheap. Field filters
/// (`artist:`, `year:`, …) describe music, not playlists, so they return none.
pub async fn search(db: &Db, user_id: &str, q: &search::Query, limit: usize) -> Result<Vec<Hit>> {
    if q.text.is_empty() || q.has_filters() {
        return Ok(Vec::new());
    }
    let mut hits: Vec<(Hit, bool)> = Vec::new();
    for p in visible(db, user_id).await? {
        let mut text = fold(&p.name);
        if let Some(d) = p.description.as_deref() {
            text.push(' ');
            text.push_str(&fold(d));
        }
        let text = search::searchable(&text);
        let score = search::text_score(&q.text, &text, &p.name);
        if score > 0.0 {
            let own = p.owner_id == user_id;
            let matched = search::matched(&q.text, &text, &p.name);
            let hit = Hit {
                entity_type: "playlist".into(),
                entity_id: p.id,
                subtitle: (!own).then_some(p.owner_name),
                name: p.name,
                image_id: None,
                score,
                matched,
            };
            hits.push((hit, own));
        }
    }
    // Own playlists first among equals.
    hits.sort_by(|(a, a_own), (b, b_own)| {
        b.score.total_cmp(&a.score).then(b_own.cmp(a_own)).then_with(|| a.name.cmp(&b.name))
    });
    let mut hits: Vec<Hit> = hits.into_iter().take(limit).map(|(h, _)| h).collect();
    let ids: Vec<String> = hits.iter().map(|h| h.entity_id.clone()).collect();
    let stats = stats(db, &ids).await?;
    for h in &mut hits {
        let s = stats.get(&h.entity_id).cloned().unwrap_or_default();
        let count = match s.track_count {
            1 => "1 track".to_string(),
            n => format!("{n} tracks"),
        };
        h.subtitle = Some(match h.subtitle.take() {
            Some(owner) => format!("{owner} · {count}"),
            None => count,
        });
        h.image_id = s.cover_image_ids.into_iter().next();
    }
    Ok(hits)
}

// -----------------------------------------------------------------------------------------
// Writing
// -----------------------------------------------------------------------------------------

pub struct NewPlaylist<'a> {
    pub id: &'a str,
    pub owner_id: &'a str,
    /// Trimmed, 1–200 characters.
    pub name: &'a str,
    pub description: Option<&'a str>,
    pub sharing: &'a str,
    pub now: i64,
}

/// An entry to add, already checked against the library.
#[derive(Debug, Clone)]
pub struct NewItem {
    pub id: String,
    pub audio_file_id: Option<String>,
    pub track_id: Option<String>,
    pub title: String,
    pub artist_credit: Option<String>,
    pub length_ms: Option<i64>,
}

/// Creates a playlist with its first entries ("save these tracks as a playlist"). The
/// caller keeps `items` within [`MAX_ITEMS`].
pub async fn create(db: &Db, p: &NewPlaylist<'_>, items: &[NewItem]) -> Result<()> {
    let mut tx = db.begin().await?;
    sqlx::query!(
        "INSERT INTO playlist (id, owner_id, name, description, sharing, created_at, updated_at)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?6)",
        p.id,
        p.owner_id,
        p.name,
        p.description,
        p.sharing,
        p.now
    )
    .execute(&mut *tx)
    .await?;
    for (i, item) in items.iter().enumerate() {
        insert_item(&mut tx, p.id, i as i64, item, p.owner_id, p.now).await?;
    }
    tx.commit().await?;
    Ok(())
}

async fn insert_item(
    tx: &mut Tx,
    playlist_id: &str,
    position: i64,
    item: &NewItem,
    added_by: &str,
    now: i64,
) -> Result<()> {
    sqlx::query!(
        "INSERT INTO playlist_item (id, playlist_id, position, audio_file_id, track_id, title, artist_credit, length_ms,
                                    added_by, added_at)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10)",
        item.id,
        playlist_id,
        position,
        item.audio_file_id,
        item.track_id,
        item.title,
        item.artist_credit,
        item.length_ms,
        added_by,
        now
    )
    .execute(&mut **tx)
    .await?;
    Ok(())
}

/// Starts a write to a playlist: bumps `updated_at` first, so the transaction holds the
/// write lock before it reads anything. False if the playlist does not exist.
async fn touch(tx: &mut Tx, playlist_id: &str, now: i64) -> Result<bool> {
    let res = sqlx::query!("UPDATE playlist SET updated_at = max(updated_at + 1, ?2) WHERE id = ?1", playlist_id, now)
        .execute(&mut **tx)
        .await?;
    Ok(res.rows_affected() == 1)
}

/// Changes name, description and sharing; `None` keeps a field, `Some(None)` clears the
/// description. False if the playlist does not exist.
pub async fn update(
    db: &Db,
    id: &str,
    name: Option<&str>,
    description: Option<Option<&str>>,
    sharing: Option<&str>,
    now: i64,
) -> Result<bool> {
    let set_description = description.is_some();
    let description = description.flatten();
    let res = sqlx::query!(
        "UPDATE playlist SET
            name = COALESCE(?2, name),
            description = CASE WHEN ?3 THEN ?4 ELSE description END,
            sharing = COALESCE(?5, sharing),
            updated_at = max(updated_at + 1, ?6)
         WHERE id = ?1",
        id,
        name,
        set_description,
        description,
        sharing,
        now
    )
    .execute(&db.pool)
    .await?;
    Ok(res.rows_affected() == 1)
}

/// Deletes a playlist and its entries.
pub async fn delete(db: &Db, id: &str) -> Result<bool> {
    let res = sqlx::query!("DELETE FROM playlist WHERE id = ?1", id).execute(&db.pool).await?;
    Ok(res.rows_affected() == 1)
}

/// What adding entries did.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AddOutcome {
    Added {
        added: usize,
        /// Entries left out because their track is already in the playlist (when asked to).
        skipped_duplicates: usize,
        /// Entries whose client-chosen ID is already in this playlist: a retried request
        /// (OFF-004), added the first time.
        already_present: usize,
    },
    /// The playlist would pass [`MAX_ITEMS`]; nothing was added.
    Full {
        count: i64,
        adding: usize,
    },
    NotFound,
}

/// Adds entries at `at` (0-based; `None` or past the end appends), moving the entries from
/// there on down. With `skip_duplicates`, an entry whose track the playlist already has
/// (or that comes earlier in `items`) is left out.
pub async fn add_items(
    db: &Db,
    playlist_id: &str,
    items: &[NewItem],
    at: Option<i64>,
    skip_duplicates: bool,
    added_by: &str,
    now: i64,
) -> Result<AddOutcome> {
    let mut tx = db.begin().await?;
    if !touch(&mut tx, playlist_id, now).await? {
        return Ok(AddOutcome::NotFound);
    }
    let ids = serde_json::to_string(&items.iter().map(|i| i.id.as_str()).collect::<Vec<_>>())?;
    let present: HashSet<String> = sqlx::query_scalar!(
        r#"SELECT id AS "id!" FROM playlist_item WHERE playlist_id = ?1 AND id IN (SELECT value FROM json_each(?2))"#,
        playlist_id,
        ids
    )
    .fetch_all(&mut *tx)
    .await?
    .into_iter()
    .collect();
    let mut tracks: HashSet<String> = HashSet::new();
    if skip_duplicates {
        // The track an entry has now (its file's) and the one it was added with.
        for r in sqlx::query!(
            r#"SELECT i.track_id AS "hint?", l.track_id AS "current?"
               FROM playlist_item i
               LEFT JOIN audio_file f ON f.id = i.audio_file_id AND f.deleted_at IS NULL
               LEFT JOIN file_track_link l ON l.audio_file_id = f.id
               WHERE i.playlist_id = ?1"#,
            playlist_id
        )
        .fetch_all(&mut *tx)
        .await?
        {
            tracks.extend(r.hint);
            tracks.extend(r.current);
        }
    }
    let (mut skipped_duplicates, mut already_present) = (0, 0);
    let mut new: Vec<&NewItem> = Vec::with_capacity(items.len());
    for item in items {
        if present.contains(&item.id) {
            already_present += 1;
        } else if skip_duplicates && item.track_id.as_ref().is_some_and(|t| !tracks.insert(t.clone())) {
            skipped_duplicates += 1;
        } else {
            new.push(item);
        }
    }
    let count =
        sqlx::query_scalar!(r#"SELECT COUNT(*) AS "n!: i64" FROM playlist_item WHERE playlist_id = ?1"#, playlist_id)
            .fetch_one(&mut *tx)
            .await?;
    let n = new.len() as i64;
    if count + n > MAX_ITEMS {
        return Ok(AddOutcome::Full { count, adding: new.len() });
    }
    let at = at.unwrap_or(count).clamp(0, count);
    if at < count && n > 0 {
        sqlx::query!(
            "UPDATE playlist_item SET position = -1 - (position + ?3) WHERE playlist_id = ?1 AND position >= ?2",
            playlist_id,
            at,
            n
        )
        .execute(&mut *tx)
        .await?;
        sqlx::query!(
            "UPDATE playlist_item SET position = -1 - position WHERE playlist_id = ?1 AND position < 0",
            playlist_id
        )
        .execute(&mut *tx)
        .await?;
    }
    for (i, item) in new.iter().enumerate() {
        insert_item(&mut tx, playlist_id, at + i as i64, item, added_by, now).await?;
    }
    tx.commit().await?;
    Ok(AddOutcome::Added { added: new.len(), skipped_duplicates, already_present })
}

/// Removes entries; IDs that are not (or no longer) in the playlist are ignored, so a
/// retried request changes nothing. Returns how many were removed, `None` if the playlist
/// does not exist.
pub async fn remove_items(db: &Db, playlist_id: &str, item_ids: &[String], now: i64) -> Result<Option<u64>> {
    let mut tx = db.begin().await?;
    if !touch(&mut tx, playlist_id, now).await? {
        return Ok(None);
    }
    let ids = serde_json::to_string(item_ids)?;
    let removed = sqlx::query!(
        "DELETE FROM playlist_item WHERE playlist_id = ?1 AND id IN (SELECT value FROM json_each(?2))",
        playlist_id,
        ids
    )
    .execute(&mut *tx)
    .await?
    .rows_affected();
    // Close the gaps: number the entries left 0, 1, 2, … in their order.
    sqlx::query!("UPDATE playlist_item SET position = -1 - position WHERE playlist_id = ?1", playlist_id)
        .execute(&mut *tx)
        .await?;
    sqlx::query!(
        "UPDATE playlist_item SET position = o.n
         FROM (SELECT id, row_number() OVER (ORDER BY position DESC) - 1 AS n FROM playlist_item WHERE playlist_id = ?1) AS o
         WHERE playlist_item.id = o.id",
        playlist_id
    )
    .execute(&mut *tx)
    .await?;
    tx.commit().await?;
    Ok(Some(removed))
}

/// What a reorder did.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ReorderOutcome {
    Done,
    /// `item_ids` is not exactly the playlist's entries (someone else changed it since the
    /// client read it); nothing changed.
    Mismatch {
        /// Entries the playlist has.
        current: usize,
        /// Entries the request left out.
        missing: usize,
        /// IDs in the request that are not entries of the playlist, or are repeated.
        unknown: usize,
    },
    NotFound,
}

/// Puts the entries in the order of `item_ids`, which must list each entry exactly once.
pub async fn reorder(db: &Db, playlist_id: &str, item_ids: &[String], now: i64) -> Result<ReorderOutcome> {
    let mut tx = db.begin().await?;
    if !touch(&mut tx, playlist_id, now).await? {
        return Ok(ReorderOutcome::NotFound);
    }
    let current: HashSet<String> =
        sqlx::query_scalar!(r#"SELECT id AS "id!" FROM playlist_item WHERE playlist_id = ?1"#, playlist_id)
            .fetch_all(&mut *tx)
            .await?
            .into_iter()
            .collect();
    let mut seen: HashSet<&str> = HashSet::new();
    let unknown = item_ids.iter().filter(|id| !current.contains(id.as_str()) || !seen.insert(id.as_str())).count();
    let missing = current.len() - seen.len();
    if unknown > 0 || missing > 0 {
        return Ok(ReorderOutcome::Mismatch { current: current.len(), missing, unknown });
    }
    let ids = serde_json::to_string(item_ids)?;
    sqlx::query!("UPDATE playlist_item SET position = -1 - position WHERE playlist_id = ?1", playlist_id)
        .execute(&mut *tx)
        .await?;
    sqlx::query!(
        "UPDATE playlist_item SET position = j.key
         FROM json_each(?2) AS j
         WHERE playlist_item.playlist_id = ?1 AND playlist_item.id = j.value",
        playlist_id,
        ids
    )
    .execute(&mut *tx)
    .await?;
    tx.commit().await?;
    Ok(ReorderOutcome::Done)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Two users and one album: tracks t1–t3 (1, 2 and 3 s) on two editions with covers c1
    /// and c2, each with one FLAC file (f1–f3).
    async fn library() -> Db {
        let db = Db::open_in_memory().await.unwrap();
        for sql in [
            "INSERT INTO user (id, username, display_name, password_hash, role, created_at, updated_at)
             VALUES ('ann', 'ann', 'Ann', '', 'admin', 0, 0), ('bob', 'bob', 'Bob', '', 'member', 0, 0)",
            "INSERT INTO release_group (id, title, sort_title, group_key, created_at, updated_at)
             VALUES ('rg', 'Album', 'album', 'album', 0, 0)",
            "INSERT INTO release (id, release_group_id, title, cover_image_id, created_at, updated_at)
             VALUES ('r1', 'rg', 'Album', 'c1', 0, 0), ('r2', 'rg', 'Album (Live)', 'c2', 0, 0)",
            "INSERT INTO medium (id, release_id, position) VALUES ('m1', 'r1', 1), ('m2', 'r2', 1)",
            "INSERT INTO track (id, medium_id, position, number, title, length_ms, created_at, updated_at)
             VALUES ('t1', 'm1', 1, '1', 'One', 1000, 0, 0), ('t2', 'm1', 2, '2', 'Two', 2000, 0, 0),
                    ('t3', 'm2', 1, '1', 'Three', 3000, 0, 0)",
            "INSERT INTO audio_file (id, path, folder, library_root, size, mtime_ns, fingerprint, payload_size, container,
                                     duration_ms, is_lossless, sample_rate, created_at, updated_at)
             VALUES ('f1', '/m/1.flac', '/m', '/m', 1, 1, 'a', 1, 'flac', 1001, 1, 44100, 0, 0),
                    ('f2', '/m/2.flac', '/m', '/m', 1, 1, 'b', 1, 'flac', 2001, 1, 44100, 0, 0),
                    ('f3', '/m/3.flac', '/m', '/m', 1, 1, 'c', 1, 'flac', 3001, 1, 44100, 0, 0)",
            "INSERT INTO file_track_link (audio_file_id, track_id, link_source)
             VALUES ('f1', 't1', 'tags'), ('f2', 't2', 'tags'), ('f3', 't3', 'tags')",
        ] {
            sqlx::query(sql).execute(&db.pool).await.unwrap();
        }
        db
    }

    async fn items(db: &Db, tracks: &[&str]) -> Vec<NewItem> {
        let refs = track_refs(db, tracks).await.unwrap();
        tracks
            .iter()
            .map(|t| {
                let r = refs.iter().find(|r| r.id == *t).unwrap();
                NewItem {
                    id: auxiox_core::id::new_id(),
                    audio_file_id: r.best_file_id.clone(),
                    track_id: Some(r.id.clone()),
                    title: r.title.clone(),
                    artist_credit: r.artist_credit.clone(),
                    length_ms: r.length_ms,
                }
            })
            .collect()
    }

    async fn playlist(db: &Db, id: &str, owner: &str, name: &str, sharing: &str, tracks: &[&str]) {
        let p = NewPlaylist { id, owner_id: owner, name, description: None, sharing, now: 1 };
        create(db, &p, &items(db, tracks).await).await.unwrap();
    }

    /// Titles in order, with the positions checked to be 0, 1, 2, …
    async fn titles(db: &Db, id: &str) -> Vec<String> {
        let rows = entries(db, id).await.unwrap();
        assert_eq!(rows.iter().map(|e| e.position).collect::<Vec<_>>(), (0..rows.len() as i64).collect::<Vec<_>>());
        rows.into_iter().map(|e| e.play.map_or(format!("({})", e.snapshot_title), |p| p.title)).collect()
    }

    #[test]
    fn access_follows_owner_and_sharing() {
        assert_eq!(Access::of("ann", "private", "ann"), Access::Owner);
        assert_eq!(Access::of("ann", "private", "bob"), Access::None);
        assert_eq!(Access::of("ann", "read", "bob"), Access::Read);
        assert_eq!(Access::of("ann", "edit", "bob"), Access::Edit);
        assert!(!Access::Read.can_edit_items());
        assert!(Access::Edit.can_edit_items() && Access::Owner.can_edit_items());
    }

    #[tokio::test]
    async fn positions_stay_dense_through_inserts_removals_and_reorders() {
        let db = library().await;
        playlist(&db, "p", "ann", "Mix", "private", &["t1", "t2"]).await;
        let at = |n| Some(n);
        let add = |tracks: &'static [&'static str], pos: Option<i64>| {
            let db = db.clone();
            async move {
                let new = items(&db, tracks).await;
                add_items(&db, "p", &new, pos, false, "ann", 2).await.unwrap()
            }
        };
        assert_eq!(
            add(&["t3"], at(0)).await,
            AddOutcome::Added { added: 1, skipped_duplicates: 0, already_present: 0 }
        );
        assert_eq!(
            add(&["t1", "t3"], at(2)).await,
            AddOutcome::Added { added: 2, skipped_duplicates: 0, already_present: 0 }
        );
        assert_eq!(
            add(&["t2"], at(99)).await,
            AddOutcome::Added { added: 1, skipped_duplicates: 0, already_present: 0 }
        );
        assert_eq!(titles(&db, "p").await, ["Three", "One", "One", "Three", "Two", "Two"]);

        let ids: Vec<String> = entries(&db, "p").await.unwrap().into_iter().map(|e| e.id).collect();
        assert_eq!(remove_items(&db, "p", &[ids[0].clone(), ids[3].clone(), "x".into()], 3).await.unwrap(), Some(2));
        assert_eq!(titles(&db, "p").await, ["One", "One", "Two", "Two"]);

        let mut order: Vec<String> = entries(&db, "p").await.unwrap().into_iter().map(|e| e.id).collect();
        order.rotate_left(2);
        assert_eq!(reorder(&db, "p", &order, 4).await.unwrap(), ReorderOutcome::Done);
        assert_eq!(titles(&db, "p").await, ["Two", "Two", "One", "One"]);
        let changed = get(&db, "p").await.unwrap().unwrap().updated_at;
        let mut short = order.clone();
        short.pop();
        assert_eq!(
            reorder(&db, "p", &short, 5).await.unwrap(),
            ReorderOutcome::Mismatch { current: 4, missing: 1, unknown: 0 }
        );
        short.push(order[0].clone());
        assert_eq!(
            reorder(&db, "p", &short, 5).await.unwrap(),
            ReorderOutcome::Mismatch { current: 4, missing: 1, unknown: 1 }
        );
        assert_eq!(reorder(&db, "nope", &order, 5).await.unwrap(), ReorderOutcome::NotFound);
        assert_eq!(titles(&db, "p").await, ["Two", "Two", "One", "One"], "a refused reorder changes nothing");
        assert_eq!(get(&db, "p").await.unwrap().unwrap().updated_at, changed, "nor the time of the last change");
    }

    #[tokio::test]
    async fn duplicates_and_retried_entries_are_left_out() {
        let db = library().await;
        playlist(&db, "p", "ann", "Mix", "private", &["t1"]).await;
        let mut new = items(&db, &["t1", "t2", "t2", "t3"]).await;
        let skipped = add_items(&db, "p", &new, None, true, "bob", 2).await.unwrap();
        assert_eq!(skipped, AddOutcome::Added { added: 2, skipped_duplicates: 2, already_present: 0 });
        assert_eq!(titles(&db, "p").await, ["One", "Two", "Three"]);
        // The same request again, with the client's entry IDs: nothing new.
        new.retain(|i| i.track_id.as_deref() == Some("t3"));
        let again = add_items(&db, "p", &new, None, false, "bob", 3).await.unwrap();
        assert_eq!(again, AddOutcome::Added { added: 0, skipped_duplicates: 0, already_present: 1 });
        assert_eq!(entries(&db, "p").await.unwrap()[2].added_by_name.as_deref(), Some("Bob"));
    }

    #[tokio::test]
    async fn entries_play_their_file_then_another_copy_then_their_snapshot() {
        let db = library().await;
        playlist(&db, "p", "ann", "Mix", "private", &["t1", "t2", "t3"]).await;
        let check = |db: Db| async move {
            let rows = entries(&db, "p").await.unwrap();
            let s = stats(&db, &["p".to_string()]).await.unwrap().remove("p").unwrap();
            assert_eq!(s, PlaylistStats::of_entries(&rows), "the list and the page agree");
            (rows, s)
        };
        let (rows, s) = check(db.clone()).await;
        assert_eq!(rows[0].play.as_ref().map(|p| p.file.id.as_str()), Some("f1"));
        assert_eq!(
            s,
            PlaylistStats {
                track_count: 3,
                missing_count: 0,
                duration_ms: 6000,
                cover_image_ids: vec!["c1".into(), "c2".into()]
            }
        );

        // A second, lossy copy of t1: the entry keeps its own file.
        sqlx::query(
            "INSERT INTO audio_file (id, path, folder, library_root, size, mtime_ns, fingerprint, payload_size, container,
                                     duration_ms, is_lossless, sample_rate, created_at, updated_at)
             VALUES ('f1b', '/m/1.mp3', '/m', '/m', 1, 1, 'd', 1, 'mp3', 999, 0, 44100, 0, 0)",
        )
        .execute(&db.pool)
        .await
        .unwrap();
        sqlx::query("INSERT INTO file_track_link (audio_file_id, track_id, link_source) VALUES ('f1b', 't1', 'tags')")
            .execute(&db.pool)
            .await
            .unwrap();
        assert_eq!(check(db.clone()).await.0[0].play.as_ref().unwrap().file.id, "f1");
        // Its file goes: the copy plays it.
        sqlx::query("UPDATE audio_file SET deleted_at = 5 WHERE id = 'f1'").execute(&db.pool).await.unwrap();
        assert_eq!(check(db.clone()).await.0[0].play.as_ref().unwrap().file.id, "f1b");
        // Both go: missing, with its snapshot. The file coming back (ID-002) plays it again.
        sqlx::query("UPDATE audio_file SET deleted_at = 5 WHERE id = 'f1b'").execute(&db.pool).await.unwrap();
        let (rows, s) = check(db.clone()).await;
        assert!(rows[0].play.is_none());
        assert_eq!((rows[0].snapshot_title.as_str(), rows[0].snapshot_length_ms), ("One", Some(1000)));
        assert_eq!((s.missing_count, s.duration_ms), (1, 5000));
        sqlx::query("UPDATE audio_file SET deleted_at = NULL WHERE id = 'f1'").execute(&db.pool).await.unwrap();
        assert_eq!(check(db.clone()).await.0[0].play.as_ref().unwrap().file.id, "f1");

        // A track deleted with its file: the entry stays, by its snapshot.
        sqlx::query("DELETE FROM track WHERE id = 't3'").execute(&db.pool).await.unwrap();
        let (rows, s) = check(db.clone()).await;
        assert!(rows[2].play.is_none());
        assert_eq!(rows[2].snapshot_title, "Three");
        assert_eq!(s.cover_image_ids, ["c1"]);
        assert_eq!(titles(&db, "p").await, ["One", "Two", "(Three)"]);
    }

    #[tokio::test]
    async fn search_and_lists_show_own_and_shared_playlists_only() {
        let db = library().await;
        playlist(&db, "ann-private", "ann", "Night drive", "private", &["t1"]).await;
        playlist(&db, "ann-shared", "ann", "Night bus", "read", &["t1", "t2"]).await;
        playlist(&db, "bob-own", "bob", "Nightfall", "private", &[]).await;
        let ids = |rows: Vec<PlaylistRow>| rows.into_iter().map(|p| p.id).collect::<Vec<_>>();
        assert_eq!(ids(visible(&db, "bob").await.unwrap()), ["bob-own", "ann-shared"]);
        assert_eq!(ids(visible(&db, "ann").await.unwrap()).len(), 2);

        let q = search::parse("night");
        let hits = search(&db, "bob", &q, 8).await.unwrap();
        let found: Vec<(&str, Option<&str>)> =
            hits.iter().map(|h| (h.entity_id.as_str(), h.subtitle.as_deref())).collect();
        assert_eq!(found.len(), 2, "{found:?}");
        assert!(found.contains(&("bob-own", Some("0 tracks"))));
        assert!(found.contains(&("ann-shared", Some("Ann · 2 tracks"))));
        assert!(hits.iter().all(|h| h.entity_type == "playlist"));
        assert!(search(&db, "bob", &search::parse("night year:1999"), 8).await.unwrap().is_empty());

        // Deleting a user deletes their playlists.
        sqlx::query("DELETE FROM user WHERE id = 'ann'").execute(&db.pool).await.unwrap();
        assert_eq!(ids(visible(&db, "bob").await.unwrap()), ["bob-own"]);
        assert!(entries(&db, "ann-shared").await.unwrap().is_empty());
    }
}
