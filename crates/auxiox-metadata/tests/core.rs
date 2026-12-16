//! Behaviour of the client layer: rate limits, retries, cache, offline mode, enable switches,
//! sticky errors, secrets, replay semantics. Time is paused: waits cost nothing.

mod common;

use std::future::Future;
use std::pin::Pin;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::Duration;

use auxiox_metadata::http::{FetchRequest, canonical_url};
use auxiox_metadata::replay::{Exchange, RecordingTransport, ReplayTransport};
use auxiox_metadata::{
    FetchError, HttpRequest, HttpResponse, Metadata, Method, Settings, Source, Transport, TransportError, acoustid,
    discogs, lastfm, listenbrainz,
};
use common::*;
use serde_json::{Value, json};
use tokio::time::Instant;

const URL_A: &str = "https://musicbrainz.org/ws/2/artist/a?fmt=json";
const URL_B: &str = "https://musicbrainz.org/ws/2/artist/b?fmt=json";
const URL_C: &str = "https://musicbrainz.org/ws/2/artist/c?fmt=json";

fn replay(exchanges: Vec<Exchange>) -> ReplayTransport {
    let mut t = ReplayTransport::new();
    for e in exchanges {
        t.add(e);
    }
    t
}

fn ok(url: &str, body: Value) -> Exchange {
    Exchange::get_json(url, 200, body)
}

async fn get(md: &Metadata, url: &str) -> Result<Value, FetchError> {
    md.get_json(Source::MusicBrainz, url).await
}

fn mb_status(md: &Metadata, source: Source) -> auxiox_metadata::SourceStatus {
    md.status().into_iter().find(|s| s.source == source).unwrap()
}

#[tokio::test(start_paused = true)]
async fn musicbrainz_calls_are_spaced_one_second_apart() {
    let t = replay(vec![ok(URL_A, json!({"n": 1})), ok(URL_B, json!({"n": 2})), ok(URL_C, json!({"n": 3}))]);
    let (md, _) = client(t, settings(), None);
    let start = Instant::now();
    for url in [URL_A, URL_B, URL_C] {
        get(&md, url).await.unwrap();
    }
    let elapsed = start.elapsed();
    assert!(elapsed >= Duration::from_secs(2) && elapsed < Duration::from_secs(3), "{elapsed:?}");

    // Concurrent callers queue behind the same limiter.
    let start = Instant::now();
    let (a, b, c) = tokio::join!(get(&md, URL_A), get(&md, URL_B), get(&md, URL_C));
    assert!(a.is_ok() && b.is_ok() && c.is_ok());
    assert!(start.elapsed() >= Duration::from_secs(2), "{:?}", start.elapsed());

    // Other sources have their own limiter: a Wikidata call does not wait for MusicBrainz.
    let wd = "https://www.wikidata.org/wiki/Special:EntityData/Q1.json";
    let t = replay(vec![ok(URL_A, json!({})), ok(wd, json!({"entities": {}}))]);
    let (md, _) = client(t, settings(), None);
    get(&md, URL_A).await.unwrap();
    let start = Instant::now();
    md.get_json::<Value>(Source::Wikidata, wd).await.unwrap();
    assert!(start.elapsed() < Duration::from_millis(100));
}

#[tokio::test(start_paused = true)]
async fn retries_503_honouring_retry_after() {
    let t = replay(vec![
        Exchange::get_json(URL_A, 503, json!({"error": "busy"})).with_header("Retry-After", "3"),
        ok(URL_A, json!({"ok": true})),
    ]);
    let (md, t) = client(t, settings(), None);
    let start = Instant::now();
    assert_eq!(get(&md, URL_A).await.unwrap(), json!({"ok": true}));
    assert_eq!(t.request_count(), 2);
    let elapsed = start.elapsed();
    assert!(elapsed >= Duration::from_secs(3) && elapsed < Duration::from_secs(4), "{elapsed:?}");
}

#[tokio::test(start_paused = true)]
async fn non_retryable_status_is_returned_at_once() {
    let t = replay(vec![Exchange::get_json(URL_A, 400, json!({"error": "bad query"}))]);
    let (md, t) = client(t, settings(), None);
    let err = get(&md, URL_A).await.unwrap_err();
    assert!(matches!(&err, FetchError::Status { status: 400, body } if body.contains("bad query")), "{err:?}");
    assert_eq!(t.request_count(), 1);
}

