//! M2 acceptance (§14): the fixture library matched against the in-process fixture world
//! (MusicBrainz, Cover Art Archive, Discogs, Wikidata, Wikipedia, Commons, ListenBrainz).
//! Every album is compared with a golden JSON file in `tests/golden/`; set
//! `AUXIOX_UPDATE_GOLDEN=1` to rewrite them after reviewing the change.

mod common;

use auxiox_db::{credits, matching, pages};
use auxiox_enrich::review::{self, Assignment, ManualQuery};
use auxiox_enrich::{Enricher, Options, pipeline::Outcome, worker};
use auxiox_fixtures::library::fake_mbid;
use auxiox_fixtures::world::WorldTransport;
use auxiox_metadata::Metadata;
use common::*;
use std::sync::Arc;

/// User actions use the real clock, like the worker.
fn now() -> i64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_millis() as i64
}

/// Local album folder (relative to the library) → expected match status.
const EXPECTED: &[(&str, &str)] = &[
    ("01 Picard tagged/The Lanterns - Hollow Coast (2011)", "matched"),
    ("02 Untagged/The Lanterns - Hollow Coast", "review"),
    ("03 Editions/Vela Quartet - Meridian (1998)", "matched"),
    ("03 Editions/Vela Quartet - Meridian (2018 Deluxe Remaster)", "matched"),
    ("04 Compilation/Summer Sessions", "matched"),
    ("05 Box set/Harbor Lights - The Archive Years", "matched"),
    ("06 Vinyl/Nightjar - Night Shift (Vinyl Rip)", "matched"),
    ("07 No split/AC-DC - Volt Lines", "matched"),
    ("07 No split/Earth, Wind & Fire - Golden Hour", "matched"),
    ("08 Japanese/星野アカリ - 夜明けの街", "matched"),
    ("11 Partial/Fen Lights - Half Light", "matched"),
    ("12 Mismatched MBIDs/Kite Theory - Lift", "review"),
    ("13 Discogs credits/June Hale - Slow Orbit", "matched"),
    ("14 Soundtrack and mix/Glass Harbor (Original Score)", "matched"),
    ("14 Soundtrack and mix/Late Transit (DJ Mix)", "matched"),
];

fn golden_name(folder: &str) -> String {
    let mut s: String = folder
        .chars()
        .map(|c| if c.is_alphanumeric() && c.is_ascii() { c.to_ascii_lowercase() } else { '-' })
        .collect();
    while s.contains("--") {
        s = s.replace("--", "-");
    }
    let s = s.trim_matches('-').to_string();
    if s.len() < 6 { format!("{s}-{}", folder.len()) } else { s }
}

async fn all_albums(s: &Setup) -> Vec<(String, String, String)> {
    let rows: Vec<(String, String, String)> =
        sqlx::query_as("SELECT id, folder, match_status FROM local_album ORDER BY folder")
            .fetch_all(&s.db.pool)
            .await
            .unwrap();
    rows.into_iter()
        .map(|(id, folder, st)| {
            let rel = std::path::Path::new(&folder)
                .strip_prefix(&s.root)
                .map(|p| p.to_string_lossy().replace('\\', "/"))
                .unwrap_or(folder);
            (id, rel, st)
        })
        .collect()
}

