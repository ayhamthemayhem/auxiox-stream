//! AcoustID client (`https://api.acoustid.org/v2`). Needs the application key and the user key
//! (docs/decisions/0004-acoustid-keys.md); both go in headers, never in the URL.
//! See docs/external-apis.md#acoustid-m2.

use serde::de::Deserializer;
use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::http::{FetchError, FetchRequest, Metadata, Source};
use crate::util::de;

pub const BASE_URL: &str = "https://api.acoustid.org/v2";

/// One AcoustID track matching the fingerprint.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct AcoustIdResult {
    /// AcoustID track id.
    #[serde(deserialize_with = "de::string")]
    pub id: String,
    /// 0.0–1.0.
    #[serde(deserialize_with = "de::f64_or_zero")]
    pub score: f64,
    #[serde(deserialize_with = "de::nn")]
    pub recordings: Vec<AcoustIdRecording>,
}

/// A MusicBrainz recording linked to the AcoustID track.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct AcoustIdRecording {
    /// Recording MBID.
    #[serde(deserialize_with = "de::string")]
    pub id: String,
    #[serde(deserialize_with = "de::opt_string")]
    pub title: Option<String>,
    /// Seconds.
    #[serde(deserialize_with = "de::opt_f64")]
    pub duration: Option<f64>,
    /// Release MBIDs (`meta=releaseids`).
    #[serde(deserialize_with = "release_ids")]
    pub releases: Vec<String>,
}

/// `[{"id": "…"}, …]` or `["…", …]`.
fn release_ids<'de, D: Deserializer<'de>>(d: D) -> Result<Vec<String>, D::Error> {
    Ok(match Value::deserialize(d)? {
        Value::Array(items) => items
            .into_iter()
            .filter_map(|v| match v {
                Value::String(s) => Some(s),
                Value::Object(m) => m.get("id").and_then(Value::as_str).map(str::to_owned),
                _ => None,
            })
            .collect(),
        _ => Vec::new(),
    })
}

#[derive(Deserialize, Default)]
#[serde(default)]
struct LookupAnswer {
    #[serde(deserialize_with = "de::nn")]
    results: Vec<AcoustIdResult>,
}

/// Fingerprint lookup: `POST /lookup` with the form body
/// `duration=…&fingerprint=…&meta=recordings+releaseids+compress` and the keys in the
/// `Acoustid-App-Key` / `Acoustid-User-Key` headers. `fingerprint` is what fpcalc prints (the
/// compressed fingerprint, URL-safe base64 without padding).
///
/// Error answers become [`FetchError::Provider`]; codes 4, 6 and 21 (keys refused) switch
/// AcoustID off until the settings change.
pub async fn lookup(md: &Metadata, fingerprint: &str, duration_secs: u32) -> Result<Vec<AcoustIdResult>, FetchError> {
    let settings = md.settings();
    let duration = duration_secs.to_string();
    let mut req = FetchRequest::post_form(
        Source::AcoustId,
        format!("{BASE_URL}/lookup"),
        &[("duration", &duration), ("fingerprint", fingerprint.trim()), ("meta", "recordings releaseids compress")],
    );
    if let Some(k) = settings.acoustid_app_key() {
        req = req.header("Acoustid-App-Key", k);
    }
    if let Some(k) = settings.acoustid_user_key() {
        req = req.header("Acoustid-User-Key", k);
    }
    let answer: LookupAnswer = md.fetch_json(req).await?;
    Ok(answer.results)
}
