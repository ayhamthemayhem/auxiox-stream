//! Last.fm client (`https://ws.audioscrobbler.com/2.0/`, `api_key` query parameter, `format=json`).
//!
//! UNVERIFIED: the Last.fm method documentation could not be read; `album.getInfo` and
//! `artist.getInfo` shapes are the long-standing ones (docs/external-apis.md#lastfm-m2-optional).
//! Answers are parsed leniently: numbers come as strings, `tags` may be `""`, and a single tag may
//! not be wrapped in a list.

use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::http::{FetchError, Metadata, Source};
use crate::util::form_encode;

pub const BASE_URL: &str = "https://ws.audioscrobbler.com/2.0/";

/// Listener and play counts and folksonomy tags of an album or artist.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct LastFmStats {
    pub listeners: Option<u64>,
    pub playcount: Option<u64>,
    /// Top tags, most used first.
    pub tags: Vec<String>,
    /// The Last.fm page (for the "powered by" link).
    pub url: Option<String>,
}

fn number(v: Option<&Value>) -> Option<u64> {
    match v? {
        Value::Number(n) => n.as_u64(),
        Value::String(s) => s.trim().parse().ok(),
        _ => None,
    }
}

fn tags(v: Option<&Value>) -> Vec<String> {
    let list = match v.and_then(|t| t.get("tag")) {
        Some(Value::Array(items)) => items.iter().collect(),
        Some(one @ Value::Object(_)) => vec![one],
        _ => Vec::new(),
    };
    list.into_iter().filter_map(|t| t.get("name")?.as_str()).map(str::to_owned).collect()
}

fn stats(entity: &Value) -> LastFmStats {
    LastFmStats {
        listeners: number(entity.get("listeners")).or_else(|| number(entity.pointer("/stats/listeners"))),
        playcount: number(entity.get("playcount")).or_else(|| number(entity.pointer("/stats/playcount"))),
        tags: tags(entity.get("tags")),
        url: entity.get("url").and_then(Value::as_str).filter(|s| !s.is_empty()).map(str::to_owned),
    }
}

async fn call(md: &Metadata, method: &str, params: &[(&str, &str)], root: &str) -> Result<LastFmStats, FetchError> {
    let key = md.settings().lastfm_api_key().unwrap_or_default().to_owned();
    let mut pairs = vec![("method", method)];
    pairs.extend_from_slice(params);
    pairs.push(("autocorrect", "1"));
    pairs.push(("api_key", &key));
    pairs.push(("format", "json"));
    let url = format!("{BASE_URL}?{}", form_encode(&pairs));
    let v: Value = md.get_json(Source::LastFm, &url).await?;
    let entity = v.get(root).ok_or_else(|| FetchError::Decode(format!("Last.fm: no `{root}` in the answer")))?;
    Ok(stats(entity))
}

/// `album.getInfo` (`autocorrect=1`). Error 6 ("not found") is [`FetchError::NotFound`].
pub async fn album_info(md: &Metadata, artist: &str, album: &str) -> Result<LastFmStats, FetchError> {
    call(md, "album.getinfo", &[("artist", artist), ("album", album)], "album").await
}

/// `artist.getInfo` (`autocorrect=1`). Error 6 ("not found") is [`FetchError::NotFound`].
pub async fn artist_info(md: &Metadata, artist: &str) -> Result<LastFmStats, FetchError> {
    call(md, "artist.getinfo", &[("artist", artist)], "artist").await
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lenient_shapes() {
        let v = serde_json::json!({ "listeners": "12", "playcount": 34, "tags": "", "url": "" });
        assert_eq!(stats(&v), LastFmStats { listeners: Some(12), playcount: Some(34), tags: vec![], url: None });
        let v = serde_json::json!({ "stats": { "listeners": "5" }, "tags": { "tag": { "name": "rock" } } });
        let s = stats(&v);
        assert_eq!((s.listeners, s.tags), (Some(5), vec!["rock".to_owned()]));
    }
}
