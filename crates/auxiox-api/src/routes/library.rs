//! Library browsing from tag-derived entities (SCAN-004).

use std::collections::{HashMap, HashSet};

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

use super::pages::{self, Overrides, json_list};

pub(crate) fn card(r: browse::ReleaseGroupItem) -> AlbumCard {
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
            // label ID, name, catalogue number
            let mut f = entry.split('\u{1f}').map(|v| (!v.is_empty()).then(|| v.to_string()));
            LabelRef { id: f.next().flatten(), name: f.next().flatten(), catalog_number: f.next().flatten() }
        })
        .collect()
}

#[utoipa::path(get, path = "/api/v1/library/stats", tag = "library", responses((status = 200, body = LibraryStats)))]
pub async fn stats(State(state): State<AppState>, _a: Auth) -> ApiResult<Json<LibraryStats>> {
    let s = browse::stats(&state.db, auxiox_scanner::analysis::REVISION).await?;
    let last = auxiox_db::kv::get(&state.db, auxiox_db::kv::LAST_FULL_SCAN).await?;
    Ok(Json(LibraryStats {
        files: s.files,
        tracks: s.tracks,
        albums: s.albums,
        artists: s.artists,
        own_artists: s.own_artists,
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
    a: Auth,
    headers: HeaderMap,
    Path(id): Path<String>,
) -> ApiResult<Response> {
    let rg = browse::release_group(&state.db, &id).await?.ok_or_else(|| ApiError::not_found("album"))?;
    pages::prioritise(&state, "release_group", &id).await;
    let artist_credit = match &rg.artist_credit_id {
        Some(c) => credit(browse::credit_names(&state.db, c).await?),
        None => vec![],
    };
    let rows = browse::editions(&state.db, &id).await?;
    let (choice, global) = auxiox_db::pages::preferred_edition(&state.db, &id, &a.user_id).await?;
    let preferred = preferred_edition(&rows, choice.as_deref(), global.as_deref());
    let editions: Vec<Edition> = rows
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
    let ov = Overrides::load(&state, "release_group", std::slice::from_ref(&rg.id), &a.user_id).await?;
    let mut title = rg.title;
    ov.apply(&rg.id, "title", &mut title);
    let mut first_release_date = rg.first_release_date;
    ov.apply_opt(&rg.id, "first_release_date", &mut first_release_date);
    let mut primary_type = rg.primary_type;
    ov.apply_opt(&rg.id, "primary_type", &mut primary_type);
    let about = pages::album_about(&state, &rg.id, artist_credit.first().map(|c| c.artist_id.as_str())).await?;
    let detail = AlbumDetail {
        genres: browse::genres(&state.db, "release_group", &rg.id).await?,
        id: rg.id,
        title,
        artist_credit,
        primary_type,
        secondary_types: json_list(&rg.secondary_types),
        year: first_release_date.as_deref().and_then(|d| d.get(..4)?.parse().ok()).or(rg.year),
        first_release_date,
        mbid: rg.mbid,
        cover_image_id: rg.cover_image_id,
        quality: rg.quality,
        editions,
        preferred_edition_id: preferred,
        preferred_edition_choice: choice,
        preferred_edition_global: global,
        disambiguation: rg.disambiguation,
        about,
        overrides: ov.into_list(),
    };
    Ok(json_etag(&headers, &detail))
}

/// ED-003: the edition "play the album" uses: the user's choice, the admin's choice, then
/// the highest-quality complete edition, then the earliest. Only editions in the library.
pub(crate) fn preferred_edition(
    editions: &[browse::EditionRow],
    choice: Option<&str>,
    global: Option<&str>,
) -> Option<String> {
    let playable =
        |rid: Option<&str>| rid.filter(|rid| editions.iter().any(|e| e.id == *rid && e.in_library)).map(String::from);
    let automatic = editions
        .iter()
        .filter(|e| e.in_library)
        .max_by(|a, b| {
            let complete = |e: &browse::EditionRow| e.local_track_count >= e.track_count;
            complete(a)
                .cmp(&complete(b))
                .then(quality_rank(a.quality.as_deref()).cmp(&quality_rank(b.quality.as_deref())))
                .then(b.date.cmp(&a.date))
        })
        .map(|e| e.id.clone());
    playable(choice).or_else(|| playable(global)).or(automatic)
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
    a: Auth,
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
                    tempo: TempoInfo::pick(row.bpm, row.tag_bpm),
                    key: KeyInfo::pick(row.musical_key, row.tag_key),
                });
            }
        }
    }

    // Overrides (DM-001) on the release and its tracks; track numbers for the credits.
    let track_ids: Vec<String> = media.iter().flat_map(|m| m.tracks.iter().map(|t| t.id.clone())).collect();
    let mut ov = Overrides::load(&state, "release", std::slice::from_ref(&r.id), &a.user_id).await?;
    let track_ov = Overrides::load(&state, "track", &track_ids, &a.user_id).await?;
    let multi_disc = media.len() > 1;
    let mut track_numbers = HashMap::new();
    for m in &mut media {
        for t in &mut m.tracks {
            track_ov.apply(&t.id, "title", &mut t.title);
            track_ov.apply(&t.id, "number", &mut t.number);
            let shown = if multi_disc { format!("{}-{}", m.position, t.number) } else { t.number.clone() };
            track_numbers.insert(t.id.clone(), (track_numbers.len(), shown));
        }
    }
    ov.extend(track_ov);
    let credits = pages::release_credits(&state, &id, &track_numbers, a.is_admin()).await?;
    let extra = auxiox_db::pages::release_extra(&state.db, &id).await?;

    let tags = browse::first_file_tags(&state.db, &id).await?.map(|t| auxiox_scanner::album::parse_tags(&t));
    let tag = |k: &str| tags.as_ref().and_then(|t| TagView(t).get(k).map(String::from));
    let labels = browse::release_labels(&state.db, &id)
        .await?
        .into_iter()
        .map(|l| LabelRef { id: l.label_id, name: l.name, catalog_number: l.catalog_number })
        .collect();
    let mut title = r.title;
    ov.apply(&r.id, "title", &mut title);
    let (mut disambiguation, mut status, mut date, mut country, mut barcode, mut packaging) =
        (r.disambiguation, r.status, r.date, r.country, r.barcode, r.packaging);
    for (field, value) in [
        ("disambiguation", &mut disambiguation),
        ("status", &mut status),
        ("date", &mut date),
        ("country", &mut country),
        ("barcode", &mut barcode),
        ("packaging", &mut packaging),
    ] {
        ov.apply_opt(&r.id, field, value);
    }
    let detail = ReleaseDetail {
        genres: browse::genres(&state.db, "release_group", &r.release_group_id).await?,
        copyright: tag("COPYRIGHT"),
        language: extra.as_ref().and_then(|x| x.language.clone()).or_else(|| tag("LANGUAGE")),
        script: extra.as_ref().and_then(|x| x.script.clone()).or_else(|| tag("SCRIPT")),
        credits,
        images: pages::images(&state, "release", &r.id).await?,
        discogs: pages::discogs_extras(&state, &r.id).await?,
        links: pages::links(&state, "release", &r.id).await?,
        matches: pages::local_matches(&state, &r.id).await?,
        extra_files: pages::extra_files(&state, &r.id).await?,
        overrides: ov.into_list(),
        fetched_at: extra.and_then(|x| x.fetched_at).map(ts),
        album: AlbumSummary {
            id: r.release_group_id.clone(),
            title: r.rg_title,
            primary_type: r.rg_primary_type,
            secondary_types: json_list(&r.rg_secondary_types),
            first_release_date: r.rg_first_release_date,
            year: r.rg_year,
        },
        id: r.id,
        title,
        disambiguation,
        status,
        date,
        country,
        barcode,
        packaging,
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

/// The letters artist names start with (A–Z, `#` for anything else): the A–Z strip dims
/// the others.
#[utoipa::path(get, path = "/api/v1/library/artists/letters", tag = "library", params(ArtistLettersQuery),
    responses((status = 200, body = Vec<String>)))]
