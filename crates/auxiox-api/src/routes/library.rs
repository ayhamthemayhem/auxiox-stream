//! Library browsing from tag-derived entities (SCAN-004).

use std::collections::HashMap;

use auxiox_core::quality::{FileQuality, file_label};
use auxiox_core::tags::TagView;
use auxiox_db::browse::{self, AlbumSort as DbSort};
use axum::Json;
use axum::extract::{Path, Query, State};
use axum::http::HeaderMap;
use axum::response::Response;

use crate::auth::Auth;
use crate::dto::*;
use crate::error::{ApiError, ApiResult};
use crate::state::AppState;
use crate::util::{clamp_limit, decode_cursor, encode_cursor, json_etag, ts};

fn json_list(s: &str) -> Vec<String> {
    serde_json::from_str(s).unwrap_or_default()
}

fn card(r: browse::ReleaseGroupItem) -> AlbumCard {
    AlbumCard {
        id: r.id,
        title: r.title,
        artist_credit: r.artist_credit,
        artist_id: r.first_artist_id,
        year: r.year,
        primary_type: r.primary_type,
        secondary_types: json_list(&r.secondary_types),
        edition_count: r.edition_count,
        cover_image_id: r.cover_image_id,
        quality: r.quality,
        added_at: r.added_at.map(ts),
    }
}

fn credit(rows: Vec<browse::CreditNameRow>) -> Vec<CreditName> {
    rows.into_iter()
        .map(|r| CreditName {
            artist_id: r.artist_id,
            name: r.name,
            credited_as: r.credited_as,
            join_phrase: r.join_phrase,
        })
        .collect()
}

fn labels(packed: Option<&str>) -> Vec<LabelRef> {
    packed
        .unwrap_or("")
        .split('\u{1e}')
        .filter(|s| !s.is_empty())
        .map(|entry| {
            let (name, cat) = entry.split_once('\u{1f}').unwrap_or((entry, ""));
            LabelRef {
                id: None,
                name: (!name.is_empty()).then(|| name.to_string()),
                catalog_number: (!cat.is_empty()).then(|| cat.to_string()),
            }
        })
        .collect()
}

#[utoipa::path(get, path = "/api/v1/library/stats", tag = "library", responses((status = 200, body = LibraryStats)))]
pub async fn stats(State(state): State<AppState>, _a: Auth) -> ApiResult<Json<LibraryStats>> {
    let s = browse::stats(&state.db).await?;
    let last = auxiox_db::kv::get(&state.db, auxiox_db::kv::LAST_FULL_SCAN).await?;
    Ok(Json(LibraryStats {
        files: s.files,
        tracks: s.tracks,
        albums: s.albums,
        artists: s.artists,
        total_duration_ms: s.total_duration_ms,
        total_size_bytes: s.total_size,
        pending_analysis: s.pending_analysis,
        last_scan_at: last.and_then(|v| v.parse().ok()).map(ts),
    }))
}

/// Albums (release groups) in the library (ED-001).
#[utoipa::path(get, path = "/api/v1/library/release-groups", tag = "library", params(AlbumListQuery),
    responses((status = 200, body = AlbumPage)))]
pub async fn albums(
    State(state): State<AppState>,
    _a: Auth,
    Query(q): Query<AlbumListQuery>,
) -> ApiResult<Json<AlbumPage>> {
    let limit = clamp_limit(q.limit);
    let cursor = decode_cursor(q.cursor.as_deref())?;
    let sort = match q.sort.unwrap_or_default() {
        AlbumSort::Title => DbSort::Title,
        AlbumSort::Artist => DbSort::Artist,
        AlbumSort::Year => DbSort::Year,
        AlbumSort::Added => DbSort::Added,
    };
    let rows =
        browse::release_groups(&state.db, sort, cursor.as_ref().map(|(k, i)| (k.as_str(), i.as_str())), limit + 1)
            .await?;
    let more = rows.len() as i64 > limit;
    let mut items: Vec<_> = rows.into_iter().take(limit as usize).collect();
    let next_cursor = if more { items.last().map(|r| encode_cursor(&r.sort_key, &r.id)) } else { None };
    Ok(Json(AlbumPage { items: items.drain(..).map(card).collect(), next_cursor }))
}

