//! The M2 API through the real router: the fixture library scanned, matched and enriched with
//! the in-process fixture world, then read and changed the way the PWA does.

use std::path::PathBuf;
use std::sync::Arc;

use auxiox_api::metadata::MetadataState;
use auxiox_api::secrets::SecretBox;
use auxiox_api::{ApiConfig, AppState, BoxFuture, CookieSecure, FfmpegStatus, ServerControl, UpdateStatus};
use auxiox_db::Db;
use auxiox_enrich::{Enricher, Options};
use auxiox_fixtures::library::fake_mbid;
use auxiox_fixtures::world::WorldTransport;
use auxiox_metadata::{Metadata, Settings};
use auxiox_scanner::{ScanRequest, scan};
use axum::Router;
use axum::body::{Body, Bytes, to_bytes};
use axum::http::{HeaderMap, Method, Request, StatusCode, header};
use serde_json::{Value, json};
use tempfile::TempDir;
use tower::ServiceExt;

struct NoControl;

impl ServerControl for NoControl {
    fn wake_jobs(&self) {}
    fn ffmpeg(&self) -> Option<FfmpegStatus> {
        Some(FfmpegStatus { path: "ffmpeg".into(), version: None, error: Some("not found".into()) })
    }
    fn update_status(&self) -> UpdateStatus {
        unimplemented!("not used by these tests")
    }
    fn check_update(&self) -> BoxFuture<UpdateStatus> {
        unimplemented!("not used by these tests")
    }
    fn install_update(&self) -> BoxFuture<Result<UpdateStatus, String>> {
        unimplemented!("not used by these tests")
    }
}

struct Api {
    _tmp: TempDir,
    root: PathBuf,
    app: Router,
    token: String,
    db: Db,
}

struct Reply {
    status: StatusCode,
    headers: HeaderMap,
    body: Bytes,
}

impl Reply {
    fn json(&self) -> Value {
        serde_json::from_slice(&self.body).unwrap_or_else(|e| panic!("{e}: {}", String::from_utf8_lossy(&self.body)))
    }
    fn header(&self, name: header::HeaderName) -> &str {
        self.headers.get(name).and_then(|v| v.to_str().ok()).unwrap_or("")
    }
}

impl Api {
    async fn new() -> Api {
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path().join("library");
        auxiox_fixtures::library::write_fixture_library(&root).unwrap();
        let db = Db::open(&tmp.path().join("t.db")).await.unwrap();
        let progress = |_: &str, _: usize, _: usize| {};
        let report =
            scan(&db, ScanRequest { roots: vec![root.clone()], only: None, force: false }, &progress).await.unwrap();
        assert_eq!(report.read_errors, 0);

        let settings = Settings {
            user_agent: "AuxioxTest/0 ( https://example.invalid )".into(),
            discogs_token: Some("test-token".into()),
            listenbrainz_enabled: true,
            ..Default::default()
        };
        let md = Metadata::new(settings.clone(), Some(tmp.path().join("http")), Arc::new(WorldTransport::fixtures()));
        let enricher = Enricher::new(db.clone(), md, Options::default());
        let progress = |_: &str, _: i64, _: i64| {};
        auxiox_enrich::worker::run(&enricher, &|| false, &progress).await.unwrap();

        let secrets = SecretBox::load_or_create(&tmp.path().join("secret.key")).unwrap();
        let metadata = Arc::new(MetadataState::new(enricher, settings, secrets));
        metadata.reload().await.unwrap();
        let config = ApiConfig {
            cache_dir: tmp.path().join("cache"),
            cookie_secure: CookieSecure::Auto,
            library_paths: vec![root.to_string_lossy().into_owned()],
            watch: false,
            config_path: None,
        };
        let (events, _) = tokio::sync::broadcast::channel(64);
        let state = AppState::new(db.clone(), config, events, Arc::new(NoControl), metadata);
        let app = auxiox_api::router(state);

        let mut api = Api { _tmp: tmp, root, app, token: String::new(), db };
        let account = json!({ "username": "admin", "password": "correct horse battery", "display_name": "Admin" });
        assert_eq!(api.send(Method::POST, "/api/v1/auth/setup", Some(account), &[]).await.status, StatusCode::OK);
        let login = json!({ "username": "admin", "password": "correct horse battery", "issue_token": true });
        let r = api.send(Method::POST, "/api/v1/auth/login", Some(login), &[]).await;
        assert_eq!(r.status, StatusCode::OK, "{}", String::from_utf8_lossy(&r.body));
        api.token = r.json()["token"].as_str().unwrap().to_owned();
        api
    }

    async fn send(&self, method: Method, uri: &str, body: Option<Value>, headers: &[(&str, &str)]) -> Reply {
        let mut req = Request::builder().method(method).uri(uri);
        if !self.token.is_empty() {
            req = req.header(header::AUTHORIZATION, format!("Bearer {}", self.token));
        }
        for (k, v) in headers {
            req = req.header(*k, *v);
        }
        let req = match body {
            Some(b) => req.header(header::CONTENT_TYPE, "application/json").body(Body::from(b.to_string())),
            None => req.body(Body::empty()),
        }
        .unwrap();
        let res = self.app.clone().oneshot(req).await.unwrap();
        let status = res.status();
        let headers = res.headers().clone();
        let body = to_bytes(res.into_body(), 64 << 20).await.unwrap();
        Reply { status, headers, body }
    }

    async fn get(&self, uri: &str) -> Value {
        let r = self.send(Method::GET, uri, None, &[]).await;
        assert_eq!(r.status, StatusCode::OK, "GET {uri}: {}", String::from_utf8_lossy(&r.body));
        r.json()
    }

    async fn ok(&self, method: Method, uri: &str, body: Value) -> Value {
        let r = self.send(method.clone(), uri, Some(body), &[]).await;
        assert!(r.status.is_success(), "{method} {uri}: {} {}", r.status, String::from_utf8_lossy(&r.body));
        if r.body.is_empty() { Value::Null } else { r.json() }
    }

    /// A member account created by the admin, signed in, on the same server.
    async fn member(&self, username: &str) -> Api {
        let user = json!({ "username": username, "password": "another long password", "role": "member" });
        self.ok(Method::POST, "/api/v1/users", user).await;
        let login = json!({ "username": username, "password": "another long password", "issue_token": true });
        let token = self.ok(Method::POST, "/api/v1/auth/login", login).await["token"].as_str().unwrap().to_owned();
        Api {
            token,
            _tmp: tempfile::tempdir().unwrap(),
            root: self.root.clone(),
            app: self.app.clone(),
            db: self.db.clone(),
        }
    }

    /// The status of a request, with the body for failed assertions.
    async fn status(&self, method: Method, uri: &str, body: Option<Value>) -> (StatusCode, String) {
        let r = self.send(method, uri, body, &[]).await;
        (r.status, String::from_utf8_lossy(&r.body).into_owned())
    }

    /// The first search hit of a type.
    async fn find(&self, kind: &str, q: &str) -> Value {
        let res = self.get(&format!("/api/v1/search?q={}", q.replace(' ', "%20"))).await;
        res["groups"]
            .as_array()
            .unwrap()
            .iter()
            .find(|g| g["type"] == kind)
            .and_then(|g| g["hits"].get(0).cloned())
            .unwrap_or_else(|| panic!("no {kind} for {q}: {res}"))
    }
}

/// A field of every element (the elements themselves for an empty field name).
fn names(list: &Value, field: &str) -> Vec<String> {
    let pick = |v: &Value| if field.is_empty() { v.clone() } else { v[field].clone() };
    list.as_array().unwrap().iter().map(|v| pick(v).as_str().unwrap_or_default().to_owned()).collect()
}