pub async fn artist_letters(
    State(state): State<AppState>,
    _a: Auth,
    Query(q): Query<ArtistLettersQuery>,
) -> ApiResult<Json<Vec<String>>> {
    Ok(Json(browse::artist_letters(&state.db, q.who.unwrap_or_default() == ArtistsWho::Own).await?))
}

#[utoipa::path(get, path = "/api/v1/library/artists", tag = "library", params(ArtistsQuery),
    responses((status = 200, body = ArtistPage), (status = 400, body = crate::error::Problem)))]
pub async fn artists(
    State(state): State<AppState>,
    _a: Auth,
    Query(q): Query<ArtistsQuery>,
) -> ApiResult<Json<ArtistPage>> {
    let limit = clamp_limit(q.limit);
    let cursor = decode_cursor(q.cursor.as_deref())?;
    let letter = match q.letter.as_deref() {
        None | Some("") => None,
        Some("#") => Some("#".to_owned()),
        Some(l) if l.len() == 1 && l.chars().all(|c| c.is_ascii_alphabetic()) => Some(l.to_ascii_uppercase()),
        Some(_) => return Err(ApiError::bad_request("letter must be one of A–Z or #")),
    };
    let rows = browse::artists(
        &state.db,
        cursor.as_ref().map(|(k, i)| (k.as_str(), i.as_str())),
        limit + 1,
        q.who.unwrap_or_default() == ArtistsWho::Own,
        letter.as_deref(),
    )
    .await?;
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
                credited_album_count: a.credited_album_count,
                image_id: a.cover_image_id,
                from_tags: a.from_tags,
            })
            .collect(),
        next_cursor,
    }))
}

#[utoipa::path(get, path = "/api/v1/library/artists/{id}", tag = "library", params(("id" = String, Path)),
    responses((status = 200, body = ArtistDetail), (status = 404, body = crate::error::Problem)))]
