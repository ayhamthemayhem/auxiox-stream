//! ListenBrainz popularity client (`https://api.listenbrainz.org`).
//! See docs/external-apis.md#listenbrainz-m2-optional and
//! <https://listenbrainz.readthedocs.io/en/latest/users/api/popularity.html> (checked 2026-12-16).

use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use crate::http::{FetchError, FetchRequest, Metadata, Source};

pub const BASE_URL: &str = "https://api.listenbrainz.org";

/// Global listen counts of one entity; `None` counts mean ListenBrainz has no data for it.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Popularity {
    pub mbid: String,
    pub total_listen_count: Option<u64>,
    pub total_user_count: Option<u64>,
}

async fn popularity(
    md: &Metadata,
    path: &str,
    list_key: &str,
    id_key: &str,
    mbids: &[String],
) -> Result<Vec<Popularity>, FetchError> {
    if mbids.is_empty() {
        return Ok(Vec::new());
    }
    let req = FetchRequest::post_json(Source::ListenBrainz, format!("{BASE_URL}{path}"), &json!({ list_key: mbids }));
    let v: Value = md.fetch_json(req).await?;
    let items = v.as_array().ok_or_else(|| FetchError::Decode("ListenBrainz: expected a list".into()))?;
    Ok(items
        .iter()
        .map(|item| {
            let mbid = item
                .get(id_key)
                .and_then(Value::as_str)
                .or_else(|| item.as_object()?.iter().find(|(k, _)| k.ends_with("_mbid")).and_then(|(_, v)| v.as_str()))
                .unwrap_or_default()
                .to_owned();
            Popularity {
                mbid,
                total_listen_count: item.get("total_listen_count").and_then(Value::as_u64),
                total_user_count: item.get("total_user_count").and_then(Value::as_u64),
            }
        })
        .collect())
}

/// `POST /1/popularity/release-group` with `{"release_group_mbids": […]}`. Results keep the input order.
pub async fn release_group_popularity(md: &Metadata, mbids: &[String]) -> Result<Vec<Popularity>, FetchError> {
    popularity(md, "/1/popularity/release-group", "release_group_mbids", "release_group_mbid", mbids).await
}

/// `POST /1/popularity/recording` with `{"recording_mbids": […]}`.
pub async fn recording_popularity(md: &Metadata, mbids: &[String]) -> Result<Vec<Popularity>, FetchError> {
    popularity(md, "/1/popularity/recording", "recording_mbids", "recording_mbid", mbids).await
}

/// `POST /1/popularity/artist` with `{"artist_mbids": […]}`.
pub async fn artist_popularity(md: &Metadata, mbids: &[String]) -> Result<Vec<Popularity>, FetchError> {
    popularity(md, "/1/popularity/artist", "artist_mbids", "artist_mbid", mbids).await
}
