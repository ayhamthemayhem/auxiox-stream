//! Image metadata. Pixels live in the source (file, folder image) and in the cache dir.

use crate::{Db, Result};

#[derive(Debug, Clone)]
pub struct ImageRow {
    pub id: String,
    pub entity_type: String,
    pub entity_id: String,
    pub kind: String,
    pub source: String,
    pub source_ref: String,
    pub hash: Option<String>,
    pub mime: Option<String>,
    pub updated_at: i64,
    /// Remote images (Cover Art Archive, Commons): where to download them.
    pub source_url: Option<String>,
}

pub async fn get(db: &Db, id: &str) -> Result<Option<ImageRow>> {
    Ok(sqlx::query_as!(
        ImageRow,
        "SELECT id, entity_type, entity_id, kind, source, source_ref, hash, mime, updated_at, source_url FROM image WHERE id = ?1",
        id
    )
    .fetch_optional(&db.pool)
    .await?)
}
