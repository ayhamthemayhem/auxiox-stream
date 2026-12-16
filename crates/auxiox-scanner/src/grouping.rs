//! SCAN-008 album grouping.
//!
//! A *unit* is the set of folders that can hold one album: a folder plus its disc
//! subfolders ("CD1", "Disc 2", "Side A"), or sibling folders that differ only by a disc
//! suffix ("Album (Disc 1)", "Album (Disc 2)"). Inside a unit files are grouped by album
//! title; a title group is split by album artist when several are tagged, or by track
//! artist when untagged albums collide on disc/track numbers (two albums, one folder).
//! Otherwise differing track artists mean a compilation. Files without an album tag
//! become one "Unsorted" group per folder.

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::path::Path;

use auxiox_core::normalize::{artist_key, key};
use auxiox_core::tags::{RawTags, TagView, key as tk, vinyl_side};

/// Where an album's files live.
#[derive(Debug, Clone, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct Unit {
    /// Folder containing the album (or its disc folders).
    pub root: String,
    /// For suffix-style disc folders, the shared name without the disc suffix.
    pub base: Option<String>,
}

impl Unit {
    /// The folder shown for albums of this unit (`root/base` for suffix-style units).
    pub fn display_folder(&self) -> String {
        match &self.base {
            Some(b) => Path::new(&self.root).join(b).to_string_lossy().into_owned(),
            None => self.root.clone(),
        }
    }

    /// Does a file in `folder` belong to this unit?
    pub fn contains(&self, folder: &str) -> bool {
        unit_of(folder) == *self
    }
}

/// Disc number from a folder name that is only a disc indicator: "CD1", "Disc 2",
/// "disc_03", "Side B", "CD 2 - Live", "Disc 1: The Hits".
pub fn pure_disc_folder(name: &str) -> Option<u32> {
    let lower = name.trim().to_ascii_lowercase();
    for prefix in ["disc", "disk", "cd", "side", "part", "vol", "volume"] {
        if let Some(rest) = lower.strip_prefix(prefix) {
            let rest = rest.trim_start_matches([' ', '_', '-', '.']);
            let (num, tail) = split_disc_token(rest)?;
            // Anything after the number must look like a subtitle separator.
            let tail = tail.trim();
            if tail.is_empty() || tail.starts_with(['-', ':', '–', '(', '[']) || tail.starts_with("- ") {
                return Some(num);
            }
            return None;
        }
    }
    None
}

/// Disc number and base name from "Album (Disc 1)", "Album CD2", "Album - Disc 3", "Album [CD 1]".
pub fn suffix_disc_folder(name: &str) -> Option<(String, u32)> {
    let lower = name.to_ascii_lowercase();
    for marker in ["disc", "disk", "cd"] {
        let Some(pos) = lower.rfind(marker) else { continue };
        if pos == 0 {
            continue;
        }
        let before = &name[..pos];
        // The marker must start a word.
        if !before.ends_with([' ', '(', '[', '-', '_']) {
            continue;
        }
        let after = lower[pos + marker.len()..].trim_start_matches([' ', '_', '-', '.']);
        let Some((num, tail)) = split_disc_token(after) else { continue };
        let tail = tail.trim();
        if !(tail.is_empty() || tail == ")" || tail == "]") {
            continue;
        }
        let base = before.trim_end_matches([' ', '(', '[', '-', '_']).trim().to_string();
        if base.is_empty() {
            continue;
        }
        return Some((base, num));
    }
    None
}

fn split_disc_token(s: &str) -> Option<(u32, &str)> {
    let digits: String = s.chars().take_while(char::is_ascii_digit).collect();
    if !digits.is_empty() {
        return Some((digits.parse().ok()?, &s[digits.len()..]));
    }
    // Single side letter: "a", "b", ... (only directly followed by end or separator).
    let mut chars = s.chars();
    let c = chars.next()?;
    let rest = chars.as_str();
    if c.is_ascii_lowercase() && c <= 'h' && (rest.is_empty() || rest.starts_with([' ', '-', ':', '(', '['])) {
        return Some((c as u32 - 'a' as u32 + 1, rest));
    }
    None
}

/// The unit a folder belongs to.
pub fn unit_of(folder: &str) -> Unit {
    let p = Path::new(folder);
    let name = p.file_name().and_then(|n| n.to_str()).unwrap_or("");
    let parent = p.parent().map(|x| x.to_string_lossy().into_owned());
    if let Some(parent) = parent.filter(|x| !x.is_empty()) {
        if pure_disc_folder(name).is_some() {
            return Unit { root: parent, base: None };
        }
        if let Some((base, _)) = suffix_disc_folder(name) {
            return Unit { root: parent, base: Some(base) };
        }
    }
    Unit { root: folder.to_string(), base: None }
}

