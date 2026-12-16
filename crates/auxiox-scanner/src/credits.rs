//! Credits glue: claims from file tags (CR-009) and storing merged credits (CR-007,
//! docs/decisions/0005-credits-per-release.md). The metadata worker adds MusicBrainz and
//! Discogs claims to the same pipeline.
//!
//! A claim's `artist` is a target key: `artist:<id>`, `label:<id>` or `place:<id>`, so that
//! claims from different sources about the same entity merge.

use std::collections::{BTreeSet, HashMap};

use auxiox_core::tags::RawTags;
use auxiox_credits::{CreditClaim, MergedCredit, Role, Scope, SourceKind, SourceRef, merge, tag_credits};
use auxiox_db::credits::{NewCredit, note_unmapped_role, replace_release_credits};
use auxiox_db::library as lib;
use auxiox_db::metadata::{artist_id_by_name_key, upsert_instrument};
use auxiox_db::{Result, Tx};
use serde_json::json;

pub fn artist_target(id: &str) -> String {
    format!("artist:{id}")
}
pub fn label_target(id: &str) -> String {
    format!("label:{id}")
}
pub fn place_target(id: &str) -> String {
    format!("place:{id}")
}

/// One file of a release for tag claims: the index of its track in release order.
pub struct TagFile<'a> {
    pub track_index: usize,
    pub file_id: &'a str,
    pub tags: &'a RawTags,
}

/// Credits the tags of these files make (CR-009), with artists resolved by name.
pub async fn tag_claims(tx: &mut Tx, files: &[TagFile<'_>], now: i64) -> Result<Vec<CreditClaim>> {
    let mut ids: HashMap<String, String> = HashMap::new();
    let mut claims = Vec::new();
    for f in files {
        for tc in tag_credits(f.tags) {
            let id = match ids.get(&tc.name) {
                Some(id) => id.clone(),
                None => {
                    let id = match artist_id_by_name_key(tx, &tc.name).await? {
                        Some(id) => id,
                        None => lib::resolve_artist(tx, &tc.name, None, None, now).await?,
                    };
                    ids.insert(tc.name.clone(), id.clone());
                    id
                }
            };
            if tc.spec.role == Role::Other {
                note_unmapped_role(tx, "tags", &tc.spec.role_raw, &tc.name, now).await?;
            }
            claims.push(CreditClaim {
                artist: artist_target(&id),
                credited_as: Some(tc.name.clone()),
                spec: tc.spec,
                scope: Scope::Tracks(BTreeSet::from([f.track_index])),
                source: SourceRef { kind: SourceKind::Tags, id: Some(format!("file:{}", f.file_id)) },
                confidence: 0.6,
            });
        }
    }
    Ok(claims)
}

/// Facts a merged credit does not carry, keyed by [`credit_key`].
#[derive(Debug, Default)]
pub struct CreditExtras {
    /// When the work took place (MusicBrainz relationship begin/end).
    pub dates: HashMap<String, (Option<String>, Option<String>)>,
    /// CR-004: Discogs ranges that could not be resolved against the tracklist.
    pub unresolved: HashMap<String, String>,
}

/// Stable identity of a credit within its release: target, role and instrument.
pub fn credit_key(target: &str, role: Role, instrument: Option<&str>) -> String {
    format!("{target}|{}|{}", role.as_str(), instrument.unwrap_or("").to_lowercase())
}

fn origin_of(sources: &[SourceRef]) -> &'static str {
    // The most specific level any source made the claim at.
    let rank = |s: &SourceRef| {
        let id = s.id.as_deref().unwrap_or("");
        match id.split(':').next().unwrap_or("") {
            "work" => (0, "work"),
            "recording" => (1, "recording"),
            "track" | "file" => (2, "track"),
            "medium" => (3, "medium"),
            "release" => (4, "release"),
            "release_group" => (5, "release_group"),
            _ => (4, "release"),
        }
    };
    sources.iter().map(rank).min().map(|(_, o)| o).unwrap_or("release")
}

