//! Musical keys: the 24 major and minor keys, their Camelot and Open Key codes, tag
//! parsing, and detection from audio.
//!
//! Detection builds a pitch-class profile (chroma) of the whole track from spectral peaks,
//! with sub-harmonic summation (a partial at f also votes for f/2, f/3, f/4) and a tuning
//! estimate, then correlates it with the 24 rotations of a major and a minor key profile.

use std::fmt;
use std::sync::Arc;

use realfft::num_complex::Complex;
use realfft::{RealFftPlanner, RealToComplex};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Mode {
    Major,
    Minor,
}

/// A key: its tonic pitch class (0 = C … 11 = B) and mode.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Key {
    tonic: u8,
    mode: Mode,
}

const MAJOR_NAMES: [&str; 12] = ["C", "D♭", "D", "E♭", "E", "F", "F♯", "G", "A♭", "A", "B♭", "B"];
const MINOR_NAMES: [&str; 12] = ["C", "C♯", "D", "E♭", "E", "F", "F♯", "G", "G♯", "A", "B♭", "B"];

impl Key {
    pub fn new(tonic: u8, mode: Mode) -> Key {
        Key { tonic: tonic % 12, mode }
    }

    pub fn tonic(self) -> u8 {
        self.tonic
    }

    pub fn mode(self) -> Mode {
        self.mode
    }

    /// Storage code: 0–11 are C…B major, 12–23 are C…B minor.
    pub fn code(self) -> u8 {
        self.tonic + if self.mode == Mode::Minor { 12 } else { 0 }
    }

    pub fn from_code(code: i64) -> Option<Key> {
        match code {
            0..=11 => Some(Key::new(code as u8, Mode::Major)),
            12..=23 => Some(Key::new(code as u8 - 12, Mode::Minor)),
            _ => None,
        }
    }

    /// Position on the Camelot wheel, 1–12. Neighbouring numbers are a fifth apart.
    pub fn camelot_number(self) -> u8 {
        let major_tonic = match self.mode {
            Mode::Major => self.tonic,
            Mode::Minor => (self.tonic + 3) % 12,
        };
        ((7 * u32::from(major_tonic) + 7) % 12) as u8 + 1
    }

    /// Camelot code: "8A" is A minor, "8B" C major.
    pub fn camelot(self) -> String {
        format!("{}{}", self.camelot_number(), if self.mode == Mode::Minor { 'A' } else { 'B' })
    }

    pub fn from_camelot(number: u8, minor: bool) -> Option<Key> {
        if !(1..=12).contains(&number) {
            return None;
        }
        let major_tonic = (7 * (i32::from(number) - 8)).rem_euclid(12) as u8;
        Some(if minor { Key::new(major_tonic + 9, Mode::Minor) } else { Key::new(major_tonic, Mode::Major) })
    }

    /// Open Key code (Traktor): "1d" is C major, "1m" A minor.
    pub fn open_key(self) -> String {
        format!("{}{}", (self.camelot_number() + 4) % 12 + 1, if self.mode == Mode::Minor { 'm' } else { 'd' })
    }

    fn from_open_key(number: u8, minor: bool) -> Option<Key> {
        if !(1..=12).contains(&number) {
            return None;
        }
        let camelot = match (i32::from(number) - 5).rem_euclid(12) {
            0 => 12,
            n => n as u8,
        };
        Key::from_camelot(camelot, minor)
    }

    /// "A minor", "F♯ major".
    pub fn name(self) -> String {
        match self.mode {
            Mode::Major => format!("{} major", MAJOR_NAMES[self.tonic as usize]),
            Mode::Minor => format!("{} minor", MINOR_NAMES[self.tonic as usize]),
        }
    }

    /// "Am", "F♯".
    pub fn short_name(self) -> String {
        match self.mode {
            Mode::Major => MAJOR_NAMES[self.tonic as usize].to_string(),
            Mode::Minor => format!("{}m", MINOR_NAMES[self.tonic as usize]),
        }
    }

