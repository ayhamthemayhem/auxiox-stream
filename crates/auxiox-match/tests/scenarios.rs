//! Scenarios that mirror the fixture library (§13.2, crates/auxiox-fixtures/src/library.rs).

use auxiox_match::{Candidate, CandidateTrack, Decision, LocalAlbum, LocalTrack, Score, Weights, decide, score};

const AUTO_ACCEPT: f64 = 0.90;
const REVIEW: f64 = 0.60;

const HOLLOW_COAST: &[(&str, f64)] = &[
    ("Tidewater", 214.0),
    ("Salt in the Lamps", 187.0),
    ("Breakwater Hymn", 263.0),
    ("Low Tide Radio", 198.0),
    ("Cormorant", 241.0),
    ("The Long Pier", 305.0),
    ("Harbour Lights Out", 176.0),
    ("Hollow Coast", 322.0),
];

const MERIDIAN: &[(&str, f64)] = &[
    ("First Light", 201.0),
    ("Parallax", 233.0),
    ("Meridian", 287.0),
    ("Glass Weather", 219.0),
    ("Northbound", 245.0),
    ("Equinox", 268.0),
];
const MERIDIAN_BONUS: &[(&str, f64)] =
    &[("Parallax (Demo)", 212.0), ("Undertow (Outtake)", 194.0), ("Meridian (Live in Oslo)", 341.0)];

fn ms(secs: f64) -> i64 {
    (secs * 1000.0).round() as i64
}

fn recording(release: &str, title: &str) -> String {
    format!("recording:{release}:{title}")
}

/// A release with one medium per entry, numbered 1..n per medium.
fn release(id: &str, title: &str, artist: &str, media: &[(&str, &[(&str, f64)])]) -> Candidate {
    let mut tracks = Vec::new();
    for (d, (_, list)) in media.iter().enumerate() {
        for (p, (t, secs)) in list.iter().enumerate() {
            tracks.push(CandidateTrack {
                disc: d as u32 + 1,
                position: p as u32 + 1,
                number: (p + 1).to_string(),
                title: t.to_string(),
                length_ms: Some(ms(*secs)),
                recording_id: recording(id, t),
            });
        }
    }
    Candidate {
        id: id.into(),
        title: title.into(),
        artist: artist.into(),
        tracks,
        media_formats: media.iter().map(|(f, _)| f.to_string()).collect(),
        ..Default::default()
    }
}

/// Files numbered 1..n, as tagged or parsed from "01 - Title" file names.
fn files(list: &[(&str, f64)], disc: Option<u32>) -> Vec<LocalTrack> {
    list.iter()
        .enumerate()
        .map(|(i, (t, secs))| LocalTrack {
            disc,
            position: Some(i as u32 + 1),
            number: Some((i + 1).to_string()),
            title: t.to_string(),
            duration_ms: Some(ms(*secs)),
            recording_ids: Vec::new(),
        })
        .collect()
}

fn hollow_coast_release() -> Candidate {
    Candidate {
        barcode: Some("5060000000417".into()),
        catalog_numbers: vec!["DW-041".into()],
        labels: vec!["Driftwood Records".into()],
        year: Some(2011),
        country: Some("GB".into()),
        search_score: Some(1.0),
        ..release("hollow-coast", "Hollow Coast", "The Lanterns", &[("CD", HOLLOW_COAST)])
    }
}

/// Fixture 1: tagged by Picard, with recording IDs.
fn picard_hollow_coast() -> LocalAlbum {
    let mut tracks = files(HOLLOW_COAST, None);
    for t in &mut tracks {
        t.recording_ids = vec![recording("hollow-coast", &t.title)];
    }
    LocalAlbum {
        title: Some("Hollow Coast".into()),
        artist: Some("The Lanterns".into()),
        tracks,
        total_tracks: Some(8),
        disc_count: None,
        barcode: Some("5060000000417".into()),
        catalog_number: Some("DW-041".into()),
        label: Some("Driftwood Records".into()),
        year: Some(2011),
        format: Some("CD".into()),
    }
}

fn part<'a>(s: &'a Score, key: &str) -> &'a auxiox_match::ScorePart {
    s.parts.iter().find(|p| p.key == key).unwrap_or_else(|| panic!("no part {key}"))
}

fn pairs(s: &Score) -> Vec<(usize, usize)> {
    s.alignment.pairs.iter().map(|p| (p.local, p.candidate)).collect()
}

