//! MATCH-004: split multi-artist strings ("A feat. B", "A & B") into an artist
//! credit, but only when every part is a known artist, and never for names on the
//! never-split list ("AC/DC", "Earth, Wind & Fire", …).

use crate::normalize::artist_key;

/// One entry of an artist credit: the name as written and the join phrase that
/// follows it (MusicBrainz convention, e.g. `[("A", " feat. "), ("B", "")]`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CreditPart {
    pub name: String,
    pub join_phrase: String,
}

/// Names that must never be split even when each fragment is a known artist.
/// Users extend this list in the admin UI (stored in the DB); these are the defaults.
pub const DEFAULT_NEVER_SPLIT: &[&str] = &[
    "AC/DC",
    "Above & Beyond",
    "Belle & Sebastian",
    "Blood, Sweat & Tears",
    "Brooks & Dunn",
    "Chase & Status",
    "Crosby, Stills & Nash",
    "Crosby, Stills, Nash & Young",
    "Daryl Hall & John Oates",
    "Earth, Wind & Fire",
    "Echo & the Bunnymen",
    "Emerson, Lake & Palmer",
    "Florence + the Machine",
    "Hall & Oates",
    "Hootie & the Blowfish",
    "Iron & Wine",
    "Kool & the Gang",
    "Marina and the Diamonds",
    "Mumford & Sons",
    "Peter, Paul and Mary",
    "Prefab Sprout",
    "Sam & Dave",
    "Simon & Garfunkel",
    "Siouxsie and the Banshees",
    "Sly & the Family Stone",
    "Tyler, the Creator",
    "Up, Bustle & Out",
];

/// Separators in the order they are tried at each position (longest first, so
/// "featuring" wins over "feat"). Word separators carry their spaces so "x" never
/// matches inside a word; "/" is accepted with or without spaces.
const SEPARATORS: &[&str] = &[
    " featuring ",
    " feat. ",
    " feat ",
    " ft. ",
    " ft ",
    " vs. ",
    " vs ",
    " & ",
    " and ",
    " x ",
    " / ",
    "/",
    ", ",
    "; ",
];

/// Split `credit` into parts. `is_known` answers whether a (trimmed) name is a known
/// artist. `never_split` holds extra protected names (compared by artist key).
pub fn split_credit<F>(credit: &str, is_known: F, never_split: &[String]) -> Vec<CreditPart>
where
    F: Fn(&str) -> bool,
{
    split_inner(credit, &is_known, never_split)
}

/// Guest credits in brackets: "A (feat. B)", "A [ft. B]".
const BRACKETED: &[&str] = &[
    " (featuring ",
    " (feat. ",
    " (feat ",
    " (ft. ",
    " (ft ",
    " (with ",
    " [featuring ",
    " [feat. ",
    " [feat ",
    " [ft. ",
    " [ft ",
];

/// Splits "Main (feat. Guests)" into (main, opener, guests, closer).
fn split_bracketed<'a>(credit: &'a str, lower: &str) -> Option<(&'a str, &'a str, &'a str, &'a str)> {
    let close = credit.chars().last()?;
    for b in BRACKETED {
        let wanted = if b.contains('(') { ')' } else { ']' };
        if close != wanted {
            continue;
        }
        if let Some(pos) = lower.find(b) {
            let (main, opener) = (&credit[..pos], &credit[pos..pos + b.len()]);
            let guests = &credit[pos + b.len()..credit.len() - 1];
            if main.trim().is_empty() || guests.trim().is_empty() {
                return None;
            }
            return Some((main, opener, guests, &credit[credit.len() - 1..]));
        }
    }
    None
}