    /// The keys that mix without a clash (harmonic mixing): the key itself, its relative
    /// major or minor, and one step either way round the Camelot wheel.
    pub fn compatible(self) -> [Key; 4] {
        let n = self.camelot_number();
        let minor = self.mode == Mode::Minor;
        let step = |d: i32| (i32::from(n) - 1 + d).rem_euclid(12) as u8 + 1;
        [
            self,
            Key::from_camelot(n, !minor).unwrap_or(self),
            Key::from_camelot(step(1), minor).unwrap_or(self),
            Key::from_camelot(step(-1), minor).unwrap_or(self),
        ]
    }

    /// Parses a key tag value: Camelot ("8A", "08a"), Open Key ("1m", "1d") or a name
    /// ("Am", "A minor", "F#m", "Bbmaj", "E♭ min", "Dbm" as in ID3 TKEY). A value with
    /// several notations ("8A - Am", "Am/8A") gives the first that parses. "o" (ID3's
    /// "off key") and anything else unknown gives `None`.
    pub fn parse(s: &str) -> Option<Key> {
        s.split(['/', ',', ';', '|', '(', ')'])
            .flat_map(|part| part.split(" - "))
            .find_map(|part| parse_one(part.trim()))
    }
}

impl fmt::Display for Key {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.name())
    }
}

fn parse_one(s: &str) -> Option<Key> {
    let t: String = s.chars().filter(|c| !c.is_whitespace() && *c != '-' && *c != '_').collect();
    if t.is_empty() {
        return None;
    }
    let digits = t.chars().take_while(char::is_ascii_digit).count();
    if digits > 0 {
        let number: u8 = t[..digits].parse().ok()?;
        return match t[digits..].to_ascii_lowercase().as_str() {
            "a" => Key::from_camelot(number, true),
            "b" => Key::from_camelot(number, false),
            "m" => Key::from_open_key(number, true),
            "d" => Key::from_open_key(number, false),
            _ => None,
        };
    }
    let mut chars = t.chars();
    let base: i32 = match chars.next()?.to_ascii_uppercase() {
        'C' => 0,
        'D' => 2,
        'E' => 4,
        'F' => 5,
        'G' => 7,
        'A' => 9,
        'B' => 11,
        _ => return None,
    };
    let rest = chars.as_str().to_lowercase();
    // A mode word never starts with "b", so a "b" right after the letter is a flat.
    let (shift, rest) = [("♯", 1), ("#", 1), ("sharp", 1), ("♭", -1), ("flat", -1), ("b", -1)]
        .iter()
        .find_map(|(p, d)| rest.strip_prefix(p).map(|r| (*d, r)))
        .unwrap_or((0, rest.as_str()));
    let mode = match rest {
        "" | "maj" | "major" | "dur" => Mode::Major,
        "m" | "min" | "minor" | "moll" => Mode::Minor,
        _ => return None,
    };
    Some(Key::new((base + shift).rem_euclid(12) as u8, mode))
}

/// A detected key and how clearly the audio supports it.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct KeyEstimate {
    pub key: Key,
    /// Correlation of the track's pitch-class profile with the key's profile (-1…1).
    pub confidence: f64,
}

impl KeyEstimate {
    /// Below this the key is not shown: about one track in eight, mostly ones whose key
    /// other detectors put somewhere unrelated (docs/spikes/tempo-key.md).
    pub const MIN_CONFIDENCE: f64 = 0.6;

    /// The key, if the estimate is confident enough to show.
    pub fn trusted(&self) -> Option<Key> {
        (self.confidence >= Self::MIN_CONFIDENCE).then_some(self.key)
    }
}

// Key profiles from Temperley (2007), "Music and Probability", derived from the
// Kostka–Payne harmony textbook corpus: how often each scale degree occurs.
const MAJOR_PROFILE: [f64; 12] = [0.748, 0.060, 0.488, 0.082, 0.670, 0.460, 0.096, 0.715, 0.104, 0.366, 0.057, 0.400];
const MINOR_PROFILE: [f64; 12] = [0.712, 0.084, 0.474, 0.618, 0.049, 0.460, 0.105, 0.747, 0.404, 0.067, 0.133, 0.330];

