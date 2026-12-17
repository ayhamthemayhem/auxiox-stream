//! Album, person, label, studio and work pages from the metadata sources (§6.7, §6.8,
//! PER-005), with user edits: overrides (DM-001), hidden credits and the preferred edition
//! (ED-003).

use std::collections::HashMap;

use auxiox_core::time::now_ms;
use auxiox_db::{browse, credits, matching, pages};
use axum::Json;
use axum::extract::{Path, Query, State};
use axum::http::{HeaderMap, StatusCode};
use axum::response::Response;

use crate::auth::{Admin, Auth};
use crate::dto::*;
use crate::error::{ApiError, ApiResult};
use crate::state::AppState;
use crate::util::{json_etag, ts, web_url};

// ---------------------------------------------------------------------------------------
// Conversions shared with the library routes
// ---------------------------------------------------------------------------------------

pub(crate) fn json_list(s: &str) -> Vec<String> {
    serde_json::from_str(s).unwrap_or_default()
}

pub(crate) fn role_label(role: &str) -> String {
    auxiox_credits::Role::parse(role).map(|r| r.label().to_string()).unwrap_or_else(|| role.replace('_', " "))
}

fn category_label(category: &str) -> String {
    auxiox_credits::Category::parse(category).map(|c| c.label().to_string()).unwrap_or_else(|| category.into())
}

/// Descriptions with the preferred languages first.
pub(crate) async fn descriptions(state: &AppState, entity_type: &str, id: &str) -> ApiResult<Vec<Description>> {
    let langs = state.metadata.enricher.options().languages;
    let mut rows = pages::descriptions(&state.db, entity_type, id).await?;
    rows.sort_by_key(|d| langs.iter().position(|l| *l == d.language).unwrap_or(usize::MAX));
    Ok(rows
        .into_iter()
        .map(|d| Description {
            language: d.language,
            text: d.text,
            source: d.source,
            source_url: web_url(d.source_url),
            license: d.license,
            fetched_at: ts(d.fetched_at),
        })
        .collect())
}

pub(crate) async fn links(state: &AppState, entity_type: &str, id: &str) -> ApiResult<Vec<ExternalLink>> {
    Ok(pages::links(&state.db, entity_type, id)
        .await?
        .into_iter()
        .filter_map(|l| Some(ExternalLink { url: web_url(Some(l.url))?, kind: l.kind, source: l.source }))
        .collect())
}

fn weighted(rows: Vec<pages::WeightedName>) -> Vec<WeightedTag> {
    rows.into_iter().map(|g| WeightedTag { name: g.name, source: g.source, weight: g.weight }).collect()
}

async fn listeners(state: &AppState, entity_type: &str, id: &str) -> ApiResult<Vec<ListenerStat>> {
    Ok(pages::listener_stats(&state.db, entity_type, id)
        .await?
        .into_iter()
        .map(|s| ListenerStat {
            source: s.source,
            listeners: s.listeners,
            plays: s.plays,
            fetched_at: ts(s.fetched_at),
        })
        .collect())
}

pub(crate) async fn images(state: &AppState, entity_type: &str, id: &str) -> ApiResult<Vec<ImageInfo>> {
    Ok(pages::images(&state.db, entity_type, id)
        .await?
        .into_iter()
        .map(|i| ImageInfo {
            id: i.id,
            kind: i.kind,
            source: i.source,
            source_url: web_url(i.source_url),
            attribution: i.attribution,
            license: i.license,
            comment: i.comment,
            width: i.width,
            height: i.height,
        })
        .collect())
}

/// Renders artist credits ("A feat. B") by ID, remembering the ones already rendered.
#[derive(Default)]
pub(crate) struct CreditTexts(HashMap<String, (Option<String>, Option<String>)>);

impl CreditTexts {
    pub async fn get(&mut self, state: &AppState, id: Option<&str>) -> ApiResult<Option<String>> {
        Ok(self.with_lead(state, id).await?.0)
    }

    /// The credit's text and its first artist.
    pub async fn with_lead(
        &mut self,
        state: &AppState,
        id: Option<&str>,
    ) -> ApiResult<(Option<String>, Option<String>)> {
        let Some(id) = id else { return Ok((None, None)) };
        if let Some(t) = self.0.get(id) {
            return Ok(t.clone());
        }
        let names = browse::credit_names(&state.db, id).await?;
        let text = (!names.is_empty())
            .then(|| names.iter().map(|n| format!("{}{}", n.credited_as, n.join_phrase)).collect::<String>());
        let lead = names.first().map(|n| n.artist_id.clone());
        self.0.insert(id.to_string(), (text.clone(), lead.clone()));
        Ok((text, lead))
    }
}

