//! Audio analysis for Auxiox: tempo (BPM) and musical key, with Camelot notation for
//! harmonic mixing.
//!
//! [`TempoKeyAnalyzer`] takes decoded audio in chunks, as the scanner's analysis pass
//! decodes it (SCAN-007), so a track is decoded once for loudness, fingerprint, tempo and
//! key. Audio is downmixed and decimated to about 11 kHz, then framed for an onset
//! detector (tempo) and a chroma accumulator (key). Memory stays small: the onset
//! envelope is ~90 values per second of audio and the chroma is a fixed-size sum.

pub mod decimate;
pub mod key;
pub mod tempo;

pub use key::{Key, KeyEstimate, Mode};
pub use tempo::Tempo;

use decimate::Decimator;
use key::KeyDetector;
use tempo::OnsetDetector;

/// What [`TempoKeyAnalyzer::finish`] found. Either part is `None` when the audio does not
/// support an answer (silence, too short, no tonal content).
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct TempoKey {
    pub tempo: Option<Tempo>,
    pub key: Option<KeyEstimate>,
}

/// Streaming tempo and key analysis of one track.
pub struct TempoKeyAnalyzer {
    decimator: Decimator,
    mono: Vec<f32>,
    onset_frames: Framer,
    onset: OnsetDetector,
    key_frames: Framer,
    key: KeyDetector,
    /// Sum of squares and count of the analysed samples, for the silence check.
    energy: f64,
    samples: u64,
}

/// Mean square below this (−60 dBFS RMS over the whole track) is silence: the onset and
/// chroma of dither or a stray click are noise, however periodic they look once
/// normalised. Quiet classical recordings sit around −30 to −40 dBFS.
const SILENT_MEAN_SQUARE: f64 = 1e-6;

impl TempoKeyAnalyzer {
    pub fn new(rate: u32, channels: usize) -> TempoKeyAnalyzer {
        let decimator = Decimator::new(rate, channels);
        let r = decimator.rate();
        TempoKeyAnalyzer {
            decimator,
            mono: Vec::new(),
            onset_frames: Framer::new(OnsetDetector::FRAME, OnsetDetector::HOP),
            onset: OnsetDetector::new(r),
            key_frames: Framer::new(KeyDetector::FRAME, KeyDetector::HOP),
            key: KeyDetector::new(r),
            energy: 0.0,
            samples: 0,
        }
    }

    /// Adds interleaved samples (any length; frames may span calls).
    pub fn push(&mut self, interleaved: &[f32]) {
        self.mono.clear();
        self.decimator.push(interleaved, &mut self.mono);
        self.energy += self.mono.iter().map(|v| f64::from(*v).powi(2)).sum::<f64>();
        self.samples += self.mono.len() as u64;
        let onset = &mut self.onset;
        self.onset_frames.push(&self.mono, |f| onset.process(f));
        let key = &mut self.key;
        self.key_frames.push(&self.mono, |f| key.process(f));
    }

    pub fn finish(self) -> TempoKey {
        if self.energy < SILENT_MEAN_SQUARE * self.samples as f64 {
            return TempoKey::default();
        }
        TempoKey { tempo: self.onset.finish(), key: self.key.finish() }
    }

    /// The whole-track pitch-class profile (C first), for evaluation tools.
    #[doc(hidden)]
    pub fn chroma(&self) -> Option<[f64; 12]> {
        self.key.chroma()
    }

    /// The onset-strength envelope and its rate, for evaluation tools
    /// ([`tempo::estimate`] gives the tempo from it).
    #[doc(hidden)]
    pub fn onsets(&self) -> (&[f32], f32) {
        (self.onset.novelty(), self.onset.fps())
    }
}

/// Cuts a stream into overlapping frames.
struct Framer {
    size: usize,
    hop: usize,
    buf: Vec<f32>,
    start: usize,
}

impl Framer {
    fn new(size: usize, hop: usize) -> Framer {
        Framer { size, hop, buf: Vec::new(), start: 0 }
    }

    fn push(&mut self, samples: &[f32], mut frame: impl FnMut(&[f32])) {
        self.buf.extend_from_slice(samples);
        while self.buf.len() - self.start >= self.size {
            frame(&self.buf[self.start..self.start + self.size]);
            self.start += self.hop;
        }
        if self.start >= 4 * self.size {
            self.buf.drain(..self.start);
            self.start = 0;
        }
    }
}