fn assert_well_formed(s: &Score) {
    assert!((0.0..=1.0).contains(&s.total), "{s:#?}");
    assert_eq!(s.parts.len(), 10);
    let sum: f64 = s.parts.iter().map(|p| p.weight).sum();
    assert!((sum - 1.0).abs() < 1e-9, "weights sum to {sum}");
    for p in &s.parts {
        assert!((0.0..=1.0).contains(&p.value), "{p:?}");
        if p.weight == 0.0 {
            assert_eq!(p.detail, "no data", "{p:?}");
        }
    }
    let recomputed: f64 = s.parts.iter().map(|p| p.value * p.weight).sum();
    assert!((recomputed - s.total).abs() < 1e-9);
}

#[test]
fn picard_tagged_album_is_accepted() {
    let s = score(&picard_hollow_coast(), &hollow_coast_release(), &Weights::default());
    assert_well_formed(&s);
    assert!(s.total >= 0.90, "{s:#?}");
    assert_eq!(decide(s.total, AUTO_ACCEPT, REVIEW), Decision::Accept);
    assert_eq!(pairs(&s), (0..8).map(|i| (i, i)).collect::<Vec<_>>());
    assert!(s.alignment.extra_local.is_empty() && s.alignment.missing.is_empty());
    assert_eq!(part(&s, "durations").detail, "8 of 8 within 3 s");
    assert_eq!(part(&s, "fingerprints").value, 1.0);
    assert_eq!(part(&s, "identifiers").value, 1.0);
    assert_eq!(s.summary, "8/8 tracks aligned, lengths within 3 s, titles 100 % similar");
}

#[test]
fn untagged_album_matches_on_titles_and_durations() {
    // Fixture 2: no tags; titles from "01 - Tidewater" file names, no album title or artist.
    for with_positions in [true, false] {
        let mut tracks = files(HOLLOW_COAST, None);
        for t in &mut tracks {
            t.number = None;
            if !with_positions {
                t.position = None;
            }
        }
        let local = LocalAlbum { tracks, ..Default::default() };
        let s = score(&local, &hollow_coast_release(), &Weights::default());
        assert_well_formed(&s);
        assert!(s.total >= 0.90, "{s:#?}");
        assert_eq!(pairs(&s), (0..8).map(|i| (i, i)).collect::<Vec<_>>());
        for key in ["album_title", "album_artist", "identifiers", "year", "format", "disc_count", "fingerprints"] {
            assert_eq!(part(&s, key).weight, 0.0, "{key}");
            assert_eq!(part(&s, key).detail, "no data");
        }
    }
}

#[test]
fn durations_off_by_two_seconds_still_accept() {
    let mut local = picard_hollow_coast();
    for (i, t) in local.tracks.iter_mut().enumerate() {
        let shift = if i % 2 == 0 { 2000 } else { -2000 };
        t.duration_ms = t.duration_ms.map(|d| d + shift);
    }
    let s = score(&local, &hollow_coast_release(), &Weights::default());
    assert_eq!(decide(s.total, AUTO_ACCEPT, REVIEW), Decision::Accept, "{s:#?}");
    assert_eq!(part(&s, "durations").value, 1.0);
    assert!(s.alignment.pairs.iter().all(|p| p.duration_diff_ms.unwrap().abs() == 2000));
}

#[test]
fn lengths_off_by_more_lower_the_score() {
    let base = score(&picard_hollow_coast(), &hollow_coast_release(), &Weights::default()).total;
    let mut local = picard_hollow_coast();
    for t in &mut local.tracks {
        t.duration_ms = t.duration_ms.map(|d| d + 8000);
    }
    let s = score(&local, &hollow_coast_release(), &Weights::default());
    assert!(s.total < base);
    assert_eq!(s.alignment.pairs.len(), 8);
    assert!(s.summary.contains("lengths within 10 s"), "{}", s.summary);
}

