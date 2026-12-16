//! Tempo (BPM) detection.
//!
//! 1. Onset strength: the log-compressed magnitude spectrum in 32 mel bands, summed
//!    positive change from frame to frame (spectral flux), minus its local mean.
//! 2. Beat period: autocorrelation of the onset strength over the whole track, times a
//!    Fourier tempogram, weighted by a log-normal prior centred on 120 BPM and one octave
//!    wide; a reading outside 70–180 BPM is then doubled or halved into it, which settles
//!    half and double tempo the way most listeners count (docs/spikes/tempo-key.md).
//! 3. Precise tempo: beats are tracked by dynamic programming (Ellis 2007, "Beat Tracking
//!    by Dynamic Programming") and the BPM is the slope of beat time against beat number,
//!    fitted over the steady stretches, so a steady 128 BPM track reads 128.0, not 127.6.

use std::sync::Arc;

use realfft::num_complex::Complex;
use realfft::{RealFftPlanner, RealToComplex};

/// The tempo stage's settings; [`Params::default`] is what the server uses. Exposed so an
/// evaluation tool can try others on saved onset envelopes.
#[doc(hidden)]
#[derive(Debug, Clone, Copy)]
pub struct Params {
    /// The search range. Slower or faster music is reported at double or half speed.
    pub min_bpm: f64,
    pub max_bpm: f64,
    /// Centre and width (in octaves) of the tempo prior.
    pub prior_bpm: f64,
    pub prior_octaves: f64,
    /// Exponent of the Fourier tempogram in the beat salience (see [`estimate`]).
    pub tempogram_weight: f64,
    /// Readings outside `fold_lo..fold_hi` are doubled or halved into it.
    pub fold_lo: f64,
    pub fold_hi: f64,
}

impl Default for Params {
    fn default() -> Params {
        Params {
            min_bpm: 50.0,
            max_bpm: 220.0,
            prior_bpm: 120.0,
            prior_octaves: 1.0,
            tempogram_weight: 0.4,
            fold_lo: 70.0,
            fold_hi: 180.0,
        }
    }
}
/// How strongly the beat tracker holds the period (librosa's default).
const TIGHTNESS: f32 = 100.0;

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Tempo {
    pub bpm: f64,
    /// 0…1: how periodic the onsets are and how much of the track keeps a steady beat.
    pub confidence: f64,
}

impl Tempo {
    /// Below this the reading is not shown: on real music, about one in five tracks
    /// (mostly ones without a steady beat), and most of the readings that disagree with
    /// other detectors at no simple ratio (docs/spikes/tempo-key.md).
    pub const MIN_CONFIDENCE: f64 = 0.2;

    /// The BPM, if the reading is confident enough to show.
    pub fn trusted(&self) -> Option<f64> {
        (self.confidence >= Self::MIN_CONFIDENCE).then_some(self.bpm)
    }
}

/// Parses a BPM tag value ("128", "128.00", "127,5", "128 BPM"). Values outside 30–300
/// (taggers write 0 for unknown) give `None`.
pub fn parse_bpm(s: &str) -> Option<f64> {
    let t = s.trim().trim_end_matches(|c: char| c.is_ascii_alphabetic() || c.is_whitespace());
    let v: f64 = t.replace(',', ".").parse().ok()?;
    (v.is_finite() && (30.0..=300.0).contains(&v)).then_some(v)
}

/// Builds the onset-strength envelope from frames of [`OnsetDetector::FRAME`] samples.
pub struct OnsetDetector {
    fps: f32,
    fft: Arc<dyn RealToComplex<f32>>,
    window: Vec<f32>,
    input: Vec<f32>,
    spectrum: Vec<Complex<f32>>,
    scratch: Vec<Complex<f32>>,
    band_of_bin: Vec<usize>,
    band_bins: Vec<f32>,
    bands: Vec<f32>,
    prev: Option<Vec<f32>>,
    novelty: Vec<f32>,
}

const BANDS: usize = 32;
const NO_BAND: usize = usize::MAX;

impl OnsetDetector {
    /// About 90 ms at the analysis rate.
    pub const FRAME: usize = 1024;
    /// About 11 ms: ~90 onset values per second.
    pub const HOP: usize = 128;

