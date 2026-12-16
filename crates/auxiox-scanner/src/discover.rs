//! SCAN-001 file discovery: audio files and folder cover images under the library paths.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::time::UNIX_EPOCH;

use walkdir::WalkDir;

use crate::read::{is_audio_path, path_string};

/// Folder names that are never scanned (Synology, QNAP, macOS metadata).
const IGNORED_DIRS: &[&str] =
    &["@eaDir", "#recycle", "#snapshot", ".AppleDouble", "@Recycle", "$RECYCLE.BIN", "lost+found"];

/// Cover image file stems, best first.
const COVER_STEMS: &[&str] = &["cover", "folder", "front", "album", "albumart", "albumartlarge", "thumb"];
const IMAGE_EXTS: &[&str] = &["jpg", "jpeg", "png", "webp", "gif", "bmp"];

#[derive(Debug, Clone)]
pub struct FoundFile {
    pub path: PathBuf,
    pub root: PathBuf,
    pub size: u64,
    pub mtime_ns: i64,
}

#[derive(Debug, Default)]
pub struct Discovery {
    pub files: Vec<FoundFile>,
    /// Best cover image per folder.
    pub covers: BTreeMap<String, PathBuf>,
    pub errors: Vec<String>,
}

fn is_ignored(name: &str) -> bool {
    name.starts_with('.') || IGNORED_DIRS.iter().any(|d| d.eq_ignore_ascii_case(name))
}

fn cover_rank(path: &Path) -> Option<usize> {
    let ext = path.extension()?.to_str()?.to_ascii_lowercase();
    if !IMAGE_EXTS.contains(&ext.as_str()) {
        return None;
    }
    let stem = path.file_stem()?.to_str()?.to_ascii_lowercase();
    COVER_STEMS.iter().position(|s| *s == stem).or_else(|| stem.starts_with("albumart").then_some(COVER_STEMS.len()))
}

/// Walks `start` (a library root or a folder inside `root`).
pub fn walk(start: &Path, root: &Path, out: &mut Discovery) {
    let mut cover_ranks: BTreeMap<String, usize> = BTreeMap::new();
    let walker = WalkDir::new(start)
        .follow_links(true)
        .into_iter()
        .filter_entry(|e| e.depth() == 0 || !e.file_name().to_str().is_some_and(is_ignored));
    for entry in walker {
        let entry = match entry {
            Ok(e) => e,
            Err(err) => {
                out.errors.push(format!("{}: {err}", err.path().map(|p| p.display().to_string()).unwrap_or_default()));
                continue;
            }
        };
        if !entry.file_type().is_file() {
            continue;
        }
        let path = entry.path();
        if is_audio_path(path) {
            let Ok(md) = entry.metadata() else { continue };
            let mtime_ns =
                md.modified().ok().and_then(|t| t.duration_since(UNIX_EPOCH).ok()).map_or(0, |d| d.as_nanos() as i64);
            out.files.push(FoundFile { path: path.to_path_buf(), root: root.to_path_buf(), size: md.len(), mtime_ns });
        } else if let Some(rank) = cover_rank(path) {
            let folder = path.parent().map(path_string).unwrap_or_default();
            if cover_ranks.get(&folder).is_none_or(|r| rank < *r) {
                cover_ranks.insert(folder.clone(), rank);
                out.covers.insert(folder, path.to_path_buf());
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finds_audio_and_covers_skipping_ignored() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        let album = root.join("Artist").join("Album");
        std::fs::create_dir_all(album.join("@eaDir")).unwrap();
        std::fs::create_dir_all(root.join(".hidden")).unwrap();
        std::fs::write(album.join("01.flac"), b"x").unwrap();
        std::fs::write(album.join("notes.txt"), b"x").unwrap();
        std::fs::write(album.join("Folder.jpg"), b"x").unwrap();
        std::fs::write(album.join("cover.png"), b"x").unwrap();
        std::fs::write(album.join("@eaDir").join("01.flac"), b"x").unwrap();
        std::fs::write(album.join(".02.flac"), b"x").unwrap();
        std::fs::write(root.join(".hidden").join("03.mp3"), b"x").unwrap();

        let mut d = Discovery::default();
        walk(root, root, &mut d);
        assert_eq!(d.files.len(), 1, "{:?}", d.files);
        assert_eq!(d.files[0].path, album.join("01.flac"));
        assert_eq!(d.covers.get(&path_string(&album)), Some(&album.join("cover.png")));
    }
}
