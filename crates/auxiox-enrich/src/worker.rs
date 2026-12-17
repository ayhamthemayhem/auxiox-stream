//! The background metadata loop (SRC-002): match pending albums (highest priority first,
//! SRC-003), then enrich entities, keeping counts and the search index up to date. The
//! library stays usable throughout: every album is written in its own short transaction.

use auxiox_core::time::now_ms;
use auxiox_db::{credits, library, matching, metadata, search};
use serde::Serialize;
use tracing::{info, warn};

use crate::pipeline::{self, Outcome};
use crate::{Enricher, Result, enrich};

/// Albums between two refreshes of counts and the search index.
const REFRESH_EVERY: usize = 100;

#[derive(Debug, Clone, Default, Serialize)]
pub struct Report {
    pub matched: usize,
    pub review: usize,
    pub unmatched: usize,
    pub skipped: usize,
    pub failed: usize,
    pub enriched: usize,
    /// Set when a source was unreachable and the loop stopped early; the caller tries
    /// again later.
    pub stopped: Option<String>,
}

impl Report {
    pub fn changed(&self) -> bool {
        self.matched + self.review + self.unmatched + self.enriched > 0
    }
}

/// Progress callback: (text, done, total), e.g. ("Matched 3,120 of 5,480 editions", 3120, 5480).
pub type Progress<'a> = &'a (dyn Fn(&str, i64, i64) + Send + Sync);

fn thousands(n: i64) -> String {
    let s = n.abs().to_string();
    let mut out = String::new();
    for (i, c) in s.chars().enumerate() {
        if i > 0 && (s.len() - i).is_multiple_of(3) {
            out.push(',');
        }
        out.push(c);
    }
    if n < 0 { format!("-{out}") } else { out }
}

pub async fn progress_text(e: &Enricher) -> Result<(String, i64, i64)> {
    let p = matching::progress(&e.db).await?;
    let done = p.total - p.pending;
    Ok((format!("Matched {} of {} editions", thousands(p.matched), thousands(p.total)), done, p.total))
}

/// Runs until nothing is pending, `stop()` turns true, or a source is unreachable.
pub async fn run(e: &Enricher, stop: &(dyn Fn() -> bool + Send + Sync), progress: Progress<'_>) -> Result<Report> {
    let mut report = Report::default();
    let mut since_refresh = 0usize;
    loop {
        if stop() {
            report.stopped = Some("stopping".into());
            break;
        }
        let now = now_ms();
        if let Some((id, requested_at)) = matching::next_pending(&e.db).await? {
            // Never record a check older than the request it answers: a clock that stepped
            // back would otherwise leave the album pending forever. A request made while
            // this match runs is newer than both and is still picked up.
            let now = now.max(requested_at);
            match pipeline::match_album(e, &id, now).await {
                Ok(Outcome::Matched { .. }) => report.matched += 1,
                Ok(Outcome::Review { .. }) => report.review += 1,
                Ok(Outcome::Unmatched) => report.unmatched += 1,
                Ok(Outcome::Skipped) => report.skipped += 1,
                Err(err) if err.is_source_unavailable() => {
                    let msg = err.to_string();
                    matching::set_checked(&e.db, &id, Some(&msg), now).await?;
                    warn!(error = %msg, "metadata source unavailable; matching paused");
                    report.stopped = Some(msg);
                    break;
                }
                Err(err) => {
                    let msg = err.to_string();
                    warn!(local_album = %id, error = %msg, "matching failed");
                    matching::set_checked(&e.db, &id, Some(&msg), now).await?;
                    report.failed += 1;
                }
            }
            since_refresh += 1;
        } else if let Some(task) = metadata::next_enrich(&e.db).await? {
            match enrich::enrich(e, &task, now).await {
                Ok(_) => report.enriched += 1,
                Err(err) if err.is_source_unavailable() => {
                    let msg = err.to_string();
                    warn!(error = %msg, "metadata source unavailable; enrichment paused");
                    report.stopped = Some(msg);
                    break;
                }
                Err(err) => {
                    warn!(entity = %task.entity_type, id = %task.id, error = %err, "enrichment failed");
                    enrich::give_up(&e.db, &task, now).await?;
                    report.failed += 1;
                }
            }
            since_refresh += 1;
        } else if since_refresh > 0 {
            // The refresh marks newly credited artists as in the library; they are
            // enriched in this run too.
            refresh(e).await?;
            since_refresh = 0;
            continue;
        } else {
            break;
        }
        let (text, done, total) = progress_text(e).await?;
        progress(&text, done, total);
        if since_refresh >= REFRESH_EVERY {
            refresh(e).await?;
            since_refresh = 0;
        }
    }
    if since_refresh > 0 {
        refresh(e).await?;
    }
    info!(?report, "metadata run finished");
    Ok(report)
}

/// Counts, orphans and the search index after a batch of changes.
pub async fn refresh(e: &Enricher) -> Result<()> {
    library::cleanup_orphans(&e.db).await?;
    library::refresh_artist_counts(&e.db).await?;
    credits::refresh_credit_counts(&e.db).await?;
    search::rebuild(&e.db).await?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn thousands_separators() {
        assert_eq!(thousands(0), "0");
        assert_eq!(thousands(999), "999");
        assert_eq!(thousands(3120), "3,120");
        assert_eq!(thousands(1_234_567), "1,234,567");
    }
}
