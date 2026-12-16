//! Review actions (§6.5): accept a candidate (with the user's track assignment), manual
//! search and pasted URLs, "Not on MusicBrainz" with an optional Discogs link, rematch,
//! bulk accept and a forced refresh. Every user decision is stored as `link_source = user`
//! and never overridden by automatic matching (REV-006).

use std::collections::{BTreeSet, HashMap};

use auxiox_db::matching::{self, CandidateRow, MatchOutcome, NewCandidate};
use auxiox_db::metadata as m;
use auxiox_match::{Alignment, LocalTrack, Pair, align, score, title_similarity};
use auxiox_metadata::discogs as dc;
use auxiox_metadata::musicbrainz::{self as mb, ReleaseQuery};
use auxiox_scanner::credits::{CreditExtras, TagFile, store_claims, tag_claims};
use serde::{Deserialize, Serialize};
use tracing::warn;

use crate::candidate::{from_release, release_tracks, summary_of};
use crate::ingest::{self, Accept};
use crate::local::{self, Local};
use crate::pipeline::{self, MUSICBRAINZ_WEB, Outcome};
use crate::{Enricher, Error, Result, discogs};

/// What a pasted URL points at (REV-004).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PastedUrl {
    Release(String),
    ReleaseGroup(String),
    Discogs(u64),
}

fn uuid_after<'a>(s: &'a str, marker: &str) -> Option<&'a str> {
    let rest = s.split_once(marker)?.1;
    let id = rest.get(..36)?;
    is_uuid(id).then_some(id)
}

fn is_uuid(s: &str) -> bool {
    s.len() == 36
        && s.char_indices().all(|(i, c)| if [8, 13, 18, 23].contains(&i) { c == '-' } else { c.is_ascii_hexdigit() })
}

pub fn parse_url(s: &str) -> Option<PastedUrl> {
    let s = s.trim();
    if is_uuid(s) {
        return Some(PastedUrl::Release(s.to_lowercase()));
    }
    if s.contains("musicbrainz.org") {
        if let Some(id) = uuid_after(s, "/release-group/") {
            return Some(PastedUrl::ReleaseGroup(id.to_lowercase()));
        }
        if let Some(id) = uuid_after(s, "/release/") {
            return Some(PastedUrl::Release(id.to_lowercase()));
        }
        return None;
    }
    if s.contains("discogs.com") {
        return discogs::id_from_url(s, "release").map(PastedUrl::Discogs);
    }
    None
}

/// The manual search box (REV-004).
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct ManualQuery {
    pub title: Option<String>,
    pub artist: Option<String>,
    pub barcode: Option<String>,
    pub url: Option<String>,
}