/// One album with its editions (ED-002).
#[utoipa::path(get, path = "/api/v1/library/release-groups/{id}", tag = "library", params(("id" = String, Path)),
    responses((status = 200, body = AlbumDetail), (status = 404, body = crate::error::Problem)))]
pub async fn album(
    State(state): State<AppState>,
    _a: Auth,
    headers: HeaderMap,
    Path(id): Path<String>,
) -> ApiResult<Response> {
    let rg = browse::release_group(&state.db, &id).await?.ok_or_else(|| ApiError::not_found("album"))?;
    let artist_credit = match &rg.artist_credit_id {
        Some(c) => credit(browse::credit_names(&state.db, c).await?),
        None => vec![],
    };
    let editions: Vec<Edition> = browse::editions(&state.db, &id)
        .await?
        .into_iter()
        .map(|e| Edition {
            labels: labels(e.labels.as_deref()),
            id: e.id,
            title: e.title,
            disambiguation: e.disambiguation,
            date: e.date,
            country: e.country,
            status: e.status,
            barcode: e.barcode,
            format: e.format,
            track_count: e.track_count,
            local_track_count: e.local_track_count,
            duration_ms: e.duration_ms,
            quality: e.quality,
            cover_image_id: e.cover_image_id,
            in_library: e.in_library,
            mbid: e.mbid,
        })
        .collect();
    // ED-003 (until user/admin choices exist in M2): the most complete in-library edition,
    // then the highest quality, then the earliest.
    let preferred = editions
        .iter()
        .filter(|e| e.in_library)
        .max_by(|a, b| {
            let complete = |e: &Edition| e.local_track_count >= e.track_count;
            complete(a)
                .cmp(&complete(b))
                .then(quality_rank(a.quality.as_deref()).cmp(&quality_rank(b.quality.as_deref())))
                .then(b.date.cmp(&a.date))
        })
        .map(|e| e.id.clone());
    let detail = AlbumDetail {
        genres: browse::genres(&state.db, "release_group", &rg.id).await?,
        id: rg.id,
        title: rg.title,
        artist_credit,
        primary_type: rg.primary_type,
        secondary_types: json_list(&rg.secondary_types),
        first_release_date: rg.first_release_date,
        year: rg.year,
        mbid: rg.mbid,
        cover_image_id: rg.cover_image_id,
        quality: rg.quality,
        editions,
        preferred_edition_id: preferred,
    };
    Ok(json_etag(&headers, &detail))
}

fn quality_rank(q: Option<&str>) -> (u8, u32) {
    let Some(q) = q else { return (0, 0) };
    let tier = if q.starts_with("DSD") {
        4
    } else if q.starts_with("Hi-Res") {
        3
    } else if q.starts_with("Lossless") {
        2
    } else if q == "Mixed" {
        1
    } else {
        0
    };
    let digits: String = q.chars().filter(char::is_ascii_digit).collect();
    (tier, digits.parse().unwrap_or(0))
}

/// One edition with its tracklist, files and release facts (§6.7).
#[utoipa::path(get, path = "/api/v1/library/releases/{id}", tag = "library", params(("id" = String, Path)),
    responses((status = 200, body = ReleaseDetail), (status = 404, body = crate::error::Problem)))]
