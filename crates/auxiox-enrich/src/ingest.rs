//! Accepting a MusicBrainz release for a local album: everything is fetched first, then
//! written in one transaction. Tag entities become the MusicBrainz ones in place, so IDs
//! (and the overrides, ratings and history that point at them) are kept (ARCH-004, DM-001).

use std::collections::{BTreeMap, HashMap};

use auxiox_core::quality::{FileQuality, group_label};
use auxiox_credits::{CreditClaim, Role};
use auxiox_db::credits::note_unmapped_role;
use auxiox_db::library::{self as lib, CreditName, TrackData};
use auxiox_db::matching::{self, MatchOutcome};
use auxiox_db::metadata::{self as m, MbArtist, MbLabel, MbPlace, MbRecording, MbRelease, MbReleaseGroup, MbWork};
use auxiox_db::{Db, Tx};
use auxiox_match::Alignment;
use auxiox_metadata::coverart::{self, CaaImage};
use auxiox_metadata::discogs::DiscogsRelease;
use auxiox_metadata::musicbrainz::{self as mb, ArtistCreditName, ArtistRef, Relation, Release};
use auxiox_metadata::{FetchError, Metadata};
use auxiox_scanner::credits::{CreditExtras, TagFile, store_claims, tag_claims};
use tracing::warn;

use crate::candidate::release_tracks;
use crate::discogs;
use crate::local::Local;
use crate::mbclaims::{self, TargetIds, VARIOUS_ARTISTS_MBID};
use crate::{Error, Result};

pub fn mb_artist(a: &ArtistRef) -> MbArtist {
    MbArtist {
        mbid: a.id.clone(),
        name: a.name.clone(),
        sort_name: Some(a.sort_name.clone()).filter(|s| !s.is_empty()),
        disambiguation: Some(a.disambiguation.clone()).filter(|s| !s.is_empty()),
        kind: a.r#type.clone(),
        country: a.country.clone(),
        ..Default::default()
    }
}

/// What step 7 found on Discogs.
#[derive(Debug, Clone)]
pub enum DiscogsState {
    Paired {
        release: Box<DiscogsRelease>,
        found_by: &'static str,
        linked: HashMap<u64, ArtistRef>,
    },
    /// Looked, nothing above the threshold.
    NotFound,
    /// Discogs is off, has no token or failed: try again later.
    Skipped,
}

/// Everything fetched for one release, before any write.
#[derive(Debug, Clone)]
pub struct Fetched {
    pub release: Release,
    pub discogs: DiscogsState,
    pub images: Option<Vec<CaaImage>>,
}

/// Fetches a release with its Discogs pairing and Cover Art Archive images.
/// Only the MusicBrainz lookup is required; the others degrade.
pub async fn fetch(md: &Metadata, db: &Db, mbid: &str, tagged_discogs: Option<u64>) -> Result<Fetched> {
    let release = mb::release(md, mbid).await?;
    fetch_extras(md, db, release, tagged_discogs).await
}

pub async fn fetch_extras(md: &Metadata, db: &Db, release: Release, tagged_discogs: Option<u64>) -> Result<Fetched> {
    let discogs = match discogs::pair(md, &release, tagged_discogs).await {
        Ok(Some((d, found_by))) => match discogs::linked_artists(md, db, &d).await {
            Ok(linked) => DiscogsState::Paired { release: Box::new(d), found_by, linked },
            Err(e) => {
                warn!(error = %e, "Discogs artist links unavailable");
                DiscogsState::Skipped
            }
        },
        Ok(None) => DiscogsState::NotFound,
        Err(e) => {
            if !matches!(&e, Error::Fetch(FetchError::Disabled(_) | FetchError::Unavailable(_))) {
                warn!(error = %e, release = %release.id, "Discogs pairing failed");
            }
            DiscogsState::Skipped
        }
    };
    let has_art = release.cover_art_archive.as_ref().is_none_or(|c| c.artwork || c.count > 0);
    let images = if has_art {
        match coverart::release_images(md, &release.id).await {
            Ok(v) => Some(v),
            Err(e) => {
                warn!(error = %e, release = %release.id, "Cover Art Archive unavailable");
                None
            }
        }
    } else {
        Some(Vec::new())
    };
    Ok(Fetched { release, discogs, images })
}

