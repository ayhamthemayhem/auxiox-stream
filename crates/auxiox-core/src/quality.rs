//! Quality badges shown on album cards and pages (§6.7):
//! "Lossless 16/44.1", "Hi-Res 24/96", "DSD64", "Lossy", "Mixed".

use serde::Serialize;

/// The technical facts of one file that decide its badge.
#[derive(Debug, Clone, Copy, Default)]
pub struct FileQuality {
    pub lossless: bool,
    pub dsd_rate: Option<u32>,
    pub sample_rate: Option<u32>,
    pub bit_depth: Option<u32>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Tier {
    Lossy,
    Lossless,
    HiRes,
    Dsd,
}

impl FileQuality {
    pub fn tier(&self) -> Tier {
        if self.dsd_rate.is_some() {
            Tier::Dsd
        } else if !self.lossless {
            Tier::Lossy
        } else if self.bit_depth.unwrap_or(16) > 16 || self.sample_rate.unwrap_or(44_100) > 48_000 {
            Tier::HiRes
        } else {
            Tier::Lossless
        }
    }
}

/// "44.1", "96", "352.8"
pub fn format_khz(rate: u32) -> String {
    if rate.is_multiple_of(1000) {
        format!("{}", rate / 1000)
    } else {
        let s = format!("{:.1}", rate as f64 / 1000.0);
        s.trim_end_matches('0').trim_end_matches('.').to_string()
    }
}

/// "DSD64" for 2.8224 MHz, "DSD128", …
pub fn dsd_label(rate: u32) -> String {
    format!("DSD{}", (rate as f64 / 44_100.0).round() as u32)
}

/// Badge for a single file.
pub fn file_label(q: &FileQuality) -> String {
    match q.tier() {
        Tier::Dsd => dsd_label(q.dsd_rate.unwrap_or(2_822_400)),
        Tier::Lossy => "Lossy".to_string(),
        tier => {
            let name = if tier == Tier::HiRes { "Hi-Res" } else { "Lossless" };
            match (q.bit_depth, q.sample_rate) {
                (Some(b), Some(r)) => format!("{name} {b}/{}", format_khz(r)),
                _ => name.to_string(),
            }
        }
    }
}

/// Badge for a group of files (an album or edition). `None` when there are no files.
/// Files of different tiers give "Mixed"; within one tier the highest format wins.
pub fn group_label(files: &[FileQuality]) -> Option<String> {
    let first = files.first()?;
    let tier = first.tier();
    if files.iter().any(|f| f.tier() != tier) {
        return Some("Mixed".to_string());
    }
    let best = files
        .iter()
        .max_by_key(|f| (f.dsd_rate.unwrap_or(0), f.bit_depth.unwrap_or(0), f.sample_rate.unwrap_or(0)))
        .copied()
        .unwrap_or(*first);
    Some(file_label(&best))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pcm(bits: u32, rate: u32) -> FileQuality {
        FileQuality { lossless: true, dsd_rate: None, sample_rate: Some(rate), bit_depth: Some(bits) }
    }

    #[test]
    fn labels() {
        assert_eq!(file_label(&pcm(16, 44_100)), "Lossless 16/44.1");
        assert_eq!(file_label(&pcm(24, 96_000)), "Hi-Res 24/96");
        assert_eq!(file_label(&pcm(24, 352_800)), "Hi-Res 24/352.8");
        assert_eq!(
            file_label(&FileQuality { dsd_rate: Some(5_644_800), lossless: true, ..Default::default() }),
            "DSD128"
        );
        assert_eq!(file_label(&FileQuality { lossless: false, ..Default::default() }), "Lossy");
    }

    #[test]
    fn group_labels() {
        assert_eq!(group_label(&[pcm(16, 44_100), pcm(16, 44_100)]).unwrap(), "Lossless 16/44.1");
        assert_eq!(group_label(&[pcm(24, 96_000), pcm(24, 192_000)]).unwrap(), "Hi-Res 24/192");
        assert_eq!(
            group_label(&[pcm(16, 44_100), FileQuality { lossless: false, ..Default::default() }]).unwrap(),
            "Mixed"
        );
        assert!(group_label(&[]).is_none());
    }
}
