use std::collections::{HashMap, HashSet};

use async_trait::async_trait;
use iam_contracts::destination_delivery::DeliveryOutcome;
use sqlx::PgConnection;
use uuid::Uuid;

use super::model;
use crate::core::inbox::InboxMessage;
use crate::core::{ProjectError, Projector};

pub struct DeliveryOutcomesProjector;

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

fn decode_and_validate(msg: &InboxMessage) -> Result<DeliveryOutcome, ProjectError> {
    let payload = msg
        .payload
        .as_ref()
        .ok_or_else(|| ProjectError::Invalid("inbox row has no payload".into()))?;

    let o: DeliveryOutcome = serde_json::from_value(payload.clone())?;
    model::validate(&o).map_err(ProjectError::Invalid)?;

    // chk_attempt_number would raise a DB error and sink the whole batch,
    // so reject it per-row here.
    if o.attempt == 0 || o.attempt > u64::MAX as u64 {
        return Err(ProjectError::Invalid(format!(
            "attempt {} out of range for delivery {}",
            o.attempt, o.delivery_id
        )));
    }

    // TODO: tenant isolation. Compare msg.stream_name with your stream
    // helper for delivery outcomes, like the events projectors do.
    Ok(o)
}

/// One logical write for N outcomes. `items` must be unique by attempt_id.
/// Returns an outcome per attempt_id.
async fn apply_outcomes(
    conn: &mut PgConnection,
    items: &[DeliveryOutcome],
) -> Result<HashMap<Uuid, Outcome>, sqlx::Error> {
    let mut out: HashMap<Uuid, Outcome> = HashMap::with_capacity(items.len());

    // 1. The delivery must exist and agree with the outcome's identity.
    let delivery_ids: Vec<Uuid> = items.iter().map(|o| o.delivery_id).collect();
    let rows: Vec<(Uuid, Uuid, Uuid, Uuid, Uuid)> = sqlx::query_as(
        r#"
        SELECT delivery_id, tenant_id, event_id, topic_id, destination_id
          FROM deliveries
         WHERE delivery_id = ANY($1)
        "#,
    )
    .bind(&delivery_ids)
    .fetch_all(&mut *conn)
    .await?;
    let known: HashMap<Uuid, (Uuid, Uuid, Uuid, Uuid)> = rows
        .into_iter()
        .map(|(d, t, e, tp, x)| (d, (t, e, tp, x)))
        .collect();

    let mut live: Vec<&DeliveryOutcome> = Vec::with_capacity(items.len());
    for o in items {
        match known.get(&o.delivery_id) {
            None => {
                out.insert(
                    o.attempt_id,
                    Outcome::Defer(format!("delivery {} not present yet", o.delivery_id)),
                );
            }
            Some(&(t, e, tp, x))
                if t != o.tenant_id
                    || e != o.event_id
                    || tp != o.topic_id
                    || x != o.destination_id =>
            {
                out.insert(
                    o.attempt_id,
                    Outcome::Invalid(format!(
                        "delivery {} identity conflicts with stored delivery",
                        o.delivery_id
                    )),
                );
            }
            Some(_) => live.push(o),
        }
    }
    if live.is_empty() {
        return Ok(out);
    }

    // 2. Immutable attempts. Targetless DO NOTHING absorbs both unique
    //    keys (attempt_id replay AND (delivery_id, attempt_number)), so
    //    nothing raises 23505 and one bad row can't poison the batch.
    let n = live.len();
    let mut attempt_ids = Vec::with_capacity(n);
    let mut d_ids = Vec::with_capacity(n);
    let mut numbers: Vec<i32> = Vec::with_capacity(n);
    let mut successes = Vec::with_capacity(n);
    let mut codes: Vec<Option<i32>> = Vec::with_capacity(n);
    let mut errors: Vec<Option<String>> = Vec::with_capacity(n);
    let mut raws: Vec<Option<serde_json::Value>> = Vec::with_capacity(n);
    let mut retries = Vec::with_capacity(n);
    let mut nexts = Vec::with_capacity(n);
    let mut attempted = Vec::with_capacity(n);
    for o in &live {
        attempt_ids.push(o.attempt_id);
        d_ids.push(o.delivery_id);
        numbers.push(o.attempt as i32);
        successes.push(o.success);
        codes.push(o.status_code.map(i32::from));
        errors.push(o.error.clone());
        raws.push(o.raw_response.clone());
        retries.push(o.will_retry);
        nexts.push(o.next_attempt_at);
        attempted.push(o.attempted_at);
    }

    sqlx::query(
        r#"
        INSERT INTO delivery_attempts
            (attempt_id, delivery_id, attempt_number, success, status_code,
             error, raw_response, will_retry, next_attempt_at, attempted_at)
        SELECT * FROM UNNEST(
            $1::uuid[], $2::uuid[], $3::int4[], $4::bool[], $5::int4[],
            $6::text[], $7::jsonb[], $8::bool[], $9::timestamptz[], $10::timestamptz[]
        )
        ON CONFLICT DO NOTHING
        "#,
    )
    .bind(&attempt_ids)
    .bind(&d_ids)
    .bind(&numbers)
    .bind(&successes)
    .bind(&codes)
    .bind(&errors)
    .bind(&raws)
    .bind(&retries)
    .bind(&nexts)
    .bind(&attempted)
    .execute(&mut *conn)
    .await?;

    // An attempt_id that is now present was inserted or is a replay.
    // One that is absent lost its (delivery_id, attempt_number) slot to
    // a different attempt_id.
    let present: HashSet<Uuid> = sqlx::query_scalar::<_, Uuid>(
        "SELECT attempt_id FROM delivery_attempts WHERE attempt_id = ANY($1)",
    )
    .bind(&attempt_ids)
    .fetch_all(&mut *conn)
    .await?
    .into_iter()
    .collect();

    // 3. Monotonic state: highest landed attempt per delivery wins.
    let mut best: HashMap<Uuid, &DeliveryOutcome> = HashMap::new();
    for o in &live {
        if present.contains(&o.attempt_id) {
            out.insert(o.attempt_id, Outcome::Written);
            best.entry(o.delivery_id)
                .and_modify(|cur| {
                    if o.attempt > cur.attempt {
                        *cur = *o;
                    }
                })
                .or_insert(*o);
        } else {
            out.insert(
                o.attempt_id,
                Outcome::Invalid(format!(
                    "attempt {} of delivery {} already recorded under another attempt_id",
                    o.attempt, o.delivery_id
                )),
            );
        }
    }

    if !best.is_empty() {
        let mut ids = Vec::with_capacity(best.len());
        let mut statuses: Vec<String> = Vec::with_capacity(best.len());
        let mut attempts: Vec<i32> = Vec::with_capacity(best.len());
        for (id, o) in &best {
            ids.push(*id);
            statuses.push(model::status_for(o).to_string());
            attempts.push(o.attempt as i32);
        }
        // current_attempt < attempt makes replays and late attempts no-ops.
        sqlx::query(
            r#"
            UPDATE deliveries d
               SET status = u.status,
                   current_attempt = u.attempt,
                   updated_at = NOW()
              FROM UNNEST($1::uuid[], $2::text[], $3::int4[])
                   AS u(delivery_id, status, attempt)
             WHERE d.delivery_id = u.delivery_id
               AND d.current_attempt < u.attempt
            "#,
        )
        .bind(&ids)
        .bind(&statuses)
        .bind(&attempts)
        .execute(&mut *conn)
        .await?;
    }

    Ok(out)
}