/// Disc number implied by the folder a file is in, if it is a disc folder.
pub fn folder_disc(folder: &str) -> Option<u32> {
    let name = Path::new(folder).file_name()?.to_str()?;
    pure_disc_folder(name).or_else(|| suffix_disc_folder(name).map(|(_, n)| n))
}

/// A file as seen by the grouping step.
#[derive(Debug, Clone)]
pub struct GroupFile {
    pub id: String,
    pub path: String,
    pub folder: String,
    pub tags: RawTags,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Group {
    /// Stable identity of the group within its unit.
    pub key: String,
    pub is_unsorted: bool,
    /// Indices into the input slice, in tracklist order.
    pub files: Vec<usize>,
}

/// Disc for a file: tag first, else the disc folder, else 1.
pub fn disc_of(f: &GroupFile) -> u32 {
    TagView(&f.tags).disc().0.or_else(|| folder_disc(&f.folder)).unwrap_or(1)
}

/// Sort key within an album: disc, vinyl side, track number, path.
pub fn track_sort_key(f: &GroupFile) -> (u32, u32, u32, String) {
    let v = TagView(&f.tags);
    let side = v.track_number_text().and_then(vinyl_side).map_or(0, |c| c as u32);
    (disc_of(f), side, v.track().0.unwrap_or(u32::MAX), f.path.clone())
}

pub fn group(files: &[GroupFile]) -> Vec<Group> {
    // 1. Split by album title (MBID only when there is no title).
    let mut by_title: BTreeMap<String, Vec<usize>> = BTreeMap::new();
    let mut unsorted: BTreeMap<String, Vec<usize>> = BTreeMap::new();
    for (i, f) in files.iter().enumerate() {
        let v = TagView(&f.tags);
        match (v.get(tk::ALBUM), v.get(tk::MB_ALBUM_ID)) {
            (Some(album), _) if !key(album).is_empty() => {
                by_title.entry(format!("t:{}", key(album))).or_default().push(i)
            }
            (_, Some(mbid)) => by_title.entry(format!("mb:{mbid}")).or_default().push(i),
            _ => unsorted.entry(f.folder.clone()).or_default().push(i),
        }
    }

    let mut groups = Vec::new();
    for (title_key, idx) in by_title {
        for (sub_key, sub) in split_by_artist(files, idx) {
            let key = if sub_key.is_empty() { title_key.clone() } else { format!("{title_key}|{sub_key}") };
            groups.push(Group { key, is_unsorted: false, files: sorted(files, sub) });
        }
    }
    for (folder, idx) in unsorted {
        let name = Path::new(&folder).file_name().and_then(|n| n.to_str()).unwrap_or("").to_string();
        groups.push(Group { key: format!("unsorted:{}", key(&name)), is_unsorted: true, files: sorted(files, idx) });
    }
    groups
}

fn sorted(files: &[GroupFile], mut idx: Vec<usize>) -> Vec<usize> {
    idx.sort_by_cached_key(|&i| track_sort_key(&files[i]));
    idx
}

/// Splits one title group. Returns (sub-key, files); a single group has an empty sub-key.
fn split_by_artist(files: &[GroupFile], idx: Vec<usize>) -> Vec<(String, Vec<usize>)> {
    let album_artist = |i: usize| TagView(&files[i].tags).get(tk::ALBUM_ARTIST).map(artist_key);
    let artist = |i: usize| TagView(&files[i].tags).get(tk::ARTIST).map(artist_key).unwrap_or_default();

    let distinct_aa: BTreeSet<String> = idx.iter().filter_map(|&i| album_artist(i)).collect();
    if distinct_aa.len() > 1 {
        // Several album artists: one album each. Files without one join the album whose
        // album artist matches their track artist, else the most common album artist.
        let mut counts: HashMap<&String, usize> = HashMap::new();
        for &i in &idx {
            if let Some(aa) = album_artist(i)
                && let Some(k) = distinct_aa.get(&aa)
            {
                *counts.entry(k).or_default() += 1;
            }
        }
        let most_common = counts.iter().max_by_key(|(k, n)| (**n, std::cmp::Reverse(*k))).map(|(k, _)| (*k).clone());
        let mut out: BTreeMap<String, Vec<usize>> = BTreeMap::new();
        for &i in &idx {
            let target = album_artist(i)
                .or_else(|| Some(artist(i)).filter(|a| distinct_aa.contains(a)))
                .or_else(|| most_common.clone())
                .unwrap_or_default();
            out.entry(format!("aa:{target}")).or_default().push(i);
        }
        return out.into_iter().collect();
    }

    if distinct_aa.is_empty() {
        let artists: BTreeSet<String> = idx.iter().map(|&i| artist(i)).collect();
        if artists.len() > 1 && has_position_clash(files, &idx) {
            // Two untagged albums with the same title in one folder: split by artist if that
            // removes the clash; otherwise keep one album (e.g. duplicates of one compilation).
            let mut out: BTreeMap<String, Vec<usize>> = BTreeMap::new();
            for &i in &idx {
                out.entry(format!("a:{}", artist(i))).or_default().push(i);
            }
            if out.values().all(|g| !has_position_clash(files, g)) {
                return out.into_iter().collect();
            }
        }
    }
    vec![(String::new(), idx)]
}

/// True if two files claim the same disc + track number with different titles.
fn has_position_clash(files: &[GroupFile], idx: &[usize]) -> bool {
    let mut seen: HashMap<(u32, u32, u32), String> = HashMap::new();
    for &i in idx {
        let f = &files[i];
        let v = TagView(&f.tags);
        let Some(n) = v.track().0 else { continue };
        let side = v.track_number_text().and_then(vinyl_side).map_or(0, |c| c as u32);
        let title = v.get(tk::TITLE).map(key).unwrap_or_default();
        if let Some(prev) = seen.insert((disc_of(f), side, n), title.clone())
            && prev != title
        {
            return true;
        }
    }
    false
}

#[cfg(test)]
mod tests {
    use super::*;