#[tokio::test(start_paused = true)]
async fn stale_entry_is_used_when_the_request_fails() {
    let dir = tempfile::tempdir().unwrap();
    let t = replay(vec![ok(URL_A, json!({"v": 1})), Exchange::get_json(URL_A, 500, json!({"error": "boom"}))]);
    let (md, t) = client(t, settings(), Some(dir.path()));
    assert_eq!(get(&md, URL_A).await.unwrap(), json!({"v": 1}));
    age_cache(dir.path(), 31 * DAY_MS);
    let fetched = md.fetch(FetchRequest::get(Source::MusicBrainz, URL_A)).await.unwrap();
    assert!(fetched.from_cache && fetched.stale);
    assert_eq!(serde_json::from_slice::<Value>(&fetched.body).unwrap(), json!({"v": 1}));
    assert_eq!(t.request_count(), 2);
    assert!(mb_status(&md, Source::MusicBrainz).last_error.unwrap().contains("500"));
}

/// Always fails with a network error.
struct Unreachable(AtomicUsize);

impl Transport for Unreachable {
    fn send(
        &self,
        _req: HttpRequest,
    ) -> Pin<Box<dyn Future<Output = Result<HttpResponse, TransportError>> + Send + '_>> {
        self.0.fetch_add(1, Ordering::SeqCst);
        Box::pin(async { Err(TransportError::Network("connection refused".into())) })
    }
}

#[tokio::test(start_paused = true)]
async fn network_errors_are_retried_then_fall_back_to_the_cache() {
    let dir = tempfile::tempdir().unwrap();
    let (md, _) = client(replay(vec![ok(URL_A, json!({"v": 1}))]), settings(), Some(dir.path()));
    get(&md, URL_A).await.unwrap();
    age_cache(dir.path(), 31 * DAY_MS);

    let down = Arc::new(Unreachable(AtomicUsize::new(0)));
    let md = Metadata::new(settings(), Some(dir.path().to_path_buf()), down.clone());
    let start = Instant::now();
    assert_eq!(get(&md, URL_A).await.unwrap(), json!({"v": 1}));
    assert_eq!(down.0.load(Ordering::SeqCst), 5);
    assert!(start.elapsed() >= Duration::from_secs(1 + 2 + 4 + 8));
    // Nothing cached: the network error comes through.
    assert_eq!(get(&md, URL_B).await.unwrap_err(), FetchError::Network("connection refused".into()));
}

#[tokio::test(start_paused = true)]
async fn offline_mode_serves_the_cache_only() {
    let dir = tempfile::tempdir().unwrap();
    let (md, t) = client(replay(vec![ok(URL_A, json!({"v": 1})), ok(URL_B, json!({}))]), settings(), Some(dir.path()));
    get(&md, URL_A).await.unwrap();
    age_cache(dir.path(), 400 * DAY_MS);
    md.set_settings(Settings { offline: true, ..settings() });

    assert_eq!(get(&md, URL_A).await.unwrap(), json!({"v": 1}), "any age is fine offline");
    assert_eq!(get(&md, URL_B).await.unwrap_err(), FetchError::Offline);
    assert_eq!(t.request_count(), 1, "no request offline");
    assert_eq!(md.check(Source::MusicBrainz), Err(FetchError::Offline));
    assert!(md.status().iter().all(|s| !s.enabled && s.reason.as_deref() == Some("offline mode")));
}

