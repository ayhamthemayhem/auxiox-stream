//! Analysis throughput (the performance target of spec §5): decodes the files given on
//! stdin, one per line, with N threads, three times: decode only, decode with tempo and
//! key, and the whole analysis pass (loudness, Chromaprint, tempo, key). Files are read
//! once first, so the timings are CPU, not disk.
//!
//!     find /music -name '*.flac' | head -40 | cargo run --release -p auxiox-scanner --example analysis_speed -- 4

use std::io::{BufRead, Write};
use std::path::Path;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::Instant;

use auxiox_audio::TempoKeyAnalyzer;
use auxiox_scanner::analysis::{self, Sink};

struct Decode {
    frames: u64,
    rate: u32,
    channels: usize,
    tempo_key: Option<TempoKeyAnalyzer>,
    with_tempo_key: bool,
}

impl Sink for Decode {
    fn start(&mut self, rate: u32, channels: usize) -> Result<(), String> {
        (self.rate, self.channels) = (rate, channels);
        if self.with_tempo_key {
            self.tempo_key = Some(TempoKeyAnalyzer::new(rate, channels));
        }
        Ok(())
    }

    fn push(&mut self, samples: &[f32]) -> Result<(), String> {
        self.frames += (samples.len() / self.channels.max(1)) as u64;
        if let Some(a) = &mut self.tempo_key {
            a.push(samples);
        }
        Ok(())
    }
}

/// Runs `job` over `paths` on `threads` threads; returns wall seconds.
fn run(paths: &[String], threads: usize, job: &(dyn Fn(&str) + Sync)) -> f64 {
    let next = AtomicUsize::new(0);
    let start = Instant::now();
    std::thread::scope(|s| {
        for _ in 0..threads {
            s.spawn(|| {
                while let Some(p) = paths.get(next.fetch_add(1, Ordering::Relaxed)) {
                    job(p);
                }
            });
        }
    });
    start.elapsed().as_secs_f64()
}

fn main() {
    let threads: usize = std::env::args().nth(1).and_then(|t| t.parse().ok()).unwrap_or(4);
    let paths: Vec<String> = std::io::stdin().lock().lines().map_while(Result::ok).filter(|l| !l.is_empty()).collect();
    let mut out = std::io::stdout().lock();
    let bytes: usize = paths.iter().filter_map(|p| std::fs::read(p).ok()).map(|b| b.len()).sum();

    let mut audio_seconds = 0.0;
    let mut rates = std::collections::BTreeMap::new();
    for p in &paths {
        let mut d = Decode { frames: 0, rate: 0, channels: 0, tempo_key: None, with_tempo_key: false };
        if analysis::decode(Path::new(p), "ffmpeg", &mut d).is_ok() && d.rate > 0 {
            audio_seconds += d.frames as f64 / f64::from(d.rate);
            *rates.entry((d.rate, d.channels)).or_insert(0) += 1;
        }
    }
    let _ = writeln!(
        out,
        "{} files, {:.0} MB, {:.1} h of audio, {threads} threads; rate/channels: {rates:?}",
        paths.len(),
        bytes as f64 / 1e6,
        audio_seconds / 3600.0
    );

    let decode = |with_tempo_key: bool| {
        move |p: &str| {
            let mut d = Decode { frames: 0, rate: 0, channels: 0, tempo_key: None, with_tempo_key };
            let _ = analysis::decode(Path::new(p), "ffmpeg", &mut d);
            if let Some(a) = d.tempo_key {
                let _ = a.finish();
            }
        }
    };
    let full = |p: &str| {
        let _ = analysis::analyze(Path::new(p), "ffmpeg");
    };
    for (name, secs) in [
        ("decode only", run(&paths, threads, &decode(false))),
        ("decode + tempo and key", run(&paths, threads, &decode(true))),
        ("whole analysis pass", run(&paths, threads, &full)),
    ] {
        let _ = writeln!(
            out,
            "{name:24} {:6.1} tracks/s  {:6.0}× real time",
            paths.len() as f64 / secs,
            audio_seconds / secs
        );
    }
}