#[tokio::test(flavor = "multi_thread")]
async fn fixtures_match_and_produce_golden_albums() {
    let s = setup().await;
    let report = run_worker(&s.enricher).await;
    assert_eq!(report.failed, 0, "{report:?}");
    assert!(report.stopped.is_none(), "{report:?}");

    let albums = all_albums(&s).await;
    let mut problems = Vec::new();
    for (folder, want) in EXPECTED {
        match albums.iter().find(|(_, f, _)| f == folder) {
            Some((_, _, got)) if got == want => {}
            Some((id, _, got)) => {
                let la: (Option<String>, Option<f64>) =
                    sqlx::query_as("SELECT match_error, match_score FROM local_album WHERE id = ?1")
                        .bind(id)
                        .fetch_one(&s.db.pool)
                        .await
                        .unwrap();
                problems.push(format!("{folder}: {got} (want {want}), {la:?}"))
            }
            None => problems.push(format!("{folder}: no local album")),
        }
    }
    // Everything else stays unmatched: hi-res and gapless test albums, and loose singles.
    for (_, folder, st) in &albums {
        if !EXPECTED.iter().any(|(f, _)| f == folder) && st != "unmatched" {
            problems.push(format!("{folder}: {st} (want unmatched)"));
        }
    }
    assert!(problems.is_empty(), "{}", problems.join("\n"));

    // Fixture 1 and 3 were linked through their tag MBIDs.
    for f in ["01 Picard tagged/The Lanterns - Hollow Coast (2011)", "03 Editions/Vela Quartet - Meridian (1998)"] {
        let id = &albums.iter().find(|(_, x, _)| x == f).unwrap().0;
        let src: Option<String> = sqlx::query_scalar("SELECT match_source FROM local_album WHERE id = ?1")
            .bind(id)
            .fetch_one(&s.db.pool)
            .await
            .unwrap();
        assert_eq!(src.as_deref(), Some("tag_mbid"), "{f}");
    }

    // Fixture 3: both editions are one release group with two editions in the library.
    let groups: Vec<(String, i64)> = sqlx::query_as(
        "SELECT DISTINCT rg.id, rg.edition_count FROM local_album la JOIN release r ON r.id = la.release_id
         JOIN release_group rg ON rg.id = r.release_group_id WHERE la.folder LIKE '%03 Editions%'",
    )
    .fetch_all(&s.db.pool)
    .await
    .unwrap();
    assert_eq!(groups.len(), 1, "{groups:?}");
    assert_eq!(groups[0].1, 2);

    for (id, folder, _) in &albums {
        if !EXPECTED.iter().any(|(f, _)| f == folder) {
            continue;
        }
        let v = album_json(&s.db, &s.root, id).await;
        golden(&golden_name(folder), &v);
    }

    // Enrichment reached the artist, release group, label and place pages.
    let lanterns: (Option<i64>, Option<String>) =
        sqlx::query_as("SELECT fetched_at, image_id FROM artist WHERE mbid = ?1")
            .bind(fake_mbid("artist:the-lanterns"))
            .fetch_one(&s.db.pool)
            .await
            .unwrap();
    assert!(lanterns.0.is_some(), "The Lanterns were not enriched");
    assert!(lanterns.1.is_some(), "no Commons photo for The Lanterns");
    let lanterns_id: String = sqlx::query_scalar("SELECT id FROM artist WHERE mbid = ?1")
        .bind(fake_mbid("artist:the-lanterns"))
        .fetch_one(&s.db.pool)
        .await
        .unwrap();
    let members = pages::members(&s.db, &lanterns_id).await.unwrap();
    assert_eq!(members.len(), 2, "{members:?}");
    let desc = pages::descriptions(&s.db, "artist", &lanterns_id).await.unwrap();
    assert!(desc.iter().any(|d| d.source == "wikipedia"), "{desc:?}");
    let outside = pages::discography_outside_library(&s.db, &lanterns_id).await.unwrap();
    assert!(outside.iter().any(|d| d.title == "Lamplight"), "{outside:?}");

    // Unmapped Discogs role recorded for the admin page (CR-005).
    let unmapped = credits::unmapped_roles(&s.db).await.unwrap();
    assert!(unmapped.iter().any(|u| u.role_raw == "Cat Wrangler"), "{unmapped:?}");

    // A second run has nothing to do.
    let again = run_worker(&s.enricher).await;
    assert_eq!((again.matched, again.review, again.unmatched, again.enriched), (0, 0, 0, 0), "{again:?}");
}

