//! Auxiox HTTP API (§10): REST + JSON under `/api/v1`, described by OpenAPI 3.1,
//! a WebSocket hub, and the embedded PWA.

pub mod auth;
pub mod dto;
pub mod dto_meta;
pub mod error;
pub mod metadata;
pub mod routes;
pub mod secrets;
pub mod state;
pub mod util;
pub mod web;

use axum::Router;
use axum::http::{HeaderName, HeaderValue, Request, header};
use axum::middleware::{self, Next};
use axum::response::Response;
use axum::routing::{get, post};
use tower_http::catch_panic::CatchPanicLayer;
use tower_http::compression::CompressionLayer;
use tower_http::compression::predicate::{DefaultPredicate, NotForContentType, Predicate};
use tower_http::trace::TraceLayer;
use utoipa::OpenApi;

pub use state::{ApiConfig, AppState, BoxFuture, CookieSecure, FfmpegStatus, ServerControl, UpdateStatus};

use routes::{admin, auth as auth_routes, images, library, pages, playlists, review, search, sources, stream, ws};

#[derive(OpenApi)]
#[openapi(
    info(title = "Auxiox API", description = "Self-hosted music server. See AUXIOX_SPEC.md §10.",
         license(name = "0BSD", identifier = "0BSD")),
    paths(
        routes::health,
        auth_routes::status, auth_routes::setup, auth_routes::login, auth_routes::logout, auth_routes::get_me, auth_routes::change_password,
        auth_routes::list_users, auth_routes::create_user, auth_routes::update_user, auth_routes::delete_user,
        auth_routes::list_devices, auth_routes::rename_device, auth_routes::delete_device,
        library::stats, library::albums, library::album, library::release, library::artists, library::artist_letters, library::artist,
        library::tracks, library::artist_tracks,
        pages::artist_credits, pages::artist_credit_tracks, pages::artist_works, pages::label, pages::place, pages::work,
        pages::set_override, pages::delete_override, pages::patch_credit, pages::set_preferred_edition,
        pages::merge_artist,
        review::list, review::get_progress, review::get, review::search, review::accept, review::not_on_musicbrainz,
        review::rematch, review::bulk_accept, review::refresh_release, review::candidate_cover,
        search::search,
        playlists::list_playlists, playlists::create_playlist, playlists::get_playlist, playlists::update_playlist,
        playlists::delete_playlist, playlists::add_playlist_items, playlists::remove_playlist_items,
        playlists::reorder_playlist, playlists::playlists_containing,
        sources::get, sources::set_secret, sources::set_source, sources::run, sources::rematch_all, sources::refresh_all,
        images::image,
        stream::stream,
        admin::library_settings, admin::start_scan, admin::list_jobs, admin::cancel_job,
        admin::never_split, admin::add_never_split, admin::remove_never_split,
        admin::update_status, admin::check_update, admin::install_update,
        ws::ws,
    ),
    components(schemas(error::Problem, dto::AlbumSort, dto::TrackSort, dto::ArtistsWho)),
    tags(
        (name = "auth", description = "Setup, login and sessions (§7)"),
        (name = "users", description = "User management (admin)"),
        (name = "devices", description = "Signed-in devices"),
        (name = "library", description = "Browse the library"),
        (name = "playlists", description = "Playlists: private, or shared read-only or editable (AUTH-007)"),
        (name = "images", description = "Artwork"),
        (name = "stream", description = "Audio streams (§8.1)"),
        (name = "review", description = "Review queue: matching decisions (§6.5)"),
        (name = "admin", description = "Scans, settings, metadata sources and updates"),
        (name = "jobs", description = "Background jobs"),
        (name = "events", description = "WebSocket events"),
        (name = "meta", description = "Health"),
    )
)]
pub struct ApiDoc;

/// The OpenAPI document as pretty JSON (used by `auxiox openapi` and the client generator).
pub fn openapi_json() -> String {
    ApiDoc::openapi().to_pretty_json().unwrap_or_else(|_| "{}".into())
}

/// AUTH-008 security headers on every response.
async fn security_headers(
    state: axum::extract::State<AppState>,
    req: Request<axum::body::Body>,
    next: Next,
) -> Response {
    let mut res = next.run(req).await;
    let h = res.headers_mut();
    h.insert(header::CONTENT_SECURITY_POLICY, state.web.csp.clone());
    h.insert(header::X_CONTENT_TYPE_OPTIONS, HeaderValue::from_static("nosniff"));
    h.insert(header::REFERRER_POLICY, HeaderValue::from_static("same-origin"));
    h.insert(header::X_FRAME_OPTIONS, HeaderValue::from_static("DENY"));
    h.insert(
        HeaderName::from_static("permissions-policy"),
        HeaderValue::from_static("camera=(), microphone=(), geolocation=(), payment=(), usb=()"),
    );
    h.insert(HeaderName::from_static("cross-origin-opener-policy"), HeaderValue::from_static("same-origin"));
    res
}