    pub fn new(rate: f32) -> OnsetDetector {
        let fft = RealFftPlanner::<f32>::new().plan_fft_forward(Self::FRAME);
        let mel = |f: f32| 2595.0 * (1.0 + f / 700.0).log10();
        let (lo, hi) = (mel(30.0), mel(rate / 2.0));
        let bins = Self::FRAME / 2 + 1;
        let band_of_bin: Vec<usize> = (0..bins)
            .map(|k| {
                let f = k as f32 * rate / Self::FRAME as f32;
                if f < 30.0 { NO_BAND } else { (((mel(f) - lo) / (hi - lo) * BANDS as f32) as usize).min(BANDS - 1) }
            })
            .collect();
        let mut band_bins = vec![0.0f32; BANDS];
        for &b in band_of_bin.iter().filter(|&&b| b != NO_BAND) {
            band_bins[b] += 1.0;
        }
        OnsetDetector {
            fps: rate / Self::HOP as f32,
            input: fft.make_input_vec(),
            spectrum: fft.make_output_vec(),
            scratch: fft.make_scratch_vec(),
            fft,
            window: crate::hann(Self::FRAME),
            band_of_bin,
            band_bins,
            bands: vec![0.0; BANDS],
            prev: None,
            novelty: Vec::new(),
        }
    }

    /// Onset values per second.
    pub fn fps(&self) -> f32 {
        self.fps
    }

    /// The onset strength so far, one value per hop.
    pub fn novelty(&self) -> &[f32] {
        &self.novelty
    }

    pub fn process(&mut self, frame: &[f32]) {
        debug_assert_eq!(frame.len(), Self::FRAME);
        for ((i, s), w) in self.input.iter_mut().zip(frame).zip(&self.window) {
            *i = s * w;
        }
        if self.fft.process_with_scratch(&mut self.input, &mut self.spectrum, &mut self.scratch).is_err() {
            return;
        }
        // Log compression: ln(1 + γ|X|), with |X| scaled so a full-scale sine is ~0.5.
        let gamma = 1000.0 / (Self::FRAME as f32 / 2.0);
        self.bands.fill(0.0);
        for (c, &b) in self.spectrum.iter().zip(&self.band_of_bin) {
            if b != NO_BAND {
                self.bands[b] += (1.0 + gamma * c.norm()).ln();
            }
        }
        for (v, n) in self.bands.iter_mut().zip(&self.band_bins) {
            if *n > 0.0 {
                *v /= n;
            }
        }
        let flux = match &self.prev {
            Some(prev) => self.bands.iter().zip(prev).map(|(c, p)| (c - p).max(0.0)).sum(),
            None => 0.0,
        };
        self.novelty.push(flux);
        match &mut self.prev {
            Some(prev) => prev.copy_from_slice(&self.bands),
            None => self.prev = Some(self.bands.clone()),
        }
    }

    pub fn finish(&self) -> Option<Tempo> {
        estimate(&self.novelty, self.fps)
    }
}

/// Tempo from an onset-strength envelope sampled at `fps`.
pub fn estimate(raw: &[f32], fps: f32) -> Option<Tempo> {
    estimate_with(raw, fps, &Params::default())
}

