//! Scoring a candidate release against a local album (§6.4 step 5).

use auxiox_core::normalize::{fold, key, split_edition};

use crate::align::{align, duration_value};
use crate::similarity::{jaro_winkler, name_similarity, similarity_value, title_similarity};
use crate::{Alignment, Candidate, LocalAlbum, Pair, Score, ScorePart, Weights};

const NO_DATA: &str = "no data";
/// Album-title factor when only one side carries edition notes ("Meridian (Deluxe Remaster)"
/// against "Meridian").
const EDITION_MISSING: f64 = 0.7;
/// Album-title factor when both carry edition notes and they differ.
const EDITION_DIFFERS: f64 = 0.8;

/// Value and detail of a part, `None` when there is no data to compare.
type Outcome = Option<(f64, String)>;

/// Scores `cand` against `local`.
///
/// Aligns the files first ([`align`]), then rates each signal from 0 to 1: track count,
/// track lengths, track titles, album title, album artist, barcode / catalogue number /
/// label, year, format, disc count and fingerprints. Parts with no data on either side get
/// weight 0 ("no data") and the other weights are renormalised, so the total stays in 0..1.
/// Files that align to nothing count against the length, title and fingerprint parts and
/// against the track count; release tracks without a file only count against the track
/// count, and not when the local album states the full track count (partial albums).
pub fn score(local: &LocalAlbum, cand: &Candidate, w: &Weights) -> Score {
    let alignment = align(&local.tracks, &cand.tracks);
    let mut by_local: Vec<Option<&Pair>> = vec![None; local.tracks.len()];
    for p in &alignment.pairs {
        by_local[p.local] = Some(p);
    }
    let parts = [
        ("track_count", "Track count", w.track_count, track_count(local, cand)),
        ("durations", "Track lengths", w.durations, durations(local, &by_local)),
        ("track_titles", "Track titles", w.track_titles, track_titles(local, cand, &by_local)),
        ("album_title", "Album title", w.album_title, album_title(local, cand)),
        ("album_artist", "Album artist", w.album_artist, album_artist(local, cand)),
        ("identifiers", "Barcode / catalogue number", w.identifiers, identifiers(local, cand)),
        ("year", "Year", w.year, year(local, cand)),
        ("format", "Format", w.format, format(local, cand)),
        ("disc_count", "Disc count", w.disc_count, disc_count(local, cand)),
        ("fingerprints", "Fingerprints", w.fingerprints, fingerprints(local, cand, &by_local)),
    ];
    let usable = |w: f64| if w.is_finite() && w > 0.0 { w } else { 0.0 };
    let sum: f64 = parts.iter().filter(|p| p.3.is_some()).map(|p| usable(p.2)).sum();
    // Weighted sum first, divided once, so a perfect match totals exactly 1.
    let mut weighted = 0.0;
    let parts = parts
        .into_iter()
        .map(|(key, label, w, outcome)| {
            let (value, weight, detail) = match outcome {
                Some((value, detail)) => {
                    let value = if value.is_finite() { value.clamp(0.0, 1.0) } else { 0.0 };
                    weighted += value * usable(w);
                    (value, if sum > 0.0 { usable(w) / sum } else { 0.0 }, detail)
                }
                None => (0.0, 0.0, NO_DATA.to_string()),
            };
            ScorePart { key: key.into(), label: label.into(), value, weight, detail }
        })
        .collect();
    let total = if sum > 0.0 { (weighted / sum).clamp(0.0, 1.0) } else { 0.0 };
    let summary = summary(local, cand, &alignment);
    Score { total, parts, alignment, summary }
}

/// Local count (files, or the stated total when larger) against the release's tracks.
fn track_count(local: &LocalAlbum, cand: &Candidate) -> Outcome {
    let files = local.tracks.len();
    let stated = local.total_tracks.map(|t| t as usize).filter(|t| *t > 0);
    let release = cand.tracks.len();
    if release == 0 || (files == 0 && stated.is_none()) {
        return None;
    }
    let expected = stated.unwrap_or(files).max(files);
    let value = if release == expected {
        1.0
    } else if release < files {
        // The release cannot hold all the files.
        (release as f64 / files as f64).powi(3)
    } else {
        let (lo, hi) = (release.min(expected), release.max(expected));
        (lo as f64 / hi as f64).powi(2)
    };
    let have = match stated {
        Some(s) if s > files => format!("{files} of {s} tracks present"),
        _ => format!("{files} file{}", plural(files)),
    };
    Some((value, format!("{have}, release has {release} track{}", plural(release))))
}

