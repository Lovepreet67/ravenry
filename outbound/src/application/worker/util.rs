use std::{
    collections::HashMap,
    time::{Duration, Instant},
};

use streamforge::{traits::Queue, Delivery};
use tokio_util::sync::CancellationToken;
use tracing::warn;

pub async fn sleep_or_cancel(token: &CancellationToken, duration: Duration) {
    tokio::select! {
        _ = token.cancelled() => {}
        _ = tokio::time::sleep(duration) => {}
    }
}

const RECLAIM_EVERY: Duration = Duration::from_secs(30);
const MIN_IDLE_MS: usize = 60_000;
const DEAD_CONSUMER_MS: usize = 600_000;

pub struct ScanState {
    cursor: String,
    last_scan: Option<Instant>,
}

impl Default for ScanState {
    fn default() -> Self {
        Self {
            cursor: "0-0".into(),
            last_scan: None,
        }
    }
}

/// Reclaimed entries first, otherwise new ones.
pub async fn fetch_deliveries(
    queue: &dyn Queue,
    scans: &mut HashMap<String, ScanState>,
    stream: &str,
    group: &'static str,
    consumer: &str,
    count: usize,
) -> anyhow::Result<Vec<Delivery>> {
    let state = scans.entry(stream.to_string()).or_default();

    if state
        .last_scan
        .map_or(true, |t| t.elapsed() >= RECLAIM_EVERY)
    {
        let (next, claimed) = queue
            .reclaim(stream, group, consumer, MIN_IDLE_MS, &state.cursor, count)
            .await
            .map_err(|e| anyhow::anyhow!("reclaim failed: {e}"))?;
        state.cursor = next;

        if state.cursor == "0-0" {
            if let Err(err) = queue
                .remove_dead_consumers(stream, group, DEAD_CONSUMER_MS)
                .await
            {
                warn!(stream, error = %err, "Consumer cleanup failed");
            }
            state.last_scan = Some(Instant::now());
        }
        if !claimed.is_empty() {
            return Ok(claimed);
        }
    }

    queue
        .consume(stream, group, consumer, count, 20)
        .await
        .map_err(|e| anyhow::anyhow!("consume failed: {e}"))
}
