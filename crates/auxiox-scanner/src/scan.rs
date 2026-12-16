//! Full and incremental scans (§5).
//!
//! 1. Walk the library (or the changed folders) and compare against the stored index by
//!    (path, size, mtime) (SCAN-005).
//! 2. Read new and changed files in parallel.
//! 3. Write them: a new path whose audio fingerprint matches a missing or soft-deleted
//!    file keeps that file's ID (moves, ID-002); removed files are soft-deleted (SCAN-006).
//! 4. Regroup only the album units that changed and rebuild their entities.

use std::collections::{BTreeSet, HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::Instant;

use auxiox_core::new_id;
use auxiox_core::normalize::artist_key;
use auxiox_core::time::{DAY_MS, now_ms};
use auxiox_db::files::{self, FileRecord, IndexEntry};
use auxiox_db::library as lib;
use auxiox_db::{Db, DbError};
use rayon::prelude::*;
use serde::Serialize;
use tracing::{info, warn};

use crate::album::{self, BuildContext, BuildFile};
use crate::discover::{self, Discovery};
use crate::grouping::{self, GroupFile, Unit};
use crate::read::{self, path_string};

#[derive(Debug, Clone)]
pub struct ScanRequest {
    /// Library roots from the config.
    pub roots: Vec<PathBuf>,
    /// Limit the scan to these folders (watcher); `None` scans everything.
    pub only: Option<Vec<PathBuf>>,
    /// Re-read every file and rebuild every album even if nothing changed.
    pub force: bool,
}

#[derive(Debug, Clone, Default, Serialize)]
pub struct ScanReport {
    pub discovered: usize,
    pub unchanged: usize,
    pub added: usize,
    pub updated: usize,
    pub moved: usize,
    pub removed: usize,
    pub read_errors: usize,
    pub albums_rebuilt: usize,
    pub duration_ms: u64,
    pub errors: Vec<String>,
}

/// Progress callback: (phase, done, total).
pub type Progress<'a> = &'a (dyn Fn(&str, usize, usize) + Send + Sync);

#[derive(Debug, thiserror::Error)]
pub enum ScanError {
    #[error(transparent)]
    Db(#[from] DbError),
    #[error("scan task failed: {0}")]
    Join(String),
}

const WRITE_BATCH: usize = 500;
const UNIT_BATCH: usize = 100;
const KEEP_DELETED_DAYS: i64 = 30;

pub async fn scan(db: &Db, req: ScanRequest, progress: Progress<'_>) -> Result<ScanReport, ScanError> {
    let started = Instant::now();
    let mut report = ScanReport::default();

    // ---- 1. Discover -----------------------------------------------------------------
    progress("discovering", 0, 0);
    let targets = scan_targets(&req);
    let disc = tokio::task::spawn_blocking({
        let targets = targets.clone();
        move || {
            let mut d = Discovery::default();
            for (start, root) in &targets {
                if start.exists() {
                    discover::walk(start, root, &mut d);
                }
            }
            d
        }
    })
    .await
    .map_err(|e| ScanError::Join(e.to_string()))?;
    report.discovered = disc.files.len();
    report.errors.extend(disc.errors.iter().take(50).cloned());

    // Stored files in scope. A root that is missing or empty on disk while the database
    // has files for it is treated as unavailable (an unmounted share), not as deleted.
    let mut index: HashMap<String, IndexEntry> = HashMap::new();
    let mut protected_prefixes: Vec<String> = Vec::new();
    for (start, _) in &targets {
        let prefix = folder_prefix(&path_string(start));
        let entries = files::index(db, &prefix).await?;
        let found_any = disc.files.iter().any(|f| f.path.starts_with(start));
        if !entries.is_empty() && (!start.exists() || (!found_any && req.only.is_none())) {
            warn!(path = %start.display(), "library path missing or empty; keeping its files");
            report.errors.push(format!("{} is unavailable; its files were kept", start.display()));
            protected_prefixes.push(prefix.clone());
        }
        for e in entries {
            index.insert(e.path.clone(), e);
        }
    }

    // ---- 2. Diff ---------------------------------------------------------------------
    let mut to_read = Vec::new();
    let mut seen: HashSet<String> = HashSet::with_capacity(disc.files.len());
    for f in &disc.files {
        let p = path_string(&f.path);
        match index.get(&p) {
            Some(e) if !req.force && e.size == f.size as i64 && e.mtime_ns == f.mtime_ns => report.unchanged += 1,
            _ => to_read.push(f.clone()),
        }
        seen.insert(p);
    }
    let mut missing: HashMap<String, IndexEntry> = index
        .into_iter()
        .filter(|(p, _)| !seen.contains(p) && !protected_prefixes.iter().any(|x| p.starts_with(x.as_str())))
        .collect();

    // ---- 3. Read ---------------------------------------------------------------------
    let total = to_read.len();
    let done = Arc::new(AtomicUsize::new(0));
    progress("reading tags", 0, total);
    let records: Vec<Result<FileRecord, String>> = {
        let done = done.clone();
        let (tx, mut rx) = tokio::sync::mpsc::unbounded_channel::<usize>();
        let handle = tokio::task::spawn_blocking(move || {
            to_read
                .par_iter()
                .map(|f| {
                    let r = read::read_file(&f.path, &f.root, f.size, f.mtime_ns)
                        .map_err(|e| format!("{}: {e}", f.path.display()));
                    let n = done.fetch_add(1, Ordering::Relaxed) + 1;
                    if n.is_multiple_of(250) {
                        let _ = tx.send(n);
                    }
                    r
                })
                .collect::<Vec<_>>()
        });
        let mut handle = handle;
        loop {
            tokio::select! {
                res = &mut handle => break res.map_err(|e| ScanError::Join(e.to_string()))?,
                Some(n) = rx.recv() => progress("reading tags", n, total),
            }
        }
    };

    // ---- 4. Write files --------------------------------------------------------------
    let now = now_ms();
    let mut affected: BTreeSet<String> = BTreeSet::new();
    let mut tx = db.begin().await?;
    let mut in_batch = 0usize;
    for (i, rec) in records.into_iter().enumerate() {
        let rec = match rec {
            Ok(r) => r,
            Err(e) => {
                report.read_errors += 1;
                if report.errors.len() < 200 {
                    report.errors.push(e);
                }
                continue;
            }
        };
        affected.insert(rec.folder.clone());
        if let Some(old) = files::live_id_by_path(&mut tx, &rec.path).await? {
            files::update(&mut tx, &old, &rec, now).await?;
            report.updated += 1;
        } else {
            // A file we already know under another path (moved) or recently deleted?
            let mut reused = None;
            for cand in files::same_audio(&mut tx, &rec.fingerprint, rec.duration_ms).await? {
                let is_missing = missing.contains_key(&cand.path);
                if cand.deleted_at.is_some() || is_missing || !Path::new(&cand.path).exists() {
                    reused = Some(cand);
                    break;
                }
            }
            match reused {
                Some(cand) => {
                    missing.remove(&cand.path);
                    if let Some(parent) = Path::new(&cand.path).parent() {
                        affected.insert(path_string(parent));
                    }
                    files::update(&mut tx, &cand.id, &rec, now).await?;
                    report.moved += 1;
                }
                None => {
                    files::insert(&mut tx, &new_id(), &rec, now).await?;
                    report.added += 1;
                }
            }
        }
        in_batch += 1;
        if in_batch >= WRITE_BATCH {
            tx.commit().await.map_err(DbError::from)?;
            tx = db.begin().await?;
            in_batch = 0;
            progress("saving", i + 1, total);
        }
    }
    for (path, e) in &missing {
        if Path::new(path).exists() {
            continue; // walk error or permission issue: keep it.
        }
        if let Some(folder) = files::soft_delete(&mut tx, &e.id, now).await? {
            affected.insert(folder);
            report.removed += 1;
        }
    }
    tx.commit().await.map_err(DbError::from)?;

    // ---- 5. Regroup changed album units ----------------------------------------------
    if req.force && req.only.is_none() {
        affected.extend(files::live_folders(db).await?);
    } else {
        affected.extend(files::ungrouped_folders(db).await?);
    }
    let units: BTreeSet<Unit> = affected.iter().map(|f| grouping::unit_of(f)).collect();
    if !units.is_empty() {
        report.albums_rebuilt = rebuild_units(db, &units, &disc, progress).await?;
    }
    if report.albums_rebuilt > 0 || report.removed > 0 || report.moved > 0 {
        progress("cleaning up", 0, 0);
        files::delete_empty_local_albums(db).await?;
        lib::cleanup_orphans(db).await?;
        lib::refresh_artist_counts(db).await?;
        // Tag credits and titles changed: the person pages' counts and search follow, also
        // when nothing is left for the metadata worker (offline mode, already matched).
        auxiox_db::credits::refresh_credit_counts(db).await?;
        progress("indexing", 0, 0);
        auxiox_db::search::rebuild(db).await?;
    }
    files::prune_deleted(db, now - KEEP_DELETED_DAYS * DAY_MS).await?;

    report.duration_ms = started.elapsed().as_millis() as u64;
    info!(
        discovered = report.discovered,
        added = report.added,
        updated = report.updated,
        moved = report.moved,
        removed = report.removed,
        unchanged = report.unchanged,
        albums = report.albums_rebuilt,
        ms = report.duration_ms,
        "scan finished"
    );
    Ok(report)
}

/// (start folder, library root) pairs to walk.
fn scan_targets(req: &ScanRequest) -> Vec<(PathBuf, PathBuf)> {
    match &req.only {
        None => req.roots.iter().map(|r| (r.clone(), r.clone())).collect(),
        Some(folders) => folders
            .iter()
            .filter_map(|f| {
                let root = req.roots.iter().filter(|r| f.starts_with(r)).max_by_key(|r| r.as_os_str().len())?;
                // Walk from the nearest existing ancestor so deletions are noticed too.
                let mut start = f.clone();
                while !start.exists() && start != *root {
                    start = start.parent()?.to_path_buf();
                }
                Some((start, root.clone()))
            })
            .collect(),
    }
}

fn folder_prefix(folder: &str) -> String {
    let sep = std::path::MAIN_SEPARATOR;
    if folder.ends_with(sep) { folder.to_string() } else { format!("{folder}{sep}") }
}

/// Known single artists for MATCH-004: album artists and multi-value artist entries.
async fn known_artists(db: &Db) -> Result<HashSet<String>, DbError> {
    let names = files::known_artist_names(db).await?;
    Ok(names.iter().map(|n| artist_key(n)).collect())
}

async fn rebuild_units(
    db: &Db,
    units: &BTreeSet<Unit>,
    disc: &Discovery,
    progress: Progress<'_>,
) -> Result<usize, ScanError> {
    let ctx = BuildContext { known: known_artists(db).await?, never_split: lib::never_split(db).await?, now: now_ms() };
    let total = units.len();
    let mut built = 0usize;
    let mut tx = db.begin().await?;
    for (i, unit) in units.iter().enumerate() {
        let all = files::album_files_under(&mut tx, &unit.root).await?;
        let unit_files: Vec<_> = all.into_iter().filter(|f| unit.contains(&f.folder)).collect();
        if unit_files.is_empty() {
            continue;
        }
        let gfs: Vec<GroupFile> = unit_files
            .iter()
            .map(|f| GroupFile {
                id: f.id.clone(),
                path: f.path.clone(),
                folder: f.folder.clone(),
                tags: album::parse_tags(&f.raw_tags),
            })
            .collect();
        let groups = grouping::group(&gfs);

        // Reuse the local album that already holds most of each group's files.
        let mut taken: HashSet<String> = HashSet::new();
        for g in &groups {
            let mut overlap: HashMap<&str, usize> = HashMap::new();
            for &fi in &g.files {
                if let Some(la) = unit_files[fi].local_album_id.as_deref() {
                    *overlap.entry(la).or_default() += 1;
                }
            }
            let mut candidates: Vec<(&str, usize)> =
                overlap.into_iter().filter(|(la, _)| !taken.contains(*la)).collect();
            candidates.sort_by(|a, b| b.1.cmp(&a.1).then(a.0.cmp(b.0)));
            let existing = candidates.first().map(|(la, _)| la.to_string());
            if let Some(la) = &existing {
                taken.insert(la.clone());
            }

            let build_files: Vec<BuildFile<'_>> =
                g.files.iter().map(|&fi| BuildFile { file: &unit_files[fi], gf: &gfs[fi] }).collect();
            let cover = unit_cover(unit, disc);
            album::build(&mut tx, &ctx, unit, g, &build_files, existing.as_deref(), cover.as_deref()).await?;
            built += 1;
        }
        if (i + 1) % UNIT_BATCH == 0 {
            tx.commit().await.map_err(DbError::from)?;
            tx = db.begin().await?;
            progress("building albums", i + 1, total);
        }
    }
    tx.commit().await.map_err(DbError::from)?;
    progress("building albums", total, total);
    Ok(built)
}

/// Folder cover for a unit: the album folder first, then its disc folders.
fn unit_cover(unit: &Unit, disc: &Discovery) -> Option<PathBuf> {
    let folder = unit.display_folder();
    if let Some(c) = disc.covers.get(&folder).or_else(|| disc.covers.get(&unit.root).filter(|_| unit.base.is_none())) {
        return Some(c.clone());
    }
    disc.covers
        .range(folder_prefix(&unit.root)..)
        .take_while(|(k, _)| k.starts_with(&folder_prefix(&unit.root)))
        .find(|(k, _)| unit.contains(k))
        .map(|(_, v)| v.clone())
        .or_else(|| {
            // Not walked in this scan (incremental): look on disk.
            ["cover.jpg", "folder.jpg", "front.jpg", "cover.png", "folder.png"]
                .iter()
                .map(|n| Path::new(&folder).join(n))
                .find(|p| p.exists())
        })
}
