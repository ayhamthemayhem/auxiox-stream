//! Test data for Auxiox: the fixture library (§13.2) and synthetic load-test libraries
//! (§13.1), generated from tones and silence so they are small and legally safe.

pub mod audio;
pub mod bits;
pub mod library;
pub mod world;

use std::io;
use std::path::Path;

use audio::{Pcm, Signal, Tags};

const ARTIST_WORDS: &[&str] = &[
    "Amber", "Velvet", "Northern", "Paper", "Static", "Copper", "Hollow", "Silver", "Quiet", "Electric", "Lunar",
    "Glass", "Wild", "Golden", "Distant", "Neon", "Cedar", "Iron", "Coral", "Midnight",
];
const NOUNS: &[&str] = &[
    "Harbor",
    "Engines",
    "Foxes",
    "Lanterns",
    "Rivers",
    "Machines",
    "Orchard",
    "Signals",
    "Tides",
    "Satellites",
    "Pines",
    "Canyons",
    "Ghosts",
    "Islands",
    "Mirrors",
    "Comets",
    "Dunes",
    "Bells",
    "Wolves",
    "Gardens",
];

/// Writes a synthetic library of `tracks` tagged FLAC files (10 per album, 5 s of
/// near-silence each) under `root`, using all CPU cores. Returns the number of files.
pub fn write_synthetic_library(root: &Path, tracks: usize) -> io::Result<usize> {
    let albums = tracks.div_ceil(10);
    let threads = std::thread::available_parallelism().map(|n| n.get()).unwrap_or(4);
    let written = std::sync::atomic::AtomicUsize::new(0);
    std::thread::scope(|s| -> io::Result<()> {
        let handles: Vec<_> = (0..threads)
            .map(|t| {
                let written = &written;
                s.spawn(move || -> io::Result<()> {
                    for a in (t..albums).step_by(threads) {
                        let n = (tracks - a * 10).min(10);
                        write_synthetic_album(root, a, n)?;
                        written.fetch_add(n, std::sync::atomic::Ordering::Relaxed);
                    }
                    Ok(())
                })
            })
            .collect();
        for h in handles {
            h.join().map_err(|_| io::Error::other("generator thread panicked"))??;
        }
        Ok(())
    })?;
    Ok(written.into_inner())
}

fn write_synthetic_album(root: &Path, a: usize, n: usize) -> io::Result<()> {
    let artist_no = a / 5; // five albums per artist
    let artist = format!(
        "{} {} {}",
        ARTIST_WORDS[artist_no % ARTIST_WORDS.len()],
        NOUNS[(artist_no / ARTIST_WORDS.len()) % NOUNS.len()],
        artist_no / (ARTIST_WORDS.len() * NOUNS.len()) + 1
    );
    let title = format!("{} {} Vol. {}", NOUNS[a % NOUNS.len()], ARTIST_WORDS[(a / 7) % ARTIST_WORDS.len()], a);
    let year = 1960 + (a % 64);
    let dir = root.join(library::sanitize(&artist)).join(format!("{} ({year})", library::sanitize(&title)));
    std::fs::create_dir_all(&dir)?;
    for i in 0..n {
        let track_title = format!("{} {}", NOUNS[(a + i) % NOUNS.len()], i + 1);
        let tags: Tags = vec![
            ("ARTIST".into(), artist.clone()),
            ("ALBUMARTIST".into(), artist.clone()),
            ("ALBUM".into(), title.clone()),
            ("DATE".into(), year.to_string()),
            ("TITLE".into(), track_title.clone()),
            ("TRACKNUMBER".into(), (i + 1).to_string()),
            ("TOTALTRACKS".into(), n.to_string()),
            ("GENRE".into(), ["Rock", "Jazz", "Electronic", "Folk", "Classical"][a % 5].into()),
        ];
        let seed = (a * 100 + i) as u64 + 1;
        let bytes = audio::flac(&Pcm::cd(5.0, Signal::Silence, seed), &tags, None);
        std::fs::write(dir.join(format!("{:02} {track_title}.flac", i + 1)), bytes)?;
    }
    Ok(())
}
