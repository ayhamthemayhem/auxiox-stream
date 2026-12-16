//! Cover Art Archive client (`https://coverartarchive.org`). See docs/external-apis.md#cover-art-archive-m2.

use serde::{Deserialize, Serialize};

use crate::http::{FetchError, Metadata, Source};
use crate::util::{de, encode_path_segment};

pub const BASE_URL: &str = "https://coverartarchive.org";

/// One image of a release or release group.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct CaaImage {
    /// The image id (a JSON number or string in the answer).
    #[serde(deserialize_with = "de::string")]
    pub id: String,
    /// "Front", "Back", "Booklet", "Medium", "Tray", …
    #[serde(deserialize_with = "de::string_list")]
    pub types: Vec<String>,
    #[serde(deserialize_with = "de::nn")]
    pub front: bool,
    #[serde(deserialize_with = "de::nn")]
    pub back: bool,
    #[serde(deserialize_with = "de::nn")]
    pub approved: bool,
    #[serde(deserialize_with = "de::nn")]
    pub comment: String,
    /// Full-size image URL (answers 307 to archive.org).
    #[serde(deserialize_with = "de::nn")]
    pub image: String,
    #[serde(deserialize_with = "de::nn")]
    pub thumbnails: CaaThumbs,
}

/// Thumbnail URLs. `small` and `large` are deprecated aliases of 250 and 500.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct CaaThumbs {
    #[serde(rename = "250")]
    pub s250: Option<String>,
    #[serde(rename = "500")]
    pub s500: Option<String>,
    #[serde(rename = "1200")]
    pub s1200: Option<String>,
    pub small: Option<String>,
    pub large: Option<String>,
}

#[derive(Deserialize, Default)]
#[serde(default)]
struct ImageList {
    #[serde(deserialize_with = "de::nn")]
    images: Vec<CaaImage>,
}

async fn images(md: &Metadata, kind: &str, mbid: &str) -> Result<Vec<CaaImage>, FetchError> {
    let url = format!("{BASE_URL}/{kind}/{}/", encode_path_segment(mbid));
    match md.get_json::<ImageList>(Source::CoverArt, &url).await {
        Ok(list) => Ok(list.images),
        Err(FetchError::NotFound) => Ok(Vec::new()),
        Err(e) => Err(e),
    }
}

/// `GET /release/{mbid}/`. No artwork (404) is an empty list.
pub async fn release_images(md: &Metadata, mbid: &str) -> Result<Vec<CaaImage>, FetchError> {
    images(md, "release", mbid).await
}

/// `GET /release-group/{mbid}/` (the images of the group's chosen release). No artwork (404) is an empty list.
pub async fn release_group_images(md: &Metadata, rg_mbid: &str) -> Result<Vec<CaaImage>, FetchError> {
    images(md, "release-group", rg_mbid).await
}

/// Downloads an image (`image` or a thumbnail URL), following the redirect to archive.org.
/// Cached for a year.
pub async fn download(md: &Metadata, url: &str) -> Result<Vec<u8>, FetchError> {
    md.download(Source::CoverArt, url).await
}