#[doc(hidden)]
pub fn estimate_with(raw: &[f32], fps: f32, p: &Params) -> Option<Tempo> {
    let n = raw.len();
    let fps64 = f64::from(fps);
    if (n as f32) < 10.0 * fps {
        return None;
    }
    // Onset strength above its local mean (±150 ms), lightly smoothed.
    let half = (0.15 * fps).round() as usize;
    let mut prefix = vec![0.0f64; n + 1];
    for (i, v) in raw.iter().enumerate() {
        prefix[i + 1] = prefix[i] + f64::from(*v);
    }
    let rectified: Vec<f32> = (0..n)
        .map(|t| {
            let (a, b) = (t.saturating_sub(half), (t + half + 1).min(n));
            (raw[t] - ((prefix[b] - prefix[a]) / (b - a) as f64) as f32).max(0.0)
        })
        .collect();
    let onset: Vec<f32> = (0..n)
        .map(|t| {
            let at = |d: isize| rectified[(t as isize + d).clamp(0, n as isize - 1) as usize];
            (at(-2) + 4.0 * at(-1) + 6.0 * at(0) + 4.0 * at(1) + at(2)) / 16.0
        })
        .collect();
    let mean = onset.iter().map(|v| f64::from(*v)).sum::<f64>() / n as f64;
    let var = onset.iter().map(|v| (f64::from(*v) - mean).powi(2)).sum::<f64>() / (n - 1) as f64;
    if var <= 1e-12 {
        return None;
    }
    let std = var.sqrt();

    // Autocorrelation of the standardised onset strength.
    let z: Vec<f32> = onset.iter().map(|v| ((f64::from(*v) - mean) / std) as f32).collect();
    let max_lag = (fps64 * 60.0 / p.min_bpm).ceil() as usize + 2;
    if max_lag * 2 >= n {
        return None;
    }
    let acf: Vec<f64> =
        (0..=max_lag).map(|lag| f64::from(crate::decimate::dot(&z[..n - lag], &z[lag..])) / (n - lag) as f64).collect();
    let acf_at = |lag: f64| {
        let i = lag.floor() as usize;
        let f = lag - lag.floor();
        if i + 1 >= acf.len() { 0.0 } else { acf[i] * (1.0 - f) + acf[i + 1] * f }
    };

    // Most salient period under the prior, on a 0.1 BPM grid, refined by a parabola. The
    // autocorrelation also peaks at multiples of the beat period (a kick every other beat
    // lines up with itself better than with the snare between); the Fourier tempogram
    // leans the other way, towards the fastest regular pulse (hi-hats). Weighting the
    // tempogram by 0.4 fixes the first without making hip-hop at 85–95 double time.
    let tempogram = Tempogram::new(&z, fps)?;
    let salience = |bpm: f64| {
        let prior = (-0.5 * ((bpm / p.prior_bpm).log2() / p.prior_octaves).powi(2)).exp();
        acf_at(fps64 * 60.0 / bpm).max(0.0) * tempogram.at(bpm).powf(p.tempogram_weight) * prior
    };
    let steps = ((p.max_bpm - p.min_bpm) / 0.1).round() as usize;
    let grid: Vec<f64> = (0..=steps).map(|i| salience(p.min_bpm + i as f64 * 0.1)).collect();
    let (best, &peak) = grid.iter().enumerate().max_by(|a, b| a.1.total_cmp(b.1))?;
    if peak <= 0.0 {
        return None;
    }
    let mut coarse = p.min_bpm + best as f64 * 0.1;
    if best > 0 && best < steps {
        let (a, b, c) = (grid[best - 1], grid[best], grid[best + 1]);
        let d = a - 2.0 * b + c;
        if d.abs() > 1e-12 {
            coarse += 0.1 * (0.5 * (a - c) / d).clamp(-0.5, 0.5);
        }
    }
    let period = fps64 * 60.0 / coarse;
    let periodicity = acf_at(period);

    let normalised: Vec<f32> = onset.iter().map(|v| (f64::from(*v) / std) as f32).collect();
    let beats = track_beats(&normalised, period as f32);
    let (fitted, steady) = fit_period(&beats, &onset, period).unwrap_or((period, 0.0));
    // The fit refines the period; a large disagreement means it latched onto something else.
    let mut bpm = if (fitted / period - 1.0).abs() < 0.06 { fps64 * 60.0 / fitted } else { coarse };
    // Fold into the range most listeners count in: the onset strength alone often cannot
    // tell 55 from 110 or 200 from 100, and the middle reading is the useful one for mixing.
    // Beats are tracked at the strongest pulse, before folding, so the confidence is too.
    while bpm < p.fold_lo && bpm * 2.0 < p.fold_hi {
        bpm *= 2.0;
    }
    while bpm >= p.fold_hi && bpm / 2.0 >= p.fold_lo {
        bpm /= 2.0;
    }
    let confidence = ((periodicity / 0.3).clamp(0.0, 1.0) * (0.25 + 0.75 * steady)).clamp(0.0, 1.0);
    Some(Tempo { bpm, confidence })
}

/// Short-time Fourier magnitudes of the onset strength (12 s windows), summed over the
/// track: how strongly each tempo pulses, robust to slow drift.
struct Tempogram {
    mags: Vec<f64>,
    bin_bpm: f64,
}

impl Tempogram {
    fn new(z: &[f32], fps: f32) -> Option<Tempogram> {
        let w = ((12.0 * fps) as usize).min(z.len());
        let size = (2 * w).next_power_of_two();
        let fft = RealFftPlanner::<f32>::new().plan_fft_forward(size);
        let window = crate::hann(w);
        let (mut input, mut out, mut scratch) = (fft.make_input_vec(), fft.make_output_vec(), fft.make_scratch_vec());
        let mut mags = vec![0.0f64; size / 2 + 1];
        let mut start = 0;
        while start + w <= z.len() {
            input.fill(0.0);
            for ((i, s), h) in input.iter_mut().zip(&z[start..start + w]).zip(&window) {
                *i = s * h;
            }
            fft.process_with_scratch(&mut input, &mut out, &mut scratch).ok()?;
            for (m, c) in mags.iter_mut().zip(&out) {
                *m += f64::from(c.norm());
            }
            start += (w / 4).max(1);
        }
        Some(Tempogram { mags, bin_bpm: 60.0 * f64::from(fps) / size as f64 })
    }

