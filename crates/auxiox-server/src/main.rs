//! `auxiox`: the server binary (ARCH-001).

mod config;
mod runtime;
mod tools;
mod update;

use std::io::Write;
use std::net::SocketAddr;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

use anyhow::{Context, Result, bail};
use auxiox_api::{ApiConfig, AppState, BoxFuture, CookieSecure, ServerControl, UpdateStatus};
use clap::{Parser, Subcommand};
use tokio::sync::{Notify, broadcast, watch};
use tracing::{info, warn};
use tracing_subscriber::EnvFilter;

use crate::config::Config;
use crate::runtime::Runtime;
use crate::update::Updater;

#[derive(Parser)]
#[command(name = "auxiox", version = update::VERSION, about = "Self-hosted music server")]
struct Cli {
    /// Config file (default: $AUXIOX_CONFIG, ./auxiox.toml, then the user config folder).
    #[arg(long, global = true)]
    config: Option<PathBuf>,
    #[command(subcommand)]
    command: Option<Command>,
}

#[derive(Subcommand)]
enum Command {
    /// Run the server (the default).
    Serve,
    /// Print the OpenAPI 3.1 document.
    Openapi,
    /// Print the version and build target.
    Version,
    /// Check GitHub for a newer release and install it.
    Update {
        /// Only report whether an update is available.
        #[arg(long)]
        check: bool,
    },
    /// Set a new password for a user (reads it from stdin).
    ResetPassword { username: String },
}

fn main() -> Result<()> {
    update::remember_exe();
    // One TLS crypto provider for every outbound HTTPS client (reqwest/rustls). ring is
    // used because it cross-compiles to static musl builds; it lacks post-quantum key
    // exchange, which does not matter for fetching public releases and metadata.
    #[allow(deprecated)]
    let _ = rustls::crypto::ring::default_provider().install_default();
    let cli = Cli::parse();
    match cli.command.unwrap_or(Command::Serve) {
        Command::Openapi => {
            let mut out = std::io::stdout().lock();
            writeln!(out, "{}", auxiox_api::openapi_json())?;
            Ok(())
        }
        Command::Version => {
            let mut out = std::io::stdout().lock();
            writeln!(out, "auxiox {} ({})", update::VERSION, update::TARGET)?;
            Ok(())
        }
        Command::Serve => {
            let (cfg, file) = load(cli.config.as_deref())?;
            tokio_main(serve(cfg, file))
        }
        Command::Update { check } => {
            let (cfg, _) = load(cli.config.as_deref())?;
            tokio_main(update_now(cfg, check))
        }
        Command::ResetPassword { username } => {
            let (cfg, _) = load(cli.config.as_deref())?;
            tokio_main(reset_password(cfg, username))
        }
    }
}

fn load(path: Option<&std::path::Path>) -> Result<(Config, Option<PathBuf>)> {
    init_tracing();
    let (cfg, file) = Config::load(path).context("cannot load configuration")?;
    match &file {
        Some(f) => info!(file = %f.display(), "configuration loaded"),
        None => info!("no config file found; using defaults and AUXIOX_* environment variables"),
    }
    Ok((cfg, file))
}

fn tokio_main<F: Future<Output = Result<()>>>(f: F) -> Result<()> {
    tokio::runtime::Builder::new_multi_thread().enable_all().build()?.block_on(f)
}

/// `AUXIOX_LOG` sets the filter (default `info`); `AUXIOX_LOG_FORMAT=json` for JSON lines.
fn init_tracing() {
    let filter = EnvFilter::try_from_env("AUXIOX_LOG").unwrap_or_else(|_| {
        EnvFilter::new(
            "info,tower_http=warn,sqlx=warn,lofty=error,symphonia_core=off,symphonia_bundle_mp3=warn,\
             symphonia_bundle_flac=warn,symphonia_format_ogg=warn,symphonia_format_isomp4=warn,\
             symphonia_format_riff=warn,symphonia_codec_pcm=warn",
        )
    });
    let json = std::env::var("AUXIOX_LOG_FORMAT").is_ok_and(|v| v.eq_ignore_ascii_case("json"));
    // Colours only on a terminal, not in files or the systemd journal.
    let ansi = std::io::IsTerminal::is_terminal(&std::io::stderr()) && std::env::var_os("NO_COLOR").is_none();
    let builder = tracing_subscriber::fmt().with_env_filter(filter).with_writer(std::io::stderr).with_ansi(ansi);
    let _ = if json { builder.json().try_init() } else { builder.try_init() };
}

struct Control {
    wake: Arc<Notify>,
    updater: Arc<Updater>,
    tools: Arc<tools::Tools>,
}