#[tokio::test(flavor = "multi_thread")]
async fn person_credits_list_tracks_to_play() {
    let s = setup().await;
    run_worker(&s.enricher).await;
    // Mae Lund: bass on Hollow Coast tracks 1–3 (MusicBrainz says every track, Discogs 1–3:
    // CR-007 keeps the narrower) and co-writer of track 5.
    let mae: String = sqlx::query_scalar("SELECT id FROM artist WHERE mbid = ?1")
        .bind(fake_mbid("artist:mae-lund"))
        .fetch_one(&s.db.pool)
        .await
        .unwrap();
    let rows = credits::person_credits(&s.db, &mae).await.unwrap();
    assert!(!rows.is_empty());
    let all = credits::person_credit_tracks(&s.db, &mae, None, None, None, None).await.unwrap();
    assert!(all.iter().all(|t| t.audio_file_id.is_some()));
    let titles: Vec<&str> = all.iter().map(|t| t.title.as_str()).collect();
    assert_eq!(titles, ["Tidewater", "Salt in the Lamps", "Breakwater Hymn", "Cormorant"]);
    let composer = credits::person_credit_tracks(&s.db, &mae, Some("composer"), None, None, None).await.unwrap();
    assert_eq!(composer.iter().map(|t| t.title.as_str()).collect::<Vec<_>>(), ["Cormorant"]);

    // Dax Rowan on Slow Orbit: bass only on A1 and A2 (Discogs range), both by MBID link
    // and by the ANV "D. Rowan".
    let dax: String =
        sqlx::query_scalar("SELECT id FROM artist WHERE name = 'Dax Rowan'").fetch_one(&s.db.pool).await.unwrap();
    let bass = credits::person_credit_tracks(&s.db, &dax, Some("performer"), Some("bass"), None, None).await.unwrap();
    let titles: Vec<&str> = bass.iter().map(|t| t.title.as_str()).collect();
    assert_eq!(titles, ["Slow Orbit", "Apogee"]);
}

