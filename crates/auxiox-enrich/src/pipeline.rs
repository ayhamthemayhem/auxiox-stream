//! The matching pipeline for one local album (§6.4): tag MBIDs, a tagged Discogs ID,
//! MusicBrainz search, AcoustID fingerprints, scoring, the decision and Discogs pairing.

use std::collections::{BTreeMap, HashSet};

use auxiox_db::matching::{self, MatchOutcome, NewCandidate};
use auxiox_match::{Decision, Score, decide, score};
use auxiox_metadata::musicbrainz::{self as mb, ReleaseQuery};
use auxiox_metadata::{FetchError, Source, acoustid};
use tracing::{debug, info};

use crate::candidate::{Scored, from_release, summary_of};
use crate::ingest::{self, Accept};
use crate::local::{self, Local};
use crate::{Enricher, Error, Result, discogs};

/// What happened to the album.
#[derive(Debug, Clone, PartialEq)]
pub enum Outcome {
    Matched {
        release_id: String,
        score: f64,
    },
    Review {
        score: f64,
    },
    Unmatched,
    /// Not matched automatically: chosen by the user, no files, or loose files.
    Skipped,
}

pub const MUSICBRAINZ_WEB: &str = "https://musicbrainz.org";

/// A fetched candidate release and how it was found.
struct Found {
    release: mb::Release,
    found_by: &'static str,
}

fn score_all(local: &Local, found: &[Found], e: &Enricher) -> Vec<(usize, Score)> {
    let w = e.options().weights;
    let mut scored: Vec<(usize, Score)> =
        found.iter().enumerate().map(|(i, f)| (i, score(&local.view, &from_release(&f.release), &w))).collect();
    scored.sort_by(|a, b| b.1.total.total_cmp(&a.1.total));
    scored
}