pub async fn release(
    State(state): State<AppState>,
    _a: Auth,
    headers: HeaderMap,
    Path(id): Path<String>,
) -> ApiResult<Response> {
    let r = browse::release(&state.db, &id).await?.ok_or_else(|| ApiError::not_found("release"))?;
    let artist_credit = match &r.artist_credit_id {
        Some(c) => credit(browse::credit_names(&state.db, c).await?),
        None => vec![],
    };
    let mut credits: HashMap<String, Vec<CreditName>> = HashMap::new();
    for row in browse::release_track_credit_names(&state.db, &id).await? {
        let key = row.artist_credit_id.clone();
        credits.entry(key).or_default().extend(credit(vec![row]));
    }

    let mut media: Vec<Medium> = browse::media(&state.db, &id)
        .await?
        .into_iter()
        .map(|m| Medium { id: m.id, position: m.position, format: m.format, title: m.title, tracks: vec![] })
        .collect();
    let index: HashMap<String, usize> = media.iter().enumerate().map(|(i, m)| (m.id.clone(), i)).collect();
    for row in browse::release_tracks(&state.db, &id).await? {
        let Some(&mi) = index.get(&row.medium_id) else { continue };
        let tracks = &mut media[mi].tracks;
        if tracks.last().is_none_or(|t| t.id != row.track_id) {
            let same_as_album = row.artist_credit_id == r.artist_credit_id;
            tracks.push(Track {
                id: row.track_id.clone(),
                position: row.position,
                number: row.number.clone(),
                title: row.title.clone(),
                artist_credit: if same_as_album {
                    vec![]
                } else {
                    row.artist_credit_id.as_ref().and_then(|c| credits.get(c)).cloned().unwrap_or_default()
                },
                length_ms: row.length_ms,
                recording_id: row.recording_id.clone(),
                files: vec![],
            });
        }
        if let Some(file_id) = row.file_id {
            let q = FileQuality {
                lossless: row.is_lossless.unwrap_or(false),
                dsd_rate: row.dsd_rate.filter(|_| row.is_dsd.unwrap_or(false)).map(|v| v as u32),
                sample_rate: row.sample_rate.map(|v| v as u32),
                bit_depth: row.bit_depth.map(|v| v as u32),
            };
            if let Some(t) = tracks.last_mut() {
                t.files.push(FileInfo {
                    id: file_id,
                    container: row.container.unwrap_or_default(),
                    codec: row.codec,
                    sample_rate: row.sample_rate,
                    bit_depth: row.bit_depth,
                    channels: row.channels,
                    bitrate: row.bitrate,
                    lossless: q.lossless,
                    dsd_rate: q.dsd_rate.map(i64::from),
                    duration_ms: row.duration_ms.unwrap_or(0),
                    size: row.size.unwrap_or(0),
                    quality: file_label(&q),
                });
            }
        }
    }

    let tags = browse::first_file_tags(&state.db, &id).await?.map(|t| auxiox_scanner::album::parse_tags(&t));
    let tag = |k: &str| tags.as_ref().and_then(|t| TagView(t).get(k).map(String::from));
    let labels = browse::release_labels(&state.db, &id)
        .await?
        .into_iter()
        .map(|l| LabelRef { id: l.label_id, name: l.name, catalog_number: l.catalog_number })
        .collect();
    let detail = ReleaseDetail {
        genres: browse::genres(&state.db, "release_group", &r.release_group_id).await?,
        copyright: tag("COPYRIGHT"),
        language: tag("LANGUAGE"),
        script: tag("SCRIPT"),
        album: AlbumSummary {
            id: r.release_group_id.clone(),
            title: r.rg_title,
            primary_type: r.rg_primary_type,
            secondary_types: json_list(&r.rg_secondary_types),
            first_release_date: r.rg_first_release_date,
            year: r.rg_year,
        },
        id: r.id,
        title: r.title,
        disambiguation: r.disambiguation,
        status: r.status,
        date: r.date,
        country: r.country,
        barcode: r.barcode,
        packaging: r.packaging,
        artist_credit,
        mbid: r.mbid,
        discogs_release_id: r.discogs_release_id,
        format: r.format,
        track_count: r.track_count,
        local_track_count: r.local_track_count,
        duration_ms: r.duration_ms,
        quality: r.quality,
        cover_image_id: r.cover_image_id,
        source: r.source,
        labels,
        media,
    };
    Ok(json_etag(&headers, &detail))
}