fn durations(local: &LocalAlbum, by_local: &[Option<&Pair>]) -> Outcome {
    let (mut n, mut sum, mut within3, mut within10, mut further, mut unaligned) = (0usize, 0.0, 0, 0, 0, 0);
    for (t, pair) in local.tracks.iter().zip(by_local) {
        if t.duration_ms.is_none_or(|d| d <= 0) {
            continue;
        }
        match pair {
            Some(p) => {
                let Some(d) = p.duration_diff_ms else { continue };
                n += 1;
                sum += duration_value(d);
                match d.unsigned_abs() {
                    0..=3000 => within3 += 1,
                    3001..=10_000 => within10 += 1,
                    _ => further += 1,
                }
            }
            None => {
                n += 1;
                unaligned += 1;
            }
        }
    }
    if n == 0 {
        return None;
    }
    let mut detail = format!("{within3} of {n} within 3 s");
    if within10 > 0 {
        detail.push_str(&format!(", {within10} within 10 s"));
    }
    if further > 0 {
        detail.push_str(&format!(", {further} further off"));
    }
    if unaligned > 0 {
        detail.push_str(&format!(", {unaligned} not aligned"));
    }
    Some((sum / n as f64, detail))
}

fn track_titles(local: &LocalAlbum, cand: &Candidate, by_local: &[Option<&Pair>]) -> Outcome {
    let (mut n, mut sum, mut raw_sum, mut compared, mut unaligned) = (0usize, 0.0, 0.0, 0usize, 0usize);
    for (t, pair) in local.tracks.iter().zip(by_local) {
        if t.title.trim().is_empty() {
            continue;
        }
        match pair {
            Some(p) => {
                if cand.tracks[p.candidate].title.trim().is_empty() {
                    continue;
                }
                n += 1;
                compared += 1;
                sum += similarity_value(p.title_similarity);
                raw_sum += p.title_similarity;
            }
            None => {
                n += 1;
                unaligned += 1;
            }
        }
    }
    if n == 0 {
        return None;
    }
    let mut detail = if compared > 0 {
        format!("{} % average similarity over {compared} track{}", pct(raw_sum / compared as f64), plural(compared))
    } else {
        "no titles compared".to_string()
    };
    if unaligned > 0 {
        detail.push_str(&format!(", {unaligned} not aligned"));
    }
    Some((sum / n as f64, detail))
}

fn album_title(local: &LocalAlbum, cand: &Candidate) -> Outcome {
    let l = local.title.as_deref().map(str::trim).filter(|s| !s.is_empty())?;
    let c = Some(cand.title.trim()).filter(|s| !s.is_empty())?;
    let (ln, lnote) = split_edition(l);
    let (cn, cnote) = split_edition(c);
    let base = title_similarity(&ln, &cn);
    let (factor, note) = match (lnote, cnote) {
        (None, None) => (1.0, ""),
        (Some(a), Some(b)) => {
            let (ka, kb) = (key(&a), key(&b));
            if ka == kb || jaro_winkler(&ka, &kb) >= 0.9 {
                (1.0, "")
            } else {
                (EDITION_DIFFERS, ", edition notes differ")
            }
        }
        _ => (EDITION_MISSING, ", edition notes on one side only"),
    };
    let sim = base * factor;
    Some((similarity_value(sim), format!("{} % similar{note}", pct(sim))))
}

fn album_artist(local: &LocalAlbum, cand: &Candidate) -> Outcome {
    let sim = name_similarity(local.artist.as_deref()?, &cand.artist)?;
    Some((similarity_value(sim), format!("{} % similar", pct(sim))))
}

/// Barcode, catalogue number and (at half weight) label. A matching barcode settles it.
fn identifiers(local: &LocalAlbum, cand: &Candidate) -> Outcome {
    let mut notes: Vec<&str> = Vec::new();
    let (mut sum, mut weight) = (0.0, 0.0);
    let mut barcode_matches = false;
    if let (Some(l), Some(c)) =
        (local.barcode.as_deref().and_then(barcode_key), cand.barcode.as_deref().and_then(barcode_key))
    {
        barcode_matches = l == c;
        weight += 1.0;
        if barcode_matches {
            sum += 1.0;
            notes.push("barcode matches");
        } else {
            notes.push("barcode differs");
        }
    }
    if let Some(l) = local.catalog_number.as_deref().and_then(catalog_key) {
        let cands: Vec<String> = cand.catalog_numbers.iter().filter_map(|c| catalog_key(c)).collect();
        if !cands.is_empty() {
            weight += 1.0;
            if cands.contains(&l) {
                sum += 1.0;
                notes.push("catalogue number matches");
            } else {
                notes.push("catalogue number differs");
            }
        }
    }
    if let Some(l) = local.label.as_deref().and_then(label_key) {
        let best = cand
            .labels
            .iter()
            .filter_map(|c| label_key(c))
            .map(|c| if c == l { 1.0 } else { jaro_winkler(&l, &c) })
            .fold(None, |acc: Option<f64>, s| Some(acc.map_or(s, |a| a.max(s))));
        if let Some(best) = best {
            weight += 0.5;
            sum += 0.5 * similarity_value(best);
            notes.push(if best >= 0.9 { "label matches" } else { "label differs" });
        }
    }
    if weight == 0.0 {
        return None;
    }
    let value = if barcode_matches { 1.0 } else { sum / weight };
    Some((value, notes.join(", ")))
}