/// Runs a manual search or URL lookup and adds the results as candidates (`found_by =
/// manual`). Returns all candidates of the album.
pub async fn search(e: &Enricher, local_album_id: &str, q: &ManualQuery, now: i64) -> Result<Vec<CandidateRow>> {
    let opts = e.options();
    let local = local::load(&e.db, local_album_id).await?;
    let mut ids: Vec<String> = Vec::new();
    if let Some(url) = q.url.as_deref().filter(|u| !u.trim().is_empty()) {
        match parse_url(url).ok_or_else(|| Error::Invalid("not a MusicBrainz or Discogs release URL".into()))? {
            PastedUrl::Release(id) => ids.push(id),
            PastedUrl::ReleaseGroup(id) => ids.extend(
                mb::browse_releases_of_group(&e.md, &id).await?.into_iter().map(|r| r.id).take(opts.max_lookups),
            ),
            PastedUrl::Discogs(did) => {
                let found = discogs::musicbrainz_releases_for(&e.md, did).await?;
                if found.is_empty() {
                    return Err(Error::NotFound(format!(
                        "no MusicBrainz release links to Discogs release {did}; use \"Not on MusicBrainz\" to link it alone"
                    )));
                }
                ids.extend(found);
            }
        }
    } else {
        let query = ReleaseQuery {
            title: q.title.clone().filter(|s| !s.trim().is_empty()),
            artist: q.artist.clone().filter(|s| !s.trim().is_empty()),
            barcode: q.barcode.clone().filter(|s| !s.trim().is_empty()),
            limit: opts.search_candidates as u32,
            ..Default::default()
        };
        if query.title.is_none() && query.artist.is_none() && query.barcode.is_none() {
            return Err(Error::Invalid("enter a title, artist, barcode or URL".into()));
        }
        ids.extend(mb::search_releases(&e.md, &query).await?.into_iter().map(|h| h.id).take(opts.max_lookups));
    }
    let mut tx = e.db.begin().await?;
    for id in ids {
        let r = mb::release(&e.md, &id).await?;
        let s = score(&local.view, &from_release(&r), &opts.weights);
        let explanation = serde_json::to_string(&s).unwrap_or_default();
        let summary = serde_json::to_string(&summary_of(&r, MUSICBRAINZ_WEB)).unwrap_or_default();
        matching::add_candidate(
            &mut tx,
            local_album_id,
            &NewCandidate {
                source: "musicbrainz",
                source_id: &r.id,
                found_by: "manual",
                score: s.total,
                explanation: &explanation,
                summary: &summary,
            },
            now,
        )
        .await?;
    }
    tx.commit().await?;
    Ok(matching::candidates(&e.db, local_album_id).await?)
}

/// The user's track assignment for one file (REV-003 drag to reassign). `track` is an
/// index into the candidate's tracklist (all media in order); `None` marks the file extra.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Assignment {
    pub file_id: String,
    pub track: Option<usize>,
}

fn alignment_from(local: &Local, cand: &auxiox_match::Candidate, list: &[Assignment]) -> Result<Alignment> {
    let index: HashMap<&str, usize> = local.files.iter().enumerate().map(|(i, f)| (f.id.as_str(), i)).collect();
    let mut pairs = Vec::new();
    let mut used_files = BTreeSet::new();
    let mut used_tracks = BTreeSet::new();
    for a in list {
        let &li = index
            .get(a.file_id.as_str())
            .ok_or_else(|| Error::Invalid(format!("file {} is not on this album", a.file_id)))?;
        if !used_files.insert(li) {
            return Err(Error::Invalid(format!("file {} is assigned twice", a.file_id)));
        }
        let Some(ci) = a.track else { continue };
        let t = cand.tracks.get(ci).ok_or_else(|| Error::Invalid(format!("track {ci} is not on this release")))?;
        if !used_tracks.insert(ci) {
            return Err(Error::Invalid(format!("track {ci} has two files")));
        }
        let lt: &LocalTrack = &local.view.tracks[li];
        pairs.push(Pair {
            local: li,
            candidate: ci,
            duration_diff_ms: lt.duration_ms.zip(t.length_ms).map(|(a, b)| a - b),
            title_similarity: title_similarity(&lt.title, &t.title),
        });
    }
    pairs.sort_by_key(|p| p.candidate);
    let extra_local = (0..local.files.len()).filter(|i| !pairs.iter().any(|p| p.local == *i)).collect();
    let missing = (0..cand.tracks.len()).filter(|i| !used_tracks.contains(i)).collect();
    Ok(Alignment { pairs, extra_local, missing })
}

/// Accepts a candidate (REV-002, REV-003, REV-006).
pub async fn accept(
    e: &Enricher,
    local_album_id: &str,
    candidate_id: &str,
    assignments: Option<&[Assignment]>,
    now: i64,
) -> Result<Outcome> {
    let cand = matching::candidate(&e.db, candidate_id)
        .await?
        .filter(|c| c.local_album_id == local_album_id)
        .ok_or_else(|| Error::NotFound(format!("candidate {candidate_id}")))?;
    if cand.source != "musicbrainz" {
        return Err(Error::Invalid(
            "only MusicBrainz candidates can be accepted; use \"Not on MusicBrainz\" for Discogs".into(),
        ));
    }
    accept_release(e, local_album_id, &cand.source_id, assignments, now).await
}

