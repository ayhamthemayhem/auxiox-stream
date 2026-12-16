//! §3 configuration: `auxiox.toml` plus `AUXIOX_*` environment overrides
//! (`AUXIOX_SERVER__BIND=0.0.0.0:8420`, `AUXIOX_LIBRARY__PATHS='["/music"]'`).
//! CFG-001: every setting has a default.

use std::path::{Path, PathBuf};
use std::time::Duration;

use auxiox_metadata::{Settings, Source};
use figment::Figment;
use figment::providers::{Env, Format, Serialized, Toml};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct Config {
    pub server: ServerConfig,
    pub library: LibraryConfig,
    pub metadata: MetadataConfig,
    pub transcode: TranscodeConfig,
    pub auth: AuthConfig,
    pub zones: ZonesConfig,
    pub update: UpdateConfig,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct ServerConfig {
    /// Default: localhost only; `tailscale serve` proxies to it (§11).
    pub bind: String,
    pub public_url: Option<String>,
    pub data_dir: PathBuf,
    /// Used in the User-Agent of outbound requests (ARCH-005).
    pub contact_url: String,
    /// `auto` (Secure cookies over HTTPS) or `always`.
    pub cookie_secure: String,
}

impl Default for ServerConfig {
    fn default() -> Self {
        ServerConfig {
            bind: "127.0.0.1:8420".into(),
            public_url: None,
            data_dir: default_data_dir(),
            // Release builds point at the repository they were built from.
            contact_url: match option_env!("AUXIOX_UPDATE_REPO") {
                Some(repo) if !repo.is_empty() => format!("https://github.com/{repo}"),
                _ => "https://github.com/auxiox/auxiox".into(),
            },
            cookie_secure: "auto".into(),
        }
    }
}

fn default_data_dir() -> PathBuf {
    dirs::data_dir().map(|d| d.join("Auxiox")).unwrap_or_else(|| PathBuf::from("./auxiox-data"))
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct LibraryConfig {
    pub paths: Vec<PathBuf>,
    pub watch: bool,
    pub full_rescan_interval: String,
    /// Concurrent analysis workers (SCAN-007). Default: CPU cores / 2.
    pub analysis_concurrency: Option<usize>,
}

impl Default for LibraryConfig {
    fn default() -> Self {
        LibraryConfig { paths: vec![], watch: true, full_rescan_interval: "24h".into(), analysis_concurrency: None }
    }
}

/// §3 `[metadata]`. Tokens and keys may also be set in the admin UI (CFG-002), which wins.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct MetadataConfig {
    /// No outbound calls: tags and the HTTP cache only (CR-009).
    pub offline: bool,
    pub musicbrainz_base_url: String,
    pub discogs_token: String,
    /// AcoustID application key; empty uses the key built into release binaries (ADR 0004).
    pub acoustid_api_key: String,
    /// AcoustID user key of the person running the server (ADR 0004).
    pub acoustid_user_key: String,
    pub lastfm_api_key: String,
    pub listenbrainz_enabled: bool,
    /// Sources to switch off (SRC-001): musicbrainz, coverartarchive, discogs, acoustid,
    /// wikipedia, wikidata, commons, lastfm, listenbrainz.
    pub disabled_sources: Vec<String>,
    pub description_language: Vec<String>,
    pub auto_accept_threshold: f64,
    pub review_threshold: f64,
}

impl Default for MetadataConfig {
    fn default() -> Self {
        MetadataConfig {
            offline: false,
            musicbrainz_base_url: "https://musicbrainz.org/ws/2".into(),
            discogs_token: String::new(),
            acoustid_api_key: String::new(),
            acoustid_user_key: String::new(),
            lastfm_api_key: String::new(),
            listenbrainz_enabled: true,
            disabled_sources: vec![],
            description_language: vec!["en".into()],
            auto_accept_threshold: 0.90,
            review_threshold: 0.60,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct TranscodeConfig {
    pub ffmpeg_path: String,
    pub cache_size: String,
}

impl Default for TranscodeConfig {
    fn default() -> Self {
        TranscodeConfig { ffmpeg_path: "ffmpeg".into(), cache_size: "20GB".into() }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct AuthConfig {
    pub trust_tailscale_headers: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct ZonesConfig {
    pub owntone: OwnToneConfig,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct OwnToneConfig {
    pub enabled: bool,
    pub url: String,
}

impl Default for OwnToneConfig {
    fn default() -> Self {
        OwnToneConfig { enabled: false, url: "http://127.0.0.1:3689".into() }
    }
}

/// Self-update from GitHub releases (docs/updates.md).
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct UpdateConfig {
    /// Default: on for release builds, off for development builds.
    pub enabled: bool,
    /// `owner/name`. Release builds from CI carry their repository; set it here otherwise.
    pub repo: Option<String>,
    pub check_on_launch: bool,
    /// Install found updates automatically (and restart). Off: only report them.
    pub auto_install: bool,
    pub check_interval: String,
    pub include_prereleases: bool,
    /// Needed only for private repositories (a fine-grained token with read access to contents).
    pub github_token: Option<String>,
    pub api_base_url: String,
    /// How the server starts the new version after an update.
    pub restart: RestartMode,
}

/// `auto`: re-execute in place (same PID on Linux and macOS; a new process on Windows).
/// `exit`: exit with [`RestartMode::EXIT_CODE`] and let the service manager start the new
/// binary (Windows services run through NSSM or WinSW).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum RestartMode {
    #[default]
    Auto,
    Exit,
}

impl RestartMode {
    /// EX_TEMPFAIL: non-zero, so "restart on failure" policies restart it too.
    pub const EXIT_CODE: i32 = 75;
}

impl Default for UpdateConfig {
    fn default() -> Self {
        UpdateConfig {
            enabled: !cfg!(debug_assertions),
            repo: option_env!("AUXIOX_UPDATE_REPO").filter(|r| !r.is_empty()).map(String::from),
            check_on_launch: true,
            auto_install: true,
            check_interval: "6h".into(),
            include_prereleases: false,
            github_token: None,
            api_base_url: "https://api.github.com".into(),
            restart: RestartMode::Auto,
        }
    }
}

impl Config {
    /// Loads defaults ← TOML file ← environment.
    pub fn load(path: Option<&Path>) -> Result<(Config, Option<PathBuf>), Box<figment::Error>> {
        let file = path.map(Path::to_path_buf).or_else(find_config_file);
        let mut fig = Figment::from(Serialized::defaults(Config::default()));
        if let Some(f) = &file {
            fig = fig.merge(Toml::file_exact(f));
        }
        fig = fig.merge(Env::prefixed("AUXIOX_").split("__").ignore(&["config", "log", "log_format"]));
        let mut cfg: Config = fig.extract().map_err(Box::new)?;
        // Relative paths are relative to the configuration file (or the working directory).
        let base = file.as_deref().and_then(Path::parent).filter(|p| !p.as_os_str().is_empty());
        let resolve = |p: &Path| -> PathBuf {
            let joined = match base {
                Some(b) if p.is_relative() => b.join(p),
                _ => p.to_path_buf(),
            };
            std::path::absolute(&joined).unwrap_or(joined)
        };
        cfg.library.paths = cfg.library.paths.iter().map(|p| resolve(p)).collect();
        cfg.server.data_dir = resolve(&cfg.server.data_dir);
        for (key, value) in [
            ("library.full_rescan_interval", &cfg.library.full_rescan_interval),
            ("update.check_interval", &cfg.update.check_interval),
        ] {
            parse_duration(value).map_err(|e| Box::new(figment::Error::from(format!("{key}: {e}"))))?;
        }
        for name in &cfg.metadata.disabled_sources {
            if source_named(name).is_none() {
                let all: Vec<&str> = Source::ALL.iter().map(|s| s.as_str()).collect();
                let msg = format!("metadata.disabled_sources: unknown source {name:?} (one of {})", all.join(", "));
                return Err(Box::new(figment::Error::from(msg)));
            }
        }
        let m = &cfg.metadata;
        if !(0.0..=1.0).contains(&m.review_threshold)
            || !(0.0..=1.0).contains(&m.auto_accept_threshold)
            || m.review_threshold > m.auto_accept_threshold
        {
            let msg = "metadata: thresholds must be between 0 and 1, review_threshold <= auto_accept_threshold";
            return Err(Box::new(figment::Error::from(msg.to_string())));
        }
        Ok((cfg, file))
    }

    /// Settings of the metadata client (ARCH-005 User-Agent with the contact URL).
    pub fn metadata_settings(&self) -> Settings {
        let m = &self.metadata;
        let secret = |v: &str| Some(v.trim().to_string()).filter(|v| !v.is_empty());
        Settings {
            user_agent: Settings::user_agent_for(&self.server.contact_url),
            offline: m.offline,
            musicbrainz_base_url: m.musicbrainz_base_url.clone(),
            discogs_token: secret(&m.discogs_token),
            acoustid_app_key: secret(&m.acoustid_api_key)
                .or_else(|| option_env!("AUXIOX_ACOUSTID_APP_KEY").and_then(secret)),
            acoustid_user_key: secret(&m.acoustid_user_key),
            lastfm_api_key: secret(&m.lastfm_api_key),
            listenbrainz_enabled: m.listenbrainz_enabled,
            disabled_sources: m.disabled_sources.iter().filter_map(|n| source_named(n)).collect(),
        }
    }

    /// Matching options (§6.4 thresholds, description languages).
    pub fn enrich_options(&self) -> auxiox_enrich::Options {
        let m = &self.metadata;
        let mut languages: Vec<String> =
            m.description_language.iter().map(|l| l.trim().to_lowercase()).filter(|l| !l.is_empty()).collect();
        if languages.is_empty() {
            languages.push("en".into());
        }
        auxiox_enrich::Options {
            auto_accept: m.auto_accept_threshold,
            review: m.review_threshold,
            languages,
            ..Default::default()
        }
    }

    /// Where the metadata client caches responses (SRC-004).
    pub fn http_cache_dir(&self) -> PathBuf {
        self.cache_dir().join("http")
    }

    /// Validated by [`Config::load`].
    pub fn full_rescan_interval(&self) -> Option<Duration> {
        parse_duration(&self.library.full_rescan_interval).ok().flatten()
    }

    /// Validated by [`Config::load`].
    pub fn update_check_interval(&self) -> Option<Duration> {
        parse_duration(&self.update.check_interval).ok().flatten()
    }

    pub fn db_path(&self) -> PathBuf {
        self.server.data_dir.join("auxiox.db")
    }

    pub fn cache_dir(&self) -> PathBuf {
        self.server.data_dir.join("cache")
    }
}

fn source_named(name: &str) -> Option<Source> {
    Source::ALL.iter().copied().find(|s| s.as_str().eq_ignore_ascii_case(name.trim()))
}

/// "24h", "30m", "1h30m", "90s", "7d", "2w"; "", "0" or "off" disables.
fn parse_duration(s: &str) -> Result<Option<Duration>, String> {
    let s = s.trim();
    if s.is_empty() || s == "0" || s.eq_ignore_ascii_case("off") {
        return Ok(None);
    }
    let bad = || format!("{s:?} is not a duration (use e.g. \"30m\", \"6h\", \"1h30m\", \"7d\" or \"off\")");
    let mut total = 0u64;
    let mut rest = s;
    while !rest.is_empty() {
        let digits = rest.find(|c: char| !c.is_ascii_digit()).unwrap_or(rest.len());
        let n: u64 = rest[..digits].parse().map_err(|_| bad())?;
        rest = rest[digits..].trim_start();
        let unit_len = rest.find(|c: char| c.is_ascii_digit() || c.is_whitespace()).unwrap_or(rest.len());
        let secs = match &rest[..unit_len] {
            "s" | "sec" | "secs" | "second" | "seconds" => 1,
            "m" | "min" | "mins" | "minute" | "minutes" => 60,
            "h" | "hr" | "hrs" | "hour" | "hours" => 3600,
            "d" | "day" | "days" => 86_400,
            "w" | "week" | "weeks" => 604_800,
            _ => return Err(bad()),
        };
        total = n.checked_mul(secs).and_then(|v| total.checked_add(v)).ok_or_else(bad)?;
        rest = rest[unit_len..].trim_start();
    }
    Ok((total > 0).then(|| Duration::from_secs(total)))
}

/// `$AUXIOX_CONFIG`, `./auxiox.toml`, then `<config dir>/auxiox/auxiox.toml`.
fn find_config_file() -> Option<PathBuf> {
    if let Ok(p) = std::env::var("AUXIOX_CONFIG") {
        return Some(PathBuf::from(p));
    }
    let local = PathBuf::from("auxiox.toml");
    if local.exists() {
        return Some(local);
    }
    let user = dirs::config_dir()?.join("auxiox").join("auxiox.toml");
    user.exists().then_some(user)
}

#[cfg(test)]
// figment::Jail's closures return figment::Error, which is large; fine in tests.
#[allow(clippy::result_large_err)]
mod tests {
    use super::*;

    /// On Windows "/music" has no drive, so it resolves against the current one.
    fn abs(p: &str) -> PathBuf {
        std::path::absolute(p).unwrap()
    }

    #[test]
    fn defaults_and_spec_example_load() {
        // Jail: no AUXIOX_* variables from other tests or the environment leak in.
        figment::Jail::expect_with(|jail| {
            jail.clear_env();
            jail.create_file(
                "spec.toml",
                r#"
[server]
bind = "127.0.0.1:8420"
data_dir = "/tmp/auxiox-test"
[library]
paths = ["/mnt/music"]
full_rescan_interval = "12h"
[metadata]
offline = true
auto_accept_threshold = 0.95
[zones.owntone]
enabled = false
"#,
            )?;
            let f = jail.directory().join("spec.toml");
            let (c, used) = Config::load(Some(&f)).map_err(|e| e.to_string())?;
            assert_eq!(used.as_deref(), Some(f.as_path()));
            // On Windows "/mnt/music" has no drive and takes the config file's.
            assert_eq!(c.library.paths.len(), 1);
            assert!(
                c.library.paths[0].is_absolute() && c.library.paths[0].ends_with("mnt/music"),
                "{:?}",
                c.library.paths
            );
            assert_eq!(c.full_rescan_interval(), Some(Duration::from_secs(12 * 3600)));
            assert!(c.metadata.offline);
            assert_eq!(c.transcode.ffmpeg_path, "ffmpeg");
            Ok(())
        });
    }

    #[test]
    fn the_example_config_loads() {
        figment::Jail::expect_with(|jail| {
            jail.clear_env();
            jail.create_file("auxiox.toml", include_str!("../../../auxiox.example.toml"))?;
            let (c, _) = Config::load(None).map_err(|e| e.to_string())?;
            assert_eq!(c.server.bind, "127.0.0.1:8420");
            assert_eq!(c.full_rescan_interval(), Some(Duration::from_secs(24 * 3600)));
            assert_eq!(c.update_check_interval(), Some(Duration::from_secs(6 * 3600)));
            assert_eq!(c.update.restart, RestartMode::Auto);
            Ok(())
        });
    }

    #[test]
    fn relative_paths_follow_the_config_file() {
        figment::Jail::expect_with(|jail| {
            jail.clear_env();
            jail.create_dir("etc")?;
            jail.create_file(
                "etc/auxiox.toml",
                "[server]\ndata_dir = \"data\"\n[library]\npaths = [\"music\", \"/abs/music\"]\n",
            )?;
            let (c, _) =
                Config::load(Some(&jail.directory().join("etc").join("auxiox.toml"))).map_err(|e| e.to_string())?;
            let etc = std::path::absolute(jail.directory().join("etc")).unwrap();
            assert_eq!(c.server.data_dir, etc.join("data"));
            assert_eq!(c.library.paths[0], etc.join("music"));
            assert!(c.library.paths[1].is_absolute());
            assert!(c.library.paths[1].ends_with("abs/music"));
            Ok(())
        });
    }

    #[test]
    fn durations() {
        let d = |s| parse_duration(s).unwrap();
        assert_eq!(d("off"), None);
        assert_eq!(d("0"), None);
        assert_eq!(d(""), None);
        assert_eq!(d("90s"), Some(Duration::from_secs(90)));
        assert_eq!(d("30m"), Some(Duration::from_secs(1800)));
        assert_eq!(d("1h30m"), Some(Duration::from_secs(5400)));
        assert_eq!(d("1h 30min"), Some(Duration::from_secs(5400)));
        assert_eq!(d("7d"), Some(Duration::from_secs(7 * 86_400)));
        assert_eq!(d("2 weeks"), Some(Duration::from_secs(14 * 86_400)));
        for bad in ["6", "h", "6x", "-1h", "1.5h", "99999999999999999999h"] {
            assert!(parse_duration(bad).is_err(), "{bad}");
        }
    }

    #[test]
    fn a_bad_duration_is_a_load_error() {
        figment::Jail::expect_with(|jail| {
            jail.clear_env();
            jail.create_file("auxiox.toml", "[update]\ncheck_interval = \"6 hourz\"\n")?;
            let Err(err) = Config::load(None) else { panic!("a bad duration must not load") };
            let err = err.to_string();
            assert!(err.contains("update.check_interval"), "{err}");
            Ok(())
        });
    }

    #[test]
    fn environment_overrides_the_file() {
        figment::Jail::expect_with(|jail| {
            jail.clear_env();
            jail.create_file("auxiox.toml", "[server]\nbind = \"127.0.0.1:1\"\n[library]\npaths = [\"/a\"]\n")?;
            jail.set_env("AUXIOX_SERVER__BIND", "0.0.0.0:8420");
            jail.set_env("AUXIOX_LIBRARY__PATHS", r#"["/music", "/more music"]"#);
            jail.set_env("AUXIOX_UPDATE__ENABLED", "false");
            let (c, file) = Config::load(None).map_err(|e| e.to_string())?;
            assert!(file.is_some());
            assert_eq!(c.server.bind, "0.0.0.0:8420");
            assert_eq!(c.library.paths, vec![abs("/music"), abs("/more music")]);
            assert!(!c.update.enabled);
            Ok(())
        });
    }
}