    fn at(&self, bpm: f64) -> f64 {
        let k = bpm / self.bin_bpm;
        let i = k.floor() as usize;
        let f = k - k.floor();
        if i + 1 >= self.mags.len() { 0.0 } else { self.mags[i] * (1.0 - f) + self.mags[i + 1] * f }
    }
}

/// Beat frames by dynamic programming: each beat's score is its onset strength plus the
/// best earlier beat's score, minus a penalty for straying from `period`.
fn track_beats(onset: &[f32], period: f32) -> Vec<usize> {
    let n = onset.len();
    // Local score: onset strength smoothed with a Gaussian of width period / 32.
    let radius = period.round() as isize;
    let kernel: Vec<f32> = (-radius..=radius).map(|i| (-0.5 * (i as f32 * 32.0 / period).powi(2)).exp()).collect();
    let local: Vec<f32> = (0..n as isize)
        .map(|t| {
            kernel
                .iter()
                .enumerate()
                .filter_map(|(k, w)| {
                    let i = t + k as isize - radius;
                    (0..n as isize).contains(&i).then(|| w * onset[i as usize])
                })
                .sum()
        })
        .collect();
    let lo = (period / 2.0).round().max(1.0) as usize;
    let hi = (2.0 * period).round() as usize;
    let penalty: Vec<f32> = (lo..=hi).map(|d| -TIGHTNESS * (d as f32 / period).ln().powi(2)).collect();
    let threshold = 0.01 * local.iter().copied().fold(0.0f32, f32::max);
    let mut score = vec![0.0f32; n];
    let mut back = vec![usize::MAX; n];
    let mut started = false;
    for t in 0..n {
        let mut best = 0.0f32;
        let mut from = usize::MAX;
        if t >= lo {
            for s in t.saturating_sub(hi)..=t - lo {
                let v = score[s] + penalty[t - s - lo];
                if from == usize::MAX || v > best {
                    best = v;
                    from = s;
                }
            }
        }
        score[t] = local[t] + if from == usize::MAX { 0.0 } else { best };
        // The first beat starts where the music does.
        if !started && local[t] < threshold {
            back[t] = usize::MAX;
        } else {
            back[t] = from;
            started = true;
        }
    }
    // The last beat: the last local maximum of the score at least half the median maximum.
    let maxima: Vec<usize> =
        (1..n.saturating_sub(1)).filter(|&t| score[t] > score[t - 1] && score[t] >= score[t + 1]).collect();
    if maxima.is_empty() {
        return Vec::new();
    }
    let mut values: Vec<f32> = maxima.iter().map(|&t| score[t]).collect();
    values.sort_by(f32::total_cmp);
    let median = values[values.len() / 2];
    let Some(&last) = maxima.iter().rev().find(|&&t| score[t] >= 0.5 * median) else {
        return Vec::new();
    };
    let mut beats = vec![last];
    let mut t = last;
    while back[t] != usize::MAX {
        t = back[t];
        beats.push(t);
    }
    beats.reverse();
    // Drop the beats the tracker kept through silence at either end.
    let rms = (beats.iter().map(|&b| local[b] * local[b]).sum::<f32>() / beats.len() as f32).sqrt();
    let keep = |b: &usize| local[*b] >= 0.5 * rms;
    let first = beats.iter().position(keep).unwrap_or(0);
    let end = beats.iter().rposition(keep).map_or(beats.len(), |i| i + 1);
    beats[first..end].to_vec()
}