fn year(local: &LocalAlbum, cand: &Candidate) -> Outcome {
    let l = local.year.filter(|y| *y > 0)?;
    let c = cand.year.filter(|y| *y > 0)?;
    let value = match (l - c).unsigned_abs() {
        0 => 1.0,
        1 => 0.7,
        2 => 0.4,
        3..=5 => 0.2,
        _ => 0.0,
    };
    let detail = if l == c { format!("{l} on both") } else { format!("{l} vs {c}") };
    Some((value, detail))
}

/// Share of the release's media whose kind (CD, vinyl, digital, …) the local format names.
fn format(local: &LocalAlbum, cand: &Candidate) -> Outcome {
    let l = local.format.as_deref().map(str::trim).filter(|s| !s.is_empty())?;
    let local_kinds: Vec<String> = l.split([';', ',', '/', '+']).filter_map(format_kind).collect();
    let media: Vec<String> = cand.media_formats.iter().filter_map(|f| format_kind(f)).collect();
    if local_kinds.is_empty() || media.is_empty() {
        return None;
    }
    let same = media.iter().filter(|m| local_kinds.contains(m)).count();
    let release = cand.media_formats.iter().map(|f| f.trim()).filter(|f| !f.is_empty()).collect::<Vec<_>>().join(" + ");
    Some((same as f64 / media.len() as f64, format!("{l} vs {release}")))
}

fn format_kind(s: &str) -> Option<String> {
    let f = fold(s.trim());
    if f.is_empty() {
        return None;
    }
    let kind = if f.contains("vinyl") || f.contains('"') || f.contains('″') {
        "vinyl"
    } else if f.contains("sacd") {
        "sacd"
    } else if f.contains("cd") {
        "cd"
    } else if ["digital", "file", "download", "web", "stream"].iter().any(|w| f.contains(w)) {
        "digital"
    } else if f.contains("cassette") {
        "cassette"
    } else if f.contains("blu-ray") || f.contains("bluray") {
        "blu-ray"
    } else if f.contains("dvd") {
        "dvd"
    } else {
        return Some(key(&f)).filter(|k| !k.is_empty());
    };
    Some(kind.to_string())
}

fn disc_count(local: &LocalAlbum, cand: &Candidate) -> Outcome {
    let l = local
        .disc_count
        .filter(|d| *d > 0)
        .or_else(|| local.tracks.iter().filter_map(|t| t.disc.filter(|d| *d > 0)).max())? as usize;
    let mut discs: Vec<u32> = cand.tracks.iter().map(|t| t.disc).collect();
    discs.sort_unstable();
    discs.dedup();
    let c = cand.media_formats.len().max(discs.len());
    if c == 0 {
        return None;
    }
    let value = if l == c {
        1.0
    } else if l < c {
        0.4
    } else {
        0.0
    };
    Some((value, format!("{l} local, {c} on the release")))
}

/// Share of files with recording IDs whose IDs contain their release track's recording.
fn fingerprints(local: &LocalAlbum, cand: &Candidate, by_local: &[Option<&Pair>]) -> Outcome {
    let (mut n, mut agree) = (0usize, 0usize);
    for (t, pair) in local.tracks.iter().zip(by_local) {
        if t.recording_ids.is_empty() {
            continue;
        }
        match pair {
            Some(p) => {
                let rec = cand.tracks[p.candidate].recording_id.trim();
                if rec.is_empty() {
                    continue;
                }
                n += 1;
                if t.recording_ids.iter().any(|r| r.trim().eq_ignore_ascii_case(rec)) {
                    agree += 1;
                }
            }
            None => n += 1,
        }
    }
    if n == 0 {
        return None;
    }
    Some((agree as f64 / n as f64, format!("{agree} of {n} files share the recording")))
}

