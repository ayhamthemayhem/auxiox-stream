//! Credit normalisation for Auxiox (spec §6.2, §6.3, CR-001 to CR-009).
//!
//! Pure logic with no I/O: turns MusicBrainz relationships, Discogs role and track-range strings and file tags into
//! normalised [`RoleSpec`]s, and merges claims from several sources into one credit list. The mapping tables live
//! in `data/*.toml` and are compiled in.

mod data;
mod discogs;
mod merge;
mod musicbrainz;
mod role;
mod tags;

pub use discogs::{RangeError, discogs_roles, resolve_track_range, strip_discogs_suffix};
pub use merge::{CreditClaim, MergedCredit, Scope, SourceKind, SourceRef, merge};
pub use musicbrainz::{musicbrainz_role, musicbrainz_roles};
pub use role::{Attribute, Category, Role, RoleSpec};
pub use tags::{TagCredit, tag_credits};
