use iam_contracts::destination::Destination;
use std::{
    collections::HashMap,
    sync::Mutex,
    time::{Duration, Instant},
};
use uuid::Uuid;

enum State {
    Closed { failures: u64 },
    Open { until: Instant },
    HalfOpen { probes: u64, since: Instant },
}

#[derive(Default)]
pub struct CircuitBreakers(Mutex<HashMap<Uuid, State>>);

impl CircuitBreakers {
    /// Ok(()) = send it. Err(wait) = defer by `wait`.
    pub fn admit(&self, cfg: &Destination) -> Result<(), Duration> {
        if cfg.cb_failure_threshold == 0 {
            return Ok(());
        }
        let now = Instant::now();
        let cooldown = Duration::from_millis(cfg.cb_open_duration_ms);
        let mut map = self.0.lock().unwrap();
        let state = map.entry(cfg.id).or_insert(State::Closed { failures: 0 });

        match state {
            State::Closed { .. } => Ok(()),
            State::Open { until } if now < *until => Err(*until - now),
            State::Open { .. } => {
                *state = State::HalfOpen {
                    probes: 1,
                    since: now,
                };
                Ok(())
            }
            State::HalfOpen { probes, since } => {
                // allow new probes if earlier ones never reported back
                if now.duration_since(*since) >= cooldown {
                    *probes = 0;
                    *since = now;
                }
                if *probes < cfg.cb_half_open_max_requests.max(1) {
                    *probes += 1;
                    Ok(())
                } else {
                    Err(Duration::from_secs(1))
                }
            }
        }
    }

    pub fn record(&self, cfg: &Destination, healthy: bool) {
        if cfg.cb_failure_threshold == 0 {
            return;
        }
        let open = State::Open {
            until: Instant::now() + Duration::from_millis(cfg.cb_open_duration_ms),
        };
        let mut map = self.0.lock().unwrap();
        let Some(state) = map.get_mut(&cfg.id) else {
            return;
        };

        match state {
            State::Closed { failures } => {
                *failures = if healthy { 0 } else { *failures + 1 };
                if *failures >= cfg.cb_failure_threshold {
                    *state = open;
                }
            }
            State::HalfOpen { .. } => {
                *state = if healthy {
                    State::Closed { failures: 0 }
                } else {
                    open
                };
            }
            State::Open { .. } => {}
        }
    }
}