#[tokio::test]
async fn stream_serves_the_original_with_ranges_and_validators() {
    let api = Api::new().await;
    let album = api.find("release_group", "hollow coast").await;
    let detail = api.get(&format!("/api/v1/library/release-groups/{}", album["id"].as_str().unwrap())).await;
    let release =
        api.get(&format!("/api/v1/library/releases/{}", detail["preferred_edition_id"].as_str().unwrap())).await;
    let file_id =
        release["media"][0]["tracks"][0]["files"][0]["id"].as_str().expect("first track has a file").to_owned();
    let uri = format!("/api/v1/stream/{file_id}");

    let full = api.send(Method::GET, &uri, None, &[("accept-encoding", "gzip, br")]).await;
    assert_eq!(full.status, StatusCode::OK);
    assert_eq!(full.header(header::CONTENT_TYPE), "audio/flac");
    assert_eq!(full.header(header::ACCEPT_RANGES), "bytes");
    assert_eq!(full.header(header::CONTENT_ENCODING), "", "audio must not be compressed");
    let len = full.body.len();
    assert_eq!(full.header(header::CONTENT_LENGTH), len.to_string());
    let on_disk = walk(&api.root).into_iter().find(|p| std::fs::read(p).ok().as_deref() == Some(&full.body[..]));
    assert!(on_disk.is_some(), "the body is one of the library's files, byte for byte");
    let etag = full.header(header::ETAG).to_owned();
    assert!(etag.starts_with('"') && etag.contains(&file_id), "{etag}");

    let part = api.send(Method::GET, &uri, None, &[("range", "bytes=4-13")]).await;
    assert_eq!(part.status, StatusCode::PARTIAL_CONTENT);
    assert_eq!(part.header(header::CONTENT_RANGE), format!("bytes 4-13/{len}"));
    assert_eq!(&part.body[..], &full.body[4..14]);
    let tail = api.send(Method::GET, &uri, None, &[("range", "bytes=-6")]).await;
    assert_eq!(&tail.body[..], &full.body[len - 6..]);

    let same = api.send(Method::GET, &uri, None, &[("range", "bytes=0-0"), ("if-range", &etag)]).await;
    assert_eq!((same.status, same.body.len()), (StatusCode::PARTIAL_CONTENT, 1));
    let changed = api.send(Method::GET, &uri, None, &[("range", "bytes=0-0"), ("if-range", "\"old\"")]).await;
    assert_eq!((changed.status, changed.body.len()), (StatusCode::OK, len));
    let cached = api.send(Method::GET, &uri, None, &[("if-none-match", &etag)]).await;
    assert_eq!((cached.status, cached.body.len()), (StatusCode::NOT_MODIFIED, 0));
    let past = api.send(Method::GET, &uri, None, &[("range", &format!("bytes={len}-"))]).await;
    assert_eq!(past.status, StatusCode::RANGE_NOT_SATISFIABLE);
    assert_eq!(past.header(header::CONTENT_RANGE), format!("bytes */{len}"));

    let head = api.send(Method::HEAD, &uri, None, &[]).await;
    assert_eq!((head.status, head.body.len()), (StatusCode::OK, 0));
    assert_eq!(head.header(header::CONTENT_LENGTH), len.to_string());

    assert_eq!(
        api.send(Method::GET, &format!("{uri}?profile=mp3-320"), None, &[]).await.status,
        StatusCode::BAD_REQUEST
    );
    assert_eq!(
        api.send(Method::GET, "/api/v1/stream/01JZZZZZZZZZZZZZZZZZZZZZZZ", None, &[]).await.status,
        StatusCode::NOT_FOUND
    );
    let anon = Api { token: String::new(), ..api };
    assert_eq!(anon.send(Method::GET, &uri, None, &[]).await.status, StatusCode::UNAUTHORIZED);
}

fn walk(dir: &std::path::Path) -> Vec<PathBuf> {
    let mut out = Vec::new();
    for e in std::fs::read_dir(dir).unwrap().flatten() {
        let p = e.path();
        if p.is_dir() { out.extend(walk(&p)) } else { out.push(p) }
    }
    out
}

#[tokio::test]
async fn album_page_has_every_section() {
    let api = Api::new().await;
    let hit = api.find("release_group", "hollow coast").await;
    let album = api.get(&format!("/api/v1/library/release-groups/{}", hit["id"].as_str().unwrap())).await;
    assert_eq!(album["title"], "Hollow Coast");
    assert_eq!(names(&album["artist_credit"], "name"), ["The Lanterns"]);
    // Other editions: the CD in the library and the digital edition that is not.
    let editions = album["editions"].as_array().unwrap();
    assert!(editions.iter().any(|e| e["in_library"] == true), "{editions:?}");
    assert!(editions.iter().any(|e| e["in_library"] == false), "{editions:?}");
    let cd = editions.iter().find(|e| e["in_library"] == true).unwrap();
    assert!(cd["labels"][0]["id"].is_string(), "edition labels link to the label page: {cd}");
    let genres = names(&album["genres"], "");
    let mut unique = genres.clone();
    unique.dedup();
    assert_eq!(genres, unique, "a genre from two sources is listed once");
    // About, genres and tags, listener data, links, more by this artist.
    let about = &album["about"];
    let description = &about["descriptions"][0];
    assert!(description["text"].as_str().is_some_and(|t| !t.is_empty()), "{about}");
    assert!(description["license"].as_str().is_some_and(|l| l.contains("CC BY-SA")), "{description}");
    assert!(!about["genres"].as_array().unwrap().is_empty(), "{about}");
    assert!(!about["tags"].as_array().unwrap().is_empty(), "{about}");
    assert!(!about["listeners"].as_array().unwrap().is_empty(), "{about}");
    let links = names(&about["links"], "kind");
    assert!(links.iter().any(|k| k == "musicbrainz"), "{links:?}");

    let release =
        api.get(&format!("/api/v1/library/releases/{}", album["preferred_edition_id"].as_str().unwrap())).await;
    // Tracklist by medium, with files.
    let tracks = release["media"][0]["tracks"].as_array().unwrap();
    assert_eq!(tracks.len(), 8);
    assert!(tracks.iter().all(|t| t["files"].as_array().is_some_and(|f| !f.is_empty())), "{tracks:?}");
    // Release facts and Discogs extras.
    assert!(release["labels"].as_array().is_some_and(|l| !l.is_empty()), "{release}");
    assert!(release["barcode"].is_string() && release["date"].is_string(), "{release}");
    assert!(release["discogs"].is_object(), "{}", release["discogs"]);
    // Liner notes: grouped by category, partial credits carry their track numbers.
    let credits = release["credits"].as_array().unwrap();
    assert!(!credits.is_empty());
    let bass = credits
        .iter()
        .find(|c| c["name"] == "Mae Lund" && c["instrument"] == "bass guitar")
        .unwrap_or_else(|| panic!("{credits:?}"));
    assert_eq!(bass["track_numbers"], json!(["1", "2", "3"]));
    assert!(bass["sources"].as_array().is_some_and(|s| s.len() == 2), "{bass}");
    // Images (folder art and Cover Art Archive), local matches for "Fix match".
    assert!(!release["images"].as_array().unwrap().is_empty());
    assert!(!release["matches"].as_array().unwrap().is_empty());
}

