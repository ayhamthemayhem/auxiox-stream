//! Credits from file tags (CR-009), as MusicBrainz Picard writes them, so a tagged library shows credits offline.

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::sync::LazyLock;

use serde::{Deserialize, Serialize};

use crate::data::{TAGS_TOML, insert_unique, norm_key, parse_attribute, parse_role_name};
use crate::role::{Attribute, Role, RoleSpec};

/// One credit read from tags: the person's name as tagged and the role it claims.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct TagCredit {
    pub name: String,
    pub spec: RoleSpec,
}

/// CR-009. Credits from file tags. `tags` maps an upper-case key to its values, already split into a list:
/// - COMPOSER, LYRICIST, WRITER, ARRANGER, CONDUCTOR, PRODUCER, ENGINEER, MIXER, DJMIXER, REMIXER: the value is a name.
/// - PERFORMER: "Name (instrument)" in Picard's syntax ("Jane Doe (bass guitar)"); no parentheses means a performer
///   without instrument. Picard's attribute prefixes ("guest piano") become attributes, and a list of instruments
///   ("guitar and bass guitar") gives one credit per instrument.
/// - "TIPL:<role>" (ID3 involved people) and "TMCL:<instrument>" (ID3 musician credits): the value is a name.
///
/// Names are trimmed and empty names skipped. Returns one credit per (name, role, instrument), in key order;
/// a repeat adds its attributes to the first. `role_raw` is the tag key.
pub fn tag_credits(tags: &BTreeMap<String, Vec<String>>) -> Vec<TagCredit> {
    let tables = &*TABLES;
    let mut credits = Vec::new();
    for (key, values) in tags {
        let key = key.trim();
        let names = values.iter().map(|value| value.trim()).filter(|value| !value.is_empty());
        if key.eq_ignore_ascii_case("PERFORMER") {
            for value in names {
                let (name, instruments) = split_performer(value);
                if name.is_empty() {
                    continue;
                }
                for spec in performer_specs(instruments, key) {
                    push(&mut credits, name, spec);
                }
            }
        } else if let Some(role_name) = strip_prefix_ignore_case(key, "TIPL:") {
            let role = tables.tipl.get(&norm_key(role_name)).copied().unwrap_or(Role::Other);
            for name in names {
                push(&mut credits, name, RoleSpec::new(role, key));
            }
        } else if let Some(instrument) = strip_prefix_ignore_case(key, "TMCL:") {
            let specs = performer_specs(Some(instrument), key);
            for name in names {
                for spec in &specs {
                    push(&mut credits, name, spec.clone());
                }
            }
        } else if let Some(&role) = tables.keys.get(&key.to_uppercase()) {
            for name in names {
                push(&mut credits, name, RoleSpec::new(role, key));
            }
        }
    }
    credits
}

fn push(credits: &mut Vec<TagCredit>, name: &str, spec: RoleSpec) {
    let same = |credit: &&mut TagCredit| {
        credit.name == name && credit.spec.role == spec.role && credit.spec.instrument == spec.instrument
    };
    match credits.iter_mut().find(same) {
        Some(existing) => existing.spec.attributes.extend(spec.attributes),
        None => credits.push(TagCredit { name: name.to_owned(), spec }),
    }
}

fn strip_prefix_ignore_case<'a>(key: &'a str, prefix: &str) -> Option<&'a str> {
    let head = key.get(..prefix.len())?;
    head.eq_ignore_ascii_case(prefix).then(|| key[prefix.len()..].trim())
}

/// "Jane Doe (bass guitar)" → ("Jane Doe", Some("bass guitar")). The instrument is the parenthesised group that
/// ends the value, so nested names survive: "Phil Selway (drums (drum set))" → "drums (drum set)".
fn split_performer(value: &str) -> (&str, Option<&str>) {
    let Some(inner) = value.strip_suffix(')') else {
        return (value, None);
    };
    let mut depth = 0u32;
    for (i, c) in inner.char_indices().rev() {
        match c {
            ')' => depth += 1,
            '(' if depth == 0 => return (inner[..i].trim(), Some(inner[i + 1..].trim())),
            '(' => depth -= 1,
            _ => {}
        }
    }
    (value, None)
}

