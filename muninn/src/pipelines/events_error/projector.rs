use std::collections::HashMap;

use async_trait::async_trait;
use iam_contracts::events::EventError; // ADJUST path
use sqlx::PgConnection;
use uuid::Uuid;

use crate::core::inbox::InboxMessage;
use crate::core::{ProjectError, Projector};
use crate::pipelines::events_error::model::decode_and_validate;

pub struct EventErrorsProjector;

const MAX_ERROR_CHARS: usize = 2000;

#[derive(Clone)]
enum Outcome {
    Written,
    Defer(String),
    Invalid(String),
}

impl Outcome {
    fn into_result(self) -> Result<(), ProjectError> {
        match self {
            Outcome::Written => Ok(()),
            Outcome::Defer(m) => Err(ProjectError::Defer(m)),
            Outcome::Invalid(m) => Err(ProjectError::Invalid(m)),
        }
    }
}

/// Returns one Outcome per item, index-aligned with `items`.
async fn apply_errors(
    conn: &mut PgConnection,
    items: &[EventError],
) -> Result<Vec<Outcome>, sqlx::Error> {
    // 1. Which events exist, and who owns them?
    let ids: Vec<Uuid> = items.iter().map(|e| e.event_id).collect();
    let rows: Vec<(Uuid, Uuid, Uuid)> =
        sqlx::query_as("SELECT event_id, tenant_id, topic_id FROM events WHERE event_id = ANY($1)")
            .bind(&ids)
            .fetch_all(&mut *conn)
            .await?;
    let owners: HashMap<Uuid, (Uuid, Uuid)> =
        rows.into_iter().map(|(e, t, tp)| (e, (t, tp))).collect();

    let mut outcomes = Vec::with_capacity(items.len());
    let mut event_ids = Vec::new();
    let mut errors = Vec::new();

    for ev in items {
        match owners.get(&ev.event_id) {
            None => outcomes.push(Outcome::Defer(format!(
                "event {} not present yet",
                ev.event_id
            ))),
            Some(&(t, tp)) if t != ev.tenant_id || tp != ev.topic_id => {
                outcomes.push(Outcome::Invalid(format!(
                    "event error tenant/topic do not match event {}",
                    ev.event_id
                )))
            }
            Some(_) => {
                outcomes.push(Outcome::Written);
                event_ids.push(ev.event_id);
                errors.push(ev.error.clone());
            }
        }
    }

    if event_ids.is_empty() {
        return Ok(outcomes);
    }

    // 2. Append. Identical lines are collapsed (first arrival wins the
    //    position) and lines already on the row are skipped, so a replay
    //    does not append the same error twice.
    sqlx::query(
        r#"
        WITH input AS (
            SELECT event_id, error, MIN(ord) AS ord
              FROM UNNEST($1::uuid[], $2::text[]) WITH ORDINALITY
                   AS u(event_id, error, ord)
             GROUP BY event_id, error
        ),
        fresh AS (
            SELECT i.event_id,
                   string_agg(i.error, E'\n' ORDER BY i.ord) AS appended
              FROM input i
              JOIN events e ON e.event_id = i.event_id
             WHERE NOT (i.error = ANY(string_to_array(COALESCE(e.error, ''), E'\n')))
             GROUP BY i.event_id
        )
        UPDATE events e
           SET error = CASE WHEN COALESCE(e.error, '') = ''
                            THEN f.appended
                            ELSE e.error || E'\n' || f.appended
                       END
          FROM fresh f
         WHERE e.event_id = f.event_id
        "#,
    )
    .bind(&event_ids)
    .bind(&errors)
    .execute(&mut *conn)
    .await?;

    Ok(outcomes)
}

#[async_trait]
impl Projector for EventErrorsProjector {
    async fn project(
        &self,
        conn: &mut PgConnection,
        msg: &InboxMessage,
    ) -> Result<(), ProjectError> {
        let ev = decode_and_validate(msg)?;
        let mut outcomes = apply_errors(&mut *conn, std::slice::from_ref(&ev)).await?;
        outcomes
            .pop()
            .unwrap_or_else(|| Outcome::Defer("no outcome produced".into()))
            .into_result()
    }

    async fn bulk_project_supported(&self) -> bool {
        true
    }

    async fn project_bulk(
        &self,
        conn: &mut PgConnection,
        msgs: &[InboxMessage],
    ) -> anyhow::Result<Vec<Result<(), ProjectError>>> {
        let mut results: Vec<Result<(), ProjectError>> = Vec::with_capacity(msgs.len());
        let mut positions: Vec<usize> = Vec::with_capacity(msgs.len());
        let mut items: Vec<EventError> = Vec::with_capacity(msgs.len());

        for (i, msg) in msgs.iter().enumerate() {
            match decode_and_validate(msg) {
                Ok(ev) => {
                    results.push(Ok(())); // provisional
                    positions.push(i);
                    items.push(ev);
                }
                Err(e) => results.push(Err(e)),
            }
        }

        if items.is_empty() {
            return Ok(results);
        }

        let outcomes = apply_errors(&mut *conn, &items).await?;
        for (pos, outcome) in positions.into_iter().zip(outcomes) {
            results[pos] = outcome.into_result();
        }
        Ok(results)
    }
}
