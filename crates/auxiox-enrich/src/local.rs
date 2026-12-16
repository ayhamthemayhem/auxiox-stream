//! The local album as the matcher sees it (§6.4): files, their tags and the
//! [`auxiox_match::LocalAlbum`] built from them.

use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

use auxiox_core::normalize::{key, split_edition};
use auxiox_core::tags::{RawTags, TagView, key as tk, year_of};
use auxiox_db::Db;
use auxiox_db::matching::{self, MatchAlbum, MatchFile};
use auxiox_match::{LocalAlbum, LocalTrack};
use auxiox_scanner::grouping::folder_disc;
use serde::Deserialize;

use crate::{Error, Result};

/// `local_album.tag_summary` as the scanner writes it.
#[derive(Clone, Debug, Default, Deserialize)]
#[serde(default)]
pub struct TagSummary {
    pub album: Option<String>,
    pub edition: Option<String>,
    pub album_artist: Option<String>,
    pub mb_album_ids: Vec<String>,
    pub mb_release_group_id: Option<String>,
    pub discogs_release_id: Option<i64>,
    pub barcode: Option<String>,
    pub catalog_numbers: Vec<String>,
    pub date: Option<String>,
}

/// One local album with everything the pipeline needs.
#[derive(Clone, Debug)]
pub struct Local {
    pub album: MatchAlbum,
    pub summary: TagSummary,
    /// In track order; `view.tracks[i]` describes `files[i]`.
    pub files: Vec<MatchFile>,
    pub tags: Vec<RawTags>,
    pub view: LocalAlbum,
    /// `MUSICBRAINZ_ALBUMID` per file (`None` when a file has none).
    pub file_release_mbids: Vec<Option<String>>,
    pub labels: Vec<String>,
    /// False for loose files that do not look like one album ("Singles"): those are not
    /// searched for.
    pub album_like: bool,
}

impl Local {
    /// The release MBIDs tagged on the files, distinct, in file order.
    pub fn release_mbids(&self) -> Vec<String> {
        let mut out: Vec<String> = Vec::new();
        for id in self.file_release_mbids.iter().flatten() {
            if !out.contains(id) {
                out.push(id.clone());
            }
        }
        out
    }

    /// Every file carries the same release MBID.
    pub fn agreed_release_mbid(&self) -> Option<String> {
        let ids = self.release_mbids();
        let all_tagged = self.file_release_mbids.iter().all(Option::is_some);
        (ids.len() == 1 && all_tagged).then(|| ids[0].clone())
    }

    pub fn discogs_release_id(&self) -> Option<u64> {
        self.summary.discogs_release_id.and_then(|i| u64::try_from(i).ok()).filter(|i| *i > 0)
    }

    pub fn is_untagged(&self) -> bool {
        self.tags.iter().all(|t| TagView(t).get(tk::TITLE).is_none() && TagView(t).get(tk::ALBUM).is_none())
    }

    /// Indexes of the files with a chromaprint, spread over the album, at most `n`.
    pub fn fingerprint_sample(&self, n: usize) -> Vec<usize> {
        let with: Vec<usize> = (0..self.files.len()).filter(|&i| self.files[i].chromaprint.is_some()).collect();
        if with.len() <= n {
            return with;
        }
        (0..n).map(|k| with[k * with.len() / n]).collect()
    }
}

pub async fn load(db: &Db, id: &str) -> Result<Local> {
    let album = matching::match_album(db, id).await?.ok_or_else(|| Error::NotFound(format!("local album {id}")))?;
    let files = matching::album_files(db, id).await?;
    Ok(build(album, files))
}

