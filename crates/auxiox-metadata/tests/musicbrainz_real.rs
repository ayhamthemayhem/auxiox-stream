//! The MusicBrainz client against real recorded responses (fixtures/http/real/musicbrainz).

mod common;

use std::time::Duration;

use auxiox_metadata::musicbrainz::{self, RELEASE_GROUP_INC, RELEASE_INC, ReleaseQuery};
use auxiox_metadata::replay::ReplayTransport;
use auxiox_metadata::{FetchError, Source};
use common::*;

const OK_COMPUTER: &str = "541a0976-ca45-3c0f-89e5-26bc376f58d1";
const OK_COMPUTER_RG: &str = "b1392450-e666-3926-a536-22c65f834433";
const RADIOHEAD: &str = "a74b1b7f-71a5-4011-9441-d0b5e4122711";
const MB: &str = "https://musicbrainz.org/ws/2";

/// Every real recording, plus copies served at the URLs this client builds where the recording
/// asked for something slightly different (the release lookup was recorded with `annotation`, the
/// release-group lookup with `releases`, the recording search with a trailing slash).
fn real_transport() -> ReplayTransport {
    let dir = real_dir();
    let mut t = ReplayTransport::from_dir(&dir).unwrap();
    for (file, url) in [
        ("release-ok-computer.json", format!("{MB}/release/{OK_COMPUTER}?inc={RELEASE_INC}&fmt=json")),
        (
            "release-group-ok-computer.json",
            format!("{MB}/release-group/{OK_COMPUTER_RG}?inc={RELEASE_GROUP_INC}&fmt=json"),
        ),
        ("search-recording-by-release.json", format!("{MB}/recording?query=reid:{OK_COMPUTER}&limit=1&fmt=json")),
    ] {
        let mut e = load_exchange(&dir.join("musicbrainz").join(file));
        e.request.url = url;
        t.add(e);
    }
    t
}

