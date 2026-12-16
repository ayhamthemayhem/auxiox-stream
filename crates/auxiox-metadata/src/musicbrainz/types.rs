//! MusicBrainz JSON types (`/ws/2`, `fmt=json`), modelled on the real responses in
//! `fixtures/http/real/musicbrainz`.
//!
//! Field names follow the JSON keys with `-` turned into `_` (`type` is `r#type`). Every field is
//! optional or defaulted: a missing or `null` value never fails parsing, and unknown keys are ignored.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use crate::util::de;

/// The `artist-credit` list: names joined with their `joinphrase`s.
pub type ArtistCredit = Vec<ArtistCreditName>;

/// The credited text of an artist credit ("Artist A feat. Artist B").
pub fn credit_text(credit: &[ArtistCreditName]) -> String {
    credit.iter().map(|c| format!("{}{}", c.name, c.joinphrase)).collect()
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "kebab-case")]
pub struct ArtistCreditName {
    /// The name as credited.
    #[serde(deserialize_with = "de::nn")]
    pub name: String,
    #[serde(deserialize_with = "de::nn")]
    pub joinphrase: String,
    #[serde(deserialize_with = "de::nn")]
    pub artist: ArtistRef,
}

/// An artist as embedded in credits and relationships.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "kebab-case")]
pub struct ArtistRef {
    #[serde(deserialize_with = "de::nn")]
    pub id: String,
    #[serde(deserialize_with = "de::nn")]
    pub name: String,
    #[serde(deserialize_with = "de::nn")]
    pub sort_name: String,
    #[serde(deserialize_with = "de::nn")]
    pub disambiguation: String,
    /// "Person", "Group", "Orchestra", "Choir", "Character", "Other".
    pub r#type: Option<String>,
    pub type_id: Option<String>,
    pub country: Option<String>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "kebab-case")]
pub struct Genre {
    #[serde(deserialize_with = "de::nn")]
    pub id: String,
    #[serde(deserialize_with = "de::nn")]
    pub name: String,
    /// Votes.
    #[serde(deserialize_with = "de::u32_or_zero")]
    pub count: u32,
    #[serde(deserialize_with = "de::nn")]
    pub disambiguation: String,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "kebab-case")]
pub struct LifeSpan {
    pub begin: Option<String>,
    pub end: Option<String>,
    #[serde(deserialize_with = "de::nn")]
    pub ended: bool,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "kebab-case")]
pub struct Area {
    #[serde(deserialize_with = "de::nn")]
    pub id: String,
    #[serde(deserialize_with = "de::nn")]
    pub name: String,
    #[serde(deserialize_with = "de::nn")]
    pub sort_name: String,
    #[serde(deserialize_with = "de::nn")]
    pub disambiguation: String,
    pub r#type: Option<String>,
    #[serde(deserialize_with = "de::nn")]
    pub iso_3166_1_codes: Vec<String>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "kebab-case")]
pub struct Alias {
    #[serde(deserialize_with = "de::nn")]
    pub name: String,
    #[serde(deserialize_with = "de::nn")]
    pub sort_name: String,
    pub locale: Option<String>,
    /// Primary alias for its locale.
    #[serde(deserialize_with = "de::nn")]
    pub primary: bool,
    /// "Artist name", "Legal name", "Search hint", …
    pub r#type: Option<String>,
    pub type_id: Option<String>,
    pub begin: Option<String>,
    pub end: Option<String>,
    #[serde(deserialize_with = "de::nn")]
    pub ended: bool,
}

