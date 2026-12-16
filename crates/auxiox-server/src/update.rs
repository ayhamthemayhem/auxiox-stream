//! Self-update from GitHub releases (docs/updates.md).
//!
//! On launch and every `update.check_interval` the server asks the GitHub API for the
//! latest release of `update.repo`. When its version is newer than the running one, the
//! server downloads the archive for its platform, verifies it against the release's
//! `SHA256SUMS`, swaps its own executable and restarts into the new version.

use std::io::Read;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::Duration;

use auxiox_api::UpdateStatus;
use auxiox_core::events::Event;
use auxiox_core::time::{now_ms, to_rfc3339};
use reqwest::header::{ACCEPT, AUTHORIZATION, HeaderMap, HeaderValue, USER_AGENT};
use semver::Version;
use serde::Deserialize;
use sha2::{Digest, Sha256};
use tokio::sync::{broadcast, watch};
use tracing::{info, warn};

use crate::config::{RestartMode, UpdateConfig};

pub const VERSION: &str = auxiox_core::VERSION;
/// Target triple this binary was built for; selects the release asset.
pub const TARGET: &str = env!("AUXIOX_TARGET");

/// Path of the running executable, captured at startup: after the file is replaced,
/// the OS may report the old (deleted) path.
static EXE: OnceLock<PathBuf> = OnceLock::new();

pub fn remember_exe() {
    if let Ok(p) = std::env::current_exe() {
        let _ = EXE.set(p);
    }
}

pub fn exe_path() -> Option<PathBuf> {
    EXE.get().cloned().or_else(|| std::env::current_exe().ok())
}

/// Docker images are updated by pulling a new image, never in place.
pub fn in_docker() -> bool {
    std::env::var_os("AUXIOX_IN_DOCKER").is_some() || Path::new("/.dockerenv").exists()
}

#[derive(Debug, Deserialize)]
struct GhRelease {
    tag_name: String,
    html_url: String,
    #[serde(default)]
    body: Option<String>,
    #[serde(default)]
    draft: bool,
    #[serde(default)]
    prerelease: bool,
    #[serde(default)]
    assets: Vec<GhAsset>,
}

#[derive(Debug, Clone, Deserialize)]
struct GhAsset {
    name: String,
    /// API URL; with `Accept: application/octet-stream` it serves the file (works for private repos).
    url: String,
    browser_download_url: String,
}

/// A release newer than the running version, with the files needed to install it.
#[derive(Debug, Clone)]
pub struct Candidate {
    pub version: Version,
    archive: GhAsset,
    checksums: Option<GhAsset>,
}

pub struct Updater {
    cfg: UpdateConfig,
    disabled_reason: Option<String>,
    client: reqwest::Client,
    status: Mutex<UpdateStatus>,
    candidate: Mutex<Option<Candidate>>,
    install_lock: tokio::sync::Mutex<()>,
    events: broadcast::Sender<Event>,
    /// Set to true to make the server shut down and restart into the installed version.
    restart: watch::Sender<bool>,
    /// Version installed by this process, passed to the restarted one.
    installed: Mutex<Option<String>>,
    /// This process was started by an update (skip the launch check).
    just_updated: bool,
}

/// Set on the restarted process: the version it was updated from and the version the
/// release was expected to contain.
const ENV_FROM: &str = "AUXIOX_UPDATED_FROM";
const ENV_TO: &str = "AUXIOX_UPDATED_TO";

