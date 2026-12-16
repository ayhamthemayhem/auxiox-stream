//! Discogs: pairing a MusicBrainz release with its Discogs release (§6.4 step 7), finding the
//! MusicBrainz release of a tagged Discogs ID (step 2), and Discogs credits (CR-002 … CR-006).

use std::collections::{BTreeSet, HashMap};

use auxiox_core::tags::year_of;
use auxiox_credits::{
    Category, CreditClaim, RoleSpec, Scope, SourceKind, SourceRef, discogs_roles, resolve_track_range,
    strip_discogs_suffix,
};
use auxiox_db::Tx;
use auxiox_db::metadata as md_db;
use auxiox_match::{Candidate, CandidateTrack, LocalAlbum, LocalTrack, Weights, align, score};
use auxiox_metadata::Metadata;
use auxiox_metadata::discogs::{self, DiscogsArtist, DiscogsQuery, DiscogsRelease, DiscogsTrack};
use auxiox_metadata::musicbrainz::{self as mb, ArtistRef, Release};
use auxiox_scanner::credits::{artist_target, credit_key, label_target, place_target};
use serde_json::json;

use crate::Result;
use crate::candidate::{from_release, release_tracks};

/// Discogs pairing accepts a release only above this score (§6.4 step 7).
pub const PAIR_THRESHOLD: f64 = 0.85;
pub const DISCOGS_CONFIDENCE: f32 = 0.8;

/// "https://www.discogs.com/release/216593-Some-Title" → 216593.
pub fn id_from_url(url: &str, kind: &str) -> Option<u64> {
    let rest = url.split_once(&format!("/{kind}/"))?.1;
    let digits: String = rest.chars().take_while(char::is_ascii_digit).collect();
    digits.parse().ok().filter(|n| *n > 0)
}

/// The Discogs release a MusicBrainz release links to.
pub fn linked_release(r: &Release) -> Option<u64> {
    r.relations
        .iter()
        .filter(|rel| rel.target_type == "url")
        .find_map(|rel| id_from_url(rel.url_resource()?, "release"))
}

pub fn release_url(id: u64) -> String {
    format!("https://www.discogs.com/release/{id}")
}

pub fn artist_url(id: u64) -> String {
    format!("https://www.discogs.com/artist/{id}")
}

/// MusicBrainz releases that link to this Discogs release (step 2).
pub async fn musicbrainz_releases_for(md: &Metadata, discogs_id: u64) -> Result<Vec<String>> {
    let Some(entity) = mb::url_lookup(md, &release_url(discogs_id), "release-rels").await? else {
        return Ok(Vec::new());
    };
    Ok(entity.relations.iter().filter_map(|rel| rel.release.as_ref().map(|r| r.id.clone())).collect())
}

/// "4:44" → 284 000 ms; "1:02:03" works too.
pub fn duration_ms(s: &str) -> Option<i64> {
    let parts: Vec<&str> = s.trim().split(':').collect();
    if parts.len() < 2 || parts.iter().any(|p| p.is_empty() || !p.chars().all(|c| c.is_ascii_digit())) {
        return None;
    }
    let mut secs: i64 = 0;
    for p in parts {
        secs = secs * 60 + p.parse::<i64>().ok()?;
    }
    Some(secs * 1000)
}

/// The playable tracks of a Discogs tracklist (headings dropped; an index track counts once).
pub fn playable(d: &DiscogsRelease) -> Vec<&DiscogsTrack> {
    d.tracklist
        .iter()
        .filter(|t| t.type_ != "heading" && !(t.position.trim().is_empty() && t.sub_tracks.is_empty()))
        .collect()
}

/// Disc number of a Discogs position: "2-3", "CD2-3", "2.3" → 2; vinyl "C1" → 2 (two sides per disc).
fn disc_of_position(pos: &str) -> u32 {
    let p = pos.trim().to_uppercase();
    let p = p.strip_prefix("CD").or_else(|| p.strip_prefix("DVD")).unwrap_or(&p);
    if let Some((d, _)) = p.split_once(['-', '.'])
        && let Ok(n) = d.parse::<u32>()
    {
        return n.max(1);
    }
    match p.chars().next() {
        Some(c) if c.is_ascii_alphabetic() => (c as u32 - 'A' as u32) / 2 + 1,
        _ => 1,
    }
}

