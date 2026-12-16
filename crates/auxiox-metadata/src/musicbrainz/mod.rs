//! MusicBrainz web service client (`/ws/2`, JSON). Base URL: `metadata.musicbrainz_base_url`.
//! See docs/external-apis.md#musicbrainz-metadata-m2.

mod types;

use serde::Deserialize;
pub use types::*;

use crate::http::{FetchError, Metadata, Source};
use crate::util::{de, encode_path_segment};

/// Includes for a full release lookup: everything the album page and the credit merge need.
/// `annotation` is left out: annotations are CC BY-NC-SA, not CC0.
pub const RELEASE_INC: &str = "artist-credits+labels+recordings+release-groups+media+isrcs+artist-rels+recording-rels+work-rels+recording-level-rels+work-level-rels+place-rels+url-rels+label-rels+release-group-rels+release-group-level-rels+genres";
/// Includes for a release-group lookup.
pub const RELEASE_GROUP_INC: &str = "artist-credits+url-rels+genres";
/// Includes for an artist lookup (members come from "member of band" artist relationships).
pub const ARTIST_INC: &str = "aliases+artist-rels+url-rels+genres";
/// Includes for label and place lookups.
pub const LABEL_INC: &str = "aliases+url-rels";
pub const PLACE_INC: &str = "aliases+url-rels";

/// Most release groups followed by [`browse_release_groups_of_artist`].
const MAX_BROWSED_RELEASE_GROUPS: usize = 500;
const BROWSE_LIMIT: usize = 100;

/// A release search. Fields left `None` are not part of the query.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ReleaseQuery {
    pub title: Option<String>,
    pub artist: Option<String>,
    pub barcode: Option<String>,
    pub catalog_number: Option<String>,
    pub track_count: Option<u32>,
    /// 1–100; 0 means 25.
    pub limit: u32,
}

/// Builds `<base>/<segments…>?<params…>&fmt=json`. An `inc` value uses `+` between includes.
fn ws_url(base: &str, segments: &[&str], params: &[(&str, &str)]) -> String {
    let mut url = base.trim_end_matches('/').to_owned();
    for s in segments {
        url.push('/');
        url.push_str(&encode_path_segment(s));
    }
    let mut pairs: Vec<(&str, String)> = Vec::with_capacity(params.len() + 1);
    for (k, v) in params {
        // `+` separates includes and is a space once decoded: send it as `+`, like the docs do.
        let v = if *k == "inc" { v.replace('+', " ") } else { (*v).to_owned() };
        pairs.push((k, v));
    }
    pairs.push(("fmt", "json".to_owned()));
    let pairs: Vec<(&str, &str)> = pairs.iter().map(|(k, v)| (*k, v.as_str())).collect();
    url.push('?');
    url.push_str(&crate::util::form_encode(&pairs));
    url
}

fn base(md: &Metadata) -> String {
    md.settings().musicbrainz_base().to_owned()
}

/// Escapes Lucene query syntax characters with a backslash.
pub fn lucene_escape(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for c in s.chars() {
        if matches!(
            c,
            '+' | '-'
                | '&'
                | '|'
                | '!'
                | '('
                | ')'
                | '{'
                | '}'
                | '['
                | ']'
                | '^'
                | '"'
                | '~'
                | '*'
                | '?'
                | ':'
                | '\\'
                | '/'
        ) {
            out.push('\\');
        }
        out.push(c);
    }
    out
}

/// The Lucene query of a [`ReleaseQuery`]: `release:"…" AND artist:"…" AND barcode:… AND catno:"…" AND tracks:N`.
pub fn release_search_query(q: &ReleaseQuery) -> String {
    let mut parts = Vec::new();
    let present = |v: &Option<String>| v.as_deref().map(str::trim).filter(|s| !s.is_empty()).map(lucene_escape);
    if let Some(t) = present(&q.title) {
        parts.push(format!("release:\"{t}\""));
    }
    if let Some(a) = present(&q.artist) {
        parts.push(format!("artist:\"{a}\""));
    }
    if let Some(b) = present(&q.barcode) {
        parts.push(format!("barcode:{b}"));
    }
    if let Some(c) = present(&q.catalog_number) {
        parts.push(format!("catno:\"{c}\""));
    }
    if let Some(n) = q.track_count {
        parts.push(format!("tracks:{n}"));
    }
    parts.join(" AND ")
}