/// Fine pitch bins per semitone (10 cents each), for the tuning estimate.
const FINE: usize = 10;
/// Partials outside this range are ignored: below it bins cannot separate semitones,
/// above it partials are mostly noise and cymbals.
const MIN_HZ: f32 = 60.0;
const MAX_HZ: f32 = 3_600.0;
/// Weight of the sub-harmonic hypotheses f/1 … f/4.
const HARMONIC_WEIGHTS: [f32; 4] = [1.0, 0.6, 0.36, 0.22];

/// Accumulates a whole-track chroma from frames of [`KeyDetector::FRAME`] samples.
pub struct KeyDetector {
    rate: f32,
    fft: Arc<dyn RealToComplex<f32>>,
    window: Vec<f32>,
    input: Vec<f32>,
    spectrum: Vec<Complex<f32>>,
    scratch: Vec<Complex<f32>>,
    mags: Vec<f32>,
    frame_chroma: [f32; 12 * FINE],
    chroma: [f64; 12 * FINE],
    frames: usize,
}

impl KeyDetector {
    /// About 0.7 s at the analysis rate: long enough to resolve semitones from ~60 Hz.
    pub const FRAME: usize = 8192;
    pub const HOP: usize = 4096;

    pub fn new(rate: f32) -> KeyDetector {
        let fft = RealFftPlanner::<f32>::new().plan_fft_forward(Self::FRAME);
        KeyDetector {
            rate,
            input: fft.make_input_vec(),
            spectrum: fft.make_output_vec(),
            scratch: fft.make_scratch_vec(),
            fft,
            window: crate::hann(Self::FRAME),
            mags: vec![0.0; Self::FRAME / 2 + 1],
            frame_chroma: [0.0; 12 * FINE],
            chroma: [0.0; 12 * FINE],
            frames: 0,
        }
    }

    pub fn process(&mut self, frame: &[f32]) {
        debug_assert_eq!(frame.len(), Self::FRAME);
        let energy = frame.iter().map(|s| s * s).sum::<f32>() / frame.len() as f32;
        if energy < 1e-8 {
            return; // silence (below -80 dBFS)
        }
        for ((i, s), w) in self.input.iter_mut().zip(frame).zip(&self.window) {
            *i = s * w;
        }
        if self.fft.process_with_scratch(&mut self.input, &mut self.spectrum, &mut self.scratch).is_err() {
            return;
        }
        for (m, c) in self.mags.iter_mut().zip(&self.spectrum) {
            *m = c.norm();
        }
        let bin_hz = self.rate / Self::FRAME as f32;
        let lo = ((MIN_HZ / bin_hz).floor() as usize).max(1);
        let hi = ((MAX_HZ / bin_hz).ceil() as usize).min(self.mags.len() - 2);
        let peak_max = self.mags[lo..=hi].iter().copied().fold(0.0f32, f32::max);
        if peak_max <= 0.0 {
            return;
        }
        // Partials more than 60 dB below the loudest are noise.
        let floor = peak_max * 1e-3;
        self.frame_chroma.fill(0.0);
        for k in lo..=hi {
            let (a, b, c) = (self.mags[k - 1], self.mags[k], self.mags[k + 1]);
            if b <= floor || b <= a || b < c {
                continue;
            }
            // Parabolic interpolation on log magnitude for the partial's true frequency.
            let (la, lb, lc) = (a.max(1e-12).ln(), b.ln(), c.max(1e-12).ln());
            let denom = la - 2.0 * lb + lc;
            let p = if denom.abs() > 1e-12 { 0.5 * (la - lc) / denom } else { 0.0 };
            let freq = (k as f32 + p.clamp(-0.5, 0.5)) * bin_hz;
            let amp = (lb - 0.25 * (la - lc) * p).exp();
            for (h, w) in HARMONIC_WEIGHTS.iter().enumerate() {
                let f0 = freq / (h + 1) as f32;
                if f0 < 27.5 {
                    break;
                }
                // Fine pitch bin relative to A440 tuning: MIDI note × 10, folded to one octave.
                let pos = (12.0 * (f0 / 440.0).log2() + 69.0) * FINE as f32;
                let pos = pos.rem_euclid((12 * FINE) as f32);
                let i = pos.floor() as usize % (12 * FINE);
                let frac = pos - pos.floor();
                self.frame_chroma[i] += amp * w * (1.0 - frac);
                self.frame_chroma[(i + 1) % (12 * FINE)] += amp * w * frac;
            }
        }
        let max = self.frame_chroma.iter().copied().fold(0.0f32, f32::max);
        if max <= 0.0 {
            return;
        }
        // Every frame counts the same, loud or quiet.
        for (acc, v) in self.chroma.iter_mut().zip(&self.frame_chroma) {
            *acc += f64::from(v / max);
        }
        self.frames += 1;
    }

