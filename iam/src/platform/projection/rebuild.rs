use std::collections::HashMap;

use iam_contracts::{
    destination::Destination,
    tenant::Tenant,
    topic::{DestinationLink, Topic},
};
use serde::Serialize;
use sqlx::PgPool;
use tracing::info;
use uuid::Uuid;

use crate::{
    domain::{
        self, destination::repository::DestinationRepository, tenant::repository::TenantRepository,
        topic::repository::TopicRepository,
    },
    shared::error::ApiError,
};

/// Complete Redis projection for a single tenant.
#[derive(Debug, Clone, Serialize)]
pub struct TenantProjection {
    pub tenant: Tenant,
    pub topics: Vec<Topic>,
    pub destinations: Vec<Destination>,
    // below is using format topic_id: -> list of subscribed destinations
    pub topic_subscriptions: HashMap<Uuid, Vec<Uuid>>,
}

/// Load the authoritative tenant state and its complete projection data.
///
/// Returns `Ok(None)` if the tenant no longer exists.
pub async fn rebuild(pool: &PgPool, tenant_id: Uuid) -> Result<Option<TenantProjection>, ApiError> {
    info!("Getting deatils from databse");
    let tenant_repo = domain::tenant::repository::DatabaseTenantRepository::new(pool.clone());
    let tenant = tenant_repo.get(tenant_id).await?;
    info!("Got tenant");
    let Some(tenant) = tenant else {
        return Ok(None);
    };

    let topic_repo = domain::topic::repository::DatabaseTopicRepository::new(pool.clone());
    let topics = topic_repo.list_all(tenant_id).await?;
    info!("Got topics");

    let destination_repo =
        domain::destination::repository::DatabaseDestinationRepository::new(pool.clone());
    let destinations = destination_repo.list_all(tenant_id).await?;
    info!("Got Destinations");

    let subscription_rows = sqlx::query_as::<_, DestinationLink>(
        r#"
        SELECT
            t.tenant_id,
            j.destination_id,
            j.topic_id,
            t.created_by
        FROM topics_junc_destinations AS j
        inner join topics as t on  j.topic_id = t.id
        WHERE j.topic_id = ANY($1)
        "#,
    )
    .bind(topics.iter().map(|t| t.id).collect::<Vec<Uuid>>())
    .fetch_all(pool)
    .await?;
    info!("Got subscriptions");

    let mut subscriptions_by_topic: std::collections::HashMap<Uuid, Vec<Uuid>> =
        std::collections::HashMap::new();

    for subscription in subscription_rows {
        subscriptions_by_topic
            .entry(subscription.topic_id)
            .or_default()
            .push(subscription.destination_id);
    }
    info!("Got the info from the database in tenant");
    Ok(Some(TenantProjection {
        tenant,
        topics,
        destinations,
        topic_subscriptions: subscriptions_by_topic,
    }))
}
