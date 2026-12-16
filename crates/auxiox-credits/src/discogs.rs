//! Discogs credits: role strings (CR-003), track ranges (CR-004) and artist name suffixes (CR-005).

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::sync::LazyLock;

use serde::{Deserialize, Serialize};

use crate::data::{DISCOGS_TOML, insert_unique, norm_key, parse_attribute, parse_role_name};
use crate::role::{Attribute, Role, RoleSpec};

/// CR-003. One Discogs role string may hold several roles ("Producer, Mixed By"). Unknown roles map to
/// [`Role::Other`] with `role_raw` kept. Brackets may contain several comma-separated qualifiers
/// ("Guitar [Acoustic, 12-String]"); commas inside brackets do not split roles. Each claim's `role_raw` is its own
/// part of the string, brackets included ("Bass Guitar [Fretless]").
pub fn discogs_roles(raw: &str) -> Vec<RoleSpec> {
    split_roles(raw).into_iter().map(parse_role).collect()
}

/// Why a Discogs `tracks` string could not be resolved against the tracklist.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, thiserror::Error)]
#[serde(rename_all = "snake_case")]
pub enum RangeError {
    #[error("the track range is empty")]
    Empty,
    #[error("track range part {0:?} does not match the tracklist")]
    Unresolved(String),
}

/// CR-004. A Discogs `tracks` string ("1 to 3", "1-3", "A1 to A3, B2", "1.1 to 1.5", "CD1-1 to CD1-4") resolved
/// against the release's tracklist positions as Discogs prints them, in tracklist order. Returns the indices into
/// `positions`. A part that equals a position exactly is that single track (a Discogs position can itself be "1-3",
/// meaning disc 1 track 3); otherwise "X to Y" / "X-Y" is the inclusive span between the two positions in tracklist
/// order. Matching is case-insensitive and ignores surrounding spaces. Any part that cannot be resolved, including a
/// span that runs backwards, makes the whole call return `Err` (the caller then keeps the credit at release level
/// with a flag). Blank positions (headings) are never part of a span.
pub fn resolve_track_range(raw: &str, positions: &[&str]) -> Result<BTreeSet<usize>, RangeError> {
    let keys: Vec<String> = positions.iter().map(|position| position_key(position)).collect();
    let mut tracks = BTreeSet::new();
    let mut parts = 0;
    for part in raw.split([',', ';', '&']).map(str::trim).filter(|part| !part.is_empty()) {
        parts += 1;
        let found = resolve_part(part, &keys).ok_or_else(|| RangeError::Unresolved(part.to_owned()))?;
        tracks.extend(found);
    }
    if parts == 0 {
        return Err(RangeError::Empty);
    }
    Ok(tracks)
}

/// CR-005. "Prince (2)" → "Prince". Only a trailing " (<digits>)" is removed.
pub fn strip_discogs_suffix(name: &str) -> &str {
    let Some((base, digits)) = name.strip_suffix(')').and_then(|inner| inner.rsplit_once(" (")) else {
        return name;
    };
    let base = base.trim_end();
    if digits.is_empty() || !digits.bytes().all(|b| b.is_ascii_digit()) || base.is_empty() {
        return name;
    }
    base
}

// --- role strings ---

/// Splits on commas that are not inside brackets or parentheses.
fn split_roles(raw: &str) -> Vec<&str> {
    let mut parts = Vec::new();
    let mut depth = 0u32;
    let mut start = 0;
    for (i, c) in raw.char_indices() {
        match c {
            '[' | '(' => depth += 1,
            ']' | ')' => depth = depth.saturating_sub(1),
            ',' if depth == 0 => {
                parts.push(&raw[start..i]);
                start = i + 1;
            }
            _ => {}
        }
    }
    parts.push(&raw[start..]);
    parts.into_iter().map(str::trim).filter(|part| !part.is_empty()).collect()
}

/// "Guitar [Acoustic, 12-String]" → ("Guitar ", ["Acoustic", "12-String"]).
fn split_qualifiers(part: &str) -> (String, Vec<&str>) {
    let mut phrase = String::new();
    let mut qualifiers = Vec::new();
    let mut rest = part;
    while let Some(open) = rest.find('[') {
        phrase.push_str(&rest[..open]);
        let inside = &rest[open + 1..];
        let close = inside.find(']').unwrap_or(inside.len());
        qualifiers.extend(inside[..close].split(',').map(str::trim).filter(|q| !q.is_empty()));
        rest = inside.get(close + 1..).unwrap_or("");
    }
    phrase.push_str(rest);
    (phrase, qualifiers)
}

