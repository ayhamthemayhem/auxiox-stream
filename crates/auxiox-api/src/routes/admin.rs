//! Admin: scans, jobs, library settings, the never-split list and self-updates.

use auxiox_core::jobs::{self, ScanPayload, lane};
use auxiox_core::new_id;
use auxiox_core::time::now_ms;
use auxiox_db::jobs::NewJob;
use axum::Json;
use axum::extract::{Path, Query, State};
use axum::http::StatusCode;
use serde::Deserialize;
use utoipa::IntoParams;

use crate::auth::{Admin, Auth};
use crate::dto::*;
use crate::error::{ApiError, ApiResult};
use crate::state::{AppState, UpdateStatus};
use crate::util::ts;

/// Queues a library scan job; used by the API and the server.
pub async fn queue_scan(state: &AppState, payload: &ScanPayload, priority: i64) -> ApiResult<Queued> {
    let id = new_id();
    let body = serde_json::to_string(payload).map_err(ApiError::internal)?;
    let dedupe = if payload.only.is_empty() { Some(format!("scan:all:{}", payload.force)) } else { None };
    let queued = auxiox_db::jobs::enqueue(
        &state.db,
        NewJob {
            id: &id,
            kind: jobs::SCAN,
            lane: lane::SCAN,
            payload: &body,
            priority,
            max_attempts: 3,
            dedupe_key: dedupe.as_deref(),
            run_after: 0,
            now: now_ms(),
        },
    )
    .await?;
    state.control.wake_jobs();
    Ok(Queued { job_id: id, queued })
}

#[utoipa::path(get, path = "/api/v1/admin/library", tag = "admin", responses((status = 200, body = LibrarySettings)))]
pub async fn library_settings(State(state): State<AppState>, _a: Admin) -> ApiResult<Json<LibrarySettings>> {
    let last = auxiox_db::kv::get(&state.db, auxiox_db::kv::LAST_FULL_SCAN).await?;
    let failures = auxiox_db::files::analysis_failures(&state.db).await?;
    Ok(Json(LibrarySettings {
        paths: state.config.library_paths.clone(),
        watch: state.config.watch,
        config_path: state.config.config_path.clone(),
        last_scan_at: last.and_then(|v| v.parse().ok()).map(ts),
        ffmpeg: state.control.ffmpeg(),
        analysis_failures: failures
            .into_iter()
            .map(|f| AnalysisFailure { error: f.error, files: f.files, paths: f.paths })
            .collect(),
    }))
}

/// Starts a library scan.
#[utoipa::path(post, path = "/api/v1/admin/scans", tag = "admin", request_body = ScanRequest,
    responses((status = 202, body = Queued)))]
pub async fn start_scan(
    State(state): State<AppState>,
    _a: Admin,
    Json(req): Json<ScanRequest>,
) -> ApiResult<(StatusCode, Json<Queued>)> {
    let q = queue_scan(&state, &ScanPayload { force: req.force, only: vec![] }, 10).await?;
    Ok((StatusCode::ACCEPTED, Json(q)))
}

#[derive(Debug, Deserialize, IntoParams)]
#[into_params(parameter_in = Query)]
pub struct JobsQuery {
    /// Maximum jobs returned (default 50).
    pub limit: Option<i64>,
}

fn job_dto(j: auxiox_db::jobs::JobRow) -> Job {
    Job {
        id: j.id,
        kind: j.kind,
        lane: j.lane,
        status: j.status,
        attempts: j.attempts,
        max_attempts: j.max_attempts,
        progress_done: j.progress_done,
        progress_total: j.progress_total,
        progress_message: j.progress_message,
        result: j.result.and_then(|r| serde_json::from_str(&r).ok()),
        error: j.error,
        created_at: ts(j.created_at),
        started_at: j.started_at.map(ts),
        finished_at: j.finished_at.map(ts),
    }
}

/// Running and recent jobs (admins see all jobs).
#[utoipa::path(get, path = "/api/v1/jobs", tag = "jobs", params(JobsQuery), responses((status = 200, body = [Job])))]
pub async fn list_jobs(
    State(state): State<AppState>,
    _a: Admin,
    Query(q): Query<JobsQuery>,
) -> ApiResult<Json<Vec<Job>>> {
    let rows = auxiox_db::jobs::list_recent(&state.db, q.limit.unwrap_or(50).clamp(1, 500)).await?;
    Ok(Json(rows.into_iter().map(job_dto).collect()))
}

#[utoipa::path(post, path = "/api/v1/jobs/{id}/cancel", tag = "jobs", params(("id" = String, Path)),
    responses((status = 204), (status = 409, body = crate::error::Problem)))]
pub async fn cancel_job(State(state): State<AppState>, _a: Admin, Path(id): Path<String>) -> ApiResult<StatusCode> {
    if auxiox_db::jobs::cancel(&state.db, &id, now_ms()).await? {
        Ok(StatusCode::NO_CONTENT)
    } else {
        Err(ApiError::conflict("only queued jobs can be cancelled"))
    }
}

/// MATCH-004: names that are never split into several artists.
#[utoipa::path(get, path = "/api/v1/admin/never-split", tag = "admin", responses((status = 200, body = [String])))]
pub async fn never_split(State(state): State<AppState>, _a: Admin) -> ApiResult<Json<Vec<String>>> {
    Ok(Json(auxiox_db::library::never_split(&state.db).await?))
}

#[utoipa::path(post, path = "/api/v1/admin/never-split", tag = "admin", request_body = NameBody,
    responses((status = 204)))]
pub async fn add_never_split(
    State(state): State<AppState>,
    _a: Admin,
    Json(b): Json<NameBody>,
) -> ApiResult<StatusCode> {
    let name = b.name.trim();
    if name.is_empty() {
        return Err(ApiError::bad_request("name is empty"));
    }
    auxiox_db::library::add_never_split(&state.db, name).await?;
    Ok(StatusCode::NO_CONTENT)
}

#[utoipa::path(delete, path = "/api/v1/admin/never-split", tag = "admin", request_body = NameBody,
    responses((status = 204)))]
pub async fn remove_never_split(
    State(state): State<AppState>,
    _a: Admin,
    Json(b): Json<NameBody>,
) -> ApiResult<StatusCode> {
    auxiox_db::library::remove_never_split(&state.db, b.name.trim()).await?;
    Ok(StatusCode::NO_CONTENT)
}

/// The self-updater's state (docs/updates.md). Visible to every signed-in user.
#[utoipa::path(get, path = "/api/v1/admin/update", tag = "admin", responses((status = 200, body = UpdateStatus)))]
pub async fn update_status(State(state): State<AppState>, _a: Auth) -> Json<UpdateStatus> {
    Json(state.control.update_status())
}

/// Checks GitHub for a newer release now.
#[utoipa::path(post, path = "/api/v1/admin/update/check", tag = "admin", responses((status = 200, body = UpdateStatus)))]
pub async fn check_update(State(state): State<AppState>, _a: Admin) -> Json<UpdateStatus> {
    Json(state.control.check_update().await)
}

/// Downloads and installs the latest release, then restarts the server.
#[utoipa::path(post, path = "/api/v1/admin/update/install", tag = "admin",
    responses((status = 202, body = UpdateStatus), (status = 409, body = crate::error::Problem)))]
pub async fn install_update(State(state): State<AppState>, _a: Admin) -> ApiResult<(StatusCode, Json<UpdateStatus>)> {
    match state.control.install_update().await {
        Ok(s) => Ok((StatusCode::ACCEPTED, Json(s))),
        Err(e) => Err(ApiError::conflict(e)),
    }
}