impl Updater {
    pub fn new(
        mut cfg: UpdateConfig,
        contact_url: &str,
        events: broadcast::Sender<Event>,
        restart: watch::Sender<bool>,
    ) -> Arc<Self> {
        // After an update, make sure the release contained the version it claimed. If not,
        // installing again would loop forever: pause automatic installs instead.
        let expected = std::env::var(ENV_TO).ok();
        let mut mismatch = None;
        if let Some(to) = &expected {
            let from = std::env::var(ENV_FROM).unwrap_or_default();
            if to == VERSION {
                info!(from, to = VERSION, "updated");
            } else {
                warn!(expected = %to, running = VERSION, "the installed release reports a different version");
                mismatch = Some(format!(
                    "release {to} contains version {VERSION}; automatic installs are paused until the next release"
                ));
                cfg.auto_install = false;
            }
        }
        let disabled_reason = if !cfg.enabled {
            Some("updates are disabled in the configuration (update.enabled)".to_string())
        } else if in_docker() {
            Some("running in Docker: update by pulling the new image".to_string())
        } else if cfg.repo.as_deref().is_none_or(str::is_empty) {
            Some("no release repository configured (update.repo)".to_string())
        } else {
            None
        };
        let mut headers = HeaderMap::new();
        headers.insert("X-GitHub-Api-Version", HeaderValue::from_static("2022-11-28"));
        if let Some(t) = cfg.github_token.as_deref().filter(|t| !t.is_empty())
            && let Ok(v) = HeaderValue::from_str(&format!("Bearer {t}"))
        {
            headers.insert(AUTHORIZATION, v);
        }
        // ARCH-005: a meaningful User-Agent.
        let ua = format!("Auxiox/{VERSION} ( {contact_url} )");
        if let Ok(v) = HeaderValue::from_str(&ua) {
            headers.insert(USER_AGENT, v);
        }
        let client = reqwest::Client::builder()
            .default_headers(headers)
            .connect_timeout(Duration::from_secs(10))
            .build()
            .unwrap_or_default();
        let status = UpdateStatus {
            current_version: VERSION.into(),
            enabled: disabled_reason.is_none(),
            auto_install: cfg.auto_install,
            repo: cfg.repo.clone(),
            state: if disabled_reason.is_none() { "idle" } else { "disabled" }.into(),
            latest_version: None,
            update_available: false,
            release_url: None,
            release_notes: None,
            last_checked_at: None,
            error: disabled_reason.clone().or(mismatch),
            restart_pending: false,
        };
        Arc::new(Updater {
            cfg,
            disabled_reason,
            client,
            status: Mutex::new(status),
            candidate: Mutex::new(None),
            install_lock: tokio::sync::Mutex::new(()),
            events,
            restart,
            installed: Mutex::new(None),
            just_updated: expected.is_some(),
        })
    }

    /// True when this process was started by an update; the launch check is skipped.
    pub fn just_updated(&self) -> bool {
        self.just_updated
    }

    pub fn auto_install(&self) -> bool {
        self.cfg.auto_install
    }

    /// The version installed by this process, if any.
    pub fn installed_version(&self) -> Option<String> {
        self.installed.lock().unwrap_or_else(|p| p.into_inner()).clone()
    }

    /// Starts the installed version in place of this process (after the server has
    /// stopped). Returns only on failure.
    pub fn restart(&self) -> std::io::Error {
        let installed = self.installed_version();
        if self.cfg.restart == RestartMode::Exit {
            info!(version = installed.as_deref(), "exiting so the service manager starts the new version");
            std::process::exit(RestartMode::EXIT_CODE);
        }
        restart(installed.as_deref())
    }

    pub fn enabled(&self) -> bool {
        self.disabled_reason.is_none()
    }

    pub fn status(&self) -> UpdateStatus {
        self.status.lock().map(|s| s.clone()).unwrap_or_else(|p| p.into_inner().clone())
    }

    fn set_status(&self, f: impl FnOnce(&mut UpdateStatus)) {
        let snapshot = {
            let mut s = self.status.lock().unwrap_or_else(|p| p.into_inner());
            f(&mut s);
            s.clone()
        };
        if let Ok(v) = serde_json::to_value(&snapshot) {
            let _ = self.events.send(Event::ServerUpdate(v));
        }
    }

