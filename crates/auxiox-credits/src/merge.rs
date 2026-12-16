//! Merging credit claims from several sources into one list (CR-007, CR-008).

use std::collections::{BTreeSet, HashMap, HashSet};

use serde::{Deserialize, Serialize};

use crate::role::{Attribute, Role, RoleSpec};

/// Where a claim came from.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum SourceKind {
    MusicBrainz,
    Discogs,
    Tags,
    User,
}

impl SourceKind {
    /// The name used in serde and the database: musicbrainz, discogs, tags, user.
    pub fn as_str(self) -> &'static str {
        match self {
            SourceKind::MusicBrainz => "musicbrainz",
            SourceKind::Discogs => "discogs",
            SourceKind::Tags => "tags",
            SourceKind::User => "user",
        }
    }

    /// Lower wins when sources disagree on `credited_as` or `note`. The user's own edits come first (CR-008 lets
    /// the user override any field), then MusicBrainz, Discogs and tags.
    fn preference(self) -> u8 {
        match self {
            SourceKind::User => 0,
            SourceKind::MusicBrainz => 1,
            SourceKind::Discogs => 2,
            SourceKind::Tags => 3,
        }
    }
}

/// A source and its reference there (a MusicBrainz relationship or release id, a Discogs release id, a file path).
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct SourceRef {
    pub kind: SourceKind,
    pub id: Option<String>,
}

/// Which part of a release a credit covers. Track sets are indices into the release tracklist (all media, in
/// order). `Release` is the whole release.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Scope {
    Release,
    Tracks(BTreeSet<usize>),
}

impl Scope {
    /// `Release` overlaps everything; two track sets overlap when they share a track.
    pub fn overlaps(&self, other: &Scope) -> bool {
        match (self, other) {
            (Scope::Release, _) | (_, Scope::Release) => true,
            (Scope::Tracks(a), Scope::Tracks(b)) => !a.is_disjoint(b),
        }
    }
}

/// One credit as one source states it.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CreditClaim {
    /// Resolved artist id (opaque to this crate).
    pub artist: String,
    pub credited_as: Option<String>,
    pub spec: RoleSpec,
    pub scope: Scope,
    pub source: SourceRef,
    pub confidence: f32,
}

/// One credit after merging every claim that states it.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct MergedCredit {
    pub artist: String,
    /// Preferred from the user, then MusicBrainz, then Discogs, then tags.
    pub credited_as: Option<String>,
    pub role: Role,
    pub instrument: Option<String>,
    /// Union over the merged claims.
    pub attributes: BTreeSet<Attribute>,
    /// Same preference as `credited_as`.
    pub note: Option<String>,
    /// Every claim's raw text, deduplicated, in input order.
    pub role_raw: Vec<String>,
    pub scope: Scope,
    /// Deduplicated, in input order.
    pub sources: Vec<SourceRef>,
    /// The highest claim confidence.
    pub confidence: f32,
}

/// CR-007. Two claims are the same credit if they have the same artist, role and instrument (None == None) and
/// either come from the same source or their scopes overlap (`Release` overlaps everything); sameness is
/// transitive, so a whole-release claim joins track claims that do not overlap each other. Each source's claims in a group are first united into one
/// scope (MusicBrainz states an instrument once per recording, so "all tracks" arrives as one claim per
/// track). The merged scope is then the narrower source: `Release` vs tracks → tracks; A ⊆ B → A; partial
/// overlap → the union. With more than two sources, every track set that strictly contains another is
/// dropped and the rest are united.
///
/// CR-008. Claims from tags are kept only when neither MusicBrainz nor Discogs has any claim with the same role,
/// decided per role across the whole input. User claims are always kept and do not hide tag claims.
///
/// Output order is stable: by category, role, then first appearance in the input.
pub fn merge(claims: Vec<CreditClaim>) -> Vec<MergedCredit> {
    let covered: HashSet<Role> = claims
        .iter()
        .filter(|claim| matches!(claim.source.kind, SourceKind::MusicBrainz | SourceKind::Discogs))
        .map(|claim| claim.spec.role)
        .collect();
    let claims: Vec<CreditClaim> = claims
        .into_iter()
        .filter(|claim| claim.source.kind != SourceKind::Tags || !covered.contains(&claim.spec.role))
        .collect();

    let mut sets = DisjointSets::new(claims.len());
    let mut buckets: HashMap<(&str, Role, Option<&str>), Vec<usize>> = HashMap::new();
    for (i, claim) in claims.iter().enumerate() {
        let key = (claim.artist.as_str(), claim.spec.role, claim.spec.instrument.as_deref());
        buckets.entry(key).or_default().push(i);
    }
    for members in buckets.values() {
        for (n, &i) in members.iter().enumerate() {
            for &j in &members[n + 1..] {
                let same_source = claims[i].source.kind == claims[j].source.kind;
                if same_source || claims[i].scope.overlaps(&claims[j].scope) {
                    sets.union(i, j);
                }
            }
        }
    }

    // Groups in order of their first claim, each group's claims in input order.
    let mut groups: Vec<Vec<&CreditClaim>> = Vec::new();
    let mut group_of_root: HashMap<usize, usize> = HashMap::new();
    for (i, claim) in claims.iter().enumerate() {
        let next = groups.len();
        let group = *group_of_root.entry(sets.find(i)).or_insert(next);
        if group == next {
            groups.push(Vec::new());
        }
        groups[group].push(claim);
    }

    let mut merged: Vec<(usize, MergedCredit)> =
        groups.iter().enumerate().map(|(first, group)| (first, merge_group(group))).collect();
    merged.sort_by_key(|(first, credit)| (credit.role.category(), credit.role, *first));
    merged.into_iter().map(|(_, credit)| credit).collect()
}