/// Builds the matcher's view of a local album.
pub fn build(album: MatchAlbum, mut files: Vec<MatchFile>) -> Local {
    let summary: TagSummary = serde_json::from_str(&album.tag_summary).unwrap_or_default();
    let tags_of = |f: &MatchFile| -> RawTags { serde_json::from_str(&f.raw_tags).unwrap_or_default() };

    // Track order: disc (tag, else CD folder), vinyl side, number, path.
    let disc_of = |f: &MatchFile, t: &RawTags| -> Option<u32> {
        TagView(t).disc().0.or_else(|| Path::new(&f.path).parent().and_then(|p| p.to_str()).and_then(folder_disc))
    };
    files.sort_by_cached_key(|f| {
        let t = tags_of(f);
        let v = TagView(&t);
        let (number, _) = number_and_title(f, &t);
        let side = number.as_deref().and_then(auxiox_core::tags::vinyl_side).map_or(0, |c| c as u32);
        let pos = v.track().0.or_else(|| number.as_deref().and_then(leading_digits)).unwrap_or(u32::MAX);
        (disc_of(f, &t).unwrap_or(1), side, pos, f.path.clone())
    });
    let tags: Vec<RawTags> = files.iter().map(tags_of).collect();
    let views: Vec<TagView<'_>> = tags.iter().map(TagView).collect();

    let mut tracks = Vec::with_capacity(files.len());
    let mut per_disc_total: BTreeMap<u32, u32> = BTreeMap::new();
    let mut discs: BTreeSet<u32> = BTreeSet::new();
    for (f, t) in files.iter().zip(&tags) {
        let v = TagView(t);
        let disc = disc_of(f, t);
        let (number, title) = number_and_title(f, t);
        let position = v.track().0.or_else(|| number.as_deref().and_then(leading_digits));
        let total = v.track().1.or_else(|| v.get("TOTALTRACKS").and_then(leading_digits));
        if let Some(total) = total {
            let e = per_disc_total.entry(disc.unwrap_or(1)).or_default();
            *e = (*e).max(total);
        }
        discs.insert(disc.unwrap_or(1));
        let mut recording_ids: Vec<String> = v.all(tk::MB_RECORDING_ID).into_iter().map(String::from).collect();
        if let Some(json) = &f.acoustid_recordings {
            for id in serde_json::from_str::<Vec<String>>(json).unwrap_or_default() {
                if !recording_ids.contains(&id) {
                    recording_ids.push(id);
                }
            }
        }
        tracks.push(LocalTrack {
            disc,
            position,
            number,
            title,
            duration_ms: (f.duration_ms > 0).then_some(f.duration_ms),
            recording_ids,
        });
    }
    // A total is only known when every disc has one.
    let total_tracks = (!per_disc_total.is_empty() && discs.iter().all(|d| per_disc_total.contains_key(d)))
        .then(|| per_disc_total.values().sum());

    let majority = |k: &str| -> Option<String> {
        let mut counts: BTreeMap<&str, usize> = BTreeMap::new();
        for v in &views {
            if let Some(x) = v.get(k) {
                *counts.entry(x).or_default() += 1;
            }
        }
        counts.into_iter().max_by_key(|(_, n)| *n).map(|(s, _)| s.to_string())
    };
    let mut labels: Vec<String> = Vec::new();
    for v in &views {
        for l in v.all(tk::LABEL) {
            if !labels.iter().any(|x| x == l) {
                labels.push(l.to_string());
            }
        }
    }

    // Title, artist and year: tags, else the folder name "Artist - Title (Year)".
    let track_artists: BTreeSet<String> = views.iter().filter_map(|v| v.get(tk::ARTIST)).map(key).collect();
    let (mut title, mut artist, mut year) =
        (summary.album.clone(), summary.album_artist.clone(), summary.date.as_deref().and_then(year_of));
    let mut album_like = true;
    if album.is_unsorted {
        let folder_name = Path::new(&album.folder).file_name().and_then(|n| n.to_str()).unwrap_or("");
        match parse_folder_name(folder_name) {
            Some(parsed) if track_artists.len() <= 1 => {
                title = Some(parsed.title);
                artist = parsed.artist.or_else(|| views.iter().find_map(|v| v.get(tk::ARTIST)).map(String::from));
                year = year.or(parsed.year);
            }
            _ => album_like = false,
        }
    } else if let Some(t) = &title {
        title = Some(split_edition(t).0);
    }

    let file_release_mbids = views.iter().map(|v| v.get(tk::MB_ALBUM_ID).map(String::from)).collect();
    let view = LocalAlbum {
        title,
        artist,
        tracks,
        total_tracks,
        disc_count: Some(discs.len().max(1) as u32),
        barcode: summary.barcode.clone(),
        catalog_number: summary.catalog_numbers.first().cloned(),
        label: labels.first().cloned(),
        year,
        format: majority(tk::MEDIA),
    };
    Local { album, summary, files, tags, view, file_release_mbids, labels, album_like }
}

/// Track number as printed and title: tags, else the file name ("01 - Title", "A1. Title").
fn number_and_title(f: &MatchFile, t: &RawTags) -> (Option<String>, String) {
    let v = TagView(t);
    let stem = Path::new(&f.path).file_stem().and_then(|s| s.to_str()).unwrap_or("");
    let (file_number, file_title) = parse_file_name(stem);
    let number = v.track_number_text().map(String::from).or(file_number);
    let title = v.get(tk::TITLE).map(String::from).unwrap_or(file_title);
    (number, title)
}

fn leading_digits(s: &str) -> Option<u32> {
    let d: String = s.trim().chars().skip_while(|c| !c.is_ascii_digit()).take_while(char::is_ascii_digit).collect();
    d.parse().ok()
}