fn parse_role(part: &str) -> RoleSpec {
    let tables = &*TABLES;
    let (phrase, qualifiers) = split_qualifiers(part);
    let mut spec = RoleSpec::new(Role::Other, part);
    let mut notes = Vec::new();
    if let Some(mapping) = tables.phrases.get(&norm_key(&phrase)) {
        spec.role = mapping.role;
        spec.instrument.clone_from(&mapping.instrument);
        spec.attributes.extend(mapping.attributes.iter().copied());
        notes.extend(mapping.note.clone());
    }
    for qualifier in qualifiers {
        let key = norm_key(qualifier);
        if let Some(&role) = tables.role_qualifiers.get(&(spec.role, key.clone())) {
            spec.role = role;
            continue;
        }
        // A vocals credit without a voice type is refined under the key "vocals".
        let base = norm_key(spec.instrument.as_deref().unwrap_or(spec.role.as_str()));
        if let Some(instrument) = tables.instrument_qualifiers.get(&(base, key.clone())) {
            spec.instrument = Some(instrument.clone());
            continue;
        }
        if spec.role == Role::Performer
            && spec.instrument.is_none()
            && let Some(instrument) = tables.instruments.get(&key)
        {
            spec.instrument = Some(instrument.clone());
            continue;
        }
        if let Some(&attribute) = tables.attributes.get(&key) {
            spec.attributes.insert(attribute);
            continue;
        }
        notes.push(qualifier.to_lowercase());
    }
    if !notes.is_empty() {
        spec.note = Some(notes.join(", "));
    }
    spec
}

// --- track ranges ---

fn position_key(position: &str) -> String {
    position.split_whitespace().collect::<Vec<_>>().join(" ").to_lowercase()
}

fn resolve_part(part: &str, keys: &[String]) -> Option<Vec<usize>> {
    let key = position_key(part);
    if let Some(index) = keys.iter().position(|k| *k == key) {
        return Some(vec![index]);
    }
    if let Some((from, to)) = key.split_once(" to ") {
        return span(keys, from.trim(), to.trim());
    }
    // Positions may contain hyphens themselves ("CD1-1-CD1-4"), so try every dash as the separator.
    key.char_indices()
        .filter(|&(_, c)| matches!(c, '-' | '\u{2013}' | '\u{2014}'))
        .find_map(|(i, c)| span(keys, key[..i].trim(), key[i + c.len_utf8()..].trim()))
}

fn span(keys: &[String], from: &str, to: &str) -> Option<Vec<usize>> {
    if from.is_empty() || to.is_empty() {
        return None;
    }
    let start = keys.iter().position(|k| k == from)?;
    let end = start + keys[start..].iter().position(|k| k == to)?;
    Some((start..=end).filter(|&i| !keys[i].is_empty()).collect())
}

// --- data/discogs.toml ---

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct DiscogsFile {
    attributes: BTreeMap<String, String>,
    roles: BTreeMap<String, RoleEntry>,
    instruments: BTreeMap<String, String>,
    voices: BTreeMap<String, String>,
    role_qualifiers: BTreeMap<String, BTreeMap<String, String>>,
    instrument_qualifiers: BTreeMap<String, BTreeMap<String, String>>,
}