/// Runs the pipeline and stores the outcome. Source errors are returned (the caller marks
/// the album to retry); everything else is stored on the album.
pub async fn match_album(e: &Enricher, id: &str, now: i64) -> Result<Outcome> {
    let opts = e.options();
    let mut local = local::load(&e.db, id).await?;
    if local.album.match_by_user || local.files.is_empty() {
        // A "Not on MusicBrainz" album rebuilt from tags gets its Discogs credits back.
        if local.album.match_status == "not_on_musicbrainz" && local.album.match_source.as_deref() == Some("discogs") {
            crate::review::apply_discogs_only(e, id, now).await?;
        }
        matching::set_checked(&e.db, id, None, now).await?;
        return Ok(Outcome::Skipped);
    }
    e.md.check(Source::MusicBrainz)?;

    // 1. Release MBIDs in the tags.
    let mut found: Vec<Found> = Vec::new();
    let tag_ids = local.release_mbids();
    let agreed = local.agreed_release_mbid();
    let mismatched = agreed.is_none() && !tag_ids.is_empty();
    for mbid in tag_ids.iter().take(3) {
        match mb::release(&e.md, mbid).await {
            Ok(release) => found.push(Found { release, found_by: "tag_mbid" }),
            // A merged or deleted release: the tag is stale.
            Err(FetchError::NotFound) => debug!(%mbid, "tagged release MBID not on MusicBrainz"),
            Err(err) => return Err(err.into()),
        }
    }
    if let Some(mbid) = &agreed
        && let Some(i) = found.iter().position(|f| &f.release.id == mbid)
    {
        let s = score(&local.view, &from_release(&found[i].release), &opts.weights);
        if s.total >= opts.review {
            let f = found.swap_remove(i);
            let scored = vec![scored_of(&f, s.clone())];
            store_candidates(e, id, &scored, now).await?;
            let accept = Accept {
                link_source: "tag_mbid",
                found_by: "tag_mbid".into(),
                score: 1.0,
                summary: serde_json::to_string(&s).unwrap_or_default(),
                by_user: false,
                alignment: s.alignment,
            };
            return accept_release(e, &local, f.release, accept, now).await;
        }
    }

    // 2. A Discogs release ID in the tags, through MusicBrainz's Discogs URL relationships.
    if agreed.is_none()
        && let Some(did) = local.discogs_release_id()
    {
        for mbid in discogs::musicbrainz_releases_for(&e.md, did).await?.into_iter().take(3) {
            if !found.iter().any(|f| f.release.id == mbid) {
                found.push(Found { release: mb::release(&e.md, &mbid).await?, found_by: "discogs_id" });
            }
        }
    }

    // 3. Search.
    let best = |found: &[Found], local: &Local| score_all(local, found, e).first().map_or(0.0, |(_, s)| s.total);
    if local.album_like && best(&found, &local) < opts.auto_accept {
        for hit in search(e, &local).await? {
            if !found.iter().any(|f| f.release.id == hit) {
                found.push(Found { release: mb::release(&e.md, &hit).await?, found_by: "search" });
            }
        }
    }

    // 4. Fingerprints.
    if best(&found, &local) < opts.auto_accept && acoustid_ready(e) {
        let releases = fingerprint(e, &local, now).await?;
        local = local::load(&e.db, id).await?;
        for mbid in releases {
            if !found.iter().any(|f| f.release.id == mbid) {
                found.push(Found { release: mb::release(&e.md, &mbid).await?, found_by: "fingerprint" });
            }
        }
    }

    // 5. Score, 6. decide.
    let ranked = score_all(&local, &found, e);
    let scored: Vec<Scored> = ranked.iter().take(10).map(|(i, s)| scored_of(&found[*i], s.clone())).collect();
    store_candidates(e, id, &scored, now).await?;
    let Some((top, top_score)) = ranked.first().cloned() else {
        set_status(e, id, "unmatched", None, now).await?;
        return Ok(Outcome::Unmatched);
    };
    let mut decision = decide(top_score.total, opts.auto_accept, opts.review);
    if decision == Decision::Accept {
        // Tags that name several releases, or another edition scoring the same: ask.
        let ambiguous = ranked.iter().skip(1).any(|(i, s)| {
            found[*i].release.id != found[top].release.id && top_score.total - s.total <= opts.ambiguity_margin
        });
        if mismatched || ambiguous {
            decision = Decision::Review;
        }
    }
    info!(local_album = id, score = top_score.total, ?decision, candidates = ranked.len(), "matched");
    match decision {
        Decision::Accept => {
            let f = found.swap_remove(top);
            let accept = Accept {
                link_source: "matcher",
                found_by: f.found_by.into(),
                score: top_score.total,
                summary: serde_json::to_string(&top_score).unwrap_or_default(),
                by_user: false,
                alignment: top_score.alignment,
            };
            accept_release(e, &local, f.release, accept, now).await
        }
        Decision::Review => {
            set_status(e, id, "review", Some(&top_score), now).await?;
            Ok(Outcome::Review { score: top_score.total })
        }
        Decision::Reject => {
            set_status(e, id, "unmatched", Some(&top_score), now).await?;
            Ok(Outcome::Unmatched)
        }
    }
}

/// Fetches Discogs and images (step 7), then writes the release.
pub async fn accept_release(e: &Enricher, local: &Local, release: mb::Release, a: Accept, now: i64) -> Result<Outcome> {
    let fetched = ingest::fetch_extras(&e.md, &e.db, release, local.discogs_release_id()).await?;
    let score = a.score;
    let release_id = ingest::ingest(&e.db, local, &fetched, &a, now).await?;
    Ok(Outcome::Matched { release_id, score })
}

fn scored_of(f: &Found, s: Score) -> Scored {
    Scored {
        source: "musicbrainz",
        source_id: f.release.id.clone(),
        found_by: f.found_by,
        score: s,
        summary: summary_of(&f.release, MUSICBRAINZ_WEB),
    }
}

pub(crate) async fn store_candidates(e: &Enricher, id: &str, scored: &[Scored], now: i64) -> Result<()> {
    let rows: Vec<(String, String)> = scored
        .iter()
        .map(|s| {
            (serde_json::to_string(&s.score).unwrap_or_default(), serde_json::to_string(&s.summary).unwrap_or_default())
        })
        .collect();
    let cands: Vec<NewCandidate<'_>> = scored
        .iter()
        .zip(&rows)
        .map(|(s, (explanation, summary))| NewCandidate {
            source: s.source,
            source_id: &s.source_id,
            found_by: s.found_by,
            score: s.score.total,
            explanation,
            summary,
        })
        .collect();
    let mut tx = e.db.begin().await?;
    matching::replace_candidates(&mut tx, id, &cands, now).await?;
    tx.commit().await?;
    Ok(())
}

