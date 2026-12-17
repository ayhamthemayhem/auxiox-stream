//! Job runtime (ARCH-002): per-lane workers claim jobs from the SQLite queue, report
//! progress over the WebSocket hub, retry failures with exponential backoff and turn
//! panics into failed jobs (ARCH-007).

use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use auxiox_api::AppState;
use auxiox_api::routes::admin::queue_scan;
use auxiox_core::events::{Event, JobProgress, LibraryChanged};
use auxiox_core::jobs::{self, ScanPayload, lane};
use auxiox_core::new_id;
use auxiox_core::time::{DAY_MS, now_ms};
use auxiox_db::jobs::{JobRow, NewJob};
use auxiox_db::{files, kv};
use auxiox_scanner::{ScanRequest, analysis};
use tokio::sync::{Notify, Semaphore, watch};
use tracing::{error, info, warn};

/// What the workers need besides the API state.
pub struct Runtime {
    pub state: AppState,
    pub wake: Arc<Notify>,
    pub roots: Vec<PathBuf>,
    pub tools: Arc<crate::tools::Tools>,
    pub analysis_concurrency: usize,
    pub shutdown: watch::Receiver<bool>,
}

/// Longest a worker sleeps before looking at the queue again.
const IDLE_POLL: Duration = Duration::from_secs(30);
/// When a metadata source was unreachable, the next attempt.
const METADATA_RETRY_MS: i64 = 15 * 60 * 1000;
const ANALYSIS_BATCH: i64 = 64;
/// A failed analysis is tried again after this long even when nothing changed (a drive
/// that was unplugged, a share that was down). A little under a day, so the daily full
/// rescan picks it up.
const RETRY_FAILED_ANALYSIS_MS: i64 = 20 * 60 * 60 * 1000;

impl Runtime {
    /// Starts the workers of every lane.
    pub fn start(self: &Arc<Self>) {
        // Scans write the library; one at a time.
        tokio::spawn(self.clone().lane_worker(lane::SCAN));
        // Analysis parallelises inside the job (SCAN-007).
        tokio::spawn(self.clone().lane_worker(lane::ANALYSIS));
        // Matching and enrichment: paced by the sources' rate limits (SRC-002).
        tokio::spawn(self.clone().lane_worker(lane::METADATA));
    }

    async fn lane_worker(self: Arc<Self>, lane: &'static str) {
        let mut shutdown = self.shutdown.clone();
        loop {
            if *shutdown.borrow() {
                return;
            }
            // Register for wake-ups before looking, so a job queued in between is not missed.
            let notified = self.wake.notified();
            tokio::pin!(notified);
            notified.as_mut().enable();

            match auxiox_db::jobs::claim(&self.state.db, lane, now_ms()).await {
                Ok(Some(job)) => {
                    self.run(job).await;
                    continue;
                }
                Ok(None) => {}
                Err(e) => {
                    error!(lane, error = %e, "cannot claim job");
                    tokio::time::sleep(Duration::from_secs(5)).await;
                    continue;
                }
            }
            let wait = match auxiox_db::jobs::next_run_after(&self.state.db, lane).await {
                Ok(Some(at)) => Duration::from_millis((at - now_ms()).clamp(0, IDLE_POLL.as_millis() as i64) as u64),
                _ => IDLE_POLL,
            };
            tokio::select! {
                _ = &mut notified => {}
                _ = tokio::time::sleep(wait) => {}
                _ = shutdown.changed() => {}
            }
        }
    }

