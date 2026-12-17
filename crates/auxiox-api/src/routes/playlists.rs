//! Playlists (§4.3): private to their owner, or shared with every user of the server,
//! read-only or editable (AUTH-007). Another user's private playlist answers 404, so its
//! existence is not revealed; a read-only share answers 403 to changes. Admins get no
//! special access.

use std::collections::{HashMap, HashSet};

use auxiox_core::id::new_id;
use auxiox_core::time::now_ms;
use auxiox_db::playlists::{self, Access, AddOutcome, NewItem, NewPlaylist, PlaylistRow, ReorderOutcome};
use axum::Json;
use axum::extract::{Path, State};
use axum::http::{HeaderMap, StatusCode};
use axum::response::Response;

use crate::auth::Auth;
use crate::dto::*;
use crate::error::{ApiError, ApiResult};
use crate::state::AppState;
use crate::util::{json_etag, ts};

const MAX_NAME: usize = 200;
const MAX_DESCRIPTION: usize = 2000;

/// The playlist and what the caller may do with it.
async fn load(state: &AppState, a: &Auth, id: &str) -> ApiResult<(PlaylistRow, Access)> {
    let p = playlists::get(&state.db, id).await?.ok_or_else(|| ApiError::not_found("playlist"))?;
    match Access::of(&p.owner_id, &p.sharing, &a.user_id) {
        Access::None => Err(ApiError::not_found("playlist")),
        access => Ok((p, access)),
    }
}

/// Adding, removing and reordering entries: the owner, or anyone when shared with `edit`.
async fn load_for_items(state: &AppState, a: &Auth, id: &str) -> ApiResult<PlaylistRow> {
    let (p, access) = load(state, a, id).await?;
    if !access.can_edit_items() {
        return Err(ApiError::forbidden("this playlist is shared read-only"));
    }
    Ok(p)
}

/// Renaming, sharing and deleting: the owner only.
async fn load_as_owner(state: &AppState, a: &Auth, id: &str) -> ApiResult<PlaylistRow> {
    let (p, access) = load(state, a, id).await?;
    if access != Access::Owner {
        return Err(ApiError::forbidden("only the owner can rename, share or delete this playlist"));
    }
    Ok(p)
}

fn summary(p: PlaylistRow, stats: playlists::PlaylistStats, user_id: &str) -> PlaylistSummary {
    let access = Access::of(&p.owner_id, &p.sharing, user_id);
    PlaylistSummary {
        can_edit: access.can_edit_items(),
        is_owner: access == Access::Owner,
        sharing: PlaylistSharing::parse(&p.sharing),
        owner: PlaylistOwner { id: p.owner_id, display_name: p.owner_name },
        id: p.id,
        name: p.name,
        description: p.description,
        track_count: stats.track_count,
        missing_count: stats.missing_count,
        duration_ms: stats.duration_ms,
        cover_image_ids: stats.cover_image_ids,
        created_at: ts(p.created_at),
        updated_at: ts(p.updated_at),
    }
}

async fn summaries(state: &AppState, rows: Vec<PlaylistRow>, user_id: &str) -> ApiResult<Vec<PlaylistSummary>> {
    let ids: Vec<String> = rows.iter().map(|p| p.id.clone()).collect();
    let mut stats = playlists::stats(&state.db, &ids).await?;
    Ok(rows
        .into_iter()
        .map(|p| {
            let s = stats.remove(&p.id).unwrap_or_default();
            summary(p, s, user_id)
        })
        .collect())
}

/// The summary of one playlist as it is now.
async fn current_summary(state: &AppState, id: &str, user_id: &str) -> ApiResult<PlaylistSummary> {
    let p = playlists::get(&state.db, id).await?.ok_or_else(|| ApiError::not_found("playlist"))?;
    Ok(summaries(state, vec![p], user_id).await?.remove(0))
}

/// A trimmed name of 1–200 characters.
fn checked_name(name: &str) -> ApiResult<&str> {
    let name = name.trim();
    if name.is_empty() {
        return Err(ApiError::bad_request("a playlist needs a name"));
    }
    if name.chars().count() > MAX_NAME {
        return Err(ApiError::bad_request(format!("a playlist name has at most {MAX_NAME} characters")));
    }
    Ok(name)
}

/// A trimmed description; empty means none.
fn checked_description(d: &str) -> ApiResult<Option<&str>> {
    let d = d.trim();
    if d.chars().count() > MAX_DESCRIPTION {
        return Err(ApiError::bad_request(format!("a playlist description has at most {MAX_DESCRIPTION} characters")));
    }
    Ok((!d.is_empty()).then_some(d))
}

