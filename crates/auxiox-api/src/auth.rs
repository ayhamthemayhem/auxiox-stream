//! Authentication (§7): argon2id passwords, device session tokens (stored hashed),
//! cookie or bearer auth, and CSRF protection for cookie-authenticated writes.

use std::net::{IpAddr, Ipv4Addr, SocketAddr};

use argon2::{Argon2, PasswordHash, PasswordHasher, PasswordVerifier};
use auxiox_core::time::now_ms;
use axum::extract::{ConnectInfo, FromRequestParts};
use axum::http::request::Parts;
use axum::http::{HeaderMap, HeaderValue, Method, header};
use base64::Engine as _;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use sha2::{Digest, Sha256};

use crate::error::{ApiError, ApiResult};
use crate::state::{AppState, CookieSecure};

pub const SESSION_COOKIE: &str = "auxiox_session";
pub const CSRF_COOKIE: &str = "auxiox_csrf";
pub const CSRF_HEADER: &str = "x-csrf-token";
pub const SESSION_DAYS: i64 = 365;

pub async fn hash_password(password: String) -> ApiResult<String> {
    tokio::task::spawn_blocking(move || {
        Argon2::default().hash_password(password.as_bytes()).map(|h| h.to_string()).map_err(ApiError::internal)
    })
    .await
    .map_err(ApiError::internal)?
}

pub async fn verify_password(password: String, phc: String) -> bool {
    tokio::task::spawn_blocking(move || {
        PasswordHash::new(&phc).is_ok_and(|h| Argon2::default().verify_password(password.as_bytes(), &h).is_ok())
    })
    .await
    .unwrap_or(false)
}

/// A new 256-bit token (base64url) and its SHA-256 for storage.
pub fn new_token() -> (String, Vec<u8>) {
    let mut bytes = [0u8; 32];
    rand::fill(&mut bytes[..]);
    let token = URL_SAFE_NO_PAD.encode(bytes);
    let hash = token_hash(&token);
    (token, hash)
}

pub fn token_hash(token: &str) -> Vec<u8> {
    Sha256::digest(token.as_bytes()).to_vec()
}

pub fn random_string() -> String {
    let mut bytes = [0u8; 24];
    rand::fill(&mut bytes[..]);
    URL_SAFE_NO_PAD.encode(bytes)
}

/// The authenticated caller.
#[derive(Debug, Clone)]
pub struct Auth {
    pub user_id: String,
    pub username: String,
    pub display_name: String,
    pub role: String,
    pub device_id: String,
    pub csrf_token: String,
    pub via_cookie: bool,
}

impl Auth {
    pub fn is_admin(&self) -> bool {
        self.role == "admin"
    }
}

/// An authenticated admin (AUTH-001).
pub struct Admin(pub Auth);

pub fn cookie<'a>(headers: &'a HeaderMap, name: &str) -> Option<&'a str> {
    headers
        .get_all(header::COOKIE)
        .iter()
        .filter_map(|v| v.to_str().ok())
        .flat_map(|v| v.split(';'))
        .filter_map(|kv| kv.trim().split_once('='))
        .find(|(k, _)| *k == name)
        .map(|(_, v)| v)
}

fn bearer(headers: &HeaderMap) -> Option<&str> {
    headers.get(header::AUTHORIZATION)?.to_str().ok()?.strip_prefix("Bearer ").map(str::trim)
}

/// Client address: the socket peer, or the first `X-Forwarded-For` entry when the peer
/// is the local proxy (`tailscale serve`).
pub fn client_ip(parts: &Parts) -> IpAddr {
    let peer =
        parts.extensions.get::<ConnectInfo<SocketAddr>>().map(|c| c.0.ip()).unwrap_or(IpAddr::V4(Ipv4Addr::LOCALHOST));
    if peer.is_loopback()
        && let Some(fwd) = parts
            .headers
            .get("x-forwarded-for")
            .and_then(|v| v.to_str().ok())
            .and_then(|v| v.split(',').next())
            .and_then(|v| v.trim().parse().ok())
    {
        return fwd;
    }
    peer
}

/// Whether the request reached the server over HTTPS (through a proxy).
pub fn is_https(headers: &HeaderMap) -> bool {
    headers.get("x-forwarded-proto").and_then(|v| v.to_str().ok()).is_some_and(|v| v.eq_ignore_ascii_case("https"))
}

/// `Set-Cookie` values for a new session.
pub fn session_cookies(state: &AppState, headers: &HeaderMap, token: &str, csrf: &str) -> Vec<HeaderValue> {
    let secure = match state.config.cookie_secure {
        CookieSecure::Always => true,
        CookieSecure::Auto => is_https(headers),
    };
    let s = if secure { "; Secure" } else { "" };
    let max_age = SESSION_DAYS * 24 * 3600;
    [
        format!("{SESSION_COOKIE}={token}; Path=/; Max-Age={max_age}; HttpOnly; SameSite=Strict{s}"),
        format!("{CSRF_COOKIE}={csrf}; Path=/; Max-Age={max_age}; SameSite=Strict{s}"),
    ]
    .into_iter()
    .filter_map(|c| HeaderValue::from_str(&c).ok())
    .collect()
}

