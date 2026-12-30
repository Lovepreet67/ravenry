use std::{sync::Arc, time::Duration};

use crate::{
    application::{publish::service::PublishService, retry::service::RetryService},
    platform::{auth::keys::PublicKeyStore, huginn::HugginService},
};
use axum::middleware;
use iam_contracts::{
    auth::jwt::verifier::JwtVerifier,
    topology::{reader::TopologyReader, DestinationRouter, EventRouter},
};
use mimir::http::track;
use redis::aio::{ConnectionManager, ConnectionManagerConfig};
use streamforge::QueueError;
use tokio_util::sync::CancellationToken;
use tracing::info;

pub mod application;
pub mod config;
pub mod platform;
pub mod state;
pub mod transport;

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    let config_path = std::env::var("CONFIG_PATH").unwrap_or_else(|_| "config.toml".into());
    let config = Arc::new(config::Config::load(config_path)?);
    let shutdown_token = CancellationToken::new();

    // init mimir
    let mimir_handle = mimir::init(config.mimir.clone(), shutdown_token.child_token());
    tokio::spawn(async { mimir_handle.prom.await });

    let queue = streamforge::factory::build_queue(&config.queue).await?;
    let projections = Arc::new(
        platform::projection_store::ProjectionStore::new(
            &config.projection.redis_url,
            config.idempotency_key_ttl,
            config.projection_cache_ttl,
        )
        .await?,
    );

    let public_key = PublicKeyStore::fetch(&config.iam.public_key_url).await?;
    let jwt_verifier = JwtVerifier::from_pem(public_key.as_bytes())?;
    let huginn_service = Arc::new(HugginService::new(&config.huginn));

    // first we will read the topology and then we will try to create routers
    let client = redis::Client::open(config.projection.redis_url.clone())
        .map_err(|e| QueueError::Connection(e.to_string()))?;
    let cfg = ConnectionManagerConfig::new()
        .set_connection_timeout(Some(Duration::from_secs(5)))
        .set_response_timeout(Some(Duration::from_secs(10)));
    let connection = ConnectionManager::new_with_config(client, cfg)
        .await
        .map_err(|e| QueueError::Connection(e.to_string()))?;
    let topology_snapshot = TopologyReader::new(connection)
        .get_system_topology()
        .await?;
    info!(topology = ?topology_snapshot, "Topology fetched");

    let event_router = Arc::new(EventRouter::new(topology_snapshot.topology.clone()));
    let destination_router = Arc::new(DestinationRouter::new(topology_snapshot.topology.clone()));
    let publish_service = Arc::new(PublishService::new(
        queue.clone(),
        projections.clone(),
        event_router.clone(),
    ));
    let retry_service = Arc::new(RetryService::new(
        queue,
        huginn_service,
        projections.clone(),
        destination_router,
    ));
    let state = state::AppState {
        config: config.clone(),
        jwt_verifier: Arc::new(jwt_verifier),
        projections,
        publish_service,
        retry_service,
    };

    let app = transport::http::router::get_router()
        .route_layer(middleware::from_fn(track))
        .with_state(state);

    let listener =
        tokio::net::TcpListener::bind((config.server.host.as_str(), config.server.port)).await?;

    tracing::info!(
        "inbound listening on {}:{}",
        config.server.host,
        config.server.port
    );

    axum::serve(listener, app).await?;

    Ok(())
}