fn merge_group(group: &[&CreditClaim]) -> MergedCredit {
    let first = group[0];
    // `min_by_key` keeps the first of equals, so input order breaks ties within a source.
    let preferred = |field: fn(&CreditClaim) -> Option<&String>| {
        group
            .iter()
            .filter_map(|claim| field(claim).map(|value| (claim.source.kind.preference(), value)))
            .min_by_key(|(preference, _)| *preference)
            .map(|(_, value)| value.clone())
    };
    let mut role_raw: Vec<String> = Vec::new();
    let mut sources: Vec<SourceRef> = Vec::new();
    for claim in group {
        if !role_raw.contains(&claim.spec.role_raw) {
            role_raw.push(claim.spec.role_raw.clone());
        }
        if !sources.contains(&claim.source) {
            sources.push(claim.source.clone());
        }
    }
    MergedCredit {
        artist: first.artist.clone(),
        credited_as: preferred(|claim| claim.credited_as.as_ref()),
        role: first.spec.role,
        instrument: first.spec.instrument.clone(),
        attributes: group.iter().flat_map(|claim| claim.spec.attributes.iter().copied()).collect(),
        note: preferred(|claim| claim.spec.note.as_ref()),
        role_raw,
        scope: narrowest(per_source(group).iter()),
        sources,
        confidence: group.iter().map(|claim| claim.confidence).fold(f32::MIN, f32::max),
    }
}

/// One scope per source kind: the union of that source's claims (`Release` absorbs track sets), in order of
/// first appearance.
fn per_source(group: &[&CreditClaim]) -> Vec<Scope> {
    let mut out: Vec<(SourceKind, Scope)> = Vec::new();
    for claim in group {
        let kind = claim.source.kind;
        match out.iter_mut().find(|(k, _)| *k == kind) {
            None => out.push((kind, claim.scope.clone())),
            Some((_, scope)) => match (&mut *scope, &claim.scope) {
                (Scope::Release, _) => {}
                (_, Scope::Release) => *scope = Scope::Release,
                (Scope::Tracks(have), Scope::Tracks(more)) => have.extend(more.iter().copied()),
            },
        }
    }
    out.into_iter().map(|(_, scope)| scope).collect()
}

/// The narrowest scope the claims support: drop every track set that strictly contains another (and `Release`
/// when any track set exists), then unite what is left. Empty track sets say nothing and are skipped.
fn narrowest<'a>(scopes: impl Iterator<Item = &'a Scope>) -> Scope {
    let scopes: Vec<&Scope> = scopes.collect();
    let sets: Vec<&BTreeSet<usize>> = scopes
        .iter()
        .filter_map(|scope| match scope {
            Scope::Tracks(tracks) if !tracks.is_empty() => Some(tracks),
            _ => None,
        })
        .collect();
    if sets.is_empty() {
        let whole = scopes.iter().any(|scope| **scope == Scope::Release);
        return if whole { Scope::Release } else { Scope::Tracks(BTreeSet::new()) };
    }
    let mut tracks = BTreeSet::new();
    for set in &sets {
        let contains_narrower = sets.iter().any(|other| other.len() < set.len() && other.is_subset(set));
        if !contains_narrower {
            tracks.extend(set.iter().copied());
        }
    }
    Scope::Tracks(tracks)
}