#[async_trait]
impl Projector for DeliveryOutcomesProjector {
    async fn project(
        &self,
        conn: &mut PgConnection,
        msg: &InboxMessage,
    ) -> Result<(), ProjectError> {
        let o = decode_and_validate(msg)?;
        let id = o.attempt_id;
        let mut outcomes = apply_outcomes(&mut *conn, std::slice::from_ref(&o)).await?;
        outcomes
            .remove(&id)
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
        let mut pending: Vec<(usize, Uuid)> = Vec::with_capacity(msgs.len());
        let mut items: Vec<DeliveryOutcome> = Vec::with_capacity(msgs.len());
        let mut seen: HashSet<Uuid> = HashSet::with_capacity(msgs.len());

        for (i, msg) in msgs.iter().enumerate() {
            match decode_and_validate(msg) {
                Err(e) => results.push(Err(e)),
                Ok(o) => {
                    let id = o.attempt_id;
                    results.push(Ok(())); // provisional
                    pending.push((i, id));
                    // Duplicate attempt_id in one batch shares the first's result.
                    if seen.insert(id) {
                        items.push(o);
                    }
                }
            }
        }

        if items.is_empty() {
            return Ok(results);
        }

        let outcomes = apply_outcomes(&mut *conn, &items).await?;
        for (i, id) in pending {
            let o = outcomes
                .get(&id)
                .cloned()
                .unwrap_or_else(|| Outcome::Defer("no outcome produced".into()));
            results[i] = o.into_result();
        }
        Ok(results)
    }
}