/// Periodic Hann window.
pub(crate) fn hann(n: usize) -> Vec<f32> {
    (0..n).map(|i| (0.5 - 0.5 * (std::f64::consts::TAU * i as f64 / n as f64).cos()) as f32).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    const RATE: u32 = 44_100;

    /// A tone with six harmonics, as a plucked or bowed instrument has.
    fn note(out: &mut [f32], start: usize, len: usize, midi: f32, gain: f32, cents: f32) {
        let f0 = 440.0 * 2f32.powf((midi - 69.0 + cents / 100.0) / 12.0);
        for i in 0..len {
            let Some(o) = out.get_mut(start + i) else { break };
            let t = i as f32 / RATE as f32;
            let env = (1.0 - (-t * 60.0).exp()) * (-t * 1.2).exp();
            let mut s = 0.0;
            for h in 1..=6 {
                s += (std::f32::consts::TAU * f0 * h as f32 * t).sin() / h as f32;
            }
            *o += gain * env * s;
        }
    }

    /// A cadence in `key`: I–vi–IV–V–I (major) or i–iv–V–i–VI–iv–V–i (minor), each chord
    /// voiced over its root in the bass, two seconds a chord, played twice.
    fn cadence(key: Key, cents: f32) -> Vec<f32> {
        let tonic = 48.0 + f32::from(key.tonic());
        // Chord roots in semitones above the tonic, and whether the triad is minor.
        let chords: &[(f32, bool)] = match key.mode() {
            Mode::Major => &[(0.0, false), (9.0, true), (5.0, false), (7.0, false), (0.0, false)],
            Mode::Minor => &[
                (0.0, true),
                (5.0, true),
                (7.0, false),
                (0.0, true),
                (8.0, false),
                (5.0, true),
                (7.0, false),
                (0.0, true),
            ],
        };
        let chord_len = 2 * RATE as usize;
        let mut out = vec![0.0f32; chord_len * chords.len() * 2];
        for (i, (root, minor)) in chords.iter().cycle().take(chords.len() * 2).enumerate() {
            let start = i * chord_len;
            let r = tonic + root;
            note(&mut out, start, chord_len, r - 12.0, 0.25, cents);
            for interval in [0.0, if *minor { 3.0 } else { 4.0 }, 7.0] {
                note(&mut out, start, chord_len, r + 12.0 + interval, 0.12, cents);
            }
        }
        out
    }

    fn detect_key(samples: &[f32]) -> KeyEstimate {
        let mut a = TempoKeyAnalyzer::new(RATE, 1);
        for chunk in samples.chunks(3000) {
            a.push(chunk);
        }
        a.finish().key.expect("a key")
    }

    #[test]
    fn finds_all_24_keys() {
        for code in 0..24 {
            let key = Key::from_code(code).unwrap();
            let found = detect_key(&cadence(key, 0.0));
            assert_eq!(found.key, key, "{key} read as {} ({:.2})", found.key, found.confidence);
            assert!(found.trusted().is_some(), "{key}: confidence {:.2}", found.confidence);
        }
    }

    #[test]
    fn tolerates_detuned_recordings() {
        // A recording a third of a semitone sharp is still in its key, not the next one up.
        for name in ["8A", "5B", "11A"] {
            let key = Key::parse(name).unwrap();
            for cents in [-35.0, 30.0] {
                assert_eq!(detect_key(&cadence(key, cents)).key, key, "{key} at {cents} cents");
            }
        }
    }

    #[test]
    fn stereo_and_high_rates_match_mono() {
        let key = Key::parse("4A").unwrap();
        let mono = cadence(key, 0.0);
        // The same audio at 96 kHz stereo: resampled by sample-and-hold is good enough here.
        let hi: Vec<f32> = (0..mono.len() * 96_000 / RATE as usize)
            .flat_map(|i| {
                let s = mono[i * RATE as usize / 96_000];
                [s, s]
            })
            .collect();
        let mut a = TempoKeyAnalyzer::new(96_000, 2);
        a.push(&hi);
        assert_eq!(a.finish().key.map(|k| k.key), Some(key));
    }
}
