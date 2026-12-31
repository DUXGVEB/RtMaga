use std::sync::Arc;
use std::time::Duration;

use dashmap::DashMap;
use tokio::sync::Mutex;
use tokio::time::Instant;

use crate::http::CancellationToken;

type SlotMap<K> = Arc<DashMap<K, Arc<Mutex<Instant>>>>;

#[derive(Debug, Clone, Default)]
pub struct ApiRateLimiter {
    host_slots: SlotMap<String>,
    endpoint_slots: SlotMap<(String, String)>,
}

impl ApiRateLimiter {
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    fn host_slot(&self, host: &str) -> Arc<Mutex<Instant>> {
        Arc::clone(
            self.host_slots
                .entry(host.to_owned())
                .or_insert_with(|| Arc::new(Mutex::new(Instant::now())))
                .value(),
        )
    }

    fn endpoint_slot(&self, host: &str, endpoint: &str) -> Arc<Mutex<Instant>> {
        Arc::clone(
            self.endpoint_slots
                .entry((host.to_owned(), endpoint.to_owned()))
                .or_insert_with(|| Arc::new(Mutex::new(Instant::now())))
                .value(),
        )
    }

    async fn reserve_slot(slot: &Arc<Mutex<Instant>>, interval: Duration) -> Instant {
        let mut guard = slot.lock().await;
        let now = Instant::now();
        let scheduled = (*guard).max(now);
        *guard = scheduled + interval;
        scheduled
    }

    pub async fn wait_turn(
        &self,
        host: &str,
        endpoint: &str,
        global_interval: Duration,
        endpoint_interval: Option<Duration>,
        cancel: &CancellationToken,
    ) -> bool {
        if cancel.is_cancelled() {
            return false;
        }
        let host_slot = self.host_slot(host);
        let mut target = if global_interval.is_zero() {
            Instant::now()
        } else {
            Self::reserve_slot(&host_slot, global_interval).await
        };
        if let Some(ep_interval) = endpoint_interval
            && !ep_interval.is_zero()
        {
            let ep_slot = self.endpoint_slot(host, endpoint);
            let ep_target = Self::reserve_slot(&ep_slot, ep_interval).await;
            if ep_target > target {
                target = ep_target;
            }
        }
        let now = Instant::now();
        if target > now {
            tokio::select! {
                biased;
                () = cancel.cancelled() => return false,
                () = tokio::time::sleep_until(target) => {}
            }
        }
        true
    }

    pub async fn record_retry_after(&self, host: &str, endpoint: &str, pause: Duration) {
        if pause.is_zero() {
            return;
        }
        let deadline = Instant::now() + pause;
        let host_slot = self.host_slot(host);
        {
            let mut guard = host_slot.lock().await;
            if *guard < deadline {
                *guard = deadline;
            }
        }
        let ep_slot = self.endpoint_slot(host, endpoint);
        {
            let mut guard = ep_slot.lock().await;
            if *guard < deadline {
                *guard = deadline;
            }
        }
    }
}
