//! "Same person as…": folds an artist known only from file tags into another artist, the
//! same person under a MusicBrainz identity, say, so the library stops listing them twice.
//! Its album and track credits, liner credits, works, memberships, aliases and per-entity
//! data move over; its name stays on as an alias (source `merge`), which later scans resolve
//! to the other artist (library::resolve_artist), and it is deleted.

use auxiox_core::new_id;

use crate::{Db, Result, Tx};

/// What a merge did.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Merge {
    Done,
    /// Either artist does not exist.
    Missing,
    /// The two are one artist already.
    Same,
    /// The artist to fold in has a MusicBrainz identity: two of those are two people.
    NotFromTags,
}

/// Folds `from` (tag-only) into `into`; see the module notes.
pub async fn merge_artist(db: &Db, from: &str, into: &str) -> Result<Merge> {
    if from == into {
        return Ok(Merge::Same);
    }
    let mut tx = db.pool.begin().await?;
    let Some(f) = sqlx::query!("SELECT name, sort_name, name_key, mbid FROM artist WHERE id = ?1", from)
        .fetch_optional(&mut *tx)
        .await?
    else {
        return Ok(Merge::Missing);
    };
    if sqlx::query_scalar!("SELECT id FROM artist WHERE id = ?1", into).fetch_optional(&mut *tx).await?.is_none() {
        return Ok(Merge::Missing);
    }
    if f.mbid.is_some() {
        return Ok(Merge::NotFromTags);
    }

    artist_credits(&mut tx, from, into).await?;
    liner_credits(&mut tx, from, into).await?;

    sqlx::query!("UPDATE OR IGNORE work_credit SET artist_id = ?2 WHERE artist_id = ?1", from, into)
        .execute(&mut *tx)
        .await?;
    sqlx::query!("UPDATE OR IGNORE artist_member SET group_id = ?2 WHERE group_id = ?1", from, into)
        .execute(&mut *tx)
        .await?;
    sqlx::query!("UPDATE OR IGNORE artist_member SET member_id = ?2 WHERE member_id = ?1", from, into)
        .execute(&mut *tx)
        .await?;
    sqlx::query!("UPDATE OR IGNORE artist_alias SET artist_id = ?2 WHERE artist_id = ?1", from, into)
        .execute(&mut *tx)
        .await?;
    let alias = new_id();
    sqlx::query!(
        "INSERT OR IGNORE INTO artist_alias (id, artist_id, name, sort_name, name_key, is_primary, source)
         VALUES (?1, ?2, ?3, ?4, ?5, 0, 'merge')",
        alias,
        into,
        f.name,
        f.sort_name,
        f.name_key
    )
    .execute(&mut *tx)
    .await?;
    entity_rows(&mut tx, from, into).await?;
    sqlx::query!(
        "UPDATE artist SET image_id = (SELECT image_id FROM artist WHERE id = ?1) WHERE id = ?2 AND image_id IS NULL",
        from,
        into
    )
    .execute(&mut *tx)
    .await?;

    // What could not move (the other artist had the same row already) goes with the artist.
    sqlx::query!("DELETE FROM artist WHERE id = ?1", from).execute(&mut *tx).await?;
    tx.commit().await?;
    Ok(Merge::Done)
}