// ---------------------------------------------------------------------------------------
// Overrides (DM-001)
// ---------------------------------------------------------------------------------------

/// Fields that may be overridden, per entity type.
pub const OVERRIDABLE: &[(&str, &[&str])] = &[
    ("release", &["title", "disambiguation", "date", "country", "barcode", "packaging", "status"]),
    ("release_group", &["title", "first_release_date", "primary_type"]),
    ("track", &["title", "number"]),
    ("artist", &["name", "sort_name", "disambiguation", "country", "begin_date", "end_date"]),
];

/// The overrides that apply to `user_id`: their own win over the global ones.
pub(crate) struct Overrides(HashMap<(String, String), OverrideInfo>);

impl Overrides {
    pub async fn load(state: &AppState, entity_type: &str, ids: &[String], user_id: &str) -> ApiResult<Self> {
        let mut map: HashMap<(String, String), OverrideInfo> = HashMap::new();
        if ids.is_empty() {
            return Ok(Overrides(map));
        }
        for o in pages::overrides_for(&state.db, entity_type, ids, user_id).await? {
            let scope = if o.user_id.is_some() { "user" } else { "global" };
            let key = (o.entity_id.clone(), o.field.clone());
            if scope == "global" && map.contains_key(&key) {
                continue;
            }
            map.insert(
                key,
                OverrideInfo {
                    entity_type: o.entity_type,
                    entity_id: o.entity_id,
                    field: o.field,
                    value: o.value,
                    scope: scope.into(),
                },
            );
        }
        Ok(Overrides(map))
    }

    pub fn get(&self, id: &str, field: &str) -> Option<&str> {
        self.0.get(&(id.to_string(), field.to_string())).map(|o| o.value.as_str())
    }

    /// Replaces `value` with the override, if there is one.
    pub fn apply(&self, id: &str, field: &str, value: &mut String) {
        if let Some(v) = self.get(id, field) {
            *value = v.to_string();
        }
    }

    pub fn apply_opt(&self, id: &str, field: &str, value: &mut Option<String>) {
        if let Some(v) = self.get(id, field) {
            *value = Some(v.to_string());
        }
    }

    pub fn into_list(self) -> Vec<OverrideInfo> {
        let mut v: Vec<OverrideInfo> = self.0.into_values().collect();
        v.sort_by(|a, b| (&a.entity_type, &a.entity_id, &a.field).cmp(&(&b.entity_type, &b.entity_id, &b.field)));
        v
    }

    pub fn extend(&mut self, other: Overrides) {
        self.0.extend(other.0);
    }
}

fn check_override(entity_type: &str, field: &str) -> ApiResult<()> {
    let ok = OVERRIDABLE.iter().any(|(t, fields)| *t == entity_type && fields.contains(&field));
    if ok { Ok(()) } else { Err(ApiError::bad_request(format!("{entity_type}.{field} cannot be edited"))) }
}

/// Sets a field override (DM-001). Global overrides apply to everyone and need an admin.
#[utoipa::path(put, path = "/api/v1/library/overrides", tag = "library", request_body = OverrideBody,
    responses((status = 204), (status = 400, body = crate::error::Problem), (status = 403, body = crate::error::Problem)))]
pub async fn set_override(
    State(state): State<AppState>,
    a: Auth,
    Json(b): Json<OverrideBody>,
) -> ApiResult<StatusCode> {
    check_override(&b.entity_type, &b.field)?;
    if b.global && !a.is_admin() {
        return Err(ApiError::forbidden("only admins can edit fields for everyone"));
    }
    if b.value.len() > 1000 {
        return Err(ApiError::bad_request("value too long"));
    }
    let user = (!b.global).then_some(a.user_id.as_str());
    pages::set_override(&state.db, &b.entity_type, &b.entity_id, &b.field, b.value.trim(), user, now_ms()).await?;
    Ok(StatusCode::NO_CONTENT)
}

#[utoipa::path(delete, path = "/api/v1/library/overrides", tag = "library", params(OverrideKey),
    responses((status = 204), (status = 404, body = crate::error::Problem)))]