#[test]
fn wrong_album_with_same_track_count_is_rejected() {
    let other: &[(&str, f64)] = &[
        ("Signal Fires", 251.0),
        ("Foghorn", 168.0),
        ("Keeper's Log", 290.0),
        ("Night Ferry", 222.0),
        ("Gannet", 205.0),
        ("Lamp Room", 277.0),
        ("Shipping Forecast", 193.0),
        ("Lighthouse Songs", 348.0),
    ];
    let cand = Candidate {
        barcode: Some("5060000000622".into()),
        catalog_numbers: vec!["DW-062".into()],
        labels: vec!["Driftwood Records".into()],
        year: Some(2014),
        ..release("lighthouse-songs", "Lighthouse Songs", "The Lanterns", &[("CD", other)])
    };
    let s = score(&picard_hollow_coast(), &cand, &Weights::default());
    assert_well_formed(&s);
    assert!(s.total < 0.60, "{s:#?}");
    assert_eq!(decide(s.total, AUTO_ACCEPT, REVIEW), Decision::Reject);

    // Untagged, the same wrong release is rejected on titles and lengths alone.
    let local = LocalAlbum { tracks: files(HOLLOW_COAST, None), ..Default::default() };
    let s = score(&local, &cand, &Weights::default());
    assert!(s.total < 0.60, "{s:#?}");
}

const HALF_LIGHT: &[(&str, f64)] = &[
    ("Marsh", 201.0),
    ("Reeds", 189.0),
    ("Peat Smoke", 214.0),
    ("Lantern Path", 247.0),
    ("Will-o'-the-Wisp", 233.0),
    ("Heron", 176.0),
    ("Drowned Bells", 265.0),
    ("Half Light", 301.0),
];

fn partial_half_light() -> LocalAlbum {
    // Fixture 11: tracks 1, 2 and 5 of 8.
    let tracks = [0usize, 1, 4]
        .iter()
        .map(|&i| LocalTrack {
            position: Some(i as u32 + 1),
            number: Some((i + 1).to_string()),
            title: HALF_LIGHT[i].0.into(),
            duration_ms: Some(ms(HALF_LIGHT[i].1)),
            ..Default::default()
        })
        .collect();
    LocalAlbum {
        title: Some("Half Light".into()),
        artist: Some("Fen Lights".into()),
        tracks,
        total_tracks: Some(8),
        year: Some(2009),
        ..Default::default()
    }
}

fn half_light_release() -> Candidate {
    Candidate { year: Some(2009), ..release("half-light", "Half Light", "Fen Lights", &[("CD", HALF_LIGHT)]) }
}

#[test]
fn partial_album_scores_high_with_missing_tracks() {
    let s = score(&partial_half_light(), &half_light_release(), &Weights::default());
    assert_well_formed(&s);
    assert!(s.total >= 0.90, "{s:#?}");
    assert_eq!(pairs(&s), vec![(0, 0), (1, 1), (2, 4)]);
    assert_eq!(s.alignment.missing, vec![2, 3, 5, 6, 7]);
    assert!(s.alignment.extra_local.is_empty());
    assert_eq!(part(&s, "track_count").value, 1.0);
    assert_eq!(part(&s, "track_count").detail, "3 of 8 tracks present, release has 8 tracks");
    assert_eq!(
        s.summary,
        "3/3 tracks aligned, 5 of 8 release tracks missing, lengths within 3 s, titles 100 % similar"
    );
}

#[test]
fn partial_album_with_an_unrelated_file() {
    let mut local = partial_half_light();
    local.tracks.push(LocalTrack {
        position: Some(9),
        title: "Answering Machine".into(),
        duration_ms: Some(42_000),
        ..Default::default()
    });
    let s = score(&local, &half_light_release(), &Weights::default());
    assert_eq!(s.alignment.extra_local, vec![3]);
    assert_eq!(s.alignment.missing.len(), 5);
    assert!(s.total < score(&partial_half_light(), &half_light_release(), &Weights::default()).total);
}

const NIGHT_SHIFT: &[(&str, &str, f64)] = &[
    ("A1", "Neon Gutter", 245.0),
    ("A2", "Overpass", 212.0),
    ("A3", "Graveyard Shift", 287.0),
    ("B1", "Dawn Patrol", 233.0),
    ("B2", "Last Train", 301.0),
];

fn night_shift_release() -> Candidate {
    let tracks = NIGHT_SHIFT
        .iter()
        .enumerate()
        .map(|(i, (n, t, secs))| CandidateTrack {
            disc: 1,
            position: i as u32 + 1,
            number: n.to_string(),
            title: t.to_string(),
            length_ms: Some(ms(*secs)),
            recording_id: recording("night-shift", t),
        })
        .collect();
    Candidate {
        id: "night-shift".into(),
        title: "Night Shift".into(),
        artist: "Nightjar".into(),
        tracks,
        media_formats: vec!["12\" Vinyl".into()],
        year: Some(1979),
        ..Default::default()
    }
}