#[tokio::test]
async fn person_credits_play_all() {
    let api = Api::new().await;
    // The band photo comes from Wikimedia Commons, through the server.
    let band = api.find("artist", "the lanterns").await;
    let band = api.get(&format!("/api/v1/library/artists/{}", band["id"].as_str().unwrap())).await;
    let photo = band["about"]["image_id"].as_str().unwrap_or_else(|| panic!("{}", band["about"]));
    let r = api.send(Method::GET, &format!("/api/v1/images/{photo}?size=256"), None, &[]).await;
    assert_eq!((r.status, r.header(header::CONTENT_TYPE)), (StatusCode::OK, "image/jpeg"));
    let image = &band["about"]["image"];
    assert!(image["attribution"].as_str().is_some_and(|a| a.contains("Example Photographer")), "{image}");
    assert_eq!(image["license"], "CC BY-SA 4.0");

    // Case, diacritics and punctuation inside names are all optional (SRCH-002).
    assert_eq!(api.find("artist", "acdc").await["name"], "AC/DC");

    let mae = api.find("artist", "mae lund").await;
    let id = mae["id"].as_str().unwrap();
    let person = api.get(&format!("/api/v1/library/artists/{id}")).await;
    assert!(!person["about"]["member_of"].as_array().unwrap().is_empty(), "{}", person["about"]);
    let credits = api.get(&format!("/api/v1/library/artists/{id}/credits")).await;
    let roles: Vec<&str> = credits.as_array().unwrap().iter().filter_map(|c| c["role"].as_str()).collect();
    assert!(roles.contains(&"performer") && roles.contains(&"composer"), "{roles:?}");

    let bass =
        api.get(&format!("/api/v1/library/artists/{id}/credits/tracks?role=performer&instrument=bass%20guitar")).await;
    assert_eq!(names(&bass, "title"), ["Tidewater", "Salt in the Lamps", "Breakwater Hymn"]);
    assert!(bass[0]["album_id"].as_str().is_some_and(|a| !a.is_empty()) && bass[0]["release_title"] == "Hollow Coast");
    // Every track can be played, and says what its file is (the player's quality line).
    for t in bass.as_array().unwrap() {
        let file = t["file_id"].as_str().expect("playable");
        assert_eq!(t["file"]["id"], file);
        assert_eq!((t["file"]["codec"].as_str(), t["file"]["lossless"].as_bool()), (Some("flac"), Some(true)));
        assert!(t["file"]["sample_rate"].as_i64().is_some_and(|r| r > 0), "{t}");
        let r = api.send(Method::GET, &format!("/api/v1/stream/{file}"), None, &[("range", "bytes=0-3")]).await;
        assert_eq!(r.status, StatusCode::PARTIAL_CONTENT);
    }
    let composed = api.get(&format!("/api/v1/library/artists/{id}/credits/tracks?role=composer")).await;
    assert_eq!(names(&composed, "title"), ["Cormorant"]);
    let works = api.get(&format!("/api/v1/library/artists/{id}/works")).await;
    assert!(!works.as_array().unwrap().is_empty());
}

#[tokio::test]
async fn admin_sees_ffmpeg_and_failed_analyses() {
    let api = Api::new().await;
    let lib = api.get("/api/v1/admin/library").await;
    assert_eq!(lib["ffmpeg"], json!({ "path": "ffmpeg", "version": null, "error": "not found" }));
    assert_eq!(lib["analysis_failures"], json!([]));

    let err = "decoder: unsupported audio codec; ffmpeg fallback failed: cannot run ffmpeg";
    sqlx::query(
        "UPDATE audio_file SET analysis_error = ?1 WHERE id IN (SELECT id FROM audio_file ORDER BY id LIMIT 3)",
    )
    .bind(err)
    .execute(&api.db.pool)
    .await
    .unwrap();
    sqlx::query(
        "UPDATE audio_file SET analysis_error = 'ffmpeg exited with exit status: 1'
                 WHERE id = (SELECT id FROM audio_file ORDER BY id DESC LIMIT 1)",
    )
    .execute(&api.db.pool)
    .await
    .unwrap();
    let lib = api.get("/api/v1/admin/library").await;
    let failures = lib["analysis_failures"].as_array().unwrap();
    let summary: Vec<_> =
        failures.iter().map(|f| (f["error"].as_str().unwrap(), f["files"].as_i64().unwrap())).collect();
    assert_eq!(summary, [(err, 3), ("ffmpeg exited with exit status: 1", 1)]);
    // Each error lists its files, by path.
    let paths = names(&failures[0]["paths"], "");
    assert_eq!(paths.len(), 3);
    assert!(paths.is_sorted() && paths.iter().all(|p| p.ends_with(".flac")), "{paths:?}");
}

#[tokio::test]
async fn tracks_take_tempo_and_key_from_any_copy() {
    let api = Api::new().await;
    // The untagged copy of Tidewater (fixture 2) joins fixture 1's track, as accepting its
    // review does, and is the better file: the track keeps the tagger's tempo and key.
    let id = |sql: &'static str| {
        let pool = api.db.pool.clone();
        async move { sqlx::query_scalar::<_, String>(sql).fetch_one(&pool).await.unwrap() }
    };
    let copy = id("SELECT id FROM audio_file WHERE path LIKE '%02 Untagged%Tidewater%'").await;
    let track = id("SELECT l.track_id FROM file_track_link l JOIN audio_file f ON f.id = l.audio_file_id
                    WHERE f.path LIKE '%01 Picard tagged%Tidewater%'")
    .await;
    sqlx::query("UPDATE file_track_link SET track_id = ?1 WHERE audio_file_id = ?2")
        .bind(&track)
        .bind(&copy)
        .execute(&api.db.pool)
        .await
        .unwrap();
    sqlx::query("UPDATE audio_file SET sample_rate = 96000 WHERE id = ?1")
        .bind(&copy)
        .execute(&api.db.pool)
        .await
        .unwrap();

    let in_8a = api.get("/api/v1/library/tracks?key=8A").await;
    let tide = in_8a["items"].as_array().unwrap().iter().find(|t| t["id"] == json!(track)).expect("Tidewater in 8A");
    assert_eq!(tide["file"]["id"], json!(copy), "plays the better copy");
    assert_eq!(
        (tide["file"]["key"]["camelot"].as_str(), tide["file"]["tempo"]["bpm"].as_f64()),
        (Some("8A"), Some(124.0))
    );
    assert_eq!(tide["file"]["tempo"]["source"], "tags");

    // The album page shows the copy with the same values, and so does the player.
    let album = api.get(&format!("/api/v1/library/releases/{}", tide["release_id"].as_str().unwrap())).await;
    let copy_info = album["media"]
        .as_array()
        .unwrap()
        .iter()
        .flat_map(|m| m["tracks"].as_array().unwrap())
        .flat_map(|t| t["files"].as_array().unwrap())
        .find(|f| f["id"] == json!(copy))
        .expect("the copy on the album page");
    assert_eq!((copy_info["key"]["camelot"].as_str(), copy_info["tempo"]["bpm"].as_f64()), (Some("8A"), Some(124.0)));
    let tech = auxiox_db::browse::file_tech(&api.db, &copy).await.unwrap().unwrap();
    assert_eq!((tech.tag_bpm, tech.tag_key), (Some(124.0), Some(21)));
}