#[tokio::test(start_paused = true)]
async fn fresh_entries_are_served_until_the_ttl_expires() {
    let dir = tempfile::tempdir().unwrap();
    let lastfm_url = "https://ws.audioscrobbler.com/2.0/?method=artist.getinfo&artist=X&format=json";
    let t = replay(vec![
        ok(URL_A, json!({"v": 1})),
        ok(URL_A, json!({"v": 2})),
        ok(lastfm_url, json!({"v": 1})),
        ok(lastfm_url, json!({"v": 2})),
    ]);
    let (md, t) = client(t, settings(), Some(dir.path()));
    let lastfm = |md: Metadata| async move { md.get_json::<Value>(Source::LastFm, lastfm_url).await };

    assert_eq!(get(&md, URL_A).await.unwrap(), json!({"v": 1}));
    assert_eq!(lastfm(md.clone()).await.unwrap(), json!({"v": 1}));
    assert_eq!(get(&md, URL_A).await.unwrap(), json!({"v": 1}));
    assert_eq!(t.request_count(), 2);
    assert_eq!(mb_status(&md, Source::MusicBrainz).cache_hits, 1);

    // 8 days: Last.fm (7-day TTL) is refetched, MusicBrainz (30 days) is not.
    age_cache(dir.path(), 8 * DAY_MS);
    assert_eq!(get(&md, URL_A).await.unwrap(), json!({"v": 1}));
    assert_eq!(lastfm(md.clone()).await.unwrap(), json!({"v": 2}));
    assert_eq!(t.request_count(), 3);

    age_cache(dir.path(), 23 * DAY_MS);
    assert_eq!(get(&md, URL_A).await.unwrap(), json!({"v": 2}));
    assert_eq!(t.request_count(), 4);
}

#[tokio::test(start_paused = true)]
async fn not_found_is_cached_for_a_day() {
    let dir = tempfile::tempdir().unwrap();
    let t = replay(vec![Exchange::get_json(URL_A, 404, json!({"error": "Not Found"})), ok(URL_A, json!({"v": 1}))]);
    let (md, t) = client(t, settings(), Some(dir.path()));
    assert_eq!(get(&md, URL_A).await.unwrap_err(), FetchError::NotFound);
    assert_eq!(get(&md, URL_A).await.unwrap_err(), FetchError::NotFound);
    assert_eq!(t.request_count(), 1);
    age_cache(dir.path(), 2 * DAY_MS);
    assert_eq!(get(&md, URL_A).await.unwrap(), json!({"v": 1}));
    assert_eq!(t.request_count(), 2);
    assert_eq!(mb_status(&md, Source::MusicBrainz).last_error, None, "404 is not a source error");
}

#[tokio::test(start_paused = true)]
async fn refreshing_bypasses_fresh_entries_and_rewrites_them() {
    let dir = tempfile::tempdir().unwrap();
    let t = replay(vec![ok(URL_A, json!({"v": 1})), ok(URL_A, json!({"v": 2}))]);
    let (md, t) = client(t, settings(), Some(dir.path()));
    assert_eq!(get(&md, URL_A).await.unwrap(), json!({"v": 1}));
    assert_eq!(get(&md.refreshing(), URL_A).await.unwrap(), json!({"v": 2}));
    assert_eq!(t.request_count(), 2);
    assert_eq!(get(&md, URL_A).await.unwrap(), json!({"v": 2}), "the refreshed answer was cached");
    assert_eq!(t.request_count(), 2);
}

#[tokio::test(start_paused = true)]
async fn secrets_never_reach_the_cache_or_recordings() {
    let cache = tempfile::tempdir().unwrap();
    let recordings = tempfile::tempdir().unwrap();
    let data = Arc::new(ReplayTransport::from_dir(&data_dir()).unwrap());
    let recorder = Arc::new(RecordingTransport::new(data.clone(), recordings.path()));
    let md = Metadata::new(settings(), Some(cache.path().to_path_buf()), recorder);

    discogs::release(&md, 216593).await.unwrap();
    lastfm::album_info(&md, "Radiohead", "OK Computer").await.unwrap();
    acoustid::lookup(&md, "AQADtEmUaFKYJMmS-_x", 284).await.unwrap();
    // The secrets did go out.
    let sent = data.received();
    assert!(sent.iter().any(|r| r.header("authorization").is_some_and(|v| v.contains(DISCOGS_TOKEN))));
    assert!(sent.iter().any(|r| r.url.contains(LASTFM_KEY)));
    assert!(format!("{sent:?}").find("SECRET").is_none(), "Debug output redacts credentials");

    let cached = cache_files(cache.path());
    assert_eq!(cached.len(), 3);
    let recorded = cache_files(recordings.path());
    assert_eq!(recorded.len(), 3);
    for file in cached.iter().chain(&recorded) {
        let text = std::fs::read_to_string(file).unwrap();
        for secret in [DISCOGS_TOKEN, LASTFM_KEY, ACOUSTID_APP_KEY, ACOUSTID_USER_KEY, "SECRET"] {
            assert!(!text.contains(secret), "{} contains {secret}", file.display());
        }
    }
    // Cache layout: <dir>/<source>/<2 hex>/<sha256>.json
    let discogs_file = cached.iter().find(|p| p.starts_with(cache.path().join("discogs"))).unwrap();
    let name = discogs_file.file_stem().unwrap().to_str().unwrap();
    assert_eq!(name.len(), 64);
    assert_eq!(discogs_file.parent().unwrap().file_name().unwrap().to_str().unwrap(), &name[..2]);
    let entry: Value = serde_json::from_slice(&std::fs::read(discogs_file).unwrap()).unwrap();
    assert_eq!(entry["key"], "GET https://api.discogs.com/releases/216593");
    assert_eq!(entry["status"], 200);
    assert!(entry["fetched_at"].as_i64().unwrap() > 1_700_000_000_000);
    assert_eq!(entry["content_type"], "application/json");
    assert!(entry["body"].as_str().unwrap().contains("OK Computer"));

    // The recordings replay.
    let (md, _) = client(ReplayTransport::from_dir(recordings.path()).unwrap(), settings(), None);
    assert_eq!(lastfm::album_info(&md, "Radiohead", "OK Computer").await.unwrap().listeners, Some(2345678));
    assert_eq!(acoustid::lookup(&md, "AQADtEmUaFKYJMmS-_x", 284).await.unwrap().len(), 1);
}

