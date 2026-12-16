//! An invented metadata world for the fixture library (§13.2): what MusicBrainz, the Cover
//! Art Archive, Discogs, Wikidata, Wikipedia, Commons and ListenBrainz "know" about the
//! fixture albums, served in-process by [`WorldTransport`] in the providers' JSON shapes.
//!
//! The data is designed to exercise the matching pipeline (§6.4) and the credit merge
//! (§6.2): tag MBIDs (fixtures 1, 3, 5), an untagged album with two identical editions
//! (2 → review), mismatched tag MBIDs (12 → review), a Discogs ID in the tags with track
//! ranges, ANVs and unmapped roles (13), compilations and featured artists (4, 7, 14), a
//! partial album (11), vinyl numbering (6) and albums MusicBrainz does not know (9, 10).
//! Every name is invented.

use std::collections::BTreeMap;
use std::future::Future;
use std::pin::Pin;
use std::sync::Mutex;

use auxiox_metadata::{HttpRequest, HttpResponse, Transport, TransportError};
use serde_json::{Value, json};

use crate::library::{cover_jpeg, fake_mbid};

pub const VARIOUS_ARTISTS: &str = "89ad4ac3-39f7-470e-963a-56509c546377";

pub fn artist_id(key: &str) -> String {
    if key == "various-artists" { VARIOUS_ARTISTS.to_string() } else { fake_mbid(&format!("artist:{key}")) }
}
pub fn release_id(key: &str) -> String {
    fake_mbid(&format!("release:{key}"))
}
pub fn rg_id(key: &str) -> String {
    fake_mbid(&format!("rg:{key}"))
}
pub fn label_id(key: &str) -> String {
    fake_mbid(&format!("label:{key}"))
}
pub fn place_id(key: &str) -> String {
    fake_mbid(&format!("place:{key}"))
}

// ---------------------------------------------------------------------------------------------
// The model
// ---------------------------------------------------------------------------------------------

