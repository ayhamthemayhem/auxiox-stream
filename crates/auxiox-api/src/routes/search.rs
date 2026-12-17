//! One search box over artists (with aliases), people from credits, albums, tracks, works,
//! labels, studios and playlists (§6.10, SRCH-001).

use auxiox_db::{browse, playlists, search};
use axum::Json;
use axum::extract::{Query, State};

use crate::auth::Auth;
use crate::dto::*;
use crate::error::{ApiError, ApiResult};
use crate::state::AppState;

#[utoipa::path(get, path = "/api/v1/search", tag = "library", operation_id = "search_library", params(SearchQuery),
    responses((status = 200, body = SearchResults)))]
pub async fn search(
    State(state): State<AppState>,
    a: Auth,
    Query(q): Query<SearchQuery>,
) -> ApiResult<Json<SearchResults>> {
    if q.q.len() > 500 {
        return Err(ApiError::bad_request("query too long"));
    }
    let query = search::parse(&q.q);
    let limit = q.limit.unwrap_or(8).clamp(1, 50);
    let mut hits = search::search(&state.db, &query, limit).await?;
    // Playlists the caller may see, searched per request (see `playlists::search`).
    hits.extend(playlists::search(&state.db, &a.user_id, &query, limit).await?);
    hits.sort_by(|a, b| b.score.total_cmp(&a.score).then_with(|| a.name.cmp(&b.name)));
    // Groups in the order of their best hit (hits arrive best first).
    let mut groups: Vec<SearchGroup> = Vec::new();
    for h in hits {
        let (album_id, release_id) = match h.entity_type.as_str() {
            "track" => browse::track_album(&state.db, &h.entity_id).await?.unzip(),
            _ => (None, None),
        };
        let hit = SearchHit {
            id: h.entity_id,
            name: h.name,
            subtitle: h.subtitle,
            image_id: h.image_id,
            score: h.score,
            album_id,
            release_id,
            matched: h.matched.map(str::to_owned),
        };
        match groups.iter_mut().find(|g| g.kind == h.entity_type) {
            Some(g) => g.hits.push(hit),
            None => groups.push(SearchGroup { kind: h.entity_type, hits: vec![hit] }),
        }
    }
    Ok(Json(SearchResults { groups }))
}
