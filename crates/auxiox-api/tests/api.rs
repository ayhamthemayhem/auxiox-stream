//! The M2 API through the real router: the fixture library scanned, matched and enriched with
//! the in-process fixture world, then read and changed the way the PWA does.

use std::path::PathBuf;
use std::sync::Arc;

use auxiox_api::metadata::MetadataState;
use auxiox_api::secrets::SecretBox;
use auxiox_api::{ApiConfig, AppState, BoxFuture, CookieSecure, ServerControl, UpdateStatus};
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
        let state = AppState::new(db, config, events, Arc::new(NoControl), metadata);
        let app = auxiox_api::router(state);

        let mut api = Api { _tmp: tmp, root, app, token: String::new() };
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
async fn review_accept_and_overrides_survive_refresh() {
    let api = Api::new().await;
    let page = api.get("/api/v1/review").await;
    assert_eq!(page["progress"]["text"], "Matched 13 of 23 albums");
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
    let guest = Api { token, _tmp: tempfile::tempdir().unwrap(), root: api.root.clone(), app: api.app.clone() };
    let seen = guest.get(&uri).await;
    assert!(seen["credits"].as_array().unwrap().iter().all(|c| c["name"] != "Tomas Vey"));
    assert_eq!(seen["title"], "Hollow Coast", "the override was the admin's own");
    assert_eq!(refreshed["overrides"].as_array().unwrap().len(), 1, "{}", refreshed["overrides"]);
    let key = format!("/api/v1/library/overrides?entity_type=release&entity_id={release_id}&field=title");
    let r = api.send(Method::DELETE, &key, None, &[]).await;
    assert!(r.status.is_success(), "{}", String::from_utf8_lossy(&r.body));
    assert_eq!(api.get(&uri).await["title"], "Hollow Coast");
}