/// Album, recording and track credits: each credit naming `from` names `into` instead, or,
/// when a credit with exactly those names exists already, everything moves to that one.
async fn artist_credits(tx: &mut Tx, from: &str, into: &str) -> Result<()> {
    let ids =
        sqlx::query_scalar!("SELECT DISTINCT artist_credit_id FROM artist_credit_name WHERE artist_id = ?1", from)
            .fetch_all(&mut **tx)
            .await?;
    for old in ids {
        let names = sqlx::query!(
            "SELECT artist_id, credited_as, join_phrase FROM artist_credit_name
             WHERE artist_credit_id = ?1 ORDER BY position",
            old
        )
        .fetch_all(&mut **tx)
        .await?;
        // As library::resolve_credit builds it.
        let key = names
            .iter()
            .map(|n| {
                let id = if n.artist_id == from { into } else { n.artist_id.as_str() };
                format!("{}\u{1f}{}\u{1f}{}", id, n.credited_as, n.join_phrase)
            })
            .collect::<Vec<_>>()
            .join("\u{1e}");
        let same = sqlx::query_scalar!("SELECT id FROM artist_credit WHERE credit_key = ?1 AND id <> ?2", key, old)
            .fetch_optional(&mut **tx)
            .await?;
        if let Some(to) = same {
            sqlx::query!("UPDATE release_group SET artist_credit_id = ?2 WHERE artist_credit_id = ?1", old, to)
                .execute(&mut **tx)
                .await?;
            sqlx::query!("UPDATE release SET artist_credit_id = ?2 WHERE artist_credit_id = ?1", old, to)
                .execute(&mut **tx)
                .await?;
            sqlx::query!("UPDATE recording SET artist_credit_id = ?2 WHERE artist_credit_id = ?1", old, to)
                .execute(&mut **tx)
                .await?;
            sqlx::query!("UPDATE track SET artist_credit_id = ?2 WHERE artist_credit_id = ?1", old, to)
                .execute(&mut **tx)
                .await?;
            sqlx::query!("DELETE FROM artist_credit WHERE id = ?1", old).execute(&mut **tx).await?;
        } else {
            sqlx::query!(
                "UPDATE artist_credit_name SET artist_id = ?3 WHERE artist_credit_id = ?1 AND artist_id = ?2",
                old,
                from,
                into
            )
            .execute(&mut **tx)
            .await?;
            sqlx::query!("UPDATE artist_credit SET credit_key = ?2 WHERE id = ?1", old, key).execute(&mut **tx).await?;
        }
    }
    Ok(())
}

/// Liner credits: keyed by target (`artist:{id}|role|instrument`), so the key changes with
/// the artist; where `into` has that credit on the release already, the tracks join it.
async fn liner_credits(tx: &mut Tx, from: &str, into: &str) -> Result<()> {
    let rows = sqlx::query!("SELECT id, release_id, credit_key FROM credit WHERE artist_id = ?1", from)
        .fetch_all(&mut **tx)
        .await?;
    let (was, now) = (format!("artist:{from}|"), format!("artist:{into}|"));
    for r in rows {
        let key = match r.credit_key.strip_prefix(&was) {
            Some(rest) => format!("{now}{rest}"),
            None => r.credit_key.clone(),
        };
        let same = sqlx::query_scalar!(
            "SELECT id FROM credit WHERE release_id = ?1 AND credit_key = ?2 AND id <> ?3",
            r.release_id,
            key,
            r.id
        )
        .fetch_optional(&mut **tx)
        .await?;
        if let Some(to) = same {
            sqlx::query!(
                "INSERT OR IGNORE INTO credit_track (credit_id, track_id) SELECT ?2, track_id FROM credit_track WHERE credit_id = ?1",
                r.id,
                to
            )
            .execute(&mut **tx)
            .await?;
            sqlx::query!("DELETE FROM credit WHERE id = ?1", r.id).execute(&mut **tx).await?;
        } else {
            sqlx::query!("UPDATE credit SET artist_id = ?2, credit_key = ?3 WHERE id = ?1", r.id, into, key)
                .execute(&mut **tx)
                .await?;
        }
    }
    Ok(())
}