/// A relationship. `direction` is "forward" or "backward"; exactly one target field is set,
/// named by `target_type`. Large targets are boxed to keep the type small.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "kebab-case")]
pub struct Relation {
    /// Link type name: "producer", "performance", "member of band", "discogs", …
    #[serde(deserialize_with = "de::nn")]
    pub r#type: String,
    pub type_id: Option<String>,
    #[serde(deserialize_with = "de::nn")]
    pub direction: String,
    /// "artist", "work", "recording", "release", "release_group", "label", "place", "url", "area", …
    #[serde(deserialize_with = "de::nn")]
    pub target_type: String,
    /// Attribute names: instruments, "guest", "additional", "live", …
    #[serde(deserialize_with = "de::string_list")]
    pub attributes: Vec<String>,
    #[serde(deserialize_with = "de::string_map")]
    pub attribute_values: BTreeMap<String, String>,
    #[serde(deserialize_with = "de::string_map")]
    pub attribute_ids: BTreeMap<String, String>,
    /// Credited names of attributes (an instrument credited as "Fender Rhodes", …).
    #[serde(deserialize_with = "de::string_map")]
    pub attribute_credits: BTreeMap<String, String>,
    pub begin: Option<String>,
    pub end: Option<String>,
    #[serde(deserialize_with = "de::nn")]
    pub ended: bool,
    #[serde(deserialize_with = "de::nn")]
    pub source_credit: String,
    /// Name the target is credited as here (empty: its own name).
    #[serde(deserialize_with = "de::nn")]
    pub target_credit: String,
    #[serde(deserialize_with = "de::opt_u32")]
    pub ordering_key: Option<u32>,
    pub artist: Option<ArtistRef>,
    pub work: Option<Box<Work>>,
    pub place: Option<Box<Place>>,
    pub label: Option<Box<Label>>,
    pub url: Option<UrlRef>,
    pub release: Option<Box<Release>>,
    #[serde(rename = "release_group", alias = "release-group")]
    pub release_group: Option<Box<ReleaseGroup>>,
    pub recording: Option<Box<Recording>>,
    pub area: Option<Area>,
    pub instrument: Option<Instrument>,
}

impl Relation {
    /// MBID of the target entity (or the URL entity's id).
    pub fn target_id(&self) -> Option<&str> {
        let id = if let Some(a) = &self.artist {
            &a.id
        } else if let Some(w) = &self.work {
            &w.id
        } else if let Some(r) = &self.recording {
            &r.id
        } else if let Some(r) = &self.release {
            &r.id
        } else if let Some(rg) = &self.release_group {
            &rg.id
        } else if let Some(l) = &self.label {
            &l.id
        } else if let Some(p) = &self.place {
            &p.id
        } else if let Some(u) = &self.url {
            &u.id
        } else if let Some(a) = &self.area {
            &a.id
        } else if let Some(i) = &self.instrument {
            &i.id
        } else {
            return None;
        };
        Some(id.as_str())
    }

    /// The URL of a `url` relationship.
    pub fn url_resource(&self) -> Option<&str> {
        self.url.as_ref().map(|u| u.resource.as_str())
    }
}

/// A URL as a relationship target.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "kebab-case")]
pub struct UrlRef {
    #[serde(deserialize_with = "de::nn")]
    pub id: String,
    #[serde(deserialize_with = "de::nn")]
    pub resource: String,
}

/// `/url?resource=…` lookup result.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "kebab-case")]
pub struct UrlEntity {
    #[serde(deserialize_with = "de::nn")]
    pub id: String,
    #[serde(deserialize_with = "de::nn")]
    pub resource: String,
    #[serde(deserialize_with = "de::nn")]
    pub relations: Vec<Relation>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "kebab-case")]
pub struct Instrument {
    #[serde(deserialize_with = "de::nn")]
    pub id: String,
    #[serde(deserialize_with = "de::nn")]
    pub name: String,
    pub r#type: Option<String>,
    #[serde(deserialize_with = "de::nn")]
    pub disambiguation: String,
    #[serde(deserialize_with = "de::nn")]
    pub description: String,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "kebab-case")]
pub struct TextRepresentation {
    pub language: Option<String>,
    pub script: Option<String>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "kebab-case")]
pub struct ReleaseEvent {
    pub date: Option<String>,
    pub area: Option<Area>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "kebab-case")]