    /// Asks GitHub for the latest release. Errors are recorded in the status.
    pub async fn check(&self) -> UpdateStatus {
        if !self.enabled() {
            return self.status();
        }
        if self.status().restart_pending {
            return self.status();
        }
        self.set_status(|s| s.state = "checking".into());
        match self.fetch_latest().await {
            Ok((release, candidate)) => {
                let available = candidate.is_some();
                let latest = release.as_ref().map(|r| r.tag_name.trim_start_matches('v').to_string());
                if let Some(c) = &candidate {
                    info!(current = VERSION, latest = %c.version, "update available");
                }
                *self.candidate.lock().unwrap_or_else(|p| p.into_inner()) = candidate;
                self.set_status(|s| {
                    s.state = if available { "available" } else { "up_to_date" }.into();
                    s.latest_version = latest;
                    s.update_available = available;
                    s.release_url = release.as_ref().map(|r| r.html_url.clone());
                    s.release_notes = release.and_then(|r| r.body);
                    s.last_checked_at = Some(to_rfc3339(now_ms()));
                    s.error = None;
                });
            }
            Err(e) => {
                warn!(error = %e, "update check failed");
                self.set_status(|s| {
                    s.state = "error".into();
                    s.last_checked_at = Some(to_rfc3339(now_ms()));
                    s.error = Some(e);
                });
            }
        }
        self.status()
    }

    async fn fetch_latest(&self) -> Result<(Option<GhRelease>, Option<Candidate>), String> {
        let repo = self.cfg.repo.as_deref().unwrap_or_default();
        let base = self.cfg.api_base_url.trim_end_matches('/');
        let release = if self.cfg.include_prereleases {
            let url = format!("{base}/repos/{repo}/releases?per_page=20");
            let list: Vec<GhRelease> = self.get_json(&url).await?.unwrap_or_default();
            list.into_iter()
                .filter(|r| !r.draft)
                .filter_map(|r| parse_version(&r.tag_name).map(|v| (v, r)))
                .max_by(|a, b| a.0.cmp(&b.0))
                .map(|(_, r)| r)
        } else {
            self.get_json(&format!("{base}/repos/{repo}/releases/latest")).await?
        };
        let Some(release) = release else {
            // GitHub also answers 404 for a private repository when no token is sent.
            let private_hint = if self.cfg.github_token.as_deref().is_some_and(|t| !t.is_empty()) {
                ""
            } else {
                "; if the repository is private, set update.github_token"
            };
            info!(repo, "no published release found{private_hint}");
            return Ok((None, None));
        };
        let current = Version::parse(VERSION).map_err(|e| e.to_string())?;
        let candidate = select_candidate(&release, &current, self.cfg.include_prereleases)?;
        Ok((Some(release), candidate))
    }

    /// `None` on 404 (no releases yet).
    async fn get_json<T: serde::de::DeserializeOwned>(&self, url: &str) -> Result<Option<T>, String> {
        let resp = self
            .client
            .get(url)
            .header(ACCEPT, "application/vnd.github+json")
            .timeout(Duration::from_secs(20))
            .send()
            .await
            .map_err(|e| format!("cannot reach GitHub: {}", chain(&e)))?;
        let status = resp.status();
        if status == reqwest::StatusCode::NOT_FOUND {
            return Ok(None);
        }
        if !status.is_success() {
            let has_token = self.cfg.github_token.as_deref().is_some_and(|t| !t.is_empty());
            let rate_limited = status == reqwest::StatusCode::TOO_MANY_REQUESTS
                || resp.headers().get("x-ratelimit-remaining").and_then(|v| v.to_str().ok()) == Some("0");
            let hint = if rate_limited {
                " (API rate limit reached; it resets within the hour. Without a token GitHub allows \
                 60 requests an hour per IP address)"
            } else if matches!(status, reqwest::StatusCode::UNAUTHORIZED | reqwest::StatusCode::FORBIDDEN) {
                if has_token {
                    " (update.github_token was refused: it needs read access to the repository's Contents)"
                } else {
                    " (for a private repository set update.github_token)"
                }
            } else {
                ""
            };
            return Err(format!("GitHub answered {status}{hint}"));
        }
        resp.json::<T>().await.map(Some).map_err(|e| format!("unexpected answer from GitHub: {e}"))
    }

