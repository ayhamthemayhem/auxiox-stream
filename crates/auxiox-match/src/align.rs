//! Linking local files to release tracks (MATCH-001, MATCH-002).

use crate::similarity::title_similarity;
use crate::{Alignment, CandidateTrack, LocalTrack, Pair, hungarian};

/// Cost of a pair across a disc boundary: never kept.
const FORBIDDEN: f64 = 1.0e6;
/// Cost of a component with no data on one side.
const UNKNOWN: f64 = 0.5;
const W_DURATION: f64 = 0.40;
const W_TITLE: f64 = 0.35;
const W_NUMBER: f64 = 0.10;
const W_RECORDING: f64 = 0.15;
/// Prefers keeping the release order when everything else is equal.
const TIE_BREAK: f64 = 1.0e-4;
/// A pair is kept when its titles are at least this similar…
const KEEP_TITLE: f64 = 0.8;
/// …or its lengths are at most this far apart, or its numbers or recordings agree.
const KEEP_DURATION_MS: i64 = 30_000;

/// What one local file and one release track have in common.
#[derive(Clone, Debug)]
struct Evidence {
    cost: f64,
    title_similarity: Option<f64>,
    duration_diff_ms: Option<i64>,
    number_agrees: bool,
    recording_agrees: bool,
}

impl Evidence {
    /// Whether anything supports the pair; unsupported pairs are not forced.
    fn supported(&self) -> bool {
        self.recording_agrees
            || self.number_agrees
            || self.title_similarity.is_some_and(|s| s >= KEEP_TITLE)
            || self.duration_diff_ms.is_some_and(|d| d.abs() <= KEEP_DURATION_MS)
    }
}

/// Facts about the release that pair costs need.
struct Release {
    multi_medium: bool,
    first_disc: u32,
    /// 1-based position of each track across all media, for files numbered 1..n over discs.
    absolute: Vec<u32>,
    numbers: Vec<Option<String>>,
}

impl Release {
    fn new(cand: &[CandidateTrack]) -> Self {
        let mut order: Vec<usize> = (0..cand.len()).collect();
        order.sort_by_key(|&j| (cand[j].disc, cand[j].position, j));
        let mut absolute = vec![0; cand.len()];
        for (k, &j) in order.iter().enumerate() {
            absolute[j] = k as u32 + 1;
        }
        let first_disc = cand.iter().map(|c| c.disc).min().unwrap_or(1);
        Release {
            multi_medium: cand.iter().any(|c| c.disc != first_disc),
            first_disc,
            absolute,
            numbers: cand.iter().map(|c| normalize_number(&c.number)).collect(),
        }
    }
}

/// Links local files to release tracks with a minimum-cost assignment (MATCH-001).
///
/// The cost of a pair combines the length difference, [`title_similarity`], track-number
/// agreement (same printed number such as "A1", or the same position on the same disc) and
/// recording-ID agreement; unknown values cost a neutral amount. A file with a disc number
/// can only link to a track on that medium; a file without one can link to any medium.
/// Pairs that nothing supports (titles unlike, lengths more than 30 s apart, no number or
/// recording agreement) are not forced: the file goes to `extra_local` and the track to
/// `missing`. Partial albums are normal (MATCH-002).
pub fn align(local: &[LocalTrack], cand: &[CandidateTrack]) -> Alignment {
    if local.is_empty() || cand.is_empty() {
        return Alignment {
            pairs: Vec::new(),
            extra_local: (0..local.len()).collect(),
            missing: (0..cand.len()).collect(),
        };
    }
    let release = Release::new(cand);
    let (n, m) = (local.len(), cand.len());
    let evidence: Vec<Vec<Option<Evidence>>> = local
        .iter()
        .map(|l| {
            let number = l.number.as_deref().and_then(normalize_number);
            (0..m).map(|j| evaluate(l, number.as_deref(), &cand[j], j, &release)).collect()
        })
        .collect();
    let cost: Vec<Vec<f64>> = evidence
        .iter()
        .enumerate()
        .map(|(i, row)| {
            row.iter()
                .enumerate()
                .map(|(j, e)| match e {
                    Some(e) => e.cost + TIE_BREAK * (i as f64 / n as f64 - j as f64 / m as f64).abs(),
                    None => FORBIDDEN,
                })
                .collect()
        })
        .collect();

    let mut pairs = Vec::new();
    let mut extra_local = Vec::new();
    let mut used = vec![false; m];
    for (i, assigned) in hungarian(&cost).into_iter().enumerate() {
        let kept = assigned.and_then(|j| evidence[i][j].as_ref().filter(|e| e.supported()).map(|e| (j, e)));
        match kept {
            Some((j, e)) => {
                used[j] = true;
                pairs.push(Pair {
                    local: i,
                    candidate: j,
                    duration_diff_ms: e.duration_diff_ms,
                    title_similarity: e.title_similarity.unwrap_or(0.0),
                });
            }
            None => extra_local.push(i),
        }
    }
    pairs.sort_by_key(|p| p.candidate);
    let missing = (0..m).filter(|&j| !used[j]).collect();
    Alignment { pairs, extra_local, missing }
}

