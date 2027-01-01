use std::time::Duration;

use super::model::{InboxMessage, NewInboxMessage};
use super::store::InboxStore;
use crate::core::inbox::model::FailureUpdate;
use crate::error::{Error, Result};
use async_trait::async_trait;
use chrono::{DateTime, Utc};
use sqlx::{PgConnection, PgPool};
use std::collections::HashSet;

#[derive(Debug, Clone)]
pub struct PgInboxStore {
    pool: PgPool,
}

impl PgInboxStore {
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }
}

#[async_trait]
impl InboxStore for PgInboxStore {
    async fn insert_batch(&self, messages: &[NewInboxMessage]) -> Result<u64> {
        if messages.is_empty() {
            return Ok(0);
        }

        // One Vec per column. UNNEST zips them back into rows, in order.
        let n = messages.len();
        let mut source = Vec::with_capacity(n);
        let mut stream_name = Vec::with_capacity(n);
        let mut queue_message_id = Vec::with_capacity(n);
        let mut message_type = Vec::with_capacity(n);
        let mut schema_version: Vec<Option<i32>> = Vec::with_capacity(n);
        let mut payload: Vec<Option<serde_json::Value>> = Vec::with_capacity(n);
        let mut raw_payload: Vec<Option<Vec<u8>>> = Vec::with_capacity(n);
        let mut status = Vec::with_capacity(n);
        let mut last_error: Vec<Option<String>> = Vec::with_capacity(n);

        for m in messages {
            source.push(m.source.as_str());
            stream_name.push(m.stream_name.as_str());
            queue_message_id.push(m.queue_message_id.as_str());
            message_type.push(m.message_type.as_str());
            schema_version.push(m.schema_version);
            payload.push(m.payload.clone());
            raw_payload.push(m.raw_payload.clone());
            status.push(m.status.as_str());
            last_error.push(m.last_error.clone());
        }

        // A single statement is atomic, so no explicit transaction is needed.
        let res = sqlx::query(
            r#"
        INSERT INTO inbox_messages (
            source, stream_name, queue_message_id, message_type,
            schema_version, payload, raw_payload, status, last_error
        )
        SELECT * FROM UNNEST(
            $1::text[],  $2::text[],  $3::text[], $4::text[],
            $5::int4[],  $6::jsonb[], $7::bytea[], $8::text[],
            $9::text[]
        )
        ON CONFLICT (stream_name, queue_message_id) DO NOTHING
        "#,
        )
        .bind(&source)
        .bind(&stream_name)
        .bind(&queue_message_id)
        .bind(&message_type)
        .bind(&schema_version)
        .bind(&payload)
        .bind(&raw_payload)
        .bind(&status)
        .bind(&last_error)
        .execute(&self.pool)
        .await?;

        Ok(res.rows_affected())
    }
    async fn claim_batch(
        &self,
        source: &str,
        worker_id: &str,
        limit: i64,
        lease: Duration,
    ) -> Result<Vec<InboxMessage>> {
        let mut rows: Vec<InboxMessage> = sqlx::query_as(
            r#"
            UPDATE inbox_messages
               SET status       = 'processing',
                   locked_by    = $2,
                   locked_until = NOW() + make_interval(secs => $3)
             WHERE id IN (
                   SELECT id
                     FROM inbox_messages
                    WHERE source = $1
                      AND status = 'pending'
                      AND available_at <= NOW()
                    ORDER BY available_at, id
                    LIMIT $4
                      FOR UPDATE SKIP LOCKED
             )
            RETURNING id, source, stream_name, queue_message_id, message_type,
                      schema_version, payload, attempts, deferrals, received_at
            "#,
        )
        .bind(source)
        .bind(worker_id)
        .bind(lease.as_secs_f64())
        .bind(limit)
        .fetch_all(&self.pool)
        .await?;

        // RETURNING order is not guaranteed.
        rows.sort_by_key(|r| r.id);
        Ok(rows)
    }

    async fn apply_failures(&self, updates: &[FailureUpdate]) -> Result<u64> {
        if updates.is_empty() {
            return Ok(0);
        }
        let ids: Vec<i64> = updates.iter().map(|u| u.id).collect();
        let statuses: Vec<&str> = updates.iter().map(|u| u.status).collect();
        let attempts: Vec<i32> = updates.iter().map(|u| u.attempts_inc).collect();
        let deferrals: Vec<i32> = updates.iter().map(|u| u.deferrals_inc).collect();
        let available: Vec<Option<DateTime<Utc>>> =
            updates.iter().map(|u| u.available_at).collect();
        let errors: Vec<&str> = updates.iter().map(|u| u.error.as_str()).collect();

        let res = sqlx::query(
            r#"
        UPDATE inbox_messages AS m
           SET status       = u.status,
               attempts     = m.attempts + u.attempts_inc,
               deferrals    = m.deferrals + u.deferrals_inc,
               available_at = COALESCE(u.available_at, m.available_at),
               last_error   = u.error,
               processed_at = CASE WHEN u.status = 'pending'
                                   THEN m.processed_at ELSE NOW() END,
               locked_by    = NULL,
               locked_until = NULL
          FROM UNNEST($1::int8[], $2::text[], $3::int4[],
                      $4::int4[], $5::timestamptz[], $6::text[])
               AS u(id, status, attempts_inc, deferrals_inc, available_at, error)
         WHERE m.id = u.id AND m.status = 'processing'
        "#,
        )
        .bind(&ids)
        .bind(&statuses)
        .bind(&attempts)
        .bind(&deferrals)
        .bind(&available)
        .bind(&errors)
        .execute(&self.pool)
        .await?;

        Ok(res.rows_affected())
    }