pub async fn artist(
    State(state): State<AppState>,
    auth: Auth,
    headers: HeaderMap,
    Path(id): Path<String>,
) -> ApiResult<Response> {
    let a = browse::artist(&state.db, &id).await?.ok_or_else(|| ApiError::not_found("artist"))?;
    pages::prioritise(&state, "artist", &id).await;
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
    let ov = Overrides::load(&state, "artist", std::slice::from_ref(&a.id), &auth.user_id).await?;
    let (mut name, mut sort_name) = (a.name, a.sort_name);
    ov.apply(&a.id, "name", &mut name);
    ov.apply(&a.id, "sort_name", &mut sort_name);
    let (mut disambiguation, mut country, mut begin_date, mut end_date) =
        (a.disambiguation, a.country, a.begin_date, a.end_date);
    for (field, value) in [
        ("disambiguation", &mut disambiguation),
        ("country", &mut country),
        ("begin_date", &mut begin_date),
        ("end_date", &mut end_date),
    ] {
        ov.apply_opt(&a.id, field, value);
    }
    let detail = ArtistDetail {
        about: pages::artist_about(&state, &a.id).await?,
        overrides: ov.into_list(),
        id: a.id,
        name,
        sort_name,
        disambiguation,
        kind: a.r#type,
        country,
        begin_date,
        end_date,
        mbid: a.mbid,
        album_count: a.album_count,
        track_count: a.track_count,
        albums,
        appears_on,
    };
    Ok(json_etag(&headers, &detail))
}

/// "Play all" on an artist page: every track with a file on the artist's own albums (main
/// credit), oldest album first, then by disc and position. Each album plays its preferred
/// edition (ED-003), and a recording on several albums plays once, on the first.
#[utoipa::path(get, path = "/api/v1/library/artists/{id}/tracks", tag = "library", params(("id" = String, Path)),
    responses((status = 200, body = Vec<PlayableTrack>), (status = 404, body = crate::error::Problem)))]
pub async fn artist_tracks(
    State(state): State<AppState>,
    a: Auth,
    Path(id): Path<String>,
) -> ApiResult<Json<Vec<PlayableTrack>>> {
    browse::artist(&state.db, &id).await?.ok_or_else(|| ApiError::not_found("artist"))?;
    let mut recordings = HashSet::new();
    let mut rows = Vec::new();
    for album in browse::artist_album_ids(&state.db, &id).await? {
        let editions = browse::editions(&state.db, &album).await?;
        let (choice, global) = auxiox_db::pages::preferred_edition(&state.db, &album, &a.user_id).await?;
        let Some(edition) = preferred_edition(&editions, choice.as_deref(), global.as_deref()) else { continue };
        for (recording, track) in browse::release_playable_tracks(&state.db, &edition).await? {
            if recording.is_none_or(|r| recordings.insert(r)) {
                rows.push(track);
            }
        }
    }
    Ok(Json(pages::playable(&state, rows).await?))
}

/// Every track with a file, sortable and filterable by tempo and key (SCAN-009).
#[utoipa::path(get, path = "/api/v1/library/tracks", tag = "library", params(TrackListQuery),
    responses((status = 200, body = TrackPage)))]
pub async fn tracks(
    State(state): State<AppState>,
    _a: Auth,
    Query(q): Query<TrackListQuery>,
) -> ApiResult<Json<TrackPage>> {
    let limit = clamp_limit(q.limit);
    let cursor = decode_cursor(q.cursor.as_deref())?;
    let sort = match q.sort.unwrap_or_default() {
        TrackSort::Title => browse::TrackSort::Title,
        TrackSort::Bpm => browse::TrackSort::Bpm,
        TrackSort::Key => browse::TrackSort::Key,
    };
    let keys = match q.key.as_deref().map(str::trim).filter(|k| !k.is_empty()) {
        None => vec![],
        Some(k) => {
            let key = auxiox_audio::Key::parse(k).ok_or_else(|| ApiError::bad_request(format!("unknown key {k:?}")))?;
            let mut keys: Vec<i64> = if q.mix.unwrap_or(false) {
                key.compatible().iter().map(|k| i64::from(k.code())).collect()
            } else {
                vec![i64::from(key.code())]
            };
            keys.dedup();
            keys
        }
    };
    let filter = browse::TrackFilter { bpm_min: q.bpm_min, bpm_max: q.bpm_max, keys };
    let rows =
        browse::tracks(&state.db, sort, &filter, cursor.as_ref().map(|(k, i)| (k.as_str(), i.as_str())), limit + 1)
            .await?;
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
                artist_id: t.artist_id,
                release_id: t.release_id,
                release_title: t.release_title,
                album_id: t.release_group_id,
                cover_image_id: t.cover_image_id,
                length_ms: t.length_ms,
                disc: t.disc,
                position: t.position,
                file: FileInfo::from(t.file),
            })
            .collect(),
        next_cursor,
    }))
}