#[tokio::test]
async fn tracks_sort_and_filter_by_tempo_and_key() {
    let api = Api::new().await;
    let all = api.get("/api/v1/library/tracks?limit=500").await;
    let items = all["items"].as_array().unwrap();
    // Nothing is analysed yet; only fixture 1 carries a tagger's tempo and key.
    let tagged: Vec<&Value> = items.iter().filter(|t| !t["file"]["tempo"].is_null()).collect();
    assert_eq!(tagged.len(), 8);
    assert!(tagged.iter().all(|t| t["release_title"] == "Hollow Coast" && t["file"]["tempo"]["source"] == "tags"));
    let tide = tagged.iter().find(|t| t["title"] == "Tidewater").unwrap();
    assert_eq!((tide["file"]["tempo"]["bpm"].as_f64(), &tide["file"]["key"]["camelot"]), (Some(124.0), &json!("8A")));
    let cormorant = tagged.iter().find(|t| t["title"] == "Cormorant").unwrap();
    assert_eq!(
        (cormorant["file"]["tempo"]["bpm"].as_f64(), &cormorant["file"]["key"]["camelot"]),
        (Some(118.5), &json!("9A"))
    );
    assert!(tagged.iter().find(|t| t["title"] == "Hollow Coast").unwrap()["file"]["key"].is_null());
    // From here on, only the values set below.
    sqlx::query("UPDATE audio_file SET tag_bpm = NULL, tag_key = NULL").execute(&api.db.pool).await.unwrap();
    let title = |i: usize| items[i]["title"].as_str().unwrap().to_owned();
    // Detected tempo and key on four files; the third also has tagged values, which win.
    let set = [
        (0, 128.0, 21, None, None),            // 8A, A minor
        (1, 92.4, 0, None, None),              // 8B, C major: relative of 8A
        (2, 100.0, 16, Some(140.0), Some(14)), // tags: 7A, D minor: one step from 8A
        (3, 120.0, 4, None, None),             // 12B, E major: no match for 8A
    ];
    for (i, bpm, key, tag_bpm, tag_key) in set {
        sqlx::query("UPDATE audio_file SET bpm = ?1, musical_key = ?2, tag_bpm = ?3, tag_key = ?4 WHERE id = ?5")
            .bind(bpm)
            .bind(key)
            .bind(tag_bpm)
            .bind(tag_key)
            .bind(items[i]["file"]["id"].as_str().unwrap())
            .execute(&api.db.pool)
            .await
            .unwrap();
    }
    let titles = |v: &Value| names(&v["items"], "title");

    let by_bpm = api.get("/api/v1/library/tracks?sort=bpm&limit=500").await;
    assert_eq!(titles(&by_bpm)[..4], [title(1), title(3), title(0), title(2)]);
    let tagged = &by_bpm["items"][3]["file"];
    assert_eq!((tagged["tempo"]["bpm"].as_f64(), tagged["tempo"]["source"].as_str()), (Some(140.0), Some("tags")));
    assert_eq!(tagged["key"]["camelot"], "7A");
    assert_eq!((tagged["key"]["name"].as_str(), tagged["key"]["source"].as_str()), (Some("D minor"), Some("tags")));
    assert_eq!(by_bpm["items"][0]["file"]["key"]["open_key"], "1d");
    assert_eq!(by_bpm["items"][0]["file"]["tempo"]["source"], "analysis");

    // Pages continue in tempo order.
    let first = api.get("/api/v1/library/tracks?sort=bpm&limit=2").await;
    let cursor = first["next_cursor"].as_str().unwrap();
    let second = api.get(&format!("/api/v1/library/tracks?sort=bpm&limit=2&cursor={cursor}")).await;
    assert_eq!([titles(&first), titles(&second)].concat(), [title(1), title(3), title(0), title(2)]);

    let by_key = api.get("/api/v1/library/tracks?sort=key&limit=500").await;
    assert_eq!(titles(&by_key)[..4], [title(2), title(0), title(1), title(3)]);

    assert_eq!(titles(&api.get("/api/v1/library/tracks?key=8A").await), [title(0)]);
    let mut mixes = titles(&api.get("/api/v1/library/tracks?key=Am&mix=true&sort=bpm").await);
    assert_eq!(mixes, [title(1), title(0), title(2)]);
    mixes = titles(&api.get("/api/v1/library/tracks?bpm_min=100&bpm_max=130&sort=bpm").await);
    assert_eq!(mixes, [title(3), title(0)]);
    let r = api.send(Method::GET, "/api/v1/library/tracks?key=H%23m", None, &[]).await;
    assert_eq!(r.status, StatusCode::BAD_REQUEST);

    // The album page and the player's file details carry the same values.
    let album = api.get(&format!("/api/v1/library/releases/{}", items[0]["release_id"].as_str().unwrap())).await;
    let files: Vec<&Value> = album["media"]
        .as_array()
        .unwrap()
        .iter()
        .flat_map(|m| m["tracks"].as_array().unwrap())
        .flat_map(|t| t["files"].as_array().unwrap())
        .filter(|f| f["id"] == items[0]["file"]["id"])
        .collect();
    assert_eq!(files[0]["key"]["camelot"], "8A");
    assert_eq!(files[0]["tempo"]["bpm"].as_f64(), Some(128.0));
}

#[tokio::test]
async fn review_accept_and_overrides_survive_refresh() {
    let api = Api::new().await;
    let page = api.get("/api/v1/review").await;
    assert_eq!(page["progress"]["text"], "Matched 13 of 23 editions");
    let items = page["items"].as_array().unwrap();
    assert_eq!(items.len(), 2, "{items:?}");
    let untagged = items.iter().find(|i| i["folder"].as_str().unwrap().contains("02 Untagged")).unwrap();
    let id = untagged["id"].as_str().unwrap();
    let detail = api.get(&format!("/api/v1/review/{id}")).await;
    assert_eq!(detail["files"].as_array().unwrap().len(), 8);
    let cd = detail["candidates"]
        .as_array()
        .unwrap()
        .iter()
        .find(|c| c["source_id"] == fake_mbid("release:hollow-coast").as_str())
        .unwrap_or_else(|| panic!("{}", detail["candidates"]));
    assert!(!cd["parts"].as_array().unwrap().is_empty() && !cd["alignment"].as_array().unwrap().is_empty());
    // Candidate covers are served by this server, never linked from the Cover Art Archive.
    let cover = cd["cover_url"].as_str().unwrap_or_else(|| panic!("{cd}"));
    assert!(cover.starts_with("/api/v1/review/"), "{cover}");
    let r = api.send(Method::GET, cover, None, &[]).await;
    assert_eq!((r.status, r.header(header::CONTENT_TYPE)), (StatusCode::OK, "image/jpeg"));
    let other = format!(
        "/api/v1/review/{}/candidates/{}/cover",
        items[1 - items.iter().position(|i| i["id"] == id).unwrap()]["id"].as_str().unwrap(),
        cd["id"].as_str().unwrap()
    );
    assert_eq!(
        api.send(Method::GET, &other, None, &[]).await.status,
        StatusCode::NOT_FOUND,
        "candidate of another album"
    );
    let result =
        api.ok(Method::POST, &format!("/api/v1/review/{id}/accept"), json!({ "candidate_id": cd["id"] })).await;
    let release_id = result["release_id"].as_str().unwrap_or_else(|| panic!("{result}")).to_owned();
    let after = api.get("/api/v1/review").await;
    assert_eq!(after["items"].as_array().unwrap().len(), 1);
    // Search follows the decision at once: the tag-only album is gone, its tracks lead to the
    // matched album.
    let res = api.get("/api/v1/search?q=hollow%20coast").await;
    for group in res["groups"].as_array().unwrap() {
        for hit in group["hits"].as_array().unwrap() {
            match group["type"].as_str().unwrap() {
                "release_group" => {
                    let r = api
                        .send(
                            Method::GET,
                            &format!("/api/v1/library/release-groups/{}", hit["id"].as_str().unwrap()),
                            None,
                            &[],
                        )
                        .await;
                    assert_eq!(r.status, StatusCode::OK, "stale album hit {hit}");
                }
                "track" => assert!(hit["album_id"].is_string(), "stale track hit {hit}"),
                _ => {}
            }
        }
    }

    // An override and a hidden credit, then a forced refresh from the sources.
    let uri = format!("/api/v1/library/releases/{release_id}");
    let before = api.get(&uri).await;
    let field = json!({ "entity_type": "release", "entity_id": release_id, "field": "title", "value": "Hollow Coast (my copy)" });
    api.ok(Method::PUT, "/api/v1/library/overrides", field).await;
    let hidden = before["credits"].as_array().unwrap().iter().find(|c| c["name"] == "Tomas Vey").unwrap()["id"].clone();
    api.ok(Method::PATCH, &format!("/api/v1/library/credits/{}", hidden.as_str().unwrap()), json!({ "hidden": true }))
        .await;
    api.ok(Method::POST, &format!("{uri}/refresh"), json!({})).await;

    let refreshed = api.get(&uri).await;
    assert_eq!(refreshed["title"], "Hollow Coast (my copy)");
    // Admins still see a hidden credit, marked, so that they can show it again.
    let vey: Vec<&Value> =
        refreshed["credits"].as_array().unwrap().iter().filter(|c| c["name"] == "Tomas Vey").collect();
    assert_eq!(vey.len(), 1);
    assert_eq!(vey[0]["hidden"], true);
    // Everyone else does not see it at all.
    let user = json!({ "username": "guest", "password": "another long password", "role": "member" });
    api.ok(Method::POST, "/api/v1/users", user).await;
    let login = json!({ "username": "guest", "password": "another long password", "issue_token": true });
    let token = api.ok(Method::POST, "/api/v1/auth/login", login).await["token"].as_str().unwrap().to_owned();
    let guest = Api {
        token,
        _tmp: tempfile::tempdir().unwrap(),
        root: api.root.clone(),
        app: api.app.clone(),
        db: api.db.clone(),
    };
    let seen = guest.get(&uri).await;
    assert!(seen["credits"].as_array().unwrap().iter().all(|c| c["name"] != "Tomas Vey"));
    assert_eq!(seen["title"], "Hollow Coast", "the override was the admin's own");
    assert_eq!(refreshed["overrides"].as_array().unwrap().len(), 1, "{}", refreshed["overrides"]);
    let key = format!("/api/v1/library/overrides?entity_type=release&entity_id={release_id}&field=title");
    let r = api.send(Method::DELETE, &key, None, &[]).await;
    assert!(r.status.is_success(), "{}", String::from_utf8_lossy(&r.body));
    assert_eq!(api.get(&uri).await["title"], "Hollow Coast");
}

