//! Persistent job queue (ARCH-002). Jobs are claimed per lane, retried with
//! exponential backoff, and re-queued if the server stops while they run.

use crate::{Db, Result};

#[derive(Debug, Clone)]
pub struct JobRow {
    pub id: String,
    pub kind: String,
    pub lane: String,
    pub payload: String,
    pub priority: i64,
    pub status: String,
    pub attempts: i64,
    pub max_attempts: i64,
    pub progress_done: Option<i64>,
    pub progress_total: Option<i64>,
    pub progress_message: Option<String>,
    pub result: Option<String>,
    pub error: Option<String>,
    pub created_at: i64,
    pub started_at: Option<i64>,
    pub finished_at: Option<i64>,
    pub updated_at: i64,
}

pub struct NewJob<'a> {
    pub id: &'a str,
    pub kind: &'a str,
    pub lane: &'a str,
    pub payload: &'a str,
    pub priority: i64,
    pub max_attempts: i64,
    pub dedupe_key: Option<&'a str>,
    pub run_after: i64,
    pub now: i64,
}

/// Inserts a job. Returns false if a queued job with the same dedupe key exists.
pub async fn enqueue(db: &Db, j: NewJob<'_>) -> Result<bool> {
    let res = sqlx::query!(
        "INSERT OR IGNORE INTO job
            (id, kind, lane, payload, priority, status, attempts, max_attempts, run_after, dedupe_key, created_at, updated_at)
         VALUES (?1, ?2, ?3, ?4, ?5, 'queued', 0, ?6, ?7, ?8, ?9, ?9)",
        j.id,
        j.kind,
        j.lane,
        j.payload,
        j.priority,
        j.max_attempts,
        j.run_after,
        j.dedupe_key,
        j.now,
    )
    .execute(&db.pool)
    .await?;
    Ok(res.rows_affected() == 1)
}

/// Atomically claims the next runnable job in `lane`.
pub async fn claim(db: &Db, lane: &str, now: i64) -> Result<Option<JobRow>> {
    Ok(sqlx::query_as!(
        JobRow,
        r#"UPDATE job SET status = 'running', attempts = attempts + 1, started_at = ?2, updated_at = ?2,
                          error = NULL
           WHERE id = (
               SELECT id FROM job
               WHERE lane = ?1 AND status = 'queued' AND run_after <= ?2
               ORDER BY priority DESC, run_after, created_at
               LIMIT 1)
           RETURNING id AS "id!", kind AS "kind!", lane AS "lane!", payload AS "payload!",
                     priority AS "priority!", status AS "status!", attempts AS "attempts!",
                     max_attempts AS "max_attempts!", progress_done, progress_total, progress_message,
                     result, error, created_at AS "created_at!", started_at, finished_at,
                     updated_at AS "updated_at!""#,
        lane,
        now,
    )
    .fetch_optional(&db.pool)
    .await?)
}

