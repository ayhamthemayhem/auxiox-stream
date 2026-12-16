//! MusicBrainz relationships (CR-001): link type, attributes and target type mapped to normalised roles.

use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::sync::LazyLock;

use serde::Deserialize;

use crate::data::{MUSICBRAINZ_TOML, insert_unique, norm_key, parse_attribute, parse_role_name};
use crate::role::{Attribute, Role, RoleSpec};

/// CR-001. A MusicBrainz relationship: `link_type` is the JSON `type` (e.g. "producer", "instrument", "vocal",
/// "mix", "mastering", "recording", "engineer", "writer", "recorded at", …); `attributes` is the JSON `attributes`
/// array (e.g. ["assistant"], ["executive"], ["lead vocals"], ["guest", "bass guitar"]); `target` is the JSON
/// `target-type` ("artist", "place", "label", "url", "work", …). Returns `None` for relationships that are not
/// credits (url links, "cover", "included in", "single from", "performance" (recording→work), "mashes up",
/// streaming, …). A relationship naming several instruments yields its first; see [`musicbrainz_roles`] for all.
pub fn musicbrainz_role(link_type: &str, attributes: &[String], target: &str) -> Option<RoleSpec> {
    musicbrainz_roles(link_type, attributes, target).into_iter().next()
}

/// Like [`musicbrainz_role`], but an "instrument" or "vocal" relationship that names several instruments
/// (["guitar", "bass guitar"]) gives one claim per instrument, since credits merge per instrument (CR-007).
/// Empty for relationships that are not credits.
pub fn musicbrainz_roles(link_type: &str, attributes: &[String], target: &str) -> Vec<RoleSpec> {
    let tables = &*TABLES;
    let link = norm_key(link_type);
    if !tables.credit_targets.contains(&norm_key(target)) || tables.ignore.contains(&link) {
        return Vec::new();
    }
    let mut role = tables.types.get(&link).copied().unwrap_or(Role::Other);
    let mut flags = BTreeSet::new();
    let mut rest = Vec::new();
    for attribute in attributes {
        let key = norm_key(attribute);
        if key.is_empty() || tables.ignore_attributes.contains(&key) {
            continue;
        }
        if let Some(&refined) = tables.refine.get(&(link.clone(), key.clone())) {
            role = refined;
        } else if let Some(&flag) = tables.attributes.get(&key) {
            flags.insert(flag);
        } else {
            rest.push(attribute.trim().to_lowercase());
        }
    }
    let role_raw = if attributes.is_empty() {
        format!("mb:{link_type}")
    } else {
        format!("mb:{link_type}[{}]", attributes.join(", "))
    };
    let base = RoleSpec { role, instrument: None, attributes: flags, note: None, role_raw };
    if rest.is_empty() {
        return vec![base];
    }
    if tables.instrument_types.contains(&link) {
        return rest.into_iter().map(|instrument| RoleSpec { instrument: Some(instrument), ..base.clone() }).collect();
    }
    vec![RoleSpec { note: Some(rest.join(", ")), ..base }]
}

// --- data/musicbrainz.toml ---

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct MusicBrainzFile {
    credit_targets: Vec<String>,
    ignore: Vec<String>,
    instrument_types: Vec<String>,
    ignore_attributes: Vec<String>,
    attributes: BTreeMap<String, String>,
    types: BTreeMap<String, String>,
    refine: BTreeMap<String, BTreeMap<String, String>>,
}

/// The MusicBrainz tables with every key normalised by [`norm_key`] and every name checked.
#[derive(Debug)]
pub(crate) struct Tables {
    credit_targets: HashSet<String>,
    ignore: HashSet<String>,
    instrument_types: HashSet<String>,
    ignore_attributes: HashSet<String>,
    attributes: HashMap<String, Attribute>,
    types: HashMap<String, Role>,
    refine: HashMap<(String, String), Role>,
}

static TABLES: LazyLock<Tables> =
    LazyLock::new(|| Tables::parse(MUSICBRAINZ_TOML).unwrap_or_else(|e| panic!("data/musicbrainz.toml: {e}")));

