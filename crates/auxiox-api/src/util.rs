//! Cursor pagination (API-002) and ETags (API-003).

use axum::Json;
use axum::http::{HeaderMap, HeaderValue, StatusCode, header};
use axum::response::{IntoResponse, Response};
use base64::Engine as _;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use serde::Serialize;
use xxhash_rust::xxh3::xxh3_64;

use crate::error::{ApiError, ApiResult};

pub const DEFAULT_LIMIT: i64 = 100;
pub const MAX_LIMIT: i64 = 500;

pub fn clamp_limit(limit: Option<i64>) -> i64 {
    limit.unwrap_or(DEFAULT_LIMIT).clamp(1, MAX_LIMIT)
}

/// Opaque cursor: base64url of `[sort_key, id]`.
pub fn encode_cursor(sort_key: &str, id: &str) -> String {
    URL_SAFE_NO_PAD.encode(serde_json::to_vec(&(sort_key, id)).unwrap_or_default())
}

pub fn decode_cursor(c: Option<&str>) -> ApiResult<Option<(String, String)>> {
    let Some(c) = c.filter(|c| !c.is_empty()) else { return Ok(None) };
    let bytes = URL_SAFE_NO_PAD.decode(c).map_err(|_| ApiError::bad_request("invalid cursor"))?;
    let (k, id): (String, String) =
        serde_json::from_slice(&bytes).map_err(|_| ApiError::bad_request("invalid cursor"))?;
    Ok(Some((k, id)))
}

/// JSON response with a weak ETag; answers `304 Not Modified` when `If-None-Match` matches.
pub fn json_etag<T: Serialize>(req_headers: &HeaderMap, value: &T) -> Response {
    let body = match serde_json::to_vec(value) {
        Ok(b) => b,
        Err(e) => return ApiError::internal(e).into_response(),
    };
    let etag = format!("W/\"{:016x}\"", xxh3_64(&body));
    let matches = req_headers
        .get(header::IF_NONE_MATCH)
        .and_then(|v| v.to_str().ok())
        .is_some_and(|v| v.split(',').any(|t| t.trim() == etag || t.trim() == "*"));
    let mut res = if matches {
        StatusCode::NOT_MODIFIED.into_response()
    } else {
        let mut r = Json(serde_json::Value::Null).into_response();
        *r.body_mut() = axum::body::Body::from(body);
        r
    };
    if let Ok(v) = HeaderValue::from_str(&etag) {
        res.headers_mut().insert(header::ETAG, v);
    }
    res.headers_mut().insert(header::CACHE_CONTROL, HeaderValue::from_static("private, no-cache"));
    res
}

/// RFC 3339 from Unix milliseconds.
pub fn ts(ms: i64) -> String {
    auxiox_core::time::to_rfc3339(ms)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cursor_roundtrip() {
        let c = encode_cursor("beatles, the\u{1f}1969", "01ABC");
        assert_eq!(decode_cursor(Some(&c)).unwrap(), Some(("beatles, the\u{1f}1969".into(), "01ABC".into())));
        assert!(decode_cursor(Some("!!")).is_err());
        assert_eq!(decode_cursor(None).unwrap(), None);
    }
}
