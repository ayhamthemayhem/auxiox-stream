//! Builds the tag-derived library entities for one grouped album (SCAN-004): artist
//! credits, release group, release, labels, media, recordings and tracks. Existing rows
//! are updated in place so IDs stay stable across rescans and moves (ARCH-004).

use std::collections::{BTreeMap, HashMap, HashSet};
use std::path::Path;

use auxiox_core::artist_split::split_credit;
use auxiox_core::normalize::{artist_key, key, split_edition};
use auxiox_core::quality::{FileQuality, group_label};
use auxiox_core::tags::{RawTags, TagView, key as tk, year_of};
use auxiox_db::files::AlbumFile;
use auxiox_db::library::{self as lib, CreditName, VARIOUS_ARTISTS_MBID};
use auxiox_db::{Result, Tx};
use serde_json::json;

use crate::credits::{CreditExtras, TagFile, store_claims, tag_claims};
use crate::grouping::{Group, GroupFile, Unit, disc_of, track_sort_key};

/// Shared state for building albums during one scan.
pub struct BuildContext {
    /// Artist keys that are known to be single artists (for MATCH-004 splitting).
    pub known: HashSet<String>,
    pub never_split: Vec<String>,
    pub now: i64,
}

impl BuildContext {
    fn is_known(&self, name: &str) -> bool {
        self.known.contains(&artist_key(name))
    }
}

/// A file of the group with its parsed tags.
pub struct BuildFile<'a> {
    pub file: &'a AlbumFile,
    pub gf: &'a GroupFile,
}

/// Picks the value most files agree on (ties: first seen).
fn majority<'a, I: Iterator<Item = &'a str>>(values: I) -> Option<&'a str> {
    let mut counts: Vec<(&str, usize)> = Vec::new();
    for v in values {
        match counts.iter_mut().find(|(x, _)| *x == v) {
            Some(c) => c.1 += 1,
            None => counts.push((v, 1)),
        }
    }
    counts.into_iter().max_by_key(|(_, n)| *n).map(|(v, _)| v)
}

/// Resolves an artist credit from tag values.
/// `display`: the credit as written (ARTIST / ALBUMARTIST); `names`: multi-value artists
/// (ARTISTS / ALBUMARTISTS); `mbids`: MusicBrainz artist IDs in order.
pub async fn tag_credit(
    tx: &mut Tx,
    ctx: &BuildContext,
    display: &str,
    names: &[&str],
    mbids: &[&str],
    sort_name: Option<&str>,
) -> Result<String> {
    let display = display.trim();
    let mut parts: Vec<(String, Option<String>, String)> = Vec::new(); // (name, mbid, join)

    if artist_key(display) == "various artists" || mbids == [VARIOUS_ARTISTS_MBID] {
        parts.push(("Various Artists".into(), Some(VARIOUS_ARTISTS_MBID.into()), String::new()));
    } else if names.len() > 1 {
        // Locate each name in the display string to recover the join phrases.
        let mut rest = display;
        let mut ok = true;
        let mut located: Vec<(String, String)> = Vec::new();
        for (i, n) in names.iter().enumerate() {
            match rest.find(n) {
                Some(pos) if (i == 0 && pos == 0) || i > 0 => {
                    if i > 0 {
                        let (join, _) = rest.split_at(pos);
                        located.last_mut().expect("previous name").1 = join.to_string();
                    }
                    rest = &rest[pos + n.len()..];
                    located.push((n.to_string(), String::new()));
                }
                _ => {
                    ok = false;
                    break;
                }
            }
        }
        if !ok || !rest.trim().is_empty() {
            located = names
                .iter()
                .enumerate()
                .map(|(i, n)| {
                    let join = if i + 2 == names.len() {
                        " & "
                    } else if i + 1 < names.len() {
                        ", "
                    } else {
                        ""
                    };
                    (n.to_string(), join.to_string())
                })
                .collect();
        }
        for (i, (n, j)) in located.into_iter().enumerate() {
            let mbid = (mbids.len() == names.len()).then(|| mbids[i].to_string());
            parts.push((n, mbid, j));
        }
    } else if mbids.len() > 1 {
        let split = split_credit(display, |_| true, &ctx.never_split);
        if split.len() == mbids.len() {
            for (p, m) in split.into_iter().zip(mbids) {
                parts.push((p.name, Some((*m).to_string()), p.join_phrase));
            }
        } else {
            parts.push((display.to_string(), Some(mbids[0].to_string()), String::new()));
        }
    } else if mbids.len() == 1 {
        parts.push((display.to_string(), Some(mbids[0].to_string()), String::new()));
    } else {
        for p in split_credit(display, |n| ctx.is_known(n), &ctx.never_split) {
            parts.push((p.name, None, p.join_phrase));
        }
    }

    let single = parts.len() == 1;
    let mut names_out = Vec::with_capacity(parts.len());
    for (name, mbid, join) in parts {
        let sort = if single { sort_name } else { None };
        let artist_id = lib::resolve_artist(tx, &name, sort, mbid.as_deref(), ctx.now).await?;
        names_out.push(CreditName { artist_id, credited_as: name, join_phrase: join });
    }
    lib::resolve_credit(tx, &names_out).await
}

