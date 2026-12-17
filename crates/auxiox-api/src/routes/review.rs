//! Review queue (§6.5): albums the matcher was unsure about, their candidates with the
//! score explanation and track alignment, and the user's decisions (REV-006: stored as
//! `user` and never overridden by automatic matching).

use auxiox_core::jobs::ScanPayload;
use auxiox_core::quality::{FileQuality, file_label};
use auxiox_core::time::now_ms;
use auxiox_db::matching;
use auxiox_enrich::candidate::CandidateSummary;
use auxiox_enrich::pipeline::Outcome;
use auxiox_enrich::review::{self as rv, Assignment, ManualQuery};
use axum::Json;
use axum::body::Body;
use axum::extract::{Path, Query, State};
use axum::http::{HeaderValue, StatusCode, header};
use axum::response::{IntoResponse, Response};

use crate::auth::Admin;
use crate::dto::*;
use crate::error::{ApiError, ApiResult};
use crate::state::AppState;
use crate::util::ts;

/// Errors of the metadata pipeline as API errors.
pub(crate) fn enrich_error(e: auxiox_enrich::Error) -> ApiError {
    use auxiox_enrich::Error as E;
    if e.is_source_unavailable() {
        return ApiError::new(StatusCode::SERVICE_UNAVAILABLE, "source-unavailable", e.to_string());
    }
    match e {
        E::NotFound(what) => ApiError::not_found(&what),
        E::Invalid(msg) => ApiError::bad_request(msg),
        E::Fetch(auxiox_metadata::FetchError::NotFound) => ApiError::not_found("release at the source"),
        other => ApiError::internal(other),
    }
}

fn item(r: matching::ReviewItem) -> ReviewItem {
    ReviewItem {
        id: r.id,
        folder: r.folder,
        title: r.title,
        artist: r.artist_name,
        year: r.year,
        file_count: r.file_count,
        status: r.match_status,
        score: r.match_score,
        error: r.match_error,
        release_id: r.release_id,
        cover_image_id: r.cover_image_id,
        added_at: ts(r.created_at),
        candidate_count: r.candidate_count,
    }
}

pub(crate) async fn progress(state: &AppState) -> ApiResult<MatchProgress> {
    let p = matching::progress(&state.db).await?;
    let (text, _, _) = auxiox_enrich::worker::progress_text(&state.metadata.enricher).await.map_err(enrich_error)?;
    Ok(MatchProgress {
        text,
        total: p.total,
        checked: p.checked,
        matched: p.matched,
        review: p.review,
        unmatched: p.unmatched,
        not_on_musicbrainz: p.not_on_musicbrainz,
        pending: p.pending,
        enrich_pending: auxiox_db::metadata::enrich_pending(&state.db).await?,
    })
}

/// Albums that need a decision (REV-001), with the matching progress (SRC-002).
#[utoipa::path(get, path = "/api/v1/review", tag = "review", params(ReviewQuery),
    responses((status = 200, body = ReviewPage)))]
pub async fn list(
    State(state): State<AppState>,
    _a: Admin,
    Query(q): Query<ReviewQuery>,
) -> ApiResult<Json<ReviewPage>> {
    let statuses: Vec<String> =
        q.status.as_deref().unwrap_or("review").split(',').map(|s| s.trim().to_string()).collect();
    for s in &statuses {
        if !["review", "unmatched", "not_on_musicbrainz", "matched"].contains(&s.as_str()) {
            return Err(ApiError::bad_request(format!("unknown status {s}")));
        }
    }
    let sort = q.sort.as_deref().unwrap_or("score");
    if !["score", "artist", "added"].contains(&sort) {
        return Err(ApiError::bad_request("sort must be score, artist or added"));
    }
    let refs: Vec<&str> = statuses.iter().map(String::as_str).collect();
    let rows = matching::review_list(
        &state.db,
        &refs,
        sort,
        q.limit.unwrap_or(100).clamp(1, 500),
        q.offset.unwrap_or(0).max(0),
    )
    .await?;
    Ok(Json(ReviewPage { items: rows.into_iter().map(item).collect(), progress: progress(&state).await? }))
}

#[utoipa::path(get, path = "/api/v1/review/progress", tag = "review", responses((status = 200, body = MatchProgress)))]
pub async fn get_progress(State(state): State<AppState>, _a: Admin) -> ApiResult<Json<MatchProgress>> {
    Ok(Json(progress(&state).await?))
}

