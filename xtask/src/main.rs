//! `cargo xtask <command>`: developer tasks.

use std::io::Write;
use std::path::PathBuf;
use std::time::Instant;

use anyhow::{Context, Result};
use clap::{Parser, Subcommand};

#[derive(Parser)]
#[command(name = "xtask")]
struct Cli {
    #[command(subcommand)]
    command: Command,
}

#[derive(Subcommand)]
enum Command {
    /// Generate the fixture library (§13.2).
    Fixtures {
        #[arg(long, default_value = "fixtures/library")]
        out: PathBuf,
        /// Also encode lossy gapless fixtures (MP3/AAC/Opus) with this ffmpeg.
        #[arg(long)]
        ffmpeg: Option<String>,
    },
    /// Generate a synthetic library of tagged near-silent FLAC files (§13.1 load test).
    Synth {
        #[arg(long, default_value_t = 50_000)]
        tracks: usize,
        #[arg(long, default_value = "target/synthetic-library")]
        out: PathBuf,
    },
    /// Time a first scan and a no-change rescan of a library against the §5 targets.
    BenchScan {
        #[arg(long, default_value = "target/synthetic-library")]
        library: PathBuf,
    },
}

fn main() -> Result<()> {
    let cli = Cli::parse();
    let mut out = std::io::stdout().lock();
    match cli.command {
        Command::Fixtures { out: dir, ffmpeg } => {
            if dir.exists() {
                std::fs::remove_dir_all(&dir).with_context(|| format!("cannot clear {}", dir.display()))?;
            }
            let files = auxiox_fixtures::library::write_fixture_library(&dir)?;
            writeln!(out, "wrote {} fixture files to {}", files.len(), dir.display())?;
            if let Some(ff) = ffmpeg {
                let n = auxiox_fixtures::library::encode_with_ffmpeg(&dir, &ff)?;
                writeln!(out, "encoded {n} lossy gapless fixtures with {ff}")?;
            }
        }
        Command::Synth { tracks, out: dir } => {
            let started = Instant::now();
            if dir.exists() {
                std::fs::remove_dir_all(&dir)?;
            }
            let n = auxiox_fixtures::write_synthetic_library(&dir, tracks)?;
            writeln!(out, "wrote {n} files to {} in {:.1?}", dir.display(), started.elapsed())?;
        }
        Command::BenchScan { library } => {
            let library = library.canonicalize().with_context(|| format!("no library at {}", library.display()))?;
            tokio::runtime::Runtime::new()?.block_on(bench_scan(library, &mut out))?;
        }
    }
    Ok(())
}

async fn bench_scan(library: PathBuf, out: &mut impl Write) -> Result<()> {
    let dir = std::env::temp_dir().join(format!("auxiox-bench-{}", std::process::id()));
    std::fs::create_dir_all(&dir)?;
    let db = auxiox_db::Db::open(&dir.join("bench.db")).await?;
    let progress = |_: &str, _: usize, _: usize| {};
    let req = || auxiox_scanner::ScanRequest { roots: vec![library.clone()], only: None, force: false };

    let first = auxiox_scanner::scan(&db, req(), &progress).await?;
    writeln!(
        out,
        "first scan:      {:>8} files, {:>6} albums in {:>7.1} s  (target ≤ 300 s for 50k)",
        first.discovered,
        first.albums_rebuilt,
        first.duration_ms as f64 / 1000.0
    )?;
    let again = auxiox_scanner::scan(&db, req(), &progress).await?;
    writeln!(
        out,
        "no-change rescan: {:>7} unchanged             in {:>7.1} s  (target ≤ 30 s for 50k)",
        again.unchanged,
        again.duration_ms as f64 / 1000.0
    )?;
    if first.read_errors > 0 {
        writeln!(out, "read errors: {} (first: {:?})", first.read_errors, first.errors.first())?;
    }
    db.close().await;
    let _ = std::fs::remove_dir_all(&dir);
    Ok(())
}
