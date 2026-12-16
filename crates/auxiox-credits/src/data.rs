//! The mapping tables in `data/*.toml`, compiled in so they can be fixed without code changes (§6.3), and the
//! key normalisation every lookup shares.

use std::collections::HashMap;
use std::collections::hash_map::Entry;

use crate::role::{Attribute, Role};

pub(crate) const DISCOGS_TOML: &str = include_str!("../data/discogs.toml");
pub(crate) const MUSICBRAINZ_TOML: &str = include_str!("../data/musicbrainz.toml");
pub(crate) const TAGS_TOML: &str = include_str!("../data/tags.toml");

/// Lookup key for role phrases, qualifiers and link types: lower case, hyphens and underscores read as spaces,
/// runs of white space collapsed. "Written-By", "written by" and "Written  By" are one key.
pub(crate) fn norm_key(s: &str) -> String {
    let lowered = s.to_lowercase();
    let spaced = lowered.replace(['-', '_', '\u{2010}', '\u{2013}', '\u{2014}'], " ");
    spaced.split_whitespace().collect::<Vec<_>>().join(" ")
}

pub(crate) fn parse_role_name(name: &str) -> Result<Role, String> {
    Role::parse(name).ok_or_else(|| format!("unknown role {name:?}"))
}

pub(crate) fn parse_attribute(name: &str) -> Result<Attribute, String> {
    Attribute::parse(name).ok_or_else(|| format!("unknown attribute {name:?}"))
}

/// Two keys that normalise to the same text are a mistake in the data file, not a silent override.
pub(crate) fn insert_unique<K, V>(map: &mut HashMap<K, V>, key: K, value: V, written: &str) -> Result<(), String>
where
    K: std::hash::Hash + Eq + std::fmt::Debug,
{
    match map.entry(key) {
        Entry::Occupied(entry) => Err(format!("{written:?} duplicates key {:?}", entry.key())),
        Entry::Vacant(entry) => {
            entry.insert(value);
            Ok(())
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn norm_key_folds_case_hyphens_and_spaces() {
        assert_eq!(norm_key("Written-By"), "written by");
        assert_eq!(norm_key("  Co-  "), "co");
        assert_eq!(norm_key("Mix-DJ"), "mix dj");
        assert_eq!(norm_key("release_group"), "release group");
        assert_eq!(norm_key("Copyright (c)"), "copyright (c)");
    }
}