pub async fn delete_override(
    State(state): State<AppState>,
    a: Auth,
    Query(k): Query<OverrideKey>,
) -> ApiResult<StatusCode> {
    if k.global && !a.is_admin() {
        return Err(ApiError::forbidden("only admins can edit fields for everyone"));
    }
    let user = (!k.global).then_some(a.user_id.as_str());
    if pages::delete_override(&state.db, &k.entity_type, &k.entity_id, &k.field, user).await? {
        Ok(StatusCode::NO_CONTENT)
    } else {
        Err(ApiError::not_found("override"))
    }
}

/// Hides or shows a credit (admin).
#[utoipa::path(patch, path = "/api/v1/library/credits/{id}", tag = "library", params(("id" = String, Path)),
    request_body = CreditPatch, responses((status = 204), (status = 404, body = crate::error::Problem)))]
pub async fn patch_credit(
    State(state): State<AppState>,
    _a: Admin,
    Path(id): Path<String>,
    Json(b): Json<CreditPatch>,
) -> ApiResult<StatusCode> {
    if credits::set_hidden(&state.db, &id, b.hidden).await? {
        Ok(StatusCode::NO_CONTENT)
    } else {
        Err(ApiError::not_found("credit"))
    }
}

/// ED-003: the edition "play the album" uses, for this user or (admin) for everyone.
#[utoipa::path(put, path = "/api/v1/library/release-groups/{id}/preferred-edition", tag = "library",
    params(("id" = String, Path)), request_body = PreferredEditionBody, responses((status = 204)))]
pub async fn set_preferred_edition(
    State(state): State<AppState>,
    a: Auth,
    Path(id): Path<String>,
    Json(b): Json<PreferredEditionBody>,
) -> ApiResult<StatusCode> {
    if b.global && !a.is_admin() {
        return Err(ApiError::forbidden("only admins can choose the edition for everyone"));
    }
    if let Some(rid) = &b.release_id {
        let r = browse::release(&state.db, rid).await?.ok_or_else(|| ApiError::not_found("release"))?;
        if r.release_group_id != id {
            return Err(ApiError::bad_request("that release is not an edition of this album"));
        }
    }
    let user = if b.global { "" } else { a.user_id.as_str() };
    pages::set_preferred_edition(&state.db, &id, user, b.release_id.as_deref()).await?;
    Ok(StatusCode::NO_CONTENT)
}

/// "Same person as…" (admin): folds an artist known only from file tags into another, and
/// later scans of its name land there too (auxiox_db::merge).
#[utoipa::path(post, path = "/api/v1/library/artists/{id}/merge", tag = "library", params(("id" = String, Path)),
    request_body = MergeArtistBody,
    responses((status = 204), (status = 400, body = crate::error::Problem), (status = 404, body = crate::error::Problem)))]
pub async fn merge_artist(
    State(state): State<AppState>,
    _a: Admin,
    Path(id): Path<String>,
    Json(b): Json<MergeArtistBody>,
) -> ApiResult<StatusCode> {
    use auxiox_db::merge::{self, Merge};
    match merge::merge_artist(&state.db, &id, &b.into).await? {
        Merge::Done => {}
        Merge::Missing => return Err(ApiError::not_found("artist")),
        Merge::Same => return Err(ApiError::bad_request("that is the same artist")),
        Merge::NotFromTags => {
            return Err(ApiError::bad_request("only an artist known from file tags alone can be folded into another"));
        }
    }
    crate::routes::review::after_decision(&state).await?;
    Ok(StatusCode::NO_CONTENT)
}

// ---------------------------------------------------------------------------------------
// SRC-003: what the user opens is matched and enriched first
// ---------------------------------------------------------------------------------------

pub(crate) async fn prioritise(state: &AppState, entity_type: &str, id: &str) {
    let now = now_ms();
    let db = &state.db;
    let mut waiting = auxiox_db::metadata::prioritise_entity(db, entity_type, id, now).await.unwrap_or(false);
    if entity_type == "release_group" {
        waiting |= matching::prioritise_release_group(db, id, now).await.unwrap_or(0) > 0;
    }
    if waiting && !state.metadata.enricher.md.settings().offline {
        match crate::metadata::queue_worker(db, 0).await {
            Ok(_) => state.control.wake_jobs(),
            Err(e) => tracing::warn!(error = %e, "cannot queue the metadata worker"),
        }
    }
}

// ---------------------------------------------------------------------------------------
// Album page sections
// ---------------------------------------------------------------------------------------