impl Tables {
    pub(crate) fn parse(text: &str) -> Result<Tables, String> {
        let file: MusicBrainzFile = toml::from_str(text).map_err(|e| e.to_string())?;
        let set = |list: &[String]| list.iter().map(|s| norm_key(s)).collect::<HashSet<_>>();
        let mut tables = Tables {
            credit_targets: set(&file.credit_targets),
            ignore: set(&file.ignore),
            instrument_types: set(&file.instrument_types),
            ignore_attributes: set(&file.ignore_attributes),
            attributes: HashMap::new(),
            types: HashMap::new(),
            refine: HashMap::new(),
        };
        for (name, attribute) in &file.attributes {
            insert_unique(&mut tables.attributes, norm_key(name), parse_attribute(attribute)?, name)?;
        }
        for (link, role) in &file.types {
            if tables.ignore.contains(&norm_key(link)) {
                return Err(format!("{link:?} is both mapped and ignored"));
            }
            insert_unique(&mut tables.types, norm_key(link), parse_role_name(role)?, link)?;
        }
        for (link, attributes) in &file.refine {
            if !tables.types.contains_key(&norm_key(link)) {
                return Err(format!("refine.{link:?} refines a type that is not mapped"));
            }
            for (attribute, role) in attributes {
                insert_unique(
                    &mut tables.refine,
                    (norm_key(link), norm_key(attribute)),
                    parse_role_name(role)?,
                    attribute,
                )?;
            }
        }
        Ok(tables)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn mb(link_type: &str, attributes: &[&str], target: &str) -> Option<RoleSpec> {
        let attributes: Vec<String> = attributes.iter().map(|a| a.to_string()).collect();
        musicbrainz_role(link_type, &attributes, target)
    }

    fn role(link_type: &str, attributes: &[&str], target: &str) -> Role {
        mb(link_type, attributes, target).unwrap_or_else(|| panic!("{link_type} is not a credit")).role
    }

    fn attrs(list: &[Attribute]) -> BTreeSet<Attribute> {
        list.iter().copied().collect()
    }

    #[test]
    fn data_file_parses_and_names_valid_roles() {
        let tables = Tables::parse(MUSICBRAINZ_TOML).unwrap();
        assert!(tables.types.len() > 40);
        let file: MusicBrainzFile = toml::from_str(MUSICBRAINZ_TOML).unwrap();
        for link in file.types.keys() {
            let spec = mb(link, &[], "artist").unwrap();
            assert_eq!(Role::parse(&file.types[link]), Some(spec.role), "{link}");
        }
        assert!(
            Tables::parse(&MUSICBRAINZ_TOML.replace("\"writer\" = \"writer\"", "\"writer\" = \"scribe\"")).is_err()
        );
    }

    // Every link type in the sample release lookup (OK Computer, 2 × 12" vinyl).

    #[test]
    fn sample_release_relationships() {
        assert_eq!(role("conductor", &[], "artist"), Role::Conductor);
        assert_eq!(role("design/illustration", &[], "artist"), Role::Design);
        assert_eq!(role("mastering", &[], "artist"), Role::MasteringEngineer);
        assert_eq!(role("producer", &[], "artist"), Role::Producer);
        assert_eq!(role("published", &[], "label"), Role::Publisher);

        let strings = mb("instrument arranger", &["strings"], "artist").unwrap();
        assert_eq!(strings.role, Role::Arranger);
        assert_eq!(strings.instrument, None);
        assert_eq!(strings.note.as_deref(), Some("strings"));
        assert_eq!(strings.role_raw, "mb:instrument arranger[strings]");

        assert_eq!(mb("amazon asin", &[], "url"), None);
        assert_eq!(mb("discogs", &[], "url"), None);
    }

    #[test]
    fn sample_recording_relationships() {
        let assistant = mb("engineer", &["assistant"], "artist").unwrap();
        assert_eq!(assistant.role, Role::RecordingEngineer);
        assert_eq!(assistant.attributes, attrs(&[Attribute::Assistant]));
        assert_eq!(assistant.role_raw, "mb:engineer[assistant]");

        for instrument in [
            "percussion",
            "bass guitar",
            "bass synthesizer",
            "mellotron",
            "organ",
            "piano",
            "glockenspiel",
            "guitar",
            "keyboard",
            "effects",
            "drums (drum set)",
        ] {
            let spec = mb("instrument", &[instrument], "artist").unwrap();
            assert_eq!(spec.role, Role::Performer);
            assert_eq!(spec.instrument.as_deref(), Some(instrument));
            assert!(spec.attributes.is_empty());
        }

        let background = mb("vocal", &["background vocals"], "artist").unwrap();
        assert_eq!((background.role, background.instrument.as_deref()), (Role::Vocals, Some("background vocals")));
        let vocal = mb("vocal", &[], "artist").unwrap();
        assert_eq!((vocal.role, vocal.instrument), (Role::Vocals, None));
        assert_eq!(vocal.role_raw, "mb:vocal");

        assert_eq!(role("editor", &[], "artist"), Role::AudioEditing);
        assert_eq!(role("mix", &[], "artist"), Role::MixingEngineer);
        assert_eq!(role("programming", &[], "artist"), Role::Programming);
        assert_eq!(role("recording", &[], "artist"), Role::RecordingEngineer);
        assert_eq!(role("phonographic copyright", &[], "label"), Role::PhonographicCopyright);

        // Links to other recordings, works and urls are not credits.
        for (link, target) in [
            ("edit", "recording"),
            ("mashes up", "recording"),
            ("music video", "recording"),
            ("remix", "recording"),
            ("samples material", "recording"),
            ("performance", "work"),
            ("free streaming", "url"),
            ("purchase for download", "url"),
            ("streaming", "url"),
        ] {
            assert_eq!(mb(link, &[], target), None, "{link}");
        }
    }

    #[test]
    fn sample_work_and_release_group_relationships() {
        assert_eq!(role("writer", &[], "artist"), Role::Writer);
        assert_eq!(role("publishing", &[], "label"), Role::Publisher);
        let sub = mb("publishing", &["sub"], "label").unwrap();
        assert_eq!(sub.note.as_deref(), Some("sub"));

        for (link, target) in [
            ("arrangement", "work"),
            ("other version", "work"),
            ("parts", "work"),
            ("lyrics", "url"),
            ("wikidata", "url"),
            ("cover", "release_group"),
            ("included in", "release_group"),
            ("single from", "release_group"),
            ("allmusic", "url"),
        ] {
            assert_eq!(mb(link, &[], target), None, "{link}");
        }
        // An artist target, but a dedication rather than a credit.
        assert_eq!(mb("dedicated to", &[], "artist"), None);
        // Non-credit types stay ignored even with a credit target type.
        assert_eq!(mb("cover", &[], "artist"), None);
    }

    #[test]
    fn listed_link_types() {
        let cases = [
            ("composer", Role::Composer),
            ("lyricist", Role::Lyricist),
            ("arranger", Role::Arranger),
            ("vocal arranger", Role::Arranger),
            ("orchestrator", Role::Orchestrator),
            ("remixer", Role::Remixer),
            ("mix-DJ", Role::DjMix),
            ("photography", Role::Photography),
            ("art direction", Role::ArtDirection),
            ("liner notes", Role::LinerNotes),
            ("copyright", Role::Copyright),
            ("performer", Role::Performer),
            ("performing orchestra", Role::Orchestra),
            ("chorus master", Role::ChorusMaster),
            ("concertmaster", Role::Concertmaster),
        ];
        for (link, expected) in cases {
            assert_eq!(role(link, &[], "artist"), expected, "{link}");
        }
        assert_eq!(role("recorded at", &[], "place"), Role::RecordedAt);
        assert_eq!(role("mixed at", &[], "place"), Role::MixedAt);
        assert_eq!(role("mastered at", &[], "place"), Role::MasteredAt);
        assert_eq!(role("edited at", &[], "place"), Role::EditedAt);
    }

    #[test]
    fn attributes_refine_and_qualify() {
        let executive = mb("producer", &["executive"], "artist").unwrap();
        assert_eq!(executive.role, Role::ExecutiveProducer);
        assert!(executive.attributes.is_empty());

        let co = mb("producer", &["co"], "artist").unwrap();
        assert_eq!((co.role, co.attributes.clone()), (Role::Producer, attrs(&[Attribute::Co])));

        let lead = mb("vocal", &["lead vocals"], "artist").unwrap();
        assert_eq!(lead.instrument.as_deref(), Some("lead vocals"));

        let guest = mb("instrument", &["guest", "bass guitar"], "artist").unwrap();
        assert_eq!(guest.instrument.as_deref(), Some("bass guitar"));
        assert_eq!(guest.attributes, attrs(&[Attribute::Guest]));
        assert_eq!(guest.role_raw, "mb:instrument[guest, bass guitar]");

        let additional = mb("engineer", &["additional"], "artist").unwrap();
        assert_eq!(additional.attributes, attrs(&[Attribute::Additional]));

        // A free-text task attribute carries no value here and is dropped.
        let task = mb("engineer", &["task"], "artist").unwrap();
        assert_eq!((task.note, task.attributes.len()), (None, 0));
    }

    #[test]
    fn several_instruments_give_one_claim_each() {
        let attributes = vec!["solo".to_string(), "guitar".to_string(), "Bass Guitar".to_string()];
        let specs = musicbrainz_roles("instrument", &attributes, "artist");
        let instruments: Vec<_> = specs.iter().map(|s| s.instrument.as_deref()).collect();
        assert_eq!(instruments, [Some("guitar"), Some("bass guitar")]);
        assert!(specs.iter().all(|s| s.attributes == attrs(&[Attribute::Solo])));
        assert_eq!(
            musicbrainz_role("instrument", &attributes, "artist").unwrap().instrument.as_deref(),
            Some("guitar")
        );
    }

    #[test]
    fn unknown_credit_types_map_to_other_with_raw_text() {
        let spec = mb("booklet editor", &[], "artist").unwrap();
        assert_eq!(spec.role, Role::Other);
        assert_eq!(spec.role_raw, "mb:booklet editor");
        assert_eq!(mb("booklet editor", &[], "url"), None);
    }

    #[test]
    fn matching_ignores_case() {
        assert_eq!(role("Producer", &["Executive"], "Artist"), Role::ExecutiveProducer);
        assert_eq!(role("MIX-DJ", &[], "artist"), Role::DjMix);
    }
}