// ---------------------------------------------------------------------------------------
// Playlists (AUTH-007)
// ---------------------------------------------------------------------------------------

/// The track and file of a fixture file: the one under a folder matching `folder_like` whose
/// file name ends in " {title}" ("01 Tidewater.flac", "01 - Tidewater.flac"). Exactly one must
/// match, whatever the path separator.
async fn fixture_track(api: &Api, folder_like: &str, title: &str) -> (String, String) {
    let rows: Vec<(String, String, String)> = sqlx::query_as(
        "SELECT l.track_id, f.id, f.path FROM file_track_link l JOIN audio_file f ON f.id = l.audio_file_id
         WHERE f.path LIKE ?1 AND f.deleted_at IS NULL",
    )
    .bind(folder_like)
    .fetch_all(&api.db.pool)
    .await
    .unwrap();
    let name = |path: &str| path.rsplit(['/', '\\']).next().unwrap_or_default().to_owned();
    let found: Vec<_> = rows
        .into_iter()
        .filter(|(_, _, path)| {
            let file = name(path);
            file.rsplit_once('.').is_some_and(|(stem, _)| stem.ends_with(&format!(" {title}")))
        })
        .collect();
    assert_eq!(found.len(), 1, "{folder_like} {title}: {found:?}");
    let (track, file, _) = found.into_iter().next().unwrap();
    (track, file)
}

/// Tracks of Hollow Coast (fixture 1), by title.
async fn hollow_coast(api: &Api, title: &str) -> String {
    fixture_track(api, "%01 Picard tagged%", title).await.0
}

fn refs(track_ids: &[&str]) -> Value {
    Value::Array(track_ids.iter().map(|t| json!({ "track_id": t })).collect())
}

fn titles(playlist: &Value) -> Vec<String> {
    names(&playlist["items"], "title")
}

fn item_ids(playlist: &Value) -> Vec<String> {
    names(&playlist["items"], "item_id")
}

#[tokio::test]
async fn playlists_are_created_listed_renamed_and_deleted() {
    let api = Api::new().await;
    let (tide, salt, hymn) = (
        hollow_coast(&api, "Tidewater").await,
        hollow_coast(&api, "Salt in the Lamps").await,
        hollow_coast(&api, "Breakwater Hymn").await,
    );
    // "Save these tracks as a playlist".
    let body = json!({ "name": "  Coastal  ", "description": "Sunday morning", "items": refs(&[&tide, &salt, &hymn]) });
    let r = api.send(Method::POST, "/api/v1/playlists", Some(body), &[]).await;
    assert_eq!(r.status, StatusCode::CREATED, "{}", String::from_utf8_lossy(&r.body));
    let created = r.json();
    let id = created["id"].as_str().unwrap().to_owned();
    assert_eq!(created["name"], "Coastal", "names are trimmed");
    assert_eq!((created["sharing"].as_str(), created["is_owner"].as_bool()), (Some("private"), Some(true)));
    assert_eq!((created["can_edit"].as_bool(), created["track_count"].as_i64()), (Some(true), Some(3)));
    assert_eq!(created["missing_count"], 0);
    assert_eq!(created["owner"]["display_name"], "Admin");
    assert_eq!(created["duration_ms"].as_i64(), Some(214_000 + 187_000 + 263_000), "{created}");
    let covers = created["cover_image_ids"].as_array().unwrap();
    assert_eq!(covers.len(), 1, "three tracks of one album make one cover: {created}");

    let uri = format!("/api/v1/playlists/{id}");
    let detail = api.get(&uri).await;
    assert_eq!(titles(&detail), ["Tidewater", "Salt in the Lamps", "Breakwater Hymn"]);
    assert_eq!(detail["cover_image_ids"], created["cover_image_ids"]);
    let first = &detail["items"][0];
    assert_eq!((first["position"].as_i64(), first["missing"].as_bool()), (Some(0), Some(false)));
    assert_eq!(first["added_by_name"], "Admin");
    assert_eq!(first["artist_credit"], "The Lanterns");
    // The same playable track as everywhere else, with its file's format, tempo and key.
    let track = &first["track"];
    assert_eq!(track["track_id"], json!(tide));
    assert_eq!(track["release_title"], "Hollow Coast");
    assert!(track["album_id"].as_str().is_some_and(|a| !a.is_empty()), "{track}");
    assert_eq!(track["file"]["id"], track["file_id"]);
    assert_eq!(
        (track["file"]["key"]["camelot"].as_str(), track["file"]["tempo"]["bpm"].as_f64()),
        (Some("8A"), Some(124.0))
    );

    // Listed, then renamed; every change moves `updated_at` on.
    let list = api.get("/api/v1/playlists").await;
    assert_eq!(names(&list, "id"), std::slice::from_ref(&id));
    let renamed = api.ok(Method::PATCH, &uri, json!({ "name": "Coast", "sharing": "read", "description": "" })).await;
    assert_eq!((renamed["name"].as_str(), renamed["sharing"].as_str()), (Some("Coast"), Some("read")));
    assert!(renamed["description"].is_null(), "an empty description removes it");
    assert!(renamed["updated_at"].as_str() > created["updated_at"].as_str(), "{renamed}");
    let kept = api.ok(Method::PATCH, &uri, json!({ "description": "Waves" })).await;
    assert_eq!((kept["name"].as_str(), kept["description"].as_str()), (Some("Coast"), Some("Waves")));

    // Bad input names what is wrong.
    for (body, needle) in [
        (json!({ "name": "   " }), "name"),
        (json!({ "name": "x".repeat(201) }), "200"),
        (json!({ "name": "x", "items": [{ "track_id": "01JNOSUCHTRACK000000000000" }] }), "01JNOSUCHTRACK000000000000"),
        (
            json!({ "name": "x", "items": [{ "track_id": tide, "file_id": "01JNOSUCHFILE0000000000000" }] }),
            "01JNOSUCHFILE0000000000000",
        ),
        (json!({ "name": "x", "items": [{ "track_id": tide, "item_id": "../x" }] }), "item ID"),
    ] {
        let (status, text) = api.status(Method::POST, "/api/v1/playlists", Some(body)).await;
        assert_eq!(status, StatusCode::BAD_REQUEST, "{text}");
        assert!(text.contains(needle), "{needle}: {text}");
    }
    let other_file = fixture_track(&api, "%01 Picard tagged%", "Cormorant").await.1;
    let (status, text) = api
        .status(
            Method::POST,
            "/api/v1/playlists",
            Some(json!({ "name": "x", "items": [{ "track_id": tide, "file_id": other_file }] })),
        )
        .await;
    assert_eq!(status, StatusCode::BAD_REQUEST, "a file of another track: {text}");
    assert_eq!(api.status(Method::PATCH, &uri, Some(json!({ "name": "" }))).await.0, StatusCode::BAD_REQUEST);

    assert_eq!(api.status(Method::DELETE, &uri, None).await.0, StatusCode::NO_CONTENT);
    assert_eq!(api.status(Method::GET, &uri, None).await.0, StatusCode::NOT_FOUND);
    assert_eq!(api.get("/api/v1/playlists").await, json!([]));
}