#[tokio::test(flavor = "multi_thread")]
async fn review_queue_handles_fixtures_2_3_and_12() {
    let s = setup().await;
    run_worker(&s.enricher).await;
    let e = &s.enricher;

    let queue = matching::review_list(&s.db, &["review"], "score", 50, 0).await.unwrap();
    assert_eq!(queue.len(), 2, "{queue:?}");

    // 2. Untagged Hollow Coast: two editions with the same tracks. Both are offered; the
    //    user picks the CD, which fixture 1 already plays.
    let untagged = album_by_folder(&s.db, "02 Untagged/The Lanterns - Hollow Coast").await;
    let cands = matching::candidates(&s.db, &untagged).await.unwrap();
    let cd = cands.iter().find(|c| c.source_id == fake_mbid("release:hollow-coast")).expect("CD candidate");
    assert!(cands.iter().any(|c| c.source_id == fake_mbid("release:hollow-coast-digital")), "{cands:?}");
    let out = review::accept(e, &untagged, &cd.id, None, now()).await.unwrap();
    let Outcome::Matched { release_id, .. } = out else { panic!("{out:?}") };
    let tagged = album_by_folder(&s.db, "01 Picard tagged/The Lanterns - Hollow Coast (2011)").await;
    assert_eq!(status(&s.db, &tagged).await.1.as_deref(), Some(release_id.as_str()));
    assert_eq!(status(&s.db, &untagged).await, ("matched".into(), Some(release_id.clone())));
    let links: i64 = sqlx::query_scalar(
        "SELECT COUNT(*) FROM file_track_link l JOIN audio_file f ON f.id = l.audio_file_id WHERE f.local_album_id = ?1",
    )
    .bind(&untagged)
    .fetch_one(&s.db.pool)
    .await
    .unwrap();
    assert_eq!(links, 8);
    golden("review-02-accepted", &album_json(&s.db, &s.root, &untagged).await);

    // 3. Manual search for Meridian shows all three editions with what tells them apart (the
    //    1998 edition is already a candidate through its tag MBID).
    let orig = album_by_folder(&s.db, "03 Editions/Vela Quartet - Meridian (1998)").await;
    let q = ManualQuery { title: Some("Meridian".into()), artist: Some("Vela Quartet".into()), ..Default::default() };
    let found = review::search(e, &orig, &q, now()).await.unwrap();
    let editions: Vec<serde_json::Value> = found
        .iter()
        .map(|c| {
            let s: serde_json::Value = serde_json::from_str(&c.summary).unwrap();
            serde_json::json!([s["date"], s["country"], s["disambiguation"], s["track_count"]])
        })
        .collect();
    assert_eq!(
        editions,
        [
            serde_json::json!(["1998-09-07", "GB", null, 6]),
            serde_json::json!(["2008-03-05", "JP", "Japan edition", 7]),
            serde_json::json!(["2018-10-12", "GB", "Deluxe Remaster", 9]),
        ]
    );
    // A pasted MusicBrainz URL finds exactly that release.
    let url = format!("https://musicbrainz.org/release/{}", fake_mbid("release:meridian-2008-jp"));
    let by_url = review::search(e, &orig, &ManualQuery { url: Some(url), ..Default::default() }, now()).await.unwrap();
    assert!(by_url.iter().any(|c| c.source_id == fake_mbid("release:meridian-2008-jp")));

    // 12. Lift: track 3 points at the Japanese edition. Accept "lift" and leave the bonus
    //     track missing; the user drags files explicitly.
    let lift = album_by_folder(&s.db, "12 Mismatched MBIDs/Kite Theory - Lift").await;
    let cands = matching::candidates(&s.db, &lift).await.unwrap();
    assert!(cands.iter().any(|c| c.source_id == fake_mbid("release:lift-japan")), "{cands:?}");
    let lift_cand = cands.iter().find(|c| c.source_id == fake_mbid("release:lift")).expect("lift candidate");
    let files = matching::album_files(&s.db, &lift).await.unwrap();
    let assignments: Vec<Assignment> =
        files.iter().enumerate().map(|(i, f)| Assignment { file_id: f.id.clone(), track: Some(i) }).collect();
    let out = review::accept(e, &lift, &lift_cand.id, Some(&assignments), now()).await.unwrap();
    assert!(matches!(out, Outcome::Matched { .. }), "{out:?}");
    let v = album_json(&s.db, &s.root, &lift).await;
    assert_eq!(v["by_user"], true);
    golden("review-12-accepted", &v);

    // REV-006: automatic matching (here after a rescan asks again) leaves user decisions alone.
    assert!(matching::request_match(&s.db, &lift, 0, now() + 1).await.unwrap());
    let rerun = run_worker(e).await;
    assert_eq!((rerun.matched, rerun.review, rerun.skipped), (0, 0, 1), "{rerun:?}");
    assert_eq!(status(&s.db, &lift).await.0, "matched");
    assert_eq!(album_json(&s.db, &s.root, &lift).await["by_user"], true);

    // "Rematch" hands the album back to automatic matching: its tags still disagree, so it
    // returns to the review queue.
    assert!(review::rematch(e, &lift, now() + 1).await.unwrap());
    let rerun = run_worker(e).await;
    assert_eq!(rerun.review, 1, "{rerun:?}");
    assert_eq!(status(&s.db, &lift).await.0, "review");
    let la = album_json(&s.db, &s.root, &lift).await;
    assert_eq!(la["by_user"], false);
    let lift_cand = matching::candidates(&s.db, &lift)
        .await
        .unwrap()
        .into_iter()
        .find(|c| c.source_id == fake_mbid("release:lift"))
        .unwrap();
    review::accept(e, &lift, &lift_cand.id, None, now()).await.unwrap();

    assert!(matching::review_list(&s.db, &["review"], "score", 50, 0).await.unwrap().is_empty());
}