fn too_many(count: i64, adding: usize) -> ApiError {
    ApiError::bad_request(format!(
        "a playlist holds at most {} tracks: this one has {count}, and {adding} more would not fit",
        playlists::MAX_ITEMS
    ))
}

fn valid_item_id(id: &str) -> bool {
    (1..=64).contains(&id.len()) && id.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
}

/// Checks entries against the library: every track and file must exist, a named file must
/// play its track, and client-chosen IDs must be well formed and distinct. Entries keep
/// their track's title, artist and length as a snapshot.
async fn new_items(state: &AppState, refs: &[PlaylistItemRef]) -> ApiResult<Vec<NewItem>> {
    let mut item_ids = HashSet::new();
    for id in refs.iter().filter_map(|r| r.item_id.as_deref()) {
        if !valid_item_id(id) {
            return Err(ApiError::bad_request(format!("item ID {id:?} is not 1–64 letters, digits, '-' or '_'")));
        }
        if !item_ids.insert(id) {
            return Err(ApiError::bad_request(format!("item ID {id} is given twice")));
        }
    }
    let mut track_ids: Vec<&str> = refs.iter().map(|r| r.track_id.as_str()).collect();
    track_ids.sort_unstable();
    track_ids.dedup();
    let tracks: HashMap<String, playlists::TrackRef> =
        playlists::track_refs(&state.db, &track_ids).await?.into_iter().map(|t| (t.id.clone(), t)).collect();
    let mut file_ids: Vec<&str> = refs.iter().filter_map(|r| r.file_id.as_deref()).collect();
    file_ids.sort_unstable();
    file_ids.dedup();
    let files: HashMap<String, playlists::FileRef> =
        playlists::file_refs(&state.db, &file_ids).await?.into_iter().map(|f| (f.id.clone(), f)).collect();

    let mut out = Vec::with_capacity(refs.len());
    for r in refs {
        let t =
            tracks.get(&r.track_id).ok_or_else(|| ApiError::bad_request(format!("unknown track {}", r.track_id)))?;
        let (file_id, duration) = match r.file_id.as_deref() {
            Some(fid) => {
                let f = files.get(fid).ok_or_else(|| ApiError::bad_request(format!("unknown file {fid}")))?;
                if f.track_id.as_deref() != Some(t.id.as_str()) {
                    return Err(ApiError::bad_request(format!("file {fid} does not play track {}", t.id)));
                }
                (Some(f.id.clone()), Some(f.duration_ms))
            }
            None => (t.best_file_id.clone(), t.best_file_duration_ms),
        };
        out.push(NewItem {
            id: r.item_id.clone().unwrap_or_else(new_id),
            audio_file_id: file_id,
            track_id: Some(t.id.clone()),
            title: t.title.clone(),
            artist_credit: t.artist_credit.clone(),
            length_ms: t.length_ms.or(duration),
        });
    }
    Ok(out)
}

fn entry(e: playlists::EntryRow) -> PlaylistEntry {
    let (title, artist_credit, length_ms, track) = match e.play {
        Some(p) => (
            p.title.clone(),
            p.artist_credit.clone(),
            p.length_ms,
            Some(PlayableTrack {
                track_id: p.track_id,
                release_id: p.release_id,
                album_id: p.release_group_id,
                release_title: p.release_title,
                cover_image_id: p.cover_image_id,
                title: p.title,
                artist_credit: p.artist_credit,
                artist_id: p.artist_id,
                disc: p.disc,
                position: p.position,
                length_ms: p.track_length_ms,
                file_id: Some(p.file.id.clone()),
                file: Some(FileInfo::from(p.file)),
            }),
        ),
        None => (e.snapshot_title, e.snapshot_artist_credit, e.snapshot_length_ms, None),
    };
    PlaylistEntry {
        item_id: e.id,
        position: e.position,
        added_at: ts(e.added_at),
        added_by_name: e.added_by_name,
        missing: track.is_none(),
        title,
        artist_credit,
        length_ms,
        track,
    }
}

/// The caller's playlists, most recently changed first, then the ones other users share.
#[utoipa::path(get, path = "/api/v1/playlists", tag = "playlists", responses((status = 200, body = Vec<PlaylistSummary>)))]
pub async fn list_playlists(State(state): State<AppState>, a: Auth, headers: HeaderMap) -> ApiResult<Response> {
    let rows = playlists::visible(&state.db, &a.user_id).await?;
    Ok(json_etag(&headers, &summaries(&state, rows, &a.user_id).await?))
}