/// Claims for a Picard performer role such as "guest bass guitar", "lead vocals" or "orchestra".
fn performer_specs(instruments: Option<&str>, role_raw: &str) -> Vec<RoleSpec> {
    let tables = &*TABLES;
    let text = instruments.unwrap_or("").to_lowercase();
    let mut words = text.split_whitespace().peekable();
    let mut attributes = BTreeSet::new();
    while let Some(&attribute) = words.peek().and_then(|word| tables.prefixes.get(*word)) {
        attributes.insert(attribute);
        words.next();
    }
    let rest = words.collect::<Vec<_>>().join(" ");
    let base = RoleSpec { attributes, ..RoleSpec::new(Role::Performer, role_raw) };
    let names: Vec<&str> =
        rest.split(", ").flat_map(|part| part.split(" and ")).map(str::trim).filter(|s| !s.is_empty()).collect();
    if names.is_empty() {
        return vec![base];
    }
    names
        .into_iter()
        .map(|instrument| match tables.performer_roles.get(&norm_key(instrument)) {
            Some(&role) => RoleSpec { role, ..base.clone() },
            None if instrument.ends_with(" vocals") => {
                RoleSpec { role: Role::Vocals, instrument: Some(instrument.to_owned()), ..base.clone() }
            }
            None => RoleSpec { instrument: Some(instrument.to_owned()), ..base.clone() },
        })
        .collect()
}

// --- data/tags.toml ---

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct TagsFile {
    performer_prefixes: Vec<String>,
    keys: BTreeMap<String, String>,
    tipl: BTreeMap<String, String>,
    performer_roles: BTreeMap<String, String>,
}

/// The tag tables with every name checked.
#[derive(Debug)]
pub(crate) struct Tables {
    prefixes: HashMap<String, Attribute>,
    keys: HashMap<String, Role>,
    tipl: HashMap<String, Role>,
    performer_roles: HashMap<String, Role>,
}

static TABLES: LazyLock<Tables> =
    LazyLock::new(|| Tables::parse(TAGS_TOML).unwrap_or_else(|e| panic!("data/tags.toml: {e}")));

