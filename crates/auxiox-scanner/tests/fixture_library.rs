//! Scans the generated fixture library (§13.2) and checks grouping, editions, credits,
//! technical facts and file identity across moves and tag edits (M1 acceptance).

use std::collections::HashMap;
use std::path::{Path, PathBuf};

use auxiox_db::Db;
use auxiox_fixtures::audio;
use auxiox_scanner::{ScanReport, ScanRequest, scan};

async fn rescan(db: &Db, root: &Path) -> ScanReport {
    let progress = |_: &str, _: usize, _: usize| {};
    let req = ScanRequest { roots: vec![root.to_path_buf()], only: None, force: false };
    scan(db, req, &progress).await.expect("scan")
}

async fn scalar(db: &Db, sql: &'static str, arg: &str) -> i64 {
    sqlx::query_scalar::<_, i64>(sql).bind(arg).fetch_one(&db.pool).await.expect(sql)
}

async fn ids_by_path(db: &Db) -> HashMap<String, String> {
    sqlx::query_as::<_, (String, String)>("SELECT path, id FROM audio_file WHERE deleted_at IS NULL")
        .fetch_all(&db.pool)
        .await
        .unwrap()
        .into_iter()
        .collect()
}

/// `root/rel` with the platform's separators (`rel` is written with `/`).
fn path_under(root: &Path, rel: &str) -> PathBuf {
    rel.split('/').fold(root.to_path_buf(), |p, c| p.join(c))
}

fn under(root: &Path, rel: &str) -> String {
    path_under(root, rel).to_string_lossy().into_owned()
}