#[test]
fn vinyl_sides_pair_by_number() {
    // Fixture 6: A1..B2. Files in reverse order, no titles, all the same length: only
    // the printed numbers can tell them apart.
    let cand = night_shift_release();
    let local = LocalAlbum {
        tracks: NIGHT_SHIFT
            .iter()
            .rev()
            .map(|(n, _, _)| LocalTrack {
                number: Some(n.to_string()),
                duration_ms: Some(240_000),
                ..Default::default()
            })
            .collect(),
        ..Default::default()
    };
    let s = score(&local, &cand, &Weights::default());
    assert_eq!(s.alignment.pairs.len(), 5, "{s:#?}");
    for p in &s.alignment.pairs {
        assert_eq!(local.tracks[p.local].number.as_deref(), Some(cand.tracks[p.candidate].number.as_str()));
    }

    // Fully tagged vinyl rip.
    let local = LocalAlbum {
        title: Some("Night Shift".into()),
        artist: Some("Nightjar".into()),
        tracks: NIGHT_SHIFT
            .iter()
            .map(|(n, t, secs)| LocalTrack {
                number: Some(n.to_string()),
                title: t.to_string(),
                duration_ms: Some(ms(*secs)),
                ..Default::default()
            })
            .collect(),
        year: Some(1979),
        format: Some("12\" Vinyl".into()),
        ..Default::default()
    };
    let s = score(&local, &cand, &Weights::default());
    assert!(s.total >= 0.90, "{s:#?}");
    assert_eq!(pairs(&s), (0..5).map(|i| (i, i)).collect::<Vec<_>>());
    assert_eq!(part(&s, "format").value, 1.0);
    // A CD issue of the same album loses the format part.
    let cd = Candidate { media_formats: vec!["CD".into()], ..cand };
    assert_eq!(part(&score(&local, &cd, &Weights::default()), "format").value, 0.0);
}

fn archive(disc: u32) -> Vec<(String, f64)> {
    (1..=4).map(|n| (format!("Archive {disc}.{n}"), 150.0 + n as f64 * 10.0)).collect()
}

fn archive_years_release() -> Candidate {
    let discs: Vec<Vec<(String, f64)>> = (1..=3).map(archive).collect();
    let refs: Vec<Vec<(&str, f64)>> = discs.iter().map(|d| d.iter().map(|(t, s)| (t.as_str(), *s)).collect()).collect();
    let media: Vec<(&str, &[(&str, f64)])> = refs.iter().map(|d| ("CD", d.as_slice())).collect();
    release("archive-years", "The Archive Years", "Harbor Lights", &media)
}

fn archive_years_local() -> LocalAlbum {
    let mut tracks = Vec::new();
    for disc in 1..=3 {
        let list = archive(disc);
        let refs: Vec<(&str, f64)> = list.iter().map(|(t, s)| (t.as_str(), *s)).collect();
        tracks.extend(files(&refs, Some(disc)));
    }
    LocalAlbum {
        title: Some("The Archive Years".into()),
        artist: Some("Harbor Lights".into()),
        tracks,
        total_tracks: Some(12),
        disc_count: Some(3),
        format: Some("CD".into()),
        ..Default::default()
    }
}

#[test]
fn box_set_never_pairs_across_discs() {
    // Fixture 5: 3 × 4 tracks in CD1..CD3 folders; every disc has the same lengths.
    let cand = archive_years_release();
    let mut local = archive_years_local();
    local.tracks.reverse();
    let s = score(&local, &cand, &Weights::default());
    assert!(s.total >= 0.90, "{s:#?}");
    assert_eq!(s.alignment.pairs.len(), 12);
    for p in &s.alignment.pairs {
        let (l, c) = (&local.tracks[p.local], &cand.tracks[p.candidate]);
        assert_eq!(l.disc, Some(c.disc));
        assert_eq!(l.title, c.title);
    }

    // A file in the CD2 folder whose title and length are exactly those of a free track on
    // disc 1 still pairs on disc 2.
    let mut local = archive_years_local();
    local.tracks.retain(|t| t.disc != Some(1));
    let stray = local.tracks.iter_mut().find(|t| t.title == "Archive 2.1").unwrap();
    stray.title = "Archive 1.1".into();
    stray.position = None;
    stray.number = None;
    let s = score(&local, &cand, &Weights::default());
    let p = s.alignment.pairs.iter().find(|p| local.tracks[p.local].title == "Archive 1.1").expect("stray paired");
    assert_eq!(cand.tracks[p.candidate].disc, 2);
    assert_eq!(cand.tracks[p.candidate].title, "Archive 2.1");
    for p in &s.alignment.pairs {
        assert_eq!(local.tracks[p.local].disc, Some(cand.tracks[p.candidate].disc));
    }
    assert_eq!(s.alignment.missing, vec![0, 1, 2, 3]);
}

