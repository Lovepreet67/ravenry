use std::{collections::HashMap, fmt::Debug, println};

use iam_contracts::destination::{Destination, DestinationType};
use sqlx::{PgPool, Postgres, QueryBuilder, types::Json};

use crate::{
    domain::destination::{dto::DestinationFilter, model::NewDestination},
    platform::outbox::{event::NewOutboxEvent, store as outbox_store},
    shared::{
        error::ApiResult,
        pagination::{PageInfo, PaginatedList, Pagination},
    },
};

#[async_trait::async_trait]
pub trait DestinationRepository: Send + Sync + Debug {
    async fn list(
        &self,
        tenant_id: uuid::Uuid,
        filter: &DestinationFilter,
        pagination: &Pagination,
    ) -> ApiResult<PaginatedList<Destination>>;
    async fn list_all(&self, tenant_id: uuid::Uuid) -> ApiResult<Vec<Destination>>;
    async fn create(&self, destination: NewDestination) -> ApiResult<Destination>;
    async fn update(&self, destination: Destination) -> ApiResult<Destination>;
    async fn get_by_id(
        &self,
        destination_id: uuid::Uuid,
        tenant_id: uuid::Uuid,
    ) -> ApiResult<Option<Destination>>;
}

#[derive(sqlx::FromRow)]
struct DestinationRow {
    pub id: uuid::Uuid,
    pub name: String,
    pub description: Option<String>,
    pub kind: DestinationType,
    pub destination_url: String,
    pub is_active: bool,
    pub delivery_timeout_seconds: i32,
    pub tenant_id: uuid::Uuid,
    pub max_attempts: i32,
    pub retry_delay_ms: i32,
    pub created_by: String,
    pub last_updated_by: String,
    pub headers: Json<HashMap<String, String>>,
    pub max_parallel_requests: i32,
    pub cb_failure_threshold: i32,
    pub cb_open_duration_ms: i32,
    pub cb_half_open_max_requests: i32,
    pub created_at: chrono::DateTime<chrono::Utc>,
    pub updated_at: chrono::DateTime<chrono::Utc>,
}

impl Into<Destination> for DestinationRow {
    fn into(self) -> Destination {
        Destination {
            id: self.id,
            name: self.name,
            description: self.description,
            kind: self.kind,
            url: self.destination_url,
            timeout: self.delivery_timeout_seconds as u64,
            is_active: self.is_active,
            tenant_id: self.tenant_id,
            max_attempts: self.max_attempts as u64,
            retry_delay_ms: self.retry_delay_ms as u64,
            created_by: self.created_by,
            last_updated_by: self.last_updated_by,
            headers: self.headers.0,
            max_parallel_requests: self.max_parallel_requests as u64,
            cb_failure_threshold: self.cb_failure_threshold as u64,
            cb_open_duration_ms: self.cb_open_duration_ms as u64,
            cb_half_open_max_requests: self.cb_half_open_max_requests as u64,
            created_at: self.created_at,
            updated_at: self.updated_at,
        }
    }
}

#[derive(Debug)]
pub struct DatabaseDestinationRepository {
    db_conn: PgPool,
}

impl DatabaseDestinationRepository {
    pub fn new(db_conn: PgPool) -> Self {
        Self { db_conn }
    }
}

fn apply_filter<'a>(
    qb: &mut QueryBuilder<'a, Postgres>,
    tenant_id: uuid::Uuid,
    filter: &'a DestinationFilter,
) {
    println!("Applying filter");
    qb.push(" WHERE tenant_id = ").push_bind(tenant_id);
    if let Some(name) = filter.name.as_ref() {
        qb.push(" AND name ILIKE ").push_bind(format!("%{name}%"));
    }
    if let Some(kind) = filter.kind {
        qb.push(" AND kind = ").push_bind(kind);
    }
    if let Some(topic_id) = filter.topic_id {
        let linked = filter.linked.unwrap_or(true);
        println!("topicid {}, {}", topic_id, linked);
        if linked {
            qb.push(
            " AND id IN (SELECT destination_id from topics_junc_destinations where topic_id  = ",
        );
        } else {
            qb.push(
            " AND id NOT IN (SELECT destination_id from topics_junc_destinations where topic_id  = ",
        );
        }
        qb.push_bind(topic_id);
        qb.push(" )");
    }
}

#[async_trait::async_trait]
impl DestinationRepository for DatabaseDestinationRepository {
    async fn create(&self, destination: NewDestination) -> ApiResult<Destination> {
        let mut tx = self.db_conn.begin().await?;
        let created: DestinationRow = sqlx::query_as!(
            DestinationRow,
            r#"INSERT INTO destinations
        (name, kind, description, destination_url, delivery_timeout_seconds,
        max_attempts, retry_delay_ms, headers,
        max_parallel_requests, cb_failure_threshold, cb_open_duration_ms, cb_half_open_max_requests,
        tenant_id, created_by, last_updated_by)
    VALUES ($1, $2::destination_kind, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12, $13, $14, $14)
    RETURNING id, name, kind as "kind: DestinationType", description,
        destination_url, delivery_timeout_seconds, is_active, tenant_id,
        max_attempts, retry_delay_ms, headers as "headers: _",
        max_parallel_requests, cb_failure_threshold, cb_open_duration_ms, cb_half_open_max_requests,
        created_by, last_updated_by, created_at, updated_at
    "#,
            destination.name,
            destination.kind as DestinationType,
            destination.description,
            destination.destination_url,
            destination.delivery_timeout_seconds as i32,
            destination.max_attempts as i32,
            destination.retry_delay_ms as i32,
            Json(&destination.headers) as _,
            destination.max_parallel_requests as i32,
            destination.cb_failure_threshold as i32,
            destination.cb_open_duration_ms as i32,
            destination.cb_half_open_max_requests as i32,
            destination.tenant_id,
            destination.created_by,
        )
        .fetch_one(&mut *tx)
        .await?;
        let event = NewOutboxEvent::tenant_projection_refresh(destination.tenant_id);
        outbox_store::insert(&mut tx, &event).await?;
        tx.commit().await?;
        Ok(created.into())
    }