#[utoipa::path(get, path = "/api/v1/library/artists", tag = "library", params(PageQuery),
    responses((status = 200, body = ArtistPage)))]
pub async fn artists(
    State(state): State<AppState>,
    _a: Auth,
    Query(q): Query<PageQuery>,
) -> ApiResult<Json<ArtistPage>> {
    let limit = clamp_limit(q.limit);
    let cursor = decode_cursor(q.cursor.as_deref())?;
    let rows = browse::artists(&state.db, cursor.as_ref().map(|(k, i)| (k.as_str(), i.as_str())), limit + 1).await?;
    let more = rows.len() as i64 > limit;
    let items: Vec<_> = rows.into_iter().take(limit as usize).collect();
    let next_cursor = if more { items.last().map(|r| encode_cursor(&r.sort_name, &r.id)) } else { None };
    Ok(Json(ArtistPage {
        items: items
            .into_iter()
            .map(|a| ArtistCard {
                id: a.id,
                name: a.name,
                sort_name: a.sort_name,
                disambiguation: a.disambiguation,
                album_count: a.album_count,
                track_count: a.track_count,
                image_id: a.cover_image_id,
            })
            .collect(),
        next_cursor,
    }))
}

#[utoipa::path(get, path = "/api/v1/library/artists/{id}", tag = "library", params(("id" = String, Path)),
    responses((status = 200, body = ArtistDetail), (status = 404, body = crate::error::Problem)))]
pub async fn artist(
    State(state): State<AppState>,
    _a: Auth,
    headers: HeaderMap,
    Path(id): Path<String>,
) -> ApiResult<Response> {
    let a = browse::artist(&state.db, &id).await?.ok_or_else(|| ApiError::not_found("artist"))?;
    let mut albums = Vec::new();
    let mut appears_on = Vec::new();
    for (main, rg) in browse::artist_release_groups(&state.db, &id).await? {
        let mut c = card(rg);
        if main {
            c.artist_id = Some(id.clone());
            albums.push(c);
        } else {
            appears_on.push(c);
        }
    }
    let detail = ArtistDetail {
        id: a.id,
        name: a.name,
        sort_name: a.sort_name,
        disambiguation: a.disambiguation,
        kind: a.r#type,
        country: a.country,
        begin_date: a.begin_date,
        end_date: a.end_date,
        mbid: a.mbid,
        album_count: a.album_count,
        track_count: a.track_count,
        albums,
        appears_on,
    };
    Ok(json_etag(&headers, &detail))
}

#[utoipa::path(get, path = "/api/v1/library/tracks", tag = "library", params(PageQuery),
    responses((status = 200, body = TrackPage)))]
pub async fn tracks(State(state): State<AppState>, _a: Auth, Query(q): Query<PageQuery>) -> ApiResult<Json<TrackPage>> {
    let limit = clamp_limit(q.limit);
    let cursor = decode_cursor(q.cursor.as_deref())?;
    let rows = browse::tracks(&state.db, cursor.as_ref().map(|(k, i)| (k.as_str(), i.as_str())), limit + 1).await?;
    let more = rows.len() as i64 > limit;
    let items: Vec<_> = rows.into_iter().take(limit as usize).collect();
    let next_cursor = if more { items.last().map(|r| encode_cursor(&r.sort_key, &r.id)) } else { None };
    Ok(Json(TrackPage {
        items: items
            .into_iter()
            .map(|t| TrackItem {
                id: t.id,
                title: t.title,
                artist_credit: t.artist_credit,
                release_id: t.release_id,
                release_title: t.release_title,
                album_id: t.release_group_id,
                cover_image_id: t.cover_image_id,
                length_ms: t.length_ms,
                disc: t.disc,
                position: t.position,
            })
            .collect(),
        next_cursor,
    }))
}