fn split_inner(credit: &str, is_known: &dyn Fn(&str) -> bool, never_split: &[String]) -> Vec<CreditPart> {
    let credit = credit.trim();
    let single = || vec![CreditPart { name: credit.to_string(), join_phrase: String::new() }];
    if credit.is_empty() || is_protected(credit, never_split) || is_known(credit) {
        return single();
    }

    // Find all separator occurrences (non-overlapping, leftmost first).
    let lower = credit.to_lowercase();
    // Byte offsets must line up between `credit` and `lower`; bail out if lowercasing
    // changed lengths (rare scripts) rather than risk slicing mid-character.
    if lower.len() != credit.len() {
        return single();
    }

    if let Some((main, opener, guests, closer)) = split_bracketed(credit, &lower) {
        let mut parts = split_inner(main, is_known, never_split);
        if let Some(last) = parts.last_mut() {
            last.join_phrase.push_str(opener);
        }
        let mut guest_parts = split_inner(guests, is_known, never_split);
        if let Some(last) = guest_parts.last_mut() {
            last.join_phrase.push_str(closer);
        }
        parts.extend(guest_parts);
        return parts;
    }
    let mut cuts: Vec<(usize, usize)> = Vec::new(); // (start, end) of separator text
    let mut i = 0;
    while i < lower.len() {
        let rest = &lower[i..];
        let mut matched = None;
        for sep in SEPARATORS {
            if rest.starts_with(sep) {
                matched = Some(sep.len());
                break;
            }
        }
        if let Some(len) = matched {
            cuts.push((i, i + len));
            i += len;
        } else {
            i += rest.chars().next().map_or(1, char::len_utf8);
        }
    }
    if cuts.is_empty() {
        return single();
    }

    // Segment boundaries: piece k spans from end of cut k-1 to start of cut k.
    // DP over cut subsets: best[j] = minimal parts covering pieces 0..j where the
    // segment ending at cut j is acceptable.
    let n = cuts.len();
    let seg_start = |k: usize| if k == 0 { 0 } else { cuts[k - 1].1 };
    let seg_end = |k: usize| if k == n { credit.len() } else { cuts[k].0 };
    let acceptable = |from_piece: usize, to_piece: usize| {
        let text = credit[seg_start(from_piece)..seg_end(to_piece)].trim();
        !text.is_empty() && (is_known(text) || is_protected(text, never_split))
    };

    // best[p] = (parts, prev) for a segmentation of pieces 0..p (exclusive end p).
    let mut best: Vec<Option<(usize, usize)>> = vec![None; n + 2];
    best[0] = Some((0, 0));
    for end in 1..=n + 1 {
        for start in 0..end {
            let Some((parts, _)) = best[start] else { continue };
            if acceptable(start, end - 1) {
                let cand = parts + 1;
                if best[end].is_none_or(|(p, _)| cand < p) {
                    best[end] = Some((cand, start));
                }
            }
        }
    }
    let Some((parts, _)) = best[n + 1] else {
        return single();
    };
    if parts < 2 {
        return single();
    }

    // Reconstruct segments.
    let mut bounds = Vec::new();
    let mut end = n + 1;
    while end > 0 {
        let (_, start) = best[end].expect("reconstructed path exists");
        bounds.push((start, end - 1));
        end = start;
    }
    bounds.reverse();
    bounds
        .iter()
        .map(|&(from, to)| {
            let name = credit[seg_start(from)..seg_end(to)].trim().to_string();
            let join_phrase = if to < n { credit[cuts[to].0..cuts[to].1].to_string() } else { String::new() };
            CreditPart { name, join_phrase }
        })
        .collect()
}

