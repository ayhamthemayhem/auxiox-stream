//! The §6.3 role taxonomy: display categories, normalised roles, credit attributes and
//! the [`RoleSpec`] every source parser produces.

use std::collections::BTreeSet;

use serde::{Deserialize, Serialize};

/// §6.3 display categories, in display order.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Category {
    MainArtists,
    Writing,
    Performance,
    Production,
    Engineering,
    Studios,
    Artwork,
    Business,
    Other,
}

impl Category {
    /// Every category, in display order.
    pub fn all() -> &'static [Category] {
        use Category::*;
        &[MainArtists, Writing, Performance, Production, Engineering, Studios, Artwork, Business, Other]
    }

    /// The snake_case name used in serde and the database.
    pub fn as_str(self) -> &'static str {
        match self {
            Category::MainArtists => "main_artists",
            Category::Writing => "writing",
            Category::Performance => "performance",
            Category::Production => "production",
            Category::Engineering => "engineering",
            Category::Studios => "studios",
            Category::Artwork => "artwork",
            Category::Business => "business",
            Category::Other => "other",
        }
    }

    /// Parses [`Category::as_str`].
    pub fn parse(s: &str) -> Option<Category> {
        Category::all().iter().copied().find(|c| c.as_str() == s)
    }

    /// English heading for the album and person pages.
    pub fn label(self) -> &'static str {
        match self {
            Category::MainArtists => "Main artists",
            Category::Writing => "Writing",
            Category::Performance => "Performance",
            Category::Production => "Production",
            Category::Engineering => "Engineering",
            Category::Studios => "Studios",
            Category::Artwork => "Artwork & packaging",
            Category::Business => "Business",
            Category::Other => "Other",
        }
    }
}

// One list drives the enum, its serde names, `as_str`, `label` and `category`, so they cannot drift apart.
macro_rules! roles {
    ($($variant:ident = $name:literal, $label:literal, $category:ident;)*) => {
        /// Normalised roles (§6.3). Serde and the data files use the snake_case name from [`Role::as_str`].
        /// "Co-producer" is [`Role::Producer`] with [`Attribute::Co`]; "assistant engineer" is an engineering
        /// role with [`Attribute::Assistant`].
        #[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
        pub enum Role {
            $(
                #[doc = $label]
                #[serde(rename = $name)]
                $variant,
            )*
        }

        impl Role {
            /// Every role, grouped by category in display order.
            pub fn all() -> &'static [Role] {
                &[$(Role::$variant),*]
            }

            /// The snake_case name used in serde, the database and the data files.
            pub fn as_str(self) -> &'static str {
                match self {
                    $(Role::$variant => $name,)*
                }
            }

            /// English display label, e.g. "Mastering engineer".
            pub fn label(self) -> &'static str {
                match self {
                    $(Role::$variant => $label,)*
                }
            }

            /// The §6.3 display category.
            pub fn category(self) -> Category {
                match self {
                    $(Role::$variant => Category::$category,)*
                }
            }
        }
    };
}

roles! {
    PrimaryArtist = "primary_artist", "Primary artist", MainArtists;
    FeaturedArtist = "featured_artist", "Featured artist", MainArtists;
    Remixer = "remixer", "Remixer", MainArtists;
    DjMix = "dj_mix", "DJ mix", MainArtists;

    Composer = "composer", "Composer", Writing;
    Lyricist = "lyricist", "Lyricist", Writing;
    Writer = "writer", "Writer", Writing;
    Arranger = "arranger", "Arranger", Writing;
    Orchestrator = "orchestrator", "Orchestrator", Writing;
    Translator = "translator", "Translator", Writing;
    Librettist = "librettist", "Librettist", Writing;
    Publisher = "publisher", "Publisher", Writing;

    Performer = "performer", "Performer", Performance;
    Vocals = "vocals", "Vocals", Performance;
    Conductor = "conductor", "Conductor", Performance;
    ChorusMaster = "chorus_master", "Chorus master", Performance;
    Concertmaster = "concertmaster", "Concertmaster", Performance;
    Orchestra = "orchestra", "Orchestra", Performance;
    Ensemble = "ensemble", "Ensemble", Performance;
    Soloist = "soloist", "Soloist", Performance;

    Producer = "producer", "Producer", Production;
    ExecutiveProducer = "executive_producer", "Executive producer", Production;
    Programming = "programming", "Programming", Production;
    Sampling = "sampling", "Sampling", Production;
    AAndR = "a_and_r", "A&R", Production;

    RecordingEngineer = "recording_engineer", "Recording engineer", Engineering;
    MixingEngineer = "mixing_engineer", "Mixing engineer", Engineering;
    MasteringEngineer = "mastering_engineer", "Mastering engineer", Engineering;
    LacquerCut = "lacquer_cut", "Lacquer cut", Engineering;
    SoundEngineer = "sound_engineer", "Sound engineer", Engineering;
    AudioEditing = "audio_editing", "Audio editing", Engineering;
    Remastering = "remastering", "Remastering", Engineering;

    RecordedAt = "recorded_at", "Recorded at", Studios;
    MixedAt = "mixed_at", "Mixed at", Studios;
    MasteredAt = "mastered_at", "Mastered at", Studios;
    EditedAt = "edited_at", "Edited at", Studios;

    ArtDirection = "art_direction", "Art direction", Artwork;
    Design = "design", "Design", Artwork;
    Illustration = "illustration", "Illustration", Artwork;
    Photography = "photography", "Photography", Artwork;
    GraphicDesign = "graphic_design", "Graphic design", Artwork;
    LinerNotes = "liner_notes", "Liner notes", Artwork;

    Label = "label", "Label", Business;
    Distributor = "distributor", "Distributor", Business;
    Copyright = "copyright", "Copyright", Business;
    PhonographicCopyright = "phonographic_copyright", "Phonographic copyright", Business;
    Licensor = "licensor", "Licensor", Business;
    Management = "management", "Management", Business;

    Other = "other", "Other", Other;
}

