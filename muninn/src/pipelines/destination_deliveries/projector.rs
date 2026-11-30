use std::collections::HashMap;

use async_trait::async_trait;
use iam_contracts::destination_delivery::DeliveryRequest;
use iam_contracts::streams::destination_deliveries;
use serde_json::Value;
use sqlx::PgConnection;
use uuid::Uuid;

use crate::core::inbox::InboxMessage;
use crate::core::{ProjectError, Projector};
use crate::pipelines::destination_deliveries::model;

pub struct DeliveriesProjector;

enum Outcome {
    Written,
    Defer,
    Conflict, // delivery_id exists under a different tenant/event
}

fn decode_and_validate(msg: &InboxMessage) -> Result<(DeliveryRequest, Value), ProjectError> {
    let payload = msg
        .payload
        .as_ref()
        .ok_or_else(|| ProjectError::Invalid("inbox row has no payload".into()))?;

    // serde_json::Error -> Invalid via From
    let req: DeliveryRequest = serde_json::from_value(payload.clone())?;
    model::validate(&req).map_err(ProjectError::Invalid)?;
    let expected = destination_deliveries(req.tenant_id, req.destination_id);
    if msg.stream_name != expected {
        return Err(ProjectError::Invalid(format!(
            "destination delivery {} claims tenant/destination that do not match stream {}",
            req.delivery_id, msg.stream_name
        )));
    }

    let snapshot = serde_json::to_value(&*req.destination_config)?;
    Ok((req, snapshot))
}

fn defer(id: Uuid) -> ProjectError {
    ProjectError::Defer(format!("event for delivery {id} not present yet"))
}

fn conflict(id: Uuid) -> ProjectError {
    ProjectError::Invalid(format!(
        "delivery {id} already exists under a different tenant/event"
    ))
}

/// One round trip. `items` must be unique by delivery_id.
async fn insert_deliveries(
    conn: &mut PgConnection,
    items: &[(DeliveryRequest, Value)],
) -> Result<HashMap<Uuid, Outcome>, sqlx::Error> {
    let n = items.len();
    let mut delivery_ids = Vec::with_capacity(n);
    let mut tenant_ids = Vec::with_capacity(n);
    let mut event_ids = Vec::with_capacity(n);
    let mut topic_ids = Vec::with_capacity(n);
    let mut destination_ids = Vec::with_capacity(n);
    let mut snapshots: Vec<Value> = Vec::with_capacity(n);
    let mut raw_payloads: Vec<Value> = Vec::with_capacity(n);
    let mut by_id: HashMap<Uuid, &DeliveryRequest> = HashMap::with_capacity(n);

    for (req, snap) in items {
        delivery_ids.push(req.delivery_id);
        tenant_ids.push(req.tenant_id);
        event_ids.push(req.event_id);
        topic_ids.push(req.topic_id);
        destination_ids.push(req.destination_id);
        snapshots.push(snap.clone());
        raw_payloads.push(req.payload.clone());
        by_id.insert(req.delivery_id, req);
    }

    // The INSERT only selects rows whose parent event exists (same tenant
    // and topic), so we never hit the FK. The outer SELECT sees the
    // pre-insert state of `deliveries`, which lets us tell a replay
    // (row exists, same owner) from a conflict (row exists, other owner)
    // from a missing parent (neither inserted nor existing).
    let rows: Vec<(Uuid, bool, Option<Uuid>, Option<Uuid>)> = sqlx::query_as(
        r#"
        WITH input AS (
            SELECT * FROM UNNEST(
                $1::uuid[], $2::uuid[], $3::uuid[],
                $4::uuid[], $5::uuid[], $6::jsonb[], $7::jsonb[]
            ) AS u(
                delivery_id, tenant_id, event_id, topic_id,
                destination_id, snapshot, raw_payload
            )
        ),
        ins AS (
            INSERT INTO deliveries
                (delivery_id, tenant_id, event_id, topic_id, destination_id,
                 status, destination_config_snapshot, raw_payload)
            SELECT i.delivery_id, i.tenant_id, i.event_id, i.topic_id,
                   i.destination_id, 'pending', i.snapshot, i.raw_payload
              FROM input i
             WHERE EXISTS (
                   SELECT 1 FROM events e
                    WHERE e.event_id  = i.event_id
                      AND e.tenant_id = i.tenant_id
                      AND e.topic_id  = i.topic_id)
            ON CONFLICT (delivery_id) DO NOTHING
            RETURNING delivery_id
        )
        SELECT i.delivery_id,
               (ins.delivery_id IS NOT NULL) AS inserted,
               d.tenant_id,
               d.event_id
          FROM input i
          LEFT JOIN ins ON ins.delivery_id = i.delivery_id
          LEFT JOIN deliveries d ON d.delivery_id = i.delivery_id
        "#,
    )
    .bind(&delivery_ids)
    .bind(&tenant_ids)
    .bind(&event_ids)
    .bind(&topic_ids)
    .bind(&destination_ids)
    .bind(&snapshots)
    .bind(&raw_payloads)
    .fetch_all(&mut *conn)
    .await?;

    let mut out = HashMap::with_capacity(n);
    for (id, inserted, d_tenant, d_event) in rows {
        let req = by_id[&id];
        let outcome = if inserted {
            Outcome::Written
        } else {
            match (d_tenant, d_event) {
                (Some(t), Some(e)) if t == req.tenant_id && e == req.event_id => Outcome::Written,
                (Some(_), Some(_)) => Outcome::Conflict,
                _ => Outcome::Defer,
            }
        };
        out.insert(id, outcome);
    }
    Ok(out)
}

#[async_trait]
impl Projector for DeliveriesProjector {
    async fn project(
        &self,
        conn: &mut PgConnection,
        msg: &InboxMessage,
    ) -> Result<(), ProjectError> {
        let item = decode_and_validate(msg)?;
        let id = item.0.delivery_id;

        let outcomes = insert_deliveries(&mut *conn, std::slice::from_ref(&item)).await?;
        match outcomes.get(&id) {
            Some(Outcome::Written) => Ok(()),
            Some(Outcome::Conflict) => Err(conflict(id)),
            _ => Err(defer(id)),
        }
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
        let mut items: Vec<(DeliveryRequest, Value)> = Vec::with_capacity(msgs.len());
        // delivery_id -> (tenant_id, event_id) of the first message seen
        let mut seen: HashMap<Uuid, (Uuid, Uuid)> = HashMap::with_capacity(msgs.len());

        for (i, msg) in msgs.iter().enumerate() {
            match decode_and_validate(msg) {
                Err(e) => results.push(Err(e)),
                Ok((req, snap)) => {
                    let id = req.delivery_id;
                    match seen.get(&id) {
                        // Same delivery_id, different owner, in one batch.
                        Some(&(t, e)) if t != req.tenant_id || e != req.event_id => {
                            results.push(Err(conflict(id)));
                        }
                        // True duplicate: shares the first message's outcome.
                        Some(_) => {
                            results.push(Ok(()));
                            pending.push((i, id));
                        }
                        None => {
                            seen.insert(id, (req.tenant_id, req.event_id));
                            items.push((req, snap));
                            results.push(Ok(())); // provisional
                            pending.push((i, id));
                        }
                    }
                }
            }
        }

        if items.is_empty() {
            return Ok(results);
        }

        let outcomes = insert_deliveries(&mut *conn, &items).await?;

        for (i, id) in pending {
            match outcomes.get(&id) {
                Some(Outcome::Written) => {}
                Some(Outcome::Conflict) => results[i] = Err(conflict(id)),
                _ => results[i] = Err(defer(id)),
            }
        }
        Ok(results)
    }
}