pub fn as_candidate(d: &DiscogsRelease) -> Candidate {
    let tracks = playable(d)
        .iter()
        .enumerate()
        .map(|(i, t)| {
            let pos = if t.position.trim().is_empty() {
                t.sub_tracks.first().map(|s| s.position.clone()).unwrap_or_default()
            } else {
                t.position.clone()
            };
            CandidateTrack {
                disc: disc_of_position(&pos),
                position: i as u32 + 1,
                number: pos,
                title: t.title.clone(),
                length_ms: duration_ms(&t.duration),
                recording_id: String::new(),
            }
        })
        .collect();
    Candidate {
        id: format!("discogs:{}", d.id),
        title: d.title.clone(),
        artist: d.artists.iter().map(|a| format!("{}{}", strip_discogs_suffix(&a.name), join_of(&a.join))).collect(),
        tracks,
        media_formats: d.formats.iter().map(|f| f.name.clone()).collect(),
        barcode: d.identifiers.iter().find(|i| i.r#type == "Barcode").map(|i| digits(&i.value)),
        catalog_numbers: d.labels.iter().map(|l| l.catno.clone()).filter(|c| !c.is_empty() && c != "none").collect(),
        labels: d.labels.iter().map(|l| strip_discogs_suffix(&l.name).to_string()).collect(),
        year: d.year.map(|y| y as i32).filter(|y| *y > 0),
        country: d.country.clone(),
        search_score: None,
    }
}

fn join_of(j: &str) -> String {
    let j = j.trim();
    match j {
        "" => String::new(),
        "," => ", ".into(),
        _ => format!(" {j} "),
    }
}

fn digits(s: &str) -> String {
    s.chars().filter(char::is_ascii_digit).collect()
}

/// A MusicBrainz release as the "local" side of a comparison with Discogs.
fn mb_as_local(r: &Release) -> LocalAlbum {
    let c = from_release(r);
    LocalAlbum {
        title: Some(c.title.clone()),
        artist: Some(c.artist.clone()),
        tracks: c
            .tracks
            .iter()
            .map(|t| LocalTrack {
                disc: Some(t.disc),
                position: Some(t.position),
                number: Some(t.number.clone()),
                title: t.title.clone(),
                duration_ms: t.length_ms,
                recording_ids: Vec::new(),
            })
            .collect(),
        total_tracks: None,
        disc_count: Some(r.media.len().max(1) as u32),
        barcode: c.barcode.clone(),
        catalog_number: c.catalog_numbers.first().cloned(),
        label: c.labels.first().cloned(),
        year: c.year,
        format: c.media_formats.first().cloned(),
    }
}

/// How well a Discogs release fits a MusicBrainz release, 0..1.
pub fn pair_score(r: &Release, d: &DiscogsRelease) -> f64 {
    score(&mb_as_local(r), &as_candidate(d), &Weights::default()).total
}

/// Step 7: the Discogs release for a matched MusicBrainz release. `tagged` is a
/// `DISCOGS_RELEASE_ID` from the files. Returns the release and how it was found.
pub async fn pair(md: &Metadata, r: &Release, tagged: Option<u64>) -> Result<Option<(DiscogsRelease, &'static str)>> {
    md.check(auxiox_metadata::Source::Discogs)?;
    for (id, how) in [(linked_release(r), "musicbrainz_link"), (tagged, "tag")] {
        if let Some(id) = id {
            match discogs::release(md, id).await {
                Ok(d) => return Ok(Some((d, how))),
                Err(auxiox_metadata::FetchError::NotFound) => {}
                Err(e) => return Err(e.into()),
            }
        }
    }
    let c = from_release(r);
    let mut queries = Vec::new();
    if let Some(b) = &c.barcode {
        queries.push(DiscogsQuery { barcode: Some(b.clone()), ..Default::default() });
    }
    if let (Some(catno), Some(label)) = (c.catalog_numbers.first(), c.labels.first()) {
        queries.push(DiscogsQuery { catno: Some(catno.clone()), label: Some(label.clone()), ..Default::default() });
    }
    queries.push(DiscogsQuery {
        release_title: Some(c.title.clone()),
        artist: Some(c.artist.clone()),
        ..Default::default()
    });
    for q in queries {
        let hits = discogs::search_releases(md, &q).await?;
        let mut best: Option<(f64, DiscogsRelease)> = None;
        for hit in hits.iter().take(3) {
            let d = discogs::release(md, hit.id).await?;
            let s = pair_score(r, &d);
            if s >= PAIR_THRESHOLD && best.as_ref().is_none_or(|(b, _)| s > *b) {
                best = Some((s, d));
            }
        }
        if let Some((_, d)) = best {
            return Ok(Some((d, "search")));
        }
    }
    Ok(None)
}

/// Every Discogs artist ID a release credits.
fn artist_ids(d: &DiscogsRelease) -> BTreeSet<u64> {
    let mut out = BTreeSet::new();
    let mut add = |a: &DiscogsArtist| {
        if a.id > 0 {
            out.insert(a.id);
        }
    };
    d.artists.iter().chain(&d.extraartists).for_each(&mut add);
    for t in &d.tracklist {
        t.artists.iter().chain(&t.extraartists).for_each(&mut add);
        for s in &t.sub_tracks {
            s.artists.iter().chain(&s.extraartists).for_each(&mut add);
        }
    }
    out
}

/// CR-006 step 1: MusicBrainz artists that link to Discogs artists of this release, for
/// IDs not yet known locally.
pub async fn linked_artists(md: &Metadata, db: &auxiox_db::Db, d: &DiscogsRelease) -> Result<HashMap<u64, ArtistRef>> {
    let mut unknown = Vec::new();
    {
        let mut tx = db.begin().await?;
        for id in artist_ids(d) {
            if md_db::artist_by_discogs_id(&mut tx, id as i64).await?.is_none() {
                unknown.push(id);
            }
        }
        tx.rollback().await?;
    }
    let mut out = HashMap::new();
    for id in unknown {
        if let Some(entity) = mb::url_lookup(md, &artist_url(id), "artist-rels").await?
            && let Some(a) = entity.relations.iter().find_map(|r| r.artist.clone())
        {
            out.insert(id, a);
        }
    }
    Ok(out)
}

/// Claims and facts from one Discogs release.
#[derive(Debug, Default)]
pub struct DiscogsClaims {
    pub claims: Vec<CreditClaim>,
    /// `credit_key` → unresolvable range text (CR-004).
    pub unresolved: HashMap<String, String>,
    pub unmapped: Vec<(String, String)>,
}

/// Maps Discogs track indexes (into [`playable`]) to release track indexes.
pub fn track_map(r: &Release, d: &DiscogsRelease) -> HashMap<usize, usize> {
    let dt = playable(d);
    let n = release_tracks(r).count();
    if dt.len() == n {
        return (0..n).map(|i| (i, i)).collect();
    }
    let local: Vec<LocalTrack> = as_candidate(d)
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
    align(&local, &from_release(r).tracks).pairs.into_iter().map(|p| (p.local, p.candidate)).collect()
}

/// Entities MusicBrainz credits on the same release, by normalised name → local ID: the
/// co-credit context that links a Discogs name to them (CR-006 step 2).
#[derive(Debug, Default)]
pub struct CoCredits {
    pub artists: HashMap<String, String>,
    pub places: HashMap<String, String>,
    pub labels: HashMap<String, String>,
}

impl CoCredits {
    pub fn key(name: &str) -> String {
        auxiox_core::normalize::artist_key(name)
    }
}

/// Resolves Discogs artists to local artist IDs (CR-006) and builds the claims.
pub async fn claims(
    tx: &mut Tx,
    d: &DiscogsRelease,
    tmap: &HashMap<usize, usize>,
    linked: &HashMap<u64, ArtistRef>,
    co: &CoCredits,
    now: i64,
) -> Result<DiscogsClaims> {
    let mb_names = &co.artists;
    let mut out = DiscogsClaims::default();
    let mut ids: HashMap<u64, String> = HashMap::new();
    let tracks = playable(d);
    let positions: Vec<&str> = tracks.iter().map(|t| t.position.as_str()).collect();
    let source = |id: String| SourceRef { kind: SourceKind::Discogs, id: Some(id) };

    // Release-level extraartists, possibly limited to some tracks.
    for a in &d.extraartists {
        let Some(target) = resolve_artist(tx, a, linked, mb_names, &mut ids, now).await? else { continue };
        let (scope, unresolved) = if a.tracks.trim().is_empty() {
            (Scope::Release, None)
        } else {
            match resolve_track_range(&a.tracks, &positions) {
                Ok(set) => {
                    let mapped: BTreeSet<usize> = set.iter().filter_map(|i| tmap.get(i).copied()).collect();
                    if mapped.is_empty() {
                        (Scope::Release, Some(a.tracks.clone()))
                    } else {
                        (Scope::Tracks(mapped), None)
                    }
                }
                Err(_) => (Scope::Release, Some(a.tracks.clone())),
            }
        };
        for spec in discogs_roles(&a.role) {
            out.push(&target, a, spec, scope.clone(), source(format!("release:{}", d.id)), unresolved.as_deref());
        }
    }
    // Track-level extraartists.
    for (i, t) in tracks.iter().enumerate() {
        let Some(&ti) = tmap.get(&i) else { continue };
        let extra = t.extraartists.iter().chain(t.sub_tracks.iter().flat_map(|s| &s.extraartists));
        for a in extra {
            let Some(target) = resolve_artist(tx, a, linked, mb_names, &mut ids, now).await? else { continue };
            for spec in discogs_roles(&a.role) {
                let scope = Scope::Tracks(BTreeSet::from([ti]));
                out.push(&target, a, spec, scope, source(format!("track:{}", t.position)), None);
            }
        }
    }
    // Companies: studios become places, the rest labels (Business).
    for c in &d.companies {
        let name = strip_discogs_suffix(&c.name).to_string();
        for spec in discogs_roles(&c.entity_type_name) {
            let discogs_id = (c.id > 0).then_some(c.id as i64);
            let target = if spec.role.category() == Category::Studios {
                let id = match co.places.get(&CoCredits::key(&name)) {
                    Some(id) => id.clone(),
                    None => {
                        let p = md_db::MbPlace {
                            mbid: None,
                            discogs_id,
                            name: name.clone(),
                            kind: Some("Studio".into()),
                            ..Default::default()
                        };
                        md_db::upsert_place(tx, &p, "discogs", now).await?
                    }
                };
                place_target(&id)
            } else {
                let id = match co.labels.get(&CoCredits::key(&name)) {
                    Some(id) => id.clone(),
                    None => md_db::discogs_label(tx, discogs_id, &name, now).await?,
                };
                label_target(&id)
            };
            if spec.role == auxiox_credits::Role::Other {
                out.unmapped.push((spec.role_raw.clone(), name.clone()));
            }
            out.claims.push(CreditClaim {
                artist: target,
                credited_as: None,
                spec,
                scope: Scope::Release,
                source: source(format!("release:{}", d.id)),
                confidence: DISCOGS_CONFIDENCE,
            });
        }
    }
    Ok(out)
}

impl DiscogsClaims {
    fn push(
        &mut self,
        target: &str,
        a: &DiscogsArtist,
        spec: RoleSpec,
        scope: Scope,
        source: SourceRef,
        unresolved: Option<&str>,
    ) {
        if spec.role == auxiox_credits::Role::Other {
            self.unmapped.push((spec.role_raw.clone(), strip_discogs_suffix(&a.name).to_string()));
        }
        if let Some(raw) = unresolved {
            self.unresolved.insert(credit_key(target, spec.role, spec.instrument.as_deref()), raw.to_string());
        }
        let anv = a.anv.trim();
        self.claims.push(CreditClaim {
            artist: target.to_string(),
            credited_as: (!anv.is_empty()).then(|| anv.to_string()),
            spec,
            scope,
            source,
            confidence: DISCOGS_CONFIDENCE,
        });
    }
}

/// CR-006: Discogs ID already known → MusicBrainz URL relationship → an artist MusicBrainz
/// credits on the same release under the same name → a Discogs-only artist.
async fn resolve_artist(
    tx: &mut Tx,
    a: &DiscogsArtist,
    linked: &HashMap<u64, ArtistRef>,
    mb_names: &HashMap<String, String>,
    cache: &mut HashMap<u64, String>,
    now: i64,
) -> Result<Option<String>> {
    let name = strip_discogs_suffix(&a.name).trim().to_string();
    if name.is_empty() {
        return Ok(None);
    }
    if a.id == 0 {
        // Free-text credit without a Discogs artist page: only an artist MusicBrainz credits here.
        return Ok(mb_names.get(&auxiox_core::normalize::artist_key(&name)).map(|id| artist_target(id)));
    }
    if let Some(id) = cache.get(&a.id) {
        return Ok(Some(artist_target(id)));
    }
    let discogs_id = a.id as i64;
    let id = if let Some(id) = md_db::artist_by_discogs_id(tx, discogs_id).await? {
        id
    } else if let Some(r) = linked.get(&a.id) {
        let id = md_db::upsert_mb_artist(tx, &crate::ingest::mb_artist(r), false, now).await?;
        md_db::set_artist_discogs_id(tx, &id, discogs_id).await?;
        id
    } else if let Some(id) = mb_names.get(&auxiox_core::normalize::artist_key(&name)) {
        md_db::set_artist_discogs_id(tx, id, discogs_id).await?;
        id.clone()
    } else {
        md_db::discogs_artist(tx, discogs_id, &name, now).await?
    };
    cache.insert(a.id, id.clone());
    Ok(Some(artist_target(&id)))
}

/// Discogs-only release facts for the album page (§6.7 Release facts), stored as
/// `release.discogs_extras`.
pub fn extras(d: &DiscogsRelease) -> serde_json::Value {
    json!({
        "id": d.id,
        "url": if d.uri.is_empty() { release_url(d.id) } else { d.uri.clone() },
        "master_id": d.master_id,
        "formats": d.formats.iter().map(|f| json!({
            "name": f.name, "qty": f.qty, "descriptions": f.descriptions, "text": f.text,
        })).collect::<Vec<_>>(),
        "identifiers": d.identifiers.iter().filter(|i| i.r#type != "Barcode").map(|i| json!({
            "type": i.r#type, "value": i.value, "description": i.description,
        })).collect::<Vec<_>>(),
        "notes": d.notes,
        "released": d.released,
        "year": d.year.filter(|y| *y > 0),
        "country": d.country,
        "genres": d.genres,
        "styles": d.styles,
        "attribution": "Data from Discogs",
    })
}