/// The earliest time a queued job in `lane` becomes runnable.
pub async fn next_run_after(db: &Db, lane: &str) -> Result<Option<i64>> {
    Ok(sqlx::query_scalar!(r#"SELECT MIN(run_after) AS "t: i64" FROM job WHERE lane = ?1 AND status = 'queued'"#, lane)
        .fetch_one(&db.pool)
        .await?)
}

pub async fn complete(db: &Db, id: &str, result: Option<&str>, now: i64) -> Result<()> {
    sqlx::query!(
        "UPDATE job SET status = 'done', result = ?2, finished_at = ?3, updated_at = ?3 WHERE id = ?1",
        id,
        result,
        now
    )
    .execute(&db.pool)
    .await?;
    Ok(())
}

/// Records a failure. With `retry_at` the job is re-queued, otherwise it is failed for good.
/// A retry is dropped (status `cancelled`) when an identical job is already queued.
pub async fn fail(db: &Db, id: &str, error: &str, retry_at: Option<i64>, now: i64) -> Result<()> {
    if let Some(at) = retry_at {
        let res = sqlx::query!(
            "UPDATE job SET status = 'queued', error = ?2, run_after = ?3, updated_at = ?4
             WHERE id = ?1 AND (dedupe_key IS NULL OR NOT EXISTS (
                 SELECT 1 FROM job q WHERE q.dedupe_key = job.dedupe_key AND q.status = 'queued'))",
            id,
            error,
            at,
            now
        )
        .execute(&db.pool)
        .await?;
        if res.rows_affected() == 1 {
            return Ok(());
        }
        let msg = format!("{error} (retry superseded by a queued job)");
        sqlx::query!(
            "UPDATE job SET status = 'cancelled', error = ?2, finished_at = ?3, updated_at = ?3 WHERE id = ?1",
            id,
            msg,
            now
        )
        .execute(&db.pool)
        .await?;
        return Ok(());
    }
    sqlx::query!(
        "UPDATE job SET status = 'failed', error = ?2, finished_at = ?3, updated_at = ?3 WHERE id = ?1",
        id,
        error,
        now
    )
    .execute(&db.pool)
    .await?;
    Ok(())
}

pub async fn set_progress(
    db: &Db,
    id: &str,
    done: Option<i64>,
    total: Option<i64>,
    message: Option<&str>,
    now: i64,
) -> Result<()> {
    sqlx::query!(
        "UPDATE job SET progress_done = ?2, progress_total = ?3, progress_message = ?4, updated_at = ?5 WHERE id = ?1",
        id,
        done,
        total,
        message,
        now
    )
    .execute(&db.pool)
    .await?;
    Ok(())
}

/// After a restart, jobs that were running go back to the queue (attempt not counted),
/// unless an identical job is already queued.
pub async fn requeue_interrupted(db: &Db, now: i64) -> Result<u64> {
    let running = sqlx::query_scalar!("SELECT id FROM job WHERE status = 'running' ORDER BY started_at")
        .fetch_all(&db.pool)
        .await?;
    let mut n = 0;
    for id in running {
        let res = sqlx::query!(
            "UPDATE job SET status = 'queued', attempts = MAX(attempts - 1, 0), run_after = ?2, updated_at = ?2
             WHERE id = ?1 AND (dedupe_key IS NULL OR NOT EXISTS (
                 SELECT 1 FROM job q WHERE q.dedupe_key = job.dedupe_key AND q.status = 'queued'))",
            id,
            now
        )
        .execute(&db.pool)
        .await?;
        if res.rows_affected() == 1 {
            n += 1;
        } else {
            sqlx::query!(
                "UPDATE job SET status = 'cancelled', error = 'interrupted; superseded by a queued job',
                        finished_at = ?2, updated_at = ?2 WHERE id = ?1",
                id,
                now
            )
            .execute(&db.pool)
            .await?;
        }
    }
    Ok(n)
}

pub async fn cancel(db: &Db, id: &str, now: i64) -> Result<bool> {
    let res = sqlx::query!(
        "UPDATE job SET status = 'cancelled', finished_at = ?2, updated_at = ?2 WHERE id = ?1 AND status = 'queued'",
        id,
        now
    )
    .execute(&db.pool)
    .await?;
    Ok(res.rows_affected() == 1)
}

pub async fn status(db: &Db, id: &str) -> Result<Option<String>> {
    Ok(sqlx::query_scalar!("SELECT status FROM job WHERE id = ?1", id).fetch_optional(&db.pool).await?)
}

pub async fn get(db: &Db, id: &str) -> Result<Option<JobRow>> {
    Ok(sqlx::query_as!(
        JobRow,
        "SELECT id, kind, lane, payload, priority, status, attempts, max_attempts, progress_done, progress_total,
                progress_message, result, error, created_at, started_at, finished_at, updated_at
         FROM job WHERE id = ?1",
        id
    )
    .fetch_optional(&db.pool)
    .await?)
}

/// Active jobs first, then the most recently finished ones.
pub async fn list_recent(db: &Db, limit: i64) -> Result<Vec<JobRow>> {
    Ok(sqlx::query_as!(
        JobRow,
        "SELECT id, kind, lane, payload, priority, status, attempts, max_attempts, progress_done, progress_total,
                progress_message, result, error, created_at, started_at, finished_at, updated_at
         FROM job
         ORDER BY CASE status WHEN 'running' THEN 0 WHEN 'queued' THEN 1 ELSE 2 END, updated_at DESC
         LIMIT ?1",
        limit
    )
    .fetch_all(&db.pool)
    .await?)
}

/// Deletes finished jobs older than `before`.
pub async fn prune(db: &Db, before: i64) -> Result<u64> {
    let res =
        sqlx::query!("DELETE FROM job WHERE status IN ('done', 'failed', 'cancelled') AND updated_at < ?1", before)
            .execute(&db.pool)
            .await?;
    Ok(res.rows_affected())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn job<'a>(id: &'a str, dedupe: Option<&'a str>, priority: i64) -> NewJob<'a> {
        NewJob {
            id,
            kind: "scan",
            lane: "scan",
            payload: "{}",
            priority,
            max_attempts: 3,
            dedupe_key: dedupe,
            run_after: 0,
            now: 1,
        }
    }

    #[tokio::test]
    async fn dedupe_claim_retry_and_requeue() {
        let db = Db::open_in_memory().await.unwrap();
        assert!(enqueue(&db, job("a", Some("scan:all"), 0)).await.unwrap());
        assert!(!enqueue(&db, job("b", Some("scan:all"), 0)).await.unwrap(), "deduped while queued");
        assert!(enqueue(&db, job("c", None, 10)).await.unwrap());

        // Highest priority first.
        let first = claim(&db, "scan", 5).await.unwrap().unwrap();
        assert_eq!(first.id, "c");
        assert_eq!(first.attempts, 1);

        // A running job does not block a queued follow-up with the same key.
        let a = claim(&db, "scan", 5).await.unwrap().unwrap();
        assert_eq!(a.id, "a");
        assert!(enqueue(&db, job("d", Some("scan:all"), 0)).await.unwrap());

        // A retry while an identical job is queued is superseded.
        fail(&db, "a", "boom", Some(100), 6).await.unwrap();
        assert_eq!(status(&db, "a").await.unwrap().as_deref(), Some("cancelled"));

        // Retry later.
        let d = claim(&db, "scan", 7).await.unwrap().unwrap();
        assert_eq!(d.id, "d");
        fail(&db, "d", "boom", Some(100), 8).await.unwrap();
        assert!(claim(&db, "scan", 9).await.unwrap().is_none(), "d is not runnable before t=100");
        assert_eq!(claim(&db, "scan", 100).await.unwrap().unwrap().id, "d");

        // Restart: running jobs go back to the queue.
        assert_eq!(requeue_interrupted(&db, 200).await.unwrap(), 2);
        complete(&db, "c", None, 201).await.unwrap();
        assert_eq!(status(&db, "c").await.unwrap().as_deref(), Some("done"));
    }
}
