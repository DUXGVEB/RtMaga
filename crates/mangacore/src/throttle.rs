//! Shared async network scheduling primitives:
//! - [`BandwidthLimiter`]: GCRA token-bucket enforcing a global aggregate speed ceiling.
//! - [`HostConcurrencyLimiter`]: bounded per-host semaphore registry enforcing upstream-safe
//!   fetch concurrency without holding map locks across `.await` points.

use std::sync::Arc;
use std::sync::atomic::{AtomicU64, AtomicUsize, Ordering};
use std::time::Duration;

use dashmap::DashMap;
use tokio::sync::{Mutex, OwnedSemaphorePermit, Semaphore};
use tokio::time::Instant;

use crate::http::RequestPriority;
use crate::network_foundation::registrable_domain;
use crate::profile::normalize_host_key;

/// Maximum configurable speed limit in KiB/s (100 MiB/s).
pub const MAX_SPEED_LIMIT_KBPS: u32 = 102_400;

/// Conservative default maximum concurrent fetches per general external host.
pub const DEFAULT_MAX_CONCURRENT_PER_HOST: usize = 4;

/// Default minimum inter-request spacing per registrable domain (500 ms = max 2 req/s, UP2/11.1.2).
pub const DEFAULT_MIN_DOMAIN_INTERVAL_MS: u64 = 500;

/// Maximum burst credit window (200ms) so idle connections start responsively without spikes.
const MAX_BURST_WINDOW: Duration = Duration::from_millis(200);

#[derive(Debug)]
struct HostSemaphoreSlot {
    sem: Arc<Semaphore>,
    capacity: AtomicUsize,
    pending_shrink: AtomicUsize,
}

impl HostSemaphoreSlot {
    fn new(limit: usize) -> Self {
        Self {
            sem: Arc::new(Semaphore::new(limit)),
            capacity: AtomicUsize::new(limit),
            pending_shrink: AtomicUsize::new(0),
        }
    }

    fn resize_to(&self, new_limit: usize) {
        let target = new_limit.max(1);
        let prev = self.capacity.swap(target, Ordering::AcqRel);
        if target > prev {
            let mut grow = target - prev;
            loop {
                let pending = self.pending_shrink.load(Ordering::Acquire);
                if pending == 0 || grow == 0 {
                    break;
                }
                let cancel = pending.min(grow);
                if self
                    .pending_shrink
                    .compare_exchange(
                        pending,
                        pending - cancel,
                        Ordering::AcqRel,
                        Ordering::Acquire,
                    )
                    .is_ok()
                {
                    grow -= cancel;
                    break;
                }
            }
            if grow > 0 {
                self.sem.add_permits(grow);
            }
        } else if target < prev {
            let mut shrink = prev - target;
            // Reclaim idle permits immediately without clearing the semaphore so in-flight
            // permits stay accounted for and effective concurrency never doubles.
            while shrink > 0 {
                let chunk = u32::try_from(shrink).unwrap_or(u32::MAX);
                if let Ok(permits) = self.sem.try_acquire_many(chunk) {
                    permits.forget();
                    shrink = 0;
                    break;
                }
                if let Ok(one) = self.sem.try_acquire() {
                    one.forget();
                    shrink -= 1;
                } else {
                    break;
                }
            }
            if shrink > 0 {
                self.pending_shrink.fetch_add(shrink, Ordering::AcqRel);
            }
        }
    }
}

/// Bounded per-host concurrency gate backed by `DashMap<String, Arc<HostSemaphoreSlot>>`.
///
/// All `DashMap` shard guards are dropped strictly before awaiting [`Semaphore::acquire_owned`],
/// preventing lock contention or deadlock across `.await` points. Per-host overrides can shrink
/// concurrency adaptively when upstream returns HTTP 429.
#[derive(Debug, Clone)]
pub struct HostConcurrencyLimiter {
    default_limit: Arc<AtomicUsize>,
    host_overrides: Arc<DashMap<String, usize>>,
    semaphores: Arc<DashMap<String, Arc<HostSemaphoreSlot>>>,
}