struct Artist {
    key: &'static str,
    name: &'static str,
    sort: &'static str,
    kind: &'static str,
    country: &'static str,
    discogs: Option<u64>,
    wikidata: Option<&'static str>,
    aliases: Vec<(&'static str, &'static str, &'static str)>,
    /// (member key, attributes, begin, end)
    members: Vec<(&'static str, Vec<&'static str>, &'static str, Option<&'static str>)>,
    genres: Vec<(&'static str, u32)>,
}

fn artist(key: &'static str, name: &'static str, sort: &'static str, kind: &'static str) -> Artist {
    Artist {
        key,
        name,
        sort,
        kind,
        country: "GB",
        discogs: None,
        wikidata: None,
        aliases: vec![],
        members: vec![],
        genres: vec![],
    }
}

#[derive(Clone)]
enum Target {
    Artist(&'static str),
    Place(&'static str),
    Label(&'static str),
}

#[derive(Clone)]
struct Rel {
    kind: &'static str,
    target: Target,
    attributes: Vec<&'static str>,
    begin: Option<&'static str>,
    end: Option<&'static str>,
}

fn rel(kind: &'static str, target: Target, attributes: &[&'static str]) -> Rel {
    Rel { kind, target, attributes: attributes.to_vec(), begin: None, end: None }
}

/// (artist key, credited name, join phrase)
type Credit = Vec<(&'static str, &'static str, &'static str)>;

#[derive(Clone)]
struct Track {
    title: String,
    secs: f64,
    number: Option<&'static str>,
    credit: Option<Credit>,
    rels: Vec<Rel>,
    /// Writers of the work this recording performs: (artist key, link type).
    writers: Vec<(&'static str, &'static str)>,
    /// Recording key (shared across editions); defaults to the release's.
    recording_key: Option<String>,
}

fn tr(title: &str, secs: f64) -> Track {
    Track { title: title.into(), secs, number: None, credit: None, rels: vec![], writers: vec![], recording_key: None }
}

struct Medium {
    format: &'static str,
    title: &'static str,
    tracks: Vec<Track>,
}

struct Release {
    key: &'static str,
    rg: &'static str,
    title: &'static str,
    disambiguation: &'static str,
    credit: Credit,
    date: &'static str,
    country: &'static str,
    barcode: Option<&'static str>,
    labels: Vec<(&'static str, &'static str)>,
    media: Vec<Medium>,
    rels: Vec<Rel>,
    discogs: Option<u64>,
    caa: bool,
    script: &'static str,
    language: &'static str,
    packaging: Option<&'static str>,
    genres: Vec<(&'static str, u32)>,
}

struct ReleaseGroup {
    key: &'static str,
    title: &'static str,
    primary: &'static str,
    secondary: Vec<&'static str>,
    first: &'static str,
    credit: Credit,
    wikidata: Option<&'static str>,
    genres: Vec<(&'static str, u32)>,
}

struct Label {
    key: &'static str,
    name: &'static str,
    code: Option<u32>,
}

struct Place {
    key: &'static str,
    name: &'static str,
    address: &'static str,
    area: &'static str,
}

struct DiscogsCredit {
    id: u64,
    name: &'static str,
    anv: &'static str,
    role: &'static str,
    tracks: &'static str,
}

fn dc(id: u64, name: &'static str, anv: &'static str, role: &'static str, tracks: &'static str) -> DiscogsCredit {
    DiscogsCredit { id, name, anv, role, tracks }
}

struct DiscogsRelease {
    id: u64,
    title: &'static str,
    artist: (u64, &'static str),
    year: u32,
    format: (&'static str, Vec<&'static str>),
    /// (position, title, duration, track-level extraartists)
    tracks: Vec<(&'static str, &'static str, String, Vec<DiscogsCredit>)>,
    extra: Vec<DiscogsCredit>,
    /// (id, name, entity type name, catno)
    companies: Vec<(u64, &'static str, &'static str)>,
    labels: Vec<(u64, &'static str, &'static str)>,
    identifiers: Vec<(&'static str, &'static str)>,
    notes: &'static str,
    styles: Vec<&'static str>,
}

/// The world: everything the fake providers know.
pub struct World {
    artists: Vec<Artist>,
    groups: Vec<ReleaseGroup>,
    releases: Vec<Release>,
    labels: Vec<Label>,
    places: Vec<Place>,
    discogs: Vec<DiscogsRelease>,
    /// Release groups MusicBrainz lists in an artist's discography that are not in the library.
    extra_groups: Vec<ReleaseGroup>,
    /// Wikidata QID → (enwiki title, summary, image file).
    wikidata: BTreeMap<&'static str, (&'static str, &'static str, Option<&'static str>)>,
}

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

fn one(artist: &'static str, name: &'static str) -> Credit {
    vec![(artist, name, "")]
}

fn plain(tracks: &[(&str, f64)]) -> Vec<Track> {
    tracks.iter().map(|(t, s)| tr(t, *s)).collect()
}

impl World {
    pub fn fixtures() -> World {
        let mut lanterns = artist("the-lanterns", "The Lanterns", "Lanterns, The", "Group");
        lanterns.wikidata = Some("Q90000001");
        lanterns.members = vec![
            ("rhys-calder", vec!["original", "lead vocals", "guitar"], "2008", None),
            ("mae-lund", vec!["original", "bass guitar"], "2008", Some("2015")),
        ];
        lanterns.genres = vec![("indie folk", 4)];
        let mut ada = artist("ada-kerr", "Ada Kerr", "Kerr, Ada", "Person");
        ada.discogs = Some(880001);
        let mut dax = artist("dax-rowan", "Dax Rowan", "Rowan, Dax", "Person");
        dax.discogs = Some(880010);
        let mut akari = artist("hoshino-akari", "星野アカリ", "Hoshino, Akari", "Person");
        akari.country = "JP";
        akari.aliases = vec![("Akari Hoshino", "Hoshino, Akari", "en")];
        let artists = vec![
            lanterns,
            artist("rhys-calder", "Rhys Calder", "Calder, Rhys", "Person"),
            artist("mae-lund", "Mae Lund", "Lund, Mae", "Person"),
            ada,
            artist("tomas-vey", "Tomas Vey", "Vey, Tomas", "Person"),
            artist("ines-moll", "Ines Moll", "Moll, Ines", "Person"),
            artist("june-hale", "June Hale", "Hale, June", "Person"),
            artist("vela-quartet", "Vela Quartet", "Vela Quartet", "Group"),
            artist("mira-sol", "Mira Sol", "Sol, Mira", "Person"),
            dax,
            artist("kite-theory", "Kite Theory", "Kite Theory", "Group"),
            artist("oskar-bell", "Oskar Bell", "Bell, Oskar", "Person"),
            artist("nia-vale", "Nia Vale", "Vale, Nia", "Person"),
            artist("harbor-lights", "Harbor Lights", "Harbor Lights", "Group"),
            artist("nightjar", "Nightjar", "Nightjar", "Group"),
            artist("acdc", "AC/DC", "AC/DC", "Group"),
            artist("ewf", "Earth, Wind & Fire", "Earth, Wind & Fire", "Group"),
            akari,
            artist("fen-lights", "Fen Lights", "Fen Lights", "Group"),
            artist("various-artists", "Various Artists", "Various Artists", "Other"),
        ];

        let lanterns_credit = one("the-lanterns", "The Lanterns");
        let hollow_tracks = || -> Vec<Track> {
            HOLLOW_COAST
                .iter()
                .enumerate()
                .map(|(i, (t, s))| {
                    let mut x = tr(t, *s);
                    x.recording_key = Some("hollow-coast".into());
                    x.rels = vec![
                        rel("vocal", Target::Artist("rhys-calder"), &["lead vocals"]),
                        rel("instrument", Target::Artist("rhys-calder"), &["guitar"]),
                        rel("instrument", Target::Artist("mae-lund"), &["bass guitar"]),
                    ];
                    if i == 2 {
                        x.rels.push(rel("vocal", Target::Artist("june-hale"), &["guest", "background vocals"]));
                    }
                    x.writers = vec![("rhys-calder", "composer"), ("rhys-calder", "lyricist")];
                    if i == 4 {
                        x.writers.push(("mae-lund", "composer"));
                    }
                    x
                })
                .collect()
        };
        let mut recorded = rel("recorded at", Target::Place("saltmarsh-studio"), &[]);
        recorded.begin = Some("2010-09");
        recorded.end = Some("2010-10");
        let hollow_rels = vec![
            rel("producer", Target::Artist("ada-kerr"), &[]),
            rel("mastering", Target::Artist("tomas-vey"), &[]),
            rel("design/illustration", Target::Artist("ines-moll"), &[]),
            recorded,
            rel("mixed at", Target::Place("saltmarsh-studio"), &[]),
            rel("phonographic copyright", Target::Label("driftwood"), &[]),
        ];

        let meridian_credit = one("vela-quartet", "Vela Quartet");
        let remaster = |suffix: &str, key: &str| -> Vec<Track> {
            MERIDIAN
                .iter()
                .map(|(t, s)| {
                    let mut x = tr(&format!("{t}{suffix}"), *s);
                    x.recording_key = Some(key.into());
                    x
                })
                .collect()
        };
        let mut jp = remaster("", "meridian-1998");
        jp.push(tr("Solstice", 251.0));

        let comp_track = |title: &str, secs: f64, credit: Credit| {
            let mut x = tr(title, secs);
            x.credit = Some(credit);
            x
        };
        let vinyl = |title: &str, secs: f64, n: &'static str| {
            let mut x = tr(title, secs);
            x.number = Some(n);
            x
        };
        let mut ember = tr("Ember", 248.0);
        ember.credit = Some(vec![("ewf", "Earth, Wind & Fire", " feat. "), ("june-hale", "June Hale", "")]);

        let soundtrack: Vec<Track> =
            [("Main Title", 132.0), ("The Lighthouse Keeper", 187.0), ("Fog Bank", 164.0), ("End Credits", 241.0)]
                .iter()
                .map(|(t, s)| {
                    let mut x = tr(t, *s);
                    x.writers = vec![("oskar-bell", "composer")];
                    x
                })
                .collect();

        let releases = vec![
            Release {
                key: "hollow-coast",
                rg: "hollow-coast",
                title: "Hollow Coast",
                disambiguation: "",
                credit: lanterns_credit.clone(),
                date: "2011-04-18",
                country: "GB",
                barcode: Some("5060000000417"),
                labels: vec![("driftwood", "DW-041")],
                media: vec![Medium { format: "CD", title: "", tracks: hollow_tracks() }],
                rels: hollow_rels.clone(),
                discogs: Some(990101),
                caa: true,
                script: "Latn",
                language: "eng",
                packaging: Some("Digipak"),
                genres: vec![("indie folk", 3)],
            },
            Release {
                key: "hollow-coast-digital",
                rg: "hollow-coast",
                title: "Hollow Coast",
                disambiguation: "",
                credit: lanterns_credit.clone(),
                date: "2011-04-18",
                country: "XW",
                barcode: None,
                labels: vec![("driftwood", "DW-041D")],
                media: vec![Medium { format: "Digital Media", title: "", tracks: hollow_tracks() }],
                rels: hollow_rels,
                discogs: None,
                caa: false,
                script: "Latn",
                language: "eng",
                packaging: None,
                genres: vec![],
            },
            Release {
                key: "meridian-1998",
                rg: "meridian",
                title: "Meridian",
                disambiguation: "",
                credit: meridian_credit.clone(),
                date: "1998-09-07",
                country: "GB",
                barcode: None,
                labels: vec![("northlight", "NL-07")],
                media: vec![Medium { format: "CD", title: "", tracks: remaster("", "meridian-1998") }],
                rels: vec![],
                discogs: None,
                caa: false,
                script: "Latn",
                language: "eng",
                packaging: None,
                genres: vec![],
            },
            Release {
                key: "meridian-2018",
                rg: "meridian",
                title: "Meridian",
                disambiguation: "Deluxe Remaster",
                credit: meridian_credit.clone(),
                date: "2018-10-12",
                country: "GB",
                barcode: None,
                labels: vec![("northlight", "NL-07X")],
                media: vec![
                    Medium { format: "CD", title: "", tracks: remaster(" (2018 Remaster)", "meridian-2018") },
                    Medium {
                        format: "CD",
                        title: "Bonus",
                        tracks: plain(&[
                            ("Parallax (Demo)", 212.0),
                            ("Undertow (Outtake)", 194.0),
                            ("Meridian (Live in Oslo)", 341.0),
                        ]),
                    },
                ],
                rels: vec![rel("remaster", Target::Artist("tomas-vey"), &[])],
                discogs: None,
                caa: false,
                script: "Latn",
                language: "eng",
                packaging: None,
                genres: vec![],
            },
            Release {
                key: "meridian-2008-jp",
                rg: "meridian",
                title: "Meridian",
                disambiguation: "Japan edition",
                credit: meridian_credit.clone(),
                date: "2008-03-05",
                country: "JP",
                barcode: Some("4988000000077"),
                labels: vec![("northlight", "NLJ-1007")],
                media: vec![Medium { format: "CD", title: "", tracks: jp }],
                rels: vec![],
                discogs: None,
                caa: false,
                script: "Latn",
                language: "eng",
                packaging: None,
                genres: vec![],
            },
            Release {
                key: "summer-sessions",
                rg: "summer-sessions",
                title: "Summer Sessions",
                disambiguation: "",
                credit: one("various-artists", "Various Artists"),
                date: "2015-06-01",
                country: "GB",
                barcode: None,
                labels: vec![("sunny-side", "SS-15")],
                media: vec![Medium {
                    format: "CD",
                    title: "",
                    tracks: vec![
                        comp_track(
                            "Heatwave",
                            203.0,
                            vec![("mira-sol", "Mira Sol", " feat. "), ("dax-rowan", "Dax Rowan", "")],
                        ),
                        comp_track("Open Windows", 188.0, one("the-lanterns", "The Lanterns")),
                        comp_track(
                            "Paper Boats",
                            226.0,
                            vec![("kite-theory", "Kite Theory", " & "), ("june-hale", "June Hale", "")],
                        ),
                        comp_track(
                            "Late Bus Home",
                            241.0,
                            vec![("oskar-bell", "Oskar Bell", " x "), ("nia-vale", "Nia Vale", "")],
                        ),
                        comp_track(
                            "Citrus",
                            195.0,
                            vec![("dax-rowan", "Dax Rowan", " feat. "), ("mira-sol", "Mira Sol", "")],
                        ),
                    ],
                }],
                rels: vec![],
                discogs: None,
                caa: false,
                script: "Latn",
                language: "eng",
                packaging: None,
                genres: vec![],
            },
            Release {
                key: "archive-years",
                rg: "archive-years",
                title: "The Archive Years",
                disambiguation: "",
                credit: one("harbor-lights", "Harbor Lights"),
                date: "2020-11-20",
                country: "GB",
                barcode: None,
                labels: vec![],
                media: (1..=3)
                    .map(|d| Medium {
                        format: "CD",
                        title: "",
                        tracks: (1..=4).map(|n| tr(&format!("Archive {d}.{n}"), 150.0 + n as f64 * 10.0)).collect(),
                    })
                    .collect(),
                rels: vec![],
                discogs: None,
                caa: false,
                script: "Latn",
                language: "eng",
                packaging: Some("Box"),
                genres: vec![],
            },
            Release {
                key: "night-shift",
                rg: "night-shift",
                title: "Night Shift",
                disambiguation: "",
                credit: one("nightjar", "Nightjar"),
                date: "1979",
                country: "US",
                barcode: None,
                labels: vec![],
                media: vec![Medium {
                    format: "12\" Vinyl",
                    title: "",
                    tracks: vec![
                        vinyl("Neon Gutter", 245.0, "A1"),
                        vinyl("Overpass", 212.0, "A2"),
                        vinyl("Graveyard Shift", 287.0, "A3"),
                        vinyl("Dawn Patrol", 233.0, "B1"),
                        vinyl("Last Train", 301.0, "B2"),
                    ],
                }],
                rels: vec![],
                discogs: None,
                caa: false,
                script: "Latn",
                language: "eng",
                packaging: None,
                genres: vec![],
            },
            Release {
                key: "volt-lines",
                rg: "volt-lines",
                title: "Volt Lines",
                disambiguation: "",
                credit: one("acdc", "AC/DC"),
                date: "1990",
                country: "AU",
                barcode: None,
                labels: vec![],
                media: vec![Medium {
                    format: "CD",
                    title: "",
                    tracks: plain(&[("Volt Lines", 240.0), ("High Wire", 222.0), ("Live Rail", 251.0)]),
                }],
                rels: vec![],
                discogs: None,
                caa: false,
                script: "Latn",
                language: "eng",
                packaging: None,
                genres: vec![],
            },
            Release {
                key: "golden-hour",
                rg: "golden-hour",
                title: "Golden Hour",
                disambiguation: "",
                credit: one("ewf", "Earth, Wind & Fire"),
                date: "1977",
                country: "US",
                barcode: None,
                labels: vec![],
                media: vec![Medium {
                    format: "CD",
                    title: "",
                    tracks: vec![tr("Golden Hour", 236.0), tr("Sunward", 219.0), ember],
                }],
                rels: vec![],
                discogs: None,
                caa: false,
                script: "Latn",
                language: "eng",
                packaging: None,
                genres: vec![],
            },
            Release {
                key: "yoake-no-machi",
                rg: "yoake-no-machi",
                title: "夜明けの街",
                disambiguation: "",
                credit: one("hoshino-akari", "星野アカリ"),
                date: "2019-03-06",
                country: "JP",
                barcode: None,
                labels: vec![],
                media: vec![Medium {
                    format: "CD",
                    title: "",
                    tracks: plain(&[("夜明け", 212.0), ("街灯", 198.0), ("始発電車", 243.0), ("さよなら東京", 276.0)]),
                }],
                rels: vec![],
                discogs: None,
                caa: false,
                script: "Jpan",
                language: "jpn",
                packaging: None,
                genres: vec![],
            },
            Release {
                key: "half-light",
                rg: "half-light",
                title: "Half Light",
                disambiguation: "",
                credit: one("fen-lights", "Fen Lights"),
                date: "2009",
                country: "GB",
                barcode: None,
                labels: vec![],
                media: vec![Medium {
                    format: "CD",
                    title: "",
                    tracks: plain(&[
                        ("Marsh", 201.0),
                        ("Reeds", 189.0),
                        ("Bog Cotton", 214.0),
                        ("Peat", 222.0),
                        ("Will-o'-the-Wisp", 233.0),
                        ("Heron", 198.0),
                        ("Low Water", 240.0),
                        ("Fen Lights", 260.0),
                    ]),
                }],
                rels: vec![],
                discogs: None,
                caa: false,
                script: "Latn",
                language: "eng",
                packaging: None,
                genres: vec![],
            },
            Release {
                key: "lift",
                rg: "lift",
                title: "Lift",
                disambiguation: "",
                credit: one("kite-theory", "Kite Theory"),
                date: "2013",
                country: "GB",
                barcode: None,
                labels: vec![],
                media: vec![Medium {
                    format: "CD",
                    title: "",
                    tracks: plain(&[("Updraft", 210.0), ("Thermal", 225.0), ("Crosswind", 198.0), ("Landing", 240.0)]),
                }],
                rels: vec![],
                discogs: None,
                caa: false,
                script: "Latn",
                language: "eng",
                packaging: None,
                genres: vec![],
            },
            Release {
                key: "lift-japan",
                rg: "lift",
                title: "Lift",
                disambiguation: "Japan",
                credit: one("kite-theory", "Kite Theory"),
                date: "2013",
                country: "JP",
                barcode: None,
                labels: vec![],
                media: vec![Medium {
                    format: "CD",
                    title: "",
                    tracks: plain(&[
                        ("Updraft", 210.0),
                        ("Thermal", 225.0),
                        ("Crosswind", 198.0),
                        ("Landing", 240.0),
                        ("Glide (Bonus Track)", 201.0),
                    ]),
                }],
                rels: vec![],
                discogs: None,
                caa: false,
                script: "Latn",
                language: "eng",
                packaging: None,
                genres: vec![],
            },
            Release {
                key: "slow-orbit",
                rg: "slow-orbit",
                title: "Slow Orbit",
                disambiguation: "",
                credit: one("june-hale", "June Hale"),
                date: "2004",
                country: "GB",
                barcode: Some("5060000004040"),
                labels: vec![("orbit-sound", "OS-004")],
                media: vec![Medium {
                    format: "12\" Vinyl",
                    title: "",
                    tracks: vec![
                        vinyl("Slow Orbit", 254.0, "A1"),
                        vinyl("Apogee", 231.0, "A2"),
                        vinyl("Perigee", 246.0, "B1"),
                        vinyl("Re-entry", 289.0, "B2"),
                    ],
                }],
                rels: vec![rel("recorded at", Target::Place("orbit-room"), &[])],
                discogs: Some(990001),
                caa: false,
                script: "Latn",
                language: "eng",
                packaging: None,
                genres: vec![],
            },
            Release {
                key: "glass-harbor",
                rg: "glass-harbor",
                title: "Glass Harbor (Original Score)",
                disambiguation: "",
                credit: one("oskar-bell", "Oskar Bell"),
                date: "2016",
                country: "GB",
                barcode: None,
                labels: vec![],
                media: vec![Medium { format: "Digital Media", title: "", tracks: soundtrack }],
                rels: vec![],
                discogs: None,
                caa: false,
                script: "Latn",
                language: "eng",
                packaging: None,
                genres: vec![],
            },
            Release {
                key: "late-transit",
                rg: "late-transit",
                title: "Late Transit (DJ Mix)",
                disambiguation: "",
                credit: one("nia-vale", "Nia Vale"),
                date: "2022",
                country: "XW",
                barcode: None,
                labels: vec![],
                media: vec![Medium {
                    format: "Digital Media",
                    title: "",
                    tracks: vec![
                        comp_track("Platform 9 (Mixed)", 301.0, one("mira-sol", "Mira Sol")),
                        comp_track("Night Bus (Mixed)", 276.0, one("kite-theory", "Kite Theory")),
                        comp_track("Terminus (Mixed)", 322.0, one("dax-rowan", "Dax Rowan")),
                    ],
                }],
                rels: vec![rel("mix-DJ", Target::Artist("nia-vale"), &[])],
                discogs: None,
                caa: false,
                script: "Latn",
                language: "eng",
                packaging: None,
                genres: vec![],
            },
        ];

        let group = |key, title, primary, secondary: Vec<&'static str>, first, credit: Credit| ReleaseGroup {
            key,
            title,
            primary,
            secondary,
            first,
            credit,
            wikidata: None,
            genres: vec![],
        };
        let mut hollow_rg =
            group("hollow-coast", "Hollow Coast", "Album", vec![], "2011-04-18", lanterns_credit.clone());
        hollow_rg.wikidata = Some("Q90000002");
        hollow_rg.genres = vec![("indie folk", 5), ("folk", 2)];
        let groups = vec![
            hollow_rg,
            group("meridian", "Meridian", "Album", vec![], "1998-09-07", meridian_credit),
            group(
                "summer-sessions",
                "Summer Sessions",
                "Album",
                vec!["Compilation"],
                "2015-06-01",
                one("various-artists", "Various Artists"),
            ),
            group(
                "archive-years",
                "The Archive Years",
                "Album",
                vec!["Compilation"],
                "2020-11-20",
                one("harbor-lights", "Harbor Lights"),
            ),
            group("night-shift", "Night Shift", "Album", vec![], "1979", one("nightjar", "Nightjar")),
            group("volt-lines", "Volt Lines", "Album", vec![], "1990", one("acdc", "AC/DC")),
            group("golden-hour", "Golden Hour", "Album", vec![], "1977", one("ewf", "Earth, Wind & Fire")),
            group("yoake-no-machi", "夜明けの街", "Album", vec![], "2019-03-06", one("hoshino-akari", "星野アカリ")),
            group("half-light", "Half Light", "Album", vec![], "2009", one("fen-lights", "Fen Lights")),
            group("lift", "Lift", "Album", vec![], "2013", one("kite-theory", "Kite Theory")),
            group("slow-orbit", "Slow Orbit", "Album", vec![], "2004", one("june-hale", "June Hale")),
            group(
                "glass-harbor",
                "Glass Harbor (Original Score)",
                "Album",
                vec!["Soundtrack"],
                "2016",
                one("oskar-bell", "Oskar Bell"),
            ),
            group(
                "late-transit",
                "Late Transit (DJ Mix)",
                "Album",
                vec!["Compilation", "DJ-mix"],
                "2022",
                one("nia-vale", "Nia Vale"),
            ),
        ];
        let extra_groups = vec![group("lamplight", "Lamplight", "EP", vec![], "2009-05-01", lanterns_credit)];

        let labels = vec![
            Label { key: "driftwood", name: "Driftwood Records", code: Some(40411) },
            Label { key: "northlight", name: "Northlight", code: None },
            Label { key: "sunny-side", name: "Sunny Side", code: None },
            Label { key: "orbit-sound", name: "Orbit Sound", code: None },
        ];
        let places = vec![
            Place { key: "saltmarsh-studio", name: "Saltmarsh Studio", address: "1 Quay Lane, Whitby", area: "Whitby" },
            Place { key: "orbit-room", name: "Orbit Room", address: "", area: "Bristol" },
        ];

        let discogs = vec![
            DiscogsRelease {
                id: 990101,
                title: "Hollow Coast",
                artist: (880000, "The Lanterns (3)"),
                year: 2011,
                format: ("CD", vec!["Album"]),
                tracks: HOLLOW_COAST
                    .iter()
                    .enumerate()
                    .map(|(i, (t, s))| (POSITIONS[i], *t, duration(*s), vec![]))
                    .collect(),
                extra: vec![
                    dc(880001, "Ada Kerr", "", "Producer", ""),
                    dc(880002, "Mae Lund", "", "Bass Guitar", "1 to 3"),
                ],
                companies: vec![(770001, "Saltmarsh Studio", "Recorded At")],
                labels: vec![(660001, "Driftwood Records", "DW-041")],
                identifiers: vec![("Barcode", "5 060000 000417"), ("Matrix / Runout", "DW-041 01")],
                notes: "Recorded in Whitby, autumn 2010.",
                styles: vec!["Indie Folk"],
            },
            DiscogsRelease {
                id: 990001,
                title: "Slow Orbit",
                artist: (880017, "June Hale"),
                year: 2004,
                format: ("Vinyl", vec!["LP", "Album"]),
                tracks: vec![
                    ("A1", "Slow Orbit", "4:14".into(), vec![]),
                    ("A2", "Apogee", "3:51".into(), vec![]),
                    ("B1", "Perigee", "4:06".into(), vec![dc(880018, "Mira Sol", "", "Featuring", "")]),
                    ("B2", "Re-entry", "4:49".into(), vec![]),
                ],
                extra: vec![
                    dc(880010, "Dax Rowan", "D. Rowan", "Bass", "A1 to A2"),
                    dc(880011, "Prince Ode (2)", "", "Producer, Mixed By", ""),
                    dc(880012, "Lio Varga", "", "Vocals [Backing]", "A2, B2"),
                    dc(880013, "Kai Ferro", "", "Engineer [Assistant]", ""),
                    dc(880014, "Nora Sett", "", "Photography By [Cover]", ""),
                    dc(880015, "Pell Orrin", "", "Keyboards", "C1 to C3"),
                    dc(880016, "Ula Brenn", "", "Cat Wrangler", ""),
                    dc(880017, "June Hale", "", "Written-By", ""),
                ],
                companies: vec![
                    (770010, "Orbit Room", "Recorded At"),
                    (660010, "Orbit Sound", "Phonographic Copyright (p)"),
                ],
                labels: vec![(660010, "Orbit Sound", "OS-004")],
                identifiers: vec![("Barcode", "5060000004040"), ("Matrix / Runout", "OS-004-A")],
                notes: "Pressed on 180 g vinyl.",
                styles: vec!["Dream Pop"],
            },
        ];

        let mut wikidata = BTreeMap::new();
        wikidata.insert(
            "Q90000001",
            (
                "The Lanterns (band)",
                "The Lanterns are an English indie folk band from Whitby, formed in 2008.",
                Some("The Lanterns 2012.jpg"),
            ),
        );
        wikidata.insert(
            "Q90000002",
            (
                "Hollow Coast",
                "Hollow Coast is the debut album by the English band The Lanterns, released in 2011.",
                None,
            ),
        );

        World { artists, groups, releases, labels, places, discogs, extra_groups, wikidata }
    }
}

const POSITIONS: [&str; 8] = ["1", "2", "3", "4", "5", "6", "7", "8"];

fn duration(secs: f64) -> String {
    let s = secs as u64;
    format!("{}:{:02}", s / 60, s % 60)
}

// ---------------------------------------------------------------------------------------------
// JSON in the providers' shapes
// ---------------------------------------------------------------------------------------------

impl World {
    fn artist(&self, key: &str) -> Option<&Artist> {
        self.artists.iter().find(|a| a.key == key)
    }

    fn artist_ref(&self, key: &str) -> Value {
        let a = self.artist(key).unwrap_or_else(|| panic!("world artist {key}"));
        json!({
            "id": artist_id(a.key), "name": a.name, "sort-name": a.sort, "disambiguation": "",
            "type": a.kind, "country": a.country,
        })
    }

    fn credit(&self, c: &Credit) -> Value {
        Value::Array(
            c.iter()
                .map(|(k, name, join)| json!({ "name": name, "joinphrase": join, "artist": self.artist_ref(k) }))
                .collect(),
        )
    }

    fn label_ref(&self, key: &str) -> Value {
        let l = self.labels.iter().find(|l| l.key == key).unwrap_or_else(|| panic!("world label {key}"));
        json!({ "id": label_id(l.key), "name": l.name, "sort-name": l.name, "disambiguation": "", "label-code": l.code, "type": "Original Production" })
    }

    fn place_ref(&self, key: &str) -> Value {
        let p = self.places.iter().find(|p| p.key == key).unwrap_or_else(|| panic!("world place {key}"));
        json!({
            "id": place_id(p.key), "name": p.name, "type": "Studio", "address": p.address, "disambiguation": "",
            "area": { "id": fake_mbid(&format!("area:{}", p.area)), "name": p.area, "sort-name": p.area },
            "coordinates": { "latitude": 54.48, "longitude": -0.61 },
            "life-span": { "begin": "1999", "end": null, "ended": false },
        })
    }

    fn rel_json(&self, r: &Rel) -> Value {
        let (target_type, key, target) = match &r.target {
            Target::Artist(k) => ("artist", "artist", self.artist_ref(k)),
            Target::Place(k) => ("place", "place", self.place_ref(k)),
            Target::Label(k) => ("label", "label", self.label_ref(k)),
        };
        let mut v = json!({
            "type": r.kind, "type-id": fake_mbid(&format!("link-type:{}", r.kind)), "direction": "backward",
            "target-type": target_type, "attributes": r.attributes, "attribute-values": {}, "attribute-ids": {},
            "begin": r.begin, "end": r.end, "ended": r.end.is_some(), "target-credit": "", "source-credit": "",
        });
        v[key] = target;
        v
    }

    fn url_rel(kind: &str, url: &str) -> Value {
        json!({
            "type": kind, "type-id": fake_mbid(&format!("link-type:{kind}")), "direction": "forward", "target-type": "url",
            "attributes": [], "url": { "id": fake_mbid(&format!("url:{url}")), "resource": url },
        })
    }

    fn group(&self, key: &str) -> Option<&ReleaseGroup> {
        self.groups.iter().chain(&self.extra_groups).find(|g| g.key == key)
    }

    fn group_json(&self, g: &ReleaseGroup, full: bool) -> Value {
        let mut v = json!({
            "id": rg_id(g.key), "title": g.title, "disambiguation": "", "primary-type": g.primary,
            "secondary-types": g.secondary, "first-release-date": g.first, "artist-credit": self.credit(&g.credit),
        });
        if full {
            let mut rels = Vec::new();
            if let Some(q) = g.wikidata {
                rels.push(Self::url_rel("wikidata", &format!("https://www.wikidata.org/wiki/{q}")));
            }
            v["relations"] = Value::Array(rels);
            v["genres"] = genres(&g.genres);
        }
        v
    }

    fn recording_key<'a>(r: &'a Release, t: &'a Track) -> &'a str {
        t.recording_key.as_deref().unwrap_or(r.key)
    }

    fn release_json(&self, r: &Release, full: bool) -> Value {
        let g = self.group(r.rg).unwrap_or_else(|| panic!("world release group {}", r.rg));
        let mut media = Vec::new();
        let mut offset = 0;
        for (mi, m) in r.media.iter().enumerate() {
            let mut tracks = Vec::new();
            for (ti, t) in m.tracks.iter().enumerate() {
                let rec_key = Self::recording_key(r, t);
                let credit = self.credit(t.credit.as_ref().unwrap_or(&r.credit));
                let mut recording = json!({
                    "id": fake_mbid(&format!("recording:{rec_key}:{}", t.title)), "title": t.title,
                    "length": (t.secs * 1000.0) as u64, "disambiguation": "", "video": false, "isrcs": [],
                    "artist-credit": credit.clone(), "first-release-date": r.date,
                });
                if full {
                    let mut rels: Vec<Value> = t.rels.iter().map(|x| self.rel_json(x)).collect();
                    if !t.writers.is_empty() {
                        let work_key = format!("{rec_key}:{}", t.title.split(" (").next().unwrap_or(&t.title));
                        let wrels: Vec<Value> = t
                            .writers
                            .iter()
                            .map(|(a, kind)| self.rel_json(&rel(kind, Target::Artist(a), &[])))
                            .collect();
                        let mut w = json!({
                            "type": "performance", "direction": "forward", "target-type": "work", "attributes": [],
                            "work": {
                                "id": fake_mbid(&format!("work:{work_key}")), "title": t.title.split(" (").next().unwrap_or(&t.title),
                                "type": "Song", "iswcs": [], "languages": ["eng"], "attributes": [], "disambiguation": "",
                                "relations": wrels,
                            },
                        });
                        w["type-id"] = json!(fake_mbid("link-type:performance"));
                        rels.push(w);
                    }
                    recording["relations"] = Value::Array(rels);
                }
                tracks.push(json!({
                    "id": fake_mbid(&format!("track:{}:{}", r.key, t.title)),
                    "number": t.number.map(str::to_string).unwrap_or_else(|| (ti + 1).to_string()),
                    "position": ti + 1, "title": t.title, "length": (t.secs * 1000.0) as u64,
                    "artist-credit": credit, "recording": recording,
                }));
            }
            media.push(json!({
                "position": mi + 1, "title": m.title, "format": m.format, "track-count": m.tracks.len(),
                "track-offset": offset, "tracks": if full { Value::Array(tracks) } else { json!([]) },
            }));
            offset += m.tracks.len();
        }
        let mut rels: Vec<Value> = r.rels.iter().map(|x| self.rel_json(x)).collect();
        if let Some(d) = r.discogs {
            rels.push(Self::url_rel("discogs", &format!("https://www.discogs.com/release/{d}")));
        }
        json!({
            "id": release_id(r.key), "title": r.title, "disambiguation": r.disambiguation, "status": "Official",
            "date": r.date, "country": r.country, "barcode": r.barcode, "packaging": r.packaging, "quality": "normal",
            "text-representation": { "language": r.language, "script": r.script },
            "artist-credit": self.credit(&r.credit),
            "release-group": self.group_json(g, full),
            "label-info": r.labels.iter().map(|(l, c)| json!({ "catalog-number": c, "label": self.label_ref(l) })).collect::<Vec<_>>(),
            "media": media,
            "relations": if full { Value::Array(rels) } else { json!([]) },
            "genres": genres(&r.genres),
            "cover-art-archive": { "artwork": r.caa, "count": if r.caa { 2 } else { 0 }, "front": r.caa, "back": r.caa, "darkened": false },
            "track-count": offset,
        })
    }

    fn artist_json(&self, a: &Artist) -> Value {
        let mut rels = Vec::new();
        for (m, attrs, begin, end) in &a.members {
            let mut r = self.rel_json(&rel("member of band", Target::Artist(m), attrs));
            r["direction"] = json!("backward");
            r["begin"] = json!(begin);
            r["end"] = json!(end);
            r["ended"] = json!(end.is_some());
            rels.push(r);
        }
        for g in &self.artists {
            if let Some((_, attrs, begin, end)) = g.members.iter().find(|(m, ..)| *m == a.key) {
                let mut r = self.rel_json(&rel("member of band", Target::Artist(g.key), attrs));
                r["direction"] = json!("forward");
                r["begin"] = json!(begin);
                r["end"] = json!(end);
                r["ended"] = json!(end.is_some());
                rels.push(r);
            }
        }
        if let Some(d) = a.discogs {
            rels.push(Self::url_rel("discogs", &format!("https://www.discogs.com/artist/{d}")));
        }
        if let Some(q) = a.wikidata {
            rels.push(Self::url_rel("wikidata", &format!("https://www.wikidata.org/wiki/{q}")));
        }
        json!({
            "id": artist_id(a.key), "name": a.name, "sort-name": a.sort, "disambiguation": "", "type": a.kind,
            "country": a.country, "area": { "id": fake_mbid(&format!("area:{}", a.country)), "name": a.country, "sort-name": a.country },
            "life-span": { "begin": "2008", "end": null, "ended": false },
            "aliases": a.aliases.iter().map(|(n, s, l)| json!({ "name": n, "sort-name": s, "locale": l, "primary": true, "type": "Artist name" })).collect::<Vec<_>>(),
            "relations": rels, "genres": genres(&a.genres),
        })
    }

    fn discogs_json(&self, d: &DiscogsRelease) -> Value {
        let artist = |c: &DiscogsCredit| json!({ "id": c.id, "name": c.name, "anv": c.anv, "join": "", "role": c.role, "tracks": c.tracks });
        json!({
            "id": d.id, "title": d.title, "year": d.year, "released": d.year.to_string(), "country": "UK",
            "notes": d.notes, "uri": format!("https://www.discogs.com/release/{}", d.id),
            "artists": [{ "id": d.artist.0, "name": d.artist.1, "anv": "", "join": "", "role": "", "tracks": "" }],
            "extraartists": d.extra.iter().map(artist).collect::<Vec<_>>(),
            "tracklist": d.tracks.iter().map(|(p, t, dur, extra)| json!({
                "position": p, "type_": "track", "title": t, "duration": dur,
                "extraartists": extra.iter().map(artist).collect::<Vec<_>>(),
            })).collect::<Vec<_>>(),
            "formats": [{ "name": d.format.0, "qty": "1", "descriptions": d.format.1 }],
            "identifiers": d.identifiers.iter().map(|(t, v)| json!({ "type": t, "value": v })).collect::<Vec<_>>(),
            "labels": d.labels.iter().map(|(id, n, c)| json!({ "id": id, "name": n, "catno": c, "entity_type_name": "Label" })).collect::<Vec<_>>(),
            "companies": d.companies.iter().map(|(id, n, t)| json!({ "id": id, "name": n, "catno": "", "entity_type_name": t })).collect::<Vec<_>>(),
            "genres": ["Rock"], "styles": d.styles, "images": [],
        })
    }
}

fn genres(g: &[(&str, u32)]) -> Value {
    Value::Array(
        g.iter()
            .map(
                |(n, c)| json!({ "id": fake_mbid(&format!("genre:{n}")), "name": n, "count": c, "disambiguation": "" }),
            )
            .collect(),
    )
}

// ---------------------------------------------------------------------------------------------
// Answering requests
// ---------------------------------------------------------------------------------------------

fn percent_decode(s: &str) -> String {
    let bytes = s.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        match bytes[i] {
            b'+' => out.push(b' '),
            b'%' if i + 2 < bytes.len() => {
                let hex = std::str::from_utf8(&bytes[i + 1..i + 3]).unwrap_or("");
                match u8::from_str_radix(hex, 16) {
                    Ok(b) => {
                        out.push(b);
                        i += 2;
                    }
                    Err(_) => out.push(b'%'),
                }
            }
            b => out.push(b),
        }
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

fn split_url(url: &str) -> (String, BTreeMap<String, String>) {
    let (path, query) = url.split_once('?').unwrap_or((url, ""));
    let params = query
        .split('&')
        .filter(|p| !p.is_empty())
        .map(|p| {
            let (k, v) = p.split_once('=').unwrap_or((p, ""));
            (percent_decode(k), percent_decode(v))
        })
        .collect();
    (percent_decode(path), params)
}

/// Values of `field:"…"` or `field:token` in a Lucene query built by the MusicBrainz client.
fn lucene_field(q: &str, field: &str) -> Option<String> {
    let start = q.find(&format!("{field}:"))? + field.len() + 1;
    let rest = &q[start..];
    let value = if let Some(r) = rest.strip_prefix('"') {
        let mut out = String::new();
        let mut chars = r.chars();
        while let Some(c) = chars.next() {
            match c {
                '\\' => {
                    if let Some(n) = chars.next() {
                        out.push(n);
                    }
                }
                '"' => break,
                c => out.push(c),
            }
        }
        out
    } else {
        rest.split_whitespace().next().unwrap_or("").replace('\\', "")
    };
    Some(value)
}

fn norm(s: &str) -> String {
    s.to_lowercase().chars().filter(|c| c.is_alphanumeric()).collect()
}

fn ok(body: Value) -> HttpResponse {
    HttpResponse {
        status: 200,
        headers: vec![("content-type".into(), "application/json".into())],
        body: serde_json::to_vec(&body).unwrap_or_default(),
    }
}

fn not_found() -> HttpResponse {
    HttpResponse {
        status: 404,
        headers: vec![("content-type".into(), "application/json".into())],
        body: br#"{"error":"Not Found"}"#.to_vec(),
    }
}

/// Serves the [`World`] in-process. Unpaced: no rate limits apply to it.
pub struct WorldTransport {
    world: World,
    log: Mutex<Vec<String>>,
}

impl WorldTransport {
    pub fn new(world: World) -> Self {
        WorldTransport { world, log: Mutex::new(Vec::new()) }
    }

    pub fn fixtures() -> Self {
        Self::new(World::fixtures())
    }

    /// Every request URL served so far.
    pub fn requests(&self) -> Vec<String> {
        self.log.lock().map(|l| l.clone()).unwrap_or_default()
    }

    pub fn answer(&self, req: &HttpRequest) -> HttpResponse {
        let w = &self.world;
        let (path, q) = split_url(&req.url);
        let path = path.trim_end_matches('/');
        if let Some(rest) = path.strip_prefix("https://musicbrainz.org/ws/2/") {
            return self.musicbrainz(rest, &q);
        }
        if let Some(rest) = path.strip_prefix("https://coverartarchive.org/release/") {
            let mut parts = rest.split('/');
            let mbid = parts.next().unwrap_or("");
            let Some(r) = w.releases.iter().find(|r| release_id(r.key) == mbid && r.caa) else { return not_found() };
            if parts.next().is_some() {
                return HttpResponse {
                    status: 200,
                    headers: vec![("content-type".into(), "image/jpeg".into())],
                    body: cover_jpeg(mbid.len() as u64 + r.title.len() as u64, 64),
                };
            }
            let img = |n: u32, kind: &str| {
                let base = format!("https://coverartarchive.org/release/{mbid}/{n}");
                json!({
                    "id": n, "types": [kind], "front": kind == "Front", "back": kind == "Back", "approved": true,
                    "comment": "", "image": format!("{base}.jpg"),
                    "thumbnails": { "250": format!("{base}-250.jpg"), "500": format!("{base}-500.jpg"), "1200": format!("{base}-1200.jpg") },
                })
            };
            return ok(
                json!({ "images": [img(1, "Front"), img(2, "Back")], "release": format!("https://musicbrainz.org/release/{mbid}") }),
            );
        }
        if path.starts_with("https://coverartarchive.org/release-group/") {
            return not_found();
        }
        if let Some(id) = path.strip_prefix("https://api.discogs.com/releases/") {
            return match w.discogs.iter().find(|d| d.id.to_string() == id) {
                Some(d) => ok(w.discogs_json(d)),
                None => not_found(),
            };
        }
        if path == "https://api.discogs.com/database/search" {
            return ok(json!({ "results": [] }));
        }
        if let Some(q) = path.strip_prefix("https://www.wikidata.org/wiki/Special:EntityData/") {
            let qid = q.trim_end_matches(".json");
            let Some((title, _, image)) = w.wikidata.get(qid) else { return not_found() };
            let mut claims = json!({});
            if let Some(img) = image {
                claims["P18"] = json!([{ "rank": "normal", "mainsnak": { "datavalue": { "value": img } } }]);
            }
            return ok(
                json!({ "entities": { qid: { "id": qid, "sitelinks": { "enwiki": { "title": title } }, "claims": claims } } }),
            );
        }
        if let Some(t) = path.strip_prefix("https://en.wikipedia.org/api/rest_v1/page/summary/") {
            let title = t.replace('_', " ");
            let Some((_, summary, _)) = w.wikidata.values().find(|(tt, ..)| *tt == title) else { return not_found() };
            let qid = w.wikidata.iter().find(|(_, (tt, ..))| *tt == title).map(|(q, _)| *q);
            return ok(json!({
                "title": title, "lang": "en", "extract": summary, "wikibase_item": qid,
                "content_urls": { "desktop": { "page": format!("https://en.wikipedia.org/wiki/{t}") } },
            }));
        }
        if path == "https://commons.wikimedia.org/w/api.php" {
            let title = q.get("titles").cloned().unwrap_or_default();
            let file = title.trim_start_matches("File:").to_string();
            if !w.wikidata.values().any(|(_, _, img)| img.as_deref() == Some(file.as_str())) {
                return ok(json!({ "query": { "pages": [{ "title": title, "missing": true }] } }));
            }
            let url = format!("https://upload.wikimedia.org/wikipedia/commons/a/ab/{}", file.replace(' ', "_"));
            return ok(json!({ "query": { "pages": [{ "title": title, "imageinfo": [{
                "url": url, "thumburl": format!("{url}/1024px"), "width": 2048, "height": 1365,
                "descriptionurl": format!("https://commons.wikimedia.org/wiki/{}", title.replace(' ', "_")),
                "extmetadata": {
                    "Artist": { "value": "<a href=\"//commons.wikimedia.org/wiki/User:Example\">Example Photographer</a>" },
                    "LicenseShortName": { "value": "CC BY-SA 4.0" },
                    "LicenseUrl": { "value": "https://creativecommons.org/licenses/by-sa/4.0" },
                    "AttributionRequired": { "value": "true" },
                },
            }] }] } }));
        }
        // The photos the Commons answers above point to (full size and thumbnail).
        if let Some(rest) = path.strip_prefix("https://upload.wikimedia.org/wikipedia/commons/") {
            let known = w
                .wikidata
                .values()
                .filter_map(|(_, _, img)| img.as_deref())
                .any(|f| rest.contains(&f.replace(' ', "_")));
            if !known {
                return not_found();
            }
            return HttpResponse {
                status: 200,
                headers: vec![("content-type".into(), "image/jpeg".into())],
                body: cover_jpeg(rest.len() as u64, 64),
            };
        }
        if let Some(kind) = path.strip_prefix("https://api.listenbrainz.org/1/popularity/") {
            let body: Value = req.body.as_deref().and_then(|b| serde_json::from_slice(b).ok()).unwrap_or_default();
            let (list, id_key) = match kind {
                "release-group" => ("release_group_mbids", "release_group_mbid"),
                "artist" => ("artist_mbids", "artist_mbid"),
                _ => ("recording_mbids", "recording_mbid"),
            };
            let items: Vec<Value> = body[list]
                .as_array()
                .cloned()
                .unwrap_or_default()
                .into_iter()
                .map(|id| {
                    let known = id.as_str() == Some(rg_id("hollow-coast").as_str())
                        || id.as_str() == Some(artist_id("the-lanterns").as_str());
                    json!({ id_key: id, "total_listen_count": if known { json!(48213) } else { Value::Null },
                            "total_user_count": if known { json!(1904) } else { Value::Null } })
                })
                .collect();
            return ok(Value::Array(items));
        }
        not_found()
    }

    fn musicbrainz(&self, rest: &str, q: &BTreeMap<String, String>) -> HttpResponse {
        let w = &self.world;
        let mut parts = rest.split('/');
        let entity = parts.next().unwrap_or("");
        let id = parts.next();
        match (entity, id) {
            ("release", Some(id)) => match w.releases.iter().find(|r| release_id(r.key) == id) {
                Some(r) => ok(w.release_json(r, true)),
                None => not_found(),
            },
            ("release", None) => {
                if let Some(rg) = q.get("release-group") {
                    let list: Vec<Value> =
                        w.releases.iter().filter(|r| rg_id(r.rg) == *rg).map(|r| w.release_json(r, false)).collect();
                    let n = list.len();
                    return ok(json!({ "releases": list, "release-count": n, "release-offset": 0 }));
                }
                let query = q.get("query").cloned().unwrap_or_default();
                let title = lucene_field(&query, "release");
                let artist = lucene_field(&query, "artist");
                let barcode = lucene_field(&query, "barcode");
                let tracks = lucene_field(&query, "tracks").and_then(|t| t.parse::<usize>().ok());
                let hits: Vec<Value> = w
                    .releases
                    .iter()
                    .filter(|r| title.as_ref().is_none_or(|t| norm(t) == norm(r.title)))
                    .filter(|r| {
                        artist.as_ref().is_none_or(|a| {
                            let text: String = r.credit.iter().map(|(_, n, j)| format!("{n}{j}")).collect();
                            norm(a) == norm(&text) || r.credit.iter().any(|(_, n, _)| norm(n) == norm(a))
                        })
                    })
                    .filter(|r| barcode.as_ref().is_none_or(|b| r.barcode == Some(b.as_str())))
                    .filter(|r| tracks.is_none_or(|n| r.media.iter().map(|m| m.tracks.len()).sum::<usize>() == n))
                    .filter(|_| title.is_some() || barcode.is_some())
                    .map(|r| {
                        let mut v = w.release_json(r, false);
                        v["score"] = json!(100);
                        v
                    })
                    .collect();
                let n = hits.len();
                ok(json!({ "releases": hits, "count": n, "offset": 0 }))
            }
            ("release-group", Some(id)) => match w.groups.iter().chain(&w.extra_groups).find(|g| rg_id(g.key) == id) {
                Some(g) => ok(w.group_json(g, true)),
                None => not_found(),
            },
            ("release-group", None) => {
                let artist = q.get("artist").cloned().unwrap_or_default();
                let list: Vec<Value> = w
                    .groups
                    .iter()
                    .chain(&w.extra_groups)
                    .filter(|g| g.credit.iter().any(|(k, ..)| artist_id(k) == artist))
                    .map(|g| {
                        let mut v = w.group_json(g, false);
                        v.as_object_mut().map(|o| o.remove("artist-credit"));
                        v
                    })
                    .collect();
                let n = list.len();
                ok(json!({ "release-groups": list, "release-group-count": n, "release-group-offset": 0 }))
            }
            ("artist", Some(id)) => match w.artists.iter().find(|a| artist_id(a.key) == id) {
                Some(a) => ok(w.artist_json(a)),
                None => not_found(),
            },
            ("label", Some(id)) => match w.labels.iter().find(|l| label_id(l.key) == id) {
                Some(l) => {
                    let mut v = w.label_ref(l.key);
                    v["country"] = json!("GB");
                    v["aliases"] = json!([]);
                    v["relations"] = json!([Self::url("official homepage", &format!("https://{}.example", l.key))]);
                    ok(v)
                }
                None => not_found(),
            },
            ("place", Some(id)) => match w.places.iter().find(|p| place_id(p.key) == id) {
                Some(p) => {
                    let mut v = w.place_ref(p.key);
                    v["aliases"] = json!([]);
                    v["relations"] = json!([]);
                    ok(v)
                }
                None => not_found(),
            },
            ("url", None) => {
                let resource = q.get("resource").cloned().unwrap_or_default();
                if let Some(id) = resource.strip_prefix("https://www.discogs.com/release/") {
                    let Some(r) = w.releases.iter().find(|r| r.discogs.map(|d| d.to_string()).as_deref() == Some(id))
                    else {
                        return not_found();
                    };
                    let mut rel = json!({ "type": "discogs", "direction": "backward", "target-type": "release", "attributes": [] });
                    rel["release"] = json!({ "id": release_id(r.key), "title": r.title });
                    return ok(
                        json!({ "id": fake_mbid(&format!("url:{resource}")), "resource": resource, "relations": [rel] }),
                    );
                }
                if let Some(id) = resource.strip_prefix("https://www.discogs.com/artist/") {
                    let Some(a) = w.artists.iter().find(|a| a.discogs.map(|d| d.to_string()).as_deref() == Some(id))
                    else {
                        return not_found();
                    };
                    let mut rel = json!({ "type": "discogs", "direction": "backward", "target-type": "artist", "attributes": [] });
                    rel["artist"] = w.artist_ref(a.key);
                    return ok(
                        json!({ "id": fake_mbid(&format!("url:{resource}")), "resource": resource, "relations": [rel] }),
                    );
                }
                not_found()
            }
            _ => not_found(),
        }
    }

    fn url(kind: &str, url: &str) -> Value {
        World::url_rel(kind, url)
    }
}

impl Transport for WorldTransport {
    fn send(
        &self,
        req: HttpRequest,
    ) -> Pin<Box<dyn Future<Output = Result<HttpResponse, TransportError>> + Send + '_>> {
        if let Ok(mut l) = self.log.lock() {
            l.push(req.url.clone());
        }
        let resp = self.answer(&req);
        Box::pin(async move { Ok(resp) })
    }

    fn paced(&self) -> bool {
        false
    }
}