/// `GET <base>/release?query=<Lucene>&limit=N&fmt=json`.
pub fn release_search_url(base: &str, q: &ReleaseQuery) -> String {
    let limit = if q.limit == 0 { 25 } else { q.limit.min(100) };
    ws_url(base, &["release"], &[("query", &release_search_query(q)), ("limit", &limit.to_string())])
}

/// Full release lookup: `GET /release/{mbid}?inc=`[`RELEASE_INC`].
pub async fn release(md: &Metadata, mbid: &str) -> Result<Release, FetchError> {
    md.get_json(Source::MusicBrainz, &ws_url(&base(md), &["release", mbid], &[("inc", RELEASE_INC)])).await
}

#[derive(Deserialize, Default)]
#[serde(default)]
struct ReleaseSearchPage {
    #[serde(deserialize_with = "de::nn")]
    releases: Vec<ReleaseHit>,
}

#[derive(Deserialize, Default)]
#[serde(default)]
struct RecordingSearchPage {
    #[serde(deserialize_with = "de::nn")]
    recordings: Vec<RecordingHit>,
}

fn fill_track_counts(hits: &mut [ReleaseHit]) {
    for h in hits {
        if h.track_count.is_none() && !h.media.is_empty() {
            h.track_count = Some(h.media.iter().map(|m| m.track_count).sum());
        }
    }
}

/// Release search: `GET /release?query=…` (see [`release_search_url`]). No query fields: no request, no hits.
pub async fn search_releases(md: &Metadata, q: &ReleaseQuery) -> Result<Vec<ReleaseHit>, FetchError> {
    if release_search_query(q).is_empty() {
        return Ok(Vec::new());
    }
    let page: ReleaseSearchPage = md.get_json(Source::MusicBrainz, &release_search_url(&base(md), q)).await?;
    let mut hits = page.releases;
    fill_track_counts(&mut hits);
    Ok(hits)
}

/// Recording search with a raw Lucene query (build it with [`lucene_escape`]):
/// `GET /recording?query=…&limit=N`. `limit` 0 means 25.
pub async fn search_recordings(md: &Metadata, query: &str, limit: u32) -> Result<Vec<RecordingHit>, FetchError> {
    let limit = if limit == 0 { 25 } else { limit.min(100) };
    let url = ws_url(&base(md), &["recording"], &[("query", query), ("limit", &limit.to_string())]);
    let page: RecordingSearchPage = md.get_json(Source::MusicBrainz, &url).await?;
    Ok(page.recordings)
}

#[derive(Deserialize, Default)]
#[serde(default, rename_all = "kebab-case")]
struct ReleaseGroupBrowsePage {
    #[serde(deserialize_with = "de::nn")]
    release_groups: Vec<ReleaseGroup>,
    #[serde(deserialize_with = "de::opt_u32")]
    release_group_count: Option<u32>,
}

/// The other editions of a release group: `GET /release?release-group={mbid}&inc=labels+media&limit=100`
/// (first 100). Scores are 0.
pub async fn browse_releases_of_group(md: &Metadata, rg_mbid: &str) -> Result<Vec<ReleaseHit>, FetchError> {
    let url = ws_url(&base(md), &["release"], &[("release-group", rg_mbid), ("inc", "labels+media"), ("limit", "100")]);
    let page: ReleaseSearchPage = md.get_json(Source::MusicBrainz, &url).await?;
    let mut hits = page.releases;
    fill_track_counts(&mut hits);
    Ok(hits)
}

/// Release-group lookup: `GET /release-group/{mbid}?inc=`[`RELEASE_GROUP_INC`].
pub async fn release_group(md: &Metadata, mbid: &str) -> Result<ReleaseGroup, FetchError> {
    md.get_json(Source::MusicBrainz, &ws_url(&base(md), &["release-group", mbid], &[("inc", RELEASE_GROUP_INC)])).await
}