/// Year of a Discogs release, for display.
pub fn year(d: &DiscogsRelease) -> Option<i32> {
    d.year.map(|y| y as i32).filter(|y| *y > 0).or_else(|| d.released.as_deref().and_then(year_of))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ids_from_urls() {
        assert_eq!(
            id_from_url("https://www.discogs.com/release/216593-Radiohead-OK-Computer", "release"),
            Some(216593)
        );
        assert_eq!(id_from_url("https://www.discogs.com/release/216593", "release"), Some(216593));
        assert_eq!(id_from_url("https://www.discogs.com/artist/3840", "artist"), Some(3840));
        assert_eq!(id_from_url("https://www.discogs.com/master/21491", "release"), None);
    }

    #[test]
    fn durations() {
        assert_eq!(duration_ms("4:44"), Some(284_000));
        assert_eq!(duration_ms("1:02:03"), Some(3_723_000));
        assert_eq!(duration_ms(""), None);
        assert_eq!(duration_ms("4"), None);
    }

    #[test]
    fn discs_from_positions() {
        assert_eq!(disc_of_position("A1"), 1);
        assert_eq!(disc_of_position("B2"), 1);
        assert_eq!(disc_of_position("C1"), 2);
        assert_eq!(disc_of_position("2-3"), 2);
        assert_eq!(disc_of_position("CD2-3"), 2);
        assert_eq!(disc_of_position("1.5"), 1);
        assert_eq!(disc_of_position("7"), 1);
    }
}