    /// The track's 12-bin pitch-class profile (C first), corrected for tuning, or `None`
    /// when too little tonal audio was heard.
    pub fn chroma(&self) -> Option<[f64; 12]> {
        if self.frames < 8 {
            return None;
        }
        // Tuning: circular mean of where energy sits inside each semitone.
        let (mut x, mut y) = (0.0f64, 0.0f64);
        for (i, v) in self.chroma.iter().enumerate() {
            let angle = std::f64::consts::TAU * (i % FINE) as f64 / FINE as f64;
            x += v * angle.cos();
            y += v * angle.sin();
        }
        let offset = (y.atan2(x) / std::f64::consts::TAU * FINE as f64).round() as i64;
        let mut out = [0.0f64; 12];
        let half = (FINE / 2) as i64;
        for (pc, o) in out.iter_mut().enumerate() {
            let centre = (pc * FINE) as i64 + offset;
            for d in -half..=half {
                let w = 1.0 - d.abs() as f64 / (half + 1) as f64;
                *o += w * self.chroma[(centre + d).rem_euclid((12 * FINE) as i64) as usize];
            }
        }
        Some(out)
    }

    pub fn finish(&self) -> Option<KeyEstimate> {
        let chroma = self.chroma()?;
        if chroma.iter().sum::<f64>() <= 0.0 {
            return None;
        }
        best_key(&chroma)
    }
}

/// The key whose profile correlates best with `chroma`.
pub fn best_key(chroma: &[f64; 12]) -> Option<KeyEstimate> {
    let mut best: Option<KeyEstimate> = None;
    for tonic in 0..12u8 {
        for (mode, profile) in [(Mode::Major, &MAJOR_PROFILE), (Mode::Minor, &MINOR_PROFILE)] {
            let rotated: [f64; 12] = std::array::from_fn(|pc| profile[(pc + 12 - tonic as usize) % 12]);
            let r = pearson(chroma, &rotated);
            if best.is_none_or(|b| r > b.confidence) {
                best = Some(KeyEstimate { key: Key::new(tonic, mode), confidence: r });
            }
        }
    }
    best.filter(|b| b.confidence.is_finite())
}

