//! Shared setup: the fixture library scanned into a fresh database, and an enricher whose
//! metadata sources are the in-process fixture world.

#![allow(dead_code, clippy::type_complexity)]

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use auxiox_db::Db;
use auxiox_enrich::{Enricher, Options};
use auxiox_fixtures::world::WorldTransport;
use auxiox_metadata::{Metadata, Settings};
use auxiox_scanner::{ScanRequest, scan};
use serde_json::{Value, json};
use tempfile::TempDir;

pub struct Setup {
    pub tmp: TempDir,
    pub root: PathBuf,
    pub db: Db,
    pub enricher: Enricher,
    pub world: Arc<WorldTransport>,
}

pub fn settings(offline: bool) -> Settings {
    Settings {
        user_agent: "AuxioxTest/0 ( https://example.invalid )".into(),
        offline,
        discogs_token: Some("test-token".into()),
        listenbrainz_enabled: true,
        ..Default::default()
    }
}

pub async fn rescan(db: &Db, root: &Path, force: bool) {
    let progress = |_: &str, _: usize, _: usize| {};
    let req = ScanRequest { roots: vec![root.to_path_buf()], only: None, force };
    let report = scan(db, req, &progress).await.expect("scan");
    assert_eq!(report.read_errors, 0, "{:?}", report.errors);
}

pub async fn setup() -> Setup {
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path().join("library");
    auxiox_fixtures::library::write_fixture_library(&root).unwrap();
    let db = Db::open(&tmp.path().join("t.db")).await.unwrap();
    rescan(&db, &root, false).await;
    let world = Arc::new(WorldTransport::fixtures());
    let md = Metadata::new(settings(false), Some(tmp.path().join("cache")), world.clone());
    let enricher = Enricher::new(db.clone(), md, Options::default());
    Setup { tmp, root, db, enricher, world }
}

pub async fn run_worker(e: &Enricher) -> auxiox_enrich::worker::Report {
    let progress = |_: &str, _: i64, _: i64| {};
    auxiox_enrich::worker::run(e, &|| false, &progress).await.expect("worker")
}

/// local album ID by the last part of its folder.
pub async fn album_by_folder(db: &Db, folder_end: &str) -> String {
    let rows: Vec<(String, String)> =
        sqlx::query_as("SELECT id, folder FROM local_album").fetch_all(&db.pool).await.unwrap();
    let hits: Vec<&(String, String)> =
        rows.iter().filter(|(_, f)| f.replace('\\', "/").ends_with(folder_end)).collect();
    assert_eq!(hits.len(), 1, "folder {folder_end}: {rows:?}");
    hits[0].0.clone()
}

pub async fn status(db: &Db, local_album_id: &str) -> (String, Option<String>) {
    sqlx::query_as("SELECT match_status, release_id FROM local_album WHERE id = ?1")
        .bind(local_album_id)
        .fetch_one(&db.pool)
        .await
        .unwrap()
}

fn round(x: f64) -> f64 {
    (x * 1000.0).round() / 1000.0
}

/// A local album with its release, tracklist, file links and merged credits, with database
/// IDs replaced by names so it can be compared with a golden file.
pub async fn album_json(db: &Db, root: &Path, local_album_id: &str) -> Value {
    let la: (String, String, Option<f64>, Option<String>, Option<String>, bool) = sqlx::query_as(
        "SELECT folder, match_status, match_score, release_id, match_source, match_by_user FROM local_album WHERE id = ?1",
    )
    .bind(local_album_id)
    .fetch_one(&db.pool)
    .await
    .unwrap();
    let folder =
        Path::new(&la.0).strip_prefix(root).map(|p| p.to_string_lossy().replace('\\', "/")).unwrap_or(la.0.clone());
    let mut out = json!({
        "folder": folder, "status": la.1, "score": la.2.map(round), "source": la.4, "by_user": la.5,
    });
    let candidates: Vec<(String, String, f64)> = sqlx::query_as(
        "SELECT source, found_by, score FROM match_candidate WHERE local_album_id = ?1 ORDER BY score DESC, source_id",
    )
    .bind(local_album_id)
    .fetch_all(&db.pool)
    .await
    .unwrap();
    let summaries: Vec<String> = sqlx::query_scalar(
        "SELECT summary FROM match_candidate WHERE local_album_id = ?1 ORDER BY score DESC, source_id",
    )
    .bind(local_album_id)
    .fetch_all(&db.pool)
    .await
    .unwrap();
    out["candidates"] = Value::Array(
        candidates
            .iter()
            .zip(&summaries)
            .map(|((source, by, score), summary)| {
                let s: Value = serde_json::from_str(summary).unwrap_or_default();
                json!({
                    "source": source, "found_by": by, "score": round(*score),
                    "title": s["title"], "disambiguation": s["disambiguation"], "date": s["date"], "country": s["country"],
                    "formats": s["formats"], "track_count": s["track_count"],
                })
            })
            .collect(),
    );
    let Some(release_id) = la.3 else { return out };
    out["release"] = release_json(db, &release_id).await;
    let mut files = Vec::new();
    let rows: Vec<(String, Option<String>, Option<String>, Option<String>)> = sqlx::query_as(
        "SELECT f.path, t.number, l.link_source, f.match_flag FROM audio_file f
         LEFT JOIN file_track_link l ON l.audio_file_id = f.id LEFT JOIN track t ON t.id = l.track_id
         WHERE f.local_album_id = ?1 AND f.deleted_at IS NULL ORDER BY f.path",
    )
    .bind(local_album_id)
    .fetch_all(&db.pool)
    .await
    .unwrap();
    for (path, number, source, flag) in rows {
        let name = Path::new(&path).file_name().unwrap().to_string_lossy().into_owned();
        files.push(json!({ "file": name, "track": number, "link": source, "flag": flag }));
    }
    out["files"] = Value::Array(files);
    out
}