/// Merges claims and stores the result as the release's credits. `track_ids` are the
/// release's tracks in claim index order.
pub async fn store_claims(
    tx: &mut Tx,
    release_id: &str,
    claims: Vec<CreditClaim>,
    track_ids: &[String],
    extras: &CreditExtras,
) -> Result<usize> {
    let merged = combine_by_key(merge(claims));
    let mut out: Vec<NewCredit> = Vec::with_capacity(merged.len());
    let mut instruments: HashMap<String, String> = HashMap::new();
    for m in merged {
        out.push(to_new_credit(tx, m, track_ids, extras, &mut instruments).await?);
    }
    // Display order: category, role (both in their display order), then the first track it
    // covers (whole-release credits first). The sort is stable, so ties keep merge order.
    let position: HashMap<&str, usize> = track_ids.iter().enumerate().map(|(i, id)| (id.as_str(), i)).collect();
    out.sort_by_cached_key(|c| {
        let category = auxiox_credits::Category::parse(&c.category).map_or(usize::MAX, |c| c as usize);
        let role = auxiox_credits::Role::parse(&c.role).map_or(usize::MAX, |r| r as usize);
        let first = c.track_ids.iter().filter_map(|t| position.get(t.as_str()).copied()).min();
        (category, role, first)
    });
    let n = out.len();
    replace_release_credits(tx, release_id, &out).await?;
    Ok(n)
}

/// `merge` keeps claims on tracks that do not overlap apart (CR-007 needs overlapping scope
/// to call them the same); a release stores one row per target, role and instrument, with
/// all their tracks.
fn combine_by_key(merged: Vec<MergedCredit>) -> Vec<MergedCredit> {
    let mut out: Vec<MergedCredit> = Vec::with_capacity(merged.len());
    let mut index: HashMap<String, usize> = HashMap::new();
    for m in merged {
        let key = credit_key(&m.artist, m.role, m.instrument.as_deref());
        match index.get(&key) {
            None => {
                index.insert(key, out.len());
                out.push(m);
            }
            Some(&i) => {
                let o = &mut out[i];
                o.scope = match (&o.scope, &m.scope) {
                    (Scope::Tracks(a), Scope::Tracks(b)) => Scope::Tracks(a.union(b).copied().collect()),
                    _ => Scope::Release,
                };
                for s in m.sources {
                    if !o.sources.contains(&s) {
                        o.sources.push(s);
                    }
                }
                o.role_raw.extend(m.role_raw);
                o.attributes.extend(m.attributes);
                o.note = o.note.take().or(m.note);
                o.credited_as = o.credited_as.take().or(m.credited_as);
                o.confidence = o.confidence.max(m.confidence);
            }
        }
    }
    out
}

async fn to_new_credit(
    tx: &mut Tx,
    m: MergedCredit,
    track_ids: &[String],
    extras: &CreditExtras,
    instruments: &mut HashMap<String, String>,
) -> Result<NewCredit> {
    let (kind, id) = m.artist.split_once(':').unwrap_or(("artist", m.artist.as_str()));
    let key = credit_key(&m.artist, m.role, m.instrument.as_deref());
    let instrument_id = match &m.instrument {
        Some(name) => match instruments.get(name) {
            Some(id) => Some(id.clone()),
            None => {
                let id = upsert_instrument(tx, name, None).await?;
                instruments.insert(name.clone(), id.clone());
                Some(id)
            }
        },
        None => None,
    };
    let tracks: Vec<String> = match &m.scope {
        Scope::Release => Vec::new(),
        // A credit on every track of the release is shown like a release credit.
        Scope::Tracks(set) if set.len() >= track_ids.len() && (0..track_ids.len()).all(|i| set.contains(&i)) => {
            Vec::new()
        }
        Scope::Tracks(set) => set.iter().filter_map(|i| track_ids.get(*i).cloned()).collect(),
    };
    let sources: Vec<serde_json::Value> =
        m.sources.iter().map(|s| json!({ "source": s.kind.as_str(), "ref": s.id })).collect();
    let mut raws: Vec<&str> = Vec::new();
    for r in &m.role_raw {
        if !raws.contains(&r.as_str()) {
            raws.push(r);
        }
    }
    let (date_begin, date_end) = extras.dates.get(&key).cloned().unwrap_or_default();
    Ok(NewCredit {
        origin: origin_of(&m.sources).to_string(),
        artist_id: (kind == "artist").then(|| id.to_string()),
        label_id: (kind == "label").then(|| id.to_string()),
        place_id: (kind == "place").then(|| id.to_string()),
        credited_as: m.credited_as.clone(),
        role: m.role.as_str().to_string(),
        category: m.role.category().as_str().to_string(),
        role_raw: raws.join(" / "),
        instrument_id,
        instrument: m.instrument.clone(),
        attributes: m.attributes.iter().map(|a| a.as_str().to_string()).collect(),
        note: m.note.clone(),
        date_begin,
        date_end,
        unresolved_tracks: extras.unresolved.get(&key).cloned(),
        sources: serde_json::Value::Array(sources).to_string(),
        confidence: f64::from(m.confidence),
        track_ids: tracks,
        credit_key: key,
    })
}