    async fn download(&self, asset: &GhAsset, to: &Path) -> Result<(), String> {
        // With a token use the API URL (works for private repositories; GitHub answers 200
        // or a 302 to storage, which reqwest follows without the Authorization header);
        // otherwise the public download URL, which needs no API request.
        let req = if self.cfg.github_token.as_deref().is_some_and(|t| !t.is_empty()) {
            self.client.get(&asset.url).header(ACCEPT, "application/octet-stream")
        } else {
            self.client.get(&asset.browser_download_url)
        };
        let mut resp = req
            .timeout(Duration::from_secs(600))
            .send()
            .await
            .and_then(|r| r.error_for_status())
            .map_err(|e| format!("download of {} failed: {}", asset.name, chain(&e)))?;
        let mut file = std::fs::File::create(to).map_err(|e| e.to_string())?;
        while let Some(chunk) = resp.chunk().await.map_err(|e| format!("download of {} failed: {e}", asset.name))? {
            std::io::Write::write_all(&mut file, &chunk).map_err(|e| e.to_string())?;
        }
        Ok(())
    }

    /// Downloads, verifies and installs the newest release, then asks the server to restart.
    pub async fn install(&self) -> Result<UpdateStatus, String> {
        if let Some(why) = &self.disabled_reason {
            return Err(why.clone());
        }
        let _guard = self.install_lock.try_lock().map_err(|_| "an update is already being installed".to_string())?;
        if self.status().restart_pending {
            return Ok(self.status());
        }
        let existing = self.candidate.lock().unwrap_or_else(|p| p.into_inner()).clone();
        let candidate = match existing {
            Some(c) => c,
            None => {
                self.check().await;
                let fresh = self.candidate.lock().unwrap_or_else(|p| p.into_inner()).clone();
                match fresh {
                    Some(c) => c,
                    None => return Ok(self.status()),
                }
            }
        };
        self.set_status(|s| s.state = "downloading".into());
        match self.install_candidate(&candidate).await {
            Ok(()) => {
                info!(version = %candidate.version, "update installed; restarting");
                *self.installed.lock().unwrap_or_else(|p| p.into_inner()) = Some(candidate.version.to_string());
                self.set_status(|s| {
                    s.state = "installed".into();
                    s.restart_pending = true;
                    s.error = None;
                });
                let _ = self.restart.send(true);
                Ok(self.status())
            }
            Err(e) => {
                warn!(error = %e, "update failed");
                self.set_status(|s| {
                    s.state = "error".into();
                    s.error = Some(e.clone());
                });
                Err(e)
            }
        }
    }

    async fn install_candidate(&self, c: &Candidate) -> Result<(), String> {
        let dir = tempfile::tempdir().map_err(|e| e.to_string())?;
        let archive = dir.path().join(&c.archive.name);
        self.download(&c.archive, &archive).await?;
        let checksums = c.checksums.as_ref().ok_or("the release has no SHA256SUMS file")?;
        let sums_path = dir.path().join("SHA256SUMS");
        self.download(checksums, &sums_path).await?;
        let sums = std::fs::read_to_string(&sums_path).map_err(|e| e.to_string())?;
        let expected = expected_sha256(&sums, &c.archive.name)
            .ok_or_else(|| format!("SHA256SUMS has no entry for {}", c.archive.name))?;

        let (archive2, out_dir) = (archive.clone(), dir.path().to_path_buf());
        let name = c.archive.name.clone();
        let version = c.version.to_string();
        let new_exe = tokio::task::spawn_blocking(move || -> Result<PathBuf, String> {
            let actual = sha256_file(&archive2)?;
            if !actual.eq_ignore_ascii_case(&expected) {
                return Err(format!("checksum mismatch for {name}: expected {expected}, got {actual}"));
            }
            let exe = extract_binary(&archive2, &out_dir)?;
            check_runs(&exe, &version)?;
            self_replace::self_replace(&exe).map_err(|e| format!("cannot replace the executable: {e}"))?;
            Ok(exe)
        })
        .await
        .map_err(|e| e.to_string())??;
        drop(new_exe);
        Ok(())
    }
}

/// An error with its causes: "error sending request: … : invalid peer certificate".
fn chain(e: &dyn std::error::Error) -> String {
    let mut out = e.to_string();
    let mut src = e.source();
    while let Some(s) = src {
        let msg = s.to_string();
        if !out.contains(&msg) {
            out.push_str(": ");
            out.push_str(&msg);
        }
        src = s.source();
    }
    out
}