    async fn get_by_id(
        &self,
        destination_id: uuid::Uuid,
        tenant_id: uuid::Uuid,
    ) -> ApiResult<Option<Destination>> {
        let destination = sqlx::query_as!(
            DestinationRow,
            r#"SELECT id, name, kind as "kind: DestinationType", description,
                max_attempts, retry_delay_ms, headers as "headers: _",
                max_parallel_requests, cb_failure_threshold, cb_open_duration_ms, cb_half_open_max_requests,
                destination_url, delivery_timeout_seconds, is_active, tenant_id,

                created_by, last_updated_by, created_at, updated_at
            FROM destinations
            WHERE tenant_id = $1 AND id = $2
            "#,
            tenant_id,
            destination_id
        )
        .fetch_optional(&self.db_conn)
        .await?;
        Ok(destination.map(|i| i.into()))
    }

    async fn list(
        &self,
        tenant_id: uuid::Uuid,
        filter: &DestinationFilter,
        pagination: &Pagination,
    ) -> ApiResult<PaginatedList<Destination>> {
        let mut count_qb: QueryBuilder<Postgres> =
            QueryBuilder::new("SELECT COUNT(*) FROM destinations");
        apply_filter(&mut count_qb, tenant_id, filter);
        let total_rows: i64 = count_qb
            .build_query_scalar()
            .fetch_one(&self.db_conn)
            .await?;

        let mut data_qb: QueryBuilder<Postgres> = QueryBuilder::new(
            "SELECT id, name, kind, description, destination_url, \
             max_attempts, retry_delay_ms, headers, \
             max_parallel_requests, cb_failure_threshold, cb_open_duration_ms, cb_half_open_max_requests, \
             delivery_timeout_seconds, is_active, tenant_id, created_by, \
             last_updated_by, created_at, updated_at \
             FROM destinations",
        );
        apply_filter(&mut data_qb, tenant_id, filter);
        data_qb.push(" ORDER BY created_at DESC LIMIT ");
        data_qb.push_bind(pagination.get_page_size() as i64);
        data_qb.push(" OFFSET ");
        data_qb.push_bind(pagination.get_offset() as i64);

        let rows = data_qb
            .build_query_as::<DestinationRow>()
            .fetch_all(&self.db_conn)
            .await?;

        Ok(PaginatedList {
            list: rows.into_iter().map(|i| i.into()).collect(),
            page_info: PageInfo {
                page_no: pagination.get_page_no(),
                page_size: pagination.get_page_size(),
                total_rows,
            },
        })
    }

    async fn list_all(&self, tenant_id: uuid::Uuid) -> ApiResult<Vec<Destination>> {
        let mut data_qb: QueryBuilder<Postgres> = QueryBuilder::new(
            "SELECT id, name, kind, description, destination_url, \
            max_attempts, retry_delay_ms, headers, \
            max_parallel_requests, cb_failure_threshold, cb_open_duration_ms, cb_half_open_max_requests, \
             delivery_timeout_seconds, is_active, tenant_id, created_by, \
             last_updated_by, created_at, updated_at \
             FROM destinations where tenant_id = ",
        );
        data_qb.push_bind(tenant_id);
        let rows = data_qb
            .build_query_as::<DestinationRow>()
            .fetch_all(&self.db_conn)
            .await?
            .into_iter()
            .map(DestinationRow::into)
            .collect();

        Ok(rows)
    }
    async fn update(&self, destination: Destination) -> ApiResult<Destination> {
        let mut tx = self.db_conn.begin().await?;
        let updated: DestinationRow = sqlx::query_as!(
            DestinationRow,
            r#"UPDATE destinations
        SET name = $1,
            description = $2,
            kind = $3::destination_kind,
            destination_url = $4,
            is_active = $5,
            delivery_timeout_seconds = $6,
            max_attempts = $7,
            retry_delay_ms = $8,
            headers = $9,
            last_updated_by = $10,
            max_parallel_requests = $11,
            cb_failure_threshold = $12,
            cb_open_duration_ms = $13,
            cb_half_open_max_requests = $14,
            updated_at = now()
        WHERE id = $15 AND tenant_id = $16
        RETURNING id,
            name,
            kind as "kind: DestinationType",
            description,
            destination_url,
            delivery_timeout_seconds,
            is_active,
            tenant_id,
            max_attempts,
            retry_delay_ms,
            headers as "headers: _",
            max_parallel_requests,
            cb_failure_threshold,
            cb_open_duration_ms,
            cb_half_open_max_requests,
            created_by,
            last_updated_by,
            created_at,
            updated_at
        "#,
            destination.name,
            destination.description,
            destination.kind as DestinationType,
            destination.url,
            destination.is_active,
            destination.timeout as i32,
            destination.max_attempts as i32,
            destination.retry_delay_ms as i32,
            Json(&destination.headers) as _,
            destination.last_updated_by,
            destination.max_parallel_requests as i32,
            destination.cb_failure_threshold as i32,
            destination.cb_open_duration_ms as i32,
            destination.cb_half_open_max_requests as i32,
            destination.id,
            destination.tenant_id,
        )
        .fetch_one(&mut *tx)
        .await?;
        let event = NewOutboxEvent::tenant_projection_refresh(destination.tenant_id);
        outbox_store::insert(&mut tx, &event).await?;
        tx.commit().await?;
        Ok(updated.into())
    }
}