/// Union-find over claim indices.
struct DisjointSets {
    parent: Vec<usize>,
}

impl DisjointSets {
    fn new(len: usize) -> Self {
        DisjointSets { parent: (0..len).collect() }
    }

    fn find(&mut self, mut i: usize) -> usize {
        while self.parent[i] != i {
            self.parent[i] = self.parent[self.parent[i]];
            i = self.parent[i];
        }
        i
    }

    fn union(&mut self, a: usize, b: usize) {
        let (a, b) = (self.find(a), self.find(b));
        if a != b {
            self.parent[a.max(b)] = a.min(b);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tracks(list: &[usize]) -> Scope {
        Scope::Tracks(list.iter().copied().collect())
    }

    fn source(kind: SourceKind, id: &str) -> SourceRef {
        SourceRef { kind, id: Some(id.to_owned()) }
    }

    fn claim(artist: &str, role: Role, instrument: Option<&str>, scope: Scope, kind: SourceKind) -> CreditClaim {
        let raw = format!("{}:{}", kind.as_str(), role.as_str());
        CreditClaim {
            artist: artist.to_owned(),
            credited_as: None,
            spec: RoleSpec { instrument: instrument.map(str::to_owned), ..RoleSpec::new(role, raw) },
            scope,
            source: source(kind, &format!("{}-1", kind.as_str())),
            confidence: 0.5,
        }
    }

    use Role::*;
    use SourceKind::*;

    #[test]
    fn cr007_release_and_tracks_keep_the_narrower_scope_and_both_sources() {
        // Discogs says producer on tracks 1–3, MusicBrainz says on the whole release.
        let merged = merge(vec![
            claim("godrich", Producer, None, Scope::Release, MusicBrainz),
            claim("godrich", Producer, None, tracks(&[0, 1, 2]), Discogs),
        ]);
        assert_eq!(merged.len(), 1);
        assert_eq!(merged[0].scope, tracks(&[0, 1, 2]));
        assert_eq!(merged[0].sources, [source(MusicBrainz, "musicbrainz-1"), source(Discogs, "discogs-1")]);
        assert_eq!(merged[0].role_raw, ["musicbrainz:producer", "discogs:producer"]);
    }

    #[test]
    fn cr007_per_recording_claims_count_as_one_claim_of_their_source() {
        // MusicBrainz: bass on each of four recordings; Discogs: bass on tracks 1–2.
        let mut claims: Vec<CreditClaim> =
            (0..4).map(|t| claim("mae", Performer, Some("bass guitar"), tracks(&[t]), MusicBrainz)).collect();
        claims.push(claim("mae", Performer, Some("bass guitar"), tracks(&[0, 1]), Discogs));
        let merged = merge(claims);
        assert_eq!(merged.len(), 1);
        assert_eq!(merged[0].scope, tracks(&[0, 1]));
        // One source that says both "whole release" and some tracks means the whole release.
        let merged = merge(vec![
            claim("a", Producer, None, tracks(&[2]), MusicBrainz),
            claim("a", Producer, None, Scope::Release, MusicBrainz),
            claim("a", Producer, None, tracks(&[1, 2]), Discogs),
        ]);
        assert_eq!(merged[0].scope, tracks(&[1, 2]));
    }

    #[test]
    fn subset_keeps_the_subset_and_partial_overlap_unites() {
        let subset = merge(vec![
            claim("a", Producer, None, tracks(&[0, 1, 2, 3]), MusicBrainz),
            claim("a", Producer, None, tracks(&[1, 2]), Discogs),
        ]);
        assert_eq!(subset[0].scope, tracks(&[1, 2]));

        let partial = merge(vec![
            claim("a", Producer, None, tracks(&[0, 1]), MusicBrainz),
            claim("a", Producer, None, tracks(&[1, 2]), Discogs),
        ]);
        assert_eq!(partial.len(), 1);
        assert_eq!(partial[0].scope, tracks(&[0, 1, 2]));

        let both_release = merge(vec![
            claim("a", Producer, None, Scope::Release, MusicBrainz),
            claim("a", Producer, None, Scope::Release, Discogs),
        ]);
        assert_eq!(both_release[0].scope, Scope::Release);
    }

    #[test]
    fn disjoint_tracks_stay_separate_unless_a_release_claim_joins_them() {
        let separate = merge(vec![
            claim("a", Producer, None, tracks(&[0]), MusicBrainz),
            claim("a", Producer, None, tracks(&[5]), Discogs),
        ]);
        assert_eq!(separate.len(), 2);

        let joined = merge(vec![
            claim("a", Producer, None, tracks(&[0]), Discogs),
            claim("a", Producer, None, tracks(&[5]), Discogs),
            claim("a", Producer, None, Scope::Release, MusicBrainz),
        ]);
        assert_eq!(joined.len(), 1);
        assert_eq!(joined[0].scope, tracks(&[0, 5]));
        assert_eq!(joined[0].sources.len(), 2);
    }

    #[test]
    fn different_instruments_artists_or_roles_are_not_merged() {
        let merged = merge(vec![
            claim("jonny", Performer, Some("guitar"), Scope::Release, MusicBrainz),
            claim("jonny", Performer, Some("piano"), Scope::Release, Discogs),
            claim("jonny", Performer, None, Scope::Release, Discogs),
            claim("thom", Performer, Some("guitar"), Scope::Release, Discogs),
            claim("jonny", Arranger, None, Scope::Release, Discogs),
        ]);
        assert_eq!(merged.len(), 5);
        let same = merge(vec![
            claim("jonny", Performer, Some("guitar"), Scope::Release, MusicBrainz),
            claim("jonny", Performer, Some("guitar"), tracks(&[3]), Discogs),
        ]);
        assert_eq!(same.len(), 1);
        assert_eq!(same[0].instrument.as_deref(), Some("guitar"));
    }

    #[test]
    fn cr008_tags_only_fill_roles_that_musicbrainz_and_discogs_lack() {
        let merged = merge(vec![
            claim("godrich", Producer, None, Scope::Release, MusicBrainz),
            // Dropped: MusicBrainz has producers, even though not this one.
            claim("someone", Producer, None, Scope::Release, Tags),
            claim("someone", MixingEngineer, None, Scope::Release, Discogs),
            // Dropped: Discogs has the role.
            claim("someone", MixingEngineer, None, Scope::Release, Tags),
            // Kept: no other source credits a composer.
            claim("thom", Composer, None, Scope::Release, Tags),
            // Kept: a user claim does not hide tags.
            claim("ed", Conductor, None, Scope::Release, User),
            claim("nick", Conductor, None, Scope::Release, Tags),
        ]);
        let summary: Vec<(&str, Role, Vec<SourceKind>)> =
            merged.iter().map(|m| (m.artist.as_str(), m.role, m.sources.iter().map(|s| s.kind).collect())).collect();
        assert_eq!(
            summary,
            [
                ("thom", Composer, vec![Tags]),
                ("ed", Conductor, vec![User]),
                ("nick", Conductor, vec![Tags]),
                ("godrich", Producer, vec![MusicBrainz]),
                ("someone", MixingEngineer, vec![Discogs]),
            ]
        );
    }

    #[test]
    fn attributes_are_united_and_confidence_is_the_maximum() {
        let mut first = claim("jon", RecordingEngineer, None, tracks(&[0, 1]), MusicBrainz);
        first.spec.attributes.insert(Attribute::Assistant);
        first.confidence = 0.9;
        let mut second = claim("jon", RecordingEngineer, None, tracks(&[1]), Discogs);
        second.spec.attributes.insert(Attribute::Additional);
        second.confidence = 0.7;
        let merged = merge(vec![first, second]);
        assert_eq!(merged[0].attributes, BTreeSet::from([Attribute::Additional, Attribute::Assistant]));
        assert_eq!(merged[0].confidence, 0.9);
    }

    #[test]
    fn credited_as_and_note_prefer_musicbrainz_then_discogs_then_tags() {
        let mut tags = claim("page", Performer, Some("guitar"), Scope::Release, Tags);
        tags.credited_as = Some("Tag Name".into());
        let mut discogs = claim("page", Performer, Some("guitar"), Scope::Release, Discogs);
        discogs.credited_as = Some("S. Flavius Mercurius".into());
        discogs.spec.note = Some("rhythm".into());
        let mut musicbrainz = claim("page", Performer, Some("guitar"), Scope::Release, MusicBrainz);
        musicbrainz.credited_as = Some("Jimmy Page".into());

        // Tags are dropped here (MusicBrainz has performers), so check the tags fallback separately.
        let merged = merge(vec![discogs.clone(), musicbrainz.clone()]);
        assert_eq!(merged[0].credited_as.as_deref(), Some("Jimmy Page"));
        assert_eq!(merged[0].note.as_deref(), Some("rhythm"));

        musicbrainz.credited_as = None;
        let merged = merge(vec![musicbrainz.clone(), discogs.clone()]);
        assert_eq!(merged[0].credited_as.as_deref(), Some("S. Flavius Mercurius"));

        let mut other_tags = tags.clone();
        other_tags.credited_as = None;
        let merged = merge(vec![other_tags, tags]);
        assert_eq!(merged[0].credited_as.as_deref(), Some("Tag Name"));

        let mut user = claim("page", Performer, Some("guitar"), Scope::Release, User);
        user.credited_as = Some("J. Page".into());
        let mut musicbrainz = claim("page", Performer, Some("guitar"), Scope::Release, MusicBrainz);
        musicbrainz.credited_as = Some("Jimmy Page".into());
        assert_eq!(merge(vec![musicbrainz, user])[0].credited_as.as_deref(), Some("J. Page"));
    }

    #[test]
    fn sources_and_raw_text_are_deduplicated_in_input_order() {
        let mut a = claim("x", Producer, None, tracks(&[0]), Discogs);
        a.spec.role_raw = "Producer".into();
        let mut b = claim("x", Producer, None, tracks(&[0, 1]), Discogs);
        b.spec.role_raw = "Producer".into();
        let c = claim("x", Producer, None, Scope::Release, MusicBrainz);
        let merged = merge(vec![a, b, c]);
        assert_eq!(merged.len(), 1);
        assert_eq!(merged[0].role_raw, ["Producer", "musicbrainz:producer"]);
        assert_eq!(merged[0].sources, [source(Discogs, "discogs-1"), source(MusicBrainz, "musicbrainz-1")]);
        // Discogs' two claims together cover tracks 0–1, narrower than MusicBrainz' whole release.
        assert_eq!(merged[0].scope, tracks(&[0, 1]));
    }

    #[test]
    fn output_is_ordered_by_category_role_then_first_appearance() {
        let merged = merge(vec![
            claim("e", MasteringEngineer, None, Scope::Release, MusicBrainz),
            claim("d", RecordingEngineer, None, Scope::Release, MusicBrainz),
            claim("c", Producer, None, Scope::Release, MusicBrainz),
            claim("b", Performer, Some("piano"), Scope::Release, MusicBrainz),
            claim("a", Performer, Some("guitar"), Scope::Release, MusicBrainz),
            claim("z", Writer, None, Scope::Release, MusicBrainz),
            claim("y", PrimaryArtist, None, Scope::Release, MusicBrainz),
            claim("w", Other, None, Scope::Release, Discogs),
        ]);
        let order: Vec<&str> = merged.iter().map(|m| m.artist.as_str()).collect();
        assert_eq!(order, ["y", "z", "b", "a", "c", "d", "e", "w"]);
    }

    #[test]
    fn empty_input() {
        assert!(merge(Vec::new()).is_empty());
    }

    #[test]
    fn serde_names() {
        assert_eq!(serde_json::to_string(&MusicBrainz).unwrap(), "\"musicbrainz\"");
        for kind in [MusicBrainz, Discogs, Tags, User] {
            assert_eq!(serde_json::to_string(&kind).unwrap(), format!("\"{}\"", kind.as_str()));
        }
        assert_eq!(serde_json::to_string(&Scope::Release).unwrap(), "\"release\"");
        assert_eq!(serde_json::to_string(&tracks(&[0, 2])).unwrap(), r#"{"tracks":[0,2]}"#);
    }

    #[test]
    fn scope_overlap() {
        assert!(Scope::Release.overlaps(&tracks(&[1])));
        assert!(tracks(&[1]).overlaps(&Scope::Release));
        assert!(tracks(&[1, 2]).overlaps(&tracks(&[2, 3])));
        assert!(!tracks(&[1]).overlaps(&tracks(&[2])));
    }
}