    fn file(path: &str, tags: &[(&str, &str)]) -> GroupFile {
        let p = Path::new(path);
        let mut t = RawTags::new();
        for (k, v) in tags {
            t.entry((*k).to_string()).or_default().push((*v).to_string());
        }
        GroupFile {
            id: path.to_string(),
            path: path.to_string(),
            folder: p.parent().unwrap().to_string_lossy().into_owned(),
            tags: t,
        }
    }

    fn paths(files: &[GroupFile], g: &Group) -> Vec<String> {
        g.files.iter().map(|&i| files[i].path.clone()).collect()
    }

    #[test]
    fn disc_folder_names() {
        assert_eq!(pure_disc_folder("CD1"), Some(1));
        assert_eq!(pure_disc_folder("Disc 2"), Some(2));
        assert_eq!(pure_disc_folder("disc_03"), Some(3));
        assert_eq!(pure_disc_folder("Side B"), Some(2));
        assert_eq!(pure_disc_folder("CD 2 - Live at Wembley"), Some(2));
        assert_eq!(pure_disc_folder("Discovery"), None);
        assert_eq!(pure_disc_folder("Cdrom"), None);
        assert_eq!(pure_disc_folder("Sidewinder"), None);
        assert_eq!(suffix_disc_folder("The Wall (Disc 1)"), Some(("The Wall".into(), 1)));
        assert_eq!(suffix_disc_folder("The Wall CD2"), Some(("The Wall".into(), 2)));
        assert_eq!(suffix_disc_folder("The Wall - Disc 3"), Some(("The Wall".into(), 3)));
        assert_eq!(suffix_disc_folder("Discovery"), None);
        assert_eq!(suffix_disc_folder("ABCD1"), None);
    }

    #[test]
    fn units() {
        assert_eq!(unit_of("/m/A/Album/CD1"), Unit { root: "/m/A/Album".into(), base: None });
        assert_eq!(unit_of("/m/A/Album"), Unit { root: "/m/A/Album".into(), base: None });
        assert_eq!(unit_of("/m/A/The Wall (Disc 2)"), Unit { root: "/m/A".into(), base: Some("The Wall".into()) });
        assert!(unit_of("/m/A/Album/CD1").contains("/m/A/Album/CD2"));
        assert!(unit_of("/m/A/Album/CD1").contains("/m/A/Album"));
        assert!(!unit_of("/m/A/Album/CD1").contains("/m/A/Other/CD1"));
    }