pub fn clear_cookies() -> Vec<HeaderValue> {
    [
        format!("{SESSION_COOKIE}=; Path=/; Max-Age=0; HttpOnly; SameSite=Strict"),
        format!("{CSRF_COOKIE}=; Path=/; Max-Age=0; SameSite=Strict"),
    ]
    .into_iter()
    .filter_map(|c| HeaderValue::from_str(&c).ok())
    .collect()
}

impl FromRequestParts<AppState> for Auth {
    type Rejection = ApiError;

    async fn from_request_parts(parts: &mut Parts, state: &AppState) -> Result<Self, Self::Rejection> {
        if let Some(a) = parts.extensions.get::<Auth>() {
            return Ok(a.clone());
        }
        let (token, via_cookie) = match bearer(&parts.headers) {
            Some(t) => (t.to_string(), false),
            None => match cookie(&parts.headers, SESSION_COOKIE) {
                Some(t) => (t.to_string(), true),
                None => return Err(ApiError::unauthorized()),
            },
        };
        let now = now_ms();
        let session = auxiox_db::users::session_by_token_hash(&state.db, &token_hash(&token), now)
            .await?
            .ok_or_else(ApiError::unauthorized)?;

        // AUTH-003: cookie-authenticated state changes need the CSRF token as a header.
        let unsafe_method = !matches!(parts.method, Method::GET | Method::HEAD | Method::OPTIONS);
        if via_cookie && unsafe_method {
            let header_token = parts.headers.get(CSRF_HEADER).and_then(|v| v.to_str().ok());
            let cookie_token = cookie(&parts.headers, CSRF_COOKIE);
            if header_token != Some(session.csrf_token.as_str()) || cookie_token != header_token {
                return Err(ApiError::forbidden("missing or invalid CSRF token"));
            }
        }

        // Update "last seen" at most every 5 minutes.
        if now - session.last_seen_at > 5 * 60 * 1000 {
            let ip = client_ip(parts).to_string();
            auxiox_db::users::touch_device(&state.db, &session.device_id, Some(&ip), now).await?;
        }
        let auth = Auth {
            user_id: session.user_id,
            username: session.username,
            display_name: session.display_name,
            role: session.role,
            device_id: session.device_id,
            csrf_token: session.csrf_token,
            via_cookie,
        };
        parts.extensions.insert(auth.clone());
        Ok(auth)
    }
}

impl FromRequestParts<AppState> for Admin {
    type Rejection = ApiError;

    async fn from_request_parts(parts: &mut Parts, state: &AppState) -> Result<Self, Self::Rejection> {
        let a = Auth::from_request_parts(parts, state).await?;
        if !a.is_admin() {
            return Err(ApiError::forbidden("admin only"));
        }
        Ok(Admin(a))
    }
}

/// A readable device name from a User-Agent: "Firefox on macOS".
pub fn device_name_from_ua(ua: Option<&str>) -> String {
    let Some(ua) = ua else { return "Unknown device".into() };
    let browser = if ua.contains("Edg/") {
        "Edge"
    } else if ua.contains("Firefox/") {
        "Firefox"
    } else if ua.contains("Chrome/") {
        "Chrome"
    } else if ua.contains("Safari/") {
        "Safari"
    } else if ua.contains("curl/") {
        "curl"
    } else {
        "Client"
    };
    let os = if ua.contains("iPhone") {
        "iPhone"
    } else if ua.contains("iPad") {
        "iPad"
    } else if ua.contains("Android") {
        "Android"
    } else if ua.contains("Mac OS X") || ua.contains("Macintosh") {
        "macOS"
    } else if ua.contains("Windows") {
        "Windows"
    } else if ua.contains("Linux") {
        "Linux"
    } else {
        ""
    };
    if os.is_empty() { browser.to_string() } else { format!("{browser} on {os}") }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn password_roundtrip() {
        let h = hash_password("correct horse".into()).await.unwrap();
        assert!(h.starts_with("$argon2id$"));
        assert!(verify_password("correct horse".into(), h.clone()).await);
        assert!(!verify_password("wrong".into(), h).await);
    }

    #[test]
    fn tokens_are_random_and_hashed() {
        let (a, ha) = new_token();
        let (b, _) = new_token();
        assert_ne!(a, b);
        assert_eq!(ha, token_hash(&a));
        assert_eq!(ha.len(), 32);
    }

    #[test]
    fn device_names() {
        let ua = "Mozilla/5.0 (Macintosh; Intel Mac OS X 10_15_7) AppleWebKit/605.1.15 (KHTML, like Gecko) Version/17.0 Safari/605.1.15";
        assert_eq!(device_name_from_ua(Some(ua)), "Safari on macOS");
    }
}
