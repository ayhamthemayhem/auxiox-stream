//! STR-001: `GET /api/v1/stream/{audio_file_id}` with `Range`, `HEAD`, `ETag` and `If-Range`.
//! Only the original file is served for now; transcoding profiles come with playback (M3).

use std::path::Path as FsPath;

use auxiox_stream::{Original, Range};
use axum::body::Body;
use axum::extract::{Path, Query, State};
use axum::http::{HeaderMap, StatusCode, header};
use axum::response::Response;
use tokio_util::io::ReaderStream;

use crate::auth::Auth;
use crate::dto::StreamQuery;
use crate::error::{ApiError, ApiResult};
use crate::state::AppState;

/// Read size for streamed bodies.
const CHUNK: usize = 64 * 1024;

#[utoipa::path(get, path = "/api/v1/stream/{id}", tag = "stream",
    params(("id" = String, Path, description = "Audio file ID"), StreamQuery),
    responses((status = 200, content_type = "audio/*", description = "The whole file"),
              (status = 206, content_type = "audio/*", description = "The requested byte range"),
              (status = 304, description = "Not modified (If-None-Match)"),
              (status = 404, body = crate::error::Problem),
              (status = 416, description = "Range not satisfiable")))]
pub async fn stream(
    State(state): State<AppState>,
    _a: Auth,
    Path(id): Path<String>,
    Query(q): Query<StreamQuery>,
    headers: HeaderMap,
) -> ApiResult<Response> {
    if !auxiox_core::id::is_valid(&id) {
        return Err(ApiError::not_found("file"));
    }
    match q.profile.as_deref() {
        None | Some("original") => {}
        Some(_) => return Err(ApiError::bad_request("only the original profile is available")),
    }
    // Paths come only from the database (AUTH-006).
    let file = auxiox_db::browse::file(&state.db, &id).await?.ok_or_else(|| ApiError::not_found("file"))?;
    let original = Original::open(FsPath::new(&file.path)).await.map_err(|_| ApiError::not_found("file"))?;
    let etag = auxiox_stream::etag(&file.id, original.len, original.mtime_ns);
    let text = |name: header::HeaderName| headers.get(name).and_then(|v| v.to_str().ok());

    let mut b = Response::builder()
        .header(header::ACCEPT_RANGES, "bytes")
        .header(header::ETAG, &etag)
        .header(header::CACHE_CONTROL, "private, no-cache")
        .header(header::CONTENT_TYPE, auxiox_stream::content_type(&file.container));

    if text(header::IF_NONE_MATCH).is_some_and(|h| auxiox_stream::none_match_hits(h, &etag)) {
        return b.status(StatusCode::NOT_MODIFIED).body(Body::empty()).map_err(ApiError::internal);
    }
    let range = match text(header::RANGE) {
        Some(r) if text(header::IF_RANGE).is_none_or(|ir| auxiox_stream::if_range_holds(ir, &etag)) => {
            Range::parse(r, original.len)
        }
        _ => Range::Full,
    };
    let len = original.len;
    match range {
        Range::Unsatisfiable => b
            .status(StatusCode::RANGE_NOT_SATISFIABLE)
            .header(header::CONTENT_RANGE, format!("bytes */{len}"))
            .body(Body::empty())
            .map_err(ApiError::internal),
        Range::Full => b
            .status(StatusCode::OK)
            .header(header::CONTENT_LENGTH, len)
            .body(Body::from_stream(ReaderStream::with_capacity(original.file, CHUNK)))
            .map_err(ApiError::internal),
        Range::Partial { start, end } => {
            b = b
                .status(StatusCode::PARTIAL_CONTENT)
                .header(header::CONTENT_RANGE, format!("bytes {start}-{end}/{len}"))
                .header(header::CONTENT_LENGTH, end - start + 1);
            let part = original.slice(start, end).await.map_err(ApiError::internal)?;
            b.body(Body::from_stream(ReaderStream::with_capacity(part, CHUNK))).map_err(ApiError::internal)
        }
    }
}