pub(crate) async fn album_about(state: &AppState, rg_id: &str, artist_id: Option<&str>) -> ApiResult<AlbumAbout> {
    let more_by_artist = match artist_id {
        Some(aid) => {
            let ids = pages::more_by_artist(&state.db, aid, rg_id, 12).await?;
            pages::release_group_items(&state.db, &ids).await?.into_iter().map(super::library::card).collect()
        }
        None => vec![],
    };
    Ok(AlbumAbout {
        descriptions: descriptions(state, "release_group", rg_id).await?,
        genres: weighted(pages::genres(&state.db, "release_group", rg_id).await?),
        tags: weighted(pages::tags(&state.db, "release_group", rg_id).await?),
        listeners: listeners(state, "release_group", rg_id).await?,
        links: links(state, "release_group", rg_id).await?,
        more_by_artist,
    })
}

/// Credits of a release, with track numbers as printed. Hidden credits only for admins.
pub(crate) async fn release_credits(
    state: &AppState,
    release_id: &str,
    // Track ID → (place in the tracklist, number shown).
    track_numbers: &HashMap<String, (usize, String)>,
    admin: bool,
) -> ApiResult<Vec<CreditEntry>> {
    let mut out = Vec::new();
    for c in credits::release_credits(&state.db, release_id).await? {
        if c.hidden && !admin {
            continue;
        }
        let mut track_ids: Vec<String> =
            c.track_ids.as_deref().unwrap_or("").split(',').filter(|s| !s.is_empty()).map(String::from).collect();
        // In tracklist order ("tracks 1, 2, 3"), whatever order the credit was stored in.
        track_ids.sort_by_key(|t| track_numbers.get(t).map_or(usize::MAX, |n| n.0));
        let sources: Vec<serde_json::Value> = serde_json::from_str(&c.sources).unwrap_or_default();
        let mut kinds: Vec<String> =
            sources.iter().filter_map(|s| s["source"].as_str().map(String::from)).collect::<Vec<_>>();
        kinds.sort();
        kinds.dedup();
        let name = c.artist_name.clone().or(c.label_name.clone()).or(c.place_name.clone()).unwrap_or_default();
        out.push(CreditEntry {
            category_label: category_label(&c.category),
            role_label: role_label(&c.role),
            track_numbers: track_ids.iter().filter_map(|t| track_numbers.get(t).map(|n| n.1.clone())).collect(),
            credited_as: c.credited_as.filter(|n| *n != name),
            id: c.id,
            category: c.category,
            role: c.role,
            instrument: c.instrument,
            attributes: json_list(&c.attributes),
            note: c.note,
            artist_id: c.artist_id,
            label_id: c.label_id,
            place_id: c.place_id,
            name,
            track_ids,
            unresolved_tracks: c.unresolved_tracks,
            date_begin: c.date_begin,
            date_end: c.date_end,
            sources: kinds,
            hidden: c.hidden,
        });
    }
    Ok(out)
}

pub(crate) async fn discogs_extras(state: &AppState, release_id: &str) -> ApiResult<Option<DiscogsExtras>> {
    let Some(x) = pages::release_extra(&state.db, release_id).await? else { return Ok(None) };
    let Some(v) = x.discogs_extras.as_deref().and_then(|s| serde_json::from_str::<serde_json::Value>(s).ok()) else {
        return Ok(None);
    };
    let str_of = |v: &serde_json::Value| v.as_str().map(String::from).filter(|s| !s.trim().is_empty());
    let list = |v: &serde_json::Value| -> Vec<String> {
        v.as_array().map(|a| a.iter().filter_map(|x| x.as_str().map(String::from)).collect()).unwrap_or_default()
    };
    Ok(Some(DiscogsExtras {
        url: web_url(str_of(&v["url"])),
        formats: v["formats"]
            .as_array()
            .map(|a| {
                a.iter()
                    .map(|f| DiscogsFormat {
                        name: f["name"].as_str().unwrap_or_default().to_string(),
                        qty: str_of(&f["qty"]),
                        descriptions: list(&f["descriptions"]),
                        text: str_of(&f["text"]),
                    })
                    .collect()
            })
            .unwrap_or_default(),
        identifiers: v["identifiers"]
            .as_array()
            .map(|a| {
                a.iter()
                    .map(|i| DiscogsIdentifier {
                        kind: i["type"].as_str().unwrap_or_default().to_string(),
                        value: i["value"].as_str().unwrap_or_default().to_string(),
                        description: str_of(&i["description"]),
                    })
                    .collect()
            })
            .unwrap_or_default(),
        notes: str_of(&v["notes"]),
        styles: list(&v["styles"]),
        fetched_at: x.discogs_fetched_at.map(ts),
    }))
}