#[tokio::test(start_paused = true)]
async fn binary_downloads_are_cached_as_base64() {
    let dir = tempfile::tempdir().unwrap();
    let url = "https://coverartarchive.org/release/x/1-250.jpg";
    let bytes = [0xFFu8, 0xD8, 0xFF, 0x00, 0x80, 0xFE];
    let (md, t) = client(replay(vec![Exchange::get_bytes(url, "image/jpeg", &bytes)]), settings(), Some(dir.path()));
    assert_eq!(md.download(Source::CoverArt, url).await.unwrap(), bytes);
    // 200 days later the image is still fresh (365-day TTL).
    age_cache(dir.path(), 200 * DAY_MS);
    assert_eq!(md.download(Source::CoverArt, url).await.unwrap(), bytes);
    assert_eq!(t.request_count(), 1);
    let entry: Value = serde_json::from_slice(&std::fs::read(&cache_files(dir.path())[0]).unwrap()).unwrap();
    assert!(entry["body_base64"].is_string() && entry.get("body").is_none());
}

#[tokio::test(start_paused = true)]
async fn non_json_answers_are_not_cached() {
    let dir = tempfile::tempdir().unwrap();
    let mut e = ok(URL_A, json!("<html>maintenance</html>"));
    e.response.headers.insert("content-type".into(), "text/html".into());
    let (md, t) = client(replay(vec![e]), settings(), Some(dir.path()));
    assert!(matches!(get(&md, URL_A).await, Err(FetchError::Decode(_))));
    assert!(matches!(get(&md, URL_A).await, Err(FetchError::Decode(_))));
    assert_eq!(t.request_count(), 2);
    assert!(cache_files(dir.path()).is_empty());
}

#[tokio::test(start_paused = true)]
async fn disabled_sources_read_the_cache_and_otherwise_refuse() {
    let dir = tempfile::tempdir().unwrap();
    let (md, t) = client(ReplayTransport::from_dir(&data_dir()).unwrap(), settings(), Some(dir.path()));
    discogs::release(&md, 216593).await.unwrap();
    assert_eq!(t.request_count(), 1);

    md.set_settings(Settings {
        discogs_token: None,
        acoustid_user_key: Some("  ".into()),
        lastfm_api_key: None,
        listenbrainz_enabled: false,
        ..settings()
    });
    // Cached: still served, even when stale.
    age_cache(dir.path(), 40 * DAY_MS);
    assert_eq!(discogs::release(&md, 216593).await.unwrap().title, "OK Computer");
    // Not cached: Disabled, no request.
    let q = discogs::DiscogsQuery { barcode: Some("724385522918".into()), ..Default::default() };
    match discogs::search_releases(&md, &q).await {
        Err(FetchError::Disabled(reason)) => assert!(reason.contains("metadata.discogs_token"), "{reason}"),
        other => panic!("{other:?}"),
    }
    assert!(
        matches!(acoustid::lookup(&md, "AQADtEmUaFKYJMmS-_x", 284).await, Err(FetchError::Disabled(r)) if r.contains("acoustid_user_key"))
    );
    assert!(matches!(lastfm::artist_info(&md, "Radiohead").await, Err(FetchError::Disabled(_))));
    assert!(matches!(
        listenbrainz::artist_popularity(&md, &["a74b1b7f-71a5-4011-9441-d0b5e4122711".into()]).await,
        Err(FetchError::Disabled(_))
    ));
    assert_eq!(t.request_count(), 1);

    let status = md.status();
    for s in &status {
        let off = matches!(s.source, Source::Discogs | Source::AcoustId | Source::LastFm | Source::ListenBrainz);
        assert_eq!(s.enabled, !off, "{:?}", s.source);
        assert_eq!(s.reason.is_some(), off);
    }
    assert_eq!(status.iter().find(|s| s.source == Source::Discogs).unwrap().cache_hits, 1);
    assert!(md.check(Source::MusicBrainz).is_ok());
    assert!(md.check(Source::Commons).is_ok());
}

