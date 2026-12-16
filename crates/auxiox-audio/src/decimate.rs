//! Mono downmix and integer-factor decimation to the analysis rate.
//!
//! Tempo and key need nothing above ~5 kHz, so analysis runs at the input rate divided by
//! an integer: 11 025 Hz for 44.1 kHz families, 12 000 Hz for 48 kHz families.

/// The analysis rate is the input rate divided by `rate / TARGET_RATE`, rounded down.
pub const TARGET_RATE: u32 = 11_025;

pub struct Decimator {
    factor: usize,
    channels: usize,
    taps: Vec<f32>,
    history: Vec<f32>,
    pending: usize,
    out_rate: f32,
}

impl Decimator {
    pub fn new(rate: u32, channels: usize) -> Decimator {
        let factor = (rate / TARGET_RATE).max(1) as usize;
        // Cut off at 0.40 × the output rate: flat to ~3.4 kHz, and the transition band ends
        // below the output's Nyquist frequency, so nothing aliases into the analysed range.
        let taps = if factor == 1 { vec![1.0] } else { lowpass(32 * factor + 1, 0.40 / factor as f64) };
        Decimator {
            factor,
            channels: channels.max(1),
            history: vec![0.0; taps.len() - 1],
            taps,
            pending: 0,
            out_rate: rate as f32 / factor as f32,
        }
    }

    /// The output sample rate.
    pub fn rate(&self) -> f32 {
        self.out_rate
    }

    /// Downmixes interleaved samples to mono and appends the decimated signal to `out`.
    pub fn push(&mut self, interleaved: &[f32], out: &mut Vec<f32>) {
        let n = self.taps.len();
        let scale = 1.0 / self.channels as f32;
        for frame in interleaved.chunks_exact(self.channels) {
            self.history.push(frame.iter().sum::<f32>() * scale);
            self.pending += 1;
            if self.pending == self.factor {
                self.pending = 0;
                out.push(dot(&self.history[self.history.len() - n..], &self.taps));
            }
        }
        if self.history.len() > 8 * n {
            self.history.drain(..self.history.len() - (n - 1));
        }
    }
}

/// Windowed-sinc (Blackman) low-pass with cutoff `fc` in cycles per sample, unity gain.
fn lowpass(len: usize, fc: f64) -> Vec<f32> {
    let m = (len - 1) as f64;
    let mut taps: Vec<f64> = (0..len)
        .map(|i| {
            let x = i as f64 - m / 2.0;
            let sinc =
                if x == 0.0 { 2.0 * fc } else { (std::f64::consts::TAU * fc * x).sin() / (std::f64::consts::PI * x) };
            let t = std::f64::consts::TAU * i as f64 / m;
            sinc * (0.42 - 0.5 * t.cos() + 0.08 * (2.0 * t).cos())
        })
        .collect();
    let sum: f64 = taps.iter().sum();
    taps.iter_mut().for_each(|t| *t /= sum);
    taps.into_iter().map(|t| t as f32).collect()
}

/// Dot product in eight lanes so it vectorises.
pub(crate) fn dot(a: &[f32], b: &[f32]) -> f32 {
    let mut lanes = [0.0f32; 8];
    let ((ca, ra), (cb, rb)) = (a.as_chunks::<8>(), b.as_chunks::<8>());
    for (x, y) in ca.iter().zip(cb) {
        for ((s, x), y) in lanes.iter_mut().zip(x).zip(y) {
            *s += x * y;
        }
    }
    lanes.iter().sum::<f32>() + ra.iter().zip(rb).map(|(x, y)| x * y).sum::<f32>()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tone_level(rate: u32, hz: f32) -> f32 {
        let mut d = Decimator::new(rate, 2);
        let input: Vec<f32> = (0..rate as usize)
            .flat_map(|i| {
                let s = (std::f32::consts::TAU * hz * i as f32 / rate as f32).sin();
                [s, s]
            })
            .collect();
        let mut out = Vec::new();
        d.push(&input, &mut out);
        let tail = &out[out.len() / 2..];
        (tail.iter().map(|s| s * s).sum::<f32>() / tail.len() as f32 * 2.0).sqrt()
    }

    #[test]
    fn rates() {
        assert_eq!(Decimator::new(44_100, 2).rate(), 11_025.0);
        assert_eq!(Decimator::new(48_000, 2).rate(), 12_000.0);
        assert_eq!(Decimator::new(96_000, 2).rate(), 12_000.0);
        assert_eq!(Decimator::new(88_200, 1).rate(), 11_025.0);
        assert_eq!(Decimator::new(8_000, 1).rate(), 8_000.0);
    }

    #[test]
    fn passes_the_key_range_and_stops_aliases() {
        for rate in [44_100, 96_000] {
            let pass = tone_level(rate, 3_000.0);
            assert!((0.95..1.05).contains(&pass), "3 kHz at {rate}: {pass}");
            // 7 kHz would alias to 4–5 kHz at the output rate.
            let stop = tone_level(rate, 7_000.0);
            assert!(stop < 0.001, "7 kHz at {rate}: {stop}");
        }
    }
}
