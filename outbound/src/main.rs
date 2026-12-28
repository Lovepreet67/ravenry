pub mod application;
pub mod config;
pub mod platform;

use std::{env, sync::Arc};

use anyhow::{Context, Result};
use tokio_util::sync::CancellationToken;
use tracing::{error, info};

use iam_contracts::{
    assignments::{DestinationAssignment, TopicAssignment},
    destination_registory::{DestinationRegistory, RedisDestinationRegistry},
    topic_registory::{RedisTopicRegistry, TopicRegistry},
    topology::{DestinationRouter, EventRouter},
};

use streamforge::factory::build_queue;

use crate::{
    application::{
        delivery::{http_publisher::HttpPublisher, service::DeliveryService},
        worker::supervisor::WorkerSupervisor,
    },
    config::Config,
    platform::{projection_store::ProjectionStore, redis::delivery_store::DeliveryStore},
};

#[tokio::main]
async fn main() -> Result<()> {
    let config_path = env::var("CONFIG_PATH").unwrap_or_else(|_| "config.toml".to_owned());
    info!("Reading config from file {}", config_path);
    let config = Config::load(&config_path)
        .with_context(|| format!("failed to load config from {config_path}"))?;

    info!(config_path = %config_path, "Configuration loaded");
    let shutdown_token = CancellationToken::new();

    // init mimir
    let mimir_handle = mimir::init(config.mimir, shutdown_token.child_token());
    tokio::spawn(async { mimir_handle.prom.await });

    // event queue which is populated by inbound service
    let queue = build_queue(&config.queue)
        .await
        .context("failed to initialize queue backend")?;

    let redis_url = &config.projection.redis_url;

    let projections = Arc::new(
        ProjectionStore::connect(redis_url)
            .await
            .context("failed to connect to projection store")?,
    );

    let delivery_store = Arc::new(
        DeliveryStore::connect(redis_url)
            .await
            .context("failed to connect to delivery store")?,
    );

    let topic_registry: Arc<dyn TopicRegistry> = Arc::new(
        RedisTopicRegistry::connect(redis_url)
            .await
            .context("failed to connect to topic registry")?,
    );

    let destination_registry: Arc<dyn DestinationRegistory> = Arc::new(
        RedisDestinationRegistry::connect(redis_url)
            .await
            .context("failed to connect to destination registry")?,
    );

    projections
        .health_check()
        .await
        .context("projection Redis health check failed")?;

    delivery_store
        .health_check()
        .await
        .context("delivery Redis health check failed")?;

    // ---------------------------------------------------------
    // Delivery application
    // ---------------------------------------------------------

    let publisher = Arc::new(HttpPublisher::new().context("failed to initialize HTTP publisher")?);

    let delivery_service = Arc::new(DeliveryService::new(publisher.clone()));

    // system topology, assignements rotuers
    let redis_connection = platform::redis::connect(redis_url).await?;
    let system_topology = iam_contracts::topology::reader::TopologyReader::new(redis_connection)
        .get_system_topology()
        .await?;
    let event_router = EventRouter::new(system_topology.topology.clone());
    let destination_router = DestinationRouter::new(system_topology.topology.clone());

    // assignements
    let delivery_assignement =
        config
            .worker
            .delivery_worker_config
            .assignment
            .clone()
            .map(|assignement| {
                Arc::new(
                    DestinationAssignment::new(
                        assignement.clone(),
                        system_topology.topology.clone(),
                        destination_registry.clone(),
                        destination_router.clone(),
                    )
                    .context("failed to initialize Delivery assignment")
                    .unwrap(),
                )
            });
    let retry_assignement =
        config
            .worker
            .retry_worker_config
            .assignment
            .clone()
            .map(|assignement| {
                Arc::new(
                    DestinationAssignment::new(
                        assignement.clone(),
                        system_topology.topology.clone(),
                        destination_registry,
                        destination_router.clone(),
                    )
                    .context("failed to initialize Retry assignment")
                    .unwrap(),
                )
            });
    let stream_assignment =
        config
            .worker
            .stream_worker_config
            .assignment
            .clone()
            .map(|assignement| {
                Arc::new(
                    TopicAssignment::new(
                        assignement,
                        system_topology.topology.clone(),
                        topic_registry.clone(),
                        event_router.clone(),
                    )
                    .context("failed to initialize Stream assignment")
                    .unwrap(),
                )
            });

    // ---------------------------------------------------------

    let shutdown_token = CancellationToken::new();
    let supervisor = Arc::new(WorkerSupervisor::new(
        Arc::new(config.worker.into()),
        stream_assignment,
        delivery_assignement,
        retry_assignement,
        Arc::new(destination_router),
        Arc::new(event_router),
        delivery_service.clone(),
        projections.clone(),
        delivery_store.clone(),
        queue.clone(),
        shutdown_token,
    ));

    // ---------------------------------------------------------
    // Run service
    // ---------------------------------------------------------

    info!("Starting outbound service");

    let mut supervisor_task = tokio::spawn(async move { supervisor.run().await });

    tokio::select! {
        result = &mut supervisor_task => {

            result.context("background worker supervisor panicked")?;
            error!("Background worker supervisor unexpectedly stopped");
        }

        signal = tokio::signal::ctrl_c() => {
            signal.context("failed to listen for shutdown signal")?;

            info!("Shutdown signal received");

            supervisor_task.abort();

            let _ = supervisor_task.await;
        }
    }

    info!("Outbound service stopped");

    Ok(())
}