#[tokio::test(start_paused = true)]
async fn acoustid_key_errors_are_sticky_until_the_settings_change() {
    let (md, t) = client(ReplayTransport::from_dir(&data_dir()).unwrap(), settings(), None);
    let err = acoustid::lookup(&md, "AQADNOUSERKEY", 200).await.unwrap_err();
    assert!(matches!(err, FetchError::Provider { code: 21, .. }));
    assert_eq!(t.request_count(), 1);

    match acoustid::lookup(&md, "AQADtEmUaFKYJMmS-_x", 284).await {
        Err(FetchError::Unavailable(msg)) => assert!(msg.contains("user key required"), "{msg}"),
        other => panic!("{other:?}"),
    }
    assert_eq!(t.request_count(), 1, "no call while AcoustID is marked unavailable");
    assert!(matches!(md.check(Source::AcoustId), Err(FetchError::Unavailable(_))));
    let s = mb_status(&md, Source::AcoustId);
    assert!(!s.enabled && s.reason.unwrap().contains("error 21") && s.last_error_at_ms.is_some());

    md.set_settings(settings());
    assert!(md.check(Source::AcoustId).is_ok());
    assert_eq!(acoustid::lookup(&md, "AQADtEmUaFKYJMmS-_x", 284).await.unwrap().len(), 1);
    assert_eq!(t.request_count(), 2);
}

#[tokio::test(start_paused = true)]
async fn discogs_401_with_a_token_is_sticky() {
    let url = "https://api.discogs.com/releases/1";
    let t = replay(vec![Exchange::get_json(url, 401, json!({"message": "Invalid consumer token."}))]);
    let (md, t) = client(t, settings(), None);
    assert!(matches!(discogs::release(&md, 1).await, Err(FetchError::Status { status: 401, .. })));
    assert!(matches!(discogs::release(&md, 1).await, Err(FetchError::Unavailable(_))));
    assert_eq!(t.request_count(), 1);
}

#[tokio::test(start_paused = true)]
async fn provider_rate_limit_windows_pause_the_source() {
    // Discogs: remaining 0 → wait for the (assumed) 60 s window.
    let d1 = "https://api.discogs.com/releases/1";
    let d2 = "https://api.discogs.com/releases/2";
    let t = replay(vec![
        ok(d1, json!({"id": 1})).with_header("x-discogs-ratelimit-remaining", "0"),
        ok(d2, json!({"id": 2})),
    ]);
    let (md, _) = client(t, settings(), None);
    discogs::release(&md, 1).await.unwrap();
    let start = Instant::now();
    assert_eq!(discogs::release(&md, 2).await.unwrap().id, 2);
    assert!(start.elapsed() >= Duration::from_secs(60), "{:?}", start.elapsed());

    // ListenBrainz: X-RateLimit-Remaining 0 → wait X-RateLimit-Reset-In.
    let lb = "https://api.listenbrainz.org/1/popularity/artist";
    let t = replay(vec![
        Exchange::post_json(lb, Some(json!({"artist_mbids": ["a"]})), 200, json!([]))
            .with_header("X-RateLimit-Remaining", "0")
            .with_header("X-RateLimit-Reset-In", "7"),
        Exchange::post_json(lb, Some(json!({"artist_mbids": ["b"]})), 200, json!([])),
    ]);
    let (md, _) = client(t, settings(), None);
    listenbrainz::artist_popularity(&md, &["a".into()]).await.unwrap();
    let start = Instant::now();
    listenbrainz::artist_popularity(&md, &["b".into()]).await.unwrap();
    let elapsed = start.elapsed();
    assert!(elapsed >= Duration::from_secs(7) && elapsed < Duration::from_secs(8), "{elapsed:?}");
}