impl Default for HostConcurrencyLimiter {
    fn default() -> Self {
        Self::new(DEFAULT_MAX_CONCURRENT_PER_HOST)
    }
}

impl HostConcurrencyLimiter {
    /// Creates a new [`HostConcurrencyLimiter`] with the given default per-host concurrency cap.
    #[must_use]
    pub fn new(default_limit: usize) -> Self {
        Self {
            default_limit: Arc::new(AtomicUsize::new(default_limit.max(1))),
            host_overrides: Arc::new(DashMap::new()),
            semaphores: Arc::new(DashMap::new()),
        }
    }

    /// Returns the configured default per-host concurrency ceiling.
    #[must_use]
    pub fn default_limit(&self) -> usize {
        self.default_limit.load(Ordering::Acquire)
    }

    /// Applies an adaptive per-host concurrency override (e.g. from `SiteProfile.max_in_flight`
    /// or after HTTP 429) without allocating a fresh semaphore.
    pub fn set_host_limit(&self, host: &str, limit: usize) {
        let key = normalize_host_key(host);
        let clamped = limit.max(1);
        self.host_overrides.insert(key.clone(), clamped);
        if let Some(slot) = self.semaphores.get(&key).map(|e| Arc::clone(e.value())) {
            slot.resize_to(clamped.min(self.default_limit.load(Ordering::Acquire).max(1)));
        }
    }

    /// Updates the default per-host concurrency cap live by resizing existing semaphores in-place
    /// without clearing active slots (prevents temporary concurrency doubling and HTTP 429 bursts).
    pub fn set_default_limit(&self, limit: usize) {
        let clamped = limit.max(1);
        let prev = self.default_limit.swap(clamped, Ordering::AcqRel);
        if prev != clamped {
            let entries: Vec<(String, Arc<HostSemaphoreSlot>)> = self
                .semaphores
                .iter()
                .map(|entry| (entry.key().clone(), Arc::clone(entry.value())))
                .collect();
            for (host, slot) in entries {
                let target = self
                    .host_overrides
                    .get(&host)
                    .map_or(clamped, |ov| clamped.min(*ov.value()));
                slot.resize_to(target);
            }
        }
    }

    /// Computes the upstream-safe concurrency cap applied to `host`.
    #[must_use]
    pub fn effective_limit_for_host(&self, host: &str) -> usize {
        let key = normalize_host_key(host);
        let base = self.default_limit.load(Ordering::Acquire).max(1);
        self.host_overrides
            .get(&key)
            .map_or(base, |ov| base.min((*ov.value()).max(1)))
    }

    fn slot_for_host(&self, host: &str) -> Arc<HostSemaphoreSlot> {
        let key = normalize_host_key(host);
        let limit = self.effective_limit_for_host(&key);
        Arc::clone(
            self.semaphores
                .entry(key)
                .or_insert_with(|| Arc::new(HostSemaphoreSlot::new(limit)))
                .value(),
        )
    }

    /// Returns the shared [`Semaphore`] for `host`, releasing the `DashMap` guard before returning.
    #[must_use]
    pub fn semaphore_for_host(&self, host: &str) -> Arc<Semaphore> {
        Arc::clone(&self.slot_for_host(host).sem)
    }

    /// Returns currently available permits for `host` (or its effective limit if unseen).
    #[must_use]
    pub fn available_permits(&self, host: &str) -> usize {
        let key = normalize_host_key(host);
        if let Some(slot) = self.semaphores.get(&key).map(|e| Arc::clone(e.value())) {
            let avail = slot.sem.available_permits();
            let pending = slot.pending_shrink.load(Ordering::Acquire);
            avail.saturating_sub(pending)
        } else {
            self.effective_limit_for_host(&key)
        }
    }