impl ServerControl for Control {
    fn wake_jobs(&self) {
        self.wake.notify_waiters();
    }
    fn ffmpeg(&self) -> Option<auxiox_api::FfmpegStatus> {
        self.tools.ffmpeg_status()
    }
    fn update_status(&self) -> UpdateStatus {
        self.updater.status()
    }
    fn check_update(&self) -> BoxFuture<UpdateStatus> {
        let u = self.updater.clone();
        Box::pin(async move { u.check().await })
    }
    fn install_update(&self) -> BoxFuture<Result<UpdateStatus, String>> {
        let u = self.updater.clone();
        Box::pin(async move { u.install().await })
    }
}

async fn serve(cfg: Config, config_file: Option<PathBuf>) -> Result<()> {
    info!(version = update::VERSION, target = update::TARGET, "starting auxiox");
    let data_dir = &cfg.server.data_dir;
    std::fs::create_dir_all(data_dir).with_context(|| format!("cannot create data dir {}", data_dir.display()))?;
    std::fs::create_dir_all(cfg.cache_dir())?;

    let (events, _) = broadcast::channel(256);
    let (restart_tx, mut restart_rx) = watch::channel(false);
    let updater = Updater::new(cfg.update.clone(), &cfg.server.contact_url, events.clone(), restart_tx);

    // Update on launch: before anything else starts, so a restart costs nothing.
    if updater.enabled() && cfg.update.check_on_launch && !updater.just_updated() {
        match tokio::time::timeout(Duration::from_secs(15), updater.check()).await {
            Ok(status) if status.update_available && updater.auto_install() => {
                info!(latest = ?status.latest_version, "installing update before starting");
                match tokio::time::timeout(Duration::from_secs(600), updater.install()).await {
                    Ok(Ok(s)) if s.restart_pending => {
                        let err = updater.restart();
                        bail!("cannot restart into the new version: {err}");
                    }
                    Ok(Err(e)) => warn!(error = %e, "update failed; starting the current version"),
                    Err(_) => warn!("update timed out; starting the current version"),
                    _ => {}
                }
            }
            Ok(_) => {}
            Err(_) => warn!("update check timed out"),
        }
    } else if !updater.enabled() {
        info!(reason = ?updater.status().error, "self-update off");
    }

    let db = auxiox_db::Db::open(&cfg.db_path()).await.context("cannot open the database")?;
    info!(path = %cfg.db_path().display(), "database ready");

    // The analysis pass needs ffmpeg for some formats: say now if it is missing.
    let tools = Arc::new(tools::Tools::new(cfg.transcode.ffmpeg_path.clone()));
    tools.check_ffmpeg().await;

    let wake = Arc::new(Notify::new());
    let control = Arc::new(Control { wake: wake.clone(), updater: updater.clone(), tools: tools.clone() });
    let roots: Vec<PathBuf> = cfg.library.paths.clone();
    if roots.is_empty() {
        warn!("no library paths configured; set library.paths in auxiox.toml or AUXIOX_LIBRARY__PATHS");
    }
    if cfg.auth.trust_tailscale_headers {
        warn!(
            "auth.trust_tailscale_headers is not implemented yet (milestone M4); Tailscale identity headers are ignored"
        );
    }
    let api_cfg = ApiConfig {
        cache_dir: cfg.cache_dir(),
        cookie_secure: if cfg.server.cookie_secure.eq_ignore_ascii_case("always") {
            CookieSecure::Always
        } else {
            CookieSecure::Auto
        },
        library_paths: roots.iter().map(|p| p.to_string_lossy().into_owned()).collect(),
        watch: cfg.library.watch,
        config_path: config_file.as_ref().map(|p| p.to_string_lossy().into_owned()),
    };
    // Metadata sources (§6): config settings, then secrets and switches from the admin UI.
    let md_settings = cfg.metadata_settings();
    if md_settings.offline {
        info!("metadata offline mode: no requests to MusicBrainz or the other sources");
    }
    let md = metadata_client(&cfg, md_settings.clone());
    let enricher = auxiox_enrich::Enricher::new(db.clone(), md, cfg.enrich_options());
    let secret_box = auxiox_api::secrets::SecretBox::load_or_create(&data_dir.join("secret.key"))
        .context("cannot open the secret key")?;
    let metadata = Arc::new(auxiox_api::metadata::MetadataState::new(enricher, md_settings, secret_box));
    if let Err(e) = metadata.reload().await {
        warn!(error = %e, "cannot apply the settings stored in the admin UI");
    }
    let state = AppState::new(db.clone(), api_cfg, events, control, metadata);

    let (shutdown_tx, shutdown_rx) = watch::channel(false);
    let rt = Arc::new(Runtime {
        state: state.clone(),
        wake,
        roots: roots.clone(),
        tools,
        analysis_concurrency: cfg
            .library
            .analysis_concurrency
            .unwrap_or_else(|| std::thread::available_parallelism().map(|n| n.get() / 2).unwrap_or(1).max(1)),
        shutdown: shutdown_rx.clone(),
    });
    rt.start();
    runtime::start_schedule(state.clone(), cfg.full_rescan_interval(), shutdown_rx.clone());
    let _watcher = if cfg.library.watch { runtime::start_watcher(state.clone(), roots) } else { None };
    update::start_periodic(updater.clone(), cfg.update_check_interval(), shutdown_rx.clone());

    let listener = tokio::net::TcpListener::bind(&cfg.server.bind)
        .await
        .with_context(|| format!("cannot listen on {}", cfg.server.bind))?;
    info!(address = %cfg.server.bind, "listening");

    let app = auxiox_api::router(state).into_make_service_with_connect_info::<SocketAddr>();
    let mut restart_seen = restart_rx.clone();
    let stop = async move {
        tokio::select! {
            _ = shutdown_signal() => info!("shutting down"),
            _ = restart_seen.wait_for(|r| *r) => info!("restarting into the new version"),
        }
    };
    let (stopped_tx, stopped_rx) = tokio::sync::oneshot::channel::<()>();
    let server = tokio::spawn(async move {
        let res = axum::serve(listener, app)
            .with_graceful_shutdown(async move {
                stop.await;
                let _ = stopped_tx.send(());
            })
            .await;
        if let Err(e) = res {
            warn!(error = %e, "server error");
        }
    });
    let _ = stopped_rx.await;
    // Open WebSockets do not end on their own; give requests a moment, then go.
    let _ = tokio::time::timeout(Duration::from_secs(5), server).await;
    let _ = shutdown_tx.send(true);
    let _ = tokio::time::timeout(Duration::from_secs(5), db.close()).await;

    if *restart_rx.borrow_and_update() {
        let err = updater.restart();
        bail!("cannot restart into the new version: {err}");
    }
    Ok(())
}

