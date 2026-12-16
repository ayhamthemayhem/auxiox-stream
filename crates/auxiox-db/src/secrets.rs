//! Encrypted secrets set in the admin UI (CFG-002). Encryption happens in the server; this
//! module only stores the nonce and ciphertext.

use crate::{Db, Result};

pub struct SecretRow {
    pub name: String,
    pub nonce: Vec<u8>,
    pub ciphertext: Vec<u8>,
    pub updated_at: i64,
}

pub async fn all(db: &Db) -> Result<Vec<SecretRow>> {
    Ok(sqlx::query_as!(SecretRow, "SELECT name, nonce, ciphertext, updated_at FROM secret ORDER BY name")
        .fetch_all(&db.pool)
        .await?)
}

pub async fn set(db: &Db, name: &str, nonce: &[u8], ciphertext: &[u8], now: i64) -> Result<()> {
    sqlx::query!(
        "INSERT INTO secret (name, nonce, ciphertext, updated_at) VALUES (?1, ?2, ?3, ?4)
         ON CONFLICT (name) DO UPDATE SET nonce = excluded.nonce, ciphertext = excluded.ciphertext,
             updated_at = excluded.updated_at",
        name,
        nonce,
        ciphertext,
        now
    )
    .execute(&db.pool)
    .await?;
    Ok(())
}

pub async fn delete(db: &Db, name: &str) -> Result<bool> {
    let res = sqlx::query!("DELETE FROM secret WHERE name = ?1", name).execute(&db.pool).await?;
    Ok(res.rows_affected() == 1)
}