#[tokio::test(start_paused = true)]
async fn replay_serves_sequences_and_matches_bodies() {
    let post = "https://api.example.org/lookup";
    let t = replay(vec![
        Exchange::get_json(URL_A, 503, json!({})),
        Exchange::get_json(URL_A, 503, json!({})),
        ok(URL_A, json!({"done": true})),
        Exchange::post_json(post, Some(json!("a=1&b=2")), 200, json!({"which": "ab"})),
        Exchange::post_json(post, Some(json!({"x": [1, 2]})), 200, json!({"which": "json"})),
        Exchange::post_json(post, None, 200, json!({"which": "any"})),
    ]);
    let send = |method: Method, url: &str, body: Option<&[u8]>| HttpRequest {
        source: Source::MusicBrainz,
        method,
        url: url.into(),
        headers: vec![],
        body: body.map(<[u8]>::to_vec),
    };
    let status = |r: Result<HttpResponse, TransportError>| r.unwrap().status;
    // In order, the last one repeating.
    for expected in [503, 503, 200, 200] {
        assert_eq!(status(t.send(send(Method::Get, URL_A, None)).await), expected);
    }
    // Query order and secret parameters do not matter.
    let reordered = "https://musicbrainz.org/ws/2/artist/a?api_key=zzz&fmt=json";
    assert_eq!(canonical_url(reordered), canonical_url(URL_A));
    assert_eq!(status(t.send(send(Method::Get, reordered, None)).await), 200);
    // Bodies: form pairs in any order, JSON by value, otherwise the body-less recording.
    let which = |r: Result<HttpResponse, TransportError>| {
        serde_json::from_slice::<Value>(&r.unwrap().body).unwrap()["which"].as_str().unwrap().to_owned()
    };
    assert_eq!(which(t.send(send(Method::Post, post, Some(b"b=2&a=1"))).await), "ab");
    assert_eq!(which(t.send(send(Method::Post, post, Some(br#"{ "x": [1,2] }"#))).await), "json");
    assert_eq!(which(t.send(send(Method::Post, post, Some(b"other"))).await), "any");
    // Unmatched.
    match t.send(send(Method::Get, URL_B, None)).await {
        Err(TransportError::NotRecorded(what)) => assert!(what.contains("/artist/b")),
        other => panic!("{other:?}"),
    }
    assert_eq!(
        t.send(send(Method::Post, URL_A, None)).await.unwrap_err(),
        TransportError::NotRecorded(format!("POST {URL_A}"))
    );

    // Through the client: NotRecorded is reported, not retried.
    let (md, t) = client(replay(vec![]), settings(), None);
    assert!(matches!(get(&md, URL_A).await, Err(FetchError::NotRecorded(_))));
    assert_eq!(t.request_count(), 1);
}

#[tokio::test(start_paused = true)]
async fn settings_round_trip_and_defaults() {
    let md = Metadata::new(Settings::default(), None, Arc::new(ReplayTransport::new()));
    assert_eq!(md.settings().musicbrainz_base(), "https://musicbrainz.org/ws/2");
    let mut s = settings();
    s.musicbrainz_base_url = "http://mirror.local:5000/ws/2/".into();
    md.set_settings(s);
    assert_eq!(md.settings().musicbrainz_base(), "http://mirror.local:5000/ws/2");
    assert!(Settings::user_agent_for("https://x.example").starts_with("Auxiox/"));
    assert_eq!(Source::ALL.len(), 9);
    assert_eq!(Source::CoverArt.as_str(), "coverartarchive");
    assert_eq!(Source::LastFm.label(), "Last.fm");
    assert_eq!("listenbrainz".parse::<Source>(), Ok(Source::ListenBrainz));
}