pub struct CoverArtArchiveInfo {
    #[serde(deserialize_with = "de::nn")]
    pub artwork: bool,
    #[serde(deserialize_with = "de::u32_or_zero")]
    pub count: u32,
    #[serde(deserialize_with = "de::nn")]
    pub front: bool,
    #[serde(deserialize_with = "de::nn")]
    pub back: bool,
    #[serde(deserialize_with = "de::nn")]
    pub darkened: bool,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "kebab-case")]
pub struct LabelInfo {
    pub catalog_number: Option<String>,
    /// Absent when only a catalogue number is known.
    pub label: Option<Label>,
}

/// A release (one edition). Lookups fill everything requested by `inc`; search and browse
/// results fill the summary fields.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "kebab-case")]
pub struct Release {
    #[serde(deserialize_with = "de::nn")]
    pub id: String,
    #[serde(deserialize_with = "de::nn")]
    pub title: String,
    #[serde(deserialize_with = "de::nn")]
    pub disambiguation: String,
    /// "Official", "Promotion", "Bootleg", "Pseudo-Release", …
    pub status: Option<String>,
    /// "YYYY", "YYYY-MM" or "YYYY-MM-DD"; may be empty.
    pub date: Option<String>,
    pub country: Option<String>,
    /// `None`: unknown; `Some("")`: the release has no barcode.
    pub barcode: Option<String>,
    pub asin: Option<String>,
    pub packaging: Option<String>,
    /// "low", "normal", "high".
    pub quality: Option<String>,
    pub text_representation: Option<TextRepresentation>,
    #[serde(deserialize_with = "de::nn")]
    pub artist_credit: ArtistCredit,
    pub release_group: Option<ReleaseGroup>,
    #[serde(deserialize_with = "de::nn")]
    pub label_info: Vec<LabelInfo>,
    #[serde(deserialize_with = "de::nn")]
    pub media: Vec<Medium>,
    #[serde(deserialize_with = "de::nn")]
    pub relations: Vec<Relation>,
    #[serde(deserialize_with = "de::nn")]
    pub genres: Vec<Genre>,
    #[serde(deserialize_with = "de::nn")]
    pub release_events: Vec<ReleaseEvent>,
    pub cover_art_archive: Option<CoverArtArchiveInfo>,
    /// Total tracks (search and browse results).
    #[serde(deserialize_with = "de::opt_u32")]
    pub track_count: Option<u32>,
}

/// A medium (disc, side pair, …) of a release.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "kebab-case")]
pub struct Medium {
    pub id: Option<String>,
    /// 1-based.
    #[serde(deserialize_with = "de::opt_u32")]
    pub position: Option<u32>,
    #[serde(deserialize_with = "de::nn")]
    pub title: String,
    /// "CD", "12\" Vinyl", "Digital Media", …
    pub format: Option<String>,
    #[serde(deserialize_with = "de::u32_or_zero")]
    pub track_count: u32,
    /// Tracks before the first one listed (search results list only the matching track).
    #[serde(deserialize_with = "de::opt_u32")]
    pub track_offset: Option<u32>,
    /// `tracks` in lookups, `track` in search results.
    #[serde(alias = "track", deserialize_with = "de::nn")]
    pub tracks: Vec<Track>,
    pub pregap: Option<Track>,
    #[serde(deserialize_with = "de::nn")]
    pub data_tracks: Vec<Track>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "kebab-case")]
pub struct Track {
    #[serde(deserialize_with = "de::nn")]
    pub id: String,
    /// As printed: "A1", "3", …
    #[serde(deserialize_with = "de::string")]
    pub number: String,
    /// 1-based position on the medium.
    #[serde(deserialize_with = "de::u32_or_zero")]
    pub position: u32,
    #[serde(deserialize_with = "de::nn")]
    pub title: String,
    /// Milliseconds.
    #[serde(deserialize_with = "de::opt_u64")]
    pub length: Option<u64>,
    #[serde(deserialize_with = "de::nn")]
    pub artist_credit: ArtistCredit,
    pub recording: Option<Recording>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "kebab-case")]