fn candidate(c: matching::CandidateRow) -> Candidate {
    let summary: Option<CandidateSummary> = serde_json::from_str(&c.summary).ok();
    let score: Option<auxiox_match::Score> = serde_json::from_str(&c.explanation).ok();
    let s = summary.unwrap_or_default();
    // Remote artwork goes through the server (rate limit, cache, no third-party requests
    // from the browser).
    let cover_path =
        s.cover_url.as_ref().map(|_| format!("/api/v1/review/{}/candidates/{}/cover", c.local_album_id, c.id));
    let (parts, line, alignment) = match score {
        Some(sc) => (
            sc.parts
                .into_iter()
                .map(|p| ScorePart { key: p.key, label: p.label, value: p.value, weight: p.weight, detail: p.detail })
                .collect(),
            Some(sc.summary).filter(|l| !l.is_empty()),
            sc.alignment
                .pairs
                .into_iter()
                .map(|p| AlignedPair {
                    file: p.local,
                    track: p.candidate,
                    duration_diff_ms: p.duration_diff_ms,
                    title_similarity: p.title_similarity,
                })
                .collect(),
        ),
        None => (vec![], None, vec![]),
    };
    let discogs_url = (c.source == "discogs").then(|| {
        serde_json::from_str::<serde_json::Value>(&c.summary)
            .ok()
            .and_then(|v| v["url"].as_str().map(String::from))
            .unwrap_or_else(|| format!("https://www.discogs.com/release/{}", c.source_id))
    });
    Candidate {
        id: c.id,
        source: c.source,
        source_id: c.source_id.clone(),
        found_by: c.found_by,
        score: c.score,
        parts,
        summary: line,
        title: if s.title.is_empty() { format!("Discogs release {}", c.source_id) } else { s.title },
        disambiguation: s.disambiguation,
        artist: Some(s.artist).filter(|a| !a.is_empty()),
        date: s.date,
        country: s.country,
        labels: s
            .labels
            .into_iter()
            .map(|l| match (l.name, l.catalog_number) {
                (Some(n), Some(c)) => format!("{n} · {c}"),
                (Some(n), None) => n,
                (None, Some(c)) => c,
                (None, None) => String::new(),
            })
            .filter(|l| !l.is_empty())
            .collect(),
        barcode: s.barcode,
        formats: s.formats,
        track_count: s.track_count as i64,
        status: s.status,
        cover_url: cover_path,
        url: crate::util::web_url(discogs_url.or(Some(s.url))),
        tracks: s
            .tracks
            .into_iter()
            .map(|t| CandidateTrack {
                disc: t.disc as i64,
                number: t.number,
                title: t.title,
                artist: Some(t.artist).filter(|a| !a.is_empty()),
                length_ms: t.length_ms,
            })
            .collect(),
        alignment,
    }
}

async fn detail(state: &AppState, id: &str) -> ApiResult<ReviewDetail> {
    let it = matching::review_item(&state.db, id).await?.ok_or_else(|| ApiError::not_found("album"))?;
    // The files in the order the matcher used (alignment indices point into this list).
    let local = auxiox_enrich::local::load(&state.db, id).await.map_err(enrich_error)?;
    let files = local
        .files
        .iter()
        .zip(&local.view.tracks)
        .map(|(f, t)| {
            let q = FileQuality {
                lossless: f.is_lossless,
                dsd_rate: f.dsd_rate.filter(|_| f.is_dsd).map(|v| v as u32),
                sample_rate: f.sample_rate.map(|v| v as u32),
                bit_depth: f.bit_depth.map(|v| v as u32),
            };
            ReviewFile {
                id: f.id.clone(),
                file_name: std::path::Path::new(&f.path)
                    .file_name()
                    .map(|n| n.to_string_lossy().into_owned())
                    .unwrap_or_else(|| f.path.clone()),
                disc: f.disc_number,
                track_number: f.track_number,
                title: Some(t.title.clone()).filter(|s| !s.is_empty()),
                duration_ms: f.duration_ms,
                quality: file_label(&q),
            }
        })
        .collect();
    let candidates = matching::candidates(&state.db, id).await?.into_iter().map(candidate).collect();
    Ok(ReviewDetail {
        item: item(it),
        files,
        candidates,
        by_user: local.album.match_by_user,
        source: local.album.match_source,
    })
}

#[utoipa::path(get, path = "/api/v1/review/{id}", tag = "review", operation_id = "get_review_item", params(("id" = String, Path)),
    responses((status = 200, body = ReviewDetail), (status = 404, body = crate::error::Problem)))]
pub async fn get(State(state): State<AppState>, _a: Admin, Path(id): Path<String>) -> ApiResult<Json<ReviewDetail>> {
    Ok(Json(detail(&state, &id).await?))
}