/// How the files were linked.
#[derive(Debug, Clone)]
pub struct Accept {
    /// "tag_mbid", "matcher" or "user" (REV-006).
    pub link_source: &'static str,
    /// How the release was found, stored as the album's `match_source`: "tag_mbid",
    /// "discogs_id", "search", "fingerprint" or "user".
    pub found_by: String,
    pub score: f64,
    /// `auxiox_match::Score` as JSON, or a short note.
    pub summary: String,
    pub by_user: bool,
    /// Local file index → release track index (release order over all media).
    pub alignment: Alignment,
}

fn medium_format(r: &Release) -> Option<String> {
    let mut parts: Vec<(String, usize)> = Vec::new();
    for md in &r.media {
        let f = md.format.clone().unwrap_or_else(|| "Unknown".into());
        match parts.last_mut() {
            Some((last, n)) if *last == f => *n += 1,
            _ => parts.push((f, 1)),
        }
    }
    if parts.is_empty() {
        return None;
    }
    Some(parts.into_iter().map(|(f, n)| if n > 1 { format!("{n}×{f}") } else { f }).collect::<Vec<_>>().join(" + "))
}

fn link_kind(rel: &Relation, url: &str) -> String {
    let host = url.split("//").nth(1).unwrap_or(url).split('/').next().unwrap_or("").to_lowercase();
    let known = [
        ("discogs.com", "discogs"),
        ("wikidata.org", "wikidata"),
        ("wikipedia.org", "wikipedia"),
        ("bandcamp.com", "bandcamp"),
        ("allmusic.com", "allmusic"),
        ("last.fm", "lastfm"),
        ("soundcloud.com", "soundcloud"),
        ("youtube.com", "youtube"),
    ];
    if let Some((_, k)) = known.iter().find(|(h, _)| host.ends_with(h)) {
        return (*k).to_string();
    }
    match rel.r#type.as_str() {
        "official homepage" => "official".into(),
        t => t.replace(' ', "_"),
    }
}

/// URL relationships as (kind, url), deduplicated.
pub fn url_links(rels: &[Relation]) -> Vec<(String, String)> {
    let mut out: Vec<(String, String)> = Vec::new();
    for rel in rels.iter().filter(|r| r.target_type == "url") {
        let Some(url) = rel.url_resource() else { continue };
        let link = (link_kind(rel, url), url.to_string());
        if !out.contains(&link) {
            out.push(link);
        }
    }
    out
}

fn image_kind(img: &CaaImage) -> String {
    if img.front {
        return "front".into();
    }
    if img.back {
        return "back".into();
    }
    img.types.first().map(|t| t.to_lowercase()).unwrap_or_else(|| "other".into())
}

pub fn caa_images(images: &[CaaImage]) -> Vec<m::RemoteImage> {
    images
        .iter()
        .filter(|i| i.approved && !i.image.is_empty())
        .map(|i| m::RemoteImage {
            kind: image_kind(i),
            source: "coverartarchive".into(),
            source_ref: i.image.clone(),
            source_url: i.thumbnails.s1200.clone().or_else(|| i.thumbnails.s500.clone()).or(Some(i.image.clone())),
            attribution: Some("Cover Art Archive".into()),
            license: None,
            comment: Some(i.comment.clone()).filter(|c| !c.is_empty()),
            width: None,
            height: None,
        })
        .collect()
}

/// Resolves artist credits to `artist_credit` rows, caching by content.
struct Credits {
    artists: HashMap<String, String>,
    credits: HashMap<Vec<(String, String, String)>, String>,
}

