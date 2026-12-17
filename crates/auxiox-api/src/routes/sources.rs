//! Metadata admin panel: source status and switches (SRC-001), secrets set in the UI
//! (CFG-002), unmapped roles (CR-005), and starting the matcher or a full refresh.

use auxiox_core::time::now_ms;
use auxiox_metadata::Source;
use axum::Json;
use axum::extract::{Path, State};
use axum::http::StatusCode;

use crate::auth::Admin;
use crate::dto::*;
use crate::error::{ApiError, ApiResult};
use crate::metadata::SecretOrigin;
use crate::secrets::{self, SecretError};
use crate::state::AppState;
use crate::util::ts;

fn secret_error(e: SecretError) -> ApiError {
    match e {
        SecretError::Db(e) => e.into(),
        other => ApiError::internal(other),
    }
}

async fn admin_view(state: &AppState) -> ApiResult<MetadataAdmin> {
    let m = &state.metadata;
    let settings = m.enricher.md.settings();
    let opts = m.enricher.options();
    let switched = m.switched_off();
    let in_config = m.off_in_config();
    let sources = m
        .enricher
        .md
        .status()
        .into_iter()
        .map(|s| SourceInfo {
            source: s.source.as_str().to_string(),
            enabled: s.enabled,
            reason: s.reason,
            switched_off: switched.contains(&s.source),
            off_in_config: in_config.contains(&s.source),
            needs_key: settings.needs_key(s.source),
            requests: s.requests,
            cache_hits: s.cache_hits,
            last_error: s.last_error,
            last_error_at: s.last_error_at_ms.map(ts),
        })
        .collect();
    let origins = m.origins();
    let secrets = secrets::NAMES
        .iter()
        .map(|(name, key)| {
            let (origin, at) = match origins.get(*name) {
                Some(SecretOrigin::Settings(at)) => ("settings", Some(ts(*at))),
                Some(SecretOrigin::Config) => ("config", None),
                _ => ("unset", None),
            };
            SecretInfo { name: (*name).into(), config_key: (*key).into(), origin: origin.into(), updated_at: at }
        })
        .collect();
    let unmapped_roles = auxiox_db::credits::unmapped_roles(&state.db)
        .await?
        .into_iter()
        .map(|u| UnmappedRole {
            source: u.source,
            role_raw: u.role_raw,
            count: u.count,
            example: u.example,
            last_seen: ts(u.last_seen),
        })
        .collect();
    Ok(MetadataAdmin {
        offline: settings.offline,
        auto_accept_threshold: opts.auto_accept,
        review_threshold: opts.review,
        sources,
        secrets,
        progress: super::review::progress(state).await?,
        unmapped_roles,
    })
}

#[utoipa::path(get, path = "/api/v1/admin/metadata", tag = "admin", operation_id = "get_metadata_admin", responses((status = 200, body = MetadataAdmin)))]
pub async fn get(State(state): State<AppState>, _a: Admin) -> ApiResult<Json<MetadataAdmin>> {
    Ok(Json(admin_view(&state).await?))
}

/// Stores a token or key encrypted in the database (CFG-002); an empty value removes it.
/// The value is never returned.
#[utoipa::path(put, path = "/api/v1/admin/metadata/secrets/{name}", tag = "admin", params(("name" = String, Path)),
    request_body = SecretBody, responses((status = 200, body = MetadataAdmin), (status = 404, body = crate::error::Problem)))]
pub async fn set_secret(
    State(state): State<AppState>,
    _a: Admin,
    Path(name): Path<String>,
    Json(b): Json<SecretBody>,
) -> ApiResult<Json<MetadataAdmin>> {
    if !secrets::is_known(&name) {
        return Err(ApiError::not_found("setting"));
    }
    if b.value.as_deref().is_some_and(|v| v.len() > 4096) {
        return Err(ApiError::bad_request("value too long"));
    }
    state.metadata.set_secret(&name, b.value.as_deref()).await.map_err(secret_error)?;
    kick(&state).await?;
    Ok(Json(admin_view(&state).await?))
}

/// Switches a source on or off (SRC-001).
#[utoipa::path(put, path = "/api/v1/admin/metadata/sources/{source}", tag = "admin", params(("source" = String, Path)),
    request_body = SourceBody, responses((status = 200, body = MetadataAdmin), (status = 404, body = crate::error::Problem)))]
pub async fn set_source(
    State(state): State<AppState>,
    _a: Admin,
    Path(source): Path<String>,
    Json(b): Json<SourceBody>,
) -> ApiResult<Json<MetadataAdmin>> {
    let src =
        Source::ALL.iter().copied().find(|s| s.as_str() == source).ok_or_else(|| ApiError::not_found("source"))?;
    state.metadata.set_source_enabled(src, b.enabled).await.map_err(secret_error)?;
    if b.enabled {
        kick(&state).await?;
    }
    Ok(Json(admin_view(&state).await?))
}

async fn kick(state: &AppState) -> ApiResult<()> {
    if !state.metadata.enricher.md.settings().offline {
        crate::metadata::queue_worker(&state.db, 0).await?;
        state.control.wake_jobs();
    }
    Ok(())
}

/// Starts the matcher and enrichment now.
#[utoipa::path(post, path = "/api/v1/admin/metadata/run", tag = "admin", responses((status = 202)))]
pub async fn run(State(state): State<AppState>, _a: Admin) -> ApiResult<StatusCode> {
    crate::metadata::queue_worker(&state.db, 0).await?;
    state.control.wake_jobs();
    Ok(StatusCode::ACCEPTED)
}

/// Matches every album again (or only the ones not matched yet). User decisions are kept
/// (REV-006).
#[utoipa::path(post, path = "/api/v1/admin/metadata/rematch", tag = "admin", request_body = RematchAllBody,
    responses((status = 200, body = Count)))]
pub async fn rematch_all(
    State(state): State<AppState>,
    _a: Admin,
    Json(b): Json<RematchAllBody>,
) -> ApiResult<Json<Count>> {
    let n = auxiox_db::matching::request_all(&state.db, b.only_unmatched, now_ms()).await?;
    kick(&state).await?;
    Ok(Json(Count { count: n }))
}

/// Fetches every artist, album, label and studio page again. The HTTP cache decides what is
/// downloaded again (SRC-004); overrides are kept (DM-001).
#[utoipa::path(post, path = "/api/v1/admin/metadata/refresh", tag = "admin", responses((status = 202)))]
pub async fn refresh_all(State(state): State<AppState>, _a: Admin) -> ApiResult<StatusCode> {
    auxiox_db::metadata::reset_enrichment(&state.db).await?;
    kick(&state).await?;
    Ok(StatusCode::ACCEPTED)
}
