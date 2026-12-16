//! Credits from a MusicBrainz release lookup (CR-001): relationships at release, release
//! group, recording and work level, plus track artists that are not the release artist.
//!
//! Two passes: [`targets`] lists every artist, label, place and work the relationships
//! name, the caller stores them and passes their local IDs to [`claims`].

use std::collections::{BTreeMap, BTreeSet, HashMap};

use auxiox_credits::{CreditClaim, Role, RoleSpec, Scope, SourceKind, SourceRef, musicbrainz_roles};
use auxiox_metadata::musicbrainz::{ArtistCreditName, ArtistRef, Label, Place, Recording, Relation, Release, Work};
use auxiox_scanner::credits::{artist_target, credit_key, label_target, place_target};

use crate::candidate::release_tracks;

/// MATCH-003: never a person in credits.
pub const VARIOUS_ARTISTS_MBID: &str = "89ad4ac3-39f7-470e-963a-56509c546377";
/// MusicBrainz is the most trusted credit source.
pub const MB_CONFIDENCE: f32 = 0.9;

/// Entities named by a release's relationships, by MBID.
#[derive(Debug, Default)]
pub struct MbTargets {
    pub artists: BTreeMap<String, ArtistRef>,
    pub labels: BTreeMap<String, Label>,
    pub places: BTreeMap<String, Place>,
    pub works: BTreeMap<String, Work>,
    /// Recording MBID → (work MBID, attributes such as "live", "cover").
    pub recording_works: BTreeMap<String, Vec<(String, Vec<String>)>>,
}

/// Local IDs of stored entities, by MBID.
#[derive(Debug, Default)]
pub struct TargetIds {
    pub artists: HashMap<String, String>,
    pub labels: HashMap<String, String>,
    pub places: HashMap<String, String>,
}

impl TargetIds {
    fn target_of(&self, rel: &Relation) -> Option<String> {
        match rel.target_type.as_str() {
            "artist" => {
                let a = rel.artist.as_ref()?;
                if a.id == VARIOUS_ARTISTS_MBID {
                    return None;
                }
                self.artists.get(&a.id).map(|id| artist_target(id))
            }
            "label" => self.labels.get(&rel.label.as_ref()?.id).map(|id| label_target(id)),
            "place" => self.places.get(&rel.place.as_ref()?.id).map(|id| place_target(id)),
            _ => None,
        }
    }
}

fn collect_rel(rel: &Relation, t: &mut MbTargets) {
    if let Some(a) = &rel.artist
        && rel.target_type == "artist"
    {
        t.artists.entry(a.id.clone()).or_insert_with(|| a.clone());
    }
    if let Some(l) = &rel.label
        && rel.target_type == "label"
    {
        t.labels.entry(l.id.clone()).or_insert_with(|| (**l).clone());
    }
    if let Some(p) = &rel.place
        && rel.target_type == "place"
    {
        t.places.entry(p.id.clone()).or_insert_with(|| (**p).clone());
    }
}

fn credit_names(names: &[ArtistCreditName], t: &mut MbTargets) {
    for n in names {
        t.artists.entry(n.artist.id.clone()).or_insert_with(|| n.artist.clone());
    }
}

/// Every artist (credits and artist credits), label, place and work of a release.
pub fn targets(r: &Release) -> MbTargets {
    let mut t = MbTargets::default();
    credit_names(&r.artist_credit, &mut t);
    for rel in &r.relations {
        collect_rel(rel, &mut t);
    }
    if let Some(rg) = &r.release_group {
        credit_names(&rg.artist_credit, &mut t);
        for rel in &rg.relations {
            collect_rel(rel, &mut t);
        }
    }
    for li in &r.label_info {
        if let Some(l) = &li.label {
            t.labels.entry(l.id.clone()).or_insert_with(|| l.clone());
        }
    }
    for (_, _, track) in release_tracks(r) {
        credit_names(&track.artist_credit, &mut t);
        if let Some(rec) = &track.recording {
            credit_names(&rec.artist_credit, &mut t);
            collect_recording(rec, &mut t);
        }
    }
    t
}

fn collect_recording(rec: &Recording, t: &mut MbTargets) {
    for rel in &rec.relations {
        collect_rel(rel, t);
        if rel.target_type == "work"
            && let Some(w) = &rel.work
        {
            let works = t.recording_works.entry(rec.id.clone()).or_default();
            if !works.iter().any(|(id, _)| id == &w.id) {
                works.push((w.id.clone(), rel.attributes.iter().map(|a| a.to_lowercase()).collect()));
            }
            for wrel in &w.relations {
                collect_rel(wrel, t);
            }
            t.works.entry(w.id.clone()).or_insert_with(|| (**w).clone());
        }
    }
}

/// Claims and the facts that go with them.
#[derive(Debug, Default)]
pub struct MbClaims {
    pub claims: Vec<CreditClaim>,
    /// Keyed by `credit_key`: relationship begin and end dates.
    pub dates: HashMap<String, (Option<String>, Option<String>)>,
    /// (role_raw, example target name) of relationships mapped to `other`.
    pub unmapped: Vec<(String, String)>,
}