async fn set_status(e: &Enricher, id: &str, status: &str, best: Option<&Score>, now: i64) -> Result<()> {
    let summary = best.map(|s| serde_json::to_string(s).unwrap_or_default());
    let mut tx = e.db.begin().await?;
    matching::set_outcome(
        &mut tx,
        id,
        &MatchOutcome {
            status,
            release_id: None,
            source: None,
            score: best.map(|s| s.total),
            summary: summary.as_deref(),
            error: None,
            by_user: false,
        },
        now,
    )
    .await?;
    tx.commit().await?;
    Ok(())
}

/// Release MBIDs worth a full lookup: barcode search, then title + artist (+ total tracks).
async fn search(e: &Enricher, local: &Local) -> Result<Vec<String>> {
    let opts = e.options();
    let v = &local.view;
    let mut queries = Vec::new();
    if let Some(b) = v.barcode.as_ref().filter(|b| b.len() >= 8) {
        queries.push(ReleaseQuery {
            barcode: Some(b.clone()),
            limit: opts.search_candidates as u32,
            ..Default::default()
        });
    }
    if let Some(title) = &v.title {
        queries.push(ReleaseQuery {
            title: Some(title.clone()),
            artist: v.artist.clone(),
            track_count: v.total_tracks,
            limit: opts.search_candidates as u32,
            ..Default::default()
        });
    }
    let want = v.total_tracks.map(|t| t as usize).unwrap_or(v.tracks.len());
    let mut hits: BTreeMap<String, i64> = BTreeMap::new();
    for q in queries {
        for h in mb::search_releases(&e.md, &q).await?.into_iter().take(opts.search_candidates) {
            if h.score < 50 {
                continue;
            }
            let tracks: usize = h.media.iter().map(|m| m.track_count as usize).sum();
            let rank = i64::from(h.score) + if tracks == want { 15 } else { 0 };
            let e = hits.entry(h.id).or_insert(rank);
            *e = (*e).max(rank);
        }
    }
    let mut ranked: Vec<(String, i64)> = hits.into_iter().collect();
    ranked.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
    Ok(ranked.into_iter().take(opts.max_lookups).map(|(id, _)| id).collect())
}

fn acoustid_ready(e: &Enricher) -> bool {
    let s = e.md.settings();
    e.md.check(Source::AcoustId).is_ok() && s.acoustid_app_key().is_some() && s.acoustid_user_key().is_some()
}

/// Step 4: looks up a few fingerprints, stores the recording IDs on the files and returns
/// the releases they appear on, most frequent first.
async fn fingerprint(e: &Enricher, local: &Local, now: i64) -> Result<Vec<String>> {
    let mut counts: BTreeMap<String, usize> = BTreeMap::new();
    for i in local.fingerprint_sample(e.options().fingerprint_tracks) {
        let f = &local.files[i];
        let Some(fp) = &f.chromaprint else { continue };
        let results = match acoustid::lookup(&e.md, fp, (f.duration_ms / 1000).max(1) as u32).await {
            Ok(r) => r,
            Err(err) if !Error::from(err.clone()).is_source_unavailable() => {
                debug!(error = %err, "AcoustID lookup failed");
                continue;
            }
            Err(err) => return Err(err.into()),
        };
        let mut recordings: Vec<String> = Vec::new();
        let mut releases: HashSet<String> = HashSet::new();
        for r in results.iter().filter(|r| r.score >= 0.8) {
            for rec in &r.recordings {
                if !recordings.contains(&rec.id) {
                    recordings.push(rec.id.clone());
                }
                releases.extend(rec.releases.iter().cloned());
            }
        }
        for rel in releases {
            *counts.entry(rel).or_default() += 1;
        }
        let json = serde_json::to_string(&recordings).unwrap_or_else(|_| "[]".into());
        matching::set_acoustid(&e.db, &f.id, &json, now).await?;
    }
    let mut ranked: Vec<(String, usize)> = counts.into_iter().collect();
    ranked.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
    Ok(ranked.into_iter().take(3).map(|(id, _)| id).collect())
}