    async fn run(self: &Arc<Self>, job: JobRow) {
        let db = &self.state.db;
        info!(job = %job.id, kind = %job.kind, attempt = job.attempts, "job started");
        self.broadcast(&job, "running", None, None, None);

        // Run in its own task so a panic becomes a failed job instead of killing the worker.
        let this = self.clone();
        let j = job.clone();
        let outcome = tokio::spawn(async move { this.handle(&j).await }).await;
        let now = now_ms();
        let (status, err) = match outcome {
            Ok(Ok(result)) => {
                if let Err(e) = auxiox_db::jobs::complete(db, &job.id, result.as_deref(), now).await {
                    error!(job = %job.id, error = %e, "cannot record job result");
                }
                info!(job = %job.id, kind = %job.kind, "job done");
                ("done", None)
            }
            Ok(Err(e)) => ("failed", Some(e)),
            Err(join) => {
                let msg = if join.is_panic() { panic_message(join.into_panic()) } else { "job task cancelled".into() };
                ("failed", Some(format!("panicked: {msg}")))
            }
        };
        let mut final_status = status.to_string();
        if let Some(e) = err {
            let retry_at = (job.attempts < job.max_attempts).then(|| now + backoff_ms(job.attempts));
            warn!(job = %job.id, kind = %job.kind, error = %e, retry = retry_at.is_some(), "job failed");
            if retry_at.is_some() {
                final_status = "queued".into();
            }
            if let Err(db_err) = auxiox_db::jobs::fail(db, &job.id, &e, retry_at, now).await {
                error!(job = %job.id, error = %db_err, "cannot record job failure");
            }
        }
        self.broadcast(&job, &final_status, None, None, None);
    }

    fn broadcast(&self, job: &JobRow, status: &str, phase: Option<String>, done: Option<i64>, total: Option<i64>) {
        let _ = self.state.events.send(Event::JobProgress(JobProgress {
            id: job.id.clone(),
            kind: job.kind.clone(),
            status: status.into(),
            phase,
            done,
            total,
        }));
    }

    /// Runs one job. Returns its result JSON.
    async fn handle(self: &Arc<Self>, job: &JobRow) -> Result<Option<String>, String> {
        match job.kind.as_str() {
            jobs::SCAN => self.scan(job).await,
            jobs::ANALYZE => self.analyze(job).await,
            jobs::METADATA => self.metadata(job).await,
            other => Err(format!("unknown job kind {other}")),
        }
    }