#[test]
fn box_set_without_disc_numbers_aligns_over_all_media() {
    let cand = archive_years_release();
    let mut local = archive_years_local();
    for (i, t) in local.tracks.iter_mut().enumerate() {
        t.disc = None;
        t.position = Some(i as u32 + 1);
        t.number = None;
    }
    local.disc_count = None;
    let s = score(&local, &cand, &Weights::default());
    assert!(s.total >= 0.90, "{s:#?}");
    assert_eq!(pairs(&s), (0..12).map(|i| (i, i)).collect::<Vec<_>>());
}

fn meridian_original() -> Candidate {
    Candidate {
        year: Some(1998),
        labels: vec!["Northlight".into()],
        ..release("meridian-1998", "Meridian", "Vela Quartet", &[("CD", MERIDIAN)])
    }
}

fn meridian_deluxe(title: &str) -> Candidate {
    Candidate {
        year: Some(2018),
        labels: vec!["Northlight".into()],
        ..release("meridian-2018", title, "Vela Quartet", &[("CD", MERIDIAN), ("CD", MERIDIAN_BONUS)])
    }
}

/// Fixture 3, deluxe: CD1 titles carry "(2018 Remaster)", CD2 holds the bonus tracks.
fn local_deluxe() -> LocalAlbum {
    let cd1: Vec<(String, f64)> = MERIDIAN.iter().map(|(t, s)| (format!("{t} (2018 Remaster)"), *s)).collect();
    let cd1: Vec<(&str, f64)> = cd1.iter().map(|(t, s)| (t.as_str(), *s)).collect();
    let mut tracks = files(&cd1, Some(1));
    tracks.extend(files(MERIDIAN_BONUS, Some(2)));
    LocalAlbum {
        title: Some("Meridian (Deluxe Remaster)".into()),
        artist: Some("Vela Quartet".into()),
        tracks,
        total_tracks: Some(9),
        disc_count: Some(2),
        label: Some("Northlight".into()),
        year: Some(2018),
        ..Default::default()
    }
}

/// Fixture 3, original: six files, no disc numbers.
fn local_original() -> LocalAlbum {
    LocalAlbum {
        title: Some("Meridian".into()),
        artist: Some("Vela Quartet".into()),
        tracks: files(MERIDIAN, None),
        total_tracks: Some(6),
        label: Some("Northlight".into()),
        year: Some(1998),
        ..Default::default()
    }
}

#[test]
fn deluxe_files_prefer_the_deluxe_release() {
    let w = Weights::default();
    let original = score(&local_deluxe(), &meridian_original(), &w);
    assert_well_formed(&original);
    // Remaster notes do not stop CD1 from aligning by title; CD2 has no medium to go to.
    assert_eq!(pairs(&original), (0..6).map(|i| (i, i)).collect::<Vec<_>>());
    assert!(original.alignment.pairs.iter().all(|p| p.title_similarity == 1.0));
    assert_eq!(original.alignment.extra_local, vec![6, 7, 8]);
    // MusicBrainz may or may not carry the edition in the title.
    for title in ["Meridian (Deluxe Remaster)", "Meridian"] {
        let deluxe = score(&local_deluxe(), &meridian_deluxe(title), &w);
        assert_well_formed(&deluxe);
        assert_eq!(pairs(&deluxe), (0..9).map(|i| (i, i)).collect::<Vec<_>>());
        assert!(deluxe.total >= 0.90, "{deluxe:#?}");
        assert!(deluxe.total >= original.total + 0.2, "deluxe {} vs original {}", deluxe.total, original.total);
    }
}

