//! Text normalisation used for identity and grouping (MATCH-005, SCAN-008).
//!
//! Normalisation folds case and diacritics but keeps non-Latin scripts as they are:
//! "Björk" and "bjork" are equal, while "ビートルズ" stays distinct from "The Beatles"
//! (aliases connect those later, in M2).

use unicode_normalization::UnicodeNormalization;
use unicode_normalization::char::is_combining_mark;

/// Lowercase, NFKD-decompose and drop combining marks. Keeps punctuation.
pub fn fold(s: &str) -> String {
    s.nfkd()
        .filter(|c| !is_combining_mark(*c))
        .flat_map(char::to_lowercase)
        .map(|c| match c {
            // Common letters that NFKD does not decompose.
            'ø' => 'o',
            'ł' => 'l',
            'đ' => 'd',
            'ß' => 's',
            'æ' => 'a',
            'œ' => 'o',
            _ => c,
        })
        .collect()
}

/// Key for comparing names: folded, `&` read as "and", punctuation removed,
/// whitespace collapsed. Does not strip a leading article.
pub fn key(s: &str) -> String {
    let folded = fold(s);
    let mut words: Vec<String> = Vec::new();
    let mut cur = String::new();
    let flush = |cur: &mut String, words: &mut Vec<String>| {
        if !cur.is_empty() {
            words.push(std::mem::take(cur));
        }
    };
    for c in folded.chars() {
        if c.is_alphanumeric() {
            cur.push(c);
        } else if c == '&' || c == '+' {
            flush(&mut cur, &mut words);
            words.push("and".to_string());
        } else if c.is_whitespace() || matches!(c, '-' | '_' | '/' | ',' | ';' | ':') {
            flush(&mut cur, &mut words);
        }
        // Other punctuation is dropped without a word break:
        // "Guns N' Roses" → "guns n roses", "R.E.M." → "rem".
    }
    flush(&mut cur, &mut words);
    words.join(" ")
}

/// Artist identity key (MATCH-005): [`key`] plus a leading "the" removed.
pub fn artist_key(s: &str) -> String {
    let k = key(s);
    match k.strip_prefix("the ") {
        Some(rest) if !rest.is_empty() => rest.to_string(),
        _ => k,
    }
}

/// Default sort name for an artist without a sort tag: "The Beatles" → "Beatles, The".
pub fn default_sort_name(name: &str) -> String {
    let trimmed = name.trim();
    for article in ["The ", "A ", "An "] {
        if let Some(rest) = trimmed.strip_prefix(article)
            && !rest.is_empty()
        {
            return format!("{rest}, {}", article.trim_end());
        }
    }
    trimmed.to_string()
}

/// Key for sorting titles: folded, leading article removed, punctuation dropped.
pub fn sort_key(s: &str) -> String {
    artist_key(s)
}

/// Words that mark a bracketed title suffix as an edition note rather than part of the title.
const EDITION_WORDS: &[&str] = &[
    "deluxe",
    "remaster",
    "edition",
    "expanded",
    "anniversary",
    "bonus",
    "reissue",
    "collector",
    "legacy",
    "special",
    "super deluxe",
    "box set",
    "mono",
    "stereo mix",
    "hi-res",
    "hd version",
];

/// Splits trailing edition notes off an album title (ED-002, tags only):
/// "Abbey Road (2019 Remaster) [Deluxe]" → ("Abbey Road", Some("2019 Remaster, Deluxe")).
pub fn split_edition(title: &str) -> (String, Option<String>) {
    let mut base = title.trim().to_string();
    let mut notes: Vec<String> = Vec::new();
    for _ in 0..3 {
        let Some(close) = base.chars().last() else { break };
        let open = match close {
            ')' => '(',
            ']' => '[',
            _ => break,
        };
        let Some(start) = base.rfind(open) else { break };
        if start == 0 {
            break;
        }
        let inner = base[start + 1..base.len() - 1].trim().to_string();
        let lower = inner.to_lowercase();
        if !EDITION_WORDS.iter().any(|w| lower.contains(w)) {
            break;
        }
        notes.insert(0, inner);
        base = base[..start].trim_end_matches([' ', '-', '–']).to_string();
    }
    // "Title - 2011 Remaster" style.
    if notes.is_empty()
        && let Some(idx) = base.rfind(" - ")
    {
        let tail = base[idx + 3..].to_lowercase();
        if idx > 0 && EDITION_WORDS.iter().any(|w| tail.contains(w)) {
            notes.push(base[idx + 3..].trim().to_string());
            base.truncate(idx);
        }
    }
    let base = base.trim().to_string();
    if notes.is_empty() || base.is_empty() { (title.trim().to_string(), None) } else { (base, Some(notes.join(", "))) }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn folds_diacritics_and_case() {
        assert_eq!(artist_key("Björk"), artist_key("bjork"));
        assert_eq!(artist_key("Sigur Rós"), "sigur ros");
        assert_eq!(artist_key("Motörhead"), "motorhead");
        assert_eq!(artist_key("Mø"), "mo");
    }

    #[test]
    fn strips_leading_the_and_punctuation() {
        assert_eq!(artist_key("The Beatles"), "beatles");
        assert_eq!(artist_key("Beatles"), "beatles");
        assert_eq!(artist_key("The The"), "the");
        assert_eq!(artist_key("Guns N' Roses"), "guns n roses");
        assert_eq!(artist_key("Simon & Garfunkel"), artist_key("Simon and Garfunkel"));
        assert_eq!(artist_key("AC/DC"), "ac dc");
    }

    #[test]
    fn keeps_non_latin_scripts() {
        assert_eq!(artist_key("坂本龍一"), "坂本龍一");
        assert_ne!(artist_key("ビートルズ"), artist_key("The Beatles"));
    }

    #[test]
    fn edition_suffixes() {
        assert_eq!(split_edition("Abbey Road"), ("Abbey Road".into(), None));
        assert_eq!(
            split_edition("Abbey Road (2019 Remaster) [Deluxe Edition]"),
            ("Abbey Road".into(), Some("2019 Remaster, Deluxe Edition".into()))
        );
        assert_eq!(split_edition("Rumours - 2004 Remaster"), ("Rumours".into(), Some("2004 Remaster".into())));
        // Not edition notes.
        assert_eq!(split_edition("Live (at Wembley)"), ("Live (at Wembley)".into(), None));
        assert_eq!(split_edition("(Deluxe)"), ("(Deluxe)".into(), None));
    }

    #[test]
    fn sort_names() {
        assert_eq!(default_sort_name("The Beatles"), "Beatles, The");
        assert_eq!(default_sort_name("Radiohead"), "Radiohead");
        assert_eq!(default_sort_name("The"), "The");
    }
}