#[tokio::test]
async fn playlist_items_are_added_removed_and_reordered() {
    let api = Api::new().await;
    let mut t = Vec::new();
    for title in ["Tidewater", "Salt in the Lamps", "Breakwater Hymn", "Low Tide Radio", "Cormorant"] {
        t.push(hollow_coast(&api, title).await);
    }
    let created =
        api.ok(Method::POST, "/api/v1/playlists", json!({ "name": "Mix", "items": refs(&[&t[0], &t[1]]) })).await;
    let uri = format!("/api/v1/playlists/{}", created["id"].as_str().unwrap());
    let items = format!("{uri}/items");

    // Where tracks are already: only playlists that hold some, with how many.
    let holding =
        api.ok(Method::POST, "/api/v1/playlists/containing", json!({ "track_ids": [&t[0], &t[1], &t[2]] })).await;
    assert_eq!(holding, json!([{ "playlist_id": created["id"], "tracks": 2 }]));
    let none = api.ok(Method::POST, "/api/v1/playlists/containing", json!({ "track_ids": [&t[4]] })).await;
    assert_eq!(none, json!([]));

    // At the end, then at a position.
    let r = api.ok(Method::POST, &items, json!({ "items": refs(&[&t[2]]) })).await;
    assert_eq!((r["added"].as_i64(), r["skipped_duplicates"].as_i64()), (Some(1), Some(0)));
    assert_eq!(r["playlist"]["track_count"], 3);
    let r = api.ok(Method::POST, &items, json!({ "items": refs(&[&t[3], &t[4]]), "position": 1 })).await;
    assert_eq!(r["added"], 2);
    let p = api.get(&uri).await;
    assert_eq!(titles(&p), ["Tidewater", "Low Tide Radio", "Cormorant", "Salt in the Lamps", "Breakwater Hymn"]);
    let positions: Vec<i64> = p["items"].as_array().unwrap().iter().map(|i| i["position"].as_i64().unwrap()).collect();
    assert_eq!(positions, [0, 1, 2, 3, 4]);
    // Past the end appends; a negative position is refused.
    let r = api.ok(Method::POST, &items, json!({ "items": refs(&[&t[0]]), "position": 99 })).await;
    assert_eq!(r["added"], 1, "duplicates are allowed by default");
    assert_eq!(
        api.status(Method::POST, &items, Some(json!({ "items": refs(&[&t[0]]), "position": -1 }))).await.0,
        StatusCode::BAD_REQUEST
    );
    assert_eq!(api.status(Method::POST, &items, Some(json!({ "items": [] }))).await.0, StatusCode::BAD_REQUEST);

    // Duplicates left out when asked, also within one request.
    let r =
        api.ok(Method::POST, &items, json!({ "items": refs(&[&t[1], &t[2], &t[3]]), "allow_duplicates": false })).await;
    assert_eq!((r["added"].as_i64(), r["skipped_duplicates"].as_i64()), (Some(0), Some(3)));
    let hc = hollow_coast(&api, "Hollow Coast").await;
    let r = api.ok(Method::POST, &items, json!({ "items": refs(&[&hc, &hc]), "allow_duplicates": false })).await;
    assert_eq!((r["added"].as_i64(), r["skipped_duplicates"].as_i64()), (Some(1), Some(1)));
    assert_eq!(r["playlist"]["track_count"], 7);

    // Client-chosen entry IDs (OFF-004): a retried request adds nothing twice.
    let pier = hollow_coast(&api, "The Long Pier").await;
    let body = json!({ "items": [{ "track_id": pier, "item_id": "01JCLIENTCHOSEN00000000000" }] });
    assert_eq!(api.ok(Method::POST, &items, body.clone()).await["added"], 1);
    let again = api.ok(Method::POST, &items, body).await;
    assert_eq!((again["added"].as_i64(), again["already_present"].as_i64()), (Some(0), Some(1)));
    let p = api.get(&uri).await;
    assert_eq!(item_ids(&p).last().map(String::as_str), Some("01JCLIENTCHOSEN00000000000"));
    let twice = json!({ "items": [{ "track_id": pier, "item_id": "a" }, { "track_id": pier, "item_id": "a" }] });
    assert_eq!(api.status(Method::POST, &items, Some(twice)).await.0, StatusCode::BAD_REQUEST);
    // An ID another playlist uses is a conflict.
    let other = json!({ "name": "Other", "items": [{ "track_id": pier, "item_id": "01JCLIENTCHOSEN00000000000" }] });
    assert_eq!(api.status(Method::POST, "/api/v1/playlists", Some(other)).await.0, StatusCode::CONFLICT);

    // Remove: positions close up; unknown IDs are ignored.
    let ids = item_ids(&p);
    let before = titles(&p);
    let removed =
        api.ok(Method::POST, &format!("{items}/remove"), json!({ "item_ids": [ids[1], ids[3], "nope"] })).await;
    assert_eq!(removed["track_count"], 6);
    let p = api.get(&uri).await;
    let expected: Vec<String> =
        before.iter().enumerate().filter(|(i, _)| *i != 1 && *i != 3).map(|(_, t)| t.clone()).collect();
    assert_eq!(titles(&p), expected);
    let positions: Vec<i64> = p["items"].as_array().unwrap().iter().map(|i| i["position"].as_i64().unwrap()).collect();
    assert_eq!(positions, [0, 1, 2, 3, 4, 5]);

    // Reorder: exactly the current entries, else 409 and nothing changes.
    let mut order = item_ids(&p);
    order.reverse();
    let summary = api.ok(Method::PUT, &format!("{uri}/order"), json!({ "item_ids": order })).await;
    assert!(summary["updated_at"].as_str() > p["updated_at"].as_str());
    let reversed = api.get(&uri).await;
    assert_eq!(item_ids(&reversed), order);
    let mut wrong = order.clone();
    wrong.pop();
    let (status, text) = api.status(Method::PUT, &format!("{uri}/order"), Some(json!({ "item_ids": wrong }))).await;
    assert_eq!(status, StatusCode::CONFLICT, "{text}");
    assert!(text.contains("1 left out"), "{text}");
    wrong.push(order[0].clone());
    let (status, text) = api.status(Method::PUT, &format!("{uri}/order"), Some(json!({ "item_ids": wrong }))).await;
    assert_eq!(status, StatusCode::CONFLICT, "a repeated entry: {text}");
    assert_eq!(item_ids(&api.get(&uri).await), order);
}

#[tokio::test]
async fn a_playlist_holds_at_most_ten_thousand_entries() {
    let api = Api::new().await;
    let tide = hollow_coast(&api, "Tidewater").await;
    let many = |n: usize| Value::Array((0..n).map(|_| json!({ "track_id": tide })).collect());
    let (status, text) =
        api.status(Method::POST, "/api/v1/playlists", Some(json!({ "name": "Big", "items": many(10_001) }))).await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    assert!(text.contains("at most 10000 tracks"), "{text}");

    let created = api.ok(Method::POST, "/api/v1/playlists", json!({ "name": "Big", "items": many(9_999) })).await;
    let uri = format!("/api/v1/playlists/{}", created["id"].as_str().unwrap());
    let (status, text) = api.status(Method::POST, &format!("{uri}/items"), Some(json!({ "items": many(2) }))).await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    assert!(text.contains("at most 10000 tracks: this one has 9999, and 2 more would not fit"), "{text}");
    let r = api.ok(Method::POST, &format!("{uri}/items"), json!({ "items": many(1), "position": 0 })).await;
    assert_eq!(r["playlist"]["track_count"], 10_000);
    let started = std::time::Instant::now();
    let p = api.get(&uri).await;
    let elapsed = started.elapsed();
    assert_eq!(p["items"].as_array().unwrap().len(), 10_000);
    assert_eq!(p["duration_ms"].as_i64(), Some(10_000 * 214_000));
    assert!(elapsed.as_secs() < 10, "reading 10 000 entries took {elapsed:?}");
    let (status, _) = api.status(Method::POST, &format!("{uri}/items"), Some(json!({ "items": many(1) }))).await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
}