fn parse_version(tag: &str) -> Option<Version> {
    Version::parse(tag.trim().trim_start_matches('v')).ok()
}

/// Asset names this binary can install, best first. A locally built glibc binary can
/// move to the static musl build.
fn wanted_targets() -> Vec<String> {
    let mut v = vec![TARGET.to_string()];
    if let Some(arch) = TARGET.strip_suffix("-unknown-linux-gnu") {
        v.push(format!("{arch}-unknown-linux-musl"));
    }
    v
}

fn select_candidate(release: &GhRelease, current: &Version, prereleases: bool) -> Result<Option<Candidate>, String> {
    if release.draft || (release.prerelease && !prereleases) {
        return Ok(None);
    }
    let Some(version) = parse_version(&release.tag_name) else {
        return Err(format!("release tag {} is not a version", release.tag_name));
    };
    if &version <= current {
        return Ok(None);
    }
    let ext = if cfg!(windows) { "zip" } else { "tar.gz" };
    let archive = wanted_targets()
        .iter()
        .map(|t| format!("auxiox-{version}-{t}.{ext}"))
        .find_map(|name| release.assets.iter().find(|a| a.name == name))
        .cloned()
        .ok_or_else(|| format!("release {version} has no build for {TARGET}"))?;
    let checksums = release.assets.iter().find(|a| a.name == "SHA256SUMS").cloned();
    Ok(Some(Candidate { version, archive, checksums }))
}

/// Looks up `name` in a `sha256sum` output (`<hex>  <name>` or `<hex> *<name>`).
fn expected_sha256(sums: &str, name: &str) -> Option<String> {
    sums.lines().find_map(|line| {
        let mut parts = line.split_whitespace();
        let hash = parts.next()?;
        let file = parts.next()?.trim_start_matches('*');
        (file == name && hash.len() == 64).then(|| hash.to_string())
    })
}

fn sha256_file(path: &Path) -> Result<String, String> {
    let mut f = std::fs::File::open(path).map_err(|e| e.to_string())?;
    let mut h = Sha256::new();
    let mut buf = vec![0u8; 1 << 16];
    loop {
        let n = f.read(&mut buf).map_err(|e| e.to_string())?;
        if n == 0 {
            break;
        }
        h.update(&buf[..n]);
    }
    Ok(hex::encode(h.finalize()))
}

const BIN_NAME: &str = if cfg!(windows) { "auxiox.exe" } else { "auxiox" };

/// Extracts the `auxiox` executable from a release archive into `dir`.
fn extract_binary(archive: &Path, dir: &Path) -> Result<PathBuf, String> {
    let out = dir.join(format!("new-{BIN_NAME}"));
    let name = archive.file_name().and_then(|n| n.to_str()).unwrap_or_default();
    let file = std::fs::File::open(archive).map_err(|e| e.to_string())?;
    let mut found = false;
    if name.ends_with(".zip") {
        let mut zip = zip::ZipArchive::new(file).map_err(|e| e.to_string())?;
        for i in 0..zip.len() {
            let mut entry = zip.by_index(i).map_err(|e| e.to_string())?;
            let entry_name = entry.name().map_err(|e| e.to_string())?.to_string();
            if Path::new(&entry_name).file_name().and_then(|n| n.to_str()) == Some(BIN_NAME) {
                let mut f = std::fs::File::create(&out).map_err(|e| e.to_string())?;
                std::io::copy(&mut entry, &mut f).map_err(|e| e.to_string())?;
                found = true;
                break;
            }
        }
    } else {
        let mut tar = tar::Archive::new(flate2::read::GzDecoder::new(file));
        for entry in tar.entries().map_err(|e| e.to_string())? {
            let mut entry = entry.map_err(|e| e.to_string())?;
            let path = entry.path().map_err(|e| e.to_string())?.into_owned();
            if entry.header().entry_type().is_file() && path.file_name().and_then(|n| n.to_str()) == Some(BIN_NAME) {
                let mut f = std::fs::File::create(&out).map_err(|e| e.to_string())?;
                std::io::copy(&mut entry, &mut f).map_err(|e| e.to_string())?;
                found = true;
                break;
            }
        }
    }
    if !found {
        return Err(format!("{BIN_NAME} not found in {name}"));
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(&out, std::fs::Permissions::from_mode(0o755)).map_err(|e| e.to_string())?;
    }
    Ok(out)
}

