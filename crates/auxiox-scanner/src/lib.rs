//! Library scanning (§5): discovery, tag reading, file fingerprints, album grouping,
//! tag-derived library entities, audio analysis and file watching.

pub mod album;
pub mod analysis;
pub mod credits;
pub mod discover;
pub mod ffmpeg;
pub mod gapless;
pub mod grouping;
pub mod payload;
pub mod read;
pub mod scan;
pub mod watch;

pub use scan::{ScanReport, ScanRequest, scan};