const RELEASE_CREDIT: &str = "SELECT group_concat(n.credited_as || n.join_phrase, '') FROM (SELECT acn.credited_as, acn.join_phrase
     FROM release x JOIN artist_credit_name acn ON acn.artist_credit_id = x.artist_credit_id WHERE x.id = ?1 ORDER BY acn.position) n";
const TRACK_CREDIT: &str = "SELECT group_concat(n.credited_as || n.join_phrase, '') FROM (SELECT acn.credited_as, acn.join_phrase
     FROM track x JOIN artist_credit_name acn ON acn.artist_credit_id = x.artist_credit_id WHERE x.id = ?1 ORDER BY acn.position) n";

pub async fn release_json(db: &Db, release_id: &str) -> Value {
    let r: (
        String,
        Option<String>,
        Option<String>,
        Option<String>,
        Option<String>,
        Option<String>,
        Option<String>,
        String,
        Option<String>,
        String,
        Option<i64>,
    ) = sqlx::query_as(
        "SELECT r.title, r.disambiguation, r.date, r.country, r.barcode, r.format, r.status, r.source, r.mbid,
                    r.release_group_id, r.discogs_release_id
             FROM release r WHERE r.id = ?1",
    )
    .bind(release_id)
    .fetch_one(&db.pool)
    .await
    .unwrap();
    let artist: Option<String> = sqlx::query_scalar(RELEASE_CREDIT).bind(release_id).fetch_one(&db.pool).await.unwrap();
    let rg: (String, Option<String>, String, Option<String>) =
        sqlx::query_as("SELECT title, primary_type, secondary_types, mbid FROM release_group WHERE id = ?1")
            .bind(&r.9)
            .fetch_one(&db.pool)
            .await
            .unwrap();
    let labels: Vec<(Option<String>, Option<String>)> = sqlx::query_as(
        "SELECT l.name, rl.catalog_number FROM release_label rl LEFT JOIN label l ON l.id = rl.label_id
         WHERE rl.release_id = ?1 ORDER BY rl.position",
    )
    .bind(release_id)
    .fetch_all(&db.pool)
    .await
    .unwrap();

    // Tracks, in order, as "disc-number" keys for credits.
    let tracks: Vec<(String, i64, String, String, Option<i64>, String, Option<String>)> = sqlx::query_as(
        "SELECT t.id, m.position, t.number, t.title, t.length_ms, t.artist_credit_id, m.format
         FROM track t JOIN medium m ON m.id = t.medium_id WHERE m.release_id = ?1 ORDER BY m.position, t.position",
    )
    .bind(release_id)
    .fetch_all(&db.pool)
    .await
    .unwrap();
    let mut key_of: BTreeMap<String, String> = BTreeMap::new();
    let mut media: BTreeMap<i64, Vec<Value>> = BTreeMap::new();
    for (id, disc, number, title, length, _credit, _format) in &tracks {
        key_of.insert(
            id.clone(),
            if tracks.iter().any(|t| t.1 != 1) { format!("{disc}-{number}") } else { number.clone() },
        );
        let artist: Option<String> = sqlx::query_scalar(TRACK_CREDIT).bind(id).fetch_one(&db.pool).await.unwrap();
        let files: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM file_track_link WHERE track_id = ?1")
            .bind(id)
            .fetch_one(&db.pool)
            .await
            .unwrap();
        media.entry(*disc).or_default().push(json!({
            "number": number, "title": title, "length_ms": length, "artist": artist, "files": files,
        }));
    }
    let formats: BTreeMap<i64, (Option<String>, Option<String>)> =
        sqlx::query_as::<_, (i64, Option<String>, Option<String>)>(
            "SELECT position, format, title FROM medium WHERE release_id = ?1",
        )
        .bind(release_id)
        .fetch_all(&db.pool)
        .await
        .unwrap()
        .into_iter()
        .map(|(p, f, t)| (p, (f, t)))
        .collect();

    let mut credits = Vec::new();
    for c in auxiox_db::credits::release_credits(db, release_id).await.unwrap() {
        let name = c.artist_name.or(c.label_name).or(c.place_name);
        let mut tracks: Vec<String> = c
            .track_ids
            .as_deref()
            .unwrap_or("")
            .split(',')
            .filter(|s| !s.is_empty())
            .filter_map(|t| key_of.get(t).cloned())
            .collect();
        tracks.sort_by_key(|k| tracks_order(&key_of, k));
        let sources: Vec<Value> = serde_json::from_str(&c.sources).unwrap_or_default();
        let mut kinds: Vec<String> = sources.iter().filter_map(|s| s["source"].as_str().map(String::from)).collect();
        kinds.sort();
        kinds.dedup();
        let attributes: Vec<String> = serde_json::from_str(&c.attributes).unwrap_or_default();
        credits.push(json!({
            "category": c.category, "role": c.role, "instrument": c.instrument, "name": name,
            "credited_as": c.credited_as, "attributes": attributes, "note": c.note, "tracks": tracks,
            "sources": kinds, "dates": [c.date_begin, c.date_end], "unresolved": c.unresolved_tracks,
        }));
    }
    let genres: Vec<(String, String, String)> = sqlx::query_as(
        "SELECT eg.entity_type, g.name, eg.source FROM entity_genre eg JOIN genre g ON g.id = eg.genre_id
         WHERE (eg.entity_type = 'release' AND eg.entity_id = ?1) OR (eg.entity_type = 'release_group' AND eg.entity_id = ?2)
         ORDER BY eg.entity_type, eg.weight DESC, g.name",
    )
    .bind(release_id)
    .bind(&r.9)
    .fetch_all(&db.pool)
    .await
    .unwrap();
    let images: Vec<(String, String)> = sqlx::query_as(
        "SELECT kind, source FROM image WHERE entity_type = 'release' AND entity_id = ?1 ORDER BY source, position, kind",
    )
    .bind(release_id)
    .fetch_all(&db.pool)
    .await
    .unwrap();
    json!({
        "title": r.0, "disambiguation": r.1, "date": r.2, "country": r.3, "barcode": r.4, "format": r.5,
        "status": r.6, "source": r.7, "has_mbid": r.8.is_some(), "discogs": r.10,
        "artist": artist,
        "release_group": { "title": rg.0, "primary_type": rg.1, "secondary_types": serde_json::from_str::<Value>(&rg.2).unwrap_or_default() },
        "labels": labels.iter().map(|(l, c)| json!([l, c])).collect::<Vec<_>>(),
        "media": formats.iter().map(|(p, (f, t))| json!({
            "position": p, "format": f, "title": t, "tracks": media.get(p).cloned().unwrap_or_default(),
        })).collect::<Vec<_>>(),
        "credits": credits,
        "genres": genres.iter().map(|(t, g, s)| format!("{t}: {g} ({s})")).collect::<Vec<_>>(),
        "images": images.iter().map(|(k, s)| format!("{k} ({s})")).collect::<Vec<_>>(),
    })
}

