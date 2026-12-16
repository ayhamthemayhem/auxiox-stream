//! Provider clients against hand-written exchanges (tests/data).

mod common;

use auxiox_metadata::replay::ReplayTransport;
use auxiox_metadata::{FetchError, Source, acoustid, coverart, discogs, lastfm, listenbrainz, wikimedia};
use common::*;

const OK_COMPUTER: &str = "541a0976-ca45-3c0f-89e5-26bc376f58d1";

fn data() -> ReplayTransport {
    ReplayTransport::from_dir(&data_dir()).unwrap()
}

#[tokio::test(start_paused = true)]
async fn cover_art_archive() {
    let (md, t) = client(data(), settings(), None);
    let images = coverart::release_images(&md, OK_COMPUTER).await.unwrap();
    assert_eq!(images.len(), 2);
    let front = &images[0];
    assert_eq!(front.id, "4485432567", "numeric id becomes a string");
    assert!(front.front && front.approved && !front.back);
    assert_eq!(front.types, ["Front"]);
    assert!(front.thumbnails.s1200.as_deref().unwrap().ends_with("-1200.jpg"));
    assert!(front.thumbnails.small.as_deref().unwrap().ends_with("-250.jpg"));
    let back = &images[1];
    assert_eq!((back.id.as_str(), back.comment.as_str()), ("4485432999", ""));
    assert_eq!(back.types, ["Back", "Spine"]);
    assert_eq!(back.thumbnails.s500, None);

    // No artwork: 404 → empty list.
    let none = coverart::release_group_images(&md, "00000000-0000-0000-0000-000000000001").await.unwrap();
    assert!(none.is_empty());

    let bytes = coverart::download(&md, front.thumbnails.s250.as_deref().unwrap()).await.unwrap();
    assert_eq!(&bytes[..4], &[0xFF, 0xD8, 0xFF, 0xE0]);
    let download = t.received().pop().unwrap();
    assert_eq!(download.header("accept"), None, "binary downloads do not ask for JSON");
}

