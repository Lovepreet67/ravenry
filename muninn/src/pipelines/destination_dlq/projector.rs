use std::collections::HashMap;

use async_trait::async_trait;
use iam_contracts::destination_delivery::DeliveryDlq; // ADJUST path
use sqlx::PgConnection;
use uuid::Uuid;

use crate::core::inbox::InboxMessage;
use crate::core::{ProjectError, Projector};

pub struct DeliveryDlqProjector;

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

fn decode_and_validate(msg: &InboxMessage) -> Result<DeliveryDlq, ProjectError> {
    let payload = msg
        .payload
        .as_ref()
        .ok_or_else(|| ProjectError::Invalid("inbox row has no payload".into()))?;

    let d: DeliveryDlq = serde_json::from_value(payload.clone())?;

    // TODO: tenant isolation. Compare msg.stream_name with your stream
    // helper for delivery DLQ, like the other projectors do.
    Ok(d)
}

/// Returns one Outcome per item, index-aligned with `items`.
async fn apply_dlq(
    conn: &mut PgConnection,
    items: &[DeliveryDlq],
) -> Result<Vec<Outcome>, sqlx::Error> {
    // 1. The parent event must exist and agree on tenant/topic (FK).
    let event_ids: Vec<Uuid> = items.iter().map(|d| d.event_id).collect();
    let rows: Vec<(Uuid, Uuid, Uuid)> =
        sqlx::query_as("SELECT event_id, tenant_id, topic_id FROM events WHERE event_id = ANY($1)")
            .bind(&event_ids)
            .fetch_all(&mut *conn)
            .await?;
    let owners: HashMap<Uuid, (Uuid, Uuid)> =
        rows.into_iter().map(|(e, t, tp)| (e, (t, tp))).collect();

    let mut outcomes: Vec<Outcome> = Vec::with_capacity(items.len());
    // Dedupe by delivery_id, last wins (DO UPDATE can't touch a row twice).
    let mut latest: HashMap<Uuid, &DeliveryDlq> = HashMap::new();

    for d in items {
        match owners.get(&d.event_id) {
            None => outcomes.push(Outcome::Defer(format!(
                "event {} not present yet",
                d.event_id
            ))),
            Some(&(t, tp)) if t != d.tenant_id || tp != d.topic_id => {
                outcomes.push(Outcome::Invalid(format!(
                    "delivery dlq {} tenant/topic do not match event {}",
                    d.delivery_id, d.event_id
                )))
            }
            Some(_) => {
                outcomes.push(Outcome::Written); // provisional
                latest.insert(d.delivery_id, d);
            }
        }
    }

    if latest.is_empty() {
        return Ok(outcomes);
    }

    let n = latest.len();
    let mut delivery_ids = Vec::with_capacity(n);
    let mut tenant_ids = Vec::with_capacity(n);
    let mut ev_ids = Vec::with_capacity(n);
    let mut topic_ids = Vec::with_capacity(n);
    let mut dest_ids = Vec::with_capacity(n);
    let mut raws: Vec<Option<String>> = Vec::with_capacity(n);
    let mut errors = Vec::with_capacity(n);
    for d in latest.values() {
        delivery_ids.push(d.delivery_id);
        tenant_ids.push(d.tenant_id);
        ev_ids.push(d.event_id);
        topic_ids.push(d.topic_id);
        dest_ids.push(d.destination_id);
        raws.push(d.raw_payload.clone());
        errors.push(d.error.clone());
    }

    // 2. Upsert. RETURNING yields only rows inserted or updated; a row
    //    blocked by the identity WHERE is absent from the result.
    let written: Vec<Uuid> = sqlx::query_scalar(
        r#"
        INSERT INTO deliveries
            (delivery_id, tenant_id, event_id, topic_id, destination_id,
             status, error, raw_payload)
        SELECT delivery_id, tenant_id, event_id, topic_id, destination_id,
               'failed', error, raw_payload
          FROM UNNEST(
                $1::uuid[], $2::uuid[], $3::uuid[], $4::uuid[], $5::uuid[],
                $6::text[], $7::text[]
               ) AS u(delivery_id, tenant_id, event_id, topic_id,
                      destination_id, raw_payload, error)
        ON CONFLICT (delivery_id) DO UPDATE
           SET error       = EXCLUDED.error,
               raw_payload = COALESCE(EXCLUDED.raw_payload, deliveries.raw_payload),
               status      = CASE WHEN deliveries.status = 'pending'
                                  THEN 'failed'
                                  ELSE deliveries.status END,
               updated_at  = NOW()
         WHERE deliveries.tenant_id      = EXCLUDED.tenant_id
           AND deliveries.event_id       = EXCLUDED.event_id
           AND deliveries.destination_id = EXCLUDED.destination_id
        RETURNING delivery_id
        "#,
    )
    .bind(&delivery_ids)
    .bind(&tenant_ids)
    .bind(&ev_ids)
    .bind(&topic_ids)
    .bind(&dest_ids)
    .bind(&raws)
    .bind(&errors)
    .fetch_all(&mut *conn)
    .await?;
    let written: std::collections::HashSet<Uuid> = written.into_iter().collect();

    for (d, o) in items.iter().zip(outcomes.iter_mut()) {
        if matches!(o, Outcome::Written) && !written.contains(&d.delivery_id) {
            *o = Outcome::Invalid(format!(
                "delivery {} already exists under a different tenant/event/destination",
                d.delivery_id
            ));
        }
    }
    Ok(outcomes)
}

#[async_trait]
impl Projector for DeliveryDlqProjector {
    async fn project(
        &self,
        conn: &mut PgConnection,
        msg: &InboxMessage,
    ) -> Result<(), ProjectError> {
        let d = decode_and_validate(msg)?;
        let mut outcomes = apply_dlq(&mut *conn, std::slice::from_ref(&d)).await?;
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
        let mut positions = Vec::with_capacity(msgs.len());
        let mut items = Vec::with_capacity(msgs.len());

        for (i, msg) in msgs.iter().enumerate() {
            match decode_and_validate(msg) {
                Ok(d) => {
                    results.push(Ok(())); // provisional
                    positions.push(i);
                    items.push(d);
                }
                Err(e) => results.push(Err(e)),
            }
        }

        if items.is_empty() {
            return Ok(results);
        }

        let outcomes = apply_dlq(&mut *conn, &items).await?;
        for (pos, o) in positions.into_iter().zip(outcomes) {
            results[pos] = o.into_result();
        }
        Ok(results)
    }
}
