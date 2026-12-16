//! Prints the detected tempo, key and pitch-class profile of audio files as JSON lines, to
//! compare the detector against other analysers (docs/spikes/tempo-key.md).
//!
//!     cargo run --release -p auxiox-scanner --example tempo_key -- FILE...
//!     find ~/Music -name '*.flac' | cargo run --release -p auxiox-scanner --example tempo_key
//!
//! With `AUXIOX_DUMP_ONSETS=DIR` it also saves each file's onset envelope there
//! (`<name>.onset`: the rate, then the values, as little-endian f32), and
//! `tempo_key --onsets FILE.onset...` estimates the tempo from saved envelopes, so the
//! tempo stage can be tuned without decoding again: `TEMPO_PARAMS="min max prior octaves
//! tempogram fold_lo fold_hi"` overrides the defaults.

use std::io::{BufRead, Write};
use std::path::Path;
use std::time::Instant;

use auxiox_audio::TempoKeyAnalyzer;
use auxiox_scanner::analysis::{Sink, decode};

#[derive(Default)]
struct Probe {
    analyzer: Option<TempoKeyAnalyzer>,
    frames: u64,
    rate: u32,
    channels: usize,
}

impl Sink for Probe {
    fn start(&mut self, rate: u32, channels: usize) -> Result<(), String> {
        self.analyzer = Some(TempoKeyAnalyzer::new(rate, channels));
        (self.rate, self.channels) = (rate, channels.max(1));
        Ok(())
    }

    fn push(&mut self, interleaved: &[f32]) -> Result<(), String> {
        self.frames += (interleaved.len() / self.channels) as u64;
        if let Some(a) = self.analyzer.as_mut() {
            a.push(interleaved);
        }
        Ok(())
    }
}

fn onsets(paths: &[String]) {
    let mut params = auxiox_audio::tempo::Params::default();
    if let Ok(v) = std::env::var("TEMPO_PARAMS") {
        let v: Vec<f64> = v.split_whitespace().filter_map(|x| x.parse().ok()).collect();
        if let [min, max, prior, octaves, tempogram, lo, hi] = v[..] {
            params = auxiox_audio::tempo::Params {
                min_bpm: min,
                max_bpm: max,
                prior_bpm: prior,
                prior_octaves: octaves,
                tempogram_weight: tempogram,
                fold_lo: lo,
                fold_hi: hi,
            };
        }
    }
    let mut out = std::io::stdout().lock();
    for path in paths {
        let Ok(bytes) = std::fs::read(path) else { continue };
        let values: Vec<f32> = bytes.as_chunks::<4>().0.iter().map(|b| f32::from_le_bytes(*b)).collect();
        let Some((&fps, onset)) = values.split_first() else { continue };
        let t = auxiox_audio::tempo::estimate_with(onset, fps, &params);
        let line =
            serde_json::json!({ "path": path, "bpm": t.map(|t| t.bpm), "bpm_confidence": t.map(|t| t.confidence) });
        if writeln!(out, "{line}").is_err() {
            break;
        }
    }
}

fn main() {
    let mut args: Vec<String> = std::env::args().skip(1).collect();
    if args.first().is_some_and(|a| a == "--onsets") {
        args.remove(0);
        return onsets(&args);
    }
    let dump = std::env::var_os("AUXIOX_DUMP_ONSETS").map(std::path::PathBuf::from);
    let paths: Vec<String> = if args.is_empty() {
        std::io::stdin().lock().lines().map_while(Result::ok).filter(|l| !l.trim().is_empty()).collect()
    } else {
        args
    };
    let ffmpeg = std::env::var("AUXIOX_FFMPEG").unwrap_or_else(|_| "ffmpeg".into());
    let mut out = std::io::stdout().lock();
    for path in paths {
        let started = Instant::now();
        let mut probe = Probe::default();
        let line = match decode(Path::new(&path), &ffmpeg, &mut probe) {
            Err(e) => serde_json::json!({ "path": path, "error": e }),
            Ok(()) => {
                let analyzer = probe.analyzer.take().expect("decode starts the sink");
                if let Some(dir) = &dump {
                    let (onset, fps) = analyzer.onsets();
                    let name = Path::new(&path).file_name().unwrap_or_default().to_string_lossy();
                    let bytes: Vec<u8> =
                        std::iter::once(fps).chain(onset.iter().copied()).flat_map(f32::to_le_bytes).collect();
                    let _ = std::fs::write(dir.join(format!("{name}.onset")), bytes);
                }
                let chroma = analyzer.chroma();
                let found = analyzer.finish();
                serde_json::json!({
                    "path": path,
                    "seconds": probe.frames as f64 / f64::from(probe.rate.max(1)),
                    "ms": started.elapsed().as_millis() as u64,
                    "bpm": found.tempo.map(|t| t.bpm),
                    "bpm_confidence": found.tempo.map(|t| t.confidence),
                    "key": found.key.map(|k| k.key.camelot()),
                    "key_name": found.key.map(|k| k.key.name()),
                    "key_confidence": found.key.map(|k| k.confidence),
                    "chroma": chroma,
                })
            }
        };
        if writeln!(out, "{line}").is_err() {
            break;
        }
    }
}