#[test]
fn original_files_prefer_the_original_release() {
    let w = Weights::default();
    let original = score(&local_original(), &meridian_original(), &w);
    assert!(original.total >= 0.90, "{original:#?}");
    for title in ["Meridian (Deluxe Remaster)", "Meridian"] {
        let deluxe = score(&local_original(), &meridian_deluxe(title), &w);
        assert_well_formed(&deluxe);
        // The six files align to CD1 of the deluxe; the bonus disc is missing.
        assert_eq!(pairs(&deluxe), (0..6).map(|i| (i, i)).collect::<Vec<_>>());
        assert_eq!(deluxe.alignment.missing, vec![6, 7, 8]);
        assert!(original.total >= deluxe.total + 0.1, "original {} vs deluxe {}", original.total, deluxe.total);
    }
    // Also without TOTALTRACKS.
    let mut local = local_original();
    local.total_tracks = None;
    let original = score(&local, &meridian_original(), &w).total;
    let deluxe = score(&local, &meridian_deluxe("Meridian"), &w).total;
    assert!(original >= deluxe + 0.1, "original {original} vs deluxe {deluxe}");
}

#[test]
fn extra_unrelated_file_is_flagged_and_costs() {
    let cand = hollow_coast_release();
    let base = score(&picard_hollow_coast(), &cand, &Weights::default());
    let mut local = picard_hollow_coast();
    local.tracks.push(LocalTrack {
        position: Some(9),
        number: Some("9".into()),
        title: "Answering Machine".into(),
        duration_ms: Some(42_000),
        ..Default::default()
    });
    let s = score(&local, &cand, &Weights::default());
    assert_well_formed(&s);
    assert_eq!(s.alignment.extra_local, vec![8]);
    assert!(s.alignment.missing.is_empty());
    assert_eq!(s.alignment.pairs.len(), 8);
    assert!(s.total < base.total, "{} vs {}", s.total, base.total);
    assert!(s.summary.starts_with("8/9 tracks aligned, 1 extra file"), "{}", s.summary);
    assert!(part(&s, "durations").detail.ends_with("1 not aligned"));
}

#[test]
fn release_with_fewer_tracks_than_files_scores_badly() {
    let short =
        Candidate { tracks: hollow_coast_release().tracks.into_iter().take(5).collect(), ..hollow_coast_release() };
    let s = score(&picard_hollow_coast(), &short, &Weights::default());
    assert!(part(&s, "track_count").value < 0.3, "{s:#?}");
    assert_eq!(s.alignment.extra_local, vec![5, 6, 7]);
    assert!(s.total < AUTO_ACCEPT);
}

#[test]
fn weights_are_renormalised_and_configurable() {
    let local = LocalAlbum { tracks: files(HOLLOW_COAST, None), ..Default::default() };
    let only_titles = Weights {
        track_count: 0.0,
        durations: 0.0,
        track_titles: 3.0,
        album_title: 1.0,
        album_artist: -1.0,
        identifiers: f64::NAN,
        year: 0.0,
        format: 0.0,
        disc_count: 0.0,
        fingerprints: 0.0,
    };
    let s = score(&local, &hollow_coast_release(), &only_titles);
    assert_eq!(part(&s, "track_titles").weight, 1.0);
    assert_eq!(part(&s, "durations").weight, 0.0);
    assert_eq!(s.total, 1.0);
}

#[test]
fn empty_inputs_do_not_panic() {
    let s = score(&LocalAlbum::default(), &Candidate::default(), &Weights::default());
    assert_eq!(s.total, 0.0);
    assert!(s.parts.iter().all(|p| p.weight == 0.0));
    let s = score(&picard_hollow_coast(), &Candidate::default(), &Weights::default());
    assert_eq!(s.alignment.extra_local.len(), 8);
    assert!(s.total < REVIEW);
}

#[test]
fn score_round_trips_through_json() {
    let mut local = picard_hollow_coast();
    local.tracks[0].duration_ms = Some(220_000);
    let s = score(&local, &hollow_coast_release(), &Weights::default());
    let json = serde_json::to_string(&s).unwrap();
    let back: Score = serde_json::from_str(&json).unwrap();
    assert!((back.total - s.total).abs() < 1e-12);
    assert_eq!(back.parts.len(), s.parts.len());
    assert_eq!(back.alignment.pairs.len(), 8);
    assert!(json.contains("\"key\":\"durations\""));
}