    async fn scan(self: &Arc<Self>, job: &JobRow) -> Result<Option<String>, String> {
        let payload: ScanPayload = serde_json::from_str(&job.payload).map_err(|e| format!("bad payload: {e}"))?;
        if self.roots.is_empty() {
            return Ok(Some(r#"{"skipped":"no library paths configured"}"#.into()));
        }
        let full = payload.only.is_empty();
        let req = ScanRequest {
            roots: self.roots.clone(),
            only: (!full).then(|| payload.only.iter().map(PathBuf::from).collect()),
            force: payload.force,
        };

        let reporter = ProgressReporter::start(self.clone(), job.clone());
        let latest = reporter.latest.clone();
        let progress = move |phase: &str, done: usize, total: usize| {
            if let Ok(mut l) = latest.lock() {
                *l = Some((phase.to_string(), done as i64, total as i64));
            }
        };
        let report = auxiox_scanner::scan(&self.state.db, req, &progress).await;
        reporter.stop().await;
        let report = report.map_err(|e| e.to_string())?;

        let db = &self.state.db;
        if full && let Err(e) = kv::set(db, kv::LAST_FULL_SCAN, &now_ms().to_string()).await {
            warn!(error = %e, "cannot record scan time");
        }
        if report.added + report.updated + report.moved + report.removed + report.albums_rebuilt > 0 {
            let _ = self.state.events.send(Event::LibraryChanged(LibraryChanged {
                added: report.added,
                updated: report.updated,
                moved: report.moved,
                removed: report.removed,
                albums_rebuilt: report.albums_rebuilt,
            }));
        }
        let (_, env) = self.analysis_environment().await;
        if files::count_pending_analysis(db, &analysis_due(&env)).await.unwrap_or(0) > 0 {
            self.queue_analysis().await;
        }
        queue_metadata_if_pending(&self.state).await;
        serde_json::to_string(&report).map(Some).map_err(|e| e.to_string())
    }

    /// Matches pending albums, then enriches artists, albums, labels and studios (§6.4).
    /// Stops at shutdown; when a source is unreachable it stops and tries again later.
    async fn metadata(self: &Arc<Self>, job: &JobRow) -> Result<Option<String>, String> {
        let enricher = self.state.metadata.enricher.clone();
        let reporter = ProgressReporter::start(self.clone(), job.clone());
        let latest = reporter.latest.clone();
        let progress = move |text: &str, done: i64, total: i64| {
            if let Ok(mut l) = latest.lock() {
                *l = Some((text.to_string(), done, total));
            }
        };
        let shutdown = self.shutdown.clone();
        let stop = move || *shutdown.borrow();
        let report = auxiox_enrich::worker::run(&enricher, &stop, &progress).await;
        reporter.stop().await;
        let report = report.map_err(|e| e.to_string())?;
        if report.changed() {
            let _ = self.state.events.send(Event::LibraryChanged(LibraryChanged::default()));
        }
        let shutting_down = *self.shutdown.borrow();
        if report.stopped.is_some() && !shutting_down && !enricher.md.settings().offline {
            // A source is unreachable: the albums stay queued; try again later.
            if let Err(e) = auxiox_api::metadata::queue_worker(&self.state.db, METADATA_RETRY_MS).await {
                warn!(error = %e, "cannot queue the metadata retry");
            }
        }
        serde_json::to_string(&report).map(Some).map_err(|e| e.to_string())
    }

    /// Checks ffmpeg and returns it with the analysis environment it makes.
    async fn analysis_environment(&self) -> (auxiox_scanner::ffmpeg::Ffmpeg, String) {
        let ffmpeg = self.tools.check_ffmpeg().await;
        let env = analysis::environment(&ffmpeg);
        (ffmpeg, env)
    }

    async fn queue_analysis(&self) {
        let id = new_id();
        let res = auxiox_db::jobs::enqueue(
            &self.state.db,
            NewJob {
                id: &id,
                kind: jobs::ANALYZE,
                lane: lane::ANALYSIS,
                payload: "{}",
                priority: 0,
                max_attempts: 3,
                dedupe_key: Some("analyze"),
                run_after: 0,
                now: now_ms(),
            },
        )
        .await;
        match res {
            Ok(_) => self.wake.notify_waiters(),
            Err(e) => warn!(error = %e, "cannot queue analysis"),
        }
    }

    /// Loudness, Chromaprint, tempo and key for every file not yet analysed by the current
    /// revision of the analysis, and for failed files that are due again (SCAN-007, SCAN-009).
    async fn analyze(self: &Arc<Self>, job: &JobRow) -> Result<Option<String>, String> {
        let db = &self.state.db;
        let (ffmpeg, env) = self.analysis_environment().await;
        // Fixed for the run, so a file that fails again is not picked up again by it.
        let due = analysis_due(&env);
        let total = files::count_pending_analysis(db, &due).await.map_err(|e| e.to_string())?;
        let reporter = ProgressReporter::start(self.clone(), job.clone());
        let sem = Arc::new(Semaphore::new(self.analysis_concurrency.max(1)));
        let (mut done, mut failed) = (0i64, 0i64);
        let result = loop {
            if *self.shutdown.borrow() {
                break Err("server shutting down".to_string());
            }
            let batch = match files::pending_analysis(db, &due, ANALYSIS_BATCH).await {
                Ok(b) if b.is_empty() => break Ok(()),
                Ok(b) => b,
                Err(e) => break Err(e.to_string()),
            };
            let mut tasks = Vec::with_capacity(batch.len());
            for file in batch {
                let permit = sem.clone().acquire_owned().await.map_err(|e| e.to_string())?;
                let ffmpeg = ffmpeg.path.clone();
                let p = file.path.clone();
                let handle = tokio::task::spawn_blocking(move || {
                    let _permit = permit;
                    analysis::analyze(std::path::Path::new(&p), &ffmpeg)
                });
                tasks.push((file, handle));
            }
            for (file, handle) in tasks {
                let (id, path) = (file.id, file.path);
                let (tag_bpm, tag_key) = analysis::tagged_tempo_key_json(&file.raw_tags);
                let outcome = match handle.await {
                    Ok(r) => r,
                    Err(e) if e.is_panic() => Err(format!("decoder panicked: {}", panic_message(e.into_panic()))),
                    Err(e) => Err(e.to_string()),
                };
                let now = now_ms();
                let result = match outcome {
                    Ok(a) => files::AnalysisResult {
                        lufs: a.lufs,
                        true_peak_db: a.true_peak_db,
                        chromaprint: a.chromaprint,
                        // Detections below their threshold keep only the confidence.
                        bpm: a.tempo.and_then(|t| t.trusted()),
                        bpm_confidence: a.tempo.map(|t| t.confidence),
                        musical_key: a.key.and_then(|k| k.trusted()).map(|k| i64::from(k.code())),
                        key_confidence: a.key.map(|k| k.confidence),
                        tag_bpm,
                        tag_key,
                        error: None,
                    },
                    Err(e) => {
                        failed += 1;
                        warn!(path, error = %e, "analysis failed");
                        files::AnalysisResult { tag_bpm, tag_key, error: Some(e), ..Default::default() }
                    }
                };
                let res = files::set_analysis(db, &id, &result, analysis::REVISION, &env, now).await;
                if let Err(e) = res {
                    return Err(e.to_string());
                }
                done += 1;
                reporter.set("analyzing", done, total.max(done));
            }
        };
        reporter.stop().await;
        result?;
        Ok(Some(format!(r#"{{"analyzed":{done},"failed":{failed}}}"#)))
    }
}

/// Files the analysis pass takes now: older revisions, and failures that are due again.
fn analysis_due(env: &str) -> files::AnalysisDue<'_> {
    files::AnalysisDue { revision: analysis::REVISION, env, retry_failed_before: now_ms() - RETRY_FAILED_ANALYSIS_MS }
}

/// Writes the latest progress of a running job to the database and the WebSocket hub at
/// most twice a second.
struct ProgressReporter {
    latest: Arc<Mutex<Option<(String, i64, i64)>>>,
    stop: Arc<Notify>,
    task: tokio::task::JoinHandle<()>,
}

impl ProgressReporter {
    fn start(rt: Arc<Runtime>, job: JobRow) -> Self {
        let latest: Arc<Mutex<Option<(String, i64, i64)>>> = Arc::new(Mutex::new(None));
        let stop = Arc::new(Notify::new());
        let (l, s) = (latest.clone(), stop.clone());
        let task = tokio::spawn(async move {
            let mut last_sent: Option<(String, i64, i64)> = None;
            loop {
                let stopping = tokio::select! {
                    _ = s.notified() => true,
                    _ = tokio::time::sleep(Duration::from_millis(500)) => false,
                };
                let current = l.lock().ok().and_then(|g| g.clone());
                if let Some(cur) = current
                    && last_sent.as_ref() != Some(&cur)
                {
                    let (phase, done, total) = cur.clone();
                    let total_opt = (total > 0).then_some(total);
                    let _ = auxiox_db::jobs::set_progress(
                        &rt.state.db,
                        &job.id,
                        Some(done),
                        total_opt,
                        Some(&phase),
                        now_ms(),
                    )
                    .await;
                    rt.broadcast(&job, "running", Some(phase), Some(done), total_opt);
                    last_sent = Some(cur);
                }
                if stopping {
                    return;
                }
            }
        });
        ProgressReporter { latest, stop, task }
    }

    fn set(&self, phase: &str, done: i64, total: i64) {
        if let Ok(mut l) = self.latest.lock() {
            *l = Some((phase.to_string(), done, total));
        }
    }

    async fn stop(self) {
        self.stop.notify_one();
        let _ = self.task.await;
    }
}

/// 30 s, 1 min, 2 min, … capped at 1 h.
fn backoff_ms(attempt: i64) -> i64 {
    let exp = attempt.clamp(1, 10) - 1;
    (30_000i64 << exp).min(3_600_000)
}

fn panic_message(p: Box<dyn std::any::Any + Send>) -> String {
    if let Some(s) = p.downcast_ref::<&str>() {
        (*s).to_string()
    } else if let Some(s) = p.downcast_ref::<String>() {
        s.clone()
    } else {
        "unknown panic".into()
    }
}

/// Queues the metadata worker when albums wait for matching or entities for enrichment
/// (not in offline mode: nothing could be fetched).
async fn queue_metadata_if_pending(state: &AppState) {
    if state.metadata.enricher.md.settings().offline {
        return;
    }
    let db = &state.db;
    let pending = auxiox_db::matching::progress(db).await.map(|p| p.pending).unwrap_or(0)
        + auxiox_db::metadata::enrich_pending(db).await.unwrap_or(0);
    if pending == 0 {
        return;
    }
    match auxiox_api::metadata::queue_worker(db, 0).await {
        Ok(true) => state.control.wake_jobs(),
        Ok(false) => {}
        Err(e) => warn!(error = %e, "cannot queue the metadata worker"),
    }
}

/// Queues scans for folders the watcher reports.
pub fn start_watcher(state: AppState, roots: Vec<PathBuf>) -> Option<auxiox_scanner::watch::LibraryWatcher> {
    let existing: Vec<PathBuf> = roots.iter().filter(|r| r.is_dir()).cloned().collect();
    if existing.is_empty() {
        return None;
    }
    let (watcher, mut rx) = match auxiox_scanner::watch::watch(&existing, Duration::from_secs(3)) {
        Ok(w) => w,
        Err(e) => {
            warn!(error = %e, "file watching unavailable; relying on periodic rescans");
            return None;
        }
    };
    tokio::spawn(async move {
        while let Some(folders) = rx.recv().await {
            let only = if folders == existing {
                vec![]
            } else {
                folders.iter().map(|f| f.to_string_lossy().into_owned()).collect()
            };
            info!(folders = only.len(), "library changed on disk; queueing scan");
            if let Err(e) = queue_scan(&state, &ScanPayload { force: false, only }, 5).await {
                warn!(error = ?e, "cannot queue scan");
            }
        }
    });
    Some(watcher)
}

/// Startup scan, periodic full rescans (the fallback for unreliable file events) and
/// housekeeping.
pub fn start_schedule(state: AppState, full_rescan: Option<Duration>, mut shutdown: watch::Receiver<bool>) {
    tokio::spawn(async move {
        let db = &state.db;
        let now = now_ms();
        match auxiox_db::jobs::requeue_interrupted(db, now).await {
            Ok(n) if n > 0 => info!(jobs = n, "re-queued jobs interrupted by the last shutdown"),
            Ok(_) => {}
            Err(e) => warn!(error = %e, "cannot re-queue interrupted jobs"),
        }
        // A quick incremental scan picks up changes made while the server was down.
        if let Err(e) = queue_scan(&state, &ScanPayload::default(), 0).await {
            warn!(error = ?e, "cannot queue startup scan");
        }
        queue_metadata_if_pending(&state).await;
        let mut tick = tokio::time::interval(Duration::from_secs(600));
        tick.tick().await;
        loop {
            tokio::select! {
                _ = tick.tick() => {}
                _ = shutdown.changed() => return,
            }
            let now = now_ms();
            if let Some(every) = full_rescan {
                let last = kv::get(db, kv::LAST_FULL_SCAN).await.ok().flatten().and_then(|v| v.parse::<i64>().ok());
                if last.is_none_or(|t| now - t >= every.as_millis() as i64)
                    && let Err(e) = queue_scan(&state, &ScanPayload::default(), 0).await
                {
                    warn!(error = ?e, "cannot queue periodic rescan");
                }
            }
            queue_metadata_if_pending(&state).await;
            let _ = auxiox_db::jobs::prune(db, now - 7 * DAY_MS).await;
            let _ = auxiox_db::users::prune_expired_sessions(db, now).await;
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn backoff_grows_and_caps() {
        assert_eq!(backoff_ms(1), 30_000);
        assert_eq!(backoff_ms(2), 60_000);
        assert_eq!(backoff_ms(3), 120_000);
        assert_eq!(backoff_ms(20), 3_600_000);
    }
}
