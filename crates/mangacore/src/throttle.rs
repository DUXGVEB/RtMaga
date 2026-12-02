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

use crate::source::jp::is_jp_portal_or_cdn_host;

/// Maximum configurable speed limit in KiB/s (100 MiB/s).
pub const MAX_SPEED_LIMIT_KBPS: u32 = 102_400;

/// Conservative default maximum concurrent fetches per general external host.
pub const DEFAULT_MAX_CONCURRENT_PER_HOST: usize = 4;

/// Conservative maximum concurrent fetches per Japanese official manga portal or CDN host.
pub const JP_PORTAL_MAX_CONCURRENT_PER_HOST: usize = 3;

/// Maximum burst credit window (200ms) so idle connections start responsively without spikes.
const MAX_BURST_WINDOW: Duration = Duration::from_millis(200);

/// Bounded per-host concurrency gate backed by `DashMap<String, Arc<Semaphore>>`.
///
/// All `DashMap` shard guards are dropped strictly before awaiting [`Semaphore::acquire_owned`],
/// preventing lock contention or deadlock across `.await` points. Japanese official portals and
/// their image CDNs are automatically clamped to [`JP_PORTAL_MAX_CONCURRENT_PER_HOST`] so rapid
/// page preloading never triggers upstream rate limiting.
#[derive(Debug, Clone)]
pub struct HostConcurrencyLimiter {
    default_limit: Arc<AtomicUsize>,
    semaphores: Arc<DashMap<String, Arc<Semaphore>>>,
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
            semaphores: Arc::new(DashMap::new()),
        }
    }

    /// Returns the configured default per-host concurrency ceiling.
    #[must_use]
    pub fn default_limit(&self) -> usize {
        self.default_limit.load(Ordering::Acquire)
    }

    /// Updates the default per-host concurrency cap live and resets cached host semaphores
    /// whenever the ceiling changes.
    pub fn set_default_limit(&self, limit: usize) {
        let clamped = limit.max(1);
        let prev = self.default_limit.swap(clamped, Ordering::AcqRel);
        if prev != clamped {
            self.semaphores.clear();
        }
    }

    /// Computes the upstream-safe concurrency cap applied to `host`.
    #[must_use]
    pub fn effective_limit_for_host(&self, host: &str) -> usize {
        let key = normalize_host_key(host);
        let base = self.default_limit.load(Ordering::Acquire).max(1);
        if is_jp_portal_or_cdn_host(&key) {
            base.min(JP_PORTAL_MAX_CONCURRENT_PER_HOST)
        } else {
            base
        }
    }

    /// Returns the shared [`Semaphore`] for `host`, releasing the `DashMap` guard before returning.
    #[must_use]
    pub fn semaphore_for_host(&self, host: &str) -> Arc<Semaphore> {
        let key = normalize_host_key(host);
        let limit = self.effective_limit_for_host(&key);
        Arc::clone(
            self.semaphores
                .entry(key)
                .or_insert_with(|| Arc::new(Semaphore::new(limit)))
                .value(),
        )
    }

    /// Returns currently available permits for `host` (or its effective limit if unseen).
    #[must_use]
    pub fn available_permits(&self, host: &str) -> usize {
        let key = normalize_host_key(host);
        if let Some(sem) = self.semaphores.get(&key).map(|e| Arc::clone(e.value())) {
            sem.available_permits()
        } else {
            self.effective_limit_for_host(&key)
        }
    }

    /// Acquires an owned concurrency permit for `host`, dropping all map guards before `.await`.
    /// # Panics
    ///
    /// Panics if the per-host concurrency semaphore is unexpectedly closed.
    pub async fn acquire(&self, host: &str) -> OwnedSemaphorePermit {
        let sem = self.semaphore_for_host(host);
        sem.acquire_owned()
            .await
            .expect("per-host concurrency semaphore is never closed")
    }
}

fn normalize_host_key(host: &str) -> String {
    let trimmed = host.trim();
    if trimmed.is_empty() {
        "default".to_owned()
    } else {
        trimmed.to_ascii_lowercase()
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
        assert_eq!(
            limiter.effective_limit_for_host("shonenjumpplus.com"),
            JP_PORTAL_MAX_CONCURRENT_PER_HOST,
            "JP portals must clamp to conservative 3-permit cap"
        );
        assert_eq!(
            limiter.effective_limit_for_host("cdn-ak-img.shonenjumpplus.com"),
            JP_PORTAL_MAX_CONCURRENT_PER_HOST,
            "JP portal image CDNs must inherit conservative 3-permit cap"
        );
        assert_eq!(
            limiter.effective_limit_for_host("example.org"),
            4,
            "general external hosts must use configured 4-permit cap"
        );

        let active_jp = Arc::new(AtomicUsize::new(0));
        let peak_jp = Arc::new(AtomicUsize::new(0));
        let mut jp_tasks = Vec::new();
        for _ in 0..10 {
            let lim = limiter.clone();
            let active = Arc::clone(&active_jp);
            let peak = Arc::clone(&peak_jp);
            jp_tasks.push(tokio::spawn(async move {
                let _permit = lim.acquire("SHONENJUMPPLUS.COM").await;
                let now = active.fetch_add(1, Ordering::SeqCst) + 1;
                peak.fetch_max(now, Ordering::SeqCst);
                tokio::time::sleep(Duration::from_millis(20)).await;
                active.fetch_sub(1, Ordering::SeqCst);
            }));
        }
        for handle in jp_tasks {
            handle.await.expect("jp concurrency task must not panic");
        }
        assert!(
            peak_jp.load(Ordering::SeqCst) <= JP_PORTAL_MAX_CONCURRENT_PER_HOST,
            "peak concurrent JP portal requests must never exceed cap (got {})",
            peak_jp.load(Ordering::SeqCst)
        );
        assert_eq!(
            limiter.available_permits("shonenjumpplus.com"),
            JP_PORTAL_MAX_CONCURRENT_PER_HOST,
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
}