    #[test]
    fn multi_disc_across_folders() {
        let files = vec![
            file("/m/Box/CD2/01.flac", &[("ALBUM", "Box"), ("TRACKNUMBER", "1"), ("ARTIST", "A")]),
            file("/m/Box/CD1/01.flac", &[("ALBUM", "Box"), ("TRACKNUMBER", "1"), ("ARTIST", "A")]),
            file("/m/Box/CD1/02.flac", &[("ALBUM", "Box"), ("TRACKNUMBER", "2"), ("ARTIST", "A")]),
        ];
        let g = group(&files);
        assert_eq!(g.len(), 1);
        assert_eq!(paths(&files, &g[0]), ["/m/Box/CD1/01.flac", "/m/Box/CD1/02.flac", "/m/Box/CD2/01.flac"]);
    }

    #[test]
    fn several_albums_in_one_folder() {
        let files = vec![
            file("/m/x/a1.mp3", &[("ALBUM", "First"), ("ALBUMARTIST", "A"), ("TRACKNUMBER", "1")]),
            file("/m/x/b1.mp3", &[("ALBUM", "Second"), ("ALBUMARTIST", "B"), ("TRACKNUMBER", "1")]),
            file("/m/x/a2.mp3", &[("ALBUM", "First"), ("ALBUMARTIST", "A"), ("TRACKNUMBER", "2")]),
        ];
        let g = group(&files);
        assert_eq!(g.len(), 2);
    }

    #[test]
    fn same_title_different_album_artists() {
        let files = vec![
            file("/m/x/1.mp3", &[("ALBUM", "Greatest Hits"), ("ALBUMARTIST", "Queen"), ("TRACKNUMBER", "1")]),
            file("/m/x/2.mp3", &[("ALBUM", "Greatest Hits"), ("ALBUMARTIST", "ABBA"), ("TRACKNUMBER", "1")]),
        ];
        assert_eq!(group(&files).len(), 2);
    }

    #[test]
    fn compilation_stays_together() {
        let files = vec![
            file("/m/c/1.mp3", &[("ALBUM", "Now 1"), ("ARTIST", "X"), ("TRACKNUMBER", "1")]),
            file("/m/c/2.mp3", &[("ALBUM", "Now 1"), ("ARTIST", "Y feat. Z"), ("TRACKNUMBER", "2")]),
            file("/m/c/3.mp3", &[("ALBUM", "Now 1"), ("ARTIST", "W"), ("TRACKNUMBER", "3")]),
        ];
        let g = group(&files);
        assert_eq!(g.len(), 1);
        assert_eq!(g[0].files.len(), 3);
    }

    #[test]
    fn untagged_same_title_albums_split_on_position_clash() {
        let files = vec![
            file("/m/x/1.mp3", &[("ALBUM", "Live"), ("ARTIST", "A"), ("TRACKNUMBER", "1"), ("TITLE", "a")]),
            file("/m/x/2.mp3", &[("ALBUM", "Live"), ("ARTIST", "B"), ("TRACKNUMBER", "1"), ("TITLE", "b")]),
        ];
        assert_eq!(group(&files).len(), 2);
    }

    #[test]
    fn loose_singles_are_unsorted_per_folder() {
        let files = vec![
            file("/m/loose/a.mp3", &[("TITLE", "a")]),
            file("/m/loose/b.mp3", &[("TITLE", "b")]),
            file("/m/loose/CD1/c.mp3", &[("TITLE", "c")]),
        ];
        let g = group(&files);
        assert_eq!(g.len(), 2);
        assert!(g.iter().all(|g| g.is_unsorted));
    }

    #[test]
    fn mismatched_mbids_stay_one_album() {
        // Fixture 12: one album whose tracks carry different release MBIDs.
        let files = vec![
            file("/m/x/1.flac", &[("ALBUM", "X"), ("MUSICBRAINZ_ALBUMID", "aaa"), ("TRACKNUMBER", "1")]),
            file("/m/x/2.flac", &[("ALBUM", "X"), ("MUSICBRAINZ_ALBUMID", "bbb"), ("TRACKNUMBER", "2")]),
        ];
        assert_eq!(group(&files).len(), 1);
    }

    #[test]
    fn vinyl_sides_sort() {
        let files = vec![
            file("/m/v/b1.flac", &[("ALBUM", "V"), ("TRACKNUMBER", "B1")]),
            file("/m/v/a2.flac", &[("ALBUM", "V"), ("TRACKNUMBER", "A2")]),
            file("/m/v/a1.flac", &[("ALBUM", "V"), ("TRACKNUMBER", "A1")]),
        ];
        let g = group(&files);
        assert_eq!(g.len(), 1, "A1 and B1 are not a clash");
        assert_eq!(paths(&files, &g[0]), ["/m/v/a1.flac", "/m/v/a2.flac", "/m/v/b1.flac"]);
    }
}