/// An artist's release groups: `GET /release-group?artist={mbid}&limit=100&offset=…`, following
/// pages up to 500 items.
pub async fn browse_release_groups_of_artist(
    md: &Metadata,
    artist_mbid: &str,
) -> Result<Vec<ReleaseGroup>, FetchError> {
    let base = base(md);
    let mut all = Vec::new();
    loop {
        let offset = all.len().to_string();
        let url = ws_url(
            &base,
            &["release-group"],
            &[("artist", artist_mbid), ("limit", &BROWSE_LIMIT.to_string()), ("offset", &offset)],
        );
        let page: ReleaseGroupBrowsePage = md.get_json(Source::MusicBrainz, &url).await?;
        let got = page.release_groups.len();
        all.extend(page.release_groups);
        let total = page.release_group_count.map_or(usize::MAX, |c| c as usize);
        if got == 0 || all.len() >= total || all.len() >= MAX_BROWSED_RELEASE_GROUPS {
            break;
        }
    }
    all.truncate(MAX_BROWSED_RELEASE_GROUPS);
    Ok(all)
}

/// Artist lookup: `GET /artist/{mbid}?inc=`[`ARTIST_INC`].
pub async fn artist(md: &Metadata, mbid: &str) -> Result<Artist, FetchError> {
    md.get_json(Source::MusicBrainz, &ws_url(&base(md), &["artist", mbid], &[("inc", ARTIST_INC)])).await
}

/// Label lookup: `GET /label/{mbid}?inc=`[`LABEL_INC`].
pub async fn label(md: &Metadata, mbid: &str) -> Result<Label, FetchError> {
    md.get_json(Source::MusicBrainz, &ws_url(&base(md), &["label", mbid], &[("inc", LABEL_INC)])).await
}

/// Place lookup: `GET /place/{mbid}?inc=`[`PLACE_INC`].
pub async fn place(md: &Metadata, mbid: &str) -> Result<Place, FetchError> {
    md.get_json(Source::MusicBrainz, &ws_url(&base(md), &["place", mbid], &[("inc", PLACE_INC)])).await
}

/// The MusicBrainz entity of an external URL (a Discogs release, a Wikidata item, …):
/// `GET /url?resource=<url>&inc=<inc>` (`inc` like "release-rels+artist-rels"; may be empty).
/// An unknown URL is `Ok(None)`.
pub async fn url_lookup(md: &Metadata, resource: &str, inc: &str) -> Result<Option<UrlEntity>, FetchError> {
    let mut params = vec![("resource", resource)];
    if !inc.trim().is_empty() {
        params.push(("inc", inc));
    }
    match md.get_json(Source::MusicBrainz, &ws_url(&base(md), &["url"], &params)).await {
        Ok(u) => Ok(Some(u)),
        Err(FetchError::NotFound) => Ok(None),
        Err(e) => Err(e),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn query_escapes_lucene_syntax() {
        let q = ReleaseQuery {
            title: Some("Help! (Remastered)".into()),
            artist: Some("AC/DC".into()),
            barcode: Some("724385522918".into()),
            catalog_number: Some("NODATA 02".into()),
            track_count: Some(12),
            limit: 5,
        };
        assert_eq!(
            release_search_query(&q),
            r#"release:"Help\! \(Remastered\)" AND artist:"AC\/DC" AND barcode:724385522918 AND catno:"NODATA 02" AND tracks:12"#
        );
        let url = release_search_url("https://musicbrainz.org/ws/2/", &q);
        assert!(url.starts_with("https://musicbrainz.org/ws/2/release?query=release%3A%22Help%5C%21"));
        assert!(url.ends_with("&limit=5&fmt=json"));
    }

    #[test]
    fn inc_is_sent_with_plus() {
        let url = ws_url("https://mb.example/ws/2", &["artist", "a b"], &[("inc", "aliases+url-rels")]);
        assert_eq!(url, "https://mb.example/ws/2/artist/a%20b?inc=aliases+url-rels&fmt=json");
        assert!(!RELEASE_INC.contains("annotation"));
    }
}
