//! Users, devices and session tokens (§7).

use crate::{Db, Result};

#[derive(Debug, Clone)]
pub struct UserRow {
    pub id: String,
    pub username: String,
    pub display_name: String,
    pub password_hash: String,
    pub role: String,
    pub created_at: i64,
}

#[derive(Debug, Clone)]
pub struct DeviceRow {
    pub id: String,
    pub name: String,
    pub user_agent: Option<String>,
    pub last_ip: Option<String>,
    pub created_at: i64,
    pub last_seen_at: i64,
}

/// The identity behind a valid session token.
#[derive(Debug, Clone)]
pub struct SessionRow {
    pub user_id: String,
    pub username: String,
    pub display_name: String,
    pub role: String,
    pub device_id: String,
    pub csrf_token: String,
    pub last_seen_at: i64,
}

pub struct NewUser<'a> {
    pub id: &'a str,
    pub username: &'a str,
    pub display_name: &'a str,
    pub password_hash: &'a str,
    pub role: &'a str,
    pub now: i64,
}

pub async fn count(db: &Db) -> Result<i64> {
    Ok(sqlx::query_scalar!(r#"SELECT COUNT(*) AS "n!: i64" FROM user"#).fetch_one(&db.pool).await?)
}

pub async fn create(db: &Db, u: NewUser<'_>) -> Result<()> {
    sqlx::query!(
        "INSERT INTO user (id, username, display_name, password_hash, role, created_at, updated_at)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?6)",
        u.id,
        u.username,
        u.display_name,
        u.password_hash,
        u.role,
        u.now,
    )
    .execute(&db.pool)
    .await?;
    Ok(())
}

/// Creates the first admin only if no user exists yet; returns false if one does.
pub async fn create_first_admin(db: &Db, u: NewUser<'_>) -> Result<bool> {
    let res = sqlx::query!(
        "INSERT INTO user (id, username, display_name, password_hash, role, created_at, updated_at)
         SELECT ?1, ?2, ?3, ?4, 'admin', ?5, ?5
         WHERE NOT EXISTS (SELECT 1 FROM user)",
        u.id,
        u.username,
        u.display_name,
        u.password_hash,
        u.now,
    )
    .execute(&db.pool)
    .await?;
    Ok(res.rows_affected() == 1)
}

pub async fn by_username(db: &Db, username: &str) -> Result<Option<UserRow>> {
    Ok(sqlx::query_as!(
        UserRow,
        "SELECT id, username, display_name, password_hash, role, created_at FROM user WHERE username = ?1",
        username
    )
    .fetch_optional(&db.pool)
    .await?)
}

pub async fn by_id(db: &Db, id: &str) -> Result<Option<UserRow>> {
    Ok(sqlx::query_as!(
        UserRow,
        "SELECT id, username, display_name, password_hash, role, created_at FROM user WHERE id = ?1",
        id
    )
    .fetch_optional(&db.pool)
    .await?)
}

pub async fn list(db: &Db) -> Result<Vec<UserRow>> {
    Ok(sqlx::query_as!(
        UserRow,
        "SELECT id, username, display_name, password_hash, role, created_at FROM user ORDER BY username"
    )
    .fetch_all(&db.pool)
    .await?)
}

pub async fn count_admins(db: &Db) -> Result<i64> {
    Ok(sqlx::query_scalar!(r#"SELECT COUNT(*) AS "n!: i64" FROM user WHERE role = 'admin'"#)
        .fetch_one(&db.pool)
        .await?)
}

pub async fn delete(db: &Db, id: &str) -> Result<bool> {
    let res = sqlx::query!("DELETE FROM user WHERE id = ?1", id).execute(&db.pool).await?;
    Ok(res.rows_affected() == 1)
}

pub async fn update(
    db: &Db,
    id: &str,
    display_name: Option<&str>,
    role: Option<&str>,
    password_hash: Option<&str>,
    now: i64,
) -> Result<bool> {
    let res = sqlx::query!(
        "UPDATE user SET
            display_name = COALESCE(?2, display_name),
            role = COALESCE(?3, role),
            password_hash = COALESCE(?4, password_hash),
            updated_at = ?5
         WHERE id = ?1",
        id,
        display_name,
        role,
        password_hash,
        now,
    )
    .execute(&db.pool)
    .await?;
    Ok(res.rows_affected() == 1)
}

/// Creates a device and its first session token in one transaction.
#[allow(clippy::too_many_arguments)]
pub async fn create_session(
    db: &Db,
    user_id: &str,
    device_id: &str,
    device_name: &str,
    user_agent: Option<&str>,
    ip: Option<&str>,
    token_id: &str,
    token_hash: &[u8],
    csrf_token: &str,
    now: i64,
    expires_at: i64,
) -> Result<()> {
    let mut tx = db.begin().await?;
    sqlx::query!(
        "INSERT INTO device (id, user_id, name, user_agent, last_ip, created_at, last_seen_at)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?6)",
        device_id,
        user_id,
        device_name,
        user_agent,
        ip,
        now,
    )
    .execute(&mut *tx)
    .await?;
    sqlx::query!(
        "INSERT INTO session_token (id, device_id, token_hash, csrf_token, created_at, expires_at)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
        token_id,
        device_id,
        token_hash,
        csrf_token,
        now,
        expires_at,
    )
    .execute(&mut *tx)
    .await?;
    tx.commit().await?;
    Ok(())
}

pub async fn session_by_token_hash(db: &Db, token_hash: &[u8], now: i64) -> Result<Option<SessionRow>> {
    Ok(sqlx::query_as!(
        SessionRow,
        r#"SELECT u.id AS "user_id!", u.username AS "username!", u.display_name AS "display_name!",
                  u.role AS "role!", d.id AS "device_id!", s.csrf_token AS "csrf_token!",
                  d.last_seen_at AS "last_seen_at!"
           FROM session_token s
           JOIN device d ON d.id = s.device_id
           JOIN user u ON u.id = d.user_id
           WHERE s.token_hash = ?1 AND s.expires_at > ?2"#,
        token_hash,
        now,
    )
    .fetch_optional(&db.pool)
    .await?)
}

pub async fn touch_device(db: &Db, device_id: &str, ip: Option<&str>, now: i64) -> Result<()> {
    sqlx::query!(
        "UPDATE device SET last_seen_at = ?2, last_ip = COALESCE(?3, last_ip) WHERE id = ?1",
        device_id,
        now,
        ip,
    )
    .execute(&db.pool)
    .await?;
    Ok(())
}

pub async fn delete_session(db: &Db, token_hash: &[u8]) -> Result<()> {
    // Logging out ends the device too: a device without tokens is meaningless.
    sqlx::query!(
        "DELETE FROM device WHERE id = (SELECT device_id FROM session_token WHERE token_hash = ?1)",
        token_hash
    )
    .execute(&db.pool)
    .await?;
    Ok(())
}

pub async fn list_devices(db: &Db, user_id: &str) -> Result<Vec<DeviceRow>> {
    Ok(sqlx::query_as!(
        DeviceRow,
        "SELECT id, name, user_agent, last_ip, created_at, last_seen_at
         FROM device WHERE user_id = ?1 ORDER BY last_seen_at DESC",
        user_id
    )
    .fetch_all(&db.pool)
    .await?)
}

pub async fn delete_device(db: &Db, user_id: &str, device_id: &str) -> Result<bool> {
    let res =
        sqlx::query!("DELETE FROM device WHERE id = ?1 AND user_id = ?2", device_id, user_id).execute(&db.pool).await?;
    Ok(res.rows_affected() == 1)
}

pub async fn rename_device(db: &Db, user_id: &str, device_id: &str, name: &str) -> Result<bool> {
    let res = sqlx::query!("UPDATE device SET name = ?3 WHERE id = ?1 AND user_id = ?2", device_id, user_id, name)
        .execute(&db.pool)
        .await?;
    Ok(res.rows_affected() == 1)
}

pub async fn prune_expired_sessions(db: &Db, now: i64) -> Result<u64> {
    let res = sqlx::query!(
        "DELETE FROM device WHERE id IN (
            SELECT d.id FROM device d
            WHERE NOT EXISTS (SELECT 1 FROM session_token s WHERE s.device_id = d.id AND s.expires_at > ?1))",
        now
    )
    .execute(&db.pool)
    .await?;
    Ok(res.rows_affected())
}