/// `None` when the pair crosses a disc boundary.
fn evaluate(
    l: &LocalTrack,
    l_number: Option<&str>,
    c: &CandidateTrack,
    j: usize,
    release: &Release,
) -> Option<Evidence> {
    let l_disc = l.disc.filter(|d| *d > 0);
    if l_disc.is_some_and(|d| d != c.disc) {
        return None;
    }
    // Numbers compare within one disc; a file without a disc counts as on the first one.
    let same_disc = l_disc.map_or(c.disc == release.first_disc, |d| d == c.disc);
    // Files numbered across discs (no disc number, positions 1..n over all media).
    let across = l_disc.is_none() && release.multi_medium;
    let absolute = release.absolute[j];

    let duration_diff_ms = match (l.duration_ms, c.length_ms) {
        (Some(a), Some(b)) if a > 0 && b > 0 => Some(a - b),
        _ => None,
    };
    let duration_cost = duration_diff_ms.map_or(UNKNOWN, duration_cost);

    let title_similarity =
        (!l.title.trim().is_empty() && !c.title.trim().is_empty()).then(|| title_similarity(&l.title, &c.title));
    let title_cost = title_similarity.map_or(UNKNOWN, |s| 1.0 - s);

    let mut number_known = false;
    let mut number_agrees = false;
    if let (Some(ln), Some(cn)) = (l_number, release.numbers[j].as_deref()) {
        number_known = true;
        number_agrees |= same_disc && ln == cn;
        number_agrees |= across && ln == absolute.to_string();
    }
    if let Some(p) = l.position.filter(|p| *p > 0) {
        number_known = true;
        number_agrees |= same_disc && c.position > 0 && p == c.position;
        number_agrees |= across && p == absolute;
    }
    let number_cost = if number_agrees {
        0.0
    } else if number_known {
        1.0
    } else {
        UNKNOWN
    };

    let recording = (!l.recording_ids.is_empty() && !c.recording_id.trim().is_empty())
        .then(|| l.recording_ids.iter().any(|r| r.trim().eq_ignore_ascii_case(c.recording_id.trim())));
    let recording_cost = match recording {
        Some(true) => 0.0,
        Some(false) => 1.0,
        None => UNKNOWN,
    };

    Some(Evidence {
        cost: W_DURATION * duration_cost + W_TITLE * title_cost + W_NUMBER * number_cost + W_RECORDING * recording_cost,
        title_similarity,
        duration_diff_ms,
        number_agrees,
        recording_agrees: recording == Some(true),
    })
}

/// 0 for equal lengths, 0.05 at 3 s, 0.4 at 10 s, 1 from 30 s.
fn duration_cost(diff_ms: i64) -> f64 {
    let s = diff_ms.unsigned_abs() as f64 / 1000.0;
    if s <= 3.0 {
        s / 3.0 * 0.05
    } else if s <= 10.0 {
        0.05 + (s - 3.0) / 7.0 * 0.35
    } else if s <= 30.0 {
        0.4 + (s - 10.0) / 20.0 * 0.6
    } else {
        1.0
    }
}

/// Score value of a length difference: 1 within 3 s, 0.5 at 10 s, 0 from 30 s.
pub(crate) fn duration_value(diff_ms: i64) -> f64 {
    let s = diff_ms.unsigned_abs() as f64 / 1000.0;
    if s <= 3.0 {
        1.0
    } else if s <= 10.0 {
        1.0 - 0.5 * (s - 3.0) / 7.0
    } else if s <= 30.0 {
        0.5 * (30.0 - s) / 20.0
    } else {
        0.0
    }
}