/// Of the playlists the caller sees, the ones that already hold some of these tracks (for
/// the "Add to playlist" picker). Playlists that hold none are left out.
#[utoipa::path(post, path = "/api/v1/playlists/containing", tag = "playlists", request_body = TrackIds,
    responses((status = 200, body = Vec<PlaylistHolding>), (status = 400, body = crate::error::Problem)))]
pub async fn playlists_containing(
    State(state): State<AppState>,
    a: Auth,
    Json(b): Json<TrackIds>,
) -> ApiResult<Json<Vec<PlaylistHolding>>> {
    if b.track_ids.len() as i64 > playlists::MAX_ITEMS {
        return Err(ApiError::bad_request("too many tracks to look for"));
    }
    let rows = playlists::holding(&state.db, &a.user_id, &b.track_ids).await?;
    Ok(Json(rows.into_iter().map(|(playlist_id, tracks)| PlaylistHolding { playlist_id, tracks }).collect()))
}

/// Creates a playlist, optionally with its first entries ("save these tracks as a playlist").
#[utoipa::path(post, path = "/api/v1/playlists", tag = "playlists", request_body = CreatePlaylist,
    responses((status = 201, body = PlaylistSummary), (status = 400, body = crate::error::Problem)))]
pub async fn create_playlist(
    State(state): State<AppState>,
    a: Auth,
    Json(b): Json<CreatePlaylist>,
) -> ApiResult<(StatusCode, Json<PlaylistSummary>)> {
    let name = checked_name(&b.name)?;
    let description = b.description.as_deref().map(checked_description).transpose()?.flatten();
    if b.items.len() as i64 > playlists::MAX_ITEMS {
        return Err(too_many(0, b.items.len()));
    }
    let items = new_items(&state, &b.items).await?;
    let id = new_id();
    let p = NewPlaylist {
        id: &id,
        owner_id: &a.user_id,
        name,
        description,
        sharing: b.sharing.unwrap_or_default().as_str(),
        now: now_ms(),
    };
    playlists::create(&state.db, &p, &items).await?;
    Ok((StatusCode::CREATED, Json(current_summary(&state, &id, &a.user_id).await?)))
}

/// A playlist with its entries. Entries that nothing plays any more stay, marked `missing`.
#[utoipa::path(get, path = "/api/v1/playlists/{id}", tag = "playlists", params(("id" = String, Path)),
    responses((status = 200, body = PlaylistDetail), (status = 404, body = crate::error::Problem)))]
pub async fn get_playlist(
    State(state): State<AppState>,
    a: Auth,
    headers: HeaderMap,
    Path(id): Path<String>,
) -> ApiResult<Response> {
    let (p, _) = load(&state, &a, &id).await?;
    let rows = playlists::entries(&state.db, &id).await?;
    let stats = playlists::PlaylistStats::of_entries(&rows);
    let detail =
        PlaylistDetail { summary: summary(p, stats, &a.user_id), items: rows.into_iter().map(entry).collect() };
    Ok(json_etag(&headers, &detail))
}

/// Renames, describes or shares a playlist (owner only).
#[utoipa::path(patch, path = "/api/v1/playlists/{id}", tag = "playlists", params(("id" = String, Path)),
    request_body = UpdatePlaylist,
    responses((status = 200, body = PlaylistSummary), (status = 400, body = crate::error::Problem),
              (status = 403, body = crate::error::Problem), (status = 404, body = crate::error::Problem)))]
pub async fn update_playlist(
    State(state): State<AppState>,
    a: Auth,
    Path(id): Path<String>,
    Json(b): Json<UpdatePlaylist>,
) -> ApiResult<Json<PlaylistSummary>> {
    load_as_owner(&state, &a, &id).await?;
    let name = b.name.as_deref().map(checked_name).transpose()?;
    let description = b.description.as_deref().map(checked_description).transpose()?;
    let sharing = b.sharing.map(PlaylistSharing::as_str);
    if !playlists::update(&state.db, &id, name, description, sharing, now_ms()).await? {
        return Err(ApiError::not_found("playlist"));
    }
    Ok(Json(current_summary(&state, &id, &a.user_id).await?))
}

/// Deletes a playlist (owner only).
#[utoipa::path(delete, path = "/api/v1/playlists/{id}", tag = "playlists", params(("id" = String, Path)),
    responses((status = 204), (status = 403, body = crate::error::Problem), (status = 404, body = crate::error::Problem)))]
pub async fn delete_playlist(State(state): State<AppState>, a: Auth, Path(id): Path<String>) -> ApiResult<StatusCode> {
    load_as_owner(&state, &a, &id).await?;
    if !playlists::delete(&state.db, &id).await? {
        return Err(ApiError::not_found("playlist"));
    }
    Ok(StatusCode::NO_CONTENT)
}

