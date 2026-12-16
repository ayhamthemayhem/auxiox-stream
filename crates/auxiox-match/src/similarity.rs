//! String similarity for track titles, album titles and names.

use auxiox_core::normalize::{artist_key, fold, key, sort_key};

/// Multiplier when two titles only agree after removing version notes that differ
/// ("Song (Live)" against "Song"): the same song, most likely another recording.
const VERSION_PENALTY: f64 = 0.85;
/// Multiplier when both titles carry numbers and the numbers differ ("Part 1", "Part 2").
const NUMBER_PENALTY: f64 = 0.9;

/// Jaro-Winkler similarity (0..1) of two strings, compared char by char as given
/// (case-sensitive). The Winkler prefix boost (p = 0.1, up to 4 chars) applies when the
/// Jaro similarity is above 0.7.
pub fn jaro_winkler(a: &str, b: &str) -> f64 {
    let a: Vec<char> = a.chars().collect();
    let b: Vec<char> = b.chars().collect();
    let j = jaro(&a, &b);
    if j <= 0.7 {
        return j;
    }
    let prefix = a.iter().zip(&b).take(4).take_while(|(x, y)| x == y).count();
    j + prefix as f64 * 0.1 * (1.0 - j)
}

fn jaro(a: &[char], b: &[char]) -> f64 {
    if a.is_empty() && b.is_empty() {
        return 1.0;
    }
    if a.is_empty() || b.is_empty() {
        return 0.0;
    }
    let window = (a.len().max(b.len()) / 2).saturating_sub(1);
    let mut a_matched = vec![false; a.len()];
    let mut b_matched = vec![false; b.len()];
    let mut matches = 0usize;
    for (i, ca) in a.iter().enumerate() {
        let lo = i.saturating_sub(window);
        let hi = (i + window + 1).min(b.len());
        for j in lo..hi {
            if !b_matched[j] && b[j] == *ca {
                a_matched[i] = true;
                b_matched[j] = true;
                matches += 1;
                break;
            }
        }
    }
    if matches == 0 {
        return 0.0;
    }
    let b_in_order: Vec<char> = b.iter().zip(&b_matched).filter(|(_, m)| **m).map(|(c, _)| *c).collect();
    let a_in_order = a.iter().zip(&a_matched).filter(|(_, m)| **m).map(|(c, _)| *c);
    let out_of_order = a_in_order.zip(&b_in_order).filter(|(x, y)| x != *y).count();
    let m = matches as f64;
    let t = out_of_order as f64 / 2.0;
    (m / a.len() as f64 + m / b.len() as f64 + (m - t) / m) / 3.0
}

/// Similarity (0..1) of two track titles.
///
/// Both are normalised (case, diacritics, punctuation, `&` as "and", a leading "The"),
/// then compared with Jaro-Winkler. Trailing edition and version notes — "(2018 Remaster)",
/// "- Remastered 2011", "[Bonus Track]", "(feat. X)", "(Live)", "(Demo)" — are removed and
/// the bases compared too; the result is the larger of the two comparisons. Edition notes
/// cost nothing; version notes that differ between the titles ("Song (Live)" against
/// "Song") cost a little, since that is likely another recording of the same song. Titles
/// whose numbers differ ("Part 1" against "Part 2") are marked down a little.
pub fn title_similarity(a: &str, b: &str) -> f64 {
    let (ka, kb) = (sort_key(a), sort_key(b));
    if ka.is_empty() || kb.is_empty() {
        // Empty, or punctuation only.
        let (fa, fb) = (fold(a.trim()), fold(b.trim()));
        return if !fa.is_empty() && fa == fb { 1.0 } else { 0.0 };
    }
    let raw = keyed_similarity(&ka, &kb);
    if raw >= 1.0 {
        return 1.0;
    }
    let (sa, sb) = (strip_qualifiers(a), strip_qualifiers(b));
    if !sa.stripped && !sb.stripped {
        return raw;
    }
    let (ba, bb) = (sort_key(&sa.base), sort_key(&sb.base));
    if ba.is_empty() || bb.is_empty() {
        return raw;
    }
    let factor = if sa.versions == sb.versions { 1.0 } else { VERSION_PENALTY };
    raw.max(keyed_similarity(&ba, &bb) * factor)
}