impl MbClaims {
    fn add(&mut self, rel: &Relation, ids: &TargetIds, scope: &Scope, source_id: &str) {
        let Some(target) = ids.target_of(rel) else { return };
        let name = rel
            .artist
            .as_ref()
            .map(|a| a.name.clone())
            .or_else(|| rel.label.as_ref().map(|l| l.name.clone()))
            .or_else(|| rel.place.as_ref().map(|p| p.name.clone()))
            .unwrap_or_default();
        for spec in musicbrainz_roles(&rel.r#type, &rel.attributes, &rel.target_type) {
            if spec.role == Role::Other {
                self.unmapped.push((spec.role_raw.clone(), name.clone()));
            }
            if rel.begin.is_some() || rel.end.is_some() {
                let key = credit_key(&target, spec.role, spec.instrument.as_deref());
                self.dates.entry(key).or_insert_with(|| (rel.begin.clone(), rel.end.clone()));
            }
            let credited_as = Some(rel.target_credit.trim().to_string()).filter(|s| !s.is_empty() && *s != name);
            self.claims.push(CreditClaim {
                artist: target.clone(),
                credited_as,
                spec,
                scope: scope.clone(),
                source: SourceRef { kind: SourceKind::MusicBrainz, id: Some(source_id.to_string()) },
                confidence: MB_CONFIDENCE,
            });
        }
    }
}

/// Credit claims of a release. Track indexes count every track of every medium in order.
pub fn claims(r: &Release, ids: &TargetIds) -> MbClaims {
    let mut out = MbClaims::default();
    for rel in &r.relations {
        out.add(rel, ids, &Scope::Release, &format!("release:{}", r.id));
    }
    if let Some(rg) = &r.release_group {
        for rel in &rg.relations {
            out.add(rel, ids, &Scope::Release, &format!("release_group:{}", rg.id));
        }
    }
    let release_artists: BTreeSet<&str> = r.artist_credit.iter().map(|n| n.artist.id.as_str()).collect();
    for (i, (_, _, track)) in release_tracks(r).enumerate() {
        let scope = Scope::Tracks(BTreeSet::from([i]));
        // Track artists that are not the release artist: featured, or the artists of a
        // compilation track (MATCH-003).
        for (k, n) in track.artist_credit.iter().enumerate() {
            if release_artists.contains(n.artist.id.as_str()) || n.artist.id == VARIOUS_ARTISTS_MBID {
                continue;
            }
            let Some(id) = ids.artists.get(&n.artist.id) else { continue };
            let featured = k > 0 && is_featuring(&track.artist_credit[k - 1].joinphrase);
            let role = if featured { Role::FeaturedArtist } else { Role::PrimaryArtist };
            out.claims.push(CreditClaim {
                artist: artist_target(id),
                credited_as: Some(n.name.clone()).filter(|s| *s != n.artist.name),
                spec: RoleSpec::new(role, "mb:artist-credit"),
                scope: scope.clone(),
                source: SourceRef { kind: SourceKind::MusicBrainz, id: Some(format!("track:{}", track.id)) },
                confidence: MB_CONFIDENCE,
            });
        }
        let Some(rec) = &track.recording else { continue };
        for rel in &rec.relations {
            out.add(rel, ids, &scope, &format!("recording:{}", rec.id));
            // CR-001: recording → work → writers.
            if rel.target_type == "work"
                && let Some(w) = &rel.work
            {
                for wrel in &w.relations {
                    out.add(wrel, ids, &scope, &format!("work:{}", w.id));
                }
            }
        }
    }
    out
}

fn is_featuring(join: &str) -> bool {
    let j = join.trim().to_lowercase();
    ["feat", "ft.", "featuring", "with"].iter().any(|w| j.starts_with(w) || j.contains(&format!(" {w}")))
        || j.starts_with('(') && j.contains("feat")
}

/// Writer credits of a work (for work pages), as (artist MBID, spec, credited_as).
pub fn work_credits(w: &Work) -> Vec<(String, RoleSpec, Option<String>)> {
    let mut out = Vec::new();
    for rel in &w.relations {
        let Some(a) = &rel.artist else { continue };
        if rel.target_type != "artist" || a.id == VARIOUS_ARTISTS_MBID {
            continue;
        }
        for spec in musicbrainz_roles(&rel.r#type, &rel.attributes, &rel.target_type) {
            let credited = Some(rel.target_credit.trim().to_string()).filter(|s| !s.is_empty() && *s != a.name);
            out.push((a.id.clone(), spec, credited));
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn featuring_join_phrases() {
        assert!(is_featuring(" feat. "));
        assert!(is_featuring(" ft. "));
        assert!(is_featuring(" featuring "));
        assert!(is_featuring(" (feat. "));
        assert!(!is_featuring(" & "));
        assert!(!is_featuring(", "));
        assert!(!is_featuring(" x "));
    }
}