pub(crate) async fn local_matches(state: &AppState, release_id: &str) -> ApiResult<Vec<LocalMatch>> {
    Ok(pages::release_matches(&state.db, release_id)
        .await?
        .into_iter()
        .map(|m| LocalMatch {
            local_album_id: m.local_album_id,
            folder: m.folder,
            status: m.match_status,
            source: m.match_source,
            score: m.match_score,
            by_user: m.match_by_user,
        })
        .collect())
}

pub(crate) async fn extra_files(state: &AppState, release_id: &str) -> ApiResult<Vec<ExtraFile>> {
    Ok(pages::extra_files(&state.db, release_id)
        .await?
        .into_iter()
        .map(|f| ExtraFile {
            file_name: std::path::Path::new(&f.path)
                .file_name()
                .map(|n| n.to_string_lossy().into_owned())
                .unwrap_or(f.path.clone()),
            id: f.id,
            duration_ms: f.duration_ms,
            title: f.title,
        })
        .collect())
}

// ---------------------------------------------------------------------------------------
// Person page (§6.8)
// ---------------------------------------------------------------------------------------

fn membership(rows: Vec<pages::MemberRow>) -> Vec<Membership> {
    rows.into_iter()
        .map(|m| Membership {
            artist_id: m.artist_id,
            name: m.name,
            roles: json_list(&m.roles),
            begin_date: m.begin_date,
            end_date: m.end_date,
            ended: m.ended,
            original: m.original,
        })
        .collect()
}

pub(crate) async fn artist_about(state: &AppState, id: &str) -> ApiResult<ArtistAbout> {
    let db = &state.db;
    let more = pages::artist_more(db, id).await?;
    let image = images(state, "artist", id).await?.into_iter().find(|i| i.kind == "photo" || i.kind == "front");
    Ok(ArtistAbout {
        image_id: more.as_ref().and_then(|m| m.image_id.clone()).or(image.as_ref().map(|i| i.id.clone())),
        image,
        area: more.as_ref().and_then(|m| m.area.clone()),
        gender: more.as_ref().and_then(|m| m.gender.clone()),
        ended: more.as_ref().is_some_and(|m| m.ended),
        aliases: pages::aliases(db, id)
            .await?
            .into_iter()
            .map(|a| Alias {
                name: a.name,
                sort_name: a.sort_name,
                locale: a.locale,
                primary: a.is_primary,
                kind: a.kind,
            })
            .collect(),
        members: membership(pages::members(db, id).await?),
        member_of: membership(pages::member_of(db, id).await?),
        descriptions: descriptions(state, "artist", id).await?,
        genres: weighted(pages::genres(db, "artist", id).await?),
        tags: weighted(pages::tags(db, "artist", id).await?),
        listeners: listeners(state, "artist", id).await?,
        links: links(state, "artist", id).await?,
        discography_elsewhere: pages::discography_outside_library(db, id)
            .await?
            .into_iter()
            .map(|d| DiscographyEntry {
                id: d.id,
                title: d.title,
                primary_type: d.primary_type,
                secondary_types: json_list(&d.secondary_types),
                first_release_date: d.first_release_date,
                mbid: d.mbid,
            })
            .collect(),
        credit_count: more.as_ref().map_or(0, |m| m.credit_count),
        roles: pages::credit_summary(db, id)
            .await?
            .into_iter()
            .map(|r| RoleCount {
                role_label: role_label(&r.role),
                role: r.role,
                category: r.category,
                instrument: r.instrument,
                releases: r.releases,
                tracks: r.tracks,
            })
            .collect(),
        collaborators: credits::collaborators(db, id, 12)
            .await?
            .into_iter()
            .map(|c| Collaborator { artist_id: c.artist_id, name: c.name, shared: c.shared })
            .collect(),
        fetched_at: more.and_then(|m| m.fetched_at).map(ts),
    })
}

/// Every release in the library on which the person has a credit (PER-003 Credits tab).
#[utoipa::path(get, path = "/api/v1/library/artists/{id}/credits", tag = "library", params(("id" = String, Path)),
    responses((status = 200, body = Vec<PersonCredit>)))]
