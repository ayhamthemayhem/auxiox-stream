//! Small key/value store for server state.

use crate::{Db, Result};

pub const LAST_FULL_SCAN: &str = "last_full_scan";

pub async fn get(db: &Db, key: &str) -> Result<Option<String>> {
    Ok(sqlx::query_scalar!("SELECT value FROM kv WHERE key = ?1", key).fetch_optional(&db.pool).await?)
}

pub async fn set(db: &Db, key: &str, value: &str) -> Result<()> {
    sqlx::query!(
        "INSERT INTO kv (key, value) VALUES (?1, ?2) ON CONFLICT (key) DO UPDATE SET value = excluded.value",
        key,
        value
    )
    .execute(&db.pool)
    .await?;
    Ok(())
}
