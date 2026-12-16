//! Canonical view of file tags.
//!
//! The scanner stores every tag of a file in `audio_file.raw_tags` as a JSON object
//! mapping an upper-case key to all of its values (SCAN-002). Keys use the names
//! MusicBrainz Picard uses for Vorbis comments (`ALBUMARTIST`, `MUSICBRAINZ_ALBUMID`, …);
//! keys with no common mapping keep their native name (e.g. an ID3 frame ID).

use std::collections::BTreeMap;

pub type RawTags = BTreeMap<String, Vec<String>>;

pub mod key {
    pub const TITLE: &str = "TITLE";
    pub const ARTIST: &str = "ARTIST";
    pub const ARTISTS: &str = "ARTISTS";
    pub const ARTIST_SORT: &str = "ARTISTSORT";
    pub const ALBUM: &str = "ALBUM";
    pub const ALBUM_ARTIST: &str = "ALBUMARTIST";
    pub const ALBUM_ARTIST_SORT: &str = "ALBUMARTISTSORT";
    pub const TRACK_NUMBER: &str = "TRACKNUMBER";
    pub const TRACK_TOTAL: &str = "TRACKTOTAL";
    pub const DISC_NUMBER: &str = "DISCNUMBER";
    pub const DISC_TOTAL: &str = "DISCTOTAL";
    pub const DISC_SUBTITLE: &str = "DISCSUBTITLE";
    pub const DATE: &str = "DATE";
    pub const ORIGINAL_DATE: &str = "ORIGINALDATE";
    pub const GENRE: &str = "GENRE";
    pub const LABEL: &str = "LABEL";
    pub const CATALOG_NUMBER: &str = "CATALOGNUMBER";
    pub const BARCODE: &str = "BARCODE";
    pub const MEDIA: &str = "MEDIA";
    pub const RELEASE_COUNTRY: &str = "RELEASECOUNTRY";
    pub const RELEASE_STATUS: &str = "RELEASESTATUS";
    pub const RELEASE_TYPE: &str = "RELEASETYPE";
    pub const COMPILATION: &str = "COMPILATION";
    pub const ISRC: &str = "ISRC";
    pub const MB_ALBUM_ID: &str = "MUSICBRAINZ_ALBUMID";
    pub const MB_RELEASE_GROUP_ID: &str = "MUSICBRAINZ_RELEASEGROUPID";
    /// Picard stores the *recording* MBID under this name.
    pub const MB_RECORDING_ID: &str = "MUSICBRAINZ_TRACKID";
    pub const MB_TRACK_ID: &str = "MUSICBRAINZ_RELEASETRACKID";
    pub const MB_ARTIST_ID: &str = "MUSICBRAINZ_ARTISTID";
    pub const MB_ALBUM_ARTIST_ID: &str = "MUSICBRAINZ_ALBUMARTISTID";
    pub const DISCOGS_RELEASE_ID: &str = "DISCOGS_RELEASE_ID";
}

/// Read-only helpers over a [`RawTags`] map.
pub struct TagView<'a>(pub &'a RawTags);

impl<'a> TagView<'a> {
    /// First non-empty, trimmed value of `key`.
    pub fn get(&self, key: &str) -> Option<&'a str> {
        self.0.get(key)?.iter().map(|v| v.trim()).find(|v| !v.is_empty())
    }

    /// All non-empty values of `key`.
    pub fn all(&self, key: &str) -> Vec<&'a str> {
        self.0.get(key).map(|vs| vs.iter().map(|v| v.trim()).filter(|v| !v.is_empty()).collect()).unwrap_or_default()
    }

    /// `(number, total)` from "3", "3/12" or separate total tags.
    pub fn track(&self) -> (Option<u32>, Option<u32>) {
        let (n, t) = parse_pair(self.get(key::TRACK_NUMBER));
        (n, t.or_else(|| self.get(key::TRACK_TOTAL).and_then(parse_u32)))
    }

    /// `(number, total)` for the disc.
    pub fn disc(&self) -> (Option<u32>, Option<u32>) {
        let (n, t) = parse_pair(self.get(key::DISC_NUMBER));
        (n, t.or_else(|| self.get(key::DISC_TOTAL).and_then(parse_u32)))
    }

    /// The track number exactly as printed, e.g. "A1" on vinyl rips.
    pub fn track_number_text(&self) -> Option<&'a str> {
        self.get(key::TRACK_NUMBER).map(|s| s.split('/').next().unwrap_or(s).trim())
    }

    pub fn is_compilation(&self) -> bool {
        matches!(self.get(key::COMPILATION), Some("1" | "true" | "True" | "TRUE" | "yes"))
    }
}

fn parse_u32(s: &str) -> Option<u32> {
    let digits: String = s.trim().chars().take_while(char::is_ascii_digit).collect();
    digits.parse().ok()
}

fn parse_pair(s: Option<&str>) -> (Option<u32>, Option<u32>) {
    let Some(s) = s else { return (None, None) };
    let mut it = s.splitn(2, '/');
    let first = it.next().unwrap_or("");
    // Vinyl numbering like "A1": take the trailing digits as the position within the side.
    let n = parse_u32(first).or_else(|| {
        let digits: String = first.chars().skip_while(|c| !c.is_ascii_digit()).collect();
        parse_u32(&digits)
    });
    (n, it.next().and_then(parse_u32))
}

/// Year from "1973", "1973-03-01", "1973-03".
pub fn year_of(date: &str) -> Option<i32> {
    let y: String = date.trim().chars().take(4).collect();
    if y.len() == 4 { y.parse().ok() } else { None }
}

/// Vinyl side letter from a track number like "B2".
pub fn vinyl_side(number: &str) -> Option<char> {
    let c = number.trim().chars().next()?;
    (c.is_ascii_alphabetic() && number.trim().len() > 1).then(|| c.to_ascii_uppercase())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tags(pairs: &[(&str, &str)]) -> RawTags {
        let mut m = RawTags::new();
        for (k, v) in pairs {
            m.entry((*k).to_string()).or_default().push((*v).to_string());
        }
        m
    }

    #[test]
    fn track_and_disc_numbers() {
        let t = tags(&[("TRACKNUMBER", "3/12"), ("DISCNUMBER", "2"), ("DISCTOTAL", "3")]);
        let v = TagView(&t);
        assert_eq!(v.track(), (Some(3), Some(12)));
        assert_eq!(v.disc(), (Some(2), Some(3)));
    }

    #[test]
    fn vinyl_numbers() {
        let t = tags(&[("TRACKNUMBER", "B2")]);
        let v = TagView(&t);
        assert_eq!(v.track(), (Some(2), None));
        assert_eq!(v.track_number_text(), Some("B2"));
        assert_eq!(vinyl_side("B2"), Some('B'));
        assert_eq!(vinyl_side("2"), None);
    }

    #[test]
    fn years() {
        assert_eq!(year_of("1973-03-01"), Some(1973));
        assert_eq!(year_of("1973"), Some(1973));
        assert_eq!(year_of("73"), None);
    }

    #[test]
    fn empty_values_are_ignored() {
        let t = tags(&[("ALBUM", " "), ("ALBUM", "Real")]);
        assert_eq!(TagView(&t).get("ALBUM"), Some("Real"));
    }
}