pub fn router(state: AppState) -> Router {
    let api = Router::new()
        .route("/health", get(routes::health))
        .route("/openapi.json", get(routes::openapi))
        .route("/auth/status", get(auth_routes::status))
        .route("/auth/setup", post(auth_routes::setup))
        .route("/auth/login", post(auth_routes::login))
        .route("/auth/logout", post(auth_routes::logout))
        .route("/auth/me", get(auth_routes::get_me))
        .route("/auth/password", post(auth_routes::change_password))
        .route("/users", get(auth_routes::list_users).post(auth_routes::create_user))
        .route("/users/{id}", axum::routing::patch(auth_routes::update_user).delete(auth_routes::delete_user))
        .route("/devices", get(auth_routes::list_devices))
        .route("/devices/{id}", axum::routing::patch(auth_routes::rename_device).delete(auth_routes::delete_device))
        .route("/library/stats", get(library::stats))
        .route("/library/release-groups", get(library::albums))
        .route("/library/release-groups/{id}", get(library::album))
        .route("/library/releases/{id}", get(library::release))
        .route("/library/artists", get(library::artists))
        .route("/library/artists/letters", get(library::artist_letters))
        .route("/library/artists/{id}", get(library::artist))
        .route("/library/tracks", get(library::tracks))
        .route("/library/artists/{id}/tracks", get(library::artist_tracks))
        .route("/library/artists/{id}/credits", get(pages::artist_credits))
        .route("/library/artists/{id}/credits/tracks", get(pages::artist_credit_tracks))
        .route("/library/artists/{id}/works", get(pages::artist_works))
        .route("/library/artists/{id}/merge", post(pages::merge_artist))
        .route("/library/labels/{id}", get(pages::label))
        .route("/library/places/{id}", get(pages::place))
        .route("/library/works/{id}", get(pages::work))
        .route("/library/overrides", axum::routing::put(pages::set_override).delete(pages::delete_override))
        .route("/library/credits/{id}", axum::routing::patch(pages::patch_credit))
        .route("/library/release-groups/{id}/preferred-edition", axum::routing::put(pages::set_preferred_edition))
        .route("/library/releases/{id}/refresh", post(review::refresh_release))
        .route("/search", get(search::search))
        .route("/playlists", get(playlists::list_playlists).post(playlists::create_playlist))
        .route("/playlists/containing", post(playlists::playlists_containing))
        .route(
            "/playlists/{id}",
            get(playlists::get_playlist).patch(playlists::update_playlist).delete(playlists::delete_playlist),
        )
        .route("/playlists/{id}/items", post(playlists::add_playlist_items))
        .route("/playlists/{id}/items/remove", post(playlists::remove_playlist_items))
        .route("/playlists/{id}/order", axum::routing::put(playlists::reorder_playlist))
        .route("/review", get(review::list))
        .route("/review/progress", get(review::get_progress))
        .route("/review/bulk-accept", post(review::bulk_accept))
        .route("/review/{id}", get(review::get))
        .route("/review/{id}/search", post(review::search))
        .route("/review/{id}/accept", post(review::accept))
        .route("/review/{id}/not-on-musicbrainz", post(review::not_on_musicbrainz))
        .route("/review/{id}/rematch", post(review::rematch))
        .route("/review/{id}/candidates/{candidate_id}/cover", get(review::candidate_cover))
        .route("/admin/metadata", get(sources::get))
        .route("/admin/metadata/secrets/{name}", axum::routing::put(sources::set_secret))
        .route("/admin/metadata/sources/{source}", axum::routing::put(sources::set_source))
        .route("/admin/metadata/run", post(sources::run))
        .route("/admin/metadata/rematch", post(sources::rematch_all))
        .route("/admin/metadata/refresh", post(sources::refresh_all))
        .route("/images/{id}", get(images::image))
        .route("/stream/{id}", get(stream::stream))
        .route("/admin/library", get(admin::library_settings))
        .route("/admin/scans", post(admin::start_scan))
        .route(
            "/admin/never-split",
            get(admin::never_split).post(admin::add_never_split).delete(admin::remove_never_split),
        )
        .route("/admin/update", get(admin::update_status))
        .route("/admin/update/check", post(admin::check_update))
        .route("/admin/update/install", post(admin::install_update))
        .route("/jobs", get(admin::list_jobs))
        .route("/jobs/{id}/cancel", post(admin::cancel_job))
        .route("/ws", get(ws::ws))
        .fallback(|| async { error::ApiError::not_found("endpoint") });

    Router::new()
        .nest("/api/v1", api)
        .route("/metrics", get(routes::metrics))
        .fallback(web::serve)
        .layer(middleware::from_fn_with_state(state.clone(), security_headers))
        // Audio is already compressed, and compressing it would break byte ranges.
        .layer(
            CompressionLayer::new().compress_when(
                DefaultPredicate::new()
                    .and(NotForContentType::const_new("audio/"))
                    .and(NotForContentType::const_new("application/octet-stream")),
            ),
        )
        .layer(TraceLayer::new_for_http())
        .layer(CatchPanicLayer::new())
        .with_state(state)
}

#[cfg(test)]
mod tests {
    /// Every `$ref` in the OpenAPI document must resolve (the TS client generator fails otherwise).
    #[test]
    fn openapi_refs_resolve() {
        let doc: serde_json::Value = serde_json::from_str(&super::openapi_json()).unwrap();
        let schemas = doc["components"]["schemas"].as_object().unwrap();
        let text = doc.to_string();
        for part in text.split("#/components/schemas/").skip(1) {
            let name: String = part.chars().take_while(|c| c.is_ascii_alphanumeric() || *c == '_').collect();
            assert!(schemas.contains_key(&name), "unresolved schema reference {name}");
        }
    }

    /// Operation IDs name the generated client's types; two routes with one ID get wrong types.
    #[test]
    fn operation_ids_are_unique() {
        let doc: serde_json::Value = serde_json::from_str(&super::openapi_json()).unwrap();
        let mut seen = std::collections::HashMap::new();
        for (path, ops) in doc["paths"].as_object().unwrap() {
            for (method, op) in ops.as_object().unwrap() {
                let id = op["operationId"].as_str().unwrap_or_default().to_owned();
                if let Some(other) = seen.insert(id.clone(), format!("{method} {path}")) {
                    panic!("operationId {id} is used by {other} and {method} {path}");
                }
            }
        }
    }
}