    async fn schedule_retry(
        &self,
        id: i64,
        error: &str,
        available_at: DateTime<Utc>,
    ) -> Result<()> {
        sqlx::query(
            r#"
            UPDATE inbox_messages
               SET status = 'pending', attempts = attempts + 1,
                   available_at = $2, last_error = $3,
                   locked_by = NULL, locked_until = NULL
             WHERE id = $1 AND status = 'processing'
            "#,
        )
        .bind(id)
        .bind(available_at)
        .bind(error)
        .execute(&self.pool)
        .await?;
        Ok(())
    }

    async fn defer(&self, id: i64, reason: &str, available_at: DateTime<Utc>) -> Result<()> {
        sqlx::query(
            r#"
            UPDATE inbox_messages
               SET status = 'pending', deferrals = deferrals + 1,
                   available_at = $2, last_error = $3,
                   locked_by = NULL, locked_until = NULL
             WHERE id = $1 AND status = 'processing'
            "#,
        )
        .bind(id)
        .bind(available_at)
        .bind(reason)
        .execute(&self.pool)
        .await?;
        Ok(())
    }

    async fn mark_failed(&self, id: i64, error: &str) -> Result<()> {
        self.finish(id, "failed", error).await
    }

    async fn mark_quarantined(&self, id: i64, error: &str) -> Result<()> {
        self.finish(id, "quarantined", error).await
    }

    async fn reap_stale(&self, max_attempts: i32) -> Result<u64> {
        let res = sqlx::query(
            r#"
            UPDATE inbox_messages
               SET attempts     = attempts + 1,
                   status       = CASE WHEN attempts + 1 >= $1
                                       THEN 'failed' ELSE 'pending' END,
                   last_error   = 'lease expired',
                   locked_by    = NULL,
                   locked_until = NULL
             WHERE status = 'processing' AND locked_until < NOW()
            "#,
        )
        .bind(max_attempts)
        .execute(&self.pool)
        .await?;
        Ok(res.rows_affected())
    }
}

impl PgInboxStore {
    async fn finish(&self, id: i64, status: &str, error: &str) -> Result<()> {
        sqlx::query(
            r#"
            UPDATE inbox_messages
               SET status = $2, last_error = $3, processed_at = NOW(),
                   locked_by = NULL, locked_until = NULL
             WHERE id = $1 AND status = 'processing'
            "#,
        )
        .bind(id)
        .bind(status)
        .bind(error)
        .execute(&self.pool)
        .await?;
        Ok(())
    }
}

/// Mark a row processed INSIDE the caller's transaction, so the business
/// write and the inbox completion commit (or roll back) together.
///
/// Fails with `LeaseLost` if the lease expired and the row was reclaimed.
/// The caller then rolls back, and the new owner processes it. Business
/// writes are idempotent, so this is safe.
pub async fn mark_processed_tx(conn: &mut PgConnection, id: i64) -> Result<()> {
    let res = sqlx::query(
        r#"
        UPDATE inbox_messages
           SET status = 'processed', processed_at = NOW(),
               locked_by = NULL, locked_until = NULL
         WHERE id = $1 AND status = 'processing'
        "#,
    )
    .bind(id)
    .execute(conn)
    .await?;

    if res.rows_affected() == 0 {
        return Err(Error::LeaseLost(id));
    }
    Ok(())
}

/// Bulk version of `mark_processed_tx`. Marks every id that is still
/// `processing` as processed, inside the caller's transaction, and returns
/// the set of ids that were actually updated.
///
/// Ids missing from the returned set had their lease lost (expired and
/// reclaimed). The caller decides what to do with them; this does not
/// fail the batch.
pub async fn mark_processed_bulk_tx(conn: &mut PgConnection, ids: &[i64]) -> Result<HashSet<i64>> {
    if ids.is_empty() {
        return Ok(HashSet::new());
    }

    let updated: Vec<i64> = sqlx::query_scalar(
        r#"
        UPDATE inbox_messages
           SET status = 'processed', processed_at = NOW(),
               locked_by = NULL, locked_until = NULL
         WHERE id = ANY($1) AND status = 'processing'
        RETURNING id
        "#,
    )
    .bind(ids)
    .fetch_all(&mut *conn)
    .await?;

    Ok(updated.into_iter().collect())
}