pub async fn artist_credits(
    State(state): State<AppState>,
    _a: Auth,
    headers: HeaderMap,
    Path(id): Path<String>,
) -> ApiResult<Response> {
    let mut texts = CreditTexts::default();
    let mut out = Vec::new();
    for c in credits::person_credits(&state.db, &id).await? {
        out.push(PersonCredit {
            role_label: role_label(&c.role),
            artist_credit: texts.get(&state, c.artist_credit_id.as_deref()).await?,
            attributes: json_list(&c.attributes),
            whole_release: c.scope_type == "release",
            credit_id: c.credit_id,
            role: c.role,
            category: c.category,
            instrument: c.instrument,
            credited_as: c.credited_as,
            release_id: c.release_id,
            release_title: c.release_title,
            album_id: c.release_group_id,
            date: c.date,
            year: c.year,
            cover_image_id: c.cover_image_id,
            credited_tracks: c.credited_tracks,
            track_count: c.track_count,
            local_track_count: c.local_track_count,
        });
    }
    Ok(json_etag(&headers, &out))
}

pub(crate) async fn playable(state: &AppState, rows: Vec<credits::CreditedTrack>) -> ApiResult<Vec<PlayableTrack>> {
    let mut texts = CreditTexts::default();
    let mut releases: HashMap<String, Option<auxiox_db::browse::ReleaseRow>> = HashMap::new();
    let mut out = Vec::with_capacity(rows.len());
    for t in rows {
        if !releases.contains_key(&t.release_id) {
            releases.insert(t.release_id.clone(), auxiox_db::browse::release(&state.db, &t.release_id).await?);
        }
        let release = releases.get(&t.release_id).and_then(Option::as_ref);
        let file = match &t.audio_file_id {
            Some(id) => auxiox_db::browse::file_tech(&state.db, id).await?.map(crate::dto::FileInfo::from),
            None => None,
        };
        let (artist_credit, artist_id) = texts.with_lead(state, t.artist_credit_id.as_deref()).await?;
        out.push(PlayableTrack {
            album_id: release.map(|r| r.release_group_id.clone()).unwrap_or_default(),
            release_title: release.map(|r| r.title.clone()).unwrap_or_default(),
            cover_image_id: release.and_then(|r| r.cover_image_id.clone()),
            artist_credit,
            artist_id,
            track_id: t.track_id,
            release_id: t.release_id,
            title: t.title,
            disc: t.medium_position,
            position: t.position,
            length_ms: t.length_ms,
            file_id: t.audio_file_id,
            file,
        });
    }
    Ok(out)
}

/// The tracks behind the person's credits, in release order: "play everything X
/// engineered" (PER-003). Only tracks with a file on disk.
#[utoipa::path(get, path = "/api/v1/library/artists/{id}/credits/tracks", tag = "library",
    params(("id" = String, Path), CreditTracksQuery), responses((status = 200, body = Vec<PlayableTrack>)))]
pub async fn artist_credit_tracks(
    State(state): State<AppState>,
    _a: Auth,
    Path(id): Path<String>,
    Query(q): Query<CreditTracksQuery>,
) -> ApiResult<Json<Vec<PlayableTrack>>> {
    let rows = credits::person_credit_tracks(
        &state.db,
        &id,
        q.role.as_deref().filter(|s| !s.is_empty()),
        q.instrument.as_deref().filter(|s| !s.is_empty()),
        q.year_from,
        q.year_to,
    )
    .await?;
    Ok(Json(playable(&state, rows).await?))
}

/// Works the person wrote, with how many recordings of each are in the library (PER-003 Writing).
#[utoipa::path(get, path = "/api/v1/library/artists/{id}/works", tag = "library", params(("id" = String, Path)),
    responses((status = 200, body = Vec<WrittenWork>)))]
pub async fn artist_works(
    State(state): State<AppState>,
    _a: Auth,
    Path(id): Path<String>,
) -> ApiResult<Json<Vec<WrittenWork>>> {
    Ok(Json(
        credits::person_works(&state.db, &id)
            .await?
            .into_iter()
            .map(|w| WrittenWork {
                work_id: w.work_id,
                title: w.title,
                roles: w.roles.split(',').filter(|s| !s.is_empty()).map(role_label).collect(),
                recordings_in_library: w.recordings_in_library,
            })
            .collect(),
    ))
}