/// Rows keyed by entity (genres, images, edits, descriptions, links, tags, listener data):
/// they move where `into` has none of the kind, and the rest are dropped. The search entry
/// goes; the index is rebuilt after the merge.
async fn entity_rows(tx: &mut Tx, from: &str, into: &str) -> Result<()> {
    sqlx::query!(
        "UPDATE OR IGNORE entity_genre SET entity_id = ?2 WHERE entity_type = 'artist' AND entity_id = ?1",
        from,
        into
    )
    .execute(&mut **tx)
    .await?;
    sqlx::query!("DELETE FROM entity_genre WHERE entity_type = 'artist' AND entity_id = ?1", from)
        .execute(&mut **tx)
        .await?;
    sqlx::query!(
        "UPDATE OR IGNORE image SET entity_id = ?2 WHERE entity_type = 'artist' AND entity_id = ?1",
        from,
        into
    )
    .execute(&mut **tx)
    .await?;
    sqlx::query!("DELETE FROM image WHERE entity_type = 'artist' AND entity_id = ?1", from).execute(&mut **tx).await?;
    sqlx::query!(
        "UPDATE OR IGNORE field_override SET entity_id = ?2 WHERE entity_type = 'artist' AND entity_id = ?1",
        from,
        into
    )
    .execute(&mut **tx)
    .await?;
    sqlx::query!("DELETE FROM field_override WHERE entity_type = 'artist' AND entity_id = ?1", from)
        .execute(&mut **tx)
        .await?;
    sqlx::query!(
        "UPDATE OR IGNORE provenance SET entity_id = ?2 WHERE entity_type = 'artist' AND entity_id = ?1",
        from,
        into
    )
    .execute(&mut **tx)
    .await?;
    sqlx::query!("DELETE FROM provenance WHERE entity_type = 'artist' AND entity_id = ?1", from)
        .execute(&mut **tx)
        .await?;
    sqlx::query!(
        "UPDATE OR IGNORE description SET entity_id = ?2 WHERE entity_type = 'artist' AND entity_id = ?1",
        from,
        into
    )
    .execute(&mut **tx)
    .await?;
    sqlx::query!("DELETE FROM description WHERE entity_type = 'artist' AND entity_id = ?1", from)
        .execute(&mut **tx)
        .await?;
    sqlx::query!(
        "UPDATE OR IGNORE external_link SET entity_id = ?2 WHERE entity_type = 'artist' AND entity_id = ?1",
        from,
        into
    )
    .execute(&mut **tx)
    .await?;
    sqlx::query!("DELETE FROM external_link WHERE entity_type = 'artist' AND entity_id = ?1", from)
        .execute(&mut **tx)
        .await?;
    sqlx::query!(
        "UPDATE OR IGNORE entity_tag SET entity_id = ?2 WHERE entity_type = 'artist' AND entity_id = ?1",
        from,
        into
    )
    .execute(&mut **tx)
    .await?;
    sqlx::query!("DELETE FROM entity_tag WHERE entity_type = 'artist' AND entity_id = ?1", from)
        .execute(&mut **tx)
        .await?;
    sqlx::query!(
        "UPDATE OR IGNORE listener_stat SET entity_id = ?2 WHERE entity_type = 'artist' AND entity_id = ?1",
        from,
        into
    )
    .execute(&mut **tx)
    .await?;
    sqlx::query!("DELETE FROM listener_stat WHERE entity_type = 'artist' AND entity_id = ?1", from)
        .execute(&mut **tx)
        .await?;
    sqlx::query!("DELETE FROM search_doc WHERE entity_type = 'artist' AND entity_id = ?1", from)
        .execute(&mut **tx)
        .await?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::library::{CreditName, resolve_artist, resolve_credit};

    /// June Hale twice: a tag-only artist on an unmatched album, and the MusicBrainz one on
    /// a matched album with the same credit spelled out.
    async fn library() -> Db {
        let db = Db::open_in_memory().await.unwrap();
        for sql in [
            "INSERT INTO artist (id, name, sort_name, name_key, mbid, source, created_at, updated_at)
             VALUES ('tag', 'June Hale', 'Hale, June', 'june hale', NULL, 'tags', 0, 0),
                    ('mb', 'June Hale', 'Hale, June', 'june hale', 'mbid-1', 'musicbrainz', 1, 1),
                    ('other', 'Mira Sol', 'Sol, Mira', 'mira sol', NULL, 'tags', 0, 0)",
            "INSERT INTO artist_credit (id, credit_key, name)
             VALUES ('ac-tag', 'tag\u{1f}June Hale\u{1f}', 'June Hale'),
                    ('ac-mb', 'mb\u{1f}June Hale\u{1f}', 'June Hale'),
                    ('ac-duo', 'tag\u{1f}June Hale\u{1f} & \u{1e}other\u{1f}Mira Sol\u{1f}', 'June Hale & Mira Sol')",
            "INSERT INTO artist_credit_name (artist_credit_id, position, artist_id, credited_as, join_phrase)
             VALUES ('ac-tag', 0, 'tag', 'June Hale', ''), ('ac-mb', 0, 'mb', 'June Hale', ''),
                    ('ac-duo', 0, 'tag', 'June Hale', ' & '), ('ac-duo', 1, 'other', 'Mira Sol', '')",
            "INSERT INTO release_group (id, title, sort_title, group_key, artist_credit_id, created_at, updated_at)
             VALUES ('rg1', 'Tags', 'tags', 'tags', 'ac-tag', 0, 0), ('rg2', 'Matched', 'matched', 'matched', 'ac-mb', 0, 0),
                    ('rg3', 'Duo', 'duo', 'duo', 'ac-duo', 0, 0)",
            "INSERT INTO release (id, release_group_id, title, artist_credit_id, created_at, updated_at)
             VALUES ('r1', 'rg1', 'Tags', 'ac-tag', 0, 0), ('r2', 'rg2', 'Matched', 'ac-mb', 0, 0)",
            "INSERT INTO credit (id, release_id, credit_key, scope_type, origin, artist_id, role, category, role_raw)
             VALUES ('c1', 'r1', 'artist:tag|composer|', 'release', 'release', 'tag', 'composer', 'writing', 'composer'),
                    ('c2', 'r2', 'artist:mb|composer|', 'release', 'release', 'mb', 'composer', 'writing', 'composer')",
        ] {
            sqlx::query(sql).execute(&db.pool).await.unwrap();
        }
        db
    }

    #[tokio::test]
    async fn folds_a_tag_artist_into_the_musicbrainz_one() {
        let db = library().await;
        assert_eq!(merge_artist(&db, "tag", "mb").await.unwrap(), Merge::Done);

        let gone =
            sqlx::query_scalar!("SELECT COUNT(*) FROM artist WHERE id = 'tag'").fetch_one(&db.pool).await.unwrap();
        assert_eq!(gone, 0);
        // The same credit existed: the tag album now uses it.
        let rg1 = sqlx::query_scalar!("SELECT artist_credit_id FROM release_group WHERE id = 'rg1'")
            .fetch_one(&db.pool)
            .await
            .unwrap();
        assert_eq!(rg1.as_deref(), Some("ac-mb"));
        // A credit with others is rewritten in place, its key with it.
        let duo = sqlx::query!(
            "SELECT acn.artist_id, ac.credit_key FROM artist_credit_name acn JOIN artist_credit ac ON ac.id = acn.artist_credit_id
             WHERE acn.artist_credit_id = 'ac-duo' AND acn.position = 0"
        )
        .fetch_one(&db.pool)
        .await
        .unwrap();
        assert_eq!(duo.artist_id, "mb");
        assert!(duo.credit_key.starts_with("mb\u{1f}"));
        // The liner credit follows, keyed by the new target.
        let c1 =
            sqlx::query!("SELECT artist_id, credit_key FROM credit WHERE id = 'c1'").fetch_one(&db.pool).await.unwrap();
        assert_eq!(c1.artist_id.as_deref(), Some("mb"));
        assert_eq!(c1.credit_key, "artist:mb|composer|");

        // A later scan of the same tag name lands on the MusicBrainz artist.
        let mut tx = db.pool.begin().await.unwrap();
        assert_eq!(resolve_artist(&mut tx, "June Hale", None, None, 5).await.unwrap(), "mb");
        let names =
            [CreditName { artist_id: "mb".into(), credited_as: "June Hale".into(), join_phrase: String::new() }];
        assert_eq!(resolve_credit(&mut tx, &names).await.unwrap(), "ac-mb");
    }

    #[tokio::test]
    async fn a_renamed_merge_keeps_the_tag_spelling_as_an_alias() {
        let db = library().await;
        sqlx::query("UPDATE artist SET name = 'J. Hale', name_key = 'j hale' WHERE id = 'tag'")
            .execute(&db.pool)
            .await
            .unwrap();
        assert_eq!(merge_artist(&db, "tag", "mb").await.unwrap(), Merge::Done);
        let mut tx = db.pool.begin().await.unwrap();
        assert_eq!(resolve_artist(&mut tx, "J. Hale", None, None, 5).await.unwrap(), "mb");
    }

    #[tokio::test]
    async fn refuses_what_is_not_a_tag_artist() {
        let db = library().await;
        assert_eq!(merge_artist(&db, "mb", "tag").await.unwrap(), Merge::NotFromTags);
        assert_eq!(merge_artist(&db, "tag", "tag").await.unwrap(), Merge::Same);
        assert_eq!(merge_artist(&db, "tag", "nobody").await.unwrap(), Merge::Missing);
    }
}