#[tokio::test(flavor = "multi_thread")]
async fn fixture_library_scans_groups_and_keeps_ids() {
    let tmp = tempfile::tempdir().unwrap();
    let root: PathBuf = tmp.path().join("library");
    let files = auxiox_fixtures::library::write_fixture_library(&root).unwrap();
    let db = Db::open(&tmp.path().join("t.db")).await.unwrap();

    let report = rescan(&db, &root).await;
    assert_eq!(report.discovered, files.len(), "{:?}", report.errors);
    assert_eq!(report.read_errors, 0, "{:?}", report.errors);
    assert_eq!(report.added, files.len());

    // 3. Two editions of "Meridian" in one release group.
    let editions =
        scalar(&db, "SELECT edition_count FROM release_group WHERE title = ?1 AND in_library = 1", "Meridian").await;
    assert_eq!(editions, 2);
    // The deluxe edition spans two CD folders as two media of one release.
    // The edition text moves from the title to the disambiguation.
    let media = scalar(
        &db,
        "SELECT COUNT(*) FROM medium m JOIN release r ON r.id = m.release_id
         WHERE r.title = 'Meridian' AND r.disambiguation = ?1",
        "Deluxe Remaster",
    )
    .await;
    assert_eq!(media, 2);

    // 5. Box set over CD1..CD3: one release with three media and 12 tracks.
    let box_tracks = scalar(&db, "SELECT track_count FROM release WHERE title = ?1", "The Archive Years").await;
    assert_eq!(box_tracks, 12);
    assert_eq!(
        scalar(
            &db,
            "SELECT COUNT(*) FROM medium m JOIN release r ON r.id = m.release_id WHERE r.title = ?1",
            "The Archive Years"
        )
        .await,
        3
    );

    // 6. Vinyl numbering is kept as written.
    let sides = sqlx::query_scalar::<_, String>(
        "SELECT t.number FROM track t JOIN medium m ON m.id = t.medium_id JOIN release r ON r.id = m.release_id
         WHERE r.title = 'Night Shift' ORDER BY t.position",
    )
    .fetch_all(&db.pool)
    .await
    .unwrap();
    assert_eq!(sides, ["A1", "A2", "A3", "B1", "B2"]);

    // 7. Never split AC/DC or Earth, Wind & Fire; but split the featured artist.
    for name in ["AC/DC", "Earth, Wind & Fire", "June Hale"] {
        assert_eq!(scalar(&db, "SELECT COUNT(*) FROM artist WHERE name = ?1", name).await, 1, "{name}");
    }
    assert_eq!(scalar(&db, "SELECT COUNT(*) FROM artist WHERE name = ?1", "AC").await, 0);
    assert_eq!(scalar(&db, "SELECT COUNT(*) FROM artist WHERE name = ?1", "Earth").await, 0);

    // 4. Compilation: tracks credited to several artists; the album to Various Artists.
    assert_eq!(scalar(&db, "SELECT COUNT(*) FROM artist WHERE name = ?1", "Dax Rowan").await, 1);
    assert_eq!(scalar(&db, "SELECT COUNT(*) FROM artist WHERE name LIKE ?1", "%featuring%").await, 0);

    // 9. Technical facts.
    let hires = under(&root, "09 Hi-res/Aster Ensemble - Stellar Drift (24-192)/01 Perihelion.flac");
    let (rate, bits): (i64, i64) = sqlx::query_as("SELECT sample_rate, bit_depth FROM audio_file WHERE path = ?1")
        .bind(&hires)
        .fetch_one(&db.pool)
        .await
        .unwrap();
    assert_eq!((rate, bits), (192_000, 24));
    let surround = under(&root, "09 Hi-res/Aster Ensemble - Surround Sessions (5.1)/01 Centre Channel.flac");
    assert_eq!(scalar(&db, "SELECT channels FROM audio_file WHERE path = ?1", &surround).await, 6);
    let dsf = under(&root, "09 Hi-res/Aster Ensemble - Quiet Rooms (DSD64)/01 Room One.dsf");
    assert_eq!(scalar(&db, "SELECT is_dsd FROM audio_file WHERE path = ?1", &dsf).await, 1);
    let dff = under(&root, "09 Hi-res/Aster Ensemble - Quiet Rooms (DSD128)/01 Room One.dff");
    assert_eq!(scalar(&db, "SELECT is_dsd FROM audio_file WHERE path = ?1", &dff).await, 1);

    // 10. Gapless metadata (SCAN-003).
    let mp3 = under(&root, "10 Gapless/Continuum - Continuum (MP3)/01 Continuum Part 1.mp3");
    assert_eq!(scalar(&db, "SELECT encoder_delay FROM audio_file WHERE path = ?1", &mp3).await, 576 + 529);
    let opus = under(&root, "10 Gapless/Continuum - Continuum (Opus)/01 Continuum Part 1.opus");
    assert_eq!(scalar(&db, "SELECT encoder_delay FROM audio_file WHERE path = ?1", &opus).await, 312);

    // Loose singles are one "Unsorted" album for their folder.
    assert_eq!(
        scalar(&db, "SELECT COUNT(*) FROM local_album WHERE is_unsorted = 1 AND folder LIKE ?1", "%Singles").await,
        1
    );

    // No-change rescan touches nothing.
    let again = rescan(&db, &root).await;
    assert_eq!(again.unchanged, files.len());
    assert_eq!(again.added + again.updated + again.moved + again.removed, 0);

    // ID-002: moving a folder keeps every file ID.
    let before = ids_by_path(&db).await;
    let old = root.join("05 Box set");
    let new = root.join("Box sets (moved)");
    std::fs::rename(&old, &new).unwrap();
    let moved = rescan(&db, &root).await;
    assert_eq!(moved.moved, 12, "{moved:?}");
    assert_eq!(moved.removed, 0);
    let after = ids_by_path(&db).await;
    for (path, id) in &before {
        let new_path = path.replace(&*old.to_string_lossy(), &new.to_string_lossy());
        assert_eq!(after.get(&new_path), Some(id), "{path}");
    }
    // The album survives the move as the same release.
    assert_eq!(
        scalar(&db, "SELECT COUNT(*) FROM release WHERE title = ?1 AND in_library = 1", "The Archive Years").await,
        1
    );

    // ID-003: editing tags keeps the file ID (same audio payload).
    let target = path_under(&root, "06 Vinyl/Nightjar - Night Shift (Vinyl Rip)/A1 Neon Gutter.flac");
    let target_s = target.to_string_lossy().into_owned();
    let id_before = after[&target_s].clone();
    // Same seed as the generator used: rewrite the file with identical audio but new tags.
    let original = std::fs::read(&target).unwrap();
    let retagged = retag_flac(
        &original,
        &[
            ("TITLE", "Neon Gutter (Retitled)"),
            ("ALBUM", "Night Shift"),
            ("ARTIST", "Nightjar"),
            ("ALBUMARTIST", "Nightjar"),
            ("TRACKNUMBER", "A1"),
        ],
    );
    std::fs::write(&target, retagged).unwrap();
    let edited = rescan(&db, &root).await;
    assert_eq!(edited.updated, 1, "{edited:?}");
    let ids = ids_by_path(&db).await;
    assert_eq!(ids[&target_s], id_before);
    let title = sqlx::query_scalar::<_, String>(
        "SELECT t.title FROM track t JOIN file_track_link l ON l.track_id = t.id WHERE l.audio_file_id = ?1",
    )
    .bind(&id_before)
    .fetch_one(&db.pool)
    .await
    .unwrap();
    assert_eq!(title, "Neon Gutter (Retitled)");

    // SCAN-006: deleting a file soft-deletes it.
    std::fs::remove_file(path_under(&root, "Singles/Mira Sol - Fireflies.flac")).unwrap();
    let removed = rescan(&db, &root).await;
    assert_eq!(removed.removed, 1);

    db.close().await;
}

/// Replaces the VORBIS_COMMENT block of a FLAC file, keeping everything else byte-identical.
fn retag_flac(data: &[u8], tags: &[(&str, &str)]) -> Vec<u8> {
    let mut out = b"fLaC".to_vec();
    let mut pos = 4;
    loop {
        let header = data[pos];
        let last = header & 0x80 != 0;
        let kind = header & 0x7F;
        let len = u32::from_be_bytes([0, data[pos + 1], data[pos + 2], data[pos + 3]]) as usize;
        let body = &data[pos + 4..pos + 4 + len];
        let new_body = if kind == 4 {
            audio::vorbis_comment(&tags.iter().map(|(k, v)| (k.to_string(), v.to_string())).collect())
        } else {
            body.to_vec()
        };
        out.push(header);
        out.extend_from_slice(&(new_body.len() as u32).to_be_bytes()[1..]);
        out.extend_from_slice(&new_body);
        pos += 4 + len;
        if last {
            break;
        }
    }
    out.extend_from_slice(&data[pos..]);
    out
}