/// Manual search by title, artist or barcode, or a pasted MusicBrainz/Discogs URL (REV-004).
/// The results are added to the album's candidates.
#[utoipa::path(post, path = "/api/v1/review/{id}/search", tag = "review", operation_id = "search_candidates", params(("id" = String, Path)),
    request_body = ReviewSearch, responses((status = 200, body = ReviewDetail)))]
pub async fn search(
    State(state): State<AppState>,
    _a: Admin,
    Path(id): Path<String>,
    Json(b): Json<ReviewSearch>,
) -> ApiResult<Json<ReviewDetail>> {
    let q = ManualQuery { title: b.title, artist: b.artist, barcode: b.barcode, url: b.url };
    if [&q.title, &q.artist, &q.barcode, &q.url].iter().all(|v| v.as_deref().is_none_or(|s| s.trim().is_empty())) {
        return Err(ApiError::bad_request("enter a title, artist, barcode or URL"));
    }
    rv::search(&state.metadata.enricher, &id, &q, now_ms()).await.map_err(enrich_error)?;
    Ok(Json(detail(&state, &id).await?))
}

async fn result(state: &AppState, local_album_id: &str, out: Outcome) -> ApiResult<MatchResult> {
    let (status, release_id, score) = match out {
        Outcome::Matched { release_id, score } => ("matched", Some(release_id), Some(score)),
        Outcome::Review { score } => ("review", None, Some(score)),
        Outcome::Unmatched => ("unmatched", None, None),
        Outcome::Skipped => ("skipped", None, None),
    };
    let album_id = match &release_id {
        Some(r) => auxiox_db::browse::release(&state.db, r).await?.map(|r| r.release_group_id),
        None => None,
    };
    let _ = local_album_id;
    Ok(MatchResult { status: status.into(), release_id, album_id, score })
}

/// After a decision or a refresh: orphans, counts and the search index at once (the old tag
/// album may be gone), then the metadata lane enriches what the decision brought in.
pub(crate) async fn after_decision(state: &AppState) -> ApiResult<()> {
    auxiox_enrich::worker::refresh(&state.metadata.enricher).await.map_err(enrich_error)?;
    if crate::metadata::queue_worker(&state.db, 0).await? {
        state.control.wake_jobs();
    }
    let _ = state.events.send(auxiox_core::events::Event::LibraryChanged(Default::default()));
    Ok(())
}

/// Accepts a candidate, optionally with the user's file ↔ track pairing (REV-002, REV-003).
#[utoipa::path(post, path = "/api/v1/review/{id}/accept", tag = "review", params(("id" = String, Path)),
    request_body = AcceptBody, responses((status = 200, body = MatchResult), (status = 400, body = crate::error::Problem)))]
pub async fn accept(
    State(state): State<AppState>,
    _a: Admin,
    Path(id): Path<String>,
    Json(b): Json<AcceptBody>,
) -> ApiResult<Json<MatchResult>> {
    let assignments: Option<Vec<Assignment>> =
        b.assignments.map(|list| list.into_iter().map(|a| Assignment { file_id: a.file_id, track: a.track }).collect());
    let out = rv::accept(&state.metadata.enricher, &id, &b.candidate_id, assignments.as_deref(), now_ms())
        .await
        .map_err(enrich_error)?;
    after_decision(&state).await?;
    Ok(Json(result(&state, &id, out).await?))
}

/// "Not on MusicBrainz": keep the tag data, optionally with a Discogs release for credits
/// and facts (REV-005).
#[utoipa::path(post, path = "/api/v1/review/{id}/not-on-musicbrainz", tag = "review", params(("id" = String, Path)),
    request_body = NotOnMusicBrainzBody, responses((status = 200, body = MatchResult)))]
pub async fn not_on_musicbrainz(
    State(state): State<AppState>,
    _a: Admin,
    Path(id): Path<String>,
    Json(b): Json<NotOnMusicBrainzBody>,
) -> ApiResult<Json<MatchResult>> {
    let out =
        rv::not_on_musicbrainz(&state.metadata.enricher, &id, b.discogs_id, now_ms()).await.map_err(enrich_error)?;
    if let Some(folder) = out.rescan_folder {
        // The album was matched: rebuild it from its tags.
        super::admin::queue_scan(&state, &ScanPayload { force: true, only: vec![folder] }, 10).await?;
    }
    let release_id = matching::match_album(&state.db, &id).await?.and_then(|a| a.release_id);
    after_decision(&state).await?;
    Ok(Json(MatchResult { status: "not_on_musicbrainz".into(), release_id, album_id: None, score: None }))
}