    /// Acquires an owned concurrency permit for `host`, dropping all map guards before `.await`.
    /// # Panics
    ///
    /// Panics if the per-host concurrency semaphore is unexpectedly closed.
    pub async fn acquire(&self, host: &str) -> OwnedSemaphorePermit {
        let slot = self.slot_for_host(host);
        loop {
            let permit = Arc::clone(&slot.sem)
                .acquire_owned()
                .await
                .expect("per-host concurrency semaphore is never closed");
            let pending = slot.pending_shrink.load(Ordering::Acquire);
            if pending > 0
                && slot
                    .pending_shrink
                    .compare_exchange(pending, pending - 1, Ordering::AcqRel, Ordering::Acquire)
                    .is_ok()
            {
                permit.forget();
                continue;
            }
            return permit;
        }
    }
}

/// Per-registrable-domain time-based request pacer enforcing minimum spacing (default 500 ms = max
/// 2 req/s), optional `robots.txt` `Crawl-delay` overrides, `Retry-After` pauses, and foreground
/// priority preference over background/prefetch traffic.
#[derive(Debug, Clone)]
pub struct HostRateLimiter {
    default_interval: Duration,
    domain_intervals: Arc<DashMap<String, Duration>>,
    domain_next_slot: Arc<DashMap<String, Arc<Mutex<Instant>>>>,
}

impl Default for HostRateLimiter {
    fn default() -> Self {
        Self::new(Duration::from_millis(DEFAULT_MIN_DOMAIN_INTERVAL_MS))
    }
}

impl HostRateLimiter {
    /// Creates a new [`HostRateLimiter`] with the specified default per-domain spacing.
    #[must_use]
    pub fn new(default_interval: Duration) -> Self {
        Self {
            default_interval,
            domain_intervals: Arc::new(DashMap::new()),
            domain_next_slot: Arc::new(DashMap::new()),
        }
    }

    /// Overrides minimum request spacing for `host`'s registrable domain (e.g. from `robots.txt`
    /// `Crawl-delay`, clamped to 500 ms ..= 30 s).
    pub fn set_crawl_delay(&self, host: &str, delay: Duration) {
        let key = registrable_domain(host);
        if key.is_empty() {
            return;
        }
        let clamped = delay.clamp(Duration::from_millis(500), Duration::from_secs(30));
        self.domain_intervals.insert(key, clamped);
    }

    /// Pushes the next allowed request slot for `host`'s registrable domain forward by `pause`
    /// (e.g. upon receiving HTTP 429 `Retry-After`).
    pub async fn record_retry_after(&self, host: &str, pause: Duration) {
        let slot_lock = self.slot_lock_for(host);
        let mut slot = slot_lock.lock().await;
        let deadline = Instant::now() + pause;
        if *slot < deadline {
            *slot = deadline;
        }
    }

    /// Returns the effective pacing interval for `host` and `priority`.
    #[must_use]
    pub fn effective_interval(&self, host: &str, priority: RequestPriority) -> Duration {
        let key = registrable_domain(host);
        let base = self
            .domain_intervals
            .get(&key)
            .map_or(self.default_interval, |e| *e.value());
        if base.is_zero() {
            return Duration::ZERO;
        }
        match priority {
            RequestPriority::Foreground => base,
            RequestPriority::Prefetch => base.saturating_mul(3) / 2,
            RequestPriority::Background => base.saturating_mul(2),
        }
    }

    /// Waits for the next time-paced slot for `host`, dropping map guards before sleeping.
    pub async fn wait_turn(&self, host: &str, priority: RequestPriority) {
        let spacing = self.effective_interval(host, priority);
        if spacing.is_zero() {
            return;
        }
        let slot_lock = self.slot_lock_for(host);
        let wait_until = {
            let mut next_slot = slot_lock.lock().await;
            let now = Instant::now();
            let scheduled = (*next_slot).max(now);
            *next_slot = scheduled + spacing;
            scheduled
        };
        if wait_until > Instant::now() {
            tokio::time::sleep_until(wait_until).await;
        }
    }