#[derive(Deserialize)]
#[serde(untagged)]
enum RoleEntry {
    Role(String),
    Detailed(DetailedEntry),
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct DetailedEntry {
    role: String,
    instrument: Option<String>,
    #[serde(default)]
    attributes: Vec<String>,
    note: Option<String>,
}

#[derive(Debug)]
struct Mapping {
    role: Role,
    instrument: Option<String>,
    attributes: Vec<Attribute>,
    note: Option<String>,
}

impl Mapping {
    fn plain(role: Role, instrument: Option<String>) -> Mapping {
        Mapping { role, instrument, attributes: Vec::new(), note: None }
    }
}

/// The Discogs tables with every key normalised by [`norm_key`] and every name checked.
#[derive(Debug)]
pub(crate) struct Tables {
    phrases: HashMap<String, Mapping>,
    instruments: HashMap<String, String>,
    attributes: HashMap<String, Attribute>,
    role_qualifiers: HashMap<(Role, String), Role>,
    instrument_qualifiers: HashMap<(String, String), String>,
}

static TABLES: LazyLock<Tables> =
    LazyLock::new(|| Tables::parse(DISCOGS_TOML).unwrap_or_else(|e| panic!("data/discogs.toml: {e}")));

impl Tables {
    pub(crate) fn parse(text: &str) -> Result<Tables, String> {
        let file: DiscogsFile = toml::from_str(text).map_err(|e| e.to_string())?;
        let mut tables = Tables {
            phrases: HashMap::new(),
            instruments: HashMap::new(),
            attributes: HashMap::new(),
            role_qualifiers: HashMap::new(),
            instrument_qualifiers: HashMap::new(),
        };
        for (qualifier, attribute) in &file.attributes {
            insert_unique(&mut tables.attributes, norm_key(qualifier), parse_attribute(attribute)?, qualifier)?;
        }
        for (phrase, entry) in &file.roles {
            let mapping = match entry {
                RoleEntry::Role(role) => Mapping::plain(parse_role_name(role)?, None),
                RoleEntry::Detailed(detailed) => Mapping {
                    role: parse_role_name(&detailed.role)?,
                    instrument: detailed.instrument.as_deref().map(canonical_name).transpose()?,
                    attributes: detailed.attributes.iter().map(|a| parse_attribute(a)).collect::<Result<_, _>>()?,
                    note: detailed.note.clone(),
                },
            };
            insert_unique(&mut tables.phrases, norm_key(phrase), mapping, phrase)?;
        }
        for (phrase, instrument) in &file.instruments {
            let instrument = canonical_name(instrument)?;
            let mapping = Mapping::plain(Role::Performer, Some(instrument.clone()));
            insert_unique(&mut tables.phrases, norm_key(phrase), mapping, phrase)?;
            tables.instruments.insert(norm_key(phrase), instrument);
        }
        for (phrase, voice) in &file.voices {
            let mapping = Mapping::plain(Role::Vocals, Some(canonical_name(voice)?));
            insert_unique(&mut tables.phrases, norm_key(phrase), mapping, phrase)?;
        }
        for (role, qualifiers) in &file.role_qualifiers {
            let role = parse_role_name(role)?;
            for (qualifier, to) in qualifiers {
                insert_unique(
                    &mut tables.role_qualifiers,
                    (role, norm_key(qualifier)),
                    parse_role_name(to)?,
                    qualifier,
                )?;
            }
        }
        for (base, qualifiers) in &file.instrument_qualifiers {
            for (qualifier, to) in qualifiers {
                let key = (norm_key(base), norm_key(qualifier));
                insert_unique(&mut tables.instrument_qualifiers, key, canonical_name(to)?, qualifier)?;
            }
        }
        Ok(tables)
    }
}

/// Instrument and voice names are stored exactly as credits carry them: lower case and trimmed.
fn canonical_name(name: &str) -> Result<String, String> {
    if name.is_empty() || name != name.trim() || name != name.to_lowercase() {
        return Err(format!("instrument {name:?} must be non-empty, trimmed and lower case"));
    }
    Ok(name.to_owned())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::role::Category;

    fn one(raw: &str) -> RoleSpec {
        let specs = discogs_roles(raw);
        assert_eq!(specs.len(), 1, "{raw:?} gave {specs:?}");
        specs.into_iter().next().unwrap()
    }

    fn attrs(list: &[Attribute]) -> BTreeSet<Attribute> {
        list.iter().copied().collect()
    }

    #[test]
    fn data_file_parses_and_names_valid_roles() {
        let tables = Tables::parse(DISCOGS_TOML).unwrap();
        assert!(tables.phrases.len() > 150);
        assert!(tables.phrases.values().all(|m| Role::all().contains(&m.role)));
        // Every phrase in the file reaches a real role, not `other`.
        let file: DiscogsFile = toml::from_str(DISCOGS_TOML).unwrap();
        for phrase in file.roles.keys().chain(file.instruments.keys()).chain(file.voices.keys()) {
            let spec = one(phrase);
            assert_ne!(spec.role, Role::Other, "{phrase}");
        }
    }

    #[test]
    fn bad_data_is_rejected() {
        // A data file with `body` under `table` and every other table empty.
        let file = |table: &str, body: &str| {
            ["attributes", "roles", "instruments", "voices", "role_qualifiers", "instrument_qualifiers"]
                .iter()
                .map(|name| if *name == table { format!("[{name}]\n{body}\n") } else { format!("[{name}]\n") })
                .collect::<String>()
        };
        assert!(Tables::parse(&file("roles", "")).is_ok());
        let duplicate = Tables::parse(&file("attributes", "\"Co\" = \"co\"\n\"Co-\" = \"co\"")).unwrap_err();
        assert!(duplicate.contains("duplicates"), "{duplicate}");
        let unknown = Tables::parse(&file("roles", "\"Foo\" = \"foo\"")).unwrap_err();
        assert!(unknown.contains("unknown role"), "{unknown}");
        assert!(Tables::parse(&file("instruments", "\"Foo\" = \"Foo\"")).is_err());
        assert!(Tables::parse(&file("roles", "\"Foo\" = { role = \"design\", colour = \"red\" }")).is_err());
    }

    // CR-003 examples, exactly as written in the spec.

    #[test]
    fn cr003_bass_guitar_fretless() {
        let spec = one("Bass Guitar [Fretless]");
        assert_eq!(spec.role, Role::Performer);
        assert_eq!(spec.instrument.as_deref(), Some("fretless bass"));
        assert!(spec.attributes.is_empty());
        assert_eq!(spec.note, None);
        assert_eq!(spec.role_raw, "Bass Guitar [Fretless]");
    }

    #[test]
    fn cr003_producer_mixed_by_is_two_credits() {
        let specs = discogs_roles("Producer, Mixed By");
        let roles: Vec<Role> = specs.iter().map(|s| s.role).collect();
        assert_eq!(roles, [Role::Producer, Role::MixingEngineer]);
        assert_eq!(specs[0].role_raw, "Producer");
        assert_eq!(specs[1].role_raw, "Mixed By");
    }

    #[test]
    fn cr003_vocals_backing() {
        let spec = one("Vocals [Backing]");
        assert_eq!(spec.role, Role::Vocals);
        assert_eq!(spec.role.category(), Category::Performance);
        assert_eq!(spec.instrument.as_deref(), Some("background vocals"));
        assert_eq!(spec.note, None);
    }

    #[test]
    fn cr003_written_by() {
        assert_eq!(one("Written-By").role, Role::Writer);
    }

    #[test]
    fn cr003_engineer_assistant() {
        let spec = one("Engineer [Assistant]");
        assert_eq!(spec.role, Role::RecordingEngineer);
        assert_eq!(spec.attributes, attrs(&[Attribute::Assistant]));
    }

    #[test]
    fn cr003_co_producer() {
        let spec = one("Co-producer");
        assert_eq!(spec.role, Role::Producer);
        assert_eq!(spec.attributes, attrs(&[Attribute::Co]));
    }

    #[test]
    fn cr003_mastered_by() {
        assert_eq!(one("Mastered By").role, Role::MasteringEngineer);
    }

    #[test]
    fn cr003_photography_by_cover() {
        let spec = one("Photography By [Cover]");
        assert_eq!(spec.role, Role::Photography);
        assert_eq!(spec.note.as_deref(), Some("cover"));
        assert!(spec.attributes.is_empty());
    }

    #[test]
    fn cr003_unknown_role_is_other_with_raw_text() {
        let spec = one("Tea Boy [Night Shift]");
        assert_eq!(spec.role, Role::Other);
        assert_eq!(spec.role_raw, "Tea Boy [Night Shift]");
        assert_eq!(spec.note.as_deref(), Some("night shift"));
    }

    // Further cases from the mapping tables.

    #[test]
    fn several_qualifiers_in_one_bracket_do_not_split_roles() {
        let spec = one("Guitar [Acoustic, 12-String]");
        assert_eq!(spec.role, Role::Performer);
        assert_eq!(spec.instrument.as_deref(), Some("acoustic guitar"));
        assert_eq!(spec.note.as_deref(), Some("12-string"));

        let specs = discogs_roles("Guitar [Acoustic, 12-String], Vocals [Backing], Arranged By [Strings]");
        assert_eq!(specs.len(), 3);
        assert_eq!(specs[0].role_raw, "Guitar [Acoustic, 12-String]");
        assert_eq!(specs[1].instrument.as_deref(), Some("background vocals"));
        assert_eq!(specs[2].role, Role::Arranger);
        assert_eq!(specs[2].note.as_deref(), Some("strings"));
    }

    #[test]
    fn instrument_qualifiers() {
        assert_eq!(one("Guitar [12-String]").instrument.as_deref(), Some("twelve-string guitar"));
        assert_eq!(one("Guitar [Electric]").instrument.as_deref(), Some("electric guitar"));
        assert_eq!(one("Guitar [Slide]").instrument.as_deref(), Some("slide guitar"));
        assert_eq!(one("Bass [Upright]").instrument.as_deref(), Some("double bass"));
        assert_eq!(one("Bass [Fretless]").instrument.as_deref(), Some("fretless bass"));
        assert_eq!(one("Saxophone [Tenor]").instrument.as_deref(), Some("tenor saxophone"));
        assert_eq!(one("Drums").instrument.as_deref(), Some("drums (drum set)"));
        assert_eq!(one("Keyboards").instrument.as_deref(), Some("keyboard"));
        assert_eq!(one("Performer [Guitar, Acoustic]").instrument.as_deref(), Some("acoustic guitar"));

        let lead = one("Guitar [Lead]");
        assert_eq!(lead.instrument.as_deref(), Some("guitar"));
        assert_eq!(lead.attributes, attrs(&[Attribute::Lead]));
    }

    #[test]
    fn voices() {
        let lead = one("Vocals [Lead]");
        assert_eq!((lead.role, lead.instrument.as_deref()), (Role::Vocals, Some("lead vocals")));
        assert!(lead.attributes.is_empty());
        assert_eq!(one("Lead Vocals").instrument.as_deref(), Some("lead vocals"));
        assert_eq!(one("Backing Vocals").instrument.as_deref(), Some("background vocals"));
        assert_eq!(one("Choir").instrument.as_deref(), Some("choir vocals"));
        let plain = one("Vocals");
        assert_eq!((plain.role, plain.instrument), (Role::Vocals, None));
        let additional = one("Backing Vocals [Additional]");
        assert_eq!(additional.instrument.as_deref(), Some("background vocals"));
        assert_eq!(additional.attributes, attrs(&[Attribute::Additional]));
    }

    #[test]
    fn role_qualifiers() {
        let executive = one("Producer [Executive]");
        assert_eq!(executive.role, Role::ExecutiveProducer);
        assert!(executive.attributes.is_empty());
        assert_eq!(one("Executive-Producer").role, Role::ExecutiveProducer);
        assert_eq!(one("Executive Producer").role, Role::ExecutiveProducer);
        assert_eq!(one("Engineer [Mix]").role, Role::MixingEngineer);
        let mastering = one("Engineer [Mastering, Assistant]");
        assert_eq!(mastering.role, Role::MasteringEngineer);
        assert_eq!(mastering.attributes, attrs(&[Attribute::Assistant]));
        assert_eq!(one("Producer [Co-]").attributes, attrs(&[Attribute::Co]));
    }

    #[test]
    fn phrase_matching_ignores_case_hyphens_and_spacing() {
        assert_eq!(one("mixed by").role, Role::MixingEngineer);
        assert_eq!(one("Written By").role, Role::Writer);
        assert_eq!(one("  Lyrics   By ").role, Role::Lyricist);
        assert_eq!(one("CO-PRODUCER").attributes, attrs(&[Attribute::Co]));
    }

    #[test]
    fn other_listed_roles() {
        let cases = [
            ("Featuring", Role::FeaturedArtist),
            ("Remix", Role::Remixer),
            ("DJ Mix", Role::DjMix),
            ("Music By", Role::Composer),
            ("Words By", Role::Lyricist),
            ("Orchestrated By", Role::Orchestrator),
            ("Conductor", Role::Conductor),
            ("Orchestra", Role::Orchestra),
            ("Remastered By", Role::Remastering),
            ("Lacquer Cut By", Role::LacquerCut),
            ("Recorded By", Role::RecordingEngineer),
            ("Programmed By", Role::Programming),
            ("Edited By", Role::AudioEditing),
            ("Design", Role::Design),
            ("Artwork", Role::Design),
            ("Art Direction", Role::ArtDirection),
            ("Illustration", Role::Illustration),
            ("Liner Notes", Role::LinerNotes),
            ("Copyright (c)", Role::Copyright),
            ("Phonographic Copyright (p)", Role::PhonographicCopyright),
            ("Published By", Role::Publisher),
            ("Distributed By", Role::Distributor),
            ("Licensed From", Role::Licensor),
            ("Management", Role::Management),
            ("A&R", Role::AAndR),
        ];
        for (raw, role) in cases {
            assert_eq!(one(raw).role, role, "{raw}");
        }
    }

    #[test]
    fn empty_and_stray_commas() {
        assert!(discogs_roles("").is_empty());
        assert!(discogs_roles(" , ").is_empty());
        assert_eq!(discogs_roles("Producer,").len(), 1);
    }

    // CR-004 examples, against realistic tracklists.

    fn range(raw: &str, positions: &[&str]) -> Vec<usize> {
        resolve_track_range(raw, positions).unwrap().into_iter().collect()
    }

    #[test]
    fn cr004_numeric() {
        let positions = ["1", "2", "3", "4"];
        assert_eq!(range("1 to 3", &positions), [0, 1, 2]);
        assert_eq!(range("1-3", &positions), [0, 1, 2]);
        assert_eq!(range("4", &positions), [3]);
    }

    #[test]
    fn cr004_vinyl_sides() {
        let positions = ["A1", "A2", "A3", "B1", "B2"];
        assert_eq!(range("A1 to A3, B2", &positions), [0, 1, 2, 4]);
        assert_eq!(range("a1 TO a3 ,  b2 ", &positions), [0, 1, 2, 4]);
        assert_eq!(range("A3 to B1", &positions), [2, 3]);
    }

    #[test]
    fn cr004_disc_dot_track() {
        let positions = ["1.1", "1.2", "1.3", "1.4", "1.5", "2.1"];
        assert_eq!(range("1.1 to 1.5", &positions), [0, 1, 2, 3, 4]);
        assert_eq!(range("1.5 to 2.1", &positions), [4, 5]);
    }

    #[test]
    fn cr004_cd_prefixed() {
        let positions = ["CD1-1", "CD1-2", "CD1-3", "CD1-4", "CD2-1"];
        assert_eq!(range("CD1-1 to CD1-4", &positions), [0, 1, 2, 3]);
        assert_eq!(range("CD1-1-CD1-4", &positions), [0, 1, 2, 3]);
        assert_eq!(range("cd2-1", &positions), [4]);
    }

    #[test]
    fn cr004_hyphenated_position_is_a_single_track() {
        let positions = ["1-1", "1-2", "1-3", "2-1", "2-2"];
        assert_eq!(range("1-3", &positions), [2]);
        assert_eq!(range("1-1 to 1-3", &positions), [0, 1, 2]);
        assert_eq!(range("1-2-2-1", &positions), [1, 2, 3]);
    }

    #[test]
    fn cr004_headings_are_skipped_inside_spans() {
        let positions = ["A1", "A2", "", "B1"];
        assert_eq!(range("A1 to B1", &positions), [0, 1, 3]);
    }

    #[test]
    fn cr004_unresolvable_ranges_fail_whole_call() {
        let positions = ["1", "2", "3", "4"];
        assert_eq!(resolve_track_range("7", &positions), Err(RangeError::Unresolved("7".into())));
        assert_eq!(resolve_track_range("1, 9", &positions), Err(RangeError::Unresolved("9".into())));
        assert_eq!(resolve_track_range("3 to 1", &positions), Err(RangeError::Unresolved("3 to 1".into())));
        assert_eq!(resolve_track_range("1 to 9", &positions), Err(RangeError::Unresolved("1 to 9".into())));
        assert_eq!(resolve_track_range("A1 to A3", &positions), Err(RangeError::Unresolved("A1 to A3".into())));
        assert_eq!(resolve_track_range("  ", &positions), Err(RangeError::Empty));
        assert_eq!(resolve_track_range("1", &[]), Err(RangeError::Unresolved("1".into())));
    }

    // CR-005.

    #[test]
    fn cr005_strip_discogs_suffix() {
        assert_eq!(strip_discogs_suffix("Prince (2)"), "Prince");
        assert_eq!(strip_discogs_suffix("John Williams (4)"), "John Williams");
        assert_eq!(strip_discogs_suffix("Prince"), "Prince");
        assert_eq!(strip_discogs_suffix("Prince (Live)"), "Prince (Live)");
        assert_eq!(strip_discogs_suffix("Prince(2)"), "Prince(2)");
        assert_eq!(strip_discogs_suffix("Prince (2) Band"), "Prince (2) Band");
        assert_eq!(strip_discogs_suffix("Prince ()"), "Prince ()");
        assert_eq!(strip_discogs_suffix(" (2)"), " (2)");
        assert_eq!(strip_discogs_suffix("10,000 Maniacs (12)"), "10,000 Maniacs");
    }
}