/// Adds tracks at a position (default: the end). Unknown tracks or files are refused with
/// 400 and nothing is added.
#[utoipa::path(post, path = "/api/v1/playlists/{id}/items", tag = "playlists", params(("id" = String, Path)),
    request_body = AddPlaylistItems,
    responses((status = 200, body = PlaylistItemsAdded), (status = 400, body = crate::error::Problem),
              (status = 403, body = crate::error::Problem), (status = 404, body = crate::error::Problem)))]
pub async fn add_playlist_items(
    State(state): State<AppState>,
    a: Auth,
    Path(id): Path<String>,
    Json(b): Json<AddPlaylistItems>,
) -> ApiResult<Json<PlaylistItemsAdded>> {
    load_for_items(&state, &a, &id).await?;
    if b.items.is_empty() {
        return Err(ApiError::bad_request("no tracks to add"));
    }
    if b.position.is_some_and(|p| p < 0) {
        return Err(ApiError::bad_request("position must be 0 or more"));
    }
    if b.items.len() as i64 > playlists::MAX_ITEMS {
        return Err(too_many(0, b.items.len()));
    }
    let items = new_items(&state, &b.items).await?;
    let skip_duplicates = !b.allow_duplicates.unwrap_or(true);
    let outcome =
        playlists::add_items(&state.db, &id, &items, b.position, skip_duplicates, &a.user_id, now_ms()).await?;
    let (added, skipped_duplicates, already_present) = match outcome {
        AddOutcome::Added { added, skipped_duplicates, already_present } => {
            (added, skipped_duplicates, already_present)
        }
        AddOutcome::Full { count, adding } => return Err(too_many(count, adding)),
        AddOutcome::NotFound => return Err(ApiError::not_found("playlist")),
    };
    Ok(Json(PlaylistItemsAdded {
        added: added as i64,
        skipped_duplicates: skipped_duplicates as i64,
        already_present: already_present as i64,
        playlist: current_summary(&state, &id, &a.user_id).await?,
    }))
}

/// Removes entries. IDs that are not in the playlist (already removed) are ignored.
#[utoipa::path(post, path = "/api/v1/playlists/{id}/items/remove", tag = "playlists", params(("id" = String, Path)),
    request_body = PlaylistItemIds,
    responses((status = 200, body = PlaylistSummary), (status = 400, body = crate::error::Problem),
              (status = 403, body = crate::error::Problem), (status = 404, body = crate::error::Problem)))]
pub async fn remove_playlist_items(
    State(state): State<AppState>,
    a: Auth,
    Path(id): Path<String>,
    Json(b): Json<PlaylistItemIds>,
) -> ApiResult<Json<PlaylistSummary>> {
    load_for_items(&state, &a, &id).await?;
    if b.item_ids.is_empty() {
        return Err(ApiError::bad_request("no entries to remove"));
    }
    if playlists::remove_items(&state.db, &id, &b.item_ids, now_ms()).await?.is_none() {
        return Err(ApiError::not_found("playlist"));
    }
    Ok(Json(current_summary(&state, &id, &a.user_id).await?))
}

/// Puts the entries in a new order: drag and drop, keyboard moves, "harmonic order". The
/// list must be exactly the playlist's entries; if someone changed them meanwhile, 409.
#[utoipa::path(put, path = "/api/v1/playlists/{id}/order", tag = "playlists", params(("id" = String, Path)),
    request_body = PlaylistItemIds,
    responses((status = 200, body = PlaylistSummary), (status = 403, body = crate::error::Problem),
              (status = 404, body = crate::error::Problem), (status = 409, body = crate::error::Problem)))]
pub async fn reorder_playlist(
    State(state): State<AppState>,
    a: Auth,
    Path(id): Path<String>,
    Json(b): Json<PlaylistItemIds>,
) -> ApiResult<Json<PlaylistSummary>> {
    load_for_items(&state, &a, &id).await?;
    match playlists::reorder(&state.db, &id, &b.item_ids, now_ms()).await? {
        ReorderOutcome::Done => {}
        ReorderOutcome::Mismatch { current, missing, unknown } => {
            return Err(ApiError::conflict(format!(
                "the new order must list each of the playlist's {current} entries exactly once \
                 ({missing} left out, {unknown} unknown or repeated); reload the playlist and try again"
            )));
        }
        ReorderOutcome::NotFound => return Err(ApiError::not_found("playlist")),
    }
    Ok(Json(current_summary(&state, &id, &a.user_id).await?))
}
