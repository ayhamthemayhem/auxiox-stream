//! API-004 images: resized on demand, cached on disk, served with immutable caching
//! (an image's ID changes whenever its content changes).

use std::io::Cursor;
use std::path::PathBuf;

use axum::body::Body;
use axum::extract::{Path, Query, State};
use axum::http::{HeaderValue, StatusCode, header};
use axum::response::{IntoResponse, Response};
use image::ImageReader;
use image::imageops::FilterType;

use crate::auth::Auth;
use crate::dto::ImageQuery;
use crate::error::{ApiError, ApiResult};
use crate::state::AppState;

const SIZES: &[u32] = &[64, 128, 256, 512, 1024];

#[utoipa::path(get, path = "/api/v1/images/{id}", tag = "images", params(("id" = String, Path), ImageQuery),
    responses((status = 200, content_type = "image/jpeg", description = "Image bytes"),
              (status = 404, body = crate::error::Problem)))]
pub async fn image(
    State(state): State<AppState>,
    _a: Auth,
    Path(id): Path<String>,
    Query(q): Query<ImageQuery>,
) -> ApiResult<Response> {
    if !auxiox_core::id::is_valid(&id) {
        return Err(ApiError::not_found("image"));
    }
    let size = match q.size.as_deref() {
        None => Some(512),
        Some("original") => None,
        Some(s) => {
            let n: u32 =
                s.parse().map_err(|_| ApiError::bad_request("size must be 64, 128, 256, 512, 1024 or original"))?;
            if !SIZES.contains(&n) {
                return Err(ApiError::bad_request("size must be 64, 128, 256, 512, 1024 or original"));
            }
            Some(n)
        }
    };
    match q.format.as_deref() {
        None | Some("jpeg" | "jpg" | "webp" | "avif") => {}
        Some(_) => return Err(ApiError::bad_request("format must be jpeg, webp or avif")),
    }
    let img = auxiox_db::images::get(&state.db, &id).await?.ok_or_else(|| ApiError::not_found("image"))?;

    let cache_dir = state.config.cache_dir.join("images");
    let cache_path = cache_dir.join(format!("{}-{}.jpg", img.id, size.map_or("orig".into(), |s| s.to_string())));
    if let Ok(bytes) = tokio::fs::read(&cache_path).await {
        return Ok(respond(bytes, "image/jpeg"));
    }

    // Load the source bytes. Paths come only from the database (AUTH-006).
    let (bytes, mime) = match img.source.as_str() {
        "folder" => {
            let path = PathBuf::from(&img.source_ref);
            let bytes = tokio::fs::read(&path).await.map_err(|_| ApiError::not_found("image file"))?;
            let mime = mime_guess::from_path(&path).first_or_octet_stream().to_string();
            (bytes, mime)
        }
        "embedded" => {
            let path = auxiox_db::files::path_of(&state.db, &img.source_ref)
                .await?
                .ok_or_else(|| ApiError::not_found("image file"))?;
            tokio::task::spawn_blocking(move || auxiox_scanner::read::embedded_picture(std::path::Path::new(&path)))
                .await
                .map_err(ApiError::internal)?
                .ok_or_else(|| ApiError::not_found("embedded picture"))?
        }
        // Remote artwork: downloaded on first view through the metadata client (rate
        // limited, cached on disk for a year), then resized like local images.
        remote @ ("coverartarchive" | "commons") => {
            let url = img.source_url.clone().ok_or_else(|| ApiError::not_found("image"))?;
            let md = &state.metadata.enricher.md;
            let fetched = if remote == "commons" {
                md.download(auxiox_metadata::Source::Commons, &url).await
            } else {
                auxiox_metadata::coverart::download(md, &url).await
            };
            let bytes = fetched.map_err(|e| match e {
                auxiox_metadata::FetchError::NotFound => ApiError::not_found("image"),
                other => ApiError::new(StatusCode::SERVICE_UNAVAILABLE, "source-unavailable", other.to_string()),
            })?;
            let mime = img.mime.clone().unwrap_or_else(|| "image/jpeg".into());
            (bytes, mime)
        }
        _ => return Err(ApiError::not_found("image")),
    };

    // Originals that are already JPEG are passed through unchanged.
    if size.is_none() && mime == "image/jpeg" {
        return Ok(respond(bytes, "image/jpeg"));
    }
    let out = tokio::task::spawn_blocking(move || -> Result<Vec<u8>, String> {
        let decoded = ImageReader::new(Cursor::new(&bytes))
            .with_guessed_format()
            .map_err(|e| e.to_string())?
            .decode()
            .map_err(|e| e.to_string())?;
        let resized = match size {
            Some(s) if decoded.width() > s || decoded.height() > s => decoded.resize(s, s, FilterType::CatmullRom),
            _ => decoded,
        };
        let mut buf = Vec::new();
        let rgb = resized.to_rgb8();
        let mut enc = image::codecs::jpeg::JpegEncoder::new_with_quality(&mut buf, 85);
        enc.encode_image(&rgb).map_err(|e| e.to_string())?;
        Ok(buf)
    })
    .await
    .map_err(ApiError::internal)?
    .map_err(|e| ApiError::new(StatusCode::UNPROCESSABLE_ENTITY, "bad-image", e))?;

    if tokio::fs::create_dir_all(&cache_dir).await.is_ok() {
        let tmp = cache_path.with_extension("tmp");
        if tokio::fs::write(&tmp, &out).await.is_ok() {
            let _ = tokio::fs::rename(&tmp, &cache_path).await;
        }
    }
    Ok(respond(out, "image/jpeg"))
}

fn respond(bytes: Vec<u8>, mime: &'static str) -> Response {
    let mut res = Body::from(bytes).into_response();
    let h = res.headers_mut();
    h.insert(header::CONTENT_TYPE, HeaderValue::from_static(mime));
    h.insert(header::CACHE_CONTROL, HeaderValue::from_static("private, max-age=31536000, immutable"));
    res
}