fn pearson(a: &[f64; 12], b: &[f64; 12]) -> f64 {
    let ma = a.iter().sum::<f64>() / 12.0;
    let mb = b.iter().sum::<f64>() / 12.0;
    let (mut num, mut da, mut db) = (0.0, 0.0, 0.0);
    for (x, y) in a.iter().zip(b) {
        num += (x - ma) * (y - mb);
        da += (x - ma) * (x - ma);
        db += (y - mb) * (y - mb);
    }
    if da <= 0.0 || db <= 0.0 { 0.0 } else { num / (da * db).sqrt() }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn camelot_wheel() {
        let cases = [
            (Key::new(0, Mode::Major), "8B", "1d", "C major"),
            (Key::new(9, Mode::Minor), "8A", "1m", "A minor"),
            (Key::new(7, Mode::Major), "9B", "2d", "G major"),
            (Key::new(11, Mode::Major), "1B", "6d", "B major"),
            (Key::new(8, Mode::Minor), "1A", "6m", "G♯ minor"),
            (Key::new(6, Mode::Major), "2B", "7d", "F♯ major"),
            (Key::new(1, Mode::Minor), "12A", "5m", "C♯ minor"),
            (Key::new(4, Mode::Major), "12B", "5d", "E major"),
            (Key::new(5, Mode::Minor), "4A", "9m", "F minor"),
        ];
        for (key, camelot, open, name) in cases {
            assert_eq!(key.camelot(), camelot, "{name}");
            assert_eq!(key.open_key(), open, "{name}");
            assert_eq!(key.name(), name);
            assert_eq!(Key::parse(camelot), Some(key), "{camelot}");
            assert_eq!(Key::parse(open), Some(key), "{open}");
            assert_eq!(Key::parse(&key.name()), Some(key), "{name}");
            assert_eq!(Key::parse(&key.short_name()), Some(key), "{}", key.short_name());
        }
        for code in 0..24 {
            let key = Key::from_code(code).unwrap();
            assert_eq!(i64::from(key.code()), code);
            let n = key.camelot_number();
            assert_eq!(Key::from_camelot(n, key.mode() == Mode::Minor), Some(key));
        }
        assert_eq!(Key::from_code(24), None);
    }

    #[test]
    fn parses_tag_spellings() {
        let am = Some(Key::new(9, Mode::Minor));
        for s in ["Am", "A minor", "a min", "A-moll", "08A", "8a", " 8A ", "1m", "8A - Am", "Am/8A"] {
            assert_eq!(Key::parse(s), am, "{s}");
        }
        let bbm = Some(Key::new(10, Mode::Minor));
        for s in ["Bbm", "B♭m", "A#m", "A♯ minor", "Bb min", "bbm", "3A"] {
            assert_eq!(Key::parse(s), bbm, "{s}");
        }
        assert_eq!(Key::parse("Bm"), Some(Key::new(11, Mode::Minor)));
        assert_eq!(Key::parse("B"), Some(Key::new(11, Mode::Major)));
        assert_eq!(Key::parse("Ab"), Some(Key::new(8, Mode::Major)));
        assert_eq!(Key::parse("Dbm"), Some(Key::new(1, Mode::Minor)));
        assert_eq!(Key::parse("F sharp major"), Some(Key::new(6, Mode::Major)));
        assert_eq!(Key::parse("C flat"), Some(Key::new(11, Mode::Major)));
        for s in ["o", "", "13A", "0B", "H", "Am7", "unknown", "8C"] {
            assert_eq!(Key::parse(s), None, "{s}");
        }
    }

    #[test]
    fn compatible_keys_are_wheel_neighbours() {
        let codes: Vec<String> = Key::parse("8A").unwrap().compatible().iter().map(|k| k.camelot()).collect();
        assert_eq!(codes, ["8A", "8B", "9A", "7A"]);
        let codes: Vec<String> = Key::parse("12B").unwrap().compatible().iter().map(|k| k.camelot()).collect();
        assert_eq!(codes, ["12B", "12A", "1B", "11B"]);
    }

    #[test]
    fn weak_estimates_are_not_shown() {
        let key = Key::new(9, Mode::Minor);
        let shown = |confidence| KeyEstimate { key, confidence }.trusted();
        assert_eq!((shown(0.59), shown(0.6)), (None, Some(key)));
    }

    #[test]
    fn profiles_pick_their_own_key() {
        for tonic in 0..12u8 {
            let major: [f64; 12] = std::array::from_fn(|pc| MAJOR_PROFILE[(pc + 12 - tonic as usize) % 12]);
            assert_eq!(best_key(&major).unwrap().key, Key::new(tonic, Mode::Major));
            let minor: [f64; 12] = std::array::from_fn(|pc| MINOR_PROFILE[(pc + 12 - tonic as usize) % 12]);
            assert_eq!(best_key(&minor).unwrap().key, Key::new(tonic, Mode::Minor));
        }
    }
}