/// Refuses binaries that cannot start on this machine (wrong architecture, corrupt).
/// Runs `<exe> version` and checks that it reports the release's version: a binary that
/// does not run here, or a mislabelled release, is never installed.
fn check_runs(exe: &Path, expected: &str) -> Result<(), String> {
    let out = std::process::Command::new(exe)
        .arg("version")
        .env("AUXIOX_LOG", "off")
        .output()
        .map_err(|e| format!("the new version does not start: {e}"))?;
    if !out.status.success() {
        return Err(format!("the new version does not start (exit {})", out.status));
    }
    let stdout = String::from_utf8_lossy(&out.stdout);
    let reported = reported_version(&stdout);
    if reported != Some(expected) {
        return Err(format!(
            "release {expected} contains a binary that reports version {}",
            reported.unwrap_or("(none)")
        ));
    }
    Ok(())
}

/// `auxiox 1.2.3 (x86_64-unknown-linux-musl)` → `1.2.3`.
fn reported_version(out: &str) -> Option<&str> {
    out.lines().find_map(|l| l.trim().strip_prefix("auxiox ")).and_then(|rest| rest.split_whitespace().next())
}

/// Starts the new executable in place of this process (after the server has stopped).
/// `installed` is the version the new executable should report.
fn restart(installed: Option<&str>) -> std::io::Error {
    let Some(exe) = exe_path() else {
        return std::io::Error::other("unknown executable path");
    };
    let args: Vec<_> = std::env::args_os().skip(1).collect();
    let mut cmd = std::process::Command::new(exe);
    cmd.args(args).env(ENV_FROM, VERSION);
    if let Some(v) = installed {
        cmd.env(ENV_TO, v);
    }
    #[cfg(unix)]
    {
        use std::os::unix::process::CommandExt;
        // Same PID, so service managers keep tracking the process.
        cmd.exec()
    }
    #[cfg(not(unix))]
    {
        match cmd.spawn() {
            Ok(_) => std::process::exit(0),
            Err(e) => e,
        }
    }
}