    fn slot_lock_for(&self, host: &str) -> Arc<Mutex<Instant>> {
        let key = registrable_domain(host);
        let lookup = if key.is_empty() {
            "default".to_owned()
        } else {
            key
        };
        Arc::clone(
            self.domain_next_slot
                .entry(lookup)
                .or_insert_with(|| Arc::new(Mutex::new(Instant::now())))
                .value(),
        )
    }
}

/// Thread-safe global bandwidth throttle shared across all concurrent [`crate::HttpClient`] streams.
///
/// Uses a reservation-based GCRA schedule so N concurrent streams strictly share the exact
/// aggregate byte-per-second ceiling without overlapping sleep windows.
/// A limit of `0` means **unlimited** (zero locking on the hot path).
#[derive(Debug, Clone)]
pub struct BandwidthLimiter {
    bytes_per_sec: Arc<AtomicU64>,
    next_available: Arc<Mutex<Instant>>,
}

impl Default for BandwidthLimiter {
    fn default() -> Self {
        Self::new(0)
    }
}

impl BandwidthLimiter {
    /// Creates a new [`BandwidthLimiter`] with an initial limit in KiB/s (`0` = unlimited).
    pub fn new(limit_kbps: u32) -> Self {
        Self {
            bytes_per_sec: Arc::new(AtomicU64::new(kbps_to_bps(limit_kbps))),
            next_available: Arc::new(Mutex::new(Instant::now())),
        }
    }

    /// Updates the global speed ceiling live (`0` = unlimited).
    pub fn set_limit_kbps(&self, limit_kbps: u32) {
        self.bytes_per_sec
            .store(kbps_to_bps(limit_kbps), Ordering::Release);
    }

    /// Returns the currently configured speed limit in KiB/s (`0` = unlimited).
    pub fn limit_kbps(&self) -> u32 {
        let bps = self.bytes_per_sec.load(Ordering::Acquire);
        u32::try_from(bps / 1024).unwrap_or(MAX_SPEED_LIMIT_KBPS)
    }

    /// Reserves aggregate bandwidth for `bytes` downloaded and sleeps outside the lock if needed.
    pub async fn acquire(&self, bytes: usize) {
        if bytes == 0 {
            return;
        }
        let bps = self.bytes_per_sec.load(Ordering::Acquire);
        if bps == 0 {
            return;
        }

        let cost_us = u128::try_from(bytes)
            .unwrap_or(u128::MAX)
            .saturating_mul(1_000_000)
            .div_ceil(u128::from(bps));
        let cost = Duration::from_micros(u64::try_from(cost_us).unwrap_or(5_000_000));

        let wait_dur = {
            let mut slot = self.next_available.lock().await;
            let now = Instant::now();
            let floor = now.checked_sub(MAX_BURST_WINDOW).unwrap_or(now);
            let start = (*slot).max(floor);
            let finish = start + cost;
            *slot = finish;
            finish.saturating_duration_since(now)
        };

        if !wait_dur.is_zero() {
            tokio::time::sleep(wait_dur).await;
        }
    }
}