pub async fn accept_release(
    e: &Enricher,
    local_album_id: &str,
    mbid: &str,
    assignments: Option<&[Assignment]>,
    now: i64,
) -> Result<Outcome> {
    let local = local::load(&e.db, local_album_id).await?;
    let release = mb::release(&e.md, mbid).await?;
    let cand = from_release(&release);
    let s = score(&local.view, &cand, &e.options().weights);
    let alignment = match assignments {
        Some(list) => alignment_from(&local, &cand, list)?,
        None => s.alignment.clone(),
    };
    let accept = Accept {
        link_source: "user",
        found_by: "user".into(),
        score: s.total,
        summary: serde_json::to_string(&s).unwrap_or_default(),
        by_user: true,
        alignment,
    };
    pipeline::accept_release(e, &local, release, accept, now).await
}

/// What the caller must do after "Not on MusicBrainz".
#[derive(Debug, Clone, Default, Serialize)]
pub struct NotOnMusicBrainz {
    /// The album was matched: its folder must be rescanned (forced) to rebuild it from tags.
    pub rescan_folder: Option<String>,
}

/// REV-005: keep the tag data; optionally take credits and release facts from Discogs.
pub async fn not_on_musicbrainz(
    e: &Enricher,
    local_album_id: &str,
    discogs_id: Option<u64>,
    now: i64,
) -> Result<NotOnMusicBrainz> {
    let local = local::load(&e.db, local_album_id).await?;
    let mut out = NotOnMusicBrainz::default();
    let mut tx = e.db.begin().await?;
    if local.album.match_status == "matched" {
        out.rescan_folder = matching::detach(&mut tx, local_album_id).await?;
    }
    if let Some(did) = discogs_id {
        let summary = serde_json::json!({ "url": discogs::release_url(did) }).to_string();
        matching::add_candidate(
            &mut tx,
            local_album_id,
            &NewCandidate {
                source: "discogs",
                source_id: &did.to_string(),
                found_by: "manual",
                score: 0.0,
                explanation: "{}",
                summary: &summary,
            },
            now,
        )
        .await?;
    }
    matching::set_outcome(
        &mut tx,
        local_album_id,
        &MatchOutcome {
            status: "not_on_musicbrainz",
            release_id: None,
            source: discogs_id.map(|_| "discogs"),
            score: None,
            summary: None,
            error: None,
            by_user: true,
        },
        now,
    )
    .await?;
    tx.commit().await?;
    if out.rescan_folder.is_none() && discogs_id.is_some() {
        apply_discogs_only(e, local_album_id, now).await?;
    }
    Ok(out)
}

/// The Discogs release the user linked to a "Not on MusicBrainz" album.
pub async fn linked_discogs(e: &Enricher, local_album_id: &str) -> Result<Option<u64>> {
    Ok(matching::candidates(&e.db, local_album_id)
        .await?
        .into_iter()
        .filter(|c| c.source == "discogs" && c.found_by == "manual")
        .find_map(|c| c.source_id.parse().ok()))
}

