//! SQLite storage for Auxiox: connection setup (WAL), migrations and all queries.
//!
//! Every query uses sqlx's compile-time checked macros. Builds use the committed
//! `.sqlx/` cache (`SQLX_OFFLINE=true`); after changing a query, run
//! `scripts/sqlx-prepare.sh` to refresh it (see docs/development.md).

pub mod browse;
pub mod credits;
pub mod files;
pub mod images;
pub mod jobs;
pub mod kv;
pub mod library;
pub mod matching;
pub mod merge;
pub mod metadata;
pub mod pages;
pub mod playlists;
pub mod search;
pub mod secrets;
pub mod users;

use std::path::{Path, PathBuf};
use std::str::FromStr;
use std::time::Duration;

use sqlx::sqlite::{SqliteConnectOptions, SqliteJournalMode, SqlitePoolOptions, SqliteSynchronous};
pub use sqlx::{Sqlite, SqlitePool, Transaction};

#[derive(Debug, thiserror::Error)]
pub enum DbError {
    #[error(transparent)]
    Sqlx(#[from] sqlx::Error),
    #[error(transparent)]
    Migrate(#[from] sqlx::migrate::MigrateError),
    #[error(transparent)]
    Json(#[from] serde_json::Error),
}

pub type Result<T, E = DbError> = std::result::Result<T, E>;

impl DbError {
    pub fn is_unique_violation(&self) -> bool {
        matches!(self, DbError::Sqlx(sqlx::Error::Database(e)) if e.is_unique_violation())
    }
}

pub type Tx = Transaction<'static, Sqlite>;

/// Handle to the database. Cheap to clone.
#[derive(Clone, Debug)]
pub struct Db {
    pub pool: SqlitePool,
}

impl Db {
    /// Open (creating if needed) the database file and run pending migrations.
    pub async fn open(path: &Path) -> Result<Self> {
        let opts = SqliteConnectOptions::new()
            .filename(path)
            .create_if_missing(true)
            .journal_mode(SqliteJournalMode::Wal)
            .synchronous(SqliteSynchronous::Normal)
            .foreign_keys(true)
            .busy_timeout(Duration::from_secs(30))
            .pragma("temp_store", "memory")
            .pragma("cache_size", "-32000");
        Self::connect(opts, 8, Some(path)).await
    }

    /// A private in-memory database (tests).
    pub async fn open_in_memory() -> Result<Self> {
        let opts = SqliteConnectOptions::from_str("sqlite::memory:")?.foreign_keys(true);
        // One connection: every in-memory connection would otherwise be its own database.
        Self::connect(opts, 1, None).await
    }

    async fn connect(opts: SqliteConnectOptions, max: u32, file: Option<&Path>) -> Result<Self> {
        let pool = SqlitePoolOptions::new().max_connections(max).min_connections(1).connect_with(opts).await?;
        let migrator = sqlx::migrate!("./migrations");
        if let Some(file) = file
            && let Some(backup) = backup_before_migrations(&pool, &migrator, file).await?
        {
            tracing::info!(backup = %backup.display(), "database backed up before schema migration");
        }
        migrator.run(&pool).await?;
        let db = Db { pool };
        library::seed_never_split(&db).await?;
        Ok(db)
    }

    pub async fn begin(&self) -> Result<Tx> {
        Ok(self.pool.begin().await?)
    }

    /// Checkpoint the WAL and optimise; called on shutdown.
    pub async fn close(&self) {
        let _ = sqlx::query("PRAGMA optimize").execute(&self.pool).await;
        self.pool.close().await;
    }
}

/// Copies an existing database before it gets new migrations, because an older release
/// cannot open a database migrated by a newer one: after a bad self-update, putting the
/// old binary back needs this copy (docs/updates.md). One copy per schema version.
async fn backup_before_migrations(
    pool: &SqlitePool,
    migrator: &sqlx::migrate::Migrator,
    file: &Path,
) -> Result<Option<PathBuf>> {
    let has_table: Option<i64> =
        sqlx::query_scalar("SELECT 1 FROM sqlite_master WHERE type = 'table' AND name = '_sqlx_migrations'")
            .fetch_optional(pool)
            .await?;
    if has_table.is_none() {
        return Ok(None);
    }
    let applied: Vec<i64> =
        sqlx::query_scalar("SELECT version FROM _sqlx_migrations WHERE success = 1").fetch_all(pool).await?;
    let Some(&schema) = applied.iter().max() else {
        return Ok(None);
    };
    if migrator.iter().all(|m| applied.contains(&m.version)) {
        return Ok(None);
    }
    let name = file.file_stem().and_then(|s| s.to_str()).unwrap_or("auxiox");
    let backup = file.with_file_name(format!("{name}-schema-{schema}.backup.db"));
    if backup.exists() {
        std::fs::remove_file(&backup).map_err(sqlx::Error::Io)?;
    }
    sqlx::query("VACUUM INTO ?1").bind(backup.to_string_lossy().into_owned()).execute(pool).await?;
    Ok(Some(backup))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn backs_up_before_new_migrations() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("auxiox.db");
        let db = Db::open(&file).await.unwrap();
        let migrator = sqlx::migrate!("./migrations");
        // Up to date: nothing to back up.
        assert!(backup_before_migrations(&db.pool, &migrator, &file).await.unwrap().is_none());

        // Make every migration look pending on a database at schema 0.
        sqlx::query("DELETE FROM _sqlx_migrations").execute(&db.pool).await.unwrap();
        sqlx::query(
            "INSERT INTO _sqlx_migrations (version, description, success, checksum, execution_time)
             VALUES (0, 'older', 1, x'00', 0)",
        )
        .execute(&db.pool)
        .await
        .unwrap();
        let backup = backup_before_migrations(&db.pool, &migrator, &file).await.unwrap().expect("a backup");
        assert_eq!(backup, dir.path().join("auxiox-schema-0.backup.db"));

        // The copy is a complete database.
        let copy = SqlitePoolOptions::new()
            .connect_with(SqliteConnectOptions::new().filename(&backup).read_only(true))
            .await
            .unwrap();
        let tables: i64 = sqlx::query_scalar("SELECT count(*) FROM sqlite_master WHERE name = 'audio_file'")
            .fetch_one(&copy)
            .await
            .unwrap();
        assert_eq!(tables, 1);
        copy.close().await;

        // Running again replaces the copy instead of failing.
        backup_before_migrations(&db.pool, &migrator, &file).await.unwrap().expect("a second backup");
        db.close().await;
    }
}