/// Summary of an album's tags, also stored as `local_album.tag_summary`.
struct AlbumTags {
    title: String,
    edition: Option<String>,
    is_unsorted: bool,
    album_artist: String,
    album_artist_names: Vec<String>,
    album_artist_mbids: Vec<String>,
    album_artist_sort: Option<String>,
    date: Option<String>,
    original_date: Option<String>,
    primary_type: Option<String>,
    secondary_types: Vec<String>,
    labels: Vec<String>,
    catalog_numbers: Vec<String>,
    barcode: Option<String>,
    country: Option<String>,
    status: Option<String>,
    mb_album_ids: Vec<String>,
    mb_release_group_id: Option<String>,
    discogs_release_id: Option<i64>,
    genres: Vec<String>,
}

fn album_tags(files: &[BuildFile<'_>], group: &Group, unit: &Unit) -> AlbumTags {
    let views: Vec<TagView<'_>> = files.iter().map(|f| TagView(&f.gf.tags)).collect();
    let first = |k: &str| majority(views.iter().filter_map(|v| v.get(k))).map(str::to_string);
    let all_distinct = |k: &str| {
        let mut out: Vec<String> = Vec::new();
        for v in &views {
            for x in v.all(k) {
                if !out.iter().any(|o| o == x) {
                    out.push(x.to_string());
                }
            }
        }
        out
    };

    let raw_title =
        if group.is_unsorted { "Unsorted".to_string() } else { first(tk::ALBUM).unwrap_or_else(|| "Untitled".into()) };
    let (title, edition) = if group.is_unsorted {
        let folder = files.first().map(|f| f.gf.folder.clone()).unwrap_or_else(|| unit.display_folder());
        // Loose files are titled by their folder; "Unsorted" marks them as the edition.
        let name = Path::new(&folder).file_name().and_then(|n| n.to_str()).unwrap_or("").to_string();
        if name.is_empty() { (raw_title, None) } else { (name, Some(raw_title)) }
    } else {
        split_edition(&raw_title)
    };

    let track_artists: HashSet<String> = views.iter().filter_map(|v| v.get(tk::ARTIST)).map(artist_key).collect();
    let compilation = views.iter().any(TagView::is_compilation) || track_artists.len() > 1;
    let (album_artist, names, mbids, sort) = match first(tk::ALBUM_ARTIST) {
        Some(aa) => {
            let src = views.iter().find(|v| v.get(tk::ALBUM_ARTIST) == Some(aa.as_str()));
            let names = src.map(|v| v.all("ALBUMARTISTS").into_iter().map(String::from).collect()).unwrap_or_default();
            let mbids =
                src.map(|v| v.all(tk::MB_ALBUM_ARTIST_ID).into_iter().map(String::from).collect()).unwrap_or_default();
            let sort = src.and_then(|v| v.get(tk::ALBUM_ARTIST_SORT)).map(String::from);
            (aa, names, mbids, sort)
        }
        None if group.is_unsorted || track_artists.len() > 1 => {
            ("Various Artists".to_string(), vec![], vec![VARIOUS_ARTISTS_MBID.to_string()], None)
        }
        None => {
            let src = views.iter().find(|v| v.get(tk::ARTIST).is_some());
            let display = src.and_then(|v| v.get(tk::ARTIST)).unwrap_or("Unknown Artist").to_string();
            let names = src.map(|v| v.all(tk::ARTISTS).into_iter().map(String::from).collect()).unwrap_or_default();
            let mbids =
                src.map(|v| v.all(tk::MB_ARTIST_ID).into_iter().map(String::from).collect()).unwrap_or_default();
            let sort = src.and_then(|v| v.get(tk::ARTIST_SORT)).map(String::from);
            (display, names, mbids, sort)
        }
    };

    // Picard writes RELEASETYPE as "album" + secondary types, possibly in one value ("album; live").
    let mut types: Vec<String> = all_distinct(tk::RELEASE_TYPE)
        .iter()
        .flat_map(|t| t.split([';', '/', ',']).map(|s| s.trim().to_lowercase()).collect::<Vec<_>>())
        .filter(|t| !t.is_empty())
        .collect();
    types.dedup();
    let primary_kinds = ["album", "single", "ep", "broadcast", "other"];
    let primary = types.iter().find(|t| primary_kinds.contains(&t.as_str())).cloned().or(Some("album".into()));
    let mut secondary: Vec<String> = types.into_iter().filter(|t| !primary_kinds.contains(&t.as_str())).collect();
    if compilation && !secondary.iter().any(|t| t == "compilation") && !group.is_unsorted {
        secondary.push("compilation".into());
    }

    let mut genres: Vec<String> = Vec::new();
    for g in all_distinct(tk::GENRE) {
        for part in g.split([';', '/']).map(str::trim).filter(|s| !s.is_empty()) {
            if !genres.iter().any(|x| key(x) == key(part)) {
                genres.push(part.to_string());
            }
        }
    }

    let dates: Vec<String> = all_distinct(tk::DATE);
    let date = dates.iter().min().cloned();
    let mb_rg = all_distinct(tk::MB_RELEASE_GROUP_ID);
    AlbumTags {
        title,
        edition,
        is_unsorted: group.is_unsorted,
        album_artist,
        album_artist_names: names,
        album_artist_mbids: mbids,
        album_artist_sort: sort,
        original_date: all_distinct(tk::ORIGINAL_DATE).into_iter().min().or_else(|| date.clone()),
        date,
        primary_type: primary,
        secondary_types: secondary,
        labels: all_distinct(tk::LABEL),
        catalog_numbers: all_distinct(tk::CATALOG_NUMBER),
        barcode: first(tk::BARCODE),
        country: first(tk::RELEASE_COUNTRY),
        status: first(tk::RELEASE_STATUS).map(|s| s.to_lowercase()),
        mb_album_ids: all_distinct(tk::MB_ALBUM_ID),
        mb_release_group_id: (mb_rg.len() == 1).then(|| mb_rg[0].clone()),
        discogs_release_id: first(tk::DISCOGS_RELEASE_ID).and_then(|s| s.trim().parse().ok()),
        genres,
    }
}

/// Builds (or rebuilds) one album. Returns the local album ID.
pub async fn build(
    tx: &mut Tx,
    ctx: &BuildContext,
    unit: &Unit,
    group: &Group,
    files: &[BuildFile<'_>],
    existing_local_album: Option<&str>,
    cover: Option<&Path>,
) -> Result<String> {
    let now = ctx.now;
    let t = album_tags(files, group, unit);
    let folder = unit.display_folder();

    // Local album.
    let disc_count = files.iter().map(|f| disc_of(f.gf)).collect::<HashSet<_>>().len() as i64;
    let summary = json!({
        "album": t.title, "edition": t.edition, "album_artist": t.album_artist,
        "mb_album_ids": t.mb_album_ids, "mb_release_group_id": t.mb_release_group_id,
        "discogs_release_id": t.discogs_release_id, "barcode": t.barcode,
        "catalog_numbers": t.catalog_numbers, "date": t.date,
    })
    .to_string();
    let la_data = lib::LocalAlbumData {
        folder: &folder,
        group_key: &group.key,
        title: Some(&t.title),
        artist_name: Some(&t.album_artist),
        year: t.date.as_deref().and_then(year_of).map(i64::from),
        file_count: files.len() as i64,
        disc_count,
        is_unsorted: t.is_unsorted,
        tag_summary: &summary,
    };
    let la_id = match existing_local_album {
        Some(id) => {
            lib::update_local_album(tx, id, &la_data, now).await?;
            id.to_string()
        }
        None => lib::insert_local_album(tx, &la_data, now).await?,
    };
    for f in files {
        if f.file.local_album_id.as_deref() != Some(la_id.as_str()) {
            auxiox_db::files::set_album(tx, &f.file.id, Some(&la_id)).await?;
        }
    }

    // A matched album keeps the structure MusicBrainz gave it (CR-008); the matcher
    // re-aligns its files, which `update_local_album` has asked for.
    if let Some(release_id) = lib::matched_release_of_local_album(tx, &la_id).await? {
        let cover_id = set_cover(tx, &release_id, files, cover, now).await?;
        let cover_id = match cover_id {
            Some(id) => Some(id),
            None => auxiox_db::metadata::best_front_cover(tx, &release_id).await?,
        };
        lib::refresh_release_summary(tx, &release_id, quality_of(files).as_deref(), cover_id.as_deref()).await?;
        if let Some(rg) = lib::release_group_of(tx, &release_id).await? {
            lib::refresh_release_group_summary(tx, &rg).await?;
        }
        return Ok(la_id);
    }

    // Album artist credit and release group.
    let aa_names: Vec<&str> = t.album_artist_names.iter().map(String::as_str).collect();
    let aa_mbids: Vec<&str> = t.album_artist_mbids.iter().map(String::as_str).collect();
    let album_credit =
        tag_credit(tx, ctx, &t.album_artist, &aa_names, &aa_mbids, t.album_artist_sort.as_deref()).await?;
    let group_key = match (&t.mb_release_group_id, t.is_unsorted) {
        (Some(mbid), _) => format!("mb:{mbid}"),
        (None, true) => format!("unsorted:{folder}"),
        (None, false) => format!("tags:{}|{}", artist_key(&t.album_artist), key(&t.title)),
    };
    let secondary = serde_json::to_string(&t.secondary_types).unwrap_or_else(|_| "[]".into());
    let rg_id = lib::upsert_release_group(
        tx,
        &lib::ReleaseGroupData {
            group_key: &group_key,
            title: &t.title,
            primary_type: t.primary_type.as_deref(),
            secondary_types: &secondary,
            first_release_date: t.original_date.as_deref(),
            artist_credit_id: &album_credit,
            mbid: t.mb_release_group_id.as_deref(),
        },
        now,
    )
    .await?;

    // Release (edition).
    let format = files.iter().find_map(|f| TagView(&f.gf.tags).get(tk::MEDIA).map(String::from));
    let release_data = lib::ReleaseData {
        release_group_id: &rg_id,
        title: &t.title,
        disambiguation: t.edition.as_deref(),
        status: t.status.as_deref(),
        date: t.date.as_deref(),
        country: t.country.as_deref(),
        barcode: t.barcode.as_deref(),
        artist_credit_id: &album_credit,
        mbid: (t.mb_album_ids.len() == 1).then(|| t.mb_album_ids[0].as_str()),
        discogs_release_id: t.discogs_release_id,
        format: format.as_deref(),
    };
    let (release_id, previous_rg) = match lib::release_of_local_album(tx, &la_id).await? {
        Some(id) => {
            let prev = lib::release_group_of(tx, &id).await?;
            lib::update_release(tx, &id, &release_data, now).await?;
            (id, prev.filter(|p| *p != rg_id))
        }
        None => {
            let id = lib::insert_release(tx, &release_data, now).await?;
            lib::set_local_album_release(tx, &la_id, &id).await?;
            (id, None)
        }
    };

    // Labels and catalogue numbers, paired by position.
    let n = t.labels.len().max(t.catalog_numbers.len());
    let mut labels = Vec::with_capacity(n);
    for i in 0..n {
        let label_id = match t.labels.get(i) {
            Some(name) => Some(lib::resolve_label(tx, name, now).await?),
            None => None,
        };
        labels.push((label_id, t.catalog_numbers.get(i).cloned()));
    }
    lib::set_release_labels(tx, &release_id, &labels).await?;

    // Media and tracks.
    let mut by_disc: BTreeMap<u32, Vec<&BuildFile<'_>>> = BTreeMap::new();
    for f in files {
        by_disc.entry(disc_of(f.gf)).or_default().push(f);
    }
    let mut medium_ids = Vec::new();
    let mut track_order: Vec<(String, Vec<&BuildFile<'_>>)> = Vec::new();
    let mut credit_cache: HashMap<(String, Vec<String>, Vec<String>), String> = HashMap::new();
    for (disc, disc_files) in &by_disc {
        let mut disc_files = disc_files.clone();
        disc_files.sort_by_cached_key(|f| track_sort_key(f.gf));
        let first = TagView(&disc_files[0].gf.tags);
        // Distinct positions: files with the same number and title are copies of one track.
        let mut positions: Vec<(String, Vec<&BuildFile<'_>>)> = Vec::new();
        for f in &disc_files {
            let v = TagView(&f.gf.tags);
            let title = v.get(tk::TITLE).map(key).unwrap_or_else(|| f.gf.path.clone());
            let pos_key = format!("{}|{}", v.track_number_text().unwrap_or(""), title);
            match positions.iter_mut().find(|(k, _)| *k == pos_key && !pos_key.starts_with('|')) {
                Some((_, list)) => list.push(f),
                None => positions.push((pos_key, vec![*f])),
            }
        }
        let medium_id = lib::upsert_medium(
            tx,
            &release_id,
            i64::from(*disc),
            first.get(tk::MEDIA),
            first.get(tk::DISC_SUBTITLE),
            positions.len() as i64,
        )
        .await?;
        medium_ids.push(medium_id.clone());

        let mut claimed: HashSet<String> = HashSet::new();
        for (i, (_, copies)) in positions.iter().enumerate() {
            let lead = copies[0];
            let v = TagView(&lead.gf.tags);
            let title = v.get(tk::TITLE).map(String::from).unwrap_or_else(|| file_stem(&lead.gf.path));
            let number = v.track_number_text().map(String::from).unwrap_or_else(|| (i + 1).to_string());
            let display = v.get(tk::ARTIST).unwrap_or(&t.album_artist).to_string();
            let names: Vec<String> = v.all(tk::ARTISTS).into_iter().map(String::from).collect();
            let mbids: Vec<String> = v.all(tk::MB_ARTIST_ID).into_iter().map(String::from).collect();
            let cache_key = (display.clone(), names.clone(), mbids.clone());
            let credit = match credit_cache.get(&cache_key) {
                Some(c) => c.clone(),
                None => {
                    let n: Vec<&str> = names.iter().map(String::as_str).collect();
                    let m: Vec<&str> = mbids.iter().map(String::as_str).collect();
                    let c = if v.get(tk::ARTIST).is_none() {
                        album_credit.clone()
                    } else {
                        tag_credit(tx, ctx, &display, &n, &m, v.get(tk::ARTIST_SORT)).await?
                    };
                    credit_cache.insert(cache_key, c.clone());
                    c
                }
            };
            let isrcs = serde_json::to_string(&v.all(tk::ISRC)).unwrap_or_else(|_| "[]".into());

            // Reuse the track this file already plays, if it belongs to this release.
            let mut existing: Option<(String, Option<String>)> = None;
            for c in copies {
                if let Some((track_id, rel, rec)) = lib::track_of_file(tx, &c.file.id).await?
                    && rel == release_id
                    && !claimed.contains(&track_id)
                {
                    existing = Some((track_id, rec));
                    break;
                }
            }
            let recording_id = lib::upsert_recording(
                tx,
                existing.as_ref().and_then(|e| e.1.as_deref()),
                &lib::RecordingData {
                    title: &title,
                    artist_credit_id: &credit,
                    length_ms: lead.file.duration_ms,
                    isrcs: &isrcs,
                    mbid: v.get(tk::MB_RECORDING_ID),
                },
                now,
            )
            .await?;
            let track = lib::TrackData {
                medium_id: &medium_id,
                position: i as i64 + 1,
                number: &number,
                title: &title,
                artist_credit_id: &credit,
                length_ms: lead.file.duration_ms,
                recording_id: &recording_id,
                mbid: v.get(tk::MB_TRACK_ID),
            };
            let track_id = match existing {
                Some((id, _)) => {
                    lib::update_track(tx, &id, &track, now).await?;
                    id
                }
                None => lib::insert_track(tx, &track, now).await?,
            };
            claimed.insert(track_id.clone());
            for c in copies {
                lib::link_file(tx, &c.file.id, &track_id, "tags").await?;
            }
            track_order.push((track_id, copies.clone()));
        }
    }
    lib::delete_other_media(tx, &release_id, &medium_ids).await?;
    lib::delete_unlinked_tracks(tx, &release_id).await?;

    // Genres, credits from tags (CR-009), cover, summaries.
    lib::set_genres(tx, "release_group", &rg_id, "tags", &t.genres).await?;
    let mut tag_files = Vec::new();
    for (i, (_, copies)) in track_order.iter().enumerate() {
        for c in copies {
            tag_files.push(TagFile { track_index: i, file_id: &c.file.id, tags: &c.gf.tags });
        }
    }
    let claims = tag_claims(tx, &tag_files, now).await?;
    let track_ids: Vec<String> = track_order.iter().map(|(id, _)| id.clone()).collect();
    store_claims(tx, &release_id, claims, &track_ids, &CreditExtras::default()).await?;

    let image_id = set_cover(tx, &release_id, files, cover, now).await?;
    let quality = quality_of(files);
    lib::refresh_release_summary(tx, &release_id, quality.as_deref(), image_id.as_deref()).await?;
    lib::refresh_release_group_summary(tx, &rg_id).await?;
    if let Some(prev) = previous_rg {
        lib::refresh_release_group_summary(tx, &prev).await?;
    }
    Ok(la_id)
}

/// Sets the release's local front cover (folder image or embedded picture).
async fn set_cover(
    tx: &mut Tx,
    release_id: &str,
    files: &[BuildFile<'_>],
    cover: Option<&Path>,
    now: i64,
) -> Result<Option<String>> {
    let cover_ref;
    let image = match (cover, files.iter().find(|f| f.file.picture_hash.is_some())) {
        (Some(path), _) => {
            cover_ref = path.to_string_lossy().into_owned();
            let md = std::fs::metadata(path).ok();
            let hash = md.map(|m| {
                let mtime = m.modified().ok().and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok());
                format!("{}-{}", m.len(), mtime.map_or(0, |d| d.as_secs()))
            });
            Some((cover_ref.clone(), hash, None, "folder"))
        }
        (None, Some(f)) => {
            Some((f.file.id.clone(), f.file.picture_hash.clone(), f.file.picture_mime.clone(), "embedded"))
        }
        (None, None) => None,
    };
    let image_data = image.as_ref().map(|(r, h, m, s)| lib::ImageData {
        entity_type: "release",
        entity_id: release_id,
        kind: "front",
        source: s,
        source_ref: r,
        hash: h.as_deref(),
        mime: m.as_deref(),
    });
    lib::set_local_image(tx, image_data.as_ref(), "release", release_id, "front", now).await
}

fn quality_of(files: &[BuildFile<'_>]) -> Option<String> {
    let qualities: Vec<FileQuality> = files
        .iter()
        .map(|f| FileQuality {
            lossless: f.file.is_lossless,
            dsd_rate: f.file.dsd_rate.filter(|_| f.file.is_dsd).map(|r| r as u32),
            sample_rate: f.file.sample_rate.map(|r| r as u32),
            bit_depth: f.file.bit_depth.map(|b| b as u32),
        })
        .collect();
    group_label(&qualities)
}

fn file_stem(path: &str) -> String {
    Path::new(path).file_stem().and_then(|s| s.to_str()).unwrap_or(path).to_string()
}

/// Parses `raw_tags` JSON (as stored by the scanner).
pub fn parse_tags(raw: &str) -> RawTags {
    serde_json::from_str(raw).unwrap_or_default()
}