/// Discogs credits and release facts on an album's tag release (REV-005). Runs again after
/// every rebuild of the album from tags.
pub async fn apply_discogs_only(e: &Enricher, local_album_id: &str, now: i64) -> Result<()> {
    let Some(did) = linked_discogs(e, local_album_id).await? else { return Ok(()) };
    let local = local::load(&e.db, local_album_id).await?;
    let Some(release_id) = local.album.release_id.clone() else { return Ok(()) };
    let d = dc::release(&e.md, did).await?;
    let linked = discogs::linked_artists(&e.md, &e.db, &d).await?;

    // Release tracks in order; the files tell which file plays which.
    let mut tx = e.db.begin().await?;
    let tracks = m::release_track_ids(&mut tx, &release_id).await?;
    let track_ids: Vec<String> = tracks.iter().map(|t| t.id.clone()).collect();
    let pos: HashMap<&str, usize> = track_ids.iter().enumerate().map(|(i, t)| (t.as_str(), i)).collect();
    let file_track: Vec<Option<usize>> =
        local.files.iter().map(|f| f.track_id.as_deref().and_then(|t| pos.get(t).copied())).collect();
    let cand_tracks: Vec<auxiox_match::CandidateTrack> = local
        .view
        .tracks
        .iter()
        .map(|t| auxiox_match::CandidateTrack {
            disc: t.disc.unwrap_or(1),
            position: t.position.unwrap_or(0),
            number: t.number.clone().unwrap_or_default(),
            title: t.title.clone(),
            length_ms: t.duration_ms,
            recording_id: String::new(),
        })
        .collect();
    let discogs_tracks: Vec<LocalTrack> = discogs::as_candidate(&d)
        .tracks
        .into_iter()
        .map(|t| LocalTrack {
            disc: Some(t.disc),
            position: Some(t.position),
            number: Some(t.number),
            title: t.title,
            duration_ms: t.length_ms,
            recording_ids: Vec::new(),
        })
        .collect();
    let tmap: HashMap<usize, usize> = align(&discogs_tracks, &cand_tracks)
        .pairs
        .into_iter()
        .filter_map(|p| Some((p.local, file_track[p.candidate]?)))
        .collect();
    let mut co = discogs::CoCredits::default();
    for id in m::main_artists_of_release(&mut tx, &release_id).await? {
        if let Some(name) = m::artist_name(&mut tx, &id).await? {
            co.artists.insert(discogs::CoCredits::key(&name), id);
        }
    }
    let dcl = discogs::claims(&mut tx, &d, &tmap, &linked, &co, now).await?;
    let tag_files: Vec<TagFile<'_>> = local
        .files
        .iter()
        .enumerate()
        .filter_map(|(i, f)| Some(TagFile { track_index: file_track[i]?, file_id: &f.id, tags: &local.tags[i] }))
        .collect();
    let mut claims = dcl.claims;
    claims.extend(tag_claims(&mut tx, &tag_files, now).await?);
    for (raw, example) in &dcl.unmapped {
        auxiox_db::credits::note_unmapped_role(&mut tx, "discogs", raw, example, now).await?;
    }
    let extras = CreditExtras { dates: HashMap::new(), unresolved: dcl.unresolved };
    store_claims(&mut tx, &release_id, claims, &track_ids, &extras).await?;
    let extras_json = discogs::extras(&d).to_string();
    m::set_release_discogs(&mut tx, &release_id, Some(did as i64), Some(&extras_json), now).await?;
    if let Some(rg) = auxiox_db::library::release_group_of(&mut tx, &release_id).await? {
        let styles: Vec<(String, f64)> = d.styles.iter().chain(&d.genres).map(|s| (s.clone(), 1.0)).collect();
        m::set_tags(&mut tx, "release_group", &rg, "discogs", &styles).await?;
    }
    m::replace_links(&mut tx, "release", &release_id, "discogs", &[("discogs".into(), discogs::release_url(did))])
        .await?;
    tx.commit().await?;
    Ok(())
}

/// "Rematch": back to automatic matching, at the front of the queue.
pub async fn rematch(e: &Enricher, local_album_id: &str, now: i64) -> Result<bool> {
    Ok(matching::clear_user_decision(&e.db, local_album_id, now).await?)
}

/// REV-001 "accept all above": accepts the best candidate of every album in review whose
/// score is at least `min_score`. Returns how many were accepted.
pub async fn bulk_accept(e: &Enricher, min_score: f64, now: i64) -> Result<usize> {
    let items = matching::review_list(&e.db, &["review"], "score", 10_000, 0).await?;
    let mut n = 0;
    for item in items.into_iter().filter(|i| i.match_score.is_some_and(|s| s >= min_score)) {
        let Some(best) = matching::candidates(&e.db, &item.id).await?.into_iter().find(|c| c.source == "musicbrainz")
        else {
            continue;
        };
        match accept_release(e, &item.id, &best.source_id, None, now).await {
            Ok(_) => n += 1,
            Err(err) if err.is_source_unavailable() => return Err(err),
            Err(err) => warn!(local_album = %item.id, error = %err, "bulk accept failed"),
        }
    }
    Ok(n)
}