/// The beat period from a line fitted through beat time against beat number, over the
/// stretches where beats land on real onsets at a steady spacing. Also returns the share of
/// beats in those stretches.
fn fit_period(beats: &[usize], onset: &[f32], period: f64) -> Option<(f64, f64)> {
    if beats.len() < 8 {
        return None;
    }
    // Beat positions to a fraction of a frame: the onset peak within two frames.
    let n = onset.len();
    let positions: Vec<f64> = beats
        .iter()
        .map(|&b| {
            let (a, z) = (b.saturating_sub(2), (b + 2).min(n - 1));
            let t = (a..=z).max_by(|x, y| onset[*x].total_cmp(&onset[*y])).unwrap_or(b);
            if t == 0 || t + 1 >= n {
                return t as f64;
            }
            let (l, c, r) = (f64::from(onset[t - 1]), f64::from(onset[t]), f64::from(onset[t + 1]));
            let d = l - 2.0 * c + r;
            if d.abs() < 1e-12 { t as f64 } else { t as f64 + (0.5 * (l - r) / d).clamp(-0.5, 0.5) }
        })
        .collect();
    let strengths: Vec<f32> = beats.iter().map(|&b| onset[b]).collect();
    let mut sorted = strengths.clone();
    sorted.sort_by(f32::total_cmp);
    let floor = 0.2 * sorted[sorted.len() / 2];

    // Runs of consecutive strong beats spaced within 10% of the period.
    let mut runs: Vec<(usize, usize)> = Vec::new();
    let mut start = 0;
    for i in 1..=positions.len() {
        let ok = i < positions.len()
            && strengths[i] >= floor
            && strengths[i - 1] >= floor
            && ((positions[i] - positions[i - 1]) / period - 1.0).abs() <= 0.1;
        if !ok {
            if i - start >= 8 {
                runs.push((start, i));
            }
            start = i;
        }
    }
    let (mut num, mut den, mut covered) = (0.0f64, 0.0f64, 0usize);
    for (a, b) in runs {
        let k = (b - a) as f64;
        let xs = &positions[a..b];
        let mean_j = (k - 1.0) / 2.0;
        let mean_x = xs.iter().sum::<f64>() / k;
        let (mut sxy, mut sjj) = (0.0, 0.0);
        for (j, x) in xs.iter().enumerate() {
            sxy += (j as f64 - mean_j) * (x - mean_x);
            sjj += (j as f64 - mean_j).powi(2);
        }
        // A slope's variance falls with the cube of the run length.
        let w = k.powi(3);
        num += w * sxy / sjj;
        den += w;
        covered += b - a;
    }
    (den > 0.0).then(|| (num / den, covered as f64 / positions.len() as f64))
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::TempoKeyAnalyzer;

    /// Deterministic noise.
    pub(crate) struct Noise(u64);
    impl Noise {
        pub(crate) fn next(&mut self) -> f32 {
            self.0 ^= self.0 << 13;
            self.0 ^= self.0 >> 7;
            self.0 ^= self.0 << 17;
            (self.0 >> 40) as f32 / (1u64 << 23) as f32 - 1.0
        }
    }

    /// A drum loop at `bpm`: kick on the beats in `kicks` (eighth-note steps in a bar),
    /// snare on beats 2 and 4, closed hi-hat on every eighth.
    fn drums(bpm: f64, seconds: f64, kicks: &[usize]) -> Vec<f32> {
        let rate = 44_100.0;
        let n = (seconds * rate) as usize;
        let mut out = vec![0.0f32; n];
        let eighth = 30.0 / bpm * rate;
        let mut noise = Noise(0x9e37_79b9_7f4a_7c15);
        let mut step = 0usize;
        loop {
            let start = (step as f64 * eighth).round() as usize;
            if start >= n {
                break;
            }
            let pos = step % 8;
            for i in 0..(0.25 * rate) as usize {
                let Some(o) = out.get_mut(start + i) else { break };
                let t = i as f32 / rate as f32;
                if kicks.contains(&pos) {
                    let f = 50.0 + 70.0 * (-t * 30.0).exp();
                    *o += 0.8 * (std::f32::consts::TAU * f * t).sin() * (-t * 12.0).exp();
                }
                if pos == 2 || pos == 6 {
                    *o += 0.5 * noise.next() * (-t * 25.0).exp()
                        + 0.3 * (std::f32::consts::TAU * 190.0 * t).sin() * (-t * 20.0).exp();
                }
                if i < (0.04 * rate) as usize {
                    *o += 0.15 * noise.next() * (-t * 120.0).exp();
                }
            }
            step += 1;
        }
        out
    }

    fn detect(samples: &[f32]) -> Tempo {
        let mut a = TempoKeyAnalyzer::new(44_100, 1);
        for chunk in samples.chunks(4096) {
            a.push(chunk);
        }
        a.finish().tempo.expect("a tempo")
    }

    #[test]
    fn steady_beats_read_exactly() {
        let mut failures = Vec::new();
        // Four on the floor (house, techno) and a rock beat (kick on 1 and 3).
        for (bpm, kicks) in [
            (124.0, &[0, 2, 4, 6][..]),
            (128.0, &[0, 2, 4, 6]),
            (123.45, &[0, 2, 4, 6]),
            (140.0, &[0, 2, 4, 6]),
            (100.0, &[0, 4]),
            (87.5, &[0, 4, 5]),
            (95.0, &[0, 3, 4]),
            (160.0, &[0, 4]),
        ] {
            let t = detect(&drums(bpm, 60.0, kicks));
            if (t.bpm - bpm).abs() >= 0.05 || t.confidence <= 0.5 {
                failures.push(format!("{bpm} BPM read as {:.3} ({:.2})", t.bpm, t.confidence));
            }
        }
        assert!(failures.is_empty(), "{failures:#?}");
    }

    #[test]
    fn drum_and_bass_reads_at_one_of_its_octaves() {
        // Kick on 1 and the "and" of 3, snare on 2 and 4, hats on eighths: the same pattern
        // as half-time hip hop played twice as fast, so nothing in the onsets says which
        // octave a listener counts. Either is accepted; the reading must still be exact.
        let t = detect(&drums(174.0, 60.0, &[0, 5]));
        let off = (t.bpm - 174.0).abs().min((t.bpm - 87.0).abs());
        assert!(off < 0.05, "174 BPM read as {:.3}", t.bpm);
    }

    #[test]
    fn slow_and_fast_pulses_fold_into_the_counting_range() {
        // A kick on every beat and nothing else: the pulse itself is the strongest reading.
        let kicks = |bpm: f64| {
            let rate = 44_100.0;
            let mut out = vec![0.0f32; 60 * 44_100];
            let mut beat = 0.0f64;
            while (beat as usize) < out.len() {
                for (i, o) in out[beat as usize..].iter_mut().take(11_025).enumerate() {
                    let t = i as f32 / rate as f32;
                    *o +=
                        0.8 * (std::f32::consts::TAU * (50.0 + 70.0 * (-t * 30.0).exp()) * t).sin() * (-t * 12.0).exp();
                }
                beat += 60.0 / bpm * rate;
            }
            out
        };
        for (bpm, reads) in [(55.0, 110.0), (60.0, 120.0), (200.0, 100.0), (212.0, 106.0)] {
            let t = detect(&kicks(bpm));
            assert!((t.bpm - reads).abs() < 0.05, "{bpm} BPM read as {:.3}, not {reads}", t.bpm);
            assert!(t.trusted().is_some(), "{bpm} BPM confidence {:.2}", t.confidence);
        }
    }

    #[test]
    fn noise_has_no_confident_tempo() {
        let mut noise = Noise(7);
        let samples: Vec<f32> = (0..44_100 * 30).map(|_| 0.3 * noise.next()).collect();
        let mut a = TempoKeyAnalyzer::new(44_100, 1);
        a.push(&samples);
        if let Some(t) = a.finish().tempo {
            assert!(t.trusted().is_none(), "noise confidence {:.2} at {:.1}", t.confidence, t.bpm);
        }
        let shown = |confidence| Tempo { bpm: 120.0, confidence }.trusted();
        assert_eq!((shown(0.19), shown(0.2)), (None, Some(120.0)));
    }

    #[test]
    fn parses_bpm_tags() {
        assert_eq!(parse_bpm("128"), Some(128.0));
        assert_eq!(parse_bpm(" 127,5 "), Some(127.5));
        assert_eq!(parse_bpm("174.00 BPM"), Some(174.0));
        for s in ["0", "", "fast", "1200", "-90", "NaN"] {
            assert_eq!(parse_bpm(s), None, "{s}");
        }
    }

    #[test]
    fn too_short_or_silent_gives_nothing() {
        let mut a = TempoKeyAnalyzer::new(44_100, 2);
        a.push(&vec![0.0; 44_100 * 2 * 30]);
        let r = a.finish();
        assert!(r.tempo.is_none() && r.key.is_none());
        assert!(estimate(&[1.0; 100], 86.0).is_none());

        // Digital silence after a burst of 16-bit dither, as the fixture library writes it:
        // normalised, its onsets once read as a steady 107.65 BPM.
        let mut noise = Noise(3);
        let mut samples = vec![0.0f32; 44_100 * 2 * 60];
        for s in &mut samples[..4 * 4096 * 2] {
            *s = (noise.next() * 15.0).round() / 32_768.0;
        }
        let mut a = TempoKeyAnalyzer::new(44_100, 2);
        a.push(&samples);
        assert_eq!(a.finish(), crate::TempoKey::default());
    }
}