/// Similarity of two artist credits: [`artist_key`]
/// equality, Jaro-Winkler otherwise, and at least 0.9 when the words of one name are all in
/// the other ("Vela Quartet" in "Vela Quartet & June Hale"). `None` when either is empty.
pub(crate) fn name_similarity(a: &str, b: &str) -> Option<f64> {
    let (ka, kb) = (artist_key(a), artist_key(b));
    if ka.is_empty() || kb.is_empty() {
        return None;
    }
    if ka == kb {
        return Some(1.0);
    }
    let sim = jaro_winkler(&ka, &kb);
    let (wa, wb): (Vec<&str>, Vec<&str>) = (ka.split(' ').collect(), kb.split(' ').collect());
    let contained = wa.iter().all(|w| wb.contains(w)) || wb.iter().all(|w| wa.contains(w));
    Some(if contained { sim.max(0.9) } else { sim })
}

/// Maps a similarity to a score value: 0.5 or less (what unrelated strings reach with
/// Jaro-Winkler) gives 0, 1 gives 1, linear in between.
pub(crate) fn similarity_value(sim: f64) -> f64 {
    ((sim - 0.5) / 0.5).clamp(0.0, 1.0)
}

/// Jaro-Winkler of two normalised keys, marked down when their numbers differ.
fn keyed_similarity(a: &str, b: &str) -> f64 {
    if a == b {
        return 1.0;
    }
    let sim = jaro_winkler(a, b);
    let (na, nb) = (digit_runs(a), digit_runs(b));
    if !na.is_empty() && !nb.is_empty() && na != nb { sim * NUMBER_PENALTY } else { sim }
}

fn digit_runs(s: &str) -> Vec<&str> {
    s.split(|c: char| !c.is_ascii_digit()).filter(|r| !r.is_empty()).collect()
}

/// A title with its trailing edition and version notes removed.
#[derive(Debug, PartialEq)]
pub(crate) struct Stripped {
    pub base: String,
    /// Canonical version words found in the removed notes ("live", "demo", …), sorted.
    pub versions: Vec<&'static str>,
    pub stripped: bool,
}

pub(crate) fn strip_qualifiers(title: &str) -> Stripped {
    let mut base = title.trim().to_string();
    let mut versions = Vec::new();
    let mut stripped = false;
    for _ in 0..4 {
        match strip_one(&base) {
            Some((rest, mut found)) if !key(&rest).is_empty() => {
                versions.append(&mut found);
                base = rest;
                stripped = true;
            }
            _ => break,
        }
    }
    versions.sort_unstable();
    versions.dedup();
    Stripped { base, versions, stripped }
}

/// Removes one trailing note: "(…)", "[…]", "{…}", " - …" or " feat. …".
fn strip_one(s: &str) -> Option<(String, Vec<&'static str>)> {
    let s = s.trim_end();
    let close = s.chars().last()?;
    let open = match close {
        ')' => Some('('),
        ']' => Some('['),
        '}' => Some('{'),
        _ => None,
    };
    if let Some(open) = open {
        let start = s.rfind(open)?;
        if start == 0 {
            return None;
        }
        let inner = &s[start + open.len_utf8()..s.len() - close.len_utf8()];
        let versions = qualifier(inner)?;
        return Some((trim_separators(&s[..start]), versions));
    }
    let dash = [" - ", " – ", " — "].iter().filter_map(|sep| s.rfind(sep).map(|i| (i, sep.len()))).max();
    if let Some((idx, len)) = dash
        && idx > 0
        && let Some(versions) = qualifier(&s[idx + len..])
    {
        return Some((trim_separators(&s[..idx]), versions));
    }
    // ASCII lowercasing keeps byte offsets.
    let lower = s.to_ascii_lowercase();
    let feat = [" feat. ", " feat ", " ft. ", " featuring "].iter().filter_map(|p| lower.find(p)).min();
    if let Some(idx) = feat
        && idx > 0
    {
        return Some((s[..idx].trim_end().to_string(), Vec::new()));
    }
    None
}