pub struct Recording {
    #[serde(deserialize_with = "de::nn")]
    pub id: String,
    #[serde(deserialize_with = "de::nn")]
    pub title: String,
    /// Milliseconds.
    #[serde(deserialize_with = "de::opt_u64")]
    pub length: Option<u64>,
    #[serde(deserialize_with = "de::nn")]
    pub disambiguation: String,
    #[serde(deserialize_with = "de::nn")]
    pub video: bool,
    #[serde(deserialize_with = "de::nn")]
    pub isrcs: Vec<String>,
    #[serde(deserialize_with = "de::nn")]
    pub artist_credit: ArtistCredit,
    /// Performance (→ work), artist and other recording-level relationships.
    #[serde(deserialize_with = "de::nn")]
    pub relations: Vec<Relation>,
    #[serde(deserialize_with = "de::nn")]
    pub genres: Vec<Genre>,
    pub first_release_date: Option<String>,
    /// Releases containing it (recording search results).
    #[serde(deserialize_with = "de::nn")]
    pub releases: Vec<Release>,
    /// Folksonomy tags (search results).
    #[serde(deserialize_with = "de::nn")]
    pub tags: Vec<Genre>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "kebab-case")]
pub struct Artist {
    #[serde(deserialize_with = "de::nn")]
    pub id: String,
    #[serde(deserialize_with = "de::nn")]
    pub name: String,
    #[serde(deserialize_with = "de::nn")]
    pub sort_name: String,
    #[serde(deserialize_with = "de::nn")]
    pub disambiguation: String,
    pub r#type: Option<String>,
    pub gender: Option<String>,
    pub country: Option<String>,
    pub area: Option<Area>,
    pub begin_area: Option<Area>,
    pub end_area: Option<Area>,
    #[serde(deserialize_with = "de::nn")]
    pub life_span: LifeSpan,
    #[serde(deserialize_with = "de::nn")]
    pub aliases: Vec<Alias>,
    #[serde(deserialize_with = "de::nn")]
    pub relations: Vec<Relation>,
    #[serde(deserialize_with = "de::nn")]
    pub genres: Vec<Genre>,
    #[serde(deserialize_with = "de::nn")]
    pub isnis: Vec<String>,
    #[serde(deserialize_with = "de::nn")]
    pub ipis: Vec<String>,
}

impl Artist {
    /// Group members: "member of band" relationships pointing at this artist (direction "backward").
    pub fn members(&self) -> impl Iterator<Item = &Relation> {
        self.relations.iter().filter(|r| r.r#type == "member of band" && r.direction == "backward")
    }

    /// Groups this artist is a member of (direction "forward").
    pub fn member_of(&self) -> impl Iterator<Item = &Relation> {
        self.relations.iter().filter(|r| r.r#type == "member of band" && r.direction == "forward")
    }
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "kebab-case")]
pub struct ReleaseGroup {
    #[serde(deserialize_with = "de::nn")]
    pub id: String,
    #[serde(deserialize_with = "de::nn")]
    pub title: String,
    #[serde(deserialize_with = "de::nn")]
    pub disambiguation: String,
    /// "Album", "Single", "EP", "Broadcast", "Other".
    pub primary_type: Option<String>,
    /// "Compilation", "Live", "Soundtrack", "Remix", "DJ-mix", …
    #[serde(deserialize_with = "de::nn")]
    pub secondary_types: Vec<String>,
    pub first_release_date: Option<String>,
    #[serde(deserialize_with = "de::nn")]
    pub artist_credit: ArtistCredit,
    #[serde(deserialize_with = "de::nn")]
    pub relations: Vec<Relation>,
    #[serde(deserialize_with = "de::nn")]
    pub genres: Vec<Genre>,
    /// Filled when the lookup includes `releases`.
    #[serde(deserialize_with = "de::nn")]
    pub releases: Vec<Release>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "kebab-case")]