impl Credits {
    async fn resolve(&mut self, tx: &mut Tx, names: &[ArtistCreditName]) -> Result<Option<String>> {
        if names.is_empty() {
            return Ok(None);
        }
        let mut out = Vec::with_capacity(names.len());
        for n in names {
            let Some(id) = self.artists.get(&n.artist.id) else { return Ok(None) };
            out.push((id.clone(), n.name.clone(), n.joinphrase.clone()));
        }
        if let Some(id) = self.credits.get(&out) {
            return Ok(Some(id.clone()));
        }
        let cn: Vec<CreditName> = out
            .iter()
            .map(|(a, c, j)| CreditName { artist_id: a.clone(), credited_as: c.clone(), join_phrase: j.clone() })
            .collect();
        let id = lib::resolve_credit(tx, &cn).await?;
        self.credits.insert(out, id.clone());
        Ok(Some(id))
    }
}

/// Writes the release, links the files and stores credits. Returns the release ID.
pub async fn ingest(db: &Db, local: &Local, f: &Fetched, a: &Accept, now: i64) -> Result<String> {
    let r = &f.release;
    let mut tx = db.begin().await?;
    let la = &local.album;

    // The local album's current release: a tag release can become this one.
    let current = match &la.release_id {
        Some(id) => m::release_ref(&mut tx, id).await?,
        None => None,
    };
    let current_tag = current.as_ref().filter(|c| c.source == "tags").cloned();
    let current_shared = match &current_tag {
        Some(c) => m::local_albums_of_release(&mut tx, &c.id).await?.iter().any(|id| id != &la.id),
        None => false,
    };
    let mut convert: Option<String> = current_tag.as_ref().filter(|_| !current_shared).map(|c| c.id.clone());
    if let Some(existing) = m::release_by_mbid(&mut tx, &r.id).await? {
        let used = m::local_albums_of_release(&mut tx, &existing.id).await?.iter().any(|id| id != &la.id);
        if Some(&existing.id) != convert.as_ref() {
            if !used && m::media_count(&mut tx, &existing.id).await? == 0 && convert.is_some() {
                // An edition known only from a browse: the tag release takes its place.
                m::delete_release(&mut tx, &existing.id).await?;
            } else {
                convert = None;
            }
        }
    }

    // Artists: credited ones may absorb a tag artist of the same name (MATCH-005).
    let targets = mbclaims::targets(r);
    let mut credited: std::collections::HashSet<&str> = r.artist_credit.iter().map(|n| n.artist.id.as_str()).collect();
    for (_, _, t) in release_tracks(r) {
        credited.extend(t.artist_credit.iter().map(|n| n.artist.id.as_str()));
        if let Some(rec) = &t.recording {
            credited.extend(rec.artist_credit.iter().map(|n| n.artist.id.as_str()));
        }
    }
    if let Some(rg) = &r.release_group {
        credited.extend(rg.artist_credit.iter().map(|n| n.artist.id.as_str()));
    }
    let mut ids = TargetIds::default();
    for (mbid, a) in &targets.artists {
        let merge = credited.contains(mbid.as_str()) && mbid != VARIOUS_ARTISTS_MBID;
        let id = m::upsert_mb_artist(&mut tx, &mb_artist(a), merge, now).await?;
        ids.artists.insert(mbid.clone(), id);
    }
    for (mbid, l) in &targets.labels {
        let d = MbLabel {
            mbid: mbid.clone(),
            name: l.name.clone(),
            disambiguation: Some(l.disambiguation.clone()).filter(|s| !s.is_empty()),
            kind: l.r#type.clone(),
            country: l.country.clone(),
            label_code: l.label_code.map(i64::from),
        };
        ids.labels.insert(mbid.clone(), m::upsert_mb_label(&mut tx, &d, now).await?);
    }
    for (mbid, p) in &targets.places {
        let d = MbPlace {
            mbid: Some(mbid.clone()),
            discogs_id: None,
            name: p.name.clone(),
            kind: p.r#type.clone(),
            address: Some(p.address.clone()).filter(|s| !s.is_empty()),
            area: p.area.as_ref().map(|a| a.name.clone()),
            coordinates: p.coordinates.as_ref().and_then(|c| Some(format!("{},{}", c.latitude?, c.longitude?))),
            disambiguation: Some(p.disambiguation.clone()).filter(|s| !s.is_empty()),
            begin_date: p.life_span.as_ref().and_then(|l| l.begin.clone()),
            end_date: p.life_span.as_ref().and_then(|l| l.end.clone()),
        };
        ids.places.insert(mbid.clone(), m::upsert_place(&mut tx, &d, "musicbrainz", now).await?);
    }
    let mut credits = Credits { artists: ids.artists.clone(), credits: HashMap::new() };
    let release_credit = credits
        .resolve(&mut tx, &r.artist_credit)
        .await?
        .ok_or_else(|| Error::Invalid(format!("release {} has no artist credit", r.id)))?;

    // Release group.
    let rg = r.release_group.clone().unwrap_or_default();
    if rg.id.is_empty() {
        return Err(Error::Invalid(format!("release {} has no release group", r.id)));
    }
    let old_rg = current.as_ref().map(|c| c.release_group_id.clone());
    let rg_convert = match (&convert, &current_tag) {
        (Some(_), Some(c))
            if m::release_group_source(&mut tx, &c.release_group_id).await?.as_deref() == Some("tags")
                && m::other_releases_in_group(&mut tx, &c.release_group_id, &c.id).await? == 0 =>
        {
            Some(c.release_group_id.clone())
        }
        _ => None,
    };
    let rg_credit = credits.resolve(&mut tx, &rg.artist_credit).await?.unwrap_or_else(|| release_credit.clone());
    let rg_id = m::upsert_mb_release_group(
        &mut tx,
        &MbReleaseGroup {
            mbid: rg.id.clone(),
            title: rg.title.clone(),
            disambiguation: Some(rg.disambiguation.clone()).filter(|s| !s.is_empty()),
            primary_type: rg.primary_type.clone(),
            secondary_types: rg.secondary_types.iter().map(|s| s.to_lowercase()).collect(),
            first_release_date: rg.first_release_date.clone().filter(|s| !s.is_empty()),
            artist_credit_id: rg_credit,
        },
        rg_convert.as_deref(),
        now,
    )
    .await?;

    // Release.
    let release_id = m::upsert_mb_release(
        &mut tx,
        &MbRelease {
            mbid: r.id.clone(),
            release_group_id: rg_id.clone(),
            title: r.title.clone(),
            disambiguation: Some(r.disambiguation.clone()).filter(|s| !s.is_empty()),
            status: r.status.clone(),
            date: r.date.clone().filter(|s| !s.is_empty()),
            country: r.country.clone().filter(|s| !s.is_empty()),
            script: r.text_representation.as_ref().and_then(|t| t.script.clone()),
            language: r.text_representation.as_ref().and_then(|t| t.language.clone()),
            barcode: r.barcode.clone().filter(|s| !s.is_empty()),
            packaging: r.packaging.clone(),
            artist_credit_id: release_credit.clone(),
            mb_quality: r.quality.clone(),
            format: medium_format(r),
        },
        convert.as_deref(),
        now,
    )
    .await?;
    let labels: Vec<(Option<String>, Option<String>)> = r
        .label_info
        .iter()
        .map(|li| {
            (
                li.label.as_ref().and_then(|l| ids.labels.get(&l.id).cloned()),
                li.catalog_number.clone().filter(|c| !c.is_empty() && c != "[none]"),
            )
        })
        .collect();
    lib::set_release_labels(&mut tx, &release_id, &labels).await?;

    // Media and tracks. A track keeps the ID of the tag track its file played.
    let mut file_of_track: HashMap<usize, usize> = HashMap::new();
    for p in &a.alignment.pairs {
        file_of_track.insert(p.candidate, p.local);
    }
    let existing_tracks = m::release_track_ids(&mut tx, &release_id).await?;
    let mut reusable: Vec<&m::ReleaseTrack> = existing_tracks.iter().collect();
    let mut take = |id: Option<&str>, mbid: &str| -> Option<String> {
        let pos = reusable
            .iter()
            .position(|t| Some(t.id.as_str()) == id)
            .or_else(|| reusable.iter().position(|t| t.mbid.as_deref() == Some(mbid)))?;
        Some(reusable.remove(pos).id.clone())
    };
    let mut medium_ids = Vec::new();
    let mut track_ids: Vec<String> = Vec::new();
    let mut recording_ids: HashMap<String, String> = HashMap::new();
    let mut index = 0usize;
    for (mi, medium) in r.media.iter().enumerate() {
        let position = medium.position.unwrap_or(mi as u32 + 1) as i64;
        let title = Some(medium.title.as_str()).filter(|s| !s.is_empty());
        let medium_id = lib::upsert_medium(
            &mut tx,
            &release_id,
            position,
            medium.format.as_deref(),
            title,
            medium.tracks.len() as i64,
        )
        .await?;
        medium_ids.push(medium_id.clone());
        for t in &medium.tracks {
            let file = file_of_track.get(&index).map(|&i| &local.files[i]);
            let rec = t.recording.clone().unwrap_or_default();
            let rec_credit = credits.resolve(&mut tx, &rec.artist_credit).await?;
            let track_credit = credits.resolve(&mut tx, &t.artist_credit).await?;
            let credit = track_credit.clone().or(rec_credit.clone()).unwrap_or_else(|| release_credit.clone());
            let length = t.length.or(rec.length).map(|l| l as i64);
            if rec.id.is_empty() {
                return Err(Error::Invalid(format!("track {} of release {} has no recording", t.id, r.id)));
            }
            let recording_id = {
                let rid = m::upsert_mb_recording(
                    &mut tx,
                    &MbRecording {
                        mbid: rec.id.clone(),
                        title: rec.title.clone(),
                        artist_credit_id: rec_credit.unwrap_or_else(|| credit.clone()),
                        length_ms: rec.length.map(|l| l as i64),
                        isrcs: rec.isrcs.clone(),
                        video: rec.video,
                        disambiguation: Some(rec.disambiguation.clone()).filter(|s| !s.is_empty()),
                        first_release_date: rec.first_release_date.clone().filter(|s| !s.is_empty()),
                    },
                    file.and_then(|f| f.recording_id.as_deref()),
                    now,
                )
                .await?;
                recording_ids.insert(rec.id.clone(), rid.clone());
                rid
            };
            let data = TrackData {
                medium_id: &medium_id,
                position: i64::from(t.position),
                number: &t.number,
                title: &t.title,
                artist_credit_id: &credit,
                length_ms: length.unwrap_or(0),
                recording_id: &recording_id,
                mbid: Some(&t.id),
            };
            let reuse = take(file.and_then(|f| f.track_id.as_deref()), &t.id);
            let track_id = match reuse {
                Some(id) => {
                    lib::update_track(&mut tx, &id, &data, now).await?;
                    id
                }
                None => lib::insert_track(&mut tx, &data, now).await?,
            };
            track_ids.push(track_id);
            index += 1;
        }
    }
    m::delete_tracks_except(&mut tx, &release_id, &track_ids).await?;
    lib::delete_other_media(&mut tx, &release_id, &medium_ids).await?;

    // Files (MATCH-001, MATCH-002). A user's link is never replaced automatically (REV-006).
    for p in &a.alignment.pairs {
        let file = &local.files[p.local];
        if !a.by_user && file.link_source.as_deref() == Some("user") && file.track_id.is_some() {
            continue;
        }
        m::link_file_with(&mut tx, &file.id, &track_ids[p.candidate], a.link_source, a.score).await?;
    }
    for &i in &a.alignment.extra_local {
        m::flag_extra_file(&mut tx, &local.files[i].id).await?;
    }

    // Works and their writers.
    let mut work_ids: HashMap<&str, String> = HashMap::new();
    for (mbid, w) in &targets.works {
        let work_id = m::upsert_work(
            &mut tx,
            &MbWork {
                mbid: mbid.clone(),
                title: w.title.clone(),
                kind: w.r#type.clone(),
                iswcs: w.iswcs.clone(),
                languages: w.languages.clone(),
                disambiguation: Some(w.disambiguation.clone()).filter(|s| !s.is_empty()),
            },
            now,
        )
        .await?;
        let mut wc = Vec::new();
        for (artist_mbid, spec, credited_as) in mbclaims::work_credits(w) {
            let Some(artist_id) = ids.artists.get(&artist_mbid) else { continue };
            wc.push(m::WorkCredit {
                artist_id: artist_id.clone(),
                role: spec.role.as_str().to_string(),
                role_raw: spec.role_raw.clone(),
                credited_as,
                attributes: spec.attributes.iter().map(|a| a.as_str().to_string()).collect(),
            });
        }
        m::replace_work_credits(&mut tx, &work_id, "musicbrainz", &wc).await?;
        work_ids.insert(mbid.as_str(), work_id);
    }
    for (rec_mbid, rid) in &recording_ids {
        let works: Vec<(String, Vec<String>)> = targets
            .recording_works
            .get(rec_mbid)
            .map(|ws| {
                ws.iter().filter_map(|(w, attrs)| Some((work_ids.get(w.as_str())?.clone(), attrs.clone()))).collect()
            })
            .unwrap_or_default();
        m::set_recording_works(&mut tx, rid, &works).await?;
    }

    // Credits: MusicBrainz, Discogs, then tags where neither has the role (CR-007, CR-008).
    let mbc = mbclaims::claims(r, &ids);
    let mut claims: Vec<CreditClaim> = mbc.claims;
    let mut unmapped: Vec<(&str, String, String)> =
        mbc.unmapped.into_iter().map(|(r, e)| ("musicbrainz", r, e)).collect();
    let mut extras = CreditExtras { dates: mbc.dates, unresolved: HashMap::new() };
    let mut discogs_link: Option<(i64, String)> = None;
    if let DiscogsState::Paired { release: d, linked, .. } = &f.discogs {
        let mut co = discogs::CoCredits::default();
        for (mbid, a) in &targets.artists {
            if let Some(id) = ids.artists.get(mbid) {
                co.artists.insert(discogs::CoCredits::key(&a.name), id.clone());
            }
        }
        for (mbid, p) in &targets.places {
            if let Some(id) = ids.places.get(mbid) {
                co.places.insert(discogs::CoCredits::key(&p.name), id.clone());
            }
        }
        for (mbid, l) in &targets.labels {
            if let Some(id) = ids.labels.get(mbid) {
                co.labels.insert(discogs::CoCredits::key(&l.name), id.clone());
            }
        }
        let tmap = discogs::track_map(r, d);
        let dc = discogs::claims(&mut tx, d, &tmap, linked, &co, now).await?;
        claims.extend(dc.claims);
        unmapped.extend(dc.unmapped.into_iter().map(|(r, e)| ("discogs", r, e)));
        extras.unresolved = dc.unresolved;
        let extras_json = discogs::extras(d).to_string();
        m::set_release_discogs(&mut tx, &release_id, Some(d.id as i64), Some(&extras_json), now).await?;
        let styles: Vec<(String, f64)> = d.styles.iter().chain(&d.genres).map(|s| (s.clone(), 1.0)).collect();
        m::set_tags(&mut tx, "release_group", &rg_id, "discogs", &styles).await?;
        discogs_link = Some((d.id as i64, discogs::release_url(d.id)));
    } else if matches!(f.discogs, DiscogsState::NotFound) {
        m::set_release_discogs(&mut tx, &release_id, None, None, now).await?;
    }
    let tag_files: Vec<TagFile<'_>> = a
        .alignment
        .pairs
        .iter()
        .map(|p| TagFile { track_index: p.candidate, file_id: &local.files[p.local].id, tags: &local.tags[p.local] })
        .collect();
    claims.extend(tag_claims(&mut tx, &tag_files, now).await?);
    for (source, raw, example) in &unmapped {
        note_unmapped_role(&mut tx, source, raw, example, now).await?;
    }
    store_claims(&mut tx, &release_id, claims, &track_ids, &extras).await?;

    // Genres, links, images.
    let genres =
        |g: &[mb::Genre]| -> Vec<(String, f64)> { g.iter().map(|g| (g.name.clone(), f64::from(g.count))).collect() };
    m::set_weighted_genres(&mut tx, "release", &release_id, "musicbrainz", &genres(&r.genres)).await?;
    if !rg.genres.is_empty() {
        m::set_weighted_genres(&mut tx, "release_group", &rg_id, "musicbrainz", &genres(&rg.genres)).await?;
    }
    let mut links = vec![("musicbrainz".to_string(), format!("https://musicbrainz.org/release/{}", r.id))];
    links.extend(url_links(&r.relations));
    if let Some((_, url)) = &discogs_link
        && !links.iter().any(|(k, _)| k == "discogs")
    {
        links.push(("discogs".into(), url.clone()));
    }
    m::replace_links(&mut tx, "release", &release_id, "musicbrainz", &links).await?;
    let mut rg_links = vec![("musicbrainz".to_string(), format!("https://musicbrainz.org/release-group/{}", rg.id))];
    rg_links.extend(url_links(&rg.relations));
    m::replace_links(&mut tx, "release_group", &rg_id, "musicbrainz", &rg_links).await?;
    if let Some(images) = &f.images {
        m::replace_remote_images(&mut tx, "release", &release_id, "coverartarchive", &caa_images(images), now).await?;
    }
    m::set_provenance(
        &mut tx,
        "release",
        &release_id,
        &["title", "tracklist", "labels", "date", "country", "barcode", "credits"],
        "musicbrainz",
        Some(&r.id),
        now,
    )
    .await?;
    if let Some((did, _)) = &discogs_link {
        m::set_provenance(
            &mut tx,
            "release",
            &release_id,
            &["credits", "discogs_extras"],
            "discogs",
            Some(&did.to_string()),
            now,
        )
        .await?;
    }

    // The local album now plays this release.
    let summary = a.summary.clone();
    matching::set_outcome(
        &mut tx,
        &la.id,
        &MatchOutcome {
            status: "matched",
            release_id: Some(&release_id),
            source: Some(&a.found_by),
            score: Some(a.score),
            summary: Some(&summary),
            error: None,
            by_user: a.by_user,
        },
        now,
    )
    .await?;
    lib::set_local_album_release(&mut tx, &la.id, &release_id).await?;

    // A replaced tag release that nothing plays any more goes; its cover stays with the album.
    if let Some(old) = current.as_ref().filter(|c| c.id != release_id) {
        if old.source == "tags" && m::local_albums_of_release(&mut tx, &old.id).await?.is_empty() {
            m::move_local_images(&mut tx, &old.id, &release_id).await?;
            m::delete_release(&mut tx, &old.id).await?;
        } else {
            refresh_release(&mut tx, &old.id).await?;
        }
    }
    refresh_release(&mut tx, &release_id).await?;
    lib::refresh_release_group_summary(&mut tx, &rg_id).await?;
    if let Some(old_rg) = old_rg.filter(|g| g != &rg_id)
        && !m::delete_release_group_if_empty(&mut tx, &old_rg).await?
    {
        lib::refresh_release_group_summary(&mut tx, &old_rg).await?;
    }
    tx.commit().await?;
    Ok(release_id)
}