impl Tables {
    pub(crate) fn parse(text: &str) -> Result<Tables, String> {
        let file: TagsFile = toml::from_str(text).map_err(|e| e.to_string())?;
        let mut tables = Tables {
            prefixes: HashMap::new(),
            keys: HashMap::new(),
            tipl: HashMap::new(),
            performer_roles: HashMap::new(),
        };
        for name in &file.performer_prefixes {
            insert_unique(&mut tables.prefixes, name.to_lowercase(), parse_attribute(name)?, name)?;
        }
        for (key, role) in &file.keys {
            insert_unique(&mut tables.keys, key.trim().to_uppercase(), parse_role_name(role)?, key)?;
        }
        for (name, role) in &file.tipl {
            insert_unique(&mut tables.tipl, norm_key(name), parse_role_name(role)?, name)?;
        }
        for (name, role) in &file.performer_roles {
            insert_unique(&mut tables.performer_roles, norm_key(name), parse_role_name(role)?, name)?;
        }
        Ok(tables)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tags(entries: &[(&str, &[&str])]) -> BTreeMap<String, Vec<String>> {
        entries.iter().map(|(key, values)| (key.to_string(), values.iter().map(|v| v.to_string()).collect())).collect()
    }

    fn summary(credits: &[TagCredit]) -> Vec<(&str, Role, Option<&str>)> {
        credits.iter().map(|c| (c.name.as_str(), c.spec.role, c.spec.instrument.as_deref())).collect()
    }

    #[test]
    fn data_file_parses_and_names_valid_roles() {
        let tables = Tables::parse(TAGS_TOML).unwrap();
        assert_eq!(tables.keys.len(), 10);
        assert!(Tables::parse(&TAGS_TOML.replace("\"mix\" = \"mixing_engineer\"", "\"mix\" = \"mixer\"")).is_err());
    }

    #[test]
    fn plain_keys() {
        let credits = tag_credits(&tags(&[
            ("COMPOSER", &["Thom Yorke", " ", " Jonny Greenwood "]),
            ("LYRICIST", &["A"]),
            ("WRITER", &["B"]),
            ("ARRANGER", &["C"]),
            ("CONDUCTOR", &["D"]),
            ("PRODUCER", &["E"]),
            ("ENGINEER", &["F"]),
            ("MIXER", &["G"]),
            ("DJMIXER", &["H"]),
            ("REMIXER", &["I"]),
            ("TITLE", &["Airbag"]),
            ("ARTIST", &["Radiohead"]),
        ]));
        assert_eq!(
            summary(&credits),
            [
                ("C", Role::Arranger, None),
                ("Thom Yorke", Role::Composer, None),
                ("Jonny Greenwood", Role::Composer, None),
                ("D", Role::Conductor, None),
                ("H", Role::DjMix, None),
                ("F", Role::RecordingEngineer, None),
                ("A", Role::Lyricist, None),
                ("G", Role::MixingEngineer, None),
                ("E", Role::Producer, None),
                ("I", Role::Remixer, None),
                ("B", Role::Writer, None),
            ]
        );
        assert_eq!(credits[1].spec.role_raw, "COMPOSER");
    }

    #[test]
    fn performer_syntax() {
        let credits = tag_credits(&tags(&[(
            "PERFORMER",
            &[
                "Jane Doe (bass guitar)",
                "John Roe (vocals)",
                "Sam Poe",
                "Philip Selway (drums (drum set))",
                "Ed O’Brien (background vocals)",
                "London Symphony Orchestra (orchestra)",
                "Bob Loe (guitar and bass guitar)",
                "Kim Koe ()",
                "(piano)",
                "  ",
            ],
        )]));
        assert_eq!(
            summary(&credits),
            [
                ("Jane Doe", Role::Performer, Some("bass guitar")),
                ("John Roe", Role::Vocals, None),
                ("Sam Poe", Role::Performer, None),
                ("Philip Selway", Role::Performer, Some("drums (drum set)")),
                ("Ed O’Brien", Role::Vocals, Some("background vocals")),
                ("London Symphony Orchestra", Role::Orchestra, None),
                ("Bob Loe", Role::Performer, Some("guitar")),
                ("Bob Loe", Role::Performer, Some("bass guitar")),
                ("Kim Koe", Role::Performer, None),
            ]
        );
        assert!(credits.iter().all(|c| c.spec.role_raw == "PERFORMER"));
    }

    #[test]
    fn performer_attribute_prefixes() {
        let credits =
            tag_credits(&tags(&[("PERFORMER", &["Ann Moe (guest additional piano)", "Lee Hoe (lead vocals)"])]));
        assert_eq!(credits[0].spec.instrument.as_deref(), Some("piano"));
        assert_eq!(credits[0].spec.attributes, BTreeSet::from([Attribute::Guest, Attribute::Additional]));
        // "lead" is part of the voice type, not a prefix.
        assert_eq!(credits[1].spec.instrument.as_deref(), Some("lead vocals"));
        assert!(credits[1].spec.attributes.is_empty());
    }

    #[test]
    fn id3_involved_people_and_musicians() {
        let credits = tag_credits(&tags(&[
            ("TIPL:producer", &["Nigel Godrich"]),
            ("TIPL:engineer", &["Nigel Godrich"]),
            ("TIPL:mix", &["Nigel Godrich"]),
            ("TIPL:DJ-mix", &["Someone"]),
            ("TIPL:arranger", &["Radiohead"]),
            ("TIPL:catering", &["Sandwich Shop"]),
            ("TMCL:bass guitar", &["Colin Greenwood"]),
            ("TMCL:lead vocals", &["Thom Yorke"]),
        ]));
        assert_eq!(
            summary(&credits),
            [
                ("Someone", Role::DjMix, None),
                ("Radiohead", Role::Arranger, None),
                ("Sandwich Shop", Role::Other, None),
                ("Nigel Godrich", Role::RecordingEngineer, None),
                ("Nigel Godrich", Role::MixingEngineer, None),
                ("Nigel Godrich", Role::Producer, None),
                ("Colin Greenwood", Role::Performer, Some("bass guitar")),
                ("Thom Yorke", Role::Vocals, Some("lead vocals")),
            ]
        );
        assert_eq!(credits[2].spec.role_raw, "TIPL:catering");
        assert_eq!(credits[6].spec.role_raw, "TMCL:bass guitar");
    }

    #[test]
    fn one_credit_per_name_role_and_instrument() {
        let credits = tag_credits(&tags(&[
            ("PRODUCER", &["Nigel Godrich", "Nigel Godrich "]),
            ("TIPL:producer", &["Nigel Godrich"]),
            ("PERFORMER", &["Jonny Greenwood (guitar)", "Jonny Greenwood (piano)", "Jonny Greenwood (guest guitar)"]),
        ]));
        assert_eq!(
            summary(&credits),
            [
                ("Jonny Greenwood", Role::Performer, Some("guitar")),
                ("Jonny Greenwood", Role::Performer, Some("piano")),
                ("Nigel Godrich", Role::Producer, None),
            ]
        );
        assert_eq!(credits[0].spec.attributes, BTreeSet::from([Attribute::Guest]));
    }
}
