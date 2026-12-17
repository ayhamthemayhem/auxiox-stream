pub mod admin;
pub mod auth;
pub mod images;
pub mod library;
pub mod pages;
pub mod playlists;
pub mod review;
pub mod search;
pub mod sources;
pub mod stream;
pub mod ws;

use axum::Json;
use axum::extract::State;
use axum::http::{HeaderValue, header};
use axum::response::{IntoResponse, Response};

use crate::dto::Health;
use crate::state::AppState;

#[utoipa::path(get, path = "/api/v1/health", tag = "meta", responses((status = 200, body = Health)))]
pub async fn health() -> Json<Health> {
    Json(Health { status: "ok".into(), version: auxiox_core::VERSION.into() })
}

pub async fn openapi() -> Response {
    let mut res = crate::openapi_json().into_response();
    res.headers_mut().insert(header::CONTENT_TYPE, HeaderValue::from_static("application/json"));
    res
}

/// Prometheus text exposition (§2.1).
pub async fn metrics(State(state): State<AppState>) -> Response {
    let mut out = String::new();
    out.push_str("# TYPE auxiox_build_info gauge\n");
    out.push_str(&format!("auxiox_build_info{{version=\"{}\"}} 1\n", auxiox_core::VERSION));
    if let Ok(s) = auxiox_db::browse::stats(&state.db, auxiox_scanner::analysis::REVISION).await {
        for (name, v) in [
            ("files", s.files),
            ("tracks", s.tracks),
            ("albums", s.albums),
            ("artists", s.artists),
            ("pending_analysis", s.pending_analysis),
        ] {
            out.push_str(&format!("# TYPE auxiox_library_{name} gauge\nauxiox_library_{name} {v}\n"));
        }
    }
    if let Ok(jobs) = auxiox_db::jobs::list_recent(&state.db, 500).await {
        out.push_str("# TYPE auxiox_jobs gauge\n");
        for status in ["queued", "running", "failed"] {
            let n = jobs.iter().filter(|j| j.status == status).count();
            out.push_str(&format!("auxiox_jobs{{status=\"{status}\"}} {n}\n"));
        }
    }
    let mut res = out.into_response();
    res.headers_mut().insert(header::CONTENT_TYPE, HeaderValue::from_static("text/plain; version=0.0.4"));
    res
}