fn metadata_client(cfg: &Config, settings: auxiox_metadata::Settings) -> auxiox_metadata::Metadata {
    #[cfg(feature = "fixture-world")]
    if std::env::var_os("AUXIOX_FIXTURE_WORLD").is_some_and(|v| v == "1") {
        warn!("test build: metadata comes from the built-in fixture world, not the internet");
        let world = Arc::new(auxiox_fixtures::world::WorldTransport::fixtures());
        return auxiox_metadata::Metadata::new(settings, Some(cfg.http_cache_dir()), world);
    }
    auxiox_metadata::Metadata::live(settings, Some(cfg.http_cache_dir()))
}

async fn shutdown_signal() {
    #[cfg(unix)]
    {
        let mut term = match tokio::signal::unix::signal(tokio::signal::unix::SignalKind::terminate()) {
            Ok(s) => s,
            Err(_) => {
                let _ = tokio::signal::ctrl_c().await;
                return;
            }
        };
        tokio::select! {
            _ = tokio::signal::ctrl_c() => {}
            _ = term.recv() => {}
        }
    }
    #[cfg(not(unix))]
    {
        let _ = tokio::signal::ctrl_c().await;
    }
}

async fn update_now(cfg: Config, check_only: bool) -> Result<()> {
    let (events, _) = broadcast::channel(4);
    let (restart_tx, _restart_rx) = watch::channel(false);
    let updater = Updater::new(cfg.update.clone(), &cfg.server.contact_url, events, restart_tx);
    if !updater.enabled() {
        bail!("{}", updater.status().error.unwrap_or_default());
    }
    let status = updater.check().await;
    let mut out = std::io::stdout().lock();
    if let Some(e) = &status.error {
        bail!("{e}");
    }
    if !status.update_available {
        writeln!(out, "auxiox {} is up to date", update::VERSION)?;
        return Ok(());
    }
    let latest = status.latest_version.clone().unwrap_or_default();
    if check_only {
        writeln!(out, "update available: {} -> {latest}", update::VERSION)?;
        return Ok(());
    }
    writeln!(out, "installing {latest}…")?;
    updater.install().await.map_err(anyhow::Error::msg)?;
    writeln!(out, "installed auxiox {latest}; restart the server to use it")?;
    Ok(())
}

async fn reset_password(cfg: Config, username: String) -> Result<()> {
    let db = auxiox_db::Db::open(&cfg.db_path()).await?;
    let user = auxiox_db::users::by_username(&db, &username).await?.with_context(|| format!("no user {username}"))?;
    let mut line = String::new();
    {
        let mut err = std::io::stderr().lock();
        write!(err, "New password for {username}: ")?;
        err.flush()?;
    }
    std::io::stdin().read_line(&mut line)?;
    let password = line.trim_end_matches(['\r', '\n']).to_string();
    if password.chars().count() < 8 {
        bail!("the password must have at least 8 characters");
    }
    let hash = auxiox_api::auth::hash_password(password).await.map_err(|e| anyhow::anyhow!("{e:?}"))?;
    auxiox_db::users::update(&db, &user.id, None, None, Some(&hash), auxiox_core::time::now_ms()).await?;
    db.close().await;
    info!(username, "password changed");
    Ok(())
}
