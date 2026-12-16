//! Domain types shared by every Auxiox crate: identifiers, time helpers,
//! name normalisation, artist-string splitting and audio quality labels.

pub mod artist_split;
pub mod error;
pub mod events;
pub mod id;
pub mod jobs;
pub mod normalize;
pub mod quality;
pub mod tags;
pub mod time;

pub use error::{Error, Result};
pub use id::new_id;

/// Version of the running build (from the workspace `Cargo.toml`).
/// The running version: the workspace version, or `AUXIOX_BUILD_VERSION` when set at
/// build time (test and nightly builds; see scripts/test-update.sh).
pub const VERSION: &str = match option_env!("AUXIOX_BUILD_VERSION") {
    Some(v) => v,
    None => env!("CARGO_PKG_VERSION"),
};