// ---------------------------------------------------------------------------------------
// Labels, studios, works (PER-005)
// ---------------------------------------------------------------------------------------

#[utoipa::path(get, path = "/api/v1/library/labels/{id}", tag = "library", params(("id" = String, Path)),
    responses((status = 200, body = LabelDetail), (status = 404, body = crate::error::Problem)))]
pub async fn label(
    State(state): State<AppState>,
    _a: Auth,
    headers: HeaderMap,
    Path(id): Path<String>,
) -> ApiResult<Response> {
    let l = pages::label(&state.db, &id).await?.ok_or_else(|| ApiError::not_found("label"))?;
    let mut texts = CreditTexts::default();
    let mut releases = Vec::new();
    for r in pages::label_releases(&state.db, &id).await? {
        releases.push(EntityRelease {
            artist_credit: texts.get(&state, r.artist_credit_id.as_deref()).await?,
            release_id: r.release_id,
            album_id: r.release_group_id,
            title: r.title,
            date: r.date,
            cover_image_id: r.cover_image_id,
            in_library: r.in_library,
            catalog_number: r.catalog_number,
            roles: vec![],
        });
    }
    let detail = LabelDetail {
        descriptions: descriptions(&state, "label", &id).await?,
        links: links(&state, "label", &id).await?,
        id: l.id,
        name: l.name,
        kind: l.kind,
        country: l.country,
        disambiguation: l.disambiguation,
        label_code: l.label_code,
        mbid: l.mbid,
        discogs_id: l.discogs_id,
        releases,
    };
    Ok(json_etag(&headers, &detail))
}

#[utoipa::path(get, path = "/api/v1/library/places/{id}", tag = "library", params(("id" = String, Path)),
    responses((status = 200, body = PlaceDetail), (status = 404, body = crate::error::Problem)))]
pub async fn place(
    State(state): State<AppState>,
    _a: Auth,
    headers: HeaderMap,
    Path(id): Path<String>,
) -> ApiResult<Response> {
    let p = pages::place(&state.db, &id).await?.ok_or_else(|| ApiError::not_found("studio"))?;
    let mut texts = CreditTexts::default();
    let mut releases = Vec::new();
    for r in credits::place_releases(&state.db, &id).await? {
        releases.push(EntityRelease {
            artist_credit: texts.get(&state, r.artist_credit_id.as_deref()).await?,
            release_id: r.release_id,
            album_id: r.release_group_id,
            title: r.title,
            date: r.date,
            cover_image_id: r.cover_image_id,
            in_library: r.in_library,
            catalog_number: None,
            roles: r.roles.split(',').filter(|s| !s.is_empty()).map(role_label).collect(),
        });
    }
    let detail = PlaceDetail {
        descriptions: descriptions(&state, "place", &id).await?,
        links: links(&state, "place", &id).await?,
        id: p.id,
        name: p.name,
        kind: p.kind,
        address: p.address,
        area: p.area,
        coordinates: p.coordinates,
        disambiguation: p.disambiguation,
        begin_date: p.begin_date,
        end_date: p.end_date,
        mbid: p.mbid,
        releases,
    };
    Ok(json_etag(&headers, &detail))
}

#[utoipa::path(get, path = "/api/v1/library/works/{id}", tag = "library", params(("id" = String, Path)),
    responses((status = 200, body = WorkDetail), (status = 404, body = crate::error::Problem)))]
pub async fn work(
    State(state): State<AppState>,
    _a: Auth,
    headers: HeaderMap,
    Path(id): Path<String>,
) -> ApiResult<Response> {
    let w = pages::work(&state.db, &id).await?.ok_or_else(|| ApiError::not_found("work"))?;
    let writers = pages::work_writers(&state.db, &id)
        .await?
        .into_iter()
        .map(|x| WorkWriter {
            role_label: role_label(&x.role),
            artist_id: x.artist_id,
            name: x.name,
            role: x.role,
            credited_as: x.credited_as,
        })
        .collect();
    let tracks = playable(&state, credits::work_tracks(&state.db, &id).await?).await?;
    let detail = WorkDetail {
        id: w.id,
        title: w.title,
        kind: w.kind,
        iswcs: json_list(&w.iswcs),
        languages: json_list(&w.languages),
        disambiguation: w.disambiguation,
        mbid: w.mbid,
        writers,
        tracks,
    };
    Ok(json_etag(&headers, &detail))
}