/// "01 - Tidewater" → ("01", "Tidewater"); "A1. Neon Gutter" → ("A1", "Neon Gutter");
/// "1-03 Title" → ("3", "Title"); "Tidewater" → (None, "Tidewater").
pub fn parse_file_name(stem: &str) -> (Option<String>, String) {
    let s = stem.trim();
    let mut chars = s.char_indices().peekable();
    let mut end = 0;
    // Optional side letter, then digits, optionally "disc-track".
    if let Some(&(_, c)) = chars.peek()
        && c.is_ascii_alphabetic()
    {
        let rest = &s[c.len_utf8()..];
        if !rest.starts_with(|d: char| d.is_ascii_digit()) {
            return (None, s.to_string());
        }
        chars.next();
        end = c.len_utf8();
    }
    let digits_start = end;
    while let Some(&(i, c)) = chars.peek() {
        if c.is_ascii_digit() {
            end = i + c.len_utf8();
            chars.next();
        } else {
            break;
        }
    }
    if end == digits_start || end - digits_start > 3 {
        return (None, s.to_string());
    }
    let mut number = s[..end].to_string();
    let mut rest = &s[end..];
    // "1-03 Title": disc-track.
    if let Some(r) = rest.strip_prefix('-')
        && let Some(n) = r.split(|c: char| !c.is_ascii_digit()).next()
        && !n.is_empty()
        && n.len() <= 3
        && r[n.len()..].starts_with([' ', '.', '-', '_'])
    {
        number = n.trim_start_matches('0').to_string();
        rest = &r[n.len()..];
    }
    let title = rest.trim_start_matches([' ', '.', '-', '_', ')']).trim();
    if title.is_empty() {
        return (None, s.to_string());
    }
    if number.chars().all(|c| c.is_ascii_digit()) {
        let n = number.trim_start_matches('0');
        number = if n.is_empty() { "0".into() } else { n.to_string() };
    }
    (Some(number), title.to_string())
}

#[derive(Debug, PartialEq, Eq)]
pub struct FolderName {
    pub artist: Option<String>,
    pub title: String,
    pub year: Option<i32>,
}

/// "The Lanterns - Hollow Coast (2011)" → artist, title, year. A name without " - " is
/// not an album folder ("Singles", "Downloads").
pub fn parse_folder_name(name: &str) -> Option<FolderName> {
    let name = name.trim();
    let (artist, rest) = name.split_once(" - ")?;
    let (artist, rest) = (artist.trim(), rest.trim());
    if artist.is_empty() || rest.is_empty() {
        return None;
    }
    // A trailing "(2011)" or "[2011]" is the year; other brackets stay in the title.
    let mut title = rest.to_string();
    let mut year = None;
    for (open, close) in [('(', ')'), ('[', ']')] {
        if title.ends_with(close)
            && let Some(i) = title.rfind(open)
        {
            let inner = &title[i + 1..title.len() - 1];
            if inner.len() == 4 && inner.chars().all(|c| c.is_ascii_digit()) {
                year = inner.parse().ok();
                title = title[..i].trim().to_string();
                break;
            }
        }
    }
    // "1998 - Title" style.
    if year.is_none()
        && let Some((y, t)) = title.split_once(" - ")
        && y.len() == 4
        && y.chars().all(|c| c.is_ascii_digit())
    {
        year = y.parse().ok();
        title = t.trim().to_string();
    }
    Some(FolderName { artist: Some(artist.to_string()), title, year })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn file_names() {
        assert_eq!(parse_file_name("01 - Tidewater"), (Some("1".into()), "Tidewater".into()));
        assert_eq!(parse_file_name("A1. Neon Gutter"), (Some("A1".into()), "Neon Gutter".into()));
        assert_eq!(parse_file_name("1-03 Glass Weather"), (Some("3".into()), "Glass Weather".into()));
        assert_eq!(parse_file_name("Tidewater"), (None, "Tidewater".into()));
        assert_eq!(parse_file_name("1979"), (None, "1979".into()));
        assert_eq!(parse_file_name("Mira Sol - Fireflies"), (None, "Mira Sol - Fireflies".into()));
        assert_eq!(parse_file_name("99 Luftballons"), (Some("99".into()), "Luftballons".into()));
    }

    #[test]
    fn folder_names() {
        assert_eq!(
            parse_folder_name("The Lanterns - Hollow Coast (2011)"),
            Some(FolderName { artist: Some("The Lanterns".into()), title: "Hollow Coast".into(), year: Some(2011) })
        );
        assert_eq!(
            parse_folder_name("The Lanterns - Hollow Coast"),
            Some(FolderName { artist: Some("The Lanterns".into()), title: "Hollow Coast".into(), year: None })
        );
        assert_eq!(
            parse_folder_name("Vela Quartet - 1998 - Meridian"),
            Some(FolderName { artist: Some("Vela Quartet".into()), title: "Meridian".into(), year: Some(1998) })
        );
        assert_eq!(parse_folder_name("Singles"), None);
    }
}