/// Hands the album back to automatic matching, at the front of the queue.
#[utoipa::path(post, path = "/api/v1/review/{id}/rematch", tag = "review", params(("id" = String, Path)),
    responses((status = 202), (status = 404, body = crate::error::Problem)))]
pub async fn rematch(State(state): State<AppState>, _a: Admin, Path(id): Path<String>) -> ApiResult<StatusCode> {
    if !rv::rematch(&state.metadata.enricher, &id, now_ms()).await.map_err(enrich_error)? {
        return Err(ApiError::not_found("album"));
    }
    crate::metadata::queue_worker(&state.db, 0).await?;
    state.control.wake_jobs();
    Ok(StatusCode::ACCEPTED)
}

/// REV-001 "accept all above": accepts the best candidate of every album in review whose
/// score is at least `min_score`.
#[utoipa::path(post, path = "/api/v1/review/bulk-accept", tag = "review", request_body = BulkAcceptBody,
    responses((status = 200, body = Count)))]
pub async fn bulk_accept(
    State(state): State<AppState>,
    _a: Admin,
    Json(b): Json<BulkAcceptBody>,
) -> ApiResult<Json<Count>> {
    if !(0.0..=1.0).contains(&b.min_score) {
        return Err(ApiError::bad_request("min_score must be between 0 and 1"));
    }
    let n = rv::bulk_accept(&state.metadata.enricher, b.min_score, now_ms()).await.map_err(enrich_error)?;
    after_decision(&state).await?;
    Ok(Json(Count { count: n as u64 }))
}

/// "Refresh metadata" on the album page: fetches the release again from the sources and
/// rebuilds it, keeping overrides, hidden credits and the user's links.
#[utoipa::path(post, path = "/api/v1/library/releases/{id}/refresh", tag = "library", params(("id" = String, Path)),
    responses((status = 200, body = MatchResult), (status = 404, body = crate::error::Problem)))]
pub async fn refresh_release(
    State(state): State<AppState>,
    _a: Admin,
    Path(id): Path<String>,
) -> ApiResult<Json<MatchResult>> {
    let matches = auxiox_db::pages::release_matches(&state.db, &id).await?;
    let Some(first) = matches.first() else { return Err(ApiError::not_found("matched folder for this release")) };
    let mut last = None;
    for m in &matches {
        last = Some(rv::refresh(&state.metadata.enricher, &m.local_album_id, now_ms()).await.map_err(enrich_error)?);
    }
    let out = last.unwrap_or(Outcome::Skipped);
    after_decision(&state).await?;
    Ok(Json(result(&state, &first.local_album_id, out).await?))
}

/// A candidate's cover (REV-002), fetched from the Cover Art Archive through the metadata
/// client: rate limited and cached on disk.
#[utoipa::path(get, path = "/api/v1/review/{id}/candidates/{candidate_id}/cover", tag = "review",
    params(("id" = String, Path), ("candidate_id" = String, Path)),
    responses((status = 200, content_type = "image/*", description = "Image bytes"),
              (status = 404, body = crate::error::Problem), (status = 503, body = crate::error::Problem)))]
pub async fn candidate_cover(
    State(state): State<AppState>,
    _a: Admin,
    Path((id, candidate_id)): Path<(String, String)>,
) -> ApiResult<Response> {
    let c = matching::candidate(&state.db, &candidate_id)
        .await?
        .filter(|c| c.local_album_id == id)
        .ok_or_else(|| ApiError::not_found("candidate"))?;
    let url = serde_json::from_str::<CandidateSummary>(&c.summary)
        .ok()
        .and_then(|s| s.cover_url)
        .filter(|u| u.starts_with("https://coverartarchive.org/"))
        .ok_or_else(|| ApiError::not_found("cover"))?;
    let bytes = auxiox_metadata::coverart::download(&state.metadata.enricher.md, &url).await.map_err(|e| match e {
        auxiox_metadata::FetchError::NotFound => ApiError::not_found("cover"),
        other => ApiError::new(StatusCode::SERVICE_UNAVAILABLE, "source-unavailable", other.to_string()),
    })?;
    let mime = image::guess_format(&bytes).map_err(|_| ApiError::not_found("cover"))?.to_mime_type();
    let mut res = Body::from(bytes).into_response();
    res.headers_mut().insert(header::CONTENT_TYPE, HeaderValue::from_static(mime));
    res.headers_mut().insert(header::CACHE_CONTROL, HeaderValue::from_static("private, max-age=86400"));
    Ok(res)
}