/// "Refresh metadata" (§6.7 admin actions): fetches the release again, bypassing the cache,
/// and re-ingests it with the current file links. Overrides and hidden credits survive
/// because IDs and credit keys stay the same.
pub async fn refresh(e: &Enricher, local_album_id: &str, now: i64) -> Result<Outcome> {
    let local = local::load(&e.db, local_album_id).await?;
    let mbid = {
        let mut tx = e.db.begin().await?;
        let mbid = match &local.album.release_id {
            Some(id) => m::release_mbid(&mut tx, id).await?,
            None => None,
        };
        tx.rollback().await?;
        mbid
    };
    let Some(mbid) = mbid.filter(|_| local.album.match_status == "matched") else {
        // Not matched: run the pipeline again.
        matching::request_match(&e.db, local_album_id, now, now).await?;
        return pipeline::match_album(e, local_album_id, now).await;
    };
    let md = e.md.refreshing();
    let release = mb::release(&md, &mbid).await?;
    let fetched = ingest::fetch_extras(&md, &e.db, release, local.discogs_release_id()).await?;
    let cand = from_release(&fetched.release);
    let s = score(&local.view, &cand, &e.options().weights);
    // Keep the current links where they still point at tracks of this release.
    let mut tx = e.db.begin().await?;
    let current = m::release_track_mbids(&mut tx, local.album.release_id.as_deref().unwrap_or_default()).await?;
    tx.rollback().await?;
    let index: HashMap<&str, usize> =
        release_tracks(&fetched.release).enumerate().map(|(i, (_, _, t))| (t.id.as_str(), i)).collect();
    let mut list = Vec::new();
    for f in &local.files {
        let track = f.track_id.as_ref().and_then(|t| current.get(t)).and_then(|mbid| index.get(mbid.as_str()).copied());
        list.push(Assignment { file_id: f.id.clone(), track });
    }
    let complete = list.iter().all(|a| a.track.is_some());
    let alignment = if complete { alignment_from(&local, &cand, &list)? } else { s.alignment.clone() };
    let found_by = local.album.match_source.clone().unwrap_or_else(|| "search".into());
    let link_source = match (local.album.match_by_user, found_by.as_str()) {
        (true, _) => "user",
        (false, "tag_mbid") => "tag_mbid",
        _ => "matcher",
    };
    let accept = Accept {
        link_source,
        found_by,
        score: s.total,
        summary: serde_json::to_string(&s).unwrap_or_default(),
        by_user: local.album.match_by_user,
        alignment,
    };
    let release_id = ingest::ingest(&e.db, &local, &fetched, &accept, now).await?;
    Ok(Outcome::Matched { release_id, score: accept.score })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pasted_urls() {
        let id = "541a0976-ca45-3c0f-89e5-26bc376f58d1";
        assert_eq!(parse_url(&format!("https://musicbrainz.org/release/{id}")), Some(PastedUrl::Release(id.into())));
        assert_eq!(
            parse_url(&format!("https://musicbrainz.org/release/{id}/recordings")),
            Some(PastedUrl::Release(id.into()))
        );
        assert_eq!(parse_url(id), Some(PastedUrl::Release(id.into())));
        assert_eq!(
            parse_url(&format!("https://musicbrainz.org/release-group/{id}")),
            Some(PastedUrl::ReleaseGroup(id.into()))
        );
        assert_eq!(parse_url("https://www.discogs.com/release/216593-OK-Computer"), Some(PastedUrl::Discogs(216593)));
        assert_eq!(parse_url("https://example.com/release/1"), None);
        assert_eq!(parse_url("https://musicbrainz.org/artist/nope"), None);
    }
}