fn tracks_order(key_of: &BTreeMap<String, String>, k: &str) -> usize {
    let mut keys: Vec<&String> = key_of.values().collect();
    keys.sort_by_key(|s| {
        let parts: Vec<u32> =
            s.split('-').map(|p| p.trim_start_matches(|c: char| c.is_alphabetic()).parse().unwrap_or(0)).collect();
        (parts.first().copied().unwrap_or(0), parts.get(1).copied().unwrap_or(0), s.to_string())
    });
    keys.iter().position(|x| x.as_str() == k).unwrap_or(usize::MAX)
}

/// Compares with `tests/golden/<name>.json`; `AUXIOX_UPDATE_GOLDEN=1` writes it instead.
pub fn golden(name: &str, actual: &Value) {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/golden").join(format!("{name}.json"));
    let text = serde_json::to_string_pretty(actual).unwrap() + "\n";
    if std::env::var_os("AUXIOX_UPDATE_GOLDEN").is_some() || !path.exists() && std::env::var_os("CI").is_none() {
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(&path, &text).unwrap();
        return;
    }
    let expected = std::fs::read_to_string(&path)
        .unwrap_or_else(|_| panic!("missing golden file {}", path.display()))
        // A Windows checkout may have turned the line endings into CRLF.
        .replace("\r\n", "\n");
    if expected != text {
        let diff: Vec<String> = expected
            .lines()
            .zip(text.lines())
            .enumerate()
            .filter(|(_, (a, b))| a != b)
            .take(20)
            .map(|(i, (a, b))| format!("line {}:\n  - {a}\n  + {b}", i + 1))
            .collect();
        panic!(
            "golden {name} differs (AUXIOX_UPDATE_GOLDEN=1 to accept after review):\n{}\n(expected {} lines, got {})",
            diff.join("\n"),
            expected.lines().count(),
            text.lines().count()
        );
    }
}