impl Role {
    /// Inverse of [`Role::as_str`]; exact match only.
    pub fn parse(s: &str) -> Option<Role> {
        Role::all().iter().copied().find(|role| role.as_str() == s)
    }
}

/// Qualifiers on a credit (§6.2 `attributes`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Attribute {
    Lead,
    Additional,
    Guest,
    Solo,
    Assistant,
    Co,
    Executive,
    Associate,
    Uncredited,
}

impl Attribute {
    /// Every attribute.
    pub fn all() -> &'static [Attribute] {
        use Attribute::*;
        &[Lead, Additional, Guest, Solo, Assistant, Co, Executive, Associate, Uncredited]
    }

    /// The snake_case name used in serde and the data files.
    pub fn as_str(self) -> &'static str {
        match self {
            Attribute::Lead => "lead",
            Attribute::Additional => "additional",
            Attribute::Guest => "guest",
            Attribute::Solo => "solo",
            Attribute::Assistant => "assistant",
            Attribute::Co => "co",
            Attribute::Executive => "executive",
            Attribute::Associate => "associate",
            Attribute::Uncredited => "uncredited",
        }
    }

    /// Inverse of [`Attribute::as_str`]; exact match only.
    pub fn parse(s: &str) -> Option<Attribute> {
        Attribute::all().iter().copied().find(|attribute| attribute.as_str() == s)
    }
}

/// One normalised role claim parsed from a source.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct RoleSpec {
    pub role: Role,
    /// Canonical instrument or voice type for performer/vocals roles, lower case, using MusicBrainz instrument
    /// names where one exists ("fretless bass", "bass guitar", "electric guitar", "piano", "background vocals",
    /// "lead vocals").
    pub instrument: Option<String>,
    pub attributes: BTreeSet<Attribute>,
    /// Free qualifier that is not an instrument or attribute, e.g. "cover" from "Photography By [Cover]".
    pub note: Option<String>,
    /// The original text from the source (Discogs role string, or "mb:<link type>[attrs]", or the tag key).
    pub role_raw: String,
}

impl RoleSpec {
    /// A bare claim of `role` with no instrument, attributes or note.
    pub fn new(role: Role, role_raw: impl Into<String>) -> Self {
        RoleSpec { role, instrument: None, attributes: BTreeSet::new(), note: None, role_raw: role_raw.into() }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn serde_names_match_as_str_and_parse_round_trips() {
        for &role in Role::all() {
            let json = serde_json::to_string(&role).unwrap();
            assert_eq!(json, format!("\"{}\"", role.as_str()));
            assert_eq!(Role::parse(role.as_str()), Some(role));
            assert!(!role.label().is_empty());
        }
        for &attribute in Attribute::all() {
            let json = serde_json::to_string(&attribute).unwrap();
            assert_eq!(json, format!("\"{}\"", attribute.as_str()));
            assert_eq!(Attribute::parse(attribute.as_str()), Some(attribute));
        }
        assert_eq!(Role::parse("Producer"), None);
        assert_eq!(Role::parse("nonsense"), None);
    }

    #[test]
    fn every_category_has_a_role_and_roles_are_grouped_in_display_order() {
        for &category in Category::all() {
            assert!(Role::all().iter().any(|role| role.category() == category), "{category:?} is empty");
        }
        let categories: Vec<Category> = Role::all().iter().map(|role| role.category()).collect();
        assert!(categories.windows(2).all(|pair| pair[0] <= pair[1]));
    }

    #[test]
    fn spec_examples() {
        assert_eq!(Role::MasteringEngineer.label(), "Mastering engineer");
        assert_eq!(Role::MasteringEngineer.as_str(), "mastering_engineer");
        assert_eq!(Role::AAndR.as_str(), "a_and_r");
        assert_eq!(Role::DjMix.category(), Category::MainArtists);
        assert_eq!(Role::Vocals.category(), Category::Performance);
        assert_eq!(Role::Publisher.category(), Category::Writing);
        assert_eq!(Role::RecordedAt.category(), Category::Studios);
        assert_eq!(Role::Other.category(), Category::Other);
        assert_eq!(serde_json::to_string(&Category::MainArtists).unwrap(), "\"main_artists\"");
        assert_eq!(Role::all().len(), 49);
    }
}