fn is_protected(name: &str, extra: &[String]) -> bool {
    let k = artist_key(name);
    DEFAULT_NEVER_SPLIT.iter().any(|n| artist_key(n) == k) || extra.iter().any(|n| artist_key(n) == k)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn known(names: &[&str]) -> impl Fn(&str) -> bool {
        let keys: Vec<String> = names.iter().map(|n| artist_key(n)).collect();
        move |s: &str| keys.contains(&artist_key(s))
    }

    fn names(parts: &[CreditPart]) -> Vec<&str> {
        parts.iter().map(|p| p.name.as_str()).collect()
    }

    #[test]
    fn splits_featuring_when_both_known() {
        let parts = split_credit("Daft Punk feat. Pharrell Williams", known(&["Daft Punk", "Pharrell Williams"]), &[]);
        assert_eq!(names(&parts), ["Daft Punk", "Pharrell Williams"]);
        assert_eq!(parts[0].join_phrase, " feat. ");
        assert_eq!(parts[1].join_phrase, "");
    }

    #[test]
    fn does_not_split_when_a_part_is_unknown() {
        let parts = split_credit("Daft Punk feat. Somebody", known(&["Daft Punk"]), &[]);
        assert_eq!(names(&parts), ["Daft Punk feat. Somebody"]);
    }

    #[test]
    fn never_splits_protected_names() {
        // Even if every fragment is "known".
        let k = known(&["AC", "DC", "Earth", "Wind", "Fire", "Simon", "Garfunkel", "Tyler", "the Creator"]);
        for name in ["AC/DC", "Earth, Wind & Fire", "Simon & Garfunkel", "Tyler, the Creator"] {
            assert_eq!(names(&split_credit(name, &k, &[])), [name], "{name}");
        }
    }

    #[test]
    fn keeps_protected_name_inside_a_longer_credit() {
        let parts = split_credit(
            "Earth, Wind & Fire feat. The Emotions",
            known(&["The Emotions", "Earth", "Wind", "Fire"]),
            &[],
        );
        assert_eq!(names(&parts), ["Earth, Wind & Fire", "The Emotions"]);
    }

    #[test]
    fn user_never_split_list_is_respected() {
        let k = known(&["Kraftklub", "Casper"]);
        let parts = split_credit("Kraftklub & Casper", &k, &["Kraftklub & Casper".to_string()]);
        assert_eq!(names(&parts), ["Kraftklub & Casper"]);
    }

    #[test]
    fn whole_name_known_is_not_split() {
        let parts = split_credit("Simon and Garfunkel", known(&["Simon", "Garfunkel", "Simon and Garfunkel"]), &[]);
        assert_eq!(names(&parts), ["Simon and Garfunkel"]);
    }

    #[test]
    fn three_way_split() {
        let parts = split_credit("A & B feat. C", known(&["A", "B", "C"]), &[]);
        assert_eq!(names(&parts), ["A", "B", "C"]);
        assert_eq!(parts[0].join_phrase, " & ");
        assert_eq!(parts[1].join_phrase, " feat. ");
    }

    #[test]
    fn x_only_splits_with_spaces() {
        let k = known(&["Rex", "Lex", "Calvin Harris", "Dua Lipa"]);
        assert_eq!(names(&split_credit("Calvin Harris x Dua Lipa", &k, &[])), ["Calvin Harris", "Dua Lipa"]);
        assert_eq!(names(&split_credit("Rexlex", &k, &[])), ["Rexlex"]);
    }

    #[test]
    fn bracketed_guests() {
        let parts = split_credit("Dax Rowan (featuring Mira Sol)", |_| false, &[]);
        let names: Vec<_> = parts.iter().map(|p| p.name.as_str()).collect();
        assert_eq!(names, ["Dax Rowan", "Mira Sol"]);
        let rebuilt: String = parts.iter().map(|p| format!("{}{}", p.name, p.join_phrase)).collect();
        assert_eq!(rebuilt, "Dax Rowan (featuring Mira Sol)");
        // "&" and "," only split between known artists; the bracketed guest always splits.
        let known = |n: &str| ["Alba", "Bram", "Cleo", "Dov"].contains(&n);
        let parts = split_credit("Alba & Bram [feat. Cleo, Dov]", known, &[]);
        let names: Vec<_> = parts.iter().map(|p| p.name.as_str()).collect();
        assert_eq!(names, ["Alba", "Bram", "Cleo", "Dov"]);
        // Not a guest credit: a title-like bracket stays whole.
        assert_eq!(split_credit("Orchestra (Live)", |_| false, &[]).len(), 1);
    }
}