/// Recomputes a release's summary from its files and best cover.
pub async fn refresh_release(tx: &mut Tx, release_id: &str) -> Result<()> {
    let q = m::release_file_qualities(tx, release_id).await?;
    let qualities: Vec<FileQuality> = q
        .iter()
        .map(|f| FileQuality {
            lossless: f.is_lossless,
            dsd_rate: f.dsd_rate.filter(|_| f.is_dsd).map(|r| r as u32),
            sample_rate: f.sample_rate.map(|r| r as u32),
            bit_depth: f.bit_depth.map(|b| b as u32),
        })
        .collect();
    let cover = m::best_front_cover(tx, release_id).await?;
    lib::refresh_release_summary(tx, release_id, group_label(&qualities).as_deref(), cover.as_deref()).await?;
    Ok(())
}

/// Roles counted as "main artist" credits; the rest are liner-note credits.
pub fn is_main_role(role: Role) -> bool {
    matches!(role, Role::PrimaryArtist | Role::FeaturedArtist)
}

/// For tests and tools: the claims a fetched release would produce, by source.
pub fn claim_sources(claims: &[CreditClaim]) -> BTreeMap<&'static str, usize> {
    let mut out = BTreeMap::new();
    for c in claims {
        *out.entry(c.source.kind.as_str()).or_insert(0) += 1;
    }
    out
}