fn kbps_to_bps(limit_kbps: u32) -> u64 {
    if limit_kbps == 0 {
        0
    } else {
        u64::from(limit_kbps.min(MAX_SPEED_LIMIT_KBPS)).saturating_mul(1024)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn unlimited_limiter_does_not_delay() {
        let limiter = BandwidthLimiter::new(0);
        let started = Instant::now();
        limiter.acquire(512 * 1024).await;
        assert!(
            started.elapsed() < Duration::from_millis(80),
            "unlimited mode must return immediately"
        );
    }

    #[tokio::test]
    async fn aggregate_limit_throttles_concurrent_streams() {
        // Limit: 64 KiB/s. Two concurrent streams acquiring 24 KiB each = 48 KiB total.
        // At 64 KiB/s with 200ms burst credit (~12.8 KiB), net paced transfer >= 35.2 KiB -> >= 550ms.
        let limiter = BandwidthLimiter::new(64);
        let started = Instant::now();
        let a = limiter.clone();
        let b = limiter.clone();
        let ((), ()) = tokio::join!(a.acquire(24 * 1024), b.acquire(24 * 1024));
        let elapsed = started.elapsed();
        assert!(
            elapsed >= Duration::from_millis(450),
            "concurrent transfers must obey aggregate speed limit (elapsed: {elapsed:?})"
        );
    }

    #[tokio::test]
    async fn per_host_concurrency_limiter_enforces_ceiling_and_isolates_hosts() {
        let limiter = HostConcurrencyLimiter::new(4);
        limiter.set_host_limit("throttled.example.org", 2);
        assert_eq!(
            limiter.effective_limit_for_host("throttled.example.org"),
            2,
            "explicit adaptive per-host override must clamp concurrency to 2"
        );
        assert_eq!(
            limiter.effective_limit_for_host("example.org"),
            4,
            "general external hosts must use configured 4-permit cap"
        );

        let active_host = Arc::new(AtomicUsize::new(0));
        let peak_host = Arc::new(AtomicUsize::new(0));
        let mut host_tasks = Vec::new();
        for _ in 0..8 {
            let lim = limiter.clone();
            let active = Arc::clone(&active_host);
            let peak = Arc::clone(&peak_host);
            host_tasks.push(tokio::spawn(async move {
                let _permit = lim.acquire("THROTTLED.EXAMPLE.ORG").await;
                let now = active.fetch_add(1, Ordering::SeqCst) + 1;
                peak.fetch_max(now, Ordering::SeqCst);
                tokio::time::sleep(Duration::from_millis(20)).await;
                active.fetch_sub(1, Ordering::SeqCst);
            }));
        }
        for handle in host_tasks {
            handle.await.expect("concurrency task must not panic");
        }
        assert!(
            peak_host.load(Ordering::SeqCst) <= 2,
            "peak concurrent requests must never exceed adaptive cap (got {})",
            peak_host.load(Ordering::SeqCst)
        );
        assert_eq!(
            limiter.available_permits("throttled.example.org"),
            2,
            "all permits must be released after tasks complete"
        );

        // Exhaust host A completely and verify host B still acquires immediately.
        let p1 = limiter.acquire("host-a.example.org").await;
        let p2 = limiter.acquire("host-a.example.org").await;
        let p3 = limiter.acquire("host-a.example.org").await;
        let p4 = limiter.acquire("host-a.example.org").await;
        assert_eq!(
            limiter.available_permits("host-a.example.org"),
            0,
            "host A must have 0 free permits at ceiling"
        );
        let _host_b_permit = tokio::time::timeout(
            Duration::from_millis(100),
            limiter.acquire("host-b.example.org"),
        )
        .await
        .expect("different host must not be blocked by saturated host A");
        drop((p1, p2, p3, p4));
        assert_eq!(
            limiter.available_permits("host-a.example.org"),
            4,
            "dropping permits must immediately restore host A capacity"
        );
    }

    #[tokio::test]
    async fn set_default_limit_resizes_in_place_without_doubling_concurrency() {
        let limiter = HostConcurrencyLimiter::new(4);
        let p1 = limiter.acquire("resize.example.org").await;
        let p2 = limiter.acquire("resize.example.org").await;
        assert_eq!(limiter.available_permits("resize.example.org"), 2);

        // Shrink limit from 4 -> 2 while 2 permits are held: 0 permits must remain free!
        limiter.set_default_limit(2);
        assert_eq!(limiter.available_permits("resize.example.org"), 0);
        let blocked = tokio::time::timeout(
            Duration::from_millis(50),
            limiter.acquire("resize.example.org"),
        )
        .await;
        assert!(
            blocked.is_err(),
            "shrinking limit must not allocate a fresh semaphore and double concurrency"
        );

        drop((p1, p2));
        assert_eq!(limiter.available_permits("resize.example.org"), 2);

        // Grow limit from 2 -> 5: 5 permits become available immediately.
        limiter.set_default_limit(5);
        assert_eq!(limiter.available_permits("resize.example.org"), 5);
    }
}