pub struct Label {
    #[serde(deserialize_with = "de::nn")]
    pub id: String,
    #[serde(deserialize_with = "de::nn")]
    pub name: String,
    #[serde(deserialize_with = "de::nn")]
    pub sort_name: String,
    #[serde(deserialize_with = "de::nn")]
    pub disambiguation: String,
    pub r#type: Option<String>,
    /// The "LC" number.
    #[serde(deserialize_with = "de::opt_u32")]
    pub label_code: Option<u32>,
    pub country: Option<String>,
    pub area: Option<Area>,
    pub life_span: Option<LifeSpan>,
    #[serde(deserialize_with = "de::nn")]
    pub aliases: Vec<Alias>,
    #[serde(deserialize_with = "de::nn")]
    pub relations: Vec<Relation>,
    #[serde(deserialize_with = "de::nn")]
    pub genres: Vec<Genre>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "kebab-case")]
pub struct Coordinates {
    #[serde(deserialize_with = "de::opt_f64")]
    pub latitude: Option<f64>,
    #[serde(deserialize_with = "de::opt_f64")]
    pub longitude: Option<f64>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "kebab-case")]
pub struct Place {
    #[serde(deserialize_with = "de::nn")]
    pub id: String,
    #[serde(deserialize_with = "de::nn")]
    pub name: String,
    /// "Studio", "Venue", …
    pub r#type: Option<String>,
    #[serde(deserialize_with = "de::nn")]
    pub address: String,
    pub area: Option<Area>,
    pub coordinates: Option<Coordinates>,
    #[serde(deserialize_with = "de::nn")]
    pub disambiguation: String,
    pub life_span: Option<LifeSpan>,
    #[serde(deserialize_with = "de::nn")]
    pub aliases: Vec<Alias>,
    #[serde(deserialize_with = "de::nn")]
    pub relations: Vec<Relation>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "kebab-case")]
pub struct WorkAttribute {
    pub r#type: Option<String>,
    #[serde(deserialize_with = "de::string")]
    pub value: String,
}

/// A work (composition). Work-level relationships (writer, composer, lyricist, publisher, …)
/// come back nested inside recording → "performance" relationships.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "kebab-case")]
pub struct Work {
    #[serde(deserialize_with = "de::nn")]
    pub id: String,
    #[serde(deserialize_with = "de::nn")]
    pub title: String,
    pub r#type: Option<String>,
    #[serde(deserialize_with = "de::nn")]
    pub iswcs: Vec<String>,
    #[serde(deserialize_with = "de::nn")]
    pub languages: Vec<String>,
    #[serde(deserialize_with = "de::nn")]
    pub attributes: Vec<WorkAttribute>,
    #[serde(deserialize_with = "de::nn")]
    pub disambiguation: String,
    #[serde(deserialize_with = "de::nn")]
    pub relations: Vec<Relation>,
}

/// A release search or browse result.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "kebab-case")]
pub struct ReleaseHit {
    /// Search relevance 0–100; 0 for browse results.
    #[serde(deserialize_with = "de::u32_or_zero")]
    pub score: u32,
    #[serde(deserialize_with = "de::nn")]
    pub id: String,
    #[serde(deserialize_with = "de::nn")]
    pub title: String,
    #[serde(deserialize_with = "de::nn")]
    pub disambiguation: String,
    pub status: Option<String>,
    pub date: Option<String>,
    pub country: Option<String>,
    pub barcode: Option<String>,
    pub packaging: Option<String>,
    #[serde(deserialize_with = "de::nn")]
    pub artist_credit: ArtistCredit,
    /// Search results carry id, title, primary type and secondary types.
    pub release_group: Option<ReleaseGroup>,
    #[serde(deserialize_with = "de::nn")]
    pub label_info: Vec<LabelInfo>,
    /// Format and track count per medium.
    #[serde(deserialize_with = "de::nn")]
    pub media: Vec<Medium>,
    /// Total tracks; filled from `media` when the answer has no total.
    #[serde(deserialize_with = "de::opt_u32")]
    pub track_count: Option<u32>,
}

/// A recording search result.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "kebab-case")]
pub struct RecordingHit {
    #[serde(deserialize_with = "de::u32_or_zero")]
    pub score: u32,
    #[serde(flatten)]
    pub recording: Recording,
}