/// "03" → "3", "a1" → "A1", "3/12" → "3", " B 02 " → "B2"; `None` when empty.
fn normalize_number(s: &str) -> Option<String> {
    let s = s.split('/').next().unwrap_or("");
    let mut out = String::new();
    let mut digits = String::new();
    let flush = |digits: &mut String, out: &mut String| {
        if !digits.is_empty() {
            let trimmed = digits.trim_start_matches('0');
            out.push_str(if trimmed.is_empty() { "0" } else { trimmed });
            digits.clear();
        }
    };
    for ch in s.chars() {
        if ch.is_ascii_digit() {
            digits.push(ch);
            continue;
        }
        flush(&mut digits, &mut out);
        if ch.is_alphanumeric() {
            out.extend(ch.to_uppercase());
        } else if !ch.is_whitespace() && ch != '.' {
            out.push(ch);
        }
    }
    flush(&mut digits, &mut out);
    (!out.is_empty()).then_some(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn lt(title: &str, secs: i64) -> LocalTrack {
        LocalTrack { title: title.into(), duration_ms: Some(secs * 1000), ..Default::default() }
    }

    fn ct(disc: u32, position: u32, title: &str, secs: i64) -> CandidateTrack {
        CandidateTrack {
            disc,
            position,
            number: position.to_string(),
            title: title.into(),
            length_ms: Some(secs * 1000),
            recording_id: String::new(),
        }
    }

    #[test]
    fn numbers_normalise() {
        assert_eq!(normalize_number("03").as_deref(), Some("3"));
        assert_eq!(normalize_number("a1").as_deref(), Some("A1"));
        assert_eq!(normalize_number("A01").as_deref(), Some("A1"));
        assert_eq!(normalize_number("3/12").as_deref(), Some("3"));
        assert_eq!(normalize_number(" B 02 ").as_deref(), Some("B2"));
        assert_eq!(normalize_number("0").as_deref(), Some("0"));
        assert_eq!(normalize_number("").as_deref(), None);
        assert_eq!(normalize_number("1-03").as_deref(), Some("1-3"));
    }

    #[test]
    fn duration_curves() {
        assert_eq!(duration_value(0), 1.0);
        assert_eq!(duration_value(-3000), 1.0);
        assert!((duration_value(10_000) - 0.5).abs() < 1e-9);
        assert_eq!(duration_value(30_000), 0.0);
        assert_eq!(duration_value(95_000), 0.0);
        assert!(duration_cost(0) < duration_cost(2000));
        assert!(duration_cost(2000) < duration_cost(9000));
        assert_eq!(duration_cost(31_000), 1.0);
    }

    #[test]
    fn empty_sides() {
        let a = align(&[], &[ct(1, 1, "A", 100)]);
        assert_eq!((a.pairs.len(), a.extra_local.len(), a.missing), (0, 0, vec![0]));
        let a = align(&[lt("A", 100)], &[]);
        assert_eq!((a.pairs.len(), a.extra_local, a.missing.len()), (0, vec![0], 0));
    }

    #[test]
    fn reordered_files_align_by_title_and_length() {
        let cand = [ct(1, 1, "Tidewater", 214), ct(1, 2, "Cormorant", 241), ct(1, 3, "The Long Pier", 305)];
        let local = [lt("The Long Pier", 305), lt("Tidewater", 214), lt("Cormorant", 242)];
        let a = align(&local, &cand);
        let got: Vec<(usize, usize)> = a.pairs.iter().map(|p| (p.local, p.candidate)).collect();
        assert_eq!(got, vec![(1, 0), (2, 1), (0, 2)]);
        assert_eq!(a.pairs[1].duration_diff_ms, Some(1000));
        assert_eq!(a.pairs[0].title_similarity, 1.0);
    }

    #[test]
    fn unsupported_pairs_are_not_forced() {
        let cand = [ct(1, 1, "Tidewater", 214), ct(1, 2, "Cormorant", 241)];
        let local = [lt("Tidewater", 214), lt("Answering Machine", 42)];
        let a = align(&local, &cand);
        assert_eq!(a.pairs.len(), 1);
        assert_eq!(a.extra_local, vec![1]);
        assert_eq!(a.missing, vec![1]);
    }

    #[test]
    fn recording_ids_decide_between_equal_tracks() {
        let mut cand = [ct(1, 1, "", 200), ct(1, 2, "", 200)];
        cand[0].recording_id = "rec-a".into();
        cand[1].recording_id = "rec-b".into();
        let mut local = [lt("", 200), lt("", 200)];
        local[0].recording_ids = vec!["REC-B".into()];
        local[1].recording_ids = vec!["rec-a".into(), "rec-x".into()];
        let a = align(&local, &cand);
        let got: Vec<(usize, usize)> = a.pairs.iter().map(|p| (p.local, p.candidate)).collect();
        assert_eq!(got, vec![(1, 0), (0, 1)]);
    }

    #[test]
    fn disc_number_is_a_hard_boundary() {
        // The file on disc 2 has the title and length of a disc-1 track; it may not take it.
        let cand = [ct(1, 1, "Alpha", 200), ct(2, 1, "Beta", 260)];
        let mut stray = lt("Alpha", 200);
        stray.disc = Some(2);
        let a = align(&[stray.clone()], &cand);
        assert_eq!(a.pairs.len(), 0, "{a:?}");
        assert_eq!(a.extra_local, vec![0]);
        // Without a disc number it may.
        stray.disc = None;
        let a = align(&[stray], &cand);
        assert_eq!(a.pairs[0].candidate, 0);
    }

    #[test]
    fn files_numbered_across_discs() {
        let cand = [ct(1, 1, "", 200), ct(1, 2, "", 200), ct(2, 1, "", 200), ct(2, 2, "", 200)];
        let local: Vec<LocalTrack> = (1..=4)
            .rev()
            .map(|p| LocalTrack { position: Some(p), duration_ms: Some(200_000), ..Default::default() })
            .collect();
        let a = align(&local, &cand);
        let got: Vec<(usize, usize)> = a.pairs.iter().map(|p| (p.local, p.candidate)).collect();
        assert_eq!(got, vec![(3, 0), (2, 1), (1, 2), (0, 3)]);
    }
}