fn summary(local: &LocalAlbum, cand: &Candidate, a: &Alignment) -> String {
    let mut parts = vec![format!("{}/{} tracks aligned", a.pairs.len(), local.tracks.len())];
    if !a.missing.is_empty() {
        parts.push(format!("{} of {} release tracks missing", a.missing.len(), cand.tracks.len()));
    }
    if !a.extra_local.is_empty() {
        parts.push(format!("{} extra file{}", a.extra_local.len(), plural(a.extra_local.len())));
    }
    if let Some(max) = a.pairs.iter().filter_map(|p| p.duration_diff_ms.map(i64::unsigned_abs)).max() {
        parts.push(match max {
            0..=3000 => "lengths within 3 s".to_string(),
            3001..=10_000 => "lengths within 10 s".to_string(),
            _ => format!("lengths off by up to {} s", (max + 500) / 1000),
        });
    }
    let titled: Vec<f64> = a
        .pairs
        .iter()
        .filter(|p| !local.tracks[p.local].title.trim().is_empty() && !cand.tracks[p.candidate].title.trim().is_empty())
        .map(|p| p.title_similarity)
        .collect();
    if !titled.is_empty() {
        parts.push(format!("titles {} % similar", pct(titled.iter().sum::<f64>() / titled.len() as f64)));
    }
    parts.join(", ")
}

fn barcode_key(s: &str) -> Option<String> {
    let digits: String = s.chars().filter(char::is_ascii_digit).collect();
    // UPC-A and EAN-13 differ by a leading zero.
    Some(digits.trim_start_matches('0').to_string()).filter(|d| !d.is_empty())
}

fn catalog_key(s: &str) -> Option<String> {
    let k: String = key(s).chars().filter(|c| !c.is_whitespace()).collect();
    Some(k).filter(|k| !k.is_empty() && k != "none")
}

fn label_key(s: &str) -> Option<String> {
    const GENERIC: &[&str] = &["records", "recordings", "record", "music", "label", "ltd", "inc", "llc", "gmbh"];
    let k = key(s);
    if matches!(k.as_str(), "no label" | "none" | "not on label") {
        return None;
    }
    let words: Vec<&str> = k.split(' ').filter(|w| !w.is_empty() && !GENERIC.contains(w)).collect();
    let out = if words.is_empty() { k } else { words.join(" ") };
    Some(out).filter(|o| !o.is_empty())
}

fn pct(x: f64) -> String {
    format!("{:.0}", (x * 100.0).clamp(0.0, 100.0))
}

fn plural(n: usize) -> &'static str {
    if n == 1 { "" } else { "s" }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn identifier_keys() {
        assert_eq!(barcode_key("5 060000 000417"), barcode_key("05060000000417"));
        assert_eq!(barcode_key("[none]"), None);
        assert_eq!(catalog_key("DW-041"), catalog_key("dw 041"));
        assert_eq!(catalog_key("[none]"), None);
        assert_eq!(label_key("Driftwood Records"), label_key("Driftwood"));
        assert_eq!(label_key("[no label]"), None);
    }

    #[test]
    fn format_kinds() {
        assert_eq!(format_kind("12\" Vinyl").as_deref(), Some("vinyl"));
        assert_eq!(format_kind("Vinyl").as_deref(), Some("vinyl"));
        assert_eq!(format_kind("CD").as_deref(), Some("cd"));
        assert_eq!(format_kind("Enhanced CD").as_deref(), Some("cd"));
        assert_eq!(format_kind("Hybrid SACD").as_deref(), Some("sacd"));
        assert_eq!(format_kind("Digital Media").as_deref(), Some("digital"));
        assert_eq!(format_kind("Cassette").as_deref(), Some("cassette"));
        assert_eq!(format_kind(" ").as_deref(), None);
    }

    #[test]
    fn album_titles_are_edition_aware() {
        let local = |t: &str| LocalAlbum { title: Some(t.into()), ..Default::default() };
        let cand = |t: &str| Candidate { title: t.into(), ..Default::default() };
        let same = album_title(&local("Meridian (Deluxe Remaster)"), &cand("Meridian (Deluxe Remaster)")).unwrap();
        let one_side = album_title(&local("Meridian (Deluxe Remaster)"), &cand("Meridian")).unwrap();
        let plain = album_title(&local("Meridian"), &cand("Meridian")).unwrap();
        assert_eq!(same.0, 1.0);
        assert_eq!(plain.0, 1.0);
        assert!(one_side.0 < 0.6, "{one_side:?}");
        assert!(album_title(&local("Hollow Coast"), &cand("Lighthouse Songs")).unwrap().0 < 0.3);
        assert!(album_title(&LocalAlbum::default(), &cand("Meridian")).is_none());
    }
}