fn trim_separators(s: &str) -> String {
    s.trim_end().trim_end_matches(['-', '–', '—', ':', ' ']).to_string()
}

/// `Some(version words)` when a note is an edition or version note, `None` when it looks
/// like part of the title.
fn qualifier(note: &str) -> Option<Vec<&'static str>> {
    let k = key(note);
    if k.is_empty() {
        return None;
    }
    let words: Vec<&str> = k.split(' ').collect();
    let mut versions = Vec::new();
    let mut edition = false;
    for w in &words {
        if let Some(v) = version_word(w) {
            versions.push(v);
        } else if is_edition_word(w) {
            edition = true;
        }
    }
    let bare_year = words.len() == 1 && words[0].len() == 4 && words[0].chars().all(|c| c.is_ascii_digit());
    (edition || bare_year || !versions.is_empty()).then_some(versions)
}

/// Words that mark another recording or mix of the same song.
fn version_word(w: &str) -> Option<&'static str> {
    Some(match w {
        "live" => "live",
        "demo" | "demos" => "demo",
        "acoustic" | "unplugged" => "acoustic",
        "instrumental" | "karaoke" => "instrumental",
        "mix" | "mixed" | "dub" => "mix",
        "edit" | "edited" => "edit",
        "extended" => "extended",
        "outtake" | "outtakes" => "outtake",
        "alternate" | "alt" => "alternate",
        "session" | "sessions" => "session",
        "rehearsal" => "rehearsal",
        "acapella" | "cappella" => "acapella",
        "orchestral" => "orchestral",
        _ if w.starts_with("remix") => "remix",
        _ => return None,
    })
}