/// Periodic checks; installs automatically when `update.auto_install` is set.
pub fn start_periodic(updater: Arc<Updater>, every: Option<Duration>, mut shutdown: watch::Receiver<bool>) {
    let Some(every) = every else { return };
    if !updater.enabled() {
        return;
    }
    tokio::spawn(async move {
        let mut tick = tokio::time::interval(every);
        tick.tick().await;
        loop {
            tokio::select! {
                _ = tick.tick() => {}
                _ = shutdown.changed() => return,
            }
            let status = updater.check().await;
            if status.update_available && updater.auto_install() {
                let _ = updater.install().await;
            }
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    fn release(tag: &str, assets: &[&str]) -> GhRelease {
        GhRelease {
            tag_name: tag.into(),
            html_url: "https://example.invalid/r".into(),
            body: None,
            draft: false,
            prerelease: false,
            assets: assets
                .iter()
                .map(|n| GhAsset {
                    name: (*n).into(),
                    url: format!("https://example.invalid/api/{n}"),
                    browser_download_url: format!("https://example.invalid/dl/{n}"),
                })
                .collect(),
        }
    }

    #[test]
    fn picks_the_asset_for_this_platform() {
        let ext = if cfg!(windows) { "zip" } else { "tar.gz" };
        let mine = format!("auxiox-9.0.0-{TARGET}.{ext}");
        let r = release("v9.0.0", &["auxiox-9.0.0-other-target.tar.gz", &mine, "SHA256SUMS"]);
        let c = select_candidate(&r, &Version::parse("0.1.0").unwrap(), false).unwrap().unwrap();
        assert_eq!(c.archive.name, mine);
        assert!(c.checksums.is_some());

        // Same or older version: nothing to do.
        assert!(
            select_candidate(&release("v0.1.0", &[&mine]), &Version::parse("0.1.0").unwrap(), false).unwrap().is_none()
        );
        // Newer, but no build for us.
        assert!(
            select_candidate(&release("v9.0.0", &["SHA256SUMS"]), &Version::parse("0.1.0").unwrap(), false).is_err()
        );
    }

    #[test]
    fn prereleases_are_opt_in() {
        let mut r = release("v9.0.0-beta.1", &[]);
        r.prerelease = true;
        assert!(select_candidate(&r, &Version::parse("0.1.0").unwrap(), false).unwrap().is_none());
    }

    /// Real HTTPS to the GitHub API (TLS provider, certificate verification, JSON).
    /// Needs the network: CI runs it with `--ignored`.
    #[tokio::test]
    #[ignore = "needs network access to api.github.com"]
    async fn reaches_the_github_api() {
        #[allow(deprecated)]
        let _ = rustls::crypto::ring::default_provider().install_default();
        // CI passes its token: unauthenticated requests share 60 an hour per runner address.
        let github_token = std::env::var("GITHUB_TOKEN").ok().filter(|t| !t.is_empty());
        let cfg = UpdateConfig {
            enabled: true,
            repo: Some("rust-lang/rust".into()),
            github_token,
            ..UpdateConfig::default()
        };
        let (events, _) = broadcast::channel(4);
        let (restart, _) = watch::channel(false);
        if in_docker() {
            return;
        }
        let u = Updater::new(cfg, "https://example.invalid/test", events, restart);
        let status = u.check().await;
        // rust-lang/rust releases carry no Auxiox builds: reaching that verdict proves
        // the request, TLS and parsing worked.
        let err = status.error.unwrap_or_default();
        assert!(!err.contains("cannot reach"), "{err}");
        // Any answer from GitHub proves the connection and TLS; a rate limit is GitHub's
        // budget for a shared address, not an Auxiox failure.
        if err.contains("rate limit") {
            warn!("GitHub answered, but rate-limited: {err}");
            return;
        }
        assert!(status.latest_version.is_some() || err.contains("has no build"), "{err}");
    }

    #[test]
    fn reads_the_version_a_binary_reports() {
        assert_eq!(reported_version("auxiox 1.2.3 (x86_64-unknown-linux-musl)\n"), Some("1.2.3"));
        assert_eq!(reported_version("auxiox 2.0.0-rc.1\n"), Some("2.0.0-rc.1"));
        assert_eq!(reported_version("something else\n"), None);
    }

    #[test]
    fn reads_sha256sums() {
        let h = "a".repeat(64);
        let sums = format!("{h}  auxiox-1.0.0-x.tar.gz\n{}  *other.zip\n", "b".repeat(64));
        assert_eq!(expected_sha256(&sums, "auxiox-1.0.0-x.tar.gz"), Some(h));
        assert_eq!(expected_sha256(&sums, "other.zip"), Some("b".repeat(64)));
        assert_eq!(expected_sha256(&sums, "missing"), None);
    }

    #[test]
    fn extracts_the_binary_from_a_tarball() {
        let dir = tempfile::tempdir().unwrap();
        let archive = dir.path().join("auxiox-1.0.0-test.tar.gz");
        {
            let f = std::fs::File::create(&archive).unwrap();
            let gz = flate2::write::GzEncoder::new(f, flate2::Compression::default());
            let mut b = tar::Builder::new(gz);
            let data = b"#!/bin/sh\necho hi\n";
            let mut h = tar::Header::new_gnu();
            h.set_size(data.len() as u64);
            h.set_mode(0o755);
            h.set_cksum();
            b.append_data(&mut h, format!("auxiox-1.0.0-test/{BIN_NAME}"), &data[..]).unwrap();
            b.into_inner().unwrap().finish().unwrap();
        }
        if cfg!(windows) {
            return;
        }
        let exe = extract_binary(&archive, dir.path()).unwrap();
        assert_eq!(std::fs::read(&exe).unwrap(), b"#!/bin/sh\necho hi\n");
        assert_eq!(sha256_file(&exe).unwrap().len(), 64);
    }
}
