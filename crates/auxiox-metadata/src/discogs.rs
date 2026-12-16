//! Discogs client (`https://api.discogs.com`, personal access token required).
//!
//! UNVERIFIED: the Discogs developer documentation could not be read (bot challenge); the shapes
//! below are the ones observed and long documented (docs/external-apis.md#discogs-m2). Every
//! field is lenient: missing values default, numbers may come as strings.

use serde::{Deserialize, Serialize};

use crate::http::{FetchError, FetchRequest, Metadata, Source};
use crate::util::{de, form_encode};

pub const BASE_URL: &str = "https://api.discogs.com";

/// A credited artist (`artists[]`, `extraartists[]`).
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct DiscogsArtist {
    #[serde(deserialize_with = "de::u64_or_zero")]
    pub id: u64,
    #[serde(deserialize_with = "de::string")]
    pub name: String,
    /// Artist name variation (the name as credited).
    #[serde(deserialize_with = "de::string")]
    pub anv: String,
    /// Join phrase to the next artist.
    #[serde(deserialize_with = "de::string")]
    pub join: String,
    /// "Producer", "Bass [Fretless]", "Written-By", …
    #[serde(deserialize_with = "de::string")]
    pub role: String,
    /// Track positions/ranges the credit applies to ("A1 to A3, B2"); empty: the whole release.
    #[serde(deserialize_with = "de::string")]
    pub tracks: String,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct DiscogsTrack {
    #[serde(deserialize_with = "de::string")]
    pub position: String,
    /// "track", "heading", "index".
    #[serde(deserialize_with = "de::string")]
    pub type_: String,
    #[serde(deserialize_with = "de::string")]
    pub title: String,
    /// "4:44"; may be empty.
    #[serde(deserialize_with = "de::string")]
    pub duration: String,
    #[serde(deserialize_with = "de::nn")]
    pub artists: Vec<DiscogsArtist>,
    #[serde(deserialize_with = "de::nn")]
    pub extraartists: Vec<DiscogsArtist>,
    /// Sub-tracks of an "index" track.
    #[serde(deserialize_with = "de::nn")]
    pub sub_tracks: Vec<DiscogsTrack>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct DiscogsFormat {
    /// "Vinyl", "CD", …
    #[serde(deserialize_with = "de::string")]
    pub name: String,
    /// Quantity, a string in the answer ("2").
    #[serde(deserialize_with = "de::string")]
    pub qty: String,
    /// "LP", "Album", "Reissue", …
    #[serde(deserialize_with = "de::string_list")]
    pub descriptions: Vec<String>,
    #[serde(deserialize_with = "de::string")]
    pub text: String,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct DiscogsIdentifier {
    /// "Barcode", "Matrix / Runout", "Label Code", …
    #[serde(deserialize_with = "de::string")]
    pub r#type: String,
    #[serde(deserialize_with = "de::string")]
    pub value: String,
    #[serde(deserialize_with = "de::string")]
    pub description: String,
}

/// A label or company entry.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct DiscogsLabel {
    #[serde(deserialize_with = "de::u64_or_zero")]
    pub id: u64,
    #[serde(deserialize_with = "de::string")]
    pub name: String,
    #[serde(deserialize_with = "de::string")]
    pub catno: String,
    /// "Label", "Recorded At", "Pressed By", …
    #[serde(deserialize_with = "de::string")]
    pub entity_type_name: String,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct DiscogsImage {
    /// "primary" or "secondary".
    #[serde(deserialize_with = "de::string")]
    pub r#type: String,
    #[serde(deserialize_with = "de::string")]
    pub uri: String,
    #[serde(deserialize_with = "de::string")]
    pub uri150: String,
    #[serde(deserialize_with = "de::u32_or_zero")]
    pub width: u32,
    #[serde(deserialize_with = "de::u32_or_zero")]
    pub height: u32,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct DiscogsRelease {
    #[serde(deserialize_with = "de::u64_or_zero")]
    pub id: u64,
    #[serde(deserialize_with = "de::string")]
    pub title: String,
    #[serde(deserialize_with = "de::opt_u32")]
    pub year: Option<u32>,
    /// "1997-06-16", "1997-00-00", "1997".
    #[serde(deserialize_with = "de::opt_string")]
    pub released: Option<String>,
    #[serde(deserialize_with = "de::opt_string")]
    pub country: Option<String>,
    #[serde(deserialize_with = "de::opt_string")]
    pub notes: Option<String>,
    #[serde(deserialize_with = "de::opt_u64")]
    pub master_id: Option<u64>,
    /// Link to the release on discogs.com (for the attribution link).
    #[serde(deserialize_with = "de::string")]
    pub uri: String,
    #[serde(deserialize_with = "de::nn")]
    pub artists: Vec<DiscogsArtist>,
    #[serde(deserialize_with = "de::nn")]
    pub extraartists: Vec<DiscogsArtist>,
    #[serde(deserialize_with = "de::nn")]
    pub tracklist: Vec<DiscogsTrack>,
    #[serde(deserialize_with = "de::nn")]
    pub formats: Vec<DiscogsFormat>,
    #[serde(deserialize_with = "de::nn")]
    pub identifiers: Vec<DiscogsIdentifier>,
    #[serde(deserialize_with = "de::nn")]
    pub labels: Vec<DiscogsLabel>,
    #[serde(deserialize_with = "de::nn")]
    pub companies: Vec<DiscogsLabel>,
    #[serde(deserialize_with = "de::string_list")]
    pub genres: Vec<String>,
    #[serde(deserialize_with = "de::string_list")]
    pub styles: Vec<String>,
    #[serde(deserialize_with = "de::nn")]
    pub images: Vec<DiscogsImage>,
}

/// A database search. Fields left `None` are not sent.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct DiscogsQuery {
    pub barcode: Option<String>,
    pub catno: Option<String>,
    pub label: Option<String>,
    pub release_title: Option<String>,
    pub artist: Option<String>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct DiscogsHit {
    #[serde(deserialize_with = "de::u64_or_zero")]
    pub id: u64,
    /// "Artist - Title".
    #[serde(deserialize_with = "de::string")]
    pub title: String,
    /// A string in search answers ("1997").
    #[serde(deserialize_with = "de::opt_u32")]
    pub year: Option<u32>,
    #[serde(deserialize_with = "de::opt_string")]
    pub country: Option<String>,
    #[serde(deserialize_with = "de::opt_string")]
    pub catno: Option<String>,
    #[serde(deserialize_with = "de::string_list")]
    pub barcode: Vec<String>,
    #[serde(deserialize_with = "de::string_list")]
    pub label: Vec<String>,
    #[serde(deserialize_with = "de::string_list")]
    pub format: Vec<String>,
    #[serde(deserialize_with = "de::opt_u64")]
    pub master_id: Option<u64>,
}

#[derive(Deserialize, Default)]
#[serde(default)]
struct SearchPage {
    #[serde(deserialize_with = "de::nn")]
    results: Vec<DiscogsHit>,
}

fn request(md: &Metadata, url: String) -> FetchRequest {
    let mut req = FetchRequest::get(Source::Discogs, url);
    if let Some(token) = md.settings().discogs_token() {
        req = req.header("Authorization", format!("Discogs token={token}"));
    }
    req
}

/// `GET /releases/{id}`.
pub async fn release(md: &Metadata, id: u64) -> Result<DiscogsRelease, FetchError> {
    md.fetch_json(request(md, format!("{BASE_URL}/releases/{id}"))).await
}

/// `GET /database/search?type=release&barcode=…&catno=…&label=…&release_title=…&artist=…` (first page).
/// An empty query sends nothing and finds nothing.
pub async fn search_releases(md: &Metadata, q: &DiscogsQuery) -> Result<Vec<DiscogsHit>, FetchError> {
    let mut params: Vec<(&str, &str)> = vec![("type", "release")];
    for (name, value) in [
        ("barcode", &q.barcode),
        ("catno", &q.catno),
        ("label", &q.label),
        ("release_title", &q.release_title),
        ("artist", &q.artist),
    ] {
        if let Some(v) = value.as_deref().map(str::trim).filter(|v| !v.is_empty()) {
            params.push((name, v));
        }
    }
    if params.len() == 1 {
        return Ok(Vec::new());
    }
    let url = format!("{BASE_URL}/database/search?{}", form_encode(&params));
    let page: SearchPage = md.fetch_json(request(md, url)).await?;
    Ok(page.results)
}