/// Words that mark an edition note about the same recording.
fn is_edition_word(w: &str) -> bool {
    w.starts_with("remaster")
        || matches!(
            w,
            "deluxe"
                | "edition"
                | "bonus"
                | "mono"
                | "stereo"
                | "explicit"
                | "clean"
                | "reissue"
                | "anniversary"
                | "expanded"
                | "version"
                | "feat"
                | "ft"
                | "featuring"
                | "hidden"
                | "digital"
        )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn close(a: f64, b: f64) -> bool {
        (a - b).abs() < 0.001
    }

    #[test]
    fn jaro_winkler_known_values() {
        assert!(close(jaro_winkler("MARTHA", "MARHTA"), 0.961), "{}", jaro_winkler("MARTHA", "MARHTA"));
        assert!(close(jaro_winkler("DIXON", "DICKSONX"), 0.813), "{}", jaro_winkler("DIXON", "DICKSONX"));
        assert!(close(jaro_winkler("DWAYNE", "DUANE"), 0.840), "{}", jaro_winkler("DWAYNE", "DUANE"));
        assert!(close(jaro_winkler("JELLYFISH", "SMELLYFISH"), 0.896), "{}", jaro_winkler("JELLYFISH", "SMELLYFISH"));
    }

    #[test]
    fn jaro_winkler_edges() {
        assert_eq!(jaro_winkler("", ""), 1.0);
        assert_eq!(jaro_winkler("abc", ""), 0.0);
        assert_eq!(jaro_winkler("", "abc"), 0.0);
        assert_eq!(jaro_winkler("abc", "xyz"), 0.0);
        assert_eq!(jaro_winkler("tidewater", "tidewater"), 1.0);
        // Symmetric.
        assert!(close(jaro_winkler("MARHTA", "MARTHA"), jaro_winkler("MARTHA", "MARHTA")));
        // Case-sensitive as given.
        assert!(jaro_winkler("abc", "ABC") < 0.1);
        // Unicode is compared per char.
        assert_eq!(jaro_winkler("夜明け", "夜明け"), 1.0);
    }

    #[test]
    fn titles_fold_case_diacritics_and_punctuation() {
        assert_eq!(title_similarity("Café del Mar", "Cafe Del Mar"), 1.0);
        assert_eq!(title_similarity("Jóga", "JOGA"), 1.0);
        assert_eq!(title_similarity("Will-o'-the-Wisp", "Will o the Wisp"), 1.0);
        assert_eq!(title_similarity("Rock & Roll", "Rock and Roll"), 1.0);
        assert_eq!(title_similarity("The Long Pier", "Long Pier"), 1.0);
        assert_eq!(title_similarity("Tidewater", "tidewater"), 1.0);
        assert!(title_similarity("Salt in the Lamps", "Salt in the Lamp") > 0.95);
    }

    #[test]
    fn edition_notes_are_free() {
        assert_eq!(title_similarity("First Light (2018 Remaster)", "First Light"), 1.0);
        assert_eq!(title_similarity("First Light", "First Light - Remastered 2011"), 1.0);
        assert_eq!(title_similarity("Breakwater Hymn [Bonus Track]", "Breakwater Hymn"), 1.0);
        assert_eq!(title_similarity("Heatwave (feat. Dax Rowan)", "Heatwave"), 1.0);
        assert_eq!(title_similarity("Heatwave feat. Dax Rowan", "Heatwave"), 1.0);
        assert_eq!(title_similarity("Parallax (Mono) [2018 Remaster]", "Parallax"), 1.0);
        assert_eq!(title_similarity("Equinox (1998)", "Equinox"), 1.0);
    }

    #[test]
    fn version_notes_cost_a_little() {
        let live = title_similarity("Meridian (Live)", "Meridian");
        assert!(live > 0.8 && live < 0.95, "{live}");
        let demo = title_similarity("Parallax (Demo)", "Parallax");
        assert!(demo > 0.8 && demo < 0.95, "{demo}");
        // The same version note on both sides is free, however it is written.
        assert_eq!(title_similarity("Meridian (Live)", "Meridian (Live)"), 1.0);
        assert_eq!(title_similarity("Meridian (Live in Oslo)", "Meridian - Live"), 1.0);
        assert_eq!(title_similarity("Meridian (Live) [2018 Remaster]", "Meridian (Live)"), 1.0);
        // An exact match beats a version mismatch.
        assert!(title_similarity("Parallax", "Parallax") > title_similarity("Parallax (Demo)", "Parallax"));
    }

    #[test]
    fn titles_that_are_not_notes_stay() {
        // A bracket that is part of the title is not removed.
        let s = strip_qualifiers("Don't Fear (The Reaper)");
        assert!(!s.stripped);
        assert_eq!(strip_qualifiers("(Live)").base, "(Live)");
        let s = strip_qualifiers("First Light (2018 Remaster)");
        assert_eq!((s.base.as_str(), s.stripped), ("First Light", true));
        assert_eq!(strip_qualifiers("Meridian (Live in Oslo) - 2018 Remaster").versions, vec!["live"]);
    }

    #[test]
    fn unrelated_and_numbered_titles() {
        assert!(title_similarity("Tidewater", "Neon Gutter") < 0.65);
        assert!(title_similarity("Hollow Coast", "Harbour Lights Out") < 0.65);
        assert!(title_similarity("Archive 1.1", "Archive 2.1") < 0.9);
        assert!(title_similarity("Archive 2.1", "Archive 2.1") > title_similarity("Archive 1.1", "Archive 2.1"));
        assert_eq!(title_similarity("", "Tidewater"), 0.0);
        assert_eq!(title_similarity("", ""), 0.0);
        assert_eq!(title_similarity("...", "..."), 1.0);
        assert_eq!(title_similarity("夜明け", "夜明け"), 1.0);
    }

    #[test]
    fn names() {
        assert_eq!(name_similarity("The Lanterns", "Lanterns"), Some(1.0));
        assert_eq!(name_similarity("Simon & Garfunkel", "Simon and Garfunkel"), Some(1.0));
        assert!(name_similarity("Vela Quartet", "Vela Quartet & June Hale").unwrap() >= 0.9);
        assert!(name_similarity("Vela Quartet", "Nightjar").unwrap() < 0.6);
        assert_eq!(name_similarity("", "Nightjar"), None);
    }
}