#[tokio::test(flavor = "multi_thread")]
async fn overrides_and_hidden_credits_survive_a_forced_refresh() {
    let s = setup().await;
    run_worker(&s.enricher).await;
    let la = album_by_folder(&s.db, "01 Picard tagged/The Lanterns - Hollow Coast (2011)").await;
    let release_id = status(&s.db, &la).await.1.unwrap();
    let before = release_json(&s.db, &release_id).await;
    let track_ids: Vec<String> = sqlx::query_scalar(
        "SELECT t.id FROM track t JOIN medium m ON m.id = t.medium_id WHERE m.release_id = ?1 ORDER BY m.position, t.position",
    )
    .bind(&release_id)
    .fetch_all(&s.db.pool)
    .await
    .unwrap();

    pages::set_override(&s.db, "release", &release_id, "title", "Hollow Coast (My Copy)", None, now()).await.unwrap();
    pages::set_override(&s.db, "track", &track_ids[0], "title", "Tidewater (intro)", None, now()).await.unwrap();
    let credit = credits::release_credits(&s.db, &release_id)
        .await
        .unwrap()
        .into_iter()
        .find(|c| c.artist_name.as_deref() == Some("Tomas Vey"))
        .expect("mastering credit");
    assert!(credits::set_hidden(&s.db, &credit.id, true).await.unwrap());

    let out = review::refresh(&s.enricher, &la, now()).await.unwrap();
    assert!(matches!(out, Outcome::Matched { .. }), "{out:?}");
    assert_eq!(status(&s.db, &la).await.1.as_deref(), Some(release_id.as_str()), "release ID changed");
    let track_ids_after: Vec<String> = sqlx::query_scalar(
        "SELECT t.id FROM track t JOIN medium m ON m.id = t.medium_id WHERE m.release_id = ?1 ORDER BY m.position, t.position",
    )
    .bind(&release_id)
    .fetch_all(&s.db.pool)
    .await
    .unwrap();
    assert_eq!(track_ids, track_ids_after, "track IDs changed");
    let ov = pages::overrides_for(&s.db, "release", std::slice::from_ref(&release_id), "anyone").await.unwrap();
    assert_eq!(ov.len(), 1);
    let ov = pages::overrides_for(&s.db, "track", &track_ids, "anyone").await.unwrap();
    assert_eq!(ov.len(), 1);
    let hidden = credits::release_credits(&s.db, &release_id)
        .await
        .unwrap()
        .into_iter()
        .find(|c| c.artist_name.as_deref() == Some("Tomas Vey"))
        .expect("mastering credit after refresh");
    assert!(hidden.hidden, "hidden credit came back");
    assert_eq!(before, release_json(&s.db, &release_id).await, "refresh changed the release");
    // The refresh went to the network, not to the cache.
    assert!(s.world.requests().iter().filter(|r| r.contains(&fake_mbid("release:hollow-coast"))).count() >= 2);
}

#[tokio::test(flavor = "multi_thread")]
async fn offline_mode_keeps_tag_credits() {
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path().join("library");
    auxiox_fixtures::library::write_fixture_library(&root).unwrap();
    let db = auxiox_db::Db::open(&tmp.path().join("t.db")).await.unwrap();
    rescan(&db, &root, false).await;
    let world = Arc::new(WorldTransport::fixtures());
    let md = Metadata::new(settings(true), Some(tmp.path().join("cache")), world.clone());
    let e = Enricher::new(db.clone(), md, Options::default());
    let report = worker::run(&e, &|| false, &|_, _, _| {}).await.unwrap();
    assert!(report.stopped.is_some(), "{report:?}");
    assert!(world.requests().is_empty(), "offline mode made requests: {:?}", world.requests());

    // CR-009: the tag credits (PERFORMER, COMPOSER) stay on the album page.
    let la = album_by_folder(&db, "13 Discogs credits/June Hale - Slow Orbit").await;
    let (st, release_id) = status(&db, &la).await;
    assert_eq!(st, "unmatched");
    let v = release_json(&db, &release_id.unwrap()).await;
    golden("offline-13-tag-credits", &v["credits"]);
    let la = album_by_folder(&db, "14 Soundtrack and mix/Glass Harbor (Original Score)").await;
    let v = release_json(&db, &status(&db, &la).await.1.unwrap()).await;
    assert!(
        v["credits"].as_array().unwrap().iter().any(|c| c["name"] == "Oskar Bell" && c["role"] == "composer"),
        "{v:#}"
    );
    // Search works from the scan alone: people from tag credits, albums and tracks.
    for (q, kind, name) in [("oskar bell", "artist", "Oskar Bell"), ("slow orbit", "release_group", "Slow Orbit")] {
        let hits = auxiox_db::search::search(&db, &auxiox_db::search::parse(q), 5).await.unwrap();
        assert!(hits.iter().any(|h| h.entity_type == kind && h.name == name), "{q}: {hits:?}");
    }
    let _ = root;
}
