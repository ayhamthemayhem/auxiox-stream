//! ARCH-001: the PWA's static files are embedded in the binary. Unknown paths fall back
//! to `index.html` (SPA). AUTH-008: the CSP allows no inline scripts except the exact
//! bootstrap scripts SvelteKit writes into `index.html`, allowed by their SHA-256 hash.

use axum::body::Body;
use axum::http::{HeaderValue, StatusCode, Uri, header};
use axum::response::{IntoResponse, Response};
use base64::Engine as _;
use base64::engine::general_purpose::STANDARD;
use rust_embed::RustEmbed;
use sha2::{Digest, Sha256};

#[derive(RustEmbed)]
#[folder = "../../web/build/"]
#[allow_missing = true]
struct Assets;

const MISSING_UI: &str = "<!doctype html><meta charset=utf-8><title>Auxiox</title>\
<p>The web interface was not built into this binary. Run <code>npm run build</code> in <code>web/</code> \
and rebuild the server (see docs/development.md). The API is available under <code>/api/v1</code>.</p>";

pub struct WebAssets {
    pub csp: HeaderValue,
}

impl WebAssets {
    pub fn load() -> Self {
        let hashes: Vec<String> = Assets::get("index.html")
            .map(|f| inline_script_hashes(&String::from_utf8_lossy(&f.data)))
            .unwrap_or_default();
        let script_src = std::iter::once("'self'".to_string())
            .chain(hashes.iter().map(|h| format!("'sha256-{h}'")))
            .collect::<Vec<_>>()
            .join(" ");
        let csp = format!(
            "default-src 'self'; script-src {script_src}; style-src 'self' 'unsafe-inline'; \
             img-src 'self' data: blob:; media-src 'self' blob:; connect-src 'self' ws: wss:; \
             worker-src 'self'; manifest-src 'self'; font-src 'self' data:; object-src 'none'; \
             base-uri 'self'; frame-ancestors 'none'; form-action 'self'"
        );
        WebAssets {
            csp: HeaderValue::from_str(&csp).unwrap_or_else(|_| HeaderValue::from_static("default-src 'self'")),
        }
    }
}

/// Base64 SHA-256 of every inline `<script>` body in an HTML document.
pub fn inline_script_hashes(html: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut rest = html;
    while let Some(start) = rest.find("<script") {
        let after = &rest[start..];
        let Some(tag_end) = after.find('>') else { break };
        let tag = &after[..tag_end];
        let body_start = tag_end + 1;
        let Some(close) = after[body_start..].find("</script>") else { break };
        let body = &after[body_start..body_start + close];
        if !tag.contains("src=") && !body.trim().is_empty() {
            out.push(STANDARD.encode(Sha256::digest(body.as_bytes())));
        }
        rest = &after[body_start + close + "</script>".len()..];
    }
    out
}

pub async fn serve(uri: Uri) -> Response {
    let path = uri.path().trim_start_matches('/');
    if path.starts_with("api/") {
        return crate::error::ApiError::not_found("endpoint").into_response();
    }
    let candidate = if path.is_empty() { "index.html" } else { path };
    if let Some(file) = Assets::get(candidate) {
        return file_response(candidate, file);
    }
    // SPA fallback for client-side routes (but not for missing assets).
    if !candidate.contains('.')
        && let Some(file) = Assets::get("index.html")
    {
        return file_response("index.html", file);
    }
    if candidate == "index.html" {
        let mut res = (StatusCode::OK, MISSING_UI).into_response();
        res.headers_mut().insert(header::CONTENT_TYPE, HeaderValue::from_static("text/html; charset=utf-8"));
        return res;
    }
    StatusCode::NOT_FOUND.into_response()
}

fn file_response(path: &str, file: rust_embed::EmbeddedFile) -> Response {
    let mime = file.metadata.mimetype().to_string();
    let etag = format!("\"{}\"", hex::encode(&file.metadata.sha256_hash()[..12]));
    let mut res = Body::from(file.data.into_owned()).into_response();
    let h = res.headers_mut();
    if let Ok(v) = HeaderValue::from_str(&mime) {
        h.insert(header::CONTENT_TYPE, v);
    }
    if let Ok(v) = HeaderValue::from_str(&etag) {
        h.insert(header::ETAG, v);
    }
    // Hashed build assets never change; everything else (index.html, sw.js, manifest) is revalidated.
    let cache = if path.starts_with("_app/immutable/") { "public, max-age=31536000, immutable" } else { "no-cache" };
    h.insert(header::CACHE_CONTROL, HeaderValue::from_static(cache));
    res
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hashes_inline_scripts_only() {
        let html = r#"<script src="/a.js"></script><script>console.log(1)</script><script type="module">x()</script>"#;
        let h = inline_script_hashes(html);
        assert_eq!(h.len(), 2);
        assert_eq!(h[0], STANDARD.encode(Sha256::digest(b"console.log(1)")));
    }
}