#[tokio::test(start_paused = true)]
async fn discogs_release_and_search() {
    let (md, t) = client(data(), settings(), None);
    let r = discogs::release(&md, 216593).await.unwrap();
    assert_eq!(t.received()[0].header("authorization"), Some(format!("Discogs token={DISCOGS_TOKEN}").as_str()));
    assert_eq!((r.id, r.title.as_str(), r.year, r.master_id), (216593, "OK Computer", Some(1997), Some(21491)));
    assert_eq!(r.notes, None);
    assert_eq!(r.released.as_deref(), Some("1997-06-16"));
    assert_eq!(r.formats[0].qty, "2");
    assert_eq!(r.formats[0].descriptions, ["LP", "Album"]);
    let godrich = &r.extraartists[0];
    assert_eq!(
        (godrich.anv.as_str(), godrich.role.as_str(), godrich.tracks.as_str()),
        ("N. Godrich", "Producer, Mixed By", "A1 to A3, B2")
    );
    assert_eq!(r.extraartists[1].id, 1149, "string ids are accepted");
    assert_eq!(r.tracklist[0].type_, "heading");
    assert_eq!(r.tracklist[1].extraartists[0].role, "Conductor");
    assert_eq!(r.tracklist[2].sub_tracks[0].title, "Part 1");
    assert_eq!(r.tracklist[2].sub_tracks[0].duration, "");
    let matrix = r.identifiers.iter().find(|i| i.r#type == "Matrix / Runout").unwrap();
    assert_eq!((matrix.value.as_str(), matrix.description.as_str()), ("NODATA 02 A-1", "Side A"));
    assert_eq!(r.labels[0].catno, "NODATA 02");
    assert_eq!(r.companies[1].entity_type_name, "Recorded At");
    assert_eq!(r.companies[1].catno, "");
    assert_eq!(r.images[0].width, 600);

    let q = discogs::DiscogsQuery { barcode: Some("724385522918".into()), ..Default::default() };
    let hits = discogs::search_releases(&md, &q).await.unwrap();
    assert_eq!(hits.len(), 1);
    let h = &hits[0];
    assert_eq!((h.id, h.year, h.master_id), (216593, Some(1997), Some(21491)));
    assert_eq!(h.barcode, ["724385522918", "7 24385 52291 8"]);
    assert_eq!(h.label[0], "Parlophone");
    assert_eq!(h.catno.as_deref(), Some("NODATA 02"));
    assert!(discogs::search_releases(&md, &discogs::DiscogsQuery::default()).await.unwrap().is_empty());
}

#[tokio::test(start_paused = true)]
async fn acoustid_lookup_and_error_21() {
    let (md, t) = client(data(), settings(), None);
    let results = acoustid::lookup(&md, "AQADtEmUaFKYJMmS-_x", 284).await.unwrap();
    let sent = &t.received()[0];
    assert_eq!(sent.header("acoustid-app-key"), Some(ACOUSTID_APP_KEY));
    assert_eq!(sent.header("acoustid-user-key"), Some(ACOUSTID_USER_KEY));
    assert_eq!(sent.header("content-type"), Some("application/x-www-form-urlencoded"));
    assert!(!sent.url.contains("SECRET"));
    assert_eq!(results.len(), 1);
    let r = &results[0];
    assert!((r.score - 0.973).abs() < 1e-9);
    assert_eq!(r.recordings[0].title.as_deref(), Some("Airbag"));
    assert_eq!(r.recordings[0].duration, Some(284.0));
    assert_eq!(r.recordings[0].releases, [OK_COMPUTER, "fba5f8fe-c6c8-4511-8562-c9febf482674"]);
    assert_eq!(r.recordings[1].title, None);
    assert!(r.recordings[1].releases.is_empty());

    let err = acoustid::lookup(&md, "AQADNOUSERKEY", 200).await.unwrap_err();
    assert_eq!(err, FetchError::Provider { code: 21, message: "user key required".into() });
}

#[tokio::test(start_paused = true)]
async fn wikidata_wikipedia_commons() {
    let (md, _) = client(data(), settings(), None);
    let e = wikimedia::wikidata_entity(&md, "Q44190").await.unwrap();
    assert_eq!(e.id, "Q44190");
    assert_eq!(e.sitelinks.get("enwiki").map(String::as_str), Some("Radiohead"));
    assert_eq!(e.sitelinks.get("frwiki").map(String::as_str), Some("Radiohead (groupe)"));
    assert_eq!(e.image_file.as_deref(), Some("Radiohead 2016.jpg"), "the deprecated P18 is skipped");
    assert_eq!(wikimedia::wikidata_entity(&md, "not-a-qid").await.unwrap_err(), FetchError::NotFound);

    let s = wikimedia::wikipedia_summary(&md, "en", "OK Computer").await.unwrap();
    assert_eq!(s.title, "OK Computer");
    assert_eq!(s.lang, "en");
    assert!(s.extract.starts_with("OK Computer is the third studio album"));
    assert_eq!(s.page_url, "https://en.wikipedia.org/wiki/OK_Computer");
    assert_eq!(s.wikibase_item.as_deref(), Some("Q202996"));
    // A slash in the title is percent-encoded; a missing page URL is built from the title.
    let acdc = wikimedia::wikipedia_summary(&md, "en", "AC/DC").await.unwrap();
    assert_eq!(acdc.page_url, "https://en.wikipedia.org/wiki/AC%2FDC");
    assert_eq!(acdc.lang, "en");

    let img = wikimedia::commons_image(&md, "File:Radiohead 2016.jpg").await.unwrap();
    assert_eq!(img.file_name, "Radiohead 2016.jpg");
    assert_eq!(img.url, "https://upload.wikimedia.org/wikipedia/commons/a/ab/Radiohead_2016.jpg");
    assert!(img.thumb_url.as_deref().unwrap().contains("1024px-"));
    assert_eq!((img.width, img.height), (Some(4000), Some(2667)));
    assert_eq!(img.artist.as_deref(), Some("Example Photographer"));
    assert_eq!(img.license_short_name.as_deref(), Some("CC BY-SA 4.0"));
    assert_eq!(img.license_url.as_deref(), Some("https://creativecommons.org/licenses/by-sa/4.0"));
    assert!(img.attribution_required);
    assert_eq!(img.credit.as_deref(), Some("Own work"));
    assert_eq!(img.description_url.as_deref(), Some("https://commons.wikimedia.org/wiki/File:Radiohead_2016.jpg"));
    assert_eq!(wikimedia::commons_image(&md, "No such file.jpg").await.unwrap_err(), FetchError::NotFound);
}

#[tokio::test(start_paused = true)]
async fn lastfm_info_not_found_and_bad_key() {
    let (md, t) = client(data(), settings(), None);
    let album = lastfm::album_info(&md, "Radiohead", "OK Computer").await.unwrap();
    assert!(t.received()[0].url.contains(&format!("api_key={LASTFM_KEY}")));
    assert_eq!(album.listeners, Some(2345678));
    assert_eq!(album.playcount, Some(123456789));
    assert_eq!(album.tags, ["alternative", "rock"]);
    assert_eq!(album.url.as_deref(), Some("https://www.last.fm/music/Radiohead/OK+Computer"));

    let artist = lastfm::artist_info(&md, "Radiohead").await.unwrap();
    assert_eq!((artist.listeners, artist.playcount), (Some(6012345), Some(712345678)));
    assert_eq!(artist.tags, ["alternative"], "a single tag object is accepted");

    assert_eq!(lastfm::album_info(&md, "Radiohead", "No Such Album").await.unwrap_err(), FetchError::NotFound);

    let err = lastfm::artist_info(&md, "Key Test").await.unwrap_err();
    assert!(matches!(err, FetchError::Provider { code: 10, .. }), "{err:?}");
    let requests = t.request_count();
    assert!(matches!(lastfm::artist_info(&md, "Radiohead").await, Err(FetchError::Unavailable(_))));
    assert_eq!(t.request_count(), requests, "an invalid key stops Last.fm calls");
    assert!(matches!(md.check(Source::LastFm), Err(FetchError::Unavailable(_))));
}

#[tokio::test(start_paused = true)]
async fn listenbrainz_popularity() {
    let (md, t) = client(data(), settings(), None);
    let ids =
        vec!["b1392450-e666-3926-a536-22c65f834433".to_owned(), "00000000-0000-0000-0000-000000000000".to_owned()];
    let p = listenbrainz::release_group_popularity(&md, &ids).await.unwrap();
    assert_eq!(t.received()[0].header("content-type"), Some("application/json"));
    assert_eq!(p.len(), 2);
    assert_eq!(p[0].mbid, ids[0]);
    assert_eq!((p[0].total_listen_count, p[0].total_user_count), (Some(12345678), Some(456789)));
    assert_eq!((p[1].mbid.as_str(), p[1].total_listen_count, p[1].total_user_count), (ids[1].as_str(), None, None));

    let rec =
        listenbrainz::recording_popularity(&md, &["4a7fea2e-545b-4c63-bc9a-9943cc3a29d7".to_owned()]).await.unwrap();
    assert_eq!(
        (rec[0].mbid.as_str(), rec[0].total_listen_count),
        ("4a7fea2e-545b-4c63-bc9a-9943cc3a29d7", Some(987654))
    );
    let art = listenbrainz::artist_popularity(&md, &["a74b1b7f-71a5-4011-9441-d0b5e4122711".to_owned()]).await.unwrap();
    assert_eq!(art[0].total_user_count, Some(2000000));
    assert!(listenbrainz::artist_popularity(&md, &[]).await.unwrap().is_empty());
}