#[tokio::test]
async fn playlists_are_private_unless_shared() {
    let api = Api::new().await;
    let guest = api.member("guest").await;
    let (tide, salt) = (hollow_coast(&api, "Tidewater").await, hollow_coast(&api, "Salt in the Lamps").await);
    let mine = api
        .ok(Method::POST, "/api/v1/playlists", json!({ "name": "Lighthouse secrets", "items": refs(&[&tide]) }))
        .await;
    let id = mine["id"].as_str().unwrap().to_owned();
    let uri = format!("/api/v1/playlists/{id}");

    // Private: the guest cannot tell that it exists.
    assert_eq!(guest.status(Method::GET, &uri, None).await.0, StatusCode::NOT_FOUND);
    let holding = guest.ok(Method::POST, "/api/v1/playlists/containing", json!({ "track_ids": [&tide] })).await;
    assert_eq!(holding, json!([]));
    assert_eq!(guest.get("/api/v1/playlists").await, json!([]));
    let groups = guest.get("/api/v1/search?q=lighthouse").await;
    assert!(!groups.to_string().contains(&id), "{groups}");
    for (method, path, body) in [
        (Method::POST, format!("{uri}/items"), Some(json!({ "items": refs(&[&salt]) }))),
        (Method::PATCH, uri.clone(), Some(json!({ "name": "Mine now" }))),
        (Method::DELETE, uri.clone(), None),
    ] {
        assert_eq!(guest.status(method, &path, body).await.0, StatusCode::NOT_FOUND, "{path}");
    }
    // The owner finds it.
    let hit = api.find("playlist", "lighthouse").await;
    assert_eq!((hit["id"].as_str(), hit["name"].as_str()), (Some(id.as_str()), Some("Lighthouse secrets")));
    assert_eq!(hit["subtitle"], "1 track");
    assert!(hit["image_id"].is_string(), "{hit}");

    // Admins get no special access to other users' private playlists.
    let theirs = guest.ok(Method::POST, "/api/v1/playlists", json!({ "name": "Guest only" })).await;
    let theirs_uri = format!("/api/v1/playlists/{}", theirs["id"].as_str().unwrap());
    assert_eq!(api.status(Method::GET, &theirs_uri, None).await.0, StatusCode::NOT_FOUND);
    assert_eq!(names(&api.get("/api/v1/playlists").await, "id"), std::slice::from_ref(&id));

    // Shared read-only: seen, listed after the guest's own, found; changes refused.
    api.ok(Method::PATCH, &uri, json!({ "sharing": "read" })).await;
    let list = guest.get("/api/v1/playlists").await;
    assert_eq!(names(&list, "name"), ["Guest only", "Lighthouse secrets"]);
    let shared = &list[1];
    assert_eq!((shared["is_owner"].as_bool(), shared["can_edit"].as_bool()), (Some(false), Some(false)));
    assert_eq!(shared["owner"]["display_name"], "Admin");
    assert_eq!(guest.find("playlist", "lighthouse").await["subtitle"], "Admin · 1 track");
    assert_eq!(titles(&guest.get(&uri).await), ["Tidewater"]);
    let entry = guest.get(&uri).await["items"][0]["item_id"].as_str().unwrap().to_owned();
    for (method, path, body) in [
        (Method::POST, format!("{uri}/items"), Some(json!({ "items": refs(&[&salt]) }))),
        (Method::POST, format!("{uri}/items/remove"), Some(json!({ "item_ids": [entry] }))),
        (Method::PUT, format!("{uri}/order"), Some(json!({ "item_ids": [entry] }))),
        (Method::PATCH, uri.clone(), Some(json!({ "name": "Mine now" }))),
        (Method::DELETE, uri.clone(), None),
    ] {
        assert_eq!(guest.status(method, &path, body).await.0, StatusCode::FORBIDDEN, "{path}");
    }

    // Shared editable: entries may change, the playlist itself may not.
    api.ok(Method::PATCH, &uri, json!({ "sharing": "edit" })).await;
    assert_eq!(guest.get("/api/v1/playlists").await[1]["can_edit"], true);
    let added = guest.ok(Method::POST, &format!("{uri}/items"), json!({ "items": refs(&[&salt]) })).await;
    assert_eq!((added["added"].as_i64(), added["playlist"]["is_owner"].as_bool()), (Some(1), Some(false)));
    let p = guest.get(&uri).await;
    assert_eq!(p["items"][1]["added_by_name"], "guest");
    let mut order = item_ids(&p);
    order.reverse();
    guest.ok(Method::PUT, &format!("{uri}/order"), json!({ "item_ids": order })).await;
    assert_eq!(titles(&api.get(&uri).await), ["Salt in the Lamps", "Tidewater"]);
    assert_eq!(guest.status(Method::PATCH, &uri, Some(json!({ "name": "Mine now" }))).await.0, StatusCode::FORBIDDEN);
    assert_eq!(guest.status(Method::PATCH, &uri, Some(json!({ "sharing": "private" }))).await.0, StatusCode::FORBIDDEN);
    assert_eq!(guest.status(Method::DELETE, &uri, None).await.0, StatusCode::FORBIDDEN);

    // Deleting a user deletes their playlists; entries they added elsewhere stay.
    guest.ok(Method::PATCH, &theirs_uri, json!({ "sharing": "read" })).await;
    assert_eq!(api.get("/api/v1/playlists").await.as_array().unwrap().len(), 2);
    let guest_id = shared_owner_id(&guest).await;
    assert_eq!(api.status(Method::DELETE, &format!("/api/v1/users/{guest_id}"), None).await.0, StatusCode::NO_CONTENT);
    assert_eq!(names(&api.get("/api/v1/playlists").await, "id"), std::slice::from_ref(&id));
    assert_eq!(api.status(Method::GET, &theirs_uri, None).await.0, StatusCode::NOT_FOUND);
    let left: i64 = sqlx::query_scalar("SELECT count(*) FROM playlist").fetch_one(&api.db.pool).await.unwrap();
    assert_eq!(left, 1);
    let p = api.get(&uri).await;
    assert_eq!(titles(&p), ["Salt in the Lamps", "Tidewater"]);
    assert!(p["items"][0]["added_by_name"].is_null(), "{}", p["items"][0]);
}

/// The guest's own user ID, from their session.
async fn shared_owner_id(user: &Api) -> String {
    user.get("/api/v1/auth/me").await["id"].as_str().unwrap().to_owned()
}

#[tokio::test]
async fn playlist_entries_stay_when_their_file_goes() {
    let api = Api::new().await;
    let (tide, tide_file) = fixture_track(&api, "%01 Picard tagged%", "Tidewater").await;
    let salt = hollow_coast(&api, "Salt in the Lamps").await;
    let created =
        api.ok(Method::POST, "/api/v1/playlists", json!({ "name": "Shore", "items": refs(&[&tide, &salt]) })).await;
    let uri = format!("/api/v1/playlists/{}", created["id"].as_str().unwrap());

    // The file is deleted from disk (soft delete) and no other copy plays the track: the
    // entry stays in place, missing, with what it showed when it was added.
    sqlx::query("UPDATE audio_file SET deleted_at = 1 WHERE id = ?1")
        .bind(&tide_file)
        .execute(&api.db.pool)
        .await
        .unwrap();
    let p = api.get(&uri).await;
    let gone = &p["items"][0];
    assert_eq!((gone["missing"].as_bool(), gone["title"].as_str()), (Some(true), Some("Tidewater")), "{gone}");
    assert_eq!((gone["artist_credit"].as_str(), gone["length_ms"].as_i64()), (Some("The Lanterns"), Some(214_000)));
    assert!(gone["track"].is_null());
    assert_eq!((p["track_count"].as_i64(), p["missing_count"].as_i64()), (Some(2), Some(1)));
    assert_eq!(p["duration_ms"], 187_000, "only playable entries count");
    let listed = api.get("/api/v1/playlists").await;
    assert_eq!((listed[0]["missing_count"].as_i64(), listed[0]["duration_ms"].as_i64()), (Some(1), Some(187_000)));

    // Another copy of the same track (the untagged Tidewater, accepted for this track):
    // the entry plays again, from that copy.
    let copy = fixture_track(&api, "%02 Untagged%", "Tidewater").await.1;
    sqlx::query("UPDATE file_track_link SET track_id = ?1 WHERE audio_file_id = ?2")
        .bind(&tide)
        .bind(&copy)
        .execute(&api.db.pool)
        .await
        .unwrap();
    let p = api.get(&uri).await;
    let back = &p["items"][0];
    assert_eq!(back["missing"], false, "{back}");
    assert_eq!(
        (back["track"]["track_id"].as_str(), back["track"]["file_id"].as_str()),
        (Some(tide.as_str()), Some(copy.as_str()))
    );
    assert_eq!(p["missing_count"], 0);

    // Track and file both gone: still listed from the snapshot.
    sqlx::query("DELETE FROM track WHERE id = ?1").bind(&salt).execute(&api.db.pool).await.unwrap();
    let p = api.get(&uri).await;
    assert_eq!(titles(&p), ["Tidewater", "Salt in the Lamps"]);
    assert_eq!(p["items"][1]["missing"], true);
    assert_eq!(p["items"][1]["length_ms"], 187_000);
}