#[tokio::test(start_paused = true)]
async fn release_lookup_parses_the_full_release() {
    let (md, t) = client(real_transport(), settings(), None);
    let r = musicbrainz::release(&md, OK_COMPUTER).await.unwrap();

    // The request: no annotation (CC BY-NC-SA), the configured User-Agent, JSON.
    let sent = &t.received()[0];
    assert!(sent.url.contains("inc=artist-credits+labels+recordings"), "{}", sent.url);
    assert!(!sent.url.contains("annotation"));
    assert!(sent.header("user-agent").unwrap().starts_with("Auxiox/"));
    assert_eq!(sent.header("accept"), Some("application/json"));

    assert_eq!(r.id, OK_COMPUTER);
    assert_eq!(r.title, "OK Computer");
    assert_eq!(r.status.as_deref(), Some("Official"));
    assert_eq!(r.date.as_deref(), Some("1997-06-16"));
    assert_eq!(r.country.as_deref(), Some("GB"));
    assert_eq!(r.barcode.as_deref(), Some("724385522918"));
    assert_eq!(r.packaging.as_deref(), Some("Cardboard/Paper Sleeve"));
    assert_eq!(r.text_representation.as_ref().unwrap().language.as_deref(), Some("eng"));
    assert_eq!(musicbrainz::credit_text(&r.artist_credit), "Radiohead");
    assert_eq!(r.artist_credit[0].artist.id, RADIOHEAD);
    let caa = r.cover_art_archive.as_ref().unwrap();
    assert!(caa.front && caa.back && caa.artwork);
    assert_eq!(caa.count, 12);
    assert_eq!(r.release_events[0].area.as_ref().unwrap().iso_3166_1_codes, ["GB"]);

    let li = &r.label_info[0];
    assert_eq!(li.catalog_number.as_deref(), Some("NODATA 02"));
    let label = li.label.as_ref().unwrap();
    assert_eq!((label.name.as_str(), label.label_code), ("Parlophone", Some(299)));

    let rg = r.release_group.as_ref().unwrap();
    assert_eq!(rg.id, OK_COMPUTER_RG);
    assert_eq!(rg.primary_type.as_deref(), Some("Album"));
    assert_eq!(rg.first_release_date.as_deref(), Some("1997-05-21"));
    assert!(!rg.relations.is_empty(), "release-group-level relationships");

    // Two 12" vinyl discs, A1…D2.
    assert_eq!(r.media.len(), 2);
    assert_eq!(r.media.iter().map(|m| m.tracks.len()).sum::<usize>(), 12);
    assert_eq!(r.media[0].format.as_deref(), Some("12\" Vinyl"));
    assert_eq!(r.media[1].track_offset, Some(0));
    let airbag = &r.media[0].tracks[0];
    assert_eq!((airbag.number.as_str(), airbag.position, airbag.title.as_str()), ("A1", 1, "Airbag"));
    assert_eq!(airbag.length, Some(284000));
    assert_eq!(r.media[1].tracks.last().unwrap().number, "D2");

    // Release-level credits.
    let producers: Vec<&str> = r
        .relations
        .iter()
        .filter(|rel| rel.r#type == "producer")
        .map(|rel| rel.artist.as_ref().unwrap().name.as_str())
        .collect();
    assert_eq!(producers, ["Nigel Godrich", "Radiohead"]);
    let discogs = r.relations.iter().find(|rel| rel.r#type == "discogs").unwrap();
    assert_eq!(discogs.url_resource(), Some("https://www.discogs.com/release/216593"));
    assert_eq!(discogs.target_type, "url");
    let published = r.relations.iter().find(|rel| rel.r#type == "published").unwrap();
    assert_eq!(published.label.as_ref().unwrap().name, "Warner/Chappell Music, Inc.");

    // Recording → performance → work → writer.
    let rec = airbag.recording.as_ref().unwrap();
    assert_eq!(rec.id, "4a7fea2e-545b-4c63-bc9a-9943cc3a29d7");
    assert_eq!(rec.length, Some(284400));
    assert_eq!(rec.isrcs.len(), 2);
    assert!(!rec.video);
    let conductor = rec.relations.iter().find(|rel| rel.r#type == "conductor").unwrap();
    assert_eq!(
        (conductor.begin.as_deref(), conductor.end.as_deref(), conductor.ended),
        (Some("1996-07"), Some("1997-03"), true)
    );
    let perf = rec.relations.iter().find(|rel| rel.r#type == "performance").unwrap();
    assert_eq!(perf.direction, "forward");
    let work = perf.work.as_ref().unwrap();
    assert_eq!((work.title.as_str(), work.r#type.as_deref()), ("Airbag", Some("Song")));
    assert_eq!(work.iswcs, ["T-010.257.770-7"]);
    let writers: Vec<&str> = work
        .relations
        .iter()
        .filter(|rel| rel.r#type == "writer")
        .map(|rel| rel.artist.as_ref().unwrap().name.as_str())
        .collect();
    assert!(writers.contains(&"Thom Yorke") && writers.len() == 5, "{writers:?}");

    // Instrument attributes on recording-level artist relationships.
    let all_rels = r.media.iter().flat_map(|m| &m.tracks).flat_map(|t| &t.recording.as_ref().unwrap().relations);
    let guitar =
        all_rels.clone().find(|rel| rel.r#type == "instrument" && rel.attributes.iter().any(|a| a == "guitar"));
    assert!(guitar.unwrap().attribute_ids.contains_key("guitar"));
    assert!(all_rels.clone().any(|rel| rel.r#type == "remix" && rel.recording.is_some()));
    // Release-group → release-group relationships use the "release_group" key.
    let cover = rg.relations.iter().find(|rel| rel.r#type == "cover").unwrap();
    assert_eq!(cover.target_type, "release_group");
    assert!(!cover.release_group.as_ref().unwrap().title.is_empty());
}

#[tokio::test(start_paused = true)]
async fn release_search_builds_the_recorded_query() {
    let q = ReleaseQuery {
        title: Some("OK Computer".into()),
        artist: Some("Radiohead".into()),
        limit: 5,
        ..Default::default()
    };
    let recorded = load_exchange(&real_dir().join("musicbrainz/search-release-ok-computer.json"));
    assert_eq!(
        auxiox_metadata::http::canonical_url(&musicbrainz::release_search_url(MB, &q)),
        auxiox_metadata::http::canonical_url(&recorded.request.url)
    );

    let (md, _) = client(real_transport(), settings(), None);
    let hits = musicbrainz::search_releases(&md, &q).await.unwrap();
    assert_eq!(hits.len(), 5);
    let first = &hits[0];
    assert_eq!(first.score, 100);
    assert_eq!(first.id, "fba5f8fe-c6c8-4511-8562-c9febf482674");
    assert_eq!(first.title, "OK Computer");
    assert_eq!(first.track_count, Some(12));
    assert_eq!(first.media[0].format.as_deref(), Some("Cassette"));
    assert_eq!(first.media[0].track_count, 12);
    assert_eq!(first.label_info[0].catalog_number.as_deref(), Some("TCNODATA 02"));
    assert_eq!(first.release_group.as_ref().unwrap().primary_type.as_deref(), Some("Album"));
    assert_eq!(first.artist_credit[0].artist.id, RADIOHEAD);
    assert!(hits.iter().any(|h| h.country.as_deref() == Some("US") && h.date.as_deref() == Some("2008")));
}

#[tokio::test(start_paused = true)]
async fn artist_lookup_has_aliases_members_and_links() {
    let (md, _) = client(real_transport(), settings(), None);
    let a = musicbrainz::artist(&md, RADIOHEAD).await.unwrap();
    assert_eq!((a.name.as_str(), a.r#type.as_deref(), a.country.as_deref()), ("Radiohead", Some("Group"), Some("GB")));
    assert_eq!(a.life_span.begin.as_deref(), Some("1991"));
    assert!(!a.life_span.ended);
    assert_eq!(a.begin_area.as_ref().unwrap().name, "Abingdon-on-Thames");
    assert_eq!(a.isnis, ["0000000115475162"]);
    assert!(a.genres.iter().any(|g| g.name == "alternative rock" && g.count == 43));

    let alias = a.aliases.iter().find(|al| al.name == "Radio Head").unwrap();
    assert_eq!(alias.r#type.as_deref(), Some("Search hint"));
    assert!(!alias.primary);
    assert!(a.aliases.iter().any(|al| al.name == "レディオヘッド"));
    assert!(a.aliases.iter().any(|al| al.primary && al.locale.as_deref() == Some("en")));

    let mut members: Vec<&str> = a.members().map(|r| r.artist.as_ref().unwrap().name.as_str()).collect();
    members.sort();
    members.dedup();
    assert_eq!(members, ["Colin Greenwood", "Ed O’Brien", "Jonny Greenwood", "Philip Selway", "Thom Yorke"]);
    let colin = a.members().find(|r| r.artist.as_ref().unwrap().name == "Colin Greenwood").unwrap();
    assert!(colin.attributes.contains(&"original".to_owned()));
    assert_eq!(
        a.relations.iter().find(|r| r.r#type == "wikidata").and_then(|r| r.url_resource()),
        Some("https://www.wikidata.org/wiki/Q44190")
    );
}

#[tokio::test(start_paused = true)]
async fn url_lookup_finds_the_release_of_a_discogs_url() {
    let (md, _) = client(real_transport(), settings(), None);
    let u =
        musicbrainz::url_lookup(&md, "https://www.discogs.com/release/216593", "release-rels").await.unwrap().unwrap();
    assert_eq!(u.resource, "https://www.discogs.com/release/216593");
    let rel = &u.relations[0];
    assert_eq!((rel.r#type.as_str(), rel.target_type.as_str()), ("discogs", "release"));
    let release = rel.release.as_ref().unwrap();
    assert_eq!(release.id, OK_COMPUTER);
    assert_eq!(release.title, "OK Computer");
    assert_eq!(release.status, None, "null fields parse as None");
    assert_eq!(rel.target_id(), Some(OK_COMPUTER));
}

#[tokio::test(start_paused = true)]
async fn release_group_lookup() {
    let (md, t) = client(real_transport(), settings(), None);
    let rg = musicbrainz::release_group(&md, OK_COMPUTER_RG).await.unwrap();
    assert!(t.received()[0].url.contains("inc=artist-credits+url-rels+genres"));
    assert_eq!(rg.title, "OK Computer");
    assert_eq!(rg.primary_type.as_deref(), Some("Album"));
    assert!(rg.secondary_types.is_empty());
    assert_eq!(rg.first_release_date.as_deref(), Some("1997-05-21"));
    assert_eq!(rg.releases.len(), 25);
    assert_eq!(rg.releases[0].country.as_deref(), Some("JP"));
    let links: Vec<&str> = rg.relations.iter().filter_map(|r| r.url_resource()).collect();
    assert!(links.contains(&"https://www.wikidata.org/wiki/Q202996"));
    assert!(links.contains(&"https://www.discogs.com/master/21491"));
    assert!(!rg.genres.is_empty());
}

#[tokio::test(start_paused = true)]
async fn recording_search() {
    let (md, _) = client(real_transport(), settings(), None);
    let hits = musicbrainz::search_recordings(&md, &format!("reid:{OK_COMPUTER}"), 1).await.unwrap();
    assert_eq!(hits.len(), 1);
    let h = &hits[0];
    assert_eq!(h.score, 100);
    assert_eq!(h.recording.title, "Let Down");
    assert_eq!(h.recording.length, Some(299266));
    assert!(!h.recording.video, "null video parses as false");
    assert_eq!(h.recording.isrcs, ["GBBKS1700111", "GBAYE9701374"]);
    assert_eq!(h.recording.releases.len(), 55);
    let single = &h.recording.releases[0];
    assert_eq!(single.media[0].tracks[0].number, "6", "search results list the matching track as `track`");
    assert_eq!(single.media[0].track_offset, Some(5));
    assert!(h.recording.tags.iter().any(|t| t.name == "alternative rock"));
}

#[tokio::test(start_paused = true)]
async fn busy_503_is_retried_then_reported() {
    let (md, t) = client(real_transport(), settings(), None);
    let start = tokio::time::Instant::now();
    let err = md
        .get_json::<serde_json::Value>(
            Source::MusicBrainz,
            "https://musicbrainz.org/ws/2/release/00000000-0000-0000-0000-000000000000?fmt=json",
        )
        .await
        .unwrap_err();
    match &err {
        FetchError::Status { status: 503, body } => assert!(body.contains("currently busy"), "{body}"),
        other => panic!("unexpected {other:?}"),
    }
    assert_eq!(t.request_count(), 5, "one request and four retries");
    // Retry-After is 1 s; the backoff (1, 2, 4, 8 s) is longer.
    assert!(start.elapsed() >= Duration::from_secs(15), "{:?}", start.elapsed());
    let status = md.status().into_iter().find(|s| s.source == Source::MusicBrainz).unwrap();
    assert_eq!(status.requests, 5);
    assert!(status.last_error.unwrap().contains("503"));
}
