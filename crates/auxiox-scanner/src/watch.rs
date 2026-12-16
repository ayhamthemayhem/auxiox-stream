//! File watching (§5): turns file-system events into debounced batches of folders to
//! rescan. Periodic full rescans remain the fallback because inotify/FSEvents are
//! unreliable on network shares.

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use std::sync::mpsc;
use std::time::{Duration, Instant};

use notify::{Event, EventKind, RecommendedWatcher, RecursiveMode, Watcher};
use tracing::{debug, warn};

use crate::read::is_audio_path;

/// A running watcher. Dropping it stops watching.
pub struct LibraryWatcher {
    _watcher: RecommendedWatcher,
}

fn relevant(path: &Path) -> bool {
    let hidden = path.components().any(|c| {
        c.as_os_str().to_str().is_some_and(|s| {
            s.starts_with('.') || s.eq_ignore_ascii_case("@eaDir") || s.eq_ignore_ascii_case("#recycle")
        })
    });
    if hidden {
        return false;
    }
    if is_audio_path(path) {
        return true;
    }
    match path.extension().and_then(|e| e.to_str()) {
        // Cover images affect albums too.
        Some(ext) => ["jpg", "jpeg", "png", "webp"].iter().any(|x| x.eq_ignore_ascii_case(ext)),
        // No extension: probably a folder (created, renamed or removed).
        None => true,
    }
}

/// Starts watching `roots`. Batches of folders arrive on the returned channel once no
/// event has been seen for `quiet`. A batch equal to the roots means "rescan everything".
pub fn watch(
    roots: &[PathBuf],
    quiet: Duration,
) -> notify::Result<(LibraryWatcher, tokio::sync::mpsc::Receiver<Vec<PathBuf>>)> {
    let (raw_tx, raw_rx) = mpsc::channel::<notify::Result<Event>>();
    let mut watcher = notify::recommended_watcher(raw_tx)?;
    for r in roots {
        if let Err(e) = watcher.watch(r, RecursiveMode::Recursive) {
            warn!(path = %r.display(), error = %e, "cannot watch library path");
        }
    }
    let (tx, rx) = tokio::sync::mpsc::channel(16);
    let roots = roots.to_vec();
    std::thread::Builder::new()
        .name("auxiox-watch".into())
        .spawn(move || {
            let mut pending: BTreeSet<PathBuf> = BTreeSet::new();
            let mut full = false;
            let mut last = Instant::now();
            loop {
                let timeout = if pending.is_empty() && !full { Duration::from_secs(3600) } else { quiet };
                match raw_rx.recv_timeout(timeout) {
                    Ok(Ok(ev)) => {
                        if ev.need_rescan() {
                            full = true;
                        }
                        if matches!(
                            ev.kind,
                            EventKind::Create(_) | EventKind::Modify(_) | EventKind::Remove(_) | EventKind::Any
                        ) {
                            for p in ev.paths.iter().filter(|p| relevant(p)) {
                                let folder = if p.is_dir() || (p.extension().is_none() && !p.exists()) {
                                    p.clone()
                                } else {
                                    p.parent().map(Path::to_path_buf).unwrap_or_else(|| p.clone())
                                };
                                pending.insert(folder);
                            }
                        }
                        last = Instant::now();
                    }
                    Ok(Err(e)) => warn!(error = %e, "watch error"),
                    Err(mpsc::RecvTimeoutError::Timeout) => {}
                    Err(mpsc::RecvTimeoutError::Disconnected) => break,
                }
                if (full || !pending.is_empty()) && last.elapsed() >= quiet {
                    let batch: Vec<PathBuf> =
                        if full { roots.clone() } else { std::mem::take(&mut pending).into_iter().collect() };
                    pending.clear();
                    full = false;
                    debug!(folders = batch.len(), "library change batch");
                    if tx.blocking_send(batch).is_err() {
                        break;
                    }
                }
            }
        })
        .map_err(|e| notify::Error::generic(&e.to_string()))?;
    Ok((LibraryWatcher { _watcher: watcher }, rx))
}