#[tokio::test]
async fn artist_tracks_play_each_recording_once() {
    let api = Api::new().await;
    // Two editions of one album: only the preferred one plays.
    let vela = api.find("artist", "vela quartet").await;
    let uri = format!("/api/v1/library/artists/{}/tracks", vela["id"].as_str().unwrap());
    let tracks = api.get(&uri).await;
    let album = api.find("release_group", "meridian").await;
    let album_uri = format!("/api/v1/library/release-groups/{}", album["id"].as_str().unwrap());
    let detail = api.get(&album_uri).await;
    let preferred = detail["preferred_edition_id"].as_str().unwrap().to_owned();
    let list = tracks.as_array().unwrap();
    assert!(!list.is_empty());
    assert!(list.iter().all(|t| t["release_id"] == json!(preferred)), "{tracks}");
    let release = api.get(&format!("/api/v1/library/releases/{preferred}")).await;
    let expected: Vec<String> = release["media"]
        .as_array()
        .unwrap()
        .iter()
        .flat_map(|m| m["tracks"].as_array().unwrap())
        .filter(|t| !t["files"].as_array().unwrap().is_empty())
        .map(|t| t["title"].as_str().unwrap().to_owned())
        .collect();
    assert_eq!(names(&tracks, "title"), expected);
    assert!(list.iter().all(|t| t["file"]["id"] == t["file_id"] && t["file_id"].is_string()));

    // The user's own choice of edition is followed.
    let other = detail["editions"]
        .as_array()
        .unwrap()
        .iter()
        .find(|e| e["in_library"] == true && e["id"] != json!(preferred))
        .expect("a second edition in the library")["id"]
        .clone();
    api.ok(Method::PUT, &format!("{album_uri}/preferred-edition"), json!({ "release_id": other })).await;
    let tracks = api.get(&uri).await;
    assert!(tracks.as_array().unwrap().iter().all(|t| t["release_id"] == other), "{tracks}");

    // Several albums: oldest first, each in disc and track order.
    let aster = api.find("artist", "aster ensemble").await;
    let uri = format!("/api/v1/library/artists/{}/tracks", aster["id"].as_str().unwrap());
    let tracks = api.get(&uri).await;
    assert_eq!(
        names(&tracks, "release_title"),
        [
            "Quiet Rooms",
            "Quiet Rooms",
            "Quiet Rooms (DSD128)",
            "Quiet Rooms (DSD128)",
            "Stellar Drift",
            "Stellar Drift"
        ]
        .into_iter()
        .chain(["Surround Sessions", "Surround Sessions"])
        .collect::<Vec<_>>()
    );
    assert_eq!(
        names(&tracks, "title"),
        ["Room One", "Room Two", "Room One", "Room Two", "Perihelion", "Aphelion", "Centre Channel", "Rear Field"]
    );
    // One recording on two albums plays once, on the older album.
    sqlx::query("INSERT INTO recording (id, title, created_at, updated_at) VALUES ('rec-room-one', 'Room One', 0, 0)")
        .execute(&api.db.pool)
        .await
        .unwrap();
    for t in tracks.as_array().unwrap().iter().filter(|t| t["title"] == "Room One") {
        sqlx::query("UPDATE track SET recording_id = 'rec-room-one' WHERE id = ?1")
            .bind(t["track_id"].as_str().unwrap())
            .execute(&api.db.pool)
            .await
            .unwrap();
    }
    let once = api.get(&uri).await;
    assert_eq!(
        names(&once, "title"),
        ["Room One", "Room Two", "Room Two", "Perihelion", "Aphelion", "Centre Channel", "Rear Field"]
    );
    assert_eq!(once[0]["release_title"], "Quiet Rooms");
    assert_eq!(
        api.status(Method::GET, "/api/v1/library/artists/01JNOSUCHARTIST00000000000/tracks", None).await.0,
        StatusCode::NOT_FOUND
    );
}

#[tokio::test]
async fn artists_list_filters_by_kind_and_letter() {
    let api = Api::new().await;
    let names_of = |page: &Value| names(&page["items"], "name");
    let all = names_of(&api.get("/api/v1/library/artists?limit=500").await);
    let own = names_of(&api.get("/api/v1/library/artists?limit=500&who=own").await);
    // Mae Lund is only credited on tracks; Dax Rowan is a featured artist with tracks.
    assert!(all.iter().any(|n| n == "Mae Lund"), "{all:?}");
    assert!(!own.iter().any(|n| n == "Mae Lund"), "{own:?}");
    assert!(own.iter().any(|n| n == "Dax Rowan"), "{own:?}");
    assert!(own.len() < all.len());

    // Letters go by sort name: "Lanterns, The" under L, 星野アカリ ("Hoshino, Akari") under H.
    let l = names_of(&api.get("/api/v1/library/artists?limit=500&letter=l").await);
    assert!(l.contains(&"The Lanterns".to_owned()) && l.contains(&"Mae Lund".to_owned()), "{l:?}");
    assert!(l.iter().all(|n| n != "AC/DC"), "{l:?}");
    let h = names_of(&api.get("/api/v1/library/artists?limit=500&letter=H&who=own").await);
    assert_eq!(h, ["June Hale", "Harbor Lights", "星野アカリ"]);
    // Every name in the fixtures starts with a letter.
    assert_eq!(names_of(&api.get("/api/v1/library/artists?letter=%23").await), Vec::<String>::new());
    // The A–Z strip: the letters that have names, by sort name, for each kind of list.
    let letters = |v: Value| -> Vec<String> { serde_json::from_value(v).unwrap() };
    let all_letters = letters(api.get("/api/v1/library/artists/letters").await);
    let own_letters = letters(api.get("/api/v1/library/artists/letters?who=own").await);
    assert!(all_letters.contains(&"H".to_owned()) && all_letters.contains(&"L".to_owned()), "{all_letters:?}");
    assert!(!all_letters.contains(&"#".to_owned()), "{all_letters:?}");
    assert!(own_letters.iter().all(|l| all_letters.contains(l)), "{own_letters:?}");
    assert!(all_letters.windows(2).all(|w| w[0] < w[1]), "{all_letters:?}");
    // Two people named June Hale: search tells them apart by what they have in the library.
    let res = api.get("/api/v1/search?q=june%20hale").await;
    let artists = res["groups"].as_array().unwrap().iter().find(|g| g["type"] == "artist").unwrap();
    let subtitles = names(&artists["hits"], "subtitle");
    assert_eq!(subtitles.len(), 2, "{artists}");
    assert_ne!(subtitles[0], subtitles[1]);

    for bad in ["ab", "1", "é"] {
        let uri = format!("/api/v1/library/artists?letter={}", urlencoding(bad));
        assert_eq!(api.status(Method::GET, &uri, None).await.0, StatusCode::BAD_REQUEST, "{bad}");
    }
}

fn urlencoding(s: &str) -> String {
    s.bytes().map(|b| if b.is_ascii_alphanumeric() { (b as char).to_string() } else { format!("%{b:02X}") }).collect()
}
