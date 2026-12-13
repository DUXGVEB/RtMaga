//! Polite HTTP client with cookie jar, per-host concurrency limits, retries, SSRF checks,
//! and optional application-internal HTTP/HTTPS/SOCKS5 (`socks5h://`) proxy routing.

use std::collections::BTreeMap;
use std::fmt;
use std::net::{IpAddr, Ipv4Addr};
use std::sync::atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering};
use std::sync::{Arc, RwLock};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use bytes::Bytes;
use dashmap::DashMap;
use reqwest::cookie::{CookieStore as _, Jar};
use reqwest::header::{
    ACCEPT, ACCEPT_LANGUAGE, CACHE_CONTROL, CONTENT_TYPE, COOKIE, ETAG, HeaderMap, HeaderName,
    HeaderValue, IF_MODIFIED_SINCE, IF_NONE_MATCH, LAST_MODIFIED, REFERER, RETRY_AFTER, USER_AGENT,
};
use reqwest::{Client, StatusCode};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use tokio::sync::{Notify, OwnedSemaphorePermit, Semaphore};
use tracing::{debug, warn};
use url::Url;

use crate::diagnostics::SourceErrorCode;
use crate::doh::{DohConfig, DohResolver};
use crate::error::{ClassifiedFailureDetail, ScrapeError};
use crate::network_foundation::{
    CacheTtlClass, ClearanceStore, ConditionalFetchOutcome, HttpValidatorEntry,
    InMemoryValidatorStore, RobotsDirectives, hash_url_key, parse_cache_control, parse_robots_txt,
};
use crate::resolver::{ImageValidationError, inspect_image_bytes};
use crate::throttle::{
    BandwidthLimiter, DEFAULT_MAX_CONCURRENT_PER_HOST, DEFAULT_MIN_DOMAIN_INTERVAL_MS,
    HostConcurrencyLimiter, HostRateLimiter,
};

/// Realistic desktop browser User-Agent used for page and image requests.
pub const DEFAULT_USER_AGENT: &str = "Mozilla/5.0 (Windows NT 10.0; Win64; x64) \
    AppleWebKit/537.36 (KHTML, like Gecko) Chrome/136.0.0.0 Safari/537.36";

/// TCP + TLS handshake timeout so dead origins or mirrors fail fast.
const DEFAULT_CONNECT_TIMEOUT: Duration = Duration::from_secs(6);

/// Maximum request timeout for page and image downloads.
const DEFAULT_TIMEOUT: Duration = Duration::from_secs(18);

/// Timeout used for explicit proxy connectivity & latency checks.
const PROXY_TEST_TIMEOUT: Duration = Duration::from_secs(10);

/// Maximum number of retry attempts on transient 5xx, 429, or transport errors.
const MAX_RETRIES: u8 = 3;

/// Maximum `Retry-After` or adaptive rate-limit wait honored for a single request.
const MAX_RETRY_AFTER_SECS: u64 = 15;

/// Duration a host stays adaptively throttled after returning HTTP 429.
const ADAPTIVE_429_WINDOW: Duration = Duration::from_secs(60);

/// Maximum concurrent low-priority background network requests across the client.
const BG_MAX_CONCURRENT_REQUESTS: usize = 2;

/// Default maximum concurrent requests allowed per remote host.
const DEFAULT_MAX_CONN_PER_HOST: usize = 4;

/// Maximum HTML document payload buffered in memory (16 MiB).
const MAX_HTML_BYTES: usize = 16 * 1024 * 1024;

/// Maximum single image payload buffered in memory (32 MiB).
const MAX_IMAGE_BYTES: usize = 32 * 1024 * 1024;

/// Supported application-internal proxy protocols.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
#[non_exhaustive]
pub enum ProxyProtocol {
    /// Standard HTTP CONNECT / forward proxy.
    #[default]
    Http,
    /// TLS-encrypted HTTPS proxy.
    Https,
    /// SOCKS5 proxy using remote DNS resolution (`socks5h://`) to prevent local DNS leaks.
    Socks5,
}

impl ProxyProtocol {
    /// Returns the `reqwest` proxy URL scheme (uses `socks5h` for SOCKS5 remote DNS).
    pub fn as_reqwest_scheme(self) -> &'static str {
        match self {
            Self::Http => "http",
            Self::Https => "https",
            Self::Socks5 => "socks5h",
        }
    }

    /// Returns the Chromium `--proxy-server` scheme string.
    pub fn as_chromium_scheme(self) -> &'static str {
        match self {
            Self::Http => "http",
            Self::Https => "https",
            Self::Socks5 => "socks5",
        }
    }
}

/// Connection parameters for a single HTTP, HTTPS, or SOCKS5 proxy server.
#[derive(Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct ProxyEndpoint {
    /// Proxy protocol (`http`, `https`, or `socks5`).
    pub protocol: ProxyProtocol,
    /// Proxy hostname or IP address.
    pub host: String,
    /// Proxy TCP port (`1..=65535`).
    pub port: u16,
    /// Optional proxy authentication username.
    pub username: Option<String>,
    /// Optional proxy authentication password (never logged).
    pub password: Option<String>,
}

impl fmt::Debug for ProxyEndpoint {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("ProxyEndpoint")
            .field("protocol", &self.protocol)
            .field("host", &self.host)
            .field("port", &self.port)
            .field("username", &self.username.as_deref().map(|_| "<redacted>"))
            .field("password", &self.password.as_deref().map(|_| "<redacted>"))
            .finish()
    }
}

impl ProxyEndpoint {
    /// Returns `true` when both `host` and `port` are populated.
    pub fn is_configured(&self) -> bool {
        !self.host.trim().is_empty() && self.port > 0
    }

    /// Validates that the proxy host and port are syntactically safe and well-formed.
    ///
    /// # Errors
    ///
    /// Returns [`ScrapeError::Proxy`] if host or port is missing or contains disallowed characters.
    pub fn validate(&self) -> Result<(), ScrapeError> {
        let host = self.host.trim();
        if host.is_empty() {
            return Err(ScrapeError::Proxy("proxy host is empty".to_owned()));
        }
        if self.port == 0 {
            return Err(ScrapeError::Proxy(
                "proxy port must be 1..=65535".to_owned(),
            ));
        }
        if host.chars().any(|c| {
            c.is_whitespace() || c.is_control() || matches!(c, '@' | '/' | '\\' | '?' | '#')
        }) {
            return Err(ScrapeError::Proxy(
                "proxy host contains invalid characters".to_owned(),
            ));
        }
        Ok(())
    }

    /// Returns a credential-free `scheme://host:port` string safe for logs and UI display.
    ///
    /// # Errors
    ///
    /// Returns [`ScrapeError::Proxy`] if the endpoint is invalid.
    pub fn sanitized_url(&self) -> Result<String, ScrapeError> {
        self.validate()?;
        let host = self.host.trim();
        let host_fmt = if host.contains(':') && !host.starts_with('[') {
            format!("[{host}]")
        } else {
            host.to_owned()
        };
        Ok(format!(
            "{}://{host_fmt}:{}",
            self.protocol.as_reqwest_scheme(),
            self.port
        ))
    }

    fn to_reqwest_proxy(&self) -> Result<reqwest::Proxy, ScrapeError> {
        let url = self.sanitized_url()?;
        let mut proxy = reqwest::Proxy::all(&url)
            .map_err(|e| ScrapeError::Proxy(redact_secrets(&e.to_string(), self)))?;
        if let Some(user) = self.username.as_deref().map(str::trim)
            && !user.is_empty()
        {
            let pass = self.password.as_deref().unwrap_or("");
            proxy = proxy.basic_auth(user, pass);
        }
        Ok(proxy)
    }

    fn cache_key(&self) -> String {
        let mut hasher = Sha256::new();
        hasher.update(self.protocol.as_reqwest_scheme().as_bytes());
        hasher.update(b"|");
        hasher.update(self.host.trim().to_ascii_lowercase().as_bytes());
        hasher.update(b"|");
        hasher.update(self.port.to_be_bytes());
        hasher.update(b"|");
        hasher.update(self.username.as_deref().unwrap_or("").as_bytes());
        hasher.update(b"|");
        hasher.update(self.password.as_deref().unwrap_or("").as_bytes());
        let digest = hasher.finalize();
        let mut out = String::with_capacity(64);
        for b in digest {
            use std::fmt::Write;
            let _ = write!(&mut out, "{b:02x}");
        }
        out
    }

    /// Returns Chromium `--proxy-server` and optional DNS-leak prevention resolver flags.
    pub fn chromium_args(&self) -> Option<(String, Option<String>)> {
        self.validate().ok()?;
        let host = self.host.trim();
        let host_fmt = if host.contains(':') && !host.starts_with('[') {
            format!("[{host}]")
        } else {
            host.to_owned()
        };
        let proxy_arg = format!(
            "--proxy-server={}://{host_fmt}:{}",
            self.protocol.as_chromium_scheme(),
            self.port
        );
        let resolver_arg = if self.protocol == ProxyProtocol::Socks5 {
            Some(format!(
                "--host-resolver-rules=MAP * ~NOTFOUND , EXCLUDE {host}"
            ))
        } else {
            None
        };
        Some((proxy_arg, resolver_arg))
    }
}

/// Routing policy for a specific manga source domain.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
#[non_exhaustive]
pub enum DomainRuleAction {
    /// Follow the global proxy enabled/disabled setting.
    #[default]
    UseDefault,
    /// Always route this domain through the configured global proxy (even if global mode is Direct).
    ForceProxy,
    /// Always connect directly to this domain (bypass global proxy).
    ForceDirect,
    /// Route this domain through its own custom [`ProxyEndpoint`].
    CustomProxy,
}

/// Per-source / per-domain proxy routing override.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct DomainProxyRule {
    /// Domain name to match (matches exact domain and subdomains, e.g. `example.org`).
    pub domain: String,
    /// Routing action applied to matching requests.
    pub action: DomainRuleAction,
    /// Dedicated proxy endpoint used when `action` is [`DomainRuleAction::CustomProxy`].
    pub custom_proxy: Option<ProxyEndpoint>,
}

/// Application-internal proxy configuration.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct ProxyConfig {
    /// `false` (default) = Direct Mode; `true` = Global Proxy Mode.
    pub enabled: bool,
    /// Default proxy endpoint used when global mode or `ForceProxy` rules apply.
    pub default_proxy: ProxyEndpoint,
    /// Fail-closed by default (`false`) so failed proxy requests never leak the real IP.
    pub allow_direct_fallback: bool,
    /// Optional per-domain routing overrides.
    pub domain_rules: Vec<DomainProxyRule>,
}

impl ProxyConfig {
    /// Cleans whitespace and bounds rule counts for safe storage and matching.
    #[must_use]
    pub fn sanitized(mut self) -> Self {
        self.default_proxy.host = self.default_proxy.host.trim().to_owned();
        if let Some(u) = self.default_proxy.username.as_mut() {
            *u = u.trim().to_owned();
            if u.is_empty() {
                self.default_proxy.username = None;
            }
        }
        self.domain_rules.truncate(128);
        self.domain_rules.retain_mut(|rule| {
            rule.domain = normalize_domain_pattern(&rule.domain);
            if let Some(custom) = rule.custom_proxy.as_mut() {
                custom.host = custom.host.trim().to_owned();
                if let Some(u) = custom.username.as_mut() {
                    *u = u.trim().to_owned();
                    if u.is_empty() {
                        custom.username = None;
                    }
                }
            }
            !rule.domain.is_empty()
        });
        self
    }

    fn match_explicit_rule(&self, url: &Url) -> Option<&DomainProxyRule> {
        let host = url.host_str().unwrap_or("").to_ascii_lowercase();
        self.domain_rules
            .iter()
            .filter(|r| {
                r.action != DomainRuleAction::UseDefault && domain_matches(&host, &r.domain)
            })
            .max_by_key(|r| r.domain.len())
    }

    fn apply_rule(&self, rule: &DomainProxyRule) -> Option<(ProxyEndpoint, bool)> {
        match rule.action {
            DomainRuleAction::ForceDirect => None,
            DomainRuleAction::ForceProxy => {
                Some((self.default_proxy.clone(), self.allow_direct_fallback))
            }
            DomainRuleAction::CustomProxy => {
                let ep = rule
                    .custom_proxy
                    .clone()
                    .filter(ProxyEndpoint::is_configured)
                    .unwrap_or_else(|| self.default_proxy.clone());
                Some((ep, self.allow_direct_fallback))
            }
            DomainRuleAction::UseDefault => {
                if self.enabled {
                    Some((self.default_proxy.clone(), self.allow_direct_fallback))
                } else {
                    None
                }
            }
        }
    }

    /// Resolves whether `url` should route directly or through a specific [`ProxyEndpoint`].
    pub fn resolve_for_url(&self, url: &Url) -> Option<(ProxyEndpoint, bool)> {
        if let Some(rule) = self.match_explicit_rule(url) {
            return self.apply_rule(rule);
        }
        if self.enabled {
            Some((self.default_proxy.clone(), self.allow_direct_fallback))
        } else {
            None
        }
    }

    /// Resolves proxy routing for an image request: checks explicit domain rules on `image_url`
    /// first, then explicit domain rules on `referer` (so CDN images inherit their manga site's
    /// `ForceProxy`, `CustomProxy`, or `ForceDirect` rule), before falling back to global mode.
    pub fn resolve_for_image(
        &self,
        image_url: &Url,
        referer: Option<&Url>,
    ) -> Option<(ProxyEndpoint, bool)> {
        if let Some(rule) = self.match_explicit_rule(image_url) {
            return self.apply_rule(rule);
        }
        if let Some(ref_url) = referer
            && let Some(rule) = self.match_explicit_rule(ref_url)
        {
            return self.apply_rule(rule);
        }
        if self.enabled {
            Some((self.default_proxy.clone(), self.allow_direct_fallback))
        } else {
            None
        }
    }
}

/// Result returned by [`HttpClient::test_proxy`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ProxyTestResult {
    /// `true` when the request reached the target through the proxy.
    pub ok: bool,
    /// Round-trip latency in milliseconds.
    pub latency_ms: u64,
    /// HTTP status code received from the target, if any.
    pub status_code: Option<u16>,
    /// Target URL that was probed.
    pub target_url: String,
    /// Credential-free proxy descriptor (`scheme://host:port`).
    pub via_proxy: String,
    /// Sanitized error reason when `ok` is `false`.
    pub error: Option<String>,
}

/// Configuration for [`HttpClient`].
#[derive(Debug, Clone)]
pub struct HttpPolicy {
    /// User-Agent header sent with every request.
    pub user_agent: String,
    /// Per-request timeout.
    pub timeout: Duration,
    /// Maximum concurrent requests to any single host.
    pub max_conn_per_host: usize,
    /// Initial application-internal proxy configuration (defaults to Direct Mode).
    pub proxy: ProxyConfig,
    /// Initial in-app DNS-over-HTTPS (`DoH`) provider configuration.
    pub doh: DohConfig,
    /// Global aggregate download speed limit in KiB/s (`0` = unlimited).
    pub speed_limit_kbps: u32,
    /// Permit loopback/private/link-local hosts in test and debug builds only (UP1.9).
    /// Always forced `false` in release builds to preserve strict SSRF protection.
    pub allow_local_sources: bool,
    /// Optional per-domain minimum inter-request spacing in milliseconds.
    /// Defaults to `500 ms` (max 2 req/s) for public hosts; `None` disables pacing on local mocks
    /// unless explicitly configured.
    pub min_domain_interval_ms: Option<u64>,
}

impl Default for HttpPolicy {
    fn default() -> Self {
        Self {
            user_agent: DEFAULT_USER_AGENT.to_owned(),
            timeout: DEFAULT_TIMEOUT,
            max_conn_per_host: DEFAULT_MAX_CONN_PER_HOST,
            proxy: ProxyConfig::default(),
            doh: DohConfig::default(),
            speed_limit_kbps: 0,
            allow_local_sources: false,
            min_domain_interval_ms: None,
        }
    }
}

/// An HTML or JSON response downloaded by [`HttpClient`].
#[derive(Debug, Clone)]
pub struct FetchedPage {
    /// Final URL after following redirects.
    pub final_url: Url,
    /// Decoded response body text.
    pub html: String,
    /// HTTP status code received from the upstream server.
    pub status: u16,
    /// Normalized media type parsed from `Content-Type` (e.g. `"text/html"`, `"application/json"`).
    pub content_type: Option<String>,
    /// Measured payload byte size read from the upstream body.
    pub response_bytes: usize,
    /// Raw HTTP `Link` response headers (used by L2 preload image discovery).
    pub link_headers: Vec<String>,
    /// Canonical `encoding_rs` label detected when decoding the response body.
    pub detected_encoding: Option<String>,
}

/// Raw binary response downloaded for an image resource.
#[derive(Debug, Clone)]
pub struct FetchedBytes {
    /// Raw image payload.
    pub bytes: Bytes,
    /// MIME content type (e.g. `"image/jpeg"`).
    pub content_type: String,
}

/// Scheduling priority for outbound HTTP requests.
///
/// User-visible foreground requests always take precedence over prefetch and background traffic.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
#[non_exhaustive]
pub enum RequestPriority {
    /// Active user-visible request (current screen, clicked manga, visible chapter pages).
    #[default]
    Foreground,
    /// Speculative preloading for nearby pages, next chapter, or next catalog page.
    Prefetch,
    /// Low-priority background maintenance (update checks, cover hydration, source probes).
    Background,
}

/// Controls binary validation for [`HttpClient::fetch_image_with_headers`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
#[non_exhaustive]
pub enum ImageValidationMode {
    /// Validate image MIME type and binary magic-byte headers immediately during HTTP read.
    #[default]
    StrictMagicBytes,
}

/// Per-call tuning options for [`HttpClient::fetch_image_with_options`].
#[derive(Debug, Clone, Copy, Default)]
pub struct ImageFetchOptions {
    /// Scheduling priority for this image request.
    pub priority: RequestPriority,
    /// Optional override for retry count (e.g. `Some(1)` for fail-fast primary URLs with mirrors).
    pub max_retries: Option<u8>,
    /// Optional override for per-request timeout.
    pub timeout: Option<Duration>,
}

/// Lightweight cooperative cancellation handle backed by a `tokio::sync::watch` channel.
///
/// Cloning shares the same cancellation signal; calling [`Self::cancel`] wakes all pending
/// waiters and immediately aborts in-flight HTTP fetches, retry sleeps, and semaphore waits
/// attached to an [`HttpClient`] created via [`HttpClient::with_cancellation`].
#[derive(Debug, Clone)]
pub struct CancellationToken {
    tx: Arc<tokio::sync::watch::Sender<bool>>,
    rx: tokio::sync::watch::Receiver<bool>,
}

impl Default for CancellationToken {
    fn default() -> Self {
        Self::new()
    }
}

impl CancellationToken {
    /// Creates an active (uncancelled) [`CancellationToken`].
    #[must_use]
    pub fn new() -> Self {
        let (tx, rx) = tokio::sync::watch::channel(false);
        Self {
            tx: Arc::new(tx),
            rx,
        }
    }

    /// Signals cancellation to all clones and waiters.
    pub fn cancel(&self) {
        let _ = self.tx.send(true);
    }

    /// Returns `true` once [`Self::cancel`] has been invoked.
    #[must_use]
    pub fn is_cancelled(&self) -> bool {
        *self.rx.borrow()
    }

    /// Resolves immediately if already cancelled, or waits until [`Self::cancel`] is called.
    pub async fn cancelled(&self) {
        let mut rx = self.rx.clone();
        if *rx.borrow() {
            return;
        }
        while rx.changed().await.is_ok() {
            if *rx.borrow() {
                return;
            }
        }
    }
}

async fn race_cancel<T, Fut>(cancel: Option<&CancellationToken>, fut: Fut) -> Result<T, ScrapeError>
where
    Fut: std::future::Future<Output = Result<T, ScrapeError>>,
{
    let Some(token) = cancel else {
        return fut.await;
    };
    if token.is_cancelled() {
        return Err(ScrapeError::Cancelled);
    }
    tokio::select! {
        biased;
        () = token.cancelled() => Err(ScrapeError::Cancelled),
        res = fut => res,
    }
}

/// Shared HTTP client with cookie jar, per-host concurrency limiting, priority scheduling,
/// adaptive HTTP 429 throttling, in-flight deduplication, cooperative cancellation, and
/// optional proxy routing.
#[derive(Debug, Clone)]
pub struct HttpClient {
    inner: Arc<HttpClientInner>,
    default_priority: RequestPriority,
    cancel: Option<CancellationToken>,
}

/// Cloneable error summary shared across single-flight coalesced callers without degrading
/// structured errors (e.g. HTTP 404, 429, timeout, or paywall) into generic proxy errors.
#[derive(Debug, Clone)]
enum SharedFlightError {
    RateLimited {
        url: String,
        retry_after_secs: Option<u64>,
    },
    HttpStatus {
        status: u16,
        url: Url,
    },
    Timeout {
        url: Url,
        timeout_secs: u64,
    },
    Blocked {
        host: String,
        url: Url,
    },
    AccessRestricted {
        host: String,
        url: String,
        status: u16,
        detail: String,
    },
    ApiFailure {
        service: String,
        url: String,
        status: Option<u16>,
        detail: String,
    },
    InvalidImageFormat {
        url: Url,
        detail: String,
    },
    CorruptedData {
        detail: String,
    },
    DisallowedHost(String),
    DnsFailure {
        host: String,
        url: String,
        detail: String,
    },
    TlsFailure {
        host: String,
        url: String,
        detail: String,
    },
    Proxy(String),
    Cancelled,
    Classified(Box<ClassifiedFailureDetail>),
    Other(String),
}

impl SharedFlightError {
    fn from_scrape_error(err: &ScrapeError) -> Self {
        match err {
            ScrapeError::RateLimited {
                url,
                retry_after_secs,
            } => Self::RateLimited {
                url: url.clone(),
                retry_after_secs: *retry_after_secs,
            },
            ScrapeError::HttpStatus { status, url } => Self::HttpStatus {
                status: *status,
                url: url.clone(),
            },
            ScrapeError::Timeout { url, timeout_secs } => Self::Timeout {
                url: url.clone(),
                timeout_secs: *timeout_secs,
            },
            ScrapeError::Blocked { host, url } => Self::Blocked {
                host: host.clone(),
                url: url.clone(),
            },
            ScrapeError::AccessRestricted {
                host,
                url,
                status,
                detail,
            } => Self::AccessRestricted {
                host: host.clone(),
                url: url.clone(),
                status: *status,
                detail: detail.clone(),
            },
            ScrapeError::ApiFailure {
                service,
                url,
                status,
                detail,
            } => Self::ApiFailure {
                service: service.clone(),
                url: url.clone(),
                status: *status,
                detail: detail.clone(),
            },
            ScrapeError::InvalidImageFormat { url, detail } => Self::InvalidImageFormat {
                url: url.clone(),
                detail: detail.clone(),
            },
            ScrapeError::CorruptedData { detail } => Self::CorruptedData {
                detail: detail.clone(),
            },
            ScrapeError::DisallowedHost(host) => Self::DisallowedHost(host.clone()),
            ScrapeError::DnsFailure { host, url, detail } => Self::DnsFailure {
                host: host.clone(),
                url: url.clone(),
                detail: detail.clone(),
            },
            ScrapeError::TlsFailure { host, url, detail } => Self::TlsFailure {
                host: host.clone(),
                url: url.clone(),
                detail: detail.clone(),
            },
            ScrapeError::Proxy(msg) => Self::Proxy(msg.clone()),
            ScrapeError::Cancelled => Self::Cancelled,
            ScrapeError::Classified(detail) => Self::Classified(detail.clone()),
            other => Self::Other(other.to_string()),
        }
    }

    fn into_scrape_error(self) -> ScrapeError {
        match self {
            Self::RateLimited {
                url,
                retry_after_secs,
            } => ScrapeError::RateLimited {
                url,
                retry_after_secs,
            },
            Self::HttpStatus { status, url } => ScrapeError::HttpStatus { status, url },
            Self::Timeout { url, timeout_secs } => ScrapeError::Timeout { url, timeout_secs },
            Self::Blocked { host, url } => ScrapeError::Blocked { host, url },
            Self::AccessRestricted {
                host,
                url,
                status,
                detail,
            } => ScrapeError::AccessRestricted {
                host,
                url,
                status,
                detail,
            },
            Self::ApiFailure {
                service,
                url,
                status,
                detail,
            } => ScrapeError::ApiFailure {
                service,
                url,
                status,
                detail,
            },
            Self::InvalidImageFormat { url, detail } => {
                ScrapeError::InvalidImageFormat { url, detail }
            }
            Self::CorruptedData { detail } => ScrapeError::CorruptedData { detail },
            Self::DisallowedHost(host) => ScrapeError::DisallowedHost(host),
            Self::DnsFailure { host, url, detail } => ScrapeError::DnsFailure { host, url, detail },
            Self::TlsFailure { host, url, detail } => ScrapeError::TlsFailure { host, url, detail },
            Self::Proxy(msg) | Self::Other(msg) => ScrapeError::Proxy(msg),
            Self::Cancelled => ScrapeError::Cancelled,
            Self::Classified(detail) => ScrapeError::Classified(detail),
        }
    }
}

struct InFlightGuard<'a, T> {
    map: &'a InFlightMap<T>,
    key: String,
    active: bool,
}

impl<T> Drop for InFlightGuard<'_, T> {
    fn drop(&mut self) {
        if self.active {
            self.map.remove(&self.key);
        }
    }
}

/// Coalesces identical concurrent requests into a single upstream execution.
///
/// If the leader task is cancelled or panics before publishing a result, [`InFlightGuard`]
/// removes the stale entry on drop and waiting followers loop back to elect exactly one new
/// leader rather than stampeding upstream simultaneously.
async fn dedup_inflight<T, F, Fut>(
    map: &InFlightMap<T>,
    key: String,
    cancel: Option<&CancellationToken>,
    fetch: F,
) -> Result<T, ScrapeError>
where
    T: Clone,
    F: FnOnce() -> Fut,
    Fut: std::future::Future<Output = Result<T, ScrapeError>>,
{
    if cancel.is_some_and(CancellationToken::is_cancelled) {
        return Err(ScrapeError::Cancelled);
    }

    let mut leader_drops: u8 = 0;
    loop {
        if cancel.is_some_and(CancellationToken::is_cancelled) {
            return Err(ScrapeError::Cancelled);
        }

        let maybe_rx = match map.entry(key.clone()) {
            dashmap::mapref::entry::Entry::Occupied(entry) => Some(entry.get().subscribe()),
            dashmap::mapref::entry::Entry::Vacant(entry) => {
                let (tx, _rx) = tokio::sync::watch::channel(None);
                entry.insert(tx);
                None
            }
        };

        let Some(mut rx) = maybe_rx else {
            break;
        };

        let leader_cancelled;
        loop {
            if let Some(shared) = rx.borrow().as_ref() {
                return match shared.as_ref() {
                    Ok(val) => Ok(val.clone()),
                    Err(err) => Err(err.clone().into_scrape_error()),
                };
            }
            let wait_res = match cancel {
                Some(token) => tokio::select! {
                    biased;
                    () = token.cancelled() => return Err(ScrapeError::Cancelled),
                    changed = rx.changed() => changed,
                },
                None => rx.changed().await,
            };
            if wait_res.is_err() {
                leader_cancelled = true;
                break;
            }
        }

        if leader_cancelled {
            leader_drops = leader_drops.saturating_add(1);
            if leader_drops >= 4 {
                return race_cancel(cancel, fetch()).await;
            }
        }
    }

    let mut guard = InFlightGuard {
        map,
        key: key.clone(),
        active: true,
    };
    // If THIS leader's CancellationToken fires, return early so `guard` drops and removes the
    // map entry cleanly, waking uncancelled followers to elect a fresh leader without poisoning
    // them with `ScrapeError::Cancelled`.
    let result = race_cancel(cancel, fetch()).await;
    if matches!(result, Err(ScrapeError::Cancelled)) {
        return result;
    }
    guard.active = false;

    let tx = map.remove(&key).map(|(_, tx)| tx);
    if let Some(tx) = tx {
        let shared = match &result {
            Ok(val) => Ok(val.clone()),
            Err(err) => Err(SharedFlightError::from_scrape_error(err)),
        };
        let _ = tx.send(Some(Arc::new(shared)));
    }
    result
}

type InFlightMap<T> =
    DashMap<String, tokio::sync::watch::Sender<Option<Arc<Result<T, SharedFlightError>>>>>;

fn canonical_inflight_key(
    kind: &str,
    url: &Url,
    referer: Option<&Url>,
    headers: &BTreeMap<String, String>,
) -> String {
    let mut normalized_url = url.clone();
    normalized_url.set_fragment(None);

    let mut key = format!("{kind}|{}", normalized_url.as_str());
    let mut canonical_headers: BTreeMap<String, String> = BTreeMap::new();
    if let Some(ref_url) = referer {
        canonical_headers.insert("referer".to_owned(), ref_url.as_str().to_owned());
    }
    for (k, v) in headers {
        let lower = k.trim().to_ascii_lowercase();
        let val = v.trim();
        if !lower.is_empty() && !val.is_empty() && is_safe_custom_header(&lower) {
            canonical_headers.insert(lower, val.to_owned());
        }
    }
    for (k, v) in canonical_headers {
        use std::fmt::Write as _;
        let _ = write!(&mut key, "|{k}={v}");
    }
    key
}

fn headers_slice_to_map(headers: &[(&str, &str)]) -> BTreeMap<String, String> {
    let mut map = BTreeMap::new();
    for &(k, v) in headers {
        let key = k.trim();
        let val = v.trim();
        if !key.is_empty() && !val.is_empty() {
            map.insert(key.to_owned(), val.to_owned());
        }
    }
    map
}

#[derive(Debug)]
struct HttpClientInner {
    direct_client: RwLock<Result<Client, String>>,
    direct_http1_client: RwLock<Result<Client, String>>,
    force_http1: AtomicBool,
    jar: Arc<Jar>,
    session_domains: DashMap<String, usize>,
    user_agent: String,
    timeout: Duration,
    nav_limiter: HostConcurrencyLimiter,
    img_limiter: HostConcurrencyLimiter,
    rate_limiter: HostRateLimiter,
    validators: InMemoryValidatorStore,
    clearances: ClearanceStore,
    host_cooldowns: DashMap<String, Instant>,
    host_429_until: DashMap<String, Instant>,
    host_429_nav_gates: DashMap<String, Arc<Semaphore>>,
    host_429_img_gates: DashMap<String, Arc<Semaphore>>,
    foreground_active: Arc<AtomicUsize>,
    foreground_idle: Arc<Notify>,
    bg_gate: Arc<Semaphore>,
    proxy_config: RwLock<ProxyConfig>,
    doh_config: RwLock<DohConfig>,
    proxy_clients: DashMap<String, Client>,
    limiter: BandwidthLimiter,
    inflight_html: InFlightMap<FetchedPage>,
    inflight_bytes: InFlightMap<FetchedBytes>,
    local_access: LocalSourceAccess,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum LocalSourceAccess {
    PublicOnly,
    AllowLocal,
}

struct ForegroundGuard {
    active: Arc<AtomicUsize>,
    idle: Arc<Notify>,
}

impl Drop for ForegroundGuard {
    fn drop(&mut self) {
        if self.active.fetch_sub(1, Ordering::AcqRel) == 1 {
            self.idle.notify_waiters();
        }
    }
}

struct PermitBundle {
    _fg: Option<ForegroundGuard>,
    _bg: Option<OwnedSemaphorePermit>,
    _host: OwnedSemaphorePermit,
    _penalty: Option<OwnedSemaphorePermit>,
}

impl HttpClient {
    /// Builds a new [`HttpClient`] using [`HttpPolicy::default`].
    ///
    /// # Errors
    ///
    /// Returns [`ScrapeError::Network`] if the underlying TLS/HTTP client cannot be initialized.
    pub fn new() -> Result<Self, ScrapeError> {
        Self::with_policy(HttpPolicy::default())
    }

    /// Builds a new [`HttpClient`] with a custom [`HttpPolicy`].
    ///
    /// If a fail-closed `DoH` provider is misconfigured (e.g. missing account ID), construction
    /// still succeeds so app startup never panics; direct requests fail closed with
    /// [`ScrapeError::Proxy`] until the user fixes or disables `DoH`.
    ///
    /// # Errors
    ///
    /// Returns [`ScrapeError::Network`] if the underlying TLS/HTTP client cannot be initialized.
    pub fn with_policy(policy: HttpPolicy) -> Result<Self, ScrapeError> {
        let jar = Arc::new(Jar::default());
        let clean_doh = policy.doh.sanitized();
        let local_access = if cfg!(debug_assertions) && policy.allow_local_sources {
            LocalSourceAccess::AllowLocal
        } else {
            LocalSourceAccess::PublicOnly
        };
        let direct_client = match build_direct_client(
            &policy.user_agent,
            policy.timeout,
            Arc::clone(&jar),
            &clean_doh,
            local_access,
        ) {
            Ok(client) => Ok(client),
            Err(ScrapeError::Proxy(reason)) => {
                warn!(%reason, "DoH provider misconfigured at startup; direct requests will fail closed until fixed or disabled");
                Err(reason)
            }
            Err(other) => return Err(other),
        };

        let direct_http1_client = match build_direct_client_with_protocol(
            &policy.user_agent,
            policy.timeout,
            Arc::clone(&jar),
            &clean_doh,
            HttpProtocol::Http1Only,
            local_access,
        ) {
            Ok(client) => Ok(client),
            Err(ScrapeError::Proxy(reason)) => Err(reason),
            Err(other) => return Err(other),
        };

        let nav_cap = policy.max_conn_per_host.max(1);
        let img_cap = nav_cap.min(DEFAULT_MAX_CONCURRENT_PER_HOST);
        let default_interval_ms = policy.min_domain_interval_ms.unwrap_or_else(|| {
            if local_access == LocalSourceAccess::AllowLocal {
                0
            } else {
                DEFAULT_MIN_DOMAIN_INTERVAL_MS
            }
        });

        Ok(Self {
            inner: Arc::new(HttpClientInner {
                direct_client: RwLock::new(direct_client),
                direct_http1_client: RwLock::new(direct_http1_client),
                force_http1: AtomicBool::new(false),
                jar,
                session_domains: DashMap::new(),
                user_agent: policy.user_agent,
                timeout: policy.timeout,
                nav_limiter: HostConcurrencyLimiter::new(nav_cap),
                img_limiter: HostConcurrencyLimiter::new(img_cap),
                rate_limiter: HostRateLimiter::new(Duration::from_millis(default_interval_ms)),
                validators: InMemoryValidatorStore::default(),
                clearances: ClearanceStore::new(),
                host_cooldowns: DashMap::new(),
                host_429_until: DashMap::new(),
                host_429_nav_gates: DashMap::new(),
                host_429_img_gates: DashMap::new(),
                foreground_active: Arc::new(AtomicUsize::new(0)),
                foreground_idle: Arc::new(Notify::new()),
                bg_gate: Arc::new(Semaphore::new(BG_MAX_CONCURRENT_REQUESTS)),
                proxy_config: RwLock::new(policy.proxy.sanitized()),
                doh_config: RwLock::new(clean_doh),
                proxy_clients: DashMap::new(),
                limiter: BandwidthLimiter::new(policy.speed_limit_kbps),
                inflight_html: DashMap::new(),
                inflight_bytes: DashMap::new(),
                local_access,
            }),
            default_priority: RequestPriority::Foreground,
            cancel: None,
        })
    }

    /// Returns a lightweight clone of this client that schedules calls without an explicit
    /// priority at `priority` (sharing the same connection pool, cookies, and rate limiters).
    #[must_use]
    pub fn with_default_priority(&self, priority: RequestPriority) -> Self {
        Self {
            inner: Arc::clone(&self.inner),
            default_priority: priority,
            cancel: self.cancel.clone(),
        }
    }

    /// Returns a lightweight clone of this client bound to `token` so any in-flight request,
    /// semaphore wait, or retry backoff aborts immediately with [`ScrapeError::Cancelled`] once
    /// `token.cancel()` is called.
    #[must_use]
    pub fn with_cancellation(&self, token: CancellationToken) -> Self {
        Self {
            inner: Arc::clone(&self.inner),
            default_priority: self.default_priority,
            cancel: Some(token),
        }
    }

    /// Attaches an optional [`CancellationToken`] to a lightweight clone of this client.
    #[must_use]
    pub fn with_optional_cancellation(&self, token: Option<CancellationToken>) -> Self {
        Self {
            inner: Arc::clone(&self.inner),
            default_priority: self.default_priority,
            cancel: token,
        }
    }

    /// Returns `true` if a [`CancellationToken`] attached to this client has been cancelled.
    #[must_use]
    pub fn is_cancelled(&self) -> bool {
        self.cancel
            .as_ref()
            .is_some_and(CancellationToken::is_cancelled)
    }

    /// Updates the global aggregate network download speed ceiling live (`0` = unlimited).
    pub fn set_speed_limit_kbps(&self, limit_kbps: u32) {
        self.inner.limiter.set_limit_kbps(limit_kbps);
    }

    /// Returns the currently active global download speed limit in KiB/s (`0` = unlimited).
    pub fn speed_limit_kbps(&self) -> u32 {
        self.inner.limiter.limit_kbps()
    }

    /// Returns a snapshot of the active [`DohConfig`].
    pub fn doh_config(&self) -> DohConfig {
        match self.inner.doh_config.read() {
            Ok(guard) => guard.clone(),
            Err(poisoned) => poisoned.into_inner().clone(),
        }
    }

    /// Returns `true` when the direct HTTP client is initialized and ready to serve requests.
    pub fn is_direct_client_ready(&self) -> bool {
        match self.inner.direct_client.read() {
            Ok(guard) => guard.is_ok(),
            Err(poisoned) => poisoned.into_inner().is_ok(),
        }
    }

    /// Updates the live DNS-over-HTTPS ([`DohConfig`]) provider and rebuilds the direct HTTP client
    /// when the configuration changes.
    pub fn set_doh_config(&self, config: DohConfig) {
        let clean = config.sanitized();
        let changed = match self.inner.doh_config.write() {
            Ok(mut guard) => {
                let diff = *guard != clean;
                *guard = clean.clone();
                diff
            }
            Err(poisoned) => {
                *poisoned.into_inner() = clean.clone();
                true
            }
        };
        if !changed && self.is_direct_client_ready() {
            return;
        }
        let next_state = match build_direct_client(
            &self.inner.user_agent,
            self.inner.timeout,
            Arc::clone(&self.inner.jar),
            &clean,
            self.inner.local_access,
        ) {
            Ok(next_client) => {
                debug!(
                    enabled = clean.enabled,
                    provider = %clean.provider_id,
                    profile = %clean.profile_id,
                    "updated in-app DoH resolver configuration"
                );
                Ok(next_client)
            }
            Err(err) => {
                warn!(%err, "failed to rebuild direct client with DoH resolver; failing closed");
                Err(err.to_string())
            }
        };
        let next_http1_state = match build_direct_client_with_protocol(
            &self.inner.user_agent,
            self.inner.timeout,
            Arc::clone(&self.inner.jar),
            &clean,
            HttpProtocol::Http1Only,
            self.inner.local_access,
        ) {
            Ok(next_client) => Ok(next_client),
            Err(err) => Err(err.to_string()),
        };
        match self.inner.direct_client.write() {
            Ok(mut g) => *g = next_state,
            Err(p) => *p.into_inner() = next_state,
        }
        match self.inner.direct_http1_client.write() {
            Ok(mut g) => *g = next_http1_state,
            Err(p) => *p.into_inner() = next_http1_state,
        }
    }

    /// Forces HTTP/1.1 ALPN for direct connections (helps bypass middleboxes that reset HTTP/2 TLS).
    #[expect(
        clippy::fn_params_excessive_bools,
        reason = "boolean toggle is a single clear flag matching HttpClient setter ergonomics"
    )]
    pub fn set_force_http1(&self, enabled: bool) {
        self.inner.force_http1.store(enabled, Ordering::Release);
    }

    /// Returns `true` when HTTP/1.1-only direct transport is forced.
    #[must_use]
    pub fn force_http1(&self) -> bool {
        self.inner.force_http1.load(Ordering::Acquire)
    }

    fn direct_client(&self) -> Result<Client, ScrapeError> {
        if self.force_http1() {
            return self.direct_http1_client();
        }
        let state = match self.inner.direct_client.read() {
            Ok(g) => g.clone(),
            Err(p) => p.into_inner().clone(),
        };
        state.map_err(ScrapeError::Proxy)
    }

    fn direct_http1_client(&self) -> Result<Client, ScrapeError> {
        let state = match self.inner.direct_http1_client.read() {
            Ok(g) => g.clone(),
            Err(p) => p.into_inner().clone(),
        };
        state.map_err(ScrapeError::Proxy)
    }

    /// Updates the live per-host concurrency limit and resets cached host semaphores if changed.
    pub fn set_max_conn_per_host(&self, max_conn: usize) {
        let clamped = max_conn.clamp(1, 16);
        self.inner.nav_limiter.set_default_limit(clamped);
        self.inner
            .img_limiter
            .set_default_limit(clamped.min(DEFAULT_MAX_CONCURRENT_PER_HOST));
    }

    /// Updates the live [`ProxyConfig`] and clears cached proxy clients if the config changed.
    pub fn set_proxy_config(&self, config: ProxyConfig) {
        let clean = config.sanitized();
        let changed = match self.inner.proxy_config.write() {
            Ok(mut guard) => {
                let diff = *guard != clean;
                *guard = clean;
                diff
            }
            Err(poisoned) => {
                *poisoned.into_inner() = clean;
                true
            }
        };
        if changed {
            self.inner.proxy_clients.clear();
            debug!("updated in-app proxy configuration and cleared cached proxy clients");
        }
    }

    /// Returns a snapshot of the active [`ProxyConfig`].
    pub fn proxy_config(&self) -> ProxyConfig {
        match self.inner.proxy_config.read() {
            Ok(guard) => guard.clone(),
            Err(poisoned) => poisoned.into_inner().clone(),
        }
    }

    /// Returns Chromium `--proxy-server` and optional DNS-resolver flags for `url` when proxied.
    ///
    /// # Errors
    ///
    /// Returns [`ScrapeError::Proxy`] if `url` requires a proxy under active settings, the proxy
    /// endpoint is unconfigured/invalid, and direct fallback is disabled (fail-closed).
    pub fn chromium_proxy_args_for_url(
        &self,
        url: &Url,
    ) -> Result<Option<(String, Option<String>)>, ScrapeError> {
        let Some((endpoint, allow_fallback)) = self.proxy_config().resolve_for_url(url) else {
            return Ok(None);
        };
        if let Some(args) = endpoint.chromium_args() {
            return Ok(Some(args));
        }
        if allow_fallback {
            warn!("proxy invalid for headless browser; falling back to direct mode (user-enabled)");
            return Ok(None);
        }
        endpoint.validate()?;
        Err(ScrapeError::Proxy(
            "proxy mode is active but proxy endpoint is not configured".to_owned(),
        ))
    }

    /// Injects a `Set-Cookie` style header value for `url` into the shared cookie jar and marks
    /// that an interactive or user-authorized session cookie exists for that domain (without logging
    /// any cookie value).
    pub fn add_cookie(&self, cookie_header: &str, url: &Url) {
        self.inner.jar.add_cookie_str(cookie_header, url);
        if let Some(host) = url.host_str() {
            let key = host.trim_start_matches("www.").to_ascii_lowercase();
            *self.inner.session_domains.entry(key).or_insert(0) += 1;
        }
    }

    /// Returns the active `Cookie` header string stored for `url`, if any (used to seed Tier 3
    /// offscreen `WebView` sessions without logging raw cookie values).
    #[must_use]
    pub fn cookie_header_for(&self, url: &Url) -> Option<String> {
        self.inner
            .jar
            .cookies(url)
            .and_then(|val| val.to_str().ok().map(str::to_owned))
            .filter(|s| !s.trim().is_empty())
    }

    /// Returns `true` when session cookies have been recorded for `url`'s host or parent domain.
    #[must_use]
    pub fn has_session_cookies_for(&self, url: &Url) -> bool {
        has_recorded_session(&self.inner.session_domains, url)
    }

    /// Clears the tracked session-cookie marker for `url`'s domain.
    pub fn clear_session_marker(&self, url: &Url) {
        if let Some(host) = url.host_str() {
            let key = host.trim_start_matches("www.").to_ascii_lowercase();
            self.inner.session_domains.remove(&key);
        }
    }

    /// Tests connectivity and round-trip latency through `endpoint` using a minimal cookie-free
    /// `HEAD` (or fallback `GET`) request to `test_url_raw` (defaults to `https://example.com`).
    ///
    /// # Errors
    ///
    /// Returns [`ScrapeError::InvalidUrl`] or [`ScrapeError::DisallowedHost`] if the target URL
    /// fails SSRF validation, or [`ScrapeError::Proxy`] if the proxy endpoint itself is invalid.
    pub async fn test_proxy(
        &self,
        endpoint: &ProxyEndpoint,
        test_url_raw: Option<&str>,
    ) -> Result<ProxyTestResult, ScrapeError> {
        let via_proxy = endpoint.sanitized_url()?;
        let target_url = match test_url_raw.map(str::trim).filter(|s| !s.is_empty()) {
            Some(raw) => normalize_url(raw)?,
            None => normalize_url("https://example.com")?,
        };
        validate_public_http_url(&target_url)?;

        let proxy = endpoint.to_reqwest_proxy()?;
        let test_client = build_reqwest_client(
            &self.inner.user_agent,
            PROXY_TEST_TIMEOUT,
            None,
            Some(proxy),
            None,
            LocalSourceAccess::PublicOnly,
        )
        .map_err(|e| ScrapeError::Proxy(redact_secrets(&e.to_string(), endpoint)))?;

        let started = Instant::now();
        let outcome = match test_client.head(target_url.as_str()).send().await {
            Ok(resp) if resp.status() == StatusCode::METHOD_NOT_ALLOWED => {
                test_client.get(target_url.as_str()).send().await
            }
            other => other,
        };
        let latency_ms = u64::try_from(started.elapsed().as_millis()).unwrap_or(u64::MAX);

        match outcome {
            Ok(resp) => {
                let code = resp.status().as_u16();
                if resp.status() == StatusCode::PROXY_AUTHENTICATION_REQUIRED {
                    Ok(ProxyTestResult {
                        ok: false,
                        latency_ms,
                        status_code: Some(code),
                        target_url: target_url.into(),
                        via_proxy,
                        error: Some("Proxy authentication failed (HTTP 407)".to_owned()),
                    })
                } else {
                    Ok(ProxyTestResult {
                        ok: true,
                        latency_ms,
                        status_code: Some(code),
                        target_url: target_url.into(),
                        via_proxy,
                        error: None,
                    })
                }
            }
            Err(err) => Ok(ProxyTestResult {
                ok: false,
                latency_ms,
                status_code: None,
                target_url: target_url.into(),
                via_proxy,
                error: Some(redact_secrets(&err.to_string(), endpoint)),
            }),
        }
    }

    /// Seeds harmless non-interactive age-confirmation consent cookies for `url` into the
    /// shared cookie jar (never bypasses CAPTCHAs, anti-bot challenges, logins, or paywalls).
    pub fn seed_age_consent_cookies(&self, url: &Url) {
        for cookie in [
            "wpmanga-adault=1; Path=/",
            "over18=1; Path=/",
            "nw=1; Path=/",
            "age_verified=1; Path=/",
        ] {
            self.inner.jar.add_cookie_str(cookie, url);
        }
    }

    /// Sends a form-encoded `POST` request (used by standard CMS chapter AJAX endpoints) while
    /// enforcing SSRF checks, per-host concurrency limits, and active proxy routing.
    ///
    /// # Errors
    async fn with_direct_http1_fallback<T, F, Fut>(&self, op: F) -> Result<T, ScrapeError>
    where
        F: Fn(Client) -> Fut,
        Fut: std::future::Future<Output = Result<T, ScrapeError>>,
    {
        let direct = self.direct_client()?;
        match op(direct).await {
            Ok(val) => Ok(val),
            Err(err) if matches!(err, ScrapeError::TlsFailure { .. }) && !self.force_http1() => {
                if let Ok(h1) = self.direct_http1_client() {
                    warn!(%err, "TLS/peer reset on default client; retrying via HTTP/1.1 fallback");
                    op(h1).await
                } else {
                    Err(err)
                }
            }
            Err(err) => Err(err),
        }
    }

    /// Sends an HTTP POST form request with SSRF protection, proxy routing, and fallback retries.
    ///
    /// # Errors
    ///
    /// Returns [`ScrapeError`] on disallowed host, proxy misconfiguration, transport, or HTTP error.
    pub async fn post_form(
        &self,
        url: &Url,
        form: &[(&str, &str)],
        referer: Option<&Url>,
    ) -> Result<FetchedPage, ScrapeError> {
        self.validate_target_url(url)?;
        race_cancel(self.cancel.as_ref(), async {
            let _permit = self.acquire_host_permit(url).await;
            let ctx = self.fetch_ctx();

            if let Some((endpoint, allow_fallback)) = self.proxy_config().resolve_for_url(url) {
                let proxy_client = match self.client_for_proxy(&endpoint) {
                    Ok(c) => c,
                    Err(err) if allow_fallback => {
                        warn!(%err, "proxy unavailable for form POST; falling back to direct mode");
                        return self
                            .with_direct_http1_fallback(|c| async move {
                                post_form_with_client(&c, url, form, referer, None, ctx).await
                            })
                            .await;
                    }
                    Err(err) => return Err(err),
                };

                match post_form_with_client(&proxy_client, url, form, referer, Some(&endpoint), ctx)
                    .await
                {
                    Ok(page) => return Ok(page),
                    Err(err) if allow_fallback && is_proxy_fallback_eligible(&err) => {
                        warn!(%err, "proxied form POST failed; falling back to direct mode");
                        return self
                            .with_direct_http1_fallback(|c| async move {
                                post_form_with_client(&c, url, form, referer, None, ctx).await
                            })
                            .await;
                    }
                    Err(err) => return Err(err),
                }
            }

            self.with_direct_http1_fallback(|c| async move {
                post_form_with_client(&c, url, form, referer, None, ctx).await
            })
            .await
        })
        .await
    }

    /// Fetches an HTML page with UP11 conditional-GET validation (`If-None-Match`,
    /// `If-Modified-Since`, HTTP `304 Not Modified` body reuse, and `Cache-Control: max-age` TTL).
    ///
    /// # Errors
    ///
    /// Returns [`ScrapeError`] on SSRF block, proxy failure, rate limit, HTTP status, or transport error.
    pub async fn fetch_html_conditional(
        &self,
        url: &Url,
        ttl_class: CacheTtlClass,
    ) -> Result<ConditionalFetchOutcome, ScrapeError> {
        self.validate_target_url(url)?;
        let now_unix = current_unix_secs_i64();
        let cached = self.inner.validators.get(url);

        if let Some(ref entry) = cached
            && ttl_class.default_ttl_secs() > 0
            && entry.is_fresh_at(now_unix)
        {
            return Ok(ConditionalFetchOutcome {
                page: entry.page.clone(),
                served_from_cache: true,
                revalidated_304: false,
                etag: entry.etag.clone(),
                last_modified: entry.last_modified.clone(),
                max_age_secs: entry.cache_max_age_secs,
            });
        }

        let _permit = self
            .acquire_host_permit_with_priority(url, self.default_priority)
            .await;
        let client = self.direct_client()?;
        let empty = BTreeMap::new();
        let mut headers = resolve_request_headers(url, None, &empty, &self.inner.user_agent);
        if let Some(cookie) = self.clearance_for_url(url)
            && let Ok(val) = HeaderValue::from_str(&cookie)
        {
            headers.insert(COOKIE, val);
        }
        headers.insert(
            ACCEPT,
            HeaderValue::from_static(
                "text/html,application/xhtml+xml,application/xml;q=0.9,*/*;q=0.8",
            ),
        );
        if let Some(ref entry) = cached {
            if let Some(ref etag) = entry.etag
                && let Ok(val) = HeaderValue::from_str(etag)
            {
                headers.insert(IF_NONE_MATCH, val);
            }
            if let Some(ref lm) = entry.last_modified
                && let Ok(val) = HeaderValue::from_str(lm)
            {
                headers.insert(IF_MODIFIED_SINCE, val);
            }
        }

        let resp = client
            .get(url.as_str())
            .headers(headers)
            .send()
            .await
            .map_err(|e| map_transport_err(e, None, url, self.inner.timeout.as_secs()))?;
        let status = resp.status();
        let etag = resp
            .headers()
            .get(ETAG)
            .and_then(|v| v.to_str().ok())
            .map(str::to_owned);
        let last_modified = resp
            .headers()
            .get(LAST_MODIFIED)
            .and_then(|v| v.to_str().ok())
            .map(str::to_owned);
        let (max_age_secs, no_store) = resp
            .headers()
            .get(CACHE_CONTROL)
            .and_then(|v| v.to_str().ok())
            .map_or((None, false), parse_cache_control);

        if status == StatusCode::NOT_MODIFIED
            && let Some(prev) = cached
        {
            let refreshed = self
                .inner
                .validators
                .mark_revalidated(
                    url,
                    now_unix,
                    etag.clone(),
                    last_modified.clone(),
                    max_age_secs,
                )
                .unwrap_or(prev);
            return Ok(ConditionalFetchOutcome {
                page: refreshed.page,
                served_from_cache: false,
                revalidated_304: true,
                etag: refreshed.etag,
                last_modified: refreshed.last_modified,
                max_age_secs: refreshed.cache_max_age_secs,
            });
        }

        let retry_after = parse_retry_after_secs(resp.headers());
        let raw_ct = extract_raw_content_type(resp.headers());
        let link_headers = extract_link_headers(resp.headers());
        let content_type = extract_media_type(resp.headers());
        let final_url = resp.url().clone();
        let raw_bytes = read_bounded_bytes(
            resp,
            MAX_HTML_BYTES,
            &final_url,
            &self.inner.limiter,
            None,
            self.inner.timeout.as_secs(),
        )
        .await?;
        let response_bytes = raw_bytes.len();
        let decoded =
            crate::encoding::decode_html_bytes(&raw_bytes, raw_ct.as_deref(), final_url.host_str());
        let body = decoded.text;

        if looks_like_challenge(status, &body) {
            let host = final_url.host_str().unwrap_or("unknown").to_owned();
            return Err(ScrapeError::Blocked {
                host,
                url: final_url,
            });
        }
        if !status.is_success() {
            let sess = session_state_for(&self.inner.session_domains, &final_url);
            return Err(map_http_status_err(
                status,
                &final_url,
                retry_after,
                &body,
                sess,
            ));
        }

        let page = FetchedPage {
            final_url,
            html: body,
            status: status.as_u16(),
            content_type,
            response_bytes,
            link_headers,
            detected_encoding: Some(decoded.encoding_label.to_owned()),
        };

        if !no_store && ttl_class.default_ttl_secs() > 0 {
            self.inner.validators.put(HttpValidatorEntry {
                url_hash: hash_url_key(url),
                etag: etag.clone(),
                last_modified: last_modified.clone(),
                fetched_at: now_unix,
                cache_max_age_secs: max_age_secs,
                ttl_class,
                page: page.clone(),
            });
        }

        Ok(ConditionalFetchOutcome {
            page,
            served_from_cache: false,
            revalidated_304: false,
            etag,
            last_modified,
            max_age_secs,
        })
    }

    /// Fetches a URL and returns `(status_code, final_url, decoded_body)` regardless of 4xx status,
    /// used strictly for UP2.6 soft-404 nonexistent-path baseline probing.
    ///
    /// # Errors
    ///
    /// Returns [`ScrapeError`] on SSRF block or transport failure.
    pub async fn fetch_html_raw_status(
        &self,
        url: &Url,
    ) -> Result<(u16, Url, String), ScrapeError> {
        self.validate_target_url(url)?;
        let _permit = self
            .acquire_host_permit_with_priority(url, RequestPriority::Background)
            .await;
        let client = self.direct_client()?;
        let empty = BTreeMap::new();
        let headers = resolve_request_headers(url, None, &empty, &self.inner.user_agent);
        let resp = client
            .get(url.as_str())
            .headers(headers)
            .send()
            .await
            .map_err(|e| map_transport_err(e, None, url, self.inner.timeout.as_secs()))?;
        let status = resp.status().as_u16();
        let raw_ct = extract_raw_content_type(resp.headers());
        let final_url = resp.url().clone();
        let raw_bytes = read_bounded_bytes(
            resp,
            256 * 1024,
            &final_url,
            &self.inner.limiter,
            None,
            self.inner.timeout.as_secs(),
        )
        .await?;
        let decoded =
            crate::encoding::decode_html_bytes(&raw_bytes, raw_ct.as_deref(), final_url.host_str());
        Ok((status, final_url, decoded.text))
    }

    /// Fetches `/robots.txt` for `origin`, parses sitemaps & `Crawl-delay`, and applies any
    /// discovered `Crawl-delay` to the per-domain time-based rate limiter (11.1.2).
    pub async fn fetch_robots_txt(&self, origin: &Url) -> RobotsDirectives {
        let Ok(robots_url) = origin.join("/robots.txt") else {
            return RobotsDirectives::default();
        };
        let Ok(outcome) = self
            .fetch_html_conditional(&robots_url, CacheTtlClass::StaticAsset)
            .await
        else {
            return RobotsDirectives::default();
        };
        let directives = parse_robots_txt(origin, &outcome.page.html);
        if let Some(delay_secs) = directives.crawl_delay_secs
            && let Some(host) = origin.host_str()
        {
            self.inner
                .rate_limiter
                .set_crawl_delay(host, Duration::from_secs_f32(delay_secs));
        }
        directives
    }

    /// Records a manual-verification clearance cookie in RAM bound strictly to `(domain, ua)` (A4, B3).
    pub fn set_clearance(
        &self,
        domain: &str,
        user_agent: &str,
        cookie_header: &str,
        ttl: Duration,
    ) {
        self.inner
            .clearances
            .set(domain, user_agent, cookie_header, ttl);
    }

    /// Returns the active clearance cookie for `url` ONLY when the client's User-Agent matches.
    #[must_use]
    pub fn clearance_for_url(&self, url: &Url) -> Option<String> {
        let host = url.host_str()?;
        self.inner.clearances.get_for(host, &self.inner.user_agent)
    }

    /// Clears in-memory clearances and HTTP validators (for `forget_learned_data`).
    pub fn clear_learned_http_state(&self, domain: Option<&str>) {
        self.inner.clearances.clear(domain);
        match domain {
            Some(d) => self.inner.validators.clear_domain(d),
            None => self.inner.validators.clear(),
        }
    }

    /// Overrides the per-domain minimum request interval (e.g. from `robots.txt` `Crawl-delay`).
    pub fn set_domain_crawl_delay(&self, host: &str, delay: Duration) {
        self.inner.rate_limiter.set_crawl_delay(host, delay);
    }

    /// Forces the cached UP11 validator entry for `url` to be treated as stale on the next fetch
    /// while preserving `ETag` / `Last-Modified` for conditional 304 revalidation (test helper).
    pub fn expire_validator_for_revalidation(&self, url: &Url) {
        if let Some(mut entry) = self.inner.validators.get(url) {
            entry.fetched_at = 0;
            self.inner.validators.put(entry);
        }
    }

    /// Fetches an HTML page using this client's default [`RequestPriority`] while enforcing
    /// per-host concurrency limits, proxy routing, SSRF checks, and anti-bot challenge detection.
    ///
    /// # Errors
    ///
    /// Returns [`ScrapeError::DisallowedHost`], [`ScrapeError::Blocked`], [`ScrapeError::Proxy`],
    /// [`ScrapeError::HttpStatus`], or [`ScrapeError::Network`].
    pub async fn fetch_html(&self, url: &Url) -> Result<FetchedPage, ScrapeError> {
        self.fetch_html_with_priority(url, self.default_priority)
            .await
    }

    /// Fetches an HTML page with an explicit [`RequestPriority`] so background/prefetch tasks
    /// yield to what the user is actively viewing.
    ///
    /// # Errors
    ///
    /// Returns [`ScrapeError::DisallowedHost`], [`ScrapeError::Blocked`], [`ScrapeError::Proxy`],
    /// [`ScrapeError::HttpStatus`], or [`ScrapeError::Network`].
    pub async fn fetch_html_with_priority(
        &self,
        url: &Url,
        priority: RequestPriority,
    ) -> Result<FetchedPage, ScrapeError> {
        let page = self.fetch_html_once(url, priority).await?;
        if looks_like_soft_age_gate(&page.html) {
            self.seed_age_consent_cookies(&page.final_url);
            if let Ok(retried) = self.fetch_html_once(&page.final_url, priority).await {
                return Ok(retried);
            }
        }
        Ok(page)
    }

    async fn fetch_html_once(
        &self,
        url: &Url,
        priority: RequestPriority,
    ) -> Result<FetchedPage, ScrapeError> {
        self.validate_target_url(url)?;
        let empty = BTreeMap::new();
        let key = canonical_inflight_key("html", url, None, &empty);
        dedup_inflight(&self.inner.inflight_html, key, self.cancel.as_ref(), || {
            self.fetch_html_once_uncached(url, priority)
        })
        .await
    }

    async fn fetch_html_once_uncached(
        &self,
        url: &Url,
        priority: RequestPriority,
    ) -> Result<FetchedPage, ScrapeError> {
        self.validate_target_url(url)?;
        let _permit = self.acquire_host_permit_with_priority(url, priority).await;
        let ctx = self.fetch_ctx();

        if let Some((endpoint, allow_fallback)) = self.proxy_config().resolve_for_url(url) {
            let proxy_client = match self.client_for_proxy(&endpoint) {
                Ok(c) => c,
                Err(err) if allow_fallback => {
                    warn!(%err, "proxy unavailable; falling back to direct mode (user-enabled)");
                    return self
                        .with_direct_http1_fallback(|c| async move {
                            fetch_html_with_client(&c, url, None, ctx).await
                        })
                        .await;
                }
                Err(err) => return Err(err),
            };

            match fetch_html_with_client(&proxy_client, url, Some(&endpoint), ctx).await {
                Ok(page) => return Ok(page),
                Err(err) if allow_fallback && is_proxy_fallback_eligible(&err) => {
                    warn!(%err, "proxy request failed; falling back to direct mode (user-enabled)");
                    return self
                        .with_direct_http1_fallback(|c| async move {
                            fetch_html_with_client(&c, url, None, ctx).await
                        })
                        .await;
                }
                Err(err) => return Err(err),
            }
        }

        self.with_direct_http1_fallback(|c| async move {
            fetch_html_with_client(&c, url, None, ctx).await
        })
        .await
    }

    /// Fetches a JSON API endpoint at [`RequestPriority::Foreground`] priority while enforcing
    /// SSRF checks, per-host concurrency limits, proxy/DoH routing, rate-limit detection, and
    /// structured API error reporting.
    ///
    /// # Errors
    ///
    /// Returns [`ScrapeError::DisallowedHost`], [`ScrapeError::DnsFailure`],
    /// [`ScrapeError::TlsFailure`], [`ScrapeError::RateLimited`],
    /// [`ScrapeError::AccessRestricted`], [`ScrapeError::ApiFailure`], or [`ScrapeError::Proxy`].
    pub async fn fetch_json(
        &self,
        url: &Url,
        service: &'static str,
        user_agent_override: Option<&str>,
    ) -> Result<FetchedPage, ScrapeError> {
        self.fetch_json_with_priority(url, service, user_agent_override, self.default_priority)
            .await
    }

    /// Fetches a JSON API endpoint with an explicit [`RequestPriority`].
    ///
    /// # Errors
    ///
    /// Returns [`ScrapeError::DisallowedHost`], [`ScrapeError::DnsFailure`],
    /// [`ScrapeError::TlsFailure`], [`ScrapeError::RateLimited`],
    /// [`ScrapeError::AccessRestricted`], [`ScrapeError::ApiFailure`], or [`ScrapeError::Proxy`].
    pub async fn fetch_json_with_priority(
        &self,
        url: &Url,
        service: &'static str,
        user_agent_override: Option<&str>,
        priority: RequestPriority,
    ) -> Result<FetchedPage, ScrapeError> {
        self.validate_target_url(url)?;
        let mut extra = BTreeMap::new();
        if let Some(ua) = user_agent_override {
            extra.insert("User-Agent".to_owned(), ua.to_owned());
        }
        let key = canonical_inflight_key("json", url, None, &extra);
        dedup_inflight(&self.inner.inflight_html, key, self.cancel.as_ref(), || {
            self.fetch_json_with_priority_uncached(url, service, user_agent_override, priority)
        })
        .await
    }

    async fn fetch_json_with_priority_uncached(
        &self,
        url: &Url,
        service: &'static str,
        user_agent_override: Option<&str>,
        priority: RequestPriority,
    ) -> Result<FetchedPage, ScrapeError> {
        self.validate_target_url(url)?;
        let _permit = self.acquire_host_permit_with_priority(url, priority).await;
        let ctx = self.fetch_ctx();

        if let Some((endpoint, allow_fallback)) = self.proxy_config().resolve_for_url(url) {
            let proxy_client = match self.client_for_proxy(&endpoint) {
                Ok(c) => c,
                Err(err) if allow_fallback => {
                    warn!(%err, "proxy unavailable for API request; falling back to direct mode");
                    return self
                        .with_direct_http1_fallback(|c| async move {
                            fetch_json_with_client(&c, url, service, user_agent_override, None, ctx)
                                .await
                        })
                        .await;
                }
                Err(err) => return Err(err),
            };

            match fetch_json_with_client(
                &proxy_client,
                url,
                service,
                user_agent_override,
                Some(&endpoint),
                ctx,
            )
            .await
            {
                Ok(page) => return Ok(page),
                Err(err) if allow_fallback && is_proxy_fallback_eligible(&err) => {
                    warn!(%err, "proxied API request failed; falling back to direct mode");
                    return self
                        .with_direct_http1_fallback(|c| async move {
                            fetch_json_with_client(&c, url, service, user_agent_override, None, ctx)
                                .await
                        })
                        .await;
                }
                Err(err) => return Err(err),
            }
        }

        self.with_direct_http1_fallback(|c| async move {
            fetch_json_with_client(&c, url, service, user_agent_override, None, ctx).await
        })
        .await
    }

    /// Fetches a text/JSON/XML API endpoint with explicit extra HTTP headers (such as `Referer`,
    /// `Origin`, or `X-Requested-With`) while enforcing SSRF checks, proxy/DoH routing,
    /// concurrency limits, and bandwidth caps.
    ///
    /// Fetches a text/JSON endpoint applying optional `Referer` and learned profile headers.
    ///
    /// # Errors
    ///
    /// Returns [`ScrapeError`] on disallowed host, proxy error, rate limit, HTTP status, or transport error.
    pub async fn fetch_text_with_profile_headers(
        &self,
        url: &Url,
        referer: Option<&Url>,
        headers: &BTreeMap<String, String>,
    ) -> Result<FetchedPage, ScrapeError> {
        let mut owned_pairs: Vec<(String, String)> = Vec::with_capacity(headers.len() + 2);
        let mut has_referer = false;
        let mut has_accept = false;
        for (k, v) in headers {
            if k.eq_ignore_ascii_case("referer") {
                has_referer = true;
            } else if k.eq_ignore_ascii_case("accept") {
                has_accept = true;
            }
            owned_pairs.push((k.clone(), v.clone()));
        }
        if !has_referer && let Some(ref_url) = referer {
            owned_pairs.push(("Referer".to_owned(), ref_url.as_str().to_owned()));
        }
        if !has_accept {
            owned_pairs.push((
                "Accept".to_owned(),
                "application/json, text/html;q=0.9, */*;q=0.8".to_owned(),
            ));
        }
        let borrowed: Vec<(&str, &str)> = owned_pairs
            .iter()
            .map(|(k, v)| (k.as_str(), v.as_str()))
            .collect();
        self.fetch_text_with_headers(url, &borrowed, "adaptive_profile")
            .await
    }

    /// Applies an adaptive per-host concurrency limit (e.g. learned from `SiteProfile` or HTTP 429).
    pub fn set_host_concurrency_cap(&self, host: &str, max_in_flight: usize) {
        self.inner.img_limiter.set_host_limit(host, max_in_flight);
    }

    /// # Errors
    ///
    /// Returns [`ScrapeError`] on disallowed host, proxy error, rate limit, HTTP status, or transport error.
    pub async fn fetch_text_with_headers(
        &self,
        url: &Url,
        headers: &[(&str, &str)],
        service: &'static str,
    ) -> Result<FetchedPage, ScrapeError> {
        self.validate_target_url(url)?;
        let header_map = headers_slice_to_map(headers);
        let key = canonical_inflight_key("text", url, None, &header_map);
        dedup_inflight(&self.inner.inflight_html, key, self.cancel.as_ref(), || {
            self.fetch_text_with_headers_uncached(url, headers, service)
        })
        .await
    }

    async fn fetch_text_with_headers_uncached(
        &self,
        url: &Url,
        headers: &[(&str, &str)],
        service: &'static str,
    ) -> Result<FetchedPage, ScrapeError> {
        let _permit = self
            .acquire_host_permit_with_priority(url, self.default_priority)
            .await;
        let ctx = self.fetch_ctx();

        if let Some((endpoint, allow_fallback)) = self.proxy_config().resolve_for_url(url) {
            let proxy_client = match self.client_for_proxy(&endpoint) {
                Ok(c) => c,
                Err(err) if allow_fallback => {
                    let safe_err = crate::diagnostics::redact_error_for_log(&err);
                    warn!(err = %safe_err, "proxy unavailable for custom-header request; falling back to direct mode");
                    return self
                        .with_direct_http1_fallback(|c| async move {
                            fetch_text_headers_with_client(&c, url, headers, service, None, ctx)
                                .await
                        })
                        .await;
                }
                Err(err) => return Err(err),
            };
            match fetch_text_headers_with_client(
                &proxy_client,
                url,
                headers,
                service,
                Some(&endpoint),
                ctx,
            )
            .await
            {
                Ok(page) => return Ok(page),
                Err(err) if allow_fallback && is_proxy_fallback_eligible(&err) => {
                    let safe_err = crate::diagnostics::redact_error_for_log(&err);
                    warn!(err = %safe_err, "proxied custom-header request failed; falling back to direct mode");
                    return self
                        .with_direct_http1_fallback(|c| async move {
                            fetch_text_headers_with_client(&c, url, headers, service, None, ctx)
                                .await
                        })
                        .await;
                }
                Err(err) => return Err(err),
            }
        }

        self.with_direct_http1_fallback(|c| async move {
            fetch_text_headers_with_client(&c, url, headers, service, None, ctx).await
        })
        .await
    }

    /// Fetches raw binary bytes from an API endpoint (such as protobuf responses) with optional
    /// extra HTTP headers while enforcing SSRF, proxy/DoH, concurrency, and bandwidth limits.
    ///
    /// # Errors
    ///
    /// Returns [`ScrapeError`] on disallowed host, proxy error, HTTP status, or transport failure.
    pub async fn fetch_api_bytes(
        &self,
        url: &Url,
        headers: &[(&str, &str)],
        service: &'static str,
    ) -> Result<FetchedBytes, ScrapeError> {
        self.validate_target_url(url)?;
        let header_map = headers_slice_to_map(headers);
        let key = canonical_inflight_key("api_bytes", url, None, &header_map);
        dedup_inflight(
            &self.inner.inflight_bytes,
            key,
            self.cancel.as_ref(),
            || self.fetch_api_bytes_uncached(url, headers, service),
        )
        .await
    }

    async fn fetch_api_bytes_uncached(
        &self,
        url: &Url,
        headers: &[(&str, &str)],
        service: &'static str,
    ) -> Result<FetchedBytes, ScrapeError> {
        let _permit = self
            .acquire_host_permit_with_priority(url, self.default_priority)
            .await;
        let ctx = self.fetch_ctx();

        if let Some((endpoint, allow_fallback)) = self.proxy_config().resolve_for_url(url) {
            let proxy_client = match self.client_for_proxy(&endpoint) {
                Ok(c) => c,
                Err(err) if allow_fallback => {
                    warn!(%err, "proxy unavailable for binary API request; falling back to direct mode");
                    return self
                        .with_direct_http1_fallback(|c| async move {
                            fetch_api_bytes_with_client(&c, url, headers, service, None, ctx).await
                        })
                        .await;
                }
                Err(err) => return Err(err),
            };
            match fetch_api_bytes_with_client(
                &proxy_client,
                url,
                headers,
                service,
                Some(&endpoint),
                ctx,
            )
            .await
            {
                Ok(bytes) => return Ok(bytes),
                Err(err) if allow_fallback && is_proxy_fallback_eligible(&err) => {
                    return self
                        .with_direct_http1_fallback(|c| async move {
                            fetch_api_bytes_with_client(&c, url, headers, service, None, ctx).await
                        })
                        .await;
                }
                Err(err) => return Err(err),
            }
        }

        self.with_direct_http1_fallback(|c| async move {
            fetch_api_bytes_with_client(&c, url, headers, service, None, ctx).await
        })
        .await
    }

    /// Downloads raw image bytes with an explicit `Referer` header and active proxy routing at
    /// [`RequestPriority::Foreground`] priority.
    ///
    /// # Errors
    ///
    /// Returns [`ScrapeError::DisallowedHost`], [`ScrapeError::Proxy`], [`ScrapeError::RateLimited`],
    /// [`ScrapeError::HttpStatus`], [`ScrapeError::InvalidImageFormat`], [`ScrapeError::Timeout`],
    /// or [`ScrapeError::Network`].
    pub async fn fetch_image(
        &self,
        url: &Url,
        referer: Option<&Url>,
    ) -> Result<FetchedBytes, ScrapeError> {
        self.fetch_image_with_options(
            url,
            referer,
            ImageFetchOptions {
                priority: self.default_priority,
                ..ImageFetchOptions::default()
            },
        )
        .await
    }

    /// Downloads raw image bytes with custom priority, retry budget, and timeout options.
    ///
    /// # Errors
    ///
    /// Returns [`ScrapeError::DisallowedHost`], [`ScrapeError::Proxy`], [`ScrapeError::RateLimited`],
    /// [`ScrapeError::HttpStatus`], [`ScrapeError::InvalidImageFormat`], [`ScrapeError::Timeout`],
    /// or [`ScrapeError::Network`].
    pub async fn fetch_image_with_options(
        &self,
        url: &Url,
        referer: Option<&Url>,
        options: ImageFetchOptions,
    ) -> Result<FetchedBytes, ScrapeError> {
        self.validate_target_url(url)?;
        let empty = BTreeMap::new();
        let key = canonical_inflight_key("img_strict", url, referer, &empty);
        dedup_inflight(
            &self.inner.inflight_bytes,
            key,
            self.cancel.as_ref(),
            || self.fetch_image_with_options_uncached(url, referer, options),
        )
        .await
    }

    async fn fetch_image_with_options_uncached(
        &self,
        url: &Url,
        referer: Option<&Url>,
        options: ImageFetchOptions,
    ) -> Result<FetchedBytes, ScrapeError> {
        let _permit = self
            .acquire_img_permit_with_priority(url, options.priority)
            .await;
        let ctx = self.fetch_ctx();
        // (so CDN images inherit their manga source's ForceProxy / CustomProxy / ForceDirect rule),
        // before falling back to global mode.
        let route = self.proxy_config().resolve_for_image(url, referer);

        if let Some((endpoint, allow_fallback)) = route {
            let proxy_client = match self.client_for_proxy(&endpoint) {
                Ok(c) => c,
                Err(err) if allow_fallback => {
                    warn!(%err, "proxy unavailable for image; falling back to direct mode");
                    return self
                        .with_direct_http1_fallback(|c| async move {
                            fetch_image_with_client(&c, url, referer, None, ctx, options).await
                        })
                        .await;
                }
                Err(err) => return Err(err),
            };

            match fetch_image_with_client(
                &proxy_client,
                url,
                referer,
                Some(&endpoint),
                ctx,
                options,
            )
            .await
            {
                Ok(bytes) => return Ok(bytes),
                Err(err) if allow_fallback && is_proxy_fallback_eligible(&err) => {
                    warn!(%err, "proxied image fetch failed; falling back to direct mode");
                    return self
                        .with_direct_http1_fallback(|c| async move {
                            fetch_image_with_client(&c, url, referer, None, ctx, options).await
                        })
                        .await;
                }
                Err(err) => return Err(err),
            }
        }

        self.with_direct_http1_fallback(|c| async move {
            fetch_image_with_client(&c, url, referer, None, ctx, options).await
        })
        .await
    }

    /// Downloads image bytes with explicit custom HTTP headers and strict magic-byte validation.
    ///
    /// # Errors
    ///
    /// Returns [`ScrapeError`] on disallowed host, proxy failure, HTTP status, invalid image, or
    /// transport error.
    pub async fn fetch_image_with_headers(
        &self,
        url: &Url,
        referer: Option<&Url>,
        headers: &BTreeMap<String, String>,
        validation: ImageValidationMode,
        options: ImageFetchOptions,
    ) -> Result<FetchedBytes, ScrapeError> {
        if headers.is_empty() && validation == ImageValidationMode::StrictMagicBytes {
            return self.fetch_image_with_options(url, referer, options).await;
        }
        self.validate_target_url(url)?;
        let kind = match validation {
            ImageValidationMode::StrictMagicBytes => "img_strict",
        };
        let key = canonical_inflight_key(kind, url, referer, headers);
        dedup_inflight(
            &self.inner.inflight_bytes,
            key,
            self.cancel.as_ref(),
            || self.fetch_image_with_headers_uncached(url, referer, headers, validation, options),
        )
        .await
    }

    async fn fetch_image_with_headers_uncached(
        &self,
        url: &Url,
        referer: Option<&Url>,
        headers: &BTreeMap<String, String>,
        validation: ImageValidationMode,
        options: ImageFetchOptions,
    ) -> Result<FetchedBytes, ScrapeError> {
        let _permit = self
            .acquire_img_permit_with_priority(url, options.priority)
            .await;
        let ctx = self.fetch_ctx();
        let route = self.proxy_config().resolve_for_image(url, referer);

        if let Some((endpoint, allow_fallback)) = route {
            let proxy_client = match self.client_for_proxy(&endpoint) {
                Ok(c) => c,
                Err(err) if allow_fallback => {
                    let safe_err = crate::diagnostics::redact_error_for_log(&err);
                    warn!(err = %safe_err, "proxy unavailable for custom-header image; falling back to direct mode");
                    return self
                        .with_direct_http1_fallback(|c| async move {
                            fetch_image_headers_with_client(
                                &c, url, referer, headers, validation, None, ctx, options,
                            )
                            .await
                        })
                        .await;
                }
                Err(err) => return Err(err),
            };

            match fetch_image_headers_with_client(
                &proxy_client,
                url,
                referer,
                headers,
                validation,
                Some(&endpoint),
                ctx,
                options,
            )
            .await
            {
                Ok(bytes) => return Ok(bytes),
                Err(err) if allow_fallback && is_proxy_fallback_eligible(&err) => {
                    let safe_err = crate::diagnostics::redact_error_for_log(&err);
                    warn!(err = %safe_err, "proxied custom-header image fetch failed; falling back to direct mode");
                    return self
                        .with_direct_http1_fallback(|c| async move {
                            fetch_image_headers_with_client(
                                &c, url, referer, headers, validation, None, ctx, options,
                            )
                            .await
                        })
                        .await;
                }
                Err(err) => return Err(err),
            }
        }

        self.with_direct_http1_fallback(|c| async move {
            fetch_image_headers_with_client(
                &c, url, referer, headers, validation, None, ctx, options,
            )
            .await
        })
        .await
    }

    /// Fetches only the leading `max_bytes` (e.g. 64 KiB) of an image via HTTP `Range` request,
    /// respecting all SSRF, `DoH`, fail-closed proxy, and concurrency rules. Stops reading
    /// immediately once `max_bytes` are buffered so full multi-MB images are never downloaded.
    ///
    /// # Errors
    ///
    /// Returns [`ScrapeError`] on invalid/disallowed URL, proxy failure, or network timeout.
    pub async fn fetch_image_header_bytes(
        &self,
        url: &Url,
        referer: Option<&Url>,
        max_bytes: usize,
    ) -> Result<Vec<u8>, ScrapeError> {
        self.validate_target_url(url)?;
        race_cancel(self.cancel.as_ref(), async {
            let cap = max_bytes.clamp(1024, 256 * 1024);
            let _permit = self.acquire_img_permit(url).await;
            let route = self.proxy_config().resolve_for_image(url, referer);

            let client = if let Some((endpoint, allow_fallback)) = route {
                match self.client_for_proxy(&endpoint) {
                    Ok(c) => c,
                    Err(_err) if allow_fallback => self.direct_client()?,
                    Err(err) => return Err(err),
                }
            } else {
                self.direct_client()?
            };

            let empty_headers = BTreeMap::new();
            let resolved_headers =
                resolve_request_headers(url, referer, &empty_headers, &self.inner.user_agent);
            let req = client
                .get(url.as_str())
                .timeout(Duration::from_secs(4))
                .headers(resolved_headers)
                .header(
                    reqwest::header::ACCEPT,
                    "image/webp,image/png,image/jpeg,image/apng,image/*;q=0.9,*/*;q=0.8",
                )
                .header(reqwest::header::RANGE, format!("bytes=0-{}", cap - 1));

            let mut resp = req.send().await.map_err(ScrapeError::Network)?;
            let status = resp.status();
            if !status.is_success() && status != reqwest::StatusCode::PARTIAL_CONTENT {
                return Err(ScrapeError::HttpStatus {
                    status: status.as_u16(),
                    url: url.clone(),
                });
            }

            let mut buf = Vec::with_capacity(cap.min(64 * 1024));
            while buf.len() < cap {
                match resp.chunk().await {
                    Ok(Some(chunk)) => {
                        let remaining = cap - buf.len();
                        let take = chunk.len().min(remaining);
                        buf.extend_from_slice(&chunk[..take]);
                        if take < chunk.len() {
                            break;
                        }
                    }
                    Ok(None) => break,
                    Err(err) => {
                        if buf.len() >= 1024 {
                            break;
                        }
                        return Err(ScrapeError::Network(err));
                    }
                }
            }

            Ok(buf)
        })
        .await
    }

    fn fetch_ctx(&self) -> FetchCtx<'_> {
        FetchCtx {
            limiter: &self.inner.limiter,
            cooldowns: &self.inner.host_cooldowns,
            host_429_until: &self.inner.host_429_until,
            session_domains: &self.inner.session_domains,
            user_agent: &self.inner.user_agent,
            timeout_secs: self.inner.timeout.as_secs(),
        }
    }

    fn validate_target_url(&self, url: &Url) -> Result<(), ScrapeError> {
        validate_http_url_for_access(url, self.inner.local_access)
    }

    fn client_for_proxy(&self, endpoint: &ProxyEndpoint) -> Result<Client, ScrapeError> {
        endpoint.validate()?;
        let key = endpoint.cache_key();
        if let Some(existing) = self.inner.proxy_clients.get(&key) {
            return Ok(existing.value().clone());
        }
        let proxy = endpoint.to_reqwest_proxy()?;
        let client = build_reqwest_client(
            &self.inner.user_agent,
            self.inner.timeout,
            Some(Arc::clone(&self.inner.jar)),
            Some(proxy),
            None,
            self.inner.local_access,
        )
        .map_err(|e| ScrapeError::Proxy(redact_secrets(&e.to_string(), endpoint)))?;
        self.inner.proxy_clients.insert(key, client.clone());
        Ok(client)
    }

    async fn wait_for_foreground_idle(&self) {
        loop {
            let notified = self.inner.foreground_idle.notified();
            if self.inner.foreground_active.load(Ordering::Acquire) == 0 {
                return;
            }
            notified.await;
        }
    }

    fn enter_foreground(&self) -> ForegroundGuard {
        self.inner.foreground_active.fetch_add(1, Ordering::AcqRel);
        ForegroundGuard {
            active: Arc::clone(&self.inner.foreground_active),
            idle: Arc::clone(&self.inner.foreground_idle),
        }
    }

    fn is_host_rate_limited(&self, host_key: &str) -> bool {
        let now = Instant::now();
        if let Some(until) = self.inner.host_429_until.get(host_key).map(|e| *e.value()) {
            if until > now {
                return true;
            }
            self.inner.host_429_until.remove(host_key);
        }
        false
    }

    async fn acquire_host_permit(&self, url: &Url) -> PermitBundle {
        self.acquire_host_permit_with_priority(url, self.default_priority)
            .await
    }

    async fn acquire_priority_gate(
        &self,
        priority: RequestPriority,
    ) -> (
        Option<ForegroundGuard>,
        Option<tokio::sync::OwnedSemaphorePermit>,
    ) {
        match priority {
            RequestPriority::Foreground => (Some(self.enter_foreground()), None),
            RequestPriority::Prefetch => {
                self.wait_for_foreground_idle().await;
                (None, None)
            }
            RequestPriority::Background => {
                self.wait_for_foreground_idle().await;
                let bg_permit = Arc::clone(&self.inner.bg_gate)
                    .acquire_owned()
                    .await
                    .expect("background request semaphore is never closed");
                self.wait_for_foreground_idle().await;
                (None, Some(bg_permit))
            }
        }
    }

    async fn acquire_host_permit_with_priority(
        &self,
        url: &Url,
        priority: RequestPriority,
    ) -> PermitBundle {
        let (fg_guard, bg_permit) = self.acquire_priority_gate(priority).await;

        wait_for_host_cooldown(&self.inner.host_cooldowns, url).await;
        let host = url.host_str().unwrap_or("default").to_ascii_lowercase();
        let penalty_permit = if self.is_host_rate_limited(&host) {
            let gate = Arc::clone(
                self.inner
                    .host_429_nav_gates
                    .entry(host.clone())
                    .or_insert_with(|| Arc::new(Semaphore::new(1)))
                    .value(),
            );
            Some(
                gate.acquire_owned()
                    .await
                    .expect("host 429 nav gate is never closed"),
            )
        } else {
            None
        };

        let permit = self.inner.nav_limiter.acquire(&host).await;
        self.inner.rate_limiter.wait_turn(&host, priority).await;
        wait_for_host_cooldown(&self.inner.host_cooldowns, url).await;
        PermitBundle {
            _fg: fg_guard,
            _bg: bg_permit,
            _host: permit,
            _penalty: penalty_permit,
        }
    }

    async fn acquire_img_permit(&self, url: &Url) -> PermitBundle {
        self.acquire_img_permit_with_priority(url, self.default_priority)
            .await
    }

    async fn acquire_img_permit_with_priority(
        &self,
        url: &Url,
        priority: RequestPriority,
    ) -> PermitBundle {
        let (fg_guard, bg_permit) = self.acquire_priority_gate(priority).await;

        wait_for_host_cooldown(&self.inner.host_cooldowns, url).await;
        let host = url.host_str().unwrap_or("default").to_ascii_lowercase();
        let penalty_permit = if self.is_host_rate_limited(&host) {
            let gate = Arc::clone(
                self.inner
                    .host_429_img_gates
                    .entry(host.clone())
                    .or_insert_with(|| Arc::new(Semaphore::new(2)))
                    .value(),
            );
            Some(
                gate.acquire_owned()
                    .await
                    .expect("host 429 image gate is never closed"),
            )
        } else {
            None
        };

        // If foreground traffic became active while waiting on cooldowns/429 gates, yield
        // before claiming an image slot so viewport requests always win.
        if matches!(
            priority,
            RequestPriority::Prefetch | RequestPriority::Background
        ) && self.inner.foreground_active.load(Ordering::Acquire) > 0
        {
            self.wait_for_foreground_idle().await;
        }
        let permit = self.inner.img_limiter.acquire(&host).await;
        wait_for_host_cooldown(&self.inner.host_cooldowns, url).await;
        PermitBundle {
            _fg: fg_guard,
            _bg: bg_permit,
            _host: permit,
            _penalty: penalty_permit,
        }
    }
}

#[derive(Clone, Copy)]
struct FetchCtx<'a> {
    limiter: &'a BandwidthLimiter,
    cooldowns: &'a DashMap<String, Instant>,
    host_429_until: &'a DashMap<String, Instant>,
    session_domains: &'a DashMap<String, usize>,
    user_agent: &'a str,
    timeout_secs: u64,
}

static BACKOFF_JITTER_COUNTER: AtomicU64 = AtomicU64::new(1);

fn origin_only_for_url(url: &Url) -> Option<String> {
    let host = url.host_str()?;
    Some(match url.port() {
        Some(port) => format!("{}://{host}:{port}", url.scheme()),
        None => format!("{}://{host}", url.scheme()),
    })
}

fn origin_referer_for_url(url: &Url) -> Option<String> {
    origin_only_for_url(url).map(|origin| format!("{origin}/"))
}

const DEFAULT_PROXY_IMAGE_MAX_IN_FLIGHT: usize = 8;

/// Returns the maximum number of concurrent upstream image fetches the local image proxy
/// should permit for `url`'s host (generic default; adaptive per-host caps come from `SiteProfile`).
#[must_use]
pub fn proxy_image_max_in_flight(_url: &Url) -> usize {
    DEFAULT_PROXY_IMAGE_MAX_IN_FLIGHT
}

/// Resolves outbound `Referer` and headers for image proxy fetches strictly from signed/learned
/// request metadata without domain-hardcoded overrides.
#[must_use]
pub fn resolve_proxy_image_headers(
    _url: &Url,
    referer: Option<&Url>,
    headers: &BTreeMap<String, String>,
) -> (Option<Url>, BTreeMap<String, String>) {
    (referer.cloned(), headers.clone())
}

/// Resolves safe `Referer`, `User-Agent`, and explicit headers for an outbound request without
/// any hardcoded website rules.
///
/// Precedence:
/// 1. Explicit headers in `explicit_headers` (case-insensitive, safe headers only).
/// 2. Explicit `referer` argument when no `Referer` header was supplied.
/// 3. Clean URL origin referer (`scheme://host[:port]/`) and `default_user_agent` / [`DEFAULT_USER_AGENT`].
#[must_use]
pub fn resolve_request_headers(
    url: &Url,
    referer: Option<&Url>,
    explicit_headers: &BTreeMap<String, String>,
    default_user_agent: &str,
) -> HeaderMap {
    let mut out = HeaderMap::new();
    for (k, v) in explicit_headers {
        let key = k.trim();
        let val = v.trim();
        if !val.is_empty()
            && is_safe_custom_header(key)
            && let (Ok(name), Ok(hval)) = (
                HeaderName::from_bytes(key.as_bytes()),
                HeaderValue::from_str(val),
            )
        {
            out.insert(name, hval);
        }
    }

    if !out.contains_key(USER_AGENT) {
        let ua = if default_user_agent.trim().is_empty() {
            DEFAULT_USER_AGENT
        } else {
            default_user_agent.trim()
        };
        if let Ok(val) = HeaderValue::from_str(ua) {
            out.insert(USER_AGENT, val);
        }
    }

    if !out.contains_key(REFERER) {
        if let Some(ref_url) = referer {
            if let Ok(val) = HeaderValue::from_str(ref_url.as_str()) {
                out.insert(REFERER, val);
            }
        } else if let Some(origin_ref) = origin_referer_for_url(url)
            && let Ok(val) = HeaderValue::from_str(&origin_ref)
        {
            out.insert(REFERER, val);
        }
    }

    out
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum SessionCookieState {
    Present,
    Absent,
}

fn current_unix_secs_i64() -> i64 {
    let secs = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs();
    i64::try_from(secs).unwrap_or(i64::MAX)
}

fn has_recorded_session(session_domains: &DashMap<String, usize>, url: &Url) -> bool {
    let Some(host) = url.host_str() else {
        return false;
    };
    let lower = host.trim_start_matches("www.").to_ascii_lowercase();
    if session_domains.contains_key(&lower) {
        return true;
    }
    session_domains
        .iter()
        .any(|entry| domain_matches(&lower, entry.key()))
}

fn session_state_for(session_domains: &DashMap<String, usize>, url: &Url) -> SessionCookieState {
    if has_recorded_session(session_domains, url) {
        SessionCookieState::Present
    } else {
        SessionCookieState::Absent
    }
}

fn extract_raw_content_type(headers: &HeaderMap) -> Option<String> {
    headers
        .get(CONTENT_TYPE)
        .and_then(|v| v.to_str().ok())
        .map(str::to_owned)
}

fn extract_link_headers(headers: &HeaderMap) -> Vec<String> {
    headers
        .get_all(reqwest::header::LINK)
        .iter()
        .filter_map(|v| v.to_str().ok().map(str::to_owned))
        .collect()
}

fn extract_media_type(headers: &HeaderMap) -> Option<String> {
    headers
        .get(CONTENT_TYPE)
        .and_then(|v| v.to_str().ok())
        .map(|raw| {
            raw.split(';')
                .next()
                .unwrap_or("")
                .trim()
                .to_ascii_lowercase()
        })
        .filter(|s| !s.is_empty())
}

fn parse_http_month(mon: &str) -> Option<u32> {
    match mon.to_ascii_lowercase().as_str() {
        "jan" => Some(1),
        "feb" => Some(2),
        "mar" => Some(3),
        "apr" => Some(4),
        "may" => Some(5),
        "jun" => Some(6),
        "jul" => Some(7),
        "aug" => Some(8),
        "sep" => Some(9),
        "oct" => Some(10),
        "nov" => Some(11),
        "dec" => Some(12),
        _ => None,
    }
}

fn parse_hms(raw: &str) -> Option<(u32, u32, u32)> {
    let mut it = raw.split(':');
    let h = it.next()?.parse::<u32>().ok()?;
    let m = it.next()?.parse::<u32>().ok()?;
    let s = it.next()?.parse::<u32>().ok()?;
    if it.next().is_some() || h > 23 || m > 59 || s > 60 {
        return None;
    }
    Some((h, m, s.min(59)))
}

fn days_from_civil(year: i64, month: u32, day: u32) -> Option<i64> {
    if !(1970..=9999).contains(&year) || !(1..=12).contains(&month) || !(1..=31).contains(&day) {
        return None;
    }
    let y = year - i64::from(month <= 2);
    let era = y.div_euclid(400);
    let yoe = y - era * 400;
    let m = i64::from(month);
    let d = i64::from(day);
    let doy = (153 * (m + if m > 2 { -3 } else { 9 }) + 2) / 5 + d - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    Some(era * 146_097 + doe - 719_468)
}

/// Parses RFC 9110 HTTP-date strings (IMF-fixdate, RFC 850, and ANSI C `asctime`) into UTC Unix
/// timestamps without external date crate dependencies.
fn parse_http_date_unix_secs(raw: &str) -> Option<i64> {
    let parts: Vec<&str> = raw.split_whitespace().collect();
    let (year, month, day, hms) = match parts.as_slice() {
        // IMF-fixdate: "Wed, 21 Oct 2026 07:28:00 GMT"
        [_, day_s, mon_s, year_s, time_s, tz] if tz.eq_ignore_ascii_case("gmt") => (
            year_s.parse::<i64>().ok()?,
            parse_http_month(mon_s)?,
            day_s.parse::<u32>().ok()?,
            parse_hms(time_s)?,
        ),
        // RFC 850: "Sunday, 06-Nov-94 08:49:37 GMT"
        [_, dmy, time_s, tz] if tz.eq_ignore_ascii_case("gmt") => {
            let mut segs = dmy.split('-');
            let day = segs.next()?.parse::<u32>().ok()?;
            let month = parse_http_month(segs.next()?)?;
            let yy = segs.next()?.parse::<i64>().ok()?;
            if segs.next().is_some() || !(0..=99).contains(&yy) {
                return None;
            }
            let year = if yy >= 70 { 1900 + yy } else { 2000 + yy };
            (year, month, day, parse_hms(time_s)?)
        }
        // ANSI C asctime: "Sun Nov  6 08:49:37 1994"
        [_, mon_s, day_s, time_s, year_s] => (
            year_s.parse::<i64>().ok()?,
            parse_http_month(mon_s)?,
            day_s.parse::<u32>().ok()?,
            parse_hms(time_s)?,
        ),
        _ => return None,
    };

    let days = days_from_civil(year, month, day)?;
    Some(
        days.saturating_mul(86_400)
            .saturating_add(i64::from(hms.0) * 3_600)
            .saturating_add(i64::from(hms.1) * 60)
            .saturating_add(i64::from(hms.2)),
    )
}

fn parse_retry_after_secs_at(headers: &HeaderMap, now: SystemTime) -> Option<u64> {
    let raw = headers.get(RETRY_AFTER)?.to_str().ok()?.trim();
    if raw.is_empty() {
        return None;
    }
    if let Ok(secs) = raw.parse::<u64>() {
        return Some(secs);
    }
    let target_unix = parse_http_date_unix_secs(raw)?;
    let now_secs = now.duration_since(UNIX_EPOCH).ok()?.as_secs();
    let now_i64 = i64::try_from(now_secs).ok()?;
    let delta = target_unix.saturating_sub(now_i64);
    if delta <= 0 {
        Some(0)
    } else {
        u64::try_from(delta).ok()
    }
}

fn parse_retry_after_secs(headers: &HeaderMap) -> Option<u64> {
    parse_retry_after_secs_at(headers, SystemTime::now())
}

fn compute_rate_limit_delay(retry_after: Option<u64>, attempt: u8) -> Duration {
    if let Some(secs) = retry_after {
        return Duration::from_secs(secs.clamp(1, MAX_RETRY_AFTER_SECS));
    }
    let exp_ms = 1_200_u64.saturating_mul(1_u64 << attempt.min(3));
    Duration::from_millis(exp_ms.min(MAX_RETRY_AFTER_SECS * 1_000))
}

fn mix_jitter_seed(mut x: u64) -> u64 {
    x = x.wrapping_add(0x9e37_79b9_7f4a_7c15);
    x = (x ^ (x >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
    x = (x ^ (x >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
    x ^ (x >> 31)
}

fn next_jitter_seed(url: &Url, attempt: u8) -> u64 {
    let seq = BACKOFF_JITTER_COUNTER.fetch_add(1, Ordering::Relaxed);
    let nanos = u64::from(
        SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_or(0, |d| d.subsec_nanos()),
    );
    let url_len = u64::try_from(url.as_str().len()).unwrap_or(0);
    mix_jitter_seed(seq ^ nanos ^ url_len.rotate_left(13) ^ u64::from(attempt))
}

/// Computes bounded exponential backoff (or clamped `Retry-After` delay) with jitter so
/// simultaneous retries against a throttled host spread out instead of stampeding together.
fn compute_backoff_with_jitter(
    retry_after: Option<u64>,
    attempt: u8,
    base_ms: u64,
    jitter_seed: u64,
) -> Duration {
    let max_ms = MAX_RETRY_AFTER_SECS.saturating_mul(1_000);
    let mixed = mix_jitter_seed(jitter_seed);
    if retry_after.is_some() {
        let base_retry_ms =
            u64::try_from(compute_rate_limit_delay(retry_after, attempt).as_millis())
                .unwrap_or(max_ms);
        let jitter_ms = mixed % 251;
        return Duration::from_millis(base_retry_ms.saturating_add(jitter_ms).min(max_ms));
    }
    let exp_ms = base_ms
        .max(100)
        .saturating_mul(1_u64 << attempt.min(4))
        .min(max_ms);
    let max_jitter = (exp_ms / 4).clamp(50, 500);
    let jitter_ms = mixed % (max_jitter + 1);
    Duration::from_millis(exp_ms.saturating_add(jitter_ms).min(max_ms))
}

fn record_host_429_penalty(host_429_until: &DashMap<String, Instant>, url: &Url) {
    let Some(host) = url.host_str() else {
        return;
    };
    let host_key = host.to_ascii_lowercase();
    let target = Instant::now() + ADAPTIVE_429_WINDOW;
    host_429_until
        .entry(host_key)
        .and_modify(|existing| {
            if target > *existing {
                *existing = target;
            }
        })
        .or_insert(target);
}

fn record_host_cooldown(cooldowns: &DashMap<String, Instant>, url: &Url, delay: Duration) {
    let Some(host) = url.host_str() else {
        return;
    };
    let host_key = host.to_ascii_lowercase();
    let target = Instant::now() + delay.min(Duration::from_secs(MAX_RETRY_AFTER_SECS));
    cooldowns
        .entry(host_key)
        .and_modify(|existing| {
            if target > *existing {
                *existing = target;
            }
        })
        .or_insert(target);
}

async fn wait_for_host_cooldown(cooldowns: &DashMap<String, Instant>, url: &Url) {
    let Some(host) = url.host_str() else {
        return;
    };
    let host_key = host.to_ascii_lowercase();
    let maybe_deadline = cooldowns.get(&host_key).map(|entry| *entry.value());
    if let Some(deadline) = maybe_deadline {
        let now = Instant::now();
        if deadline > now {
            let wait = (deadline - now).min(Duration::from_secs(MAX_RETRY_AFTER_SECS));
            tokio::time::sleep(wait).await;
        }
    }
}

#[derive(Copy, Clone, Debug, Eq, PartialEq)]
enum HttpProtocol {
    Auto,
    Http1Only,
}

fn build_direct_client(
    user_agent: &str,
    timeout: Duration,
    jar: Arc<Jar>,
    doh: &DohConfig,
    local_access: LocalSourceAccess,
) -> Result<Client, ScrapeError> {
    build_direct_client_with_protocol(
        user_agent,
        timeout,
        jar,
        doh,
        HttpProtocol::Auto,
        local_access,
    )
}

fn build_direct_client_with_protocol(
    user_agent: &str,
    timeout: Duration,
    jar: Arc<Jar>,
    doh: &DohConfig,
    protocol: HttpProtocol,
    local_access: LocalSourceAccess,
) -> Result<Client, ScrapeError> {
    let resolver: Option<Arc<DohResolver>> = if doh.enabled {
        let fallback = if doh.allow_system_fallback {
            crate::doh::DohFallbackPolicy::SystemDns
        } else {
            crate::doh::DohFallbackPolicy::FailClosed
        };
        match doh.resolve_endpoint() {
            Ok(endpoint) => match DohResolver::new(endpoint, fallback) {
                Ok(r) => Some(Arc::new(r)),
                Err(err) if doh.allow_system_fallback => {
                    warn!(%err, "DoH resolver init failed; falling back to system DNS");
                    None
                }
                Err(err) => return Err(err),
            },
            Err(err) if doh.allow_system_fallback => {
                warn!(%err, "DoH endpoint unresolved; falling back to system DNS");
                None
            }
            Err(err) => return Err(err),
        }
    } else {
        None
    };

    build_reqwest_client_with_protocol(
        user_agent,
        timeout,
        Some(jar),
        None,
        resolver,
        protocol,
        local_access,
    )
}

fn build_reqwest_client(
    user_agent: &str,
    timeout: Duration,
    jar: Option<Arc<Jar>>,
    proxy: Option<reqwest::Proxy>,
    dns_resolver: Option<Arc<DohResolver>>,
    local_access: LocalSourceAccess,
) -> Result<Client, ScrapeError> {
    build_reqwest_client_with_protocol(
        user_agent,
        timeout,
        jar,
        proxy,
        dns_resolver,
        HttpProtocol::Auto,
        local_access,
    )
}

fn build_reqwest_client_with_protocol(
    user_agent: &str,
    timeout: Duration,
    jar: Option<Arc<Jar>>,
    proxy: Option<reqwest::Proxy>,
    dns_resolver: Option<Arc<DohResolver>>,
    protocol: HttpProtocol,
    local_access: LocalSourceAccess,
) -> Result<Client, ScrapeError> {
    let mut headers = HeaderMap::new();
    headers.insert(
        ACCEPT_LANGUAGE,
        HeaderValue::from_static("vi-VN,vi;q=0.9,en-US;q=0.8,en;q=0.7"),
    );

    let mut builder = Client::builder()
        .user_agent(user_agent)
        .default_headers(headers)
        .tcp_nodelay(true)
        .tcp_keepalive(Duration::from_secs(30))
        .connect_timeout(DEFAULT_CONNECT_TIMEOUT)
        .pool_idle_timeout(Duration::from_secs(90))
        .timeout(timeout)
        .redirect(reqwest::redirect::Policy::custom(move |attempt| {
            if attempt.previous().len() >= 10 {
                return attempt.error("too many redirects");
            }
            if let Err(err) = validate_http_url_for_access(attempt.url(), local_access) {
                return attempt.error(err);
            }
            attempt.follow()
        }));

    match protocol {
        HttpProtocol::Http1Only => {
            builder = builder.http1_only().pool_max_idle_per_host(0);
        }
        HttpProtocol::Auto => {
            builder = builder
                .pool_max_idle_per_host(8)
                .http2_adaptive_window(true);
        }
    }

    if let Some(cookie_jar) = jar {
        builder = builder.cookie_provider(cookie_jar);
    }
    if let Some(resolver) = dns_resolver {
        builder = builder.dns_resolver(resolver);
    }
    if let Some(p) = proxy {
        builder = builder.proxy(p);
    } else {
        builder = builder.no_proxy();
    }

    Ok(builder.build()?)
}

async fn fetch_html_with_client(
    client: &Client,
    url: &Url,
    proxy_ep: Option<&ProxyEndpoint>,
    ctx: FetchCtx<'_>,
) -> Result<FetchedPage, ScrapeError> {
    let mut last_err: Option<ScrapeError> = None;
    let mut next_delay: Option<Duration> = None;
    let empty_headers = BTreeMap::new();
    for attempt in 0..=MAX_RETRIES {
        sleep_before_attempt(attempt, &mut next_delay, url, ctx).await;

        let resolved_headers = resolve_request_headers(url, None, &empty_headers, ctx.user_agent);
        let resp = client
            .get(url.as_str())
            .headers(resolved_headers)
            .header(
                ACCEPT,
                "text/html,application/xhtml+xml,application/xml;q=0.9,*/*;q=0.8",
            )
            .send()
            .await;

        match resp {
            Ok(response) => {
                let status = response.status();
                if status == StatusCode::PROXY_AUTHENTICATION_REQUIRED {
                    return Err(ScrapeError::Proxy(
                        "proxy authentication failed (HTTP 407)".to_owned(),
                    ));
                }
                let retry_after = parse_retry_after_secs(response.headers());
                let raw_ct = extract_raw_content_type(response.headers());
                let link_headers = extract_link_headers(response.headers());
                let content_type = extract_media_type(response.headers());
                let final_url = response.url().clone();
                let raw_bytes = read_bounded_bytes(
                    response,
                    MAX_HTML_BYTES,
                    &final_url,
                    ctx.limiter,
                    proxy_ep,
                    ctx.timeout_secs,
                )
                .await?;
                let response_bytes = raw_bytes.len();
                let decoded = crate::encoding::decode_html_bytes(
                    &raw_bytes,
                    raw_ct.as_deref(),
                    final_url.host_str(),
                );
                let body = decoded.text;

                if looks_like_challenge(status, &body) {
                    let host = final_url.host_str().unwrap_or("unknown").to_owned();
                    return Err(ScrapeError::Blocked {
                        host,
                        url: final_url,
                    });
                }

                if status.is_success() {
                    debug!(
                        domain = %crate::diagnostics::log_domain(&final_url),
                        len = response_bytes,
                        proxied = proxy_ep.is_some(),
                        "fetched html page"
                    );
                    return Ok(FetchedPage {
                        final_url,
                        html: body,
                        status: status.as_u16(),
                        content_type,
                        response_bytes,
                        link_headers,
                        detected_encoding: Some(decoded.encoding_label.to_owned()),
                    });
                }

                let sess = session_state_for(ctx.session_domains, &final_url);
                let err = map_http_status_err(status, &final_url, retry_after, &body, sess);
                if should_retry_http_status(
                    status,
                    retry_after,
                    attempt,
                    MAX_RETRIES,
                    url,
                    &final_url,
                    &ctx,
                    &mut next_delay,
                    &err,
                ) {
                    last_err = Some(err);
                    continue;
                }
                return Err(err);
            }
            Err(err) => {
                let retryable = is_retryable_transport(&err);
                let mapped = map_transport_err(err, proxy_ep, url, ctx.timeout_secs);
                if retryable && attempt < MAX_RETRIES {
                    let seed = next_jitter_seed(url, attempt);
                    next_delay = Some(compute_backoff_with_jitter(None, attempt, 350, seed));
                    warn!(%mapped, attempt, "transient transport error, retrying");
                    last_err = Some(mapped);
                    continue;
                }
                return Err(mapped);
            }
        }
    }

    Err(last_err.unwrap_or_else(|| ScrapeError::HttpStatus {
        status: 500,
        url: url.clone(),
    }))
}

async fn post_form_with_client(
    client: &Client,
    url: &Url,
    form: &[(&str, &str)],
    referer: Option<&Url>,
    proxy_ep: Option<&ProxyEndpoint>,
    ctx: FetchCtx<'_>,
) -> Result<FetchedPage, ScrapeError> {
    let empty_headers = BTreeMap::new();
    let resolved_headers = resolve_request_headers(url, referer, &empty_headers, ctx.user_agent);
    let req = client
        .post(url.as_str())
        .headers(resolved_headers)
        .header(ACCEPT, "*/*")
        .header("X-Requested-With", "XMLHttpRequest")
        .form(form);

    let resp = req
        .send()
        .await
        .map_err(|e| map_transport_err(e, proxy_ep, url, ctx.timeout_secs))?;
    let status = resp.status();
    if status == StatusCode::PROXY_AUTHENTICATION_REQUIRED {
        return Err(ScrapeError::Proxy(
            "proxy authentication failed (HTTP 407)".to_owned(),
        ));
    }
    let retry_after = parse_retry_after_secs(resp.headers());
    let raw_ct = extract_raw_content_type(resp.headers());
    let link_headers = extract_link_headers(resp.headers());
    let content_type = extract_media_type(resp.headers());
    let final_url = resp.url().clone();
    let raw_bytes = read_bounded_bytes(
        resp,
        MAX_HTML_BYTES,
        &final_url,
        ctx.limiter,
        proxy_ep,
        ctx.timeout_secs,
    )
    .await?;
    let response_bytes = raw_bytes.len();
    let decoded =
        crate::encoding::decode_html_bytes(&raw_bytes, raw_ct.as_deref(), final_url.host_str());
    let body = decoded.text;
    if status.is_success() {
        return Ok(FetchedPage {
            final_url,
            html: body,
            status: status.as_u16(),
            content_type,
            response_bytes,
            link_headers,
            detected_encoding: Some(decoded.encoding_label.to_owned()),
        });
    }
    let sess = session_state_for(ctx.session_domains, &final_url);
    Err(map_http_status_err(
        status,
        &final_url,
        retry_after,
        &body,
        sess,
    ))
}

fn looks_like_soft_age_gate(html: &str) -> bool {
    let lower = html.to_ascii_lowercase();
    (lower.contains("wpmanga-adault")
        || lower.contains("age-verification-popup")
        || lower.contains("continue-18-button"))
        && !lower.contains("cf-browser-verification")
        && !lower.contains("cf-turnstile")
}

async fn sleep_before_attempt(
    attempt: u8,
    next_delay: &mut Option<Duration>,
    url: &Url,
    ctx: FetchCtx<'_>,
) {
    if let Some(delay) = next_delay.take() {
        tokio::time::sleep(delay).await;
    } else if attempt > 0 {
        let seed = next_jitter_seed(url, attempt);
        let delay = compute_backoff_with_jitter(None, attempt.saturating_sub(1), 300, seed);
        tokio::time::sleep(delay).await;
    }
    if attempt > 0 {
        wait_for_host_cooldown(ctx.cooldowns, url).await;
    }
}

#[expect(
    clippy::too_many_arguments,
    reason = "internal retry/cooldown helper avoids duplicating HTTP 429/503/5xx logic"
)]
fn should_retry_http_status(
    status: StatusCode,
    retry_after: Option<u64>,
    attempt: u8,
    max_retries: u8,
    req_url: &Url,
    final_url: &Url,
    ctx: &FetchCtx<'_>,
    next_delay: &mut Option<Duration>,
    err: &ScrapeError,
) -> bool {
    let seed = next_jitter_seed(final_url, attempt);
    if status == StatusCode::TOO_MANY_REQUESTS {
        let delay = compute_backoff_with_jitter(retry_after, attempt, 1_200, seed);
        record_host_cooldown(ctx.cooldowns, req_url, delay);
        record_host_cooldown(ctx.cooldowns, final_url, delay);
        record_host_429_penalty(ctx.host_429_until, req_url);
        record_host_429_penalty(ctx.host_429_until, final_url);
        if attempt < max_retries {
            warn!(%err, attempt, delay_ms = delay.as_millis(), "rate limited (HTTP 429), backing off with jitter");
            *next_delay = Some(delay);
            return true;
        }
    } else if status == StatusCode::SERVICE_UNAVAILABLE {
        let delay = compute_backoff_with_jitter(retry_after, attempt, 800, seed);
        if retry_after.is_some() {
            record_host_cooldown(ctx.cooldowns, req_url, delay);
            record_host_cooldown(ctx.cooldowns, final_url, delay);
        }
        if attempt < max_retries {
            warn!(%err, attempt, delay_ms = delay.as_millis(), "service unavailable (HTTP 503), backing off with jitter");
            *next_delay = Some(delay);
            return true;
        }
    } else if status.is_server_error() && attempt < max_retries {
        let delay = compute_backoff_with_jitter(None, attempt, 500, seed);
        warn!(%err, attempt, delay_ms = delay.as_millis(), "transient 5xx http status, retrying with backoff");
        *next_delay = Some(delay);
        return true;
    }
    false
}

async fn fetch_json_with_client(
    client: &Client,
    url: &Url,
    service: &'static str,
    user_agent_override: Option<&str>,
    proxy_ep: Option<&ProxyEndpoint>,
    ctx: FetchCtx<'_>,
) -> Result<FetchedPage, ScrapeError> {
    let mut last_err: Option<ScrapeError> = None;
    let mut next_delay: Option<Duration> = None;
    let mut explicit_headers = BTreeMap::new();
    if let Some(ua) = user_agent_override {
        explicit_headers.insert("User-Agent".to_owned(), ua.to_owned());
    }
    for attempt in 0..=MAX_RETRIES {
        sleep_before_attempt(attempt, &mut next_delay, url, ctx).await;

        let resolved_headers =
            resolve_request_headers(url, None, &explicit_headers, ctx.user_agent);
        let req = client
            .get(url.as_str())
            .headers(resolved_headers)
            .header(ACCEPT, "application/json");

        match req.send().await {
            Ok(response) => {
                let status = response.status();
                if status == StatusCode::PROXY_AUTHENTICATION_REQUIRED {
                    return Err(ScrapeError::Proxy(
                        "proxy authentication failed (HTTP 407)".to_owned(),
                    ));
                }
                let retry_after = parse_retry_after_secs(response.headers());
                let content_type = extract_media_type(response.headers());
                let final_url = response.url().clone();
                let raw_bytes = read_bounded_bytes(
                    response,
                    MAX_HTML_BYTES,
                    &final_url,
                    ctx.limiter,
                    proxy_ep,
                    ctx.timeout_secs,
                )
                .await?;
                let response_bytes = raw_bytes.len();
                let body = String::from_utf8_lossy(&raw_bytes).into_owned();

                if status.is_success() {
                    debug!(
                        domain = %crate::diagnostics::log_domain(&final_url),
                        len = response_bytes,
                        service,
                        "fetched json api response"
                    );
                    return Ok(FetchedPage {
                        final_url,
                        html: body,
                        status: status.as_u16(),
                        content_type,
                        response_bytes,
                        link_headers: Vec::new(),
                        detected_encoding: Some("UTF-8".to_owned()),
                    });
                }

                let err = map_api_error_status(service, status, &final_url, retry_after, &body);
                if should_retry_http_status(
                    status,
                    retry_after,
                    attempt,
                    MAX_RETRIES,
                    url,
                    &final_url,
                    &ctx,
                    &mut next_delay,
                    &err,
                ) {
                    last_err = Some(err);
                    continue;
                }
                return Err(err);
            }
            Err(err) => {
                let retryable = is_retryable_transport(&err);
                let mapped = map_transport_err(err, proxy_ep, url, ctx.timeout_secs);
                if retryable && attempt < MAX_RETRIES {
                    let seed = next_jitter_seed(url, attempt);
                    next_delay = Some(compute_backoff_with_jitter(None, attempt, 350, seed));
                    warn!(%mapped, attempt, service, "transient api transport error, retrying");
                    last_err = Some(mapped);
                    continue;
                }
                return Err(mapped);
            }
        }
    }

    Err(last_err.unwrap_or_else(|| ScrapeError::ApiFailure {
        service: service.to_owned(),
        url: url.as_str().to_owned(),
        status: Some(500),
        detail: "exhausted api retries".to_owned(),
    }))
}

fn map_api_error_status(
    service: &'static str,
    status: StatusCode,
    final_url: &Url,
    retry_after: Option<u64>,
    body: &str,
) -> ScrapeError {
    if status == StatusCode::TOO_MANY_REQUESTS {
        ScrapeError::RateLimited {
            url: final_url.as_str().to_owned(),
            retry_after_secs: retry_after,
        }
    } else if status == StatusCode::UNAUTHORIZED || status == StatusCode::FORBIDDEN {
        let host = final_url.host_str().unwrap_or("unknown").to_owned();
        ScrapeError::AccessRestricted {
            host,
            url: final_url.as_str().to_owned(),
            status: status.as_u16(),
            detail: extract_api_error_snippet(body),
        }
    } else {
        ScrapeError::ApiFailure {
            service: service.to_owned(),
            url: final_url.as_str().to_owned(),
            status: Some(status.as_u16()),
            detail: extract_api_error_snippet(body),
        }
    }
}

fn extract_api_error_snippet(body: &str) -> String {
    if let Ok(json) = serde_json::from_str::<serde_json::Value>(body)
        && let Some(first) = json
            .get("errors")
            .and_then(|v| v.as_array())
            .and_then(|a| a.first())
    {
        let title = first.get("title").and_then(|v| v.as_str()).unwrap_or("");
        let detail = first.get("detail").and_then(|v| v.as_str()).unwrap_or("");
        let combined = format!("{title} {detail}").trim().to_owned();
        if !combined.is_empty() {
            return combined;
        }
    }
    let clean: String = body.split_whitespace().collect::<Vec<_>>().join(" ");
    if clean.is_empty() {
        "empty error response".to_owned()
    } else {
        clean.chars().take(180).collect()
    }
}

fn map_http_status_err(
    status: StatusCode,
    final_url: &Url,
    retry_after: Option<u64>,
    body: &str,
    session_state: SessionCookieState,
) -> ScrapeError {
    let host = final_url.host_str().unwrap_or("unknown").to_owned();
    let snippet: String = body
        .split_whitespace()
        .take(24)
        .collect::<Vec<_>>()
        .join(" ");

    if status == StatusCode::TOO_MANY_REQUESTS {
        return ScrapeError::RateLimited {
            url: final_url.as_str().to_owned(),
            retry_after_secs: retry_after,
        };
    }
    if status == StatusCode::PAYMENT_REQUIRED {
        return ScrapeError::classified(ClassifiedFailureDetail {
            code: SourceErrorCode::PaywallOrSubscriptionRequired,
            url: final_url.as_str().to_owned(),
            host: Some(host),
            status: Some(status.as_u16()),
            stage: "http_response".to_owned(),
            detail: format!("HTTP 402 payment/subscription required at {final_url}"),
            evidence: vec![format!("http_status={}", status.as_u16())],
        });
    }
    if status == StatusCode::UNAVAILABLE_FOR_LEGAL_REASONS {
        return ScrapeError::classified(ClassifiedFailureDetail {
            code: SourceErrorCode::GeoRestriction,
            url: final_url.as_str().to_owned(),
            host: Some(host),
            status: Some(status.as_u16()),
            stage: "http_response".to_owned(),
            detail: format!("HTTP 451 region/legal restriction at {final_url}"),
            evidence: vec!["http_status=451".to_owned()],
        });
    }
    if status == StatusCode::UNAUTHORIZED {
        let code = if session_state == SessionCookieState::Present {
            SourceErrorCode::SessionExpired
        } else {
            SourceErrorCode::LoginRequired
        };
        return ScrapeError::classified(ClassifiedFailureDetail {
            code,
            url: final_url.as_str().to_owned(),
            host: Some(host),
            status: Some(401),
            stage: "http_response".to_owned(),
            detail: format!("HTTP 401 authentication required at {final_url}"),
            evidence: vec!["http_status=401".to_owned()],
        });
    }
    if status == StatusCode::FORBIDDEN {
        return ScrapeError::AccessRestricted {
            host,
            url: final_url.as_str().to_owned(),
            status: status.as_u16(),
            detail: if snippet.is_empty() {
                "HTTP 403".to_owned()
            } else {
                snippet
            },
        };
    }
    ScrapeError::HttpStatus {
        status: status.as_u16(),
        url: final_url.clone(),
    }
}

fn extract_image_content_type(headers: &HeaderMap, url: &Url) -> String {
    headers
        .get(CONTENT_TYPE)
        .and_then(|v| v.to_str().ok())
        .map_or_else(
            || guess_mime_from_url(url).to_owned(),
            |s| {
                s.split(';')
                    .next()
                    .unwrap_or("image/jpeg")
                    .trim()
                    .to_owned()
            },
        )
}

async fn fetch_image_with_client(
    client: &Client,
    url: &Url,
    referer: Option<&Url>,
    proxy_ep: Option<&ProxyEndpoint>,
    ctx: FetchCtx<'_>,
    options: ImageFetchOptions,
) -> Result<FetchedBytes, ScrapeError> {
    let max_retries = options.max_retries.unwrap_or(MAX_RETRIES);
    let effective_timeout_secs = options
        .timeout
        .map_or(ctx.timeout_secs, |d| d.as_secs().max(1));
    let mut last_err: Option<ScrapeError> = None;
    let mut next_delay: Option<Duration> = None;
    let empty_headers = BTreeMap::new();
    for attempt in 0..=max_retries {
        sleep_before_attempt(attempt, &mut next_delay, url, ctx).await;

        let resolved_headers =
            resolve_request_headers(url, referer, &empty_headers, ctx.user_agent);
        let mut req = client.get(url.as_str()).headers(resolved_headers).header(
            ACCEPT,
            "image/webp,image/png,image/jpeg,image/apng,image/*;q=0.9,*/*;q=0.8",
        );
        if let Some(custom_timeout) = options.timeout {
            req = req.timeout(custom_timeout);
        }

        match req.send().await {
            Ok(response) => {
                let status = response.status();
                if status == StatusCode::PROXY_AUTHENTICATION_REQUIRED {
                    return Err(ScrapeError::Proxy(
                        "proxy authentication failed (HTTP 407)".to_owned(),
                    ));
                }
                let retry_after = parse_retry_after_secs(response.headers());
                let final_url = response.url().clone();
                if status.is_success() {
                    match read_and_validate_image(
                        response,
                        url,
                        ctx.limiter,
                        proxy_ep,
                        effective_timeout_secs,
                    )
                    .await
                    {
                        Ok(fetched) => return Ok(fetched),
                        Err(err) if attempt < max_retries && is_retryable_image_body_err(&err) => {
                            let seed = next_jitter_seed(url, attempt);
                            next_delay =
                                Some(compute_backoff_with_jitter(None, attempt, 350, seed));
                            last_err = Some(err);
                            continue;
                        }
                        Err(err) => return Err(err),
                    }
                }
                let err = map_image_status_err(status, url, &final_url, retry_after);
                if should_retry_http_status(
                    status,
                    retry_after,
                    attempt,
                    max_retries,
                    url,
                    &final_url,
                    &ctx,
                    &mut next_delay,
                    &err,
                ) {
                    last_err = Some(err);
                    continue;
                }
                return Err(err);
            }
            Err(err) => {
                let retryable = is_retryable_transport(&err);
                let mapped = map_transport_err(err, proxy_ep, url, effective_timeout_secs);
                if retryable && attempt < max_retries {
                    let seed = next_jitter_seed(url, attempt);
                    next_delay = Some(compute_backoff_with_jitter(None, attempt, 350, seed));
                    last_err = Some(mapped);
                    continue;
                }
                return Err(mapped);
            }
        }
    }

    Err(last_err.unwrap_or_else(|| ScrapeError::HttpStatus {
        status: 500,
        url: url.clone(),
    }))
}

fn is_safe_custom_header(name: &str) -> bool {
    let lower = name.trim().to_ascii_lowercase();
    !lower.is_empty()
        && !matches!(
            lower.as_str(),
            "host" | "content-length" | "transfer-encoding" | "connection" | "proxy-authorization"
        )
}

async fn fetch_text_headers_with_client(
    client: &Client,
    url: &Url,
    headers: &[(&str, &str)],
    service: &'static str,
    proxy_ep: Option<&ProxyEndpoint>,
    ctx: FetchCtx<'_>,
) -> Result<FetchedPage, ScrapeError> {
    let mut last_err: Option<ScrapeError> = None;
    let mut next_delay: Option<Duration> = None;
    let explicit_headers = headers_slice_to_map(headers);
    for attempt in 0..=MAX_RETRIES {
        sleep_before_attempt(attempt, &mut next_delay, url, ctx).await;

        let resolved_headers =
            resolve_request_headers(url, None, &explicit_headers, ctx.user_agent);
        let req = client.get(url.as_str()).headers(resolved_headers);

        match req.send().await {
            Ok(response) => {
                let status = response.status();
                if status == StatusCode::PROXY_AUTHENTICATION_REQUIRED {
                    return Err(ScrapeError::Proxy(
                        "proxy authentication failed (HTTP 407)".to_owned(),
                    ));
                }
                let retry_after = parse_retry_after_secs(response.headers());
                let content_type = extract_media_type(response.headers());
                let final_url = response.url().clone();
                let raw_bytes = read_bounded_bytes(
                    response,
                    MAX_HTML_BYTES,
                    &final_url,
                    ctx.limiter,
                    proxy_ep,
                    ctx.timeout_secs,
                )
                .await?;
                let response_bytes = raw_bytes.len();
                let body = String::from_utf8_lossy(&raw_bytes).into_owned();

                if status.is_success() {
                    return Ok(FetchedPage {
                        final_url,
                        html: body,
                        status: status.as_u16(),
                        content_type,
                        response_bytes,
                        link_headers: Vec::new(),
                        detected_encoding: Some("UTF-8".to_owned()),
                    });
                }

                let err = map_api_error_status(service, status, &final_url, retry_after, &body);
                if should_retry_http_status(
                    status,
                    retry_after,
                    attempt,
                    MAX_RETRIES,
                    url,
                    &final_url,
                    &ctx,
                    &mut next_delay,
                    &err,
                ) {
                    last_err = Some(err);
                    continue;
                }
                return Err(err);
            }
            Err(err) => {
                let retryable = is_retryable_transport(&err);
                let mapped = map_transport_err(err, proxy_ep, url, ctx.timeout_secs);
                if retryable && attempt < MAX_RETRIES {
                    let seed = next_jitter_seed(url, attempt);
                    next_delay = Some(compute_backoff_with_jitter(None, attempt, 350, seed));
                    last_err = Some(mapped);
                    continue;
                }
                return Err(mapped);
            }
        }
    }

    Err(last_err.unwrap_or_else(|| ScrapeError::ApiFailure {
        service: service.to_owned(),
        url: url.as_str().to_owned(),
        status: Some(500),
        detail: "exhausted retries".to_owned(),
    }))
}

async fn fetch_api_bytes_with_client(
    client: &Client,
    url: &Url,
    headers: &[(&str, &str)],
    service: &'static str,
    proxy_ep: Option<&ProxyEndpoint>,
    ctx: FetchCtx<'_>,
) -> Result<FetchedBytes, ScrapeError> {
    let mut last_err: Option<ScrapeError> = None;
    let mut next_delay: Option<Duration> = None;
    let explicit_headers = headers_slice_to_map(headers);
    for attempt in 0..=MAX_RETRIES {
        sleep_before_attempt(attempt, &mut next_delay, url, ctx).await;

        let resolved_headers =
            resolve_request_headers(url, None, &explicit_headers, ctx.user_agent);
        let req = client.get(url.as_str()).headers(resolved_headers);

        match req.send().await {
            Ok(response) => {
                let status = response.status();
                if status == StatusCode::PROXY_AUTHENTICATION_REQUIRED {
                    return Err(ScrapeError::Proxy(
                        "proxy authentication failed (HTTP 407)".to_owned(),
                    ));
                }
                let retry_after = parse_retry_after_secs(response.headers());
                let content_type = extract_media_type(response.headers())
                    .unwrap_or_else(|| "application/octet-stream".to_owned());
                let final_url = response.url().clone();
                let bytes = read_bounded_bytes(
                    response,
                    MAX_HTML_BYTES,
                    &final_url,
                    ctx.limiter,
                    proxy_ep,
                    ctx.timeout_secs,
                )
                .await?;
                if status.is_success() {
                    return Ok(FetchedBytes {
                        bytes,
                        content_type,
                    });
                }
                let snippet = String::from_utf8_lossy(&bytes).into_owned();
                let err = map_api_error_status(service, status, &final_url, retry_after, &snippet);
                if should_retry_http_status(
                    status,
                    retry_after,
                    attempt,
                    MAX_RETRIES,
                    url,
                    &final_url,
                    &ctx,
                    &mut next_delay,
                    &err,
                ) {
                    last_err = Some(err);
                    continue;
                }
                return Err(err);
            }
            Err(err) => {
                let retryable = is_retryable_transport(&err);
                let mapped = map_transport_err(err, proxy_ep, url, ctx.timeout_secs);
                if retryable && attempt < MAX_RETRIES {
                    let seed = next_jitter_seed(url, attempt);
                    next_delay = Some(compute_backoff_with_jitter(None, attempt, 350, seed));
                    last_err = Some(mapped);
                    continue;
                }
                return Err(mapped);
            }
        }
    }

    Err(last_err.unwrap_or_else(|| ScrapeError::ApiFailure {
        service: service.to_owned(),
        url: url.as_str().to_owned(),
        status: Some(500),
        detail: "exhausted api retries".to_owned(),
    }))
}

#[expect(
    clippy::too_many_arguments,
    reason = "mirrors fetch_image_with_client with explicit custom headers"
)]
async fn fetch_image_headers_with_client(
    client: &Client,
    url: &Url,
    referer: Option<&Url>,
    headers: &BTreeMap<String, String>,
    _validation: ImageValidationMode,
    proxy_ep: Option<&ProxyEndpoint>,
    ctx: FetchCtx<'_>,
    options: ImageFetchOptions,
) -> Result<FetchedBytes, ScrapeError> {
    let max_retries = options.max_retries.unwrap_or(MAX_RETRIES);
    let effective_timeout_secs = options
        .timeout
        .map_or(ctx.timeout_secs, |d| d.as_secs().max(1));
    let mut last_err: Option<ScrapeError> = None;
    let mut next_delay: Option<Duration> = None;
    for attempt in 0..=max_retries {
        sleep_before_attempt(attempt, &mut next_delay, url, ctx).await;

        let mut resolved_headers = resolve_request_headers(url, referer, headers, ctx.user_agent);
        if !resolved_headers.contains_key(ACCEPT) {
            resolved_headers.insert(
                ACCEPT,
                HeaderValue::from_static(
                    "image/webp,image/png,image/jpeg,image/apng,image/*;q=0.9,*/*;q=0.8",
                ),
            );
        }
        let mut req = client.get(url.as_str()).headers(resolved_headers);
        if let Some(custom_timeout) = options.timeout {
            req = req.timeout(custom_timeout);
        }

        match req.send().await {
            Ok(response) => {
                let status = response.status();
                if status == StatusCode::PROXY_AUTHENTICATION_REQUIRED {
                    return Err(ScrapeError::Proxy(
                        "proxy authentication failed (HTTP 407)".to_owned(),
                    ));
                }
                let retry_after = parse_retry_after_secs(response.headers());
                let final_url = response.url().clone();
                if status.is_success() {
                    let result = read_and_validate_image(
                        response,
                        url,
                        ctx.limiter,
                        proxy_ep,
                        effective_timeout_secs,
                    )
                    .await;
                    match result {
                        Ok(fetched) => return Ok(fetched),
                        Err(err) if attempt < max_retries && is_retryable_image_body_err(&err) => {
                            let seed = next_jitter_seed(url, attempt);
                            next_delay =
                                Some(compute_backoff_with_jitter(None, attempt, 350, seed));
                            last_err = Some(err);
                            continue;
                        }
                        Err(err) => return Err(err),
                    }
                }
                let err = map_image_status_err(status, url, &final_url, retry_after);
                if should_retry_http_status(
                    status,
                    retry_after,
                    attempt,
                    max_retries,
                    url,
                    &final_url,
                    &ctx,
                    &mut next_delay,
                    &err,
                ) {
                    last_err = Some(err);
                    continue;
                }
                return Err(err);
            }
            Err(err) => {
                let retryable = is_retryable_transport(&err);
                let mapped = map_transport_err(err, proxy_ep, url, effective_timeout_secs);
                if retryable && attempt < max_retries {
                    let seed = next_jitter_seed(url, attempt);
                    next_delay = Some(compute_backoff_with_jitter(None, attempt, 350, seed));
                    last_err = Some(mapped);
                    continue;
                }
                return Err(mapped);
            }
        }
    }

    Err(last_err.unwrap_or_else(|| ScrapeError::HttpStatus {
        status: 500,
        url: url.clone(),
    }))
}

fn is_retryable_image_body_err(err: &ScrapeError) -> bool {
    match err {
        ScrapeError::Timeout { .. } | ScrapeError::Network(_) => true,
        ScrapeError::Classified(detail) => detail.code == SourceErrorCode::ImageDecodeFailed,
        _ => false,
    }
}

async fn read_and_validate_image(
    response: reqwest::Response,
    url: &Url,
    limiter: &BandwidthLimiter,
    proxy_ep: Option<&ProxyEndpoint>,
    timeout_secs: u64,
) -> Result<FetchedBytes, ScrapeError> {
    let content_type = extract_image_content_type(response.headers(), url);
    if !is_acceptable_image_mime(&content_type) {
        return Err(ScrapeError::InvalidImageFormat {
            url: url.clone(),
            detail: format!("non-image MIME type '{content_type}'"),
        });
    }
    let has_identity_encoding = response
        .headers()
        .get(reqwest::header::CONTENT_ENCODING)
        .and_then(|v| v.to_str().ok())
        .is_none_or(|enc| enc.trim().eq_ignore_ascii_case("identity"));
    let expected_content_length = if has_identity_encoding {
        response
            .headers()
            .get(reqwest::header::CONTENT_LENGTH)
            .and_then(|v| v.to_str().ok())
            .and_then(|s| s.trim().parse::<u64>().ok())
    } else {
        None
    };
    let bytes = read_bounded_bytes(
        response,
        MAX_IMAGE_BYTES,
        url,
        limiter,
        proxy_ep,
        timeout_secs,
    )
    .await?;
    if let Some(expected_len) = expected_content_length
        && expected_len > 0
        && u64::try_from(bytes.len()).unwrap_or(u64::MAX) < expected_len
    {
        return Err(ScrapeError::classified(ClassifiedFailureDetail {
            code: SourceErrorCode::ImageDecodeFailed,
            url: url.as_str().to_owned(),
            host: url.host_str().map(str::to_owned),
            status: Some(200),
            stage: "image_validation".to_owned(),
            detail: format!(
                "truncated image download: received {} of {} bytes",
                bytes.len(),
                expected_len
            ),
            evidence: vec![
                format!("received={}", bytes.len()),
                format!("expected={expected_len}"),
            ],
        }));
    }
    let info = inspect_image_bytes(&bytes).map_err(|verr| match verr {
        ImageValidationError::EmptyPayload => ScrapeError::classified(ClassifiedFailureDetail {
            code: SourceErrorCode::ImageDecodeFailed,
            url: url.as_str().to_owned(),
            host: url.host_str().map(str::to_owned),
            status: Some(200),
            stage: "image_validation".to_owned(),
            detail: "upstream returned empty 0-byte image payload".to_owned(),
            evidence: vec!["byte_len=0".to_owned()],
        }),
        ImageValidationError::TruncatedOrCorrupted { format, detail } => {
            ScrapeError::classified(ClassifiedFailureDetail {
                code: SourceErrorCode::ImageDecodeFailed,
                url: url.as_str().to_owned(),
                host: url.host_str().map(str::to_owned),
                status: Some(200),
                stage: "image_validation".to_owned(),
                detail: format!("corrupted/truncated {format} image: {detail}"),
                evidence: vec![
                    format!("format={format}"),
                    format!("byte_len={}", bytes.len()),
                ],
            })
        }
        ImageValidationError::DimensionsTooSmall { width, height } => {
            ScrapeError::classified(ClassifiedFailureDetail {
                code: SourceErrorCode::ImageDecodeFailed,
                url: url.as_str().to_owned(),
                host: url.host_str().map(str::to_owned),
                status: Some(200),
                stage: "image_validation".to_owned(),
                detail: format!(
                    "image dimensions {width}x{height} below minimum comic page threshold"
                ),
                evidence: vec![format!("dimensions={width}x{height}")],
            })
        }
        ImageValidationError::UnsupportedFormat { hint } => ScrapeError::InvalidImageFormat {
            url: url.clone(),
            detail: hint,
        },
    })?;
    // Always trust verified magic-byte codec over CDN Content-Type headers to prevent
    // MIME-vs-payload mismatches (e.g. WebP bytes served with `Content-Type: image/jpeg`).
    let canonical_ct = info.format.mime_type().to_owned();
    Ok(FetchedBytes {
        bytes,
        content_type: canonical_ct,
    })
}

fn map_image_status_err(
    status: StatusCode,
    url: &Url,
    final_url: &Url,
    retry_after: Option<u64>,
) -> ScrapeError {
    if status == StatusCode::TOO_MANY_REQUESTS {
        return ScrapeError::RateLimited {
            url: final_url.as_str().to_owned(),
            retry_after_secs: retry_after,
        };
    }
    if status == StatusCode::FORBIDDEN || status == StatusCode::GONE {
        return ScrapeError::classified(ClassifiedFailureDetail {
            code: SourceErrorCode::ImageSourceChanged,
            url: url.as_str().to_owned(),
            host: url.host_str().map(str::to_owned),
            status: Some(status.as_u16()),
            stage: "image_request".to_owned(),
            detail: format!(
                "image CDN returned HTTP {} (expired token or hotlink block)",
                status.as_u16()
            ),
            evidence: vec![format!("http_status={}", status.as_u16())],
        });
    }
    ScrapeError::classified(ClassifiedFailureDetail {
        code: SourceErrorCode::ImageRequestFailed,
        url: url.as_str().to_owned(),
        host: url.host_str().map(str::to_owned),
        status: Some(status.as_u16()),
        stage: "image_request".to_owned(),
        detail: format!("HTTP {} fetching image {}", status.as_u16(), url),
        evidence: vec![format!("http_status={}", status.as_u16())],
    })
}

fn looks_like_tls_or_peer_reset(lower: &str) -> bool {
    lower.contains("tls")
        || lower.contains("ssl")
        || lower.contains("handshake")
        || lower.contains("certificate")
        || lower.contains("schannel")
        || lower.contains("rustls")
        || lower.contains("connection reset")
        || lower.contains("forcibly closed")
        || lower.contains("unexpected eof")
        || lower.contains("os error 104")
        || lower.contains("os error 10054")
        || lower.contains("broken pipe")
        || lower.contains("connection aborted")
        || lower.contains("closed before message")
        || lower.contains("incomplete message")
        || lower.contains("http2")
        || lower.contains("goaway")
        || lower.contains("protocol error")
}

fn is_retryable_transport(err: &reqwest::Error) -> bool {
    if err.is_timeout() || err.is_connect() || err.is_body() {
        return true;
    }
    let lower = collect_error_chain(err).to_ascii_lowercase();
    looks_like_tls_or_peer_reset(&lower)
}

fn map_transport_err(
    err: reqwest::Error,
    proxy_ep: Option<&ProxyEndpoint>,
    url: &Url,
    timeout_secs: u64,
) -> ScrapeError {
    if let Some(ep) = proxy_ep {
        return ScrapeError::Proxy(redact_secrets(&err.to_string(), ep));
    }
    if err.is_timeout() {
        return ScrapeError::Timeout {
            url: url.clone(),
            timeout_secs,
        };
    }
    let chain = collect_error_chain(&err);
    let lower = chain.to_ascii_lowercase();
    let host = url.host_str().unwrap_or("unknown").to_owned();
    if lower.contains("dns error")
        || lower.contains("failed to lookup")
        || lower.contains("no such host")
        || lower.contains("name or service not known")
        || lower.contains("could not resolve")
        || lower.contains("doh")
    {
        return ScrapeError::DnsFailure {
            host,
            url: url.as_str().to_owned(),
            detail: chain,
        };
    }
    if looks_like_tls_or_peer_reset(&lower) {
        return ScrapeError::TlsFailure {
            host,
            url: url.as_str().to_owned(),
            detail: chain,
        };
    }
    ScrapeError::Network(err)
}

fn collect_error_chain(err: &dyn std::error::Error) -> String {
    let mut parts = vec![err.to_string()];
    let mut cur = err.source();
    let mut depth = 0;
    while let Some(src) = cur
        && depth < 6
    {
        let s = src.to_string();
        if !parts.last().is_some_and(|p| p.contains(&s)) {
            parts.push(s);
        }
        cur = src.source();
        depth += 1;
    }
    parts.join(": ")
}

fn is_proxy_fallback_eligible(err: &ScrapeError) -> bool {
    matches!(
        err,
        ScrapeError::Proxy(_)
            | ScrapeError::Network(_)
            | ScrapeError::Timeout { .. }
            | ScrapeError::DnsFailure { .. }
            | ScrapeError::TlsFailure { .. }
    )
}

fn redact_secrets(raw: &str, ep: &ProxyEndpoint) -> String {
    let mut out = raw.to_owned();
    if let Some(pass) = ep.password.as_deref()
        && !pass.is_empty()
    {
        out = out.replace(pass, "***");
    }
    if let Some(user) = ep.username.as_deref()
        && !user.is_empty()
    {
        out = out.replace(user, "***");
    }
    out
}

fn normalize_domain_pattern(raw: &str) -> String {
    let trimmed = raw.trim().to_ascii_lowercase();
    let without_scheme = trimmed
        .strip_prefix("https://")
        .or_else(|| trimmed.strip_prefix("http://"))
        .unwrap_or(&trimmed);
    let host_only = without_scheme.split('/').next().unwrap_or("");
    let without_port = host_only.split(':').next().unwrap_or("");
    without_port
        .trim_start_matches("*.")
        .trim_start_matches('.')
        .trim_end_matches('.')
        .to_owned()
}

fn domain_matches(host: &str, rule_domain: &str) -> bool {
    if rule_domain.is_empty() || host.is_empty() {
        return false;
    }
    host == rule_domain
        || (host.len() > rule_domain.len()
            && host.ends_with(rule_domain)
            && host.as_bytes()[host.len() - rule_domain.len() - 1] == b'.')
}

/// Normalizes a user-pasted link: trims whitespace, adds `https://` if missing, strips fragments
/// and common tracking parameters (`utm_*`, `fbclid`, `gclid`).
///
/// # Errors
///
/// Returns [`ScrapeError::InvalidUrl`] if the string cannot be parsed into an HTTP(S) URL, or
/// [`ScrapeError::DisallowedHost`] if the host is local or private.
pub fn normalize_url(raw: &str) -> Result<Url, ScrapeError> {
    let stripped_zw: String = raw
        .chars()
        .filter(|c| !matches!(*c, '\u{200B}'..='\u{200D}' | '\u{FEFF}' | '\u{2060}'))
        .collect();
    let mut trimmed = stripped_zw.trim();
    for (open, close) in [('<', '>'), ('"', '"'), ('\'', '\''), ('(', ')'), ('[', ']')] {
        if let Some(inner) = trimmed
            .strip_prefix(open)
            .and_then(|s| s.strip_suffix(close))
        {
            trimmed = inner.trim();
        }
    }
    trimmed = trimmed.trim_end_matches([',', ';']);
    if !trimmed.contains('/') {
        trimmed = trimmed.trim_end_matches('.');
    }
    if trimmed.is_empty() || trimmed.chars().any(char::is_whitespace) {
        return Err(ScrapeError::InvalidUrl(
            "empty or whitespace-containing url".to_owned(),
        ));
    }

    let with_scheme = if trimmed.starts_with("http://") || trimmed.starts_with("https://") {
        trimmed.to_owned()
    } else if trimmed.starts_with("//") {
        format!("https:{trimmed}")
    } else if trimmed.contains("://")
        || trimmed.split_once(':').is_some_and(|(scheme, rest)| {
            !scheme.is_empty()
                && scheme.chars().all(|c| c.is_ascii_alphabetic())
                && !rest.chars().next().is_some_and(|c| c.is_ascii_digit())
        })
    {
        trimmed.to_owned()
    } else {
        format!("https://{trimmed}")
    };

    let mut url =
        Url::parse(&with_scheme).map_err(|e| ScrapeError::InvalidUrl(format!("{trimmed}: {e}")))?;

    if url.scheme() != "http" && url.scheme() != "https" {
        return Err(ScrapeError::InvalidUrl(format!(
            "unsupported scheme: {}",
            url.scheme()
        )));
    }

    if let Some(host) = url.host_str()
        && !host.contains('.')
        && !host.contains(':')
    {
        return Err(ScrapeError::InvalidUrl(format!(
            "invalid domain name: {host}"
        )));
    }

    let keep_fragment = url.fragment().is_some_and(|frag| {
        frag.starts_with('/') || frag.starts_with("!/") || frag == "rtmaga-gallery"
    });
    if !keep_fragment {
        url.set_fragment(None);
    }

    if let Some(raw_query) = url.query() {
        let has_tracking = url.query_pairs().any(|(k, _)| is_tracking_query_key(&k));
        if has_tracking {
            let kept: Vec<&str> = raw_query
                .split('&')
                .filter(|seg| {
                    if seg.is_empty() {
                        return false;
                    }
                    let raw_key = seg.split_once('=').map_or(*seg, |(k, _)| k);
                    !is_tracking_query_key(raw_key)
                })
                .collect();
            if kept.is_empty() {
                url.set_query(None);
            } else {
                let rebuilt = kept.join("&");
                url.set_query(Some(&rebuilt));
            }
        }
    }

    validate_public_http_url(&url)?;
    Ok(url)
}

fn is_tracking_query_key(raw_key: &str) -> bool {
    let lower = raw_key.to_ascii_lowercase();
    let normalized = if lower.contains("%5f") {
        lower.replace("%5f", "_")
    } else {
        lower
    };
    normalized.starts_with("utm_") || normalized == "fbclid" || normalized == "gclid"
}

fn validate_http_url_for_access(url: &Url, access: LocalSourceAccess) -> Result<(), ScrapeError> {
    if url.scheme() != "http" && url.scheme() != "https" {
        return Err(ScrapeError::DisallowedHost(url.scheme().to_owned()));
    }
    if url.host_str().is_none() {
        return Err(ScrapeError::InvalidUrl("missing host".to_owned()));
    }
    match access {
        LocalSourceAccess::PublicOnly => validate_public_http_url(url),
        LocalSourceAccess::AllowLocal => Ok(()),
    }
}

/// Rejects non-HTTP(S) schemes and loopback/private/link-local IP addresses to prevent SSRF.
///
/// # Errors
///
/// Returns [`ScrapeError::DisallowedHost`] if the URL targets a disallowed scheme or local address.
pub fn validate_public_http_url(url: &Url) -> Result<(), ScrapeError> {
    if url.scheme() != "http" && url.scheme() != "https" {
        return Err(ScrapeError::DisallowedHost(url.scheme().to_owned()));
    }
    let Some(host) = url.host_str() else {
        return Err(ScrapeError::InvalidUrl("missing host".to_owned()));
    };
    let lower = host.to_ascii_lowercase();
    if lower == "localhost"
        || lower.ends_with(".localhost")
        || lower.strip_suffix(".local").is_some()
    {
        return Err(ScrapeError::DisallowedHost(host.to_owned()));
    }
    if let Ok(ip) = host.trim_matches(['[', ']']).parse::<IpAddr>()
        && is_disallowed_ip(ip)
    {
        return Err(ScrapeError::DisallowedHost(host.to_owned()));
    }
    Ok(())
}

/// Returns `true` if `ip` is loopback, RFC1918 private, link-local, CGNAT, or unspecified.
pub(crate) fn is_disallowed_ip(ip: IpAddr) -> bool {
    match ip {
        IpAddr::V4(v4) => is_disallowed_ipv4(v4),
        IpAddr::V6(v6) => {
            let s0 = v6.segments()[0];
            v6.is_loopback()
                || v6.is_unspecified()
                || (s0 & 0xfe00) == 0xfc00
                || (s0 & 0xffc0) == 0xfe80
                || v6.to_ipv4_mapped().is_some_and(is_disallowed_ipv4)
        }
    }
}

fn is_disallowed_ipv4(v4: Ipv4Addr) -> bool {
    let octets = v4.octets();
    let is_cgnat = octets[0] == 100 && (octets[1] & 0xc0) == 64;
    v4.is_loopback()
        || v4.is_private()
        || v4.is_link_local()
        || v4.is_broadcast()
        || v4.is_unspecified()
        || octets[0] == 0
        || is_cgnat
}

async fn read_bounded_bytes(
    mut response: reqwest::Response,
    max_bytes: usize,
    url: &Url,
    limiter: &BandwidthLimiter,
    proxy_ep: Option<&ProxyEndpoint>,
    timeout_secs: u64,
) -> Result<Bytes, ScrapeError> {
    let declared_len = if response
        .headers()
        .get(reqwest::header::CONTENT_ENCODING)
        .is_none()
    {
        response.content_length()
    } else {
        None
    };
    if let Some(len) = declared_len
        && u64::try_from(max_bytes).is_ok_and(|cap| len > cap)
    {
        return Err(ScrapeError::HttpStatus {
            status: StatusCode::PAYLOAD_TOO_LARGE.as_u16(),
            url: url.clone(),
        });
    }

    let initial_cap = declared_len
        .and_then(|n| usize::try_from(n).ok())
        .map_or(0, |n| n.min(max_bytes).min(256 * 1024));
    let mut buf = Vec::with_capacity(initial_cap);

    while let Some(chunk) = response
        .chunk()
        .await
        .map_err(|err| map_transport_err(err, proxy_ep, url, timeout_secs))?
    {
        if buf.len().saturating_add(chunk.len()) > max_bytes {
            return Err(ScrapeError::HttpStatus {
                status: StatusCode::PAYLOAD_TOO_LARGE.as_u16(),
                url: url.clone(),
            });
        }
        limiter.acquire(chunk.len()).await;
        buf.extend_from_slice(&chunk);
    }

    if let Some(expected) = declared_len
        && u64::try_from(buf.len()).unwrap_or(0) < expected
    {
        return Err(ScrapeError::classified(ClassifiedFailureDetail {
            code: SourceErrorCode::ImageDecodeFailed,
            url: url.as_str().to_owned(),
            host: url.host_str().map(str::to_owned),
            status: Some(200),
            stage: "image_transfer".to_owned(),
            detail: format!(
                "truncated HTTP body transfer (received {} of {expected} bytes)",
                buf.len()
            ),
            evidence: vec![
                format!("received={}", buf.len()),
                format!("content_length={expected}"),
            ],
        }));
    }

    Ok(Bytes::from(buf))
}

/// Detects whether an HTTP response looks like an anti-bot verification challenge page.
pub fn looks_like_challenge(status: StatusCode, html: &str) -> bool {
    if status != StatusCode::FORBIDDEN && status != StatusCode::SERVICE_UNAVAILABLE {
        return false;
    }
    let lower = html.to_ascii_lowercase();
    lower.contains("cf-browser-verification")
        || lower.contains("cf_chl_opt")
        || lower.contains("just a moment...")
        || lower.contains("ddos-guard")
        || lower.contains("verify you are human")
}

fn is_acceptable_image_mime(content_type: &str) -> bool {
    let lower = content_type.to_ascii_lowercase();
    if lower.starts_with("text/")
        || lower.contains("html")
        || lower.contains("json")
        || lower.contains("javascript")
    {
        return false;
    }
    lower.starts_with("image/")
        || lower == "application/octet-stream"
        || lower == "binary/octet-stream"
}

fn guess_mime_from_url(url: &Url) -> &'static str {
    let ext = std::path::Path::new(url.path())
        .extension()
        .and_then(std::ffi::OsStr::to_str)
        .unwrap_or("");
    if ext.eq_ignore_ascii_case("png") {
        "image/png"
    } else if ext.eq_ignore_ascii_case("webp") {
        "image/webp"
    } else if ext.eq_ignore_ascii_case("avif") {
        "image/avif"
    } else if ext.eq_ignore_ascii_case("gif") {
        "image/gif"
    } else {
        "image/jpeg"
    }
}

const _: () = {
    const fn assert_send_sync<T: Send + Sync>() {}
    assert_send_sync::<HttpClient>();
};

#[cfg(test)]
mod tests {
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    use tokio::net::TcpListener;

    use super::*;

    #[test]
    fn normalize_adds_https_and_strips_tracking() {
        let got = normalize_url("  example.com/series/demo?utm_source=share&page=2#top ")
            .expect("valid url");
        assert_eq!(
            got.as_str(),
            "https://example.com/series/demo?page=2",
            "should normalize scheme, fragment, and tracking params"
        );
    }

    #[test]
    fn normalize_preserves_spa_hash_routes_and_non_tracking_query_syntax() {
        let spa = normalize_url("https://spa.example/#/manga/sky-blade/chapter-2")
            .expect("spa hash route must be valid");
        assert_eq!(
            spa.as_str(),
            "https://spa.example/#/manga/sky-blade/chapter-2",
            "SPA hash-router fragments must be preserved"
        );

        let hashbang = normalize_url("https://spa.example/#!/read/42").expect("hashbang valid");
        assert_eq!(
            hashbang.as_str(),
            "https://spa.example/#!/read/42",
            "hashbang fragments must be preserved"
        );

        let gallery = normalize_url("https://gal.example/work/99#rtmaga-gallery")
            .expect("gallery marker valid");
        assert_eq!(
            gallery.fragment(),
            Some("rtmaga-gallery"),
            "internal rtmaga-gallery fragment must be preserved"
        );

        let raw_query =
            normalize_url("https://cat.example/titles?includedTags[]=action&all&sig=a+b/c")
                .expect("raw query valid");
        assert_eq!(
            raw_query.as_str(),
            "https://cat.example/titles?includedTags[]=action&all&sig=a+b/c",
            "non-tracking query parameters must not be re-encoded or mutated"
        );

        let mixed = normalize_url(
            "https://cat.example/titles?includedTags[]=action&utm_medium=share&all&fbclid=xyz",
        )
        .expect("mixed query valid");
        assert_eq!(
            mixed.as_str(),
            "https://cat.example/titles?includedTags[]=action&all",
            "stripping tracking params must preserve surviving raw query syntax"
        );
    }

    #[test]
    fn rejects_loopback_and_private_ips() {
        assert!(normalize_url("http://127.0.0.1:8080/a").is_err());
        assert!(normalize_url("http://localhost/a").is_err());
        assert!(normalize_url("http://192.168.1.5/a").is_err());
        assert!(normalize_url("http://10.0.0.1/a").is_err());
        assert!(normalize_url("http://100.64.0.1/a").is_err());
        assert!(normalize_url("http://0.1.2.3/a").is_err());
        assert!(normalize_url("http://[::1]/a").is_err());
        assert!(normalize_url("http://[fe80::1]/a").is_err());
        assert!(normalize_url("http://[::ffff:127.0.0.1]/a").is_err());
        assert!(normalize_url("http://[::ffff:169.254.169.254]/latest").is_err());
    }

    #[test]
    fn rejects_non_image_mime_types() {
        assert!(is_acceptable_image_mime("image/jpeg"));
        assert!(is_acceptable_image_mime("image/webp"));
        assert!(is_acceptable_image_mime("application/octet-stream"));
        assert!(!is_acceptable_image_mime("text/html"));
        assert!(!is_acceptable_image_mime("application/xhtml+xml"));
        assert!(!is_acceptable_image_mime("application/json"));
    }

    #[test]
    fn resolves_per_domain_proxy_rules_and_socks5h_remote_dns() {
        let default_ep = ProxyEndpoint {
            protocol: ProxyProtocol::Socks5,
            host: "proxy.example.net".to_owned(),
            port: 1080,
            username: Some("alice".to_owned()),
            password: Some("s3cr3t!".to_owned()),
        };
        assert_eq!(
            default_ep.sanitized_url().unwrap(),
            "socks5h://proxy.example.net:1080"
        );
        let dbg = format!("{default_ep:?}");
        assert!(!dbg.contains("s3cr3t!"), "Debug must never expose password");
        assert!(!dbg.contains("alice"), "Debug must never expose username");

        let custom_ep = ProxyEndpoint {
            protocol: ProxyProtocol::Http,
            host: "eu.proxy.example.net".to_owned(),
            port: 8080,
            username: None,
            password: None,
        };

        let cfg = ProxyConfig {
            enabled: false,
            default_proxy: default_ep,
            allow_direct_fallback: false,
            domain_rules: vec![
                DomainProxyRule {
                    domain: "blocked.example.org".to_owned(),
                    action: DomainRuleAction::ForceProxy,
                    custom_proxy: None,
                },
                DomainProxyRule {
                    domain: "cdn.blocked.example.org".to_owned(),
                    action: DomainRuleAction::CustomProxy,
                    custom_proxy: Some(custom_ep),
                },
                DomainProxyRule {
                    domain: "direct.example.org".to_owned(),
                    action: DomainRuleAction::ForceDirect,
                    custom_proxy: None,
                },
            ],
        }
        .sanitized();

        assert!(
            cfg.resolve_for_url(&Url::parse("https://other.example.com/a").unwrap())
                .is_none(),
            "Direct Mode must stay direct for unlisted domains"
        );
        assert_eq!(
            cfg.resolve_for_url(&Url::parse("https://sub.blocked.example.org/ch-1").unwrap())
                .map(|(ep, fb)| (ep.port, fb)),
            Some((1080, false))
        );
        assert_eq!(
            cfg.resolve_for_url(&Url::parse("https://cdn.blocked.example.org/1.jpg").unwrap())
                .map(|(ep, _)| ep.port),
            Some(8080),
            "More specific subdomain rule must win over parent domain rule"
        );
        assert!(
            cfg.resolve_for_url(&Url::parse("https://direct.example.org/ch-1").unwrap())
                .is_none()
        );
    }

    #[tokio::test]
    async fn proxy_mode_fails_closed_and_redacts_secrets_on_auth_failure() {
        // Local mock HTTP proxy that always returns 407 Proxy Authentication Required.
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        let server = tokio::spawn(async move {
            if let Ok((mut sock, _)) = listener.accept().await {
                let mut buf = [0_u8; 1024];
                let _ = sock.read(&mut buf).await;
                let _ = sock
                    .write_all(
                        b"HTTP/1.1 407 Proxy Authentication Required\r\nContent-Length: 0\r\nConnection: close\r\n\r\n",
                    )
                    .await;
            }
        });

        let ep = ProxyEndpoint {
            protocol: ProxyProtocol::Http,
            host: "127.0.0.1".to_owned(),
            port: addr.port(),
            username: Some("myuser".to_owned()),
            password: Some("supersecretpass".to_owned()),
        };

        let client = HttpClient::with_policy(HttpPolicy {
            proxy: ProxyConfig {
                enabled: true,
                default_proxy: ep.clone(),
                allow_direct_fallback: false,
                domain_rules: Vec::new(),
            },
            ..HttpPolicy::default()
        })
        .unwrap();

        let test_res = client
            .test_proxy(&ep, Some("http://example.com"))
            .await
            .unwrap();
        assert!(!test_res.ok, "407 proxy auth error must report ok=false");
        assert_eq!(test_res.status_code, Some(407));
        let err_text = test_res.error.unwrap_or_default();
        assert!(!err_text.contains("supersecretpass"));
        assert!(!err_text.contains("myuser"));

        let _ = server.await;
    }

    #[tokio::test]
    async fn unconfigured_proxy_in_proxy_mode_fails_closed_without_leaking_direct() {
        let client = HttpClient::with_policy(HttpPolicy {
            proxy: ProxyConfig {
                enabled: true,
                default_proxy: ProxyEndpoint::default(),
                allow_direct_fallback: false,
                domain_rules: Vec::new(),
            },
            ..HttpPolicy::default()
        })
        .unwrap();

        let err = client
            .fetch_html(&Url::parse("https://example.com/series").unwrap())
            .await
            .expect_err("proxy mode with empty host must fail closed");
        assert!(matches!(err, ScrapeError::Proxy(_)));

        let headless_err = client
            .chromium_proxy_args_for_url(&Url::parse("https://example.com/series").unwrap())
            .expect_err("headless proxy args must also fail closed when proxy is unconfigured");
        assert!(matches!(headless_err, ScrapeError::Proxy(_)));
    }

    #[test]
    fn resolve_for_image_inherits_referer_rules_without_overriding_explicit_cdn_rules() {
        let default_ep = ProxyEndpoint {
            protocol: ProxyProtocol::Socks5,
            host: "global.proxy.example.net".to_owned(),
            port: 1080,
            username: None,
            password: None,
        };
        let cfg = ProxyConfig {
            enabled: true,
            default_proxy: default_ep,
            allow_direct_fallback: false,
            domain_rules: vec![
                DomainProxyRule {
                    domain: "fast-reader.example.org".to_owned(),
                    action: DomainRuleAction::ForceDirect,
                    custom_proxy: None,
                },
                DomainProxyRule {
                    domain: "proxied-cdn.example.net".to_owned(),
                    action: DomainRuleAction::ForceProxy,
                    custom_proxy: None,
                },
            ],
        }
        .sanitized();

        // CDN image with no explicit rule inherits `ForceDirect` from its referer even when global proxy is ON!
        let cdn_img = Url::parse("https://img.unlisted-cdn.example.net/1.jpg").unwrap();
        let fast_ref = Url::parse("https://fast-reader.example.org/ch-1").unwrap();
        assert!(
            cfg.resolve_for_image(&cdn_img, Some(&fast_ref)).is_none(),
            "unlisted CDN image must inherit ForceDirect from referer"
        );

        // Image on explicit ForceDirect host must NOT be overridden by a proxied referer!
        let direct_img = Url::parse("https://cdn.fast-reader.example.org/1.jpg").unwrap();
        let proxied_ref = Url::parse("https://other-site.example.org/ch-1").unwrap();
        assert!(
            cfg.resolve_for_image(&direct_img, Some(&proxied_ref))
                .is_none(),
            "explicit ForceDirect on image domain must not be overridden by referer"
        );

        // Explicit ForceProxy on image domain wins even when referer is ForceDirect.
        let forced_img = Url::parse("https://proxied-cdn.example.net/1.jpg").unwrap();
        assert!(
            cfg.resolve_for_image(&forced_img, Some(&fast_ref))
                .is_some(),
            "explicit ForceProxy on image domain must win over referer"
        );
    }

    #[tokio::test]
    async fn valid_http_proxy_handles_html_images_and_concurrency() {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();

        let server = tokio::spawn(async move {
            // Serve 3 requests: 1 HTML page + 2 concurrent image fetches.
            for _ in 0..3 {
                if let Ok((mut sock, _)) = listener.accept().await {
                    tokio::spawn(async move {
                        let mut buf = [0_u8; 2048];
                        let n = sock.read(&mut buf).await.unwrap_or(0);
                        let req = String::from_utf8_lossy(&buf[..n]);
                        let resp: &[u8] = if req.contains("/img/") {
                            b"HTTP/1.1 200 OK\r\nContent-Type: image/png\r\nContent-Length: 45\r\nConnection: close\r\n\r\n\x89PNG\r\n\x1a\n\x00\x00\x00\x0dIHDR\x00\x00\x03\x20\x00\x00\x04\xb0\x08\x02\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00IEND\xaeB`\x82"
                        } else {
                            b"HTTP/1.1 200 OK\r\nContent-Type: text/html\r\nContent-Length: 19\r\nConnection: close\r\n\r\n<h1>Proxied OK</h1>"
                        };
                        let _ = sock.write_all(resp).await;
                    });
                }
            }
        });

        let ep = ProxyEndpoint {
            protocol: ProxyProtocol::Http,
            host: "127.0.0.1".to_owned(),
            port: addr.port(),
            username: None,
            password: None,
        };
        let client = HttpClient::with_policy(HttpPolicy {
            proxy: ProxyConfig {
                enabled: true,
                default_proxy: ep,
                allow_direct_fallback: false,
                domain_rules: Vec::new(),
            },
            ..HttpPolicy::default()
        })
        .unwrap();

        let page_url = Url::parse("http://proxy-test.example.com/chapter-1").unwrap();
        let img1_url = Url::parse("http://proxy-test.example.com/img/1.png").unwrap();
        let img2_url = Url::parse("http://proxy-test.example.com/img/2.png").unwrap();

        let (page, img1, img2) = tokio::join!(
            client.fetch_html(&page_url),
            client.fetch_image(&img1_url, Some(&page_url)),
            client.fetch_image(&img2_url, Some(&page_url)),
        );

        assert_eq!(page.unwrap().html, "<h1>Proxied OK</h1>");
        assert_eq!(img1.unwrap().content_type, "image/png");
        assert_eq!(img2.unwrap().bytes.len(), 45);

        server.abort();
    }

    #[tokio::test]
    async fn proxy_blocks_ssrf_redirects_to_loopback() {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();

        let server = tokio::spawn(async move {
            if let Ok((mut sock, _)) = listener.accept().await {
                let mut buf = [0_u8; 1024];
                let _ = sock.read(&mut buf).await;
                let _ = sock
                    .write_all(
                        b"HTTP/1.1 302 Found\r\nLocation: http://127.0.0.1:9999/internal\r\nContent-Length: 0\r\nConnection: close\r\n\r\n",
                    )
                    .await;
            }
        });

        let ep = ProxyEndpoint {
            protocol: ProxyProtocol::Http,
            host: "127.0.0.1".to_owned(),
            port: addr.port(),
            username: None,
            password: None,
        };
        let client = HttpClient::with_policy(HttpPolicy {
            proxy: ProxyConfig {
                enabled: true,
                default_proxy: ep,
                allow_direct_fallback: false,
                domain_rules: Vec::new(),
            },
            ..HttpPolicy::default()
        })
        .unwrap();

        let err = client
            .fetch_html(&Url::parse("http://redirect-test.example.com/start").unwrap())
            .await
            .expect_err("redirect to 127.0.0.1 must be blocked as SSRF");
        assert!(matches!(
            err,
            ScrapeError::Proxy(_) | ScrapeError::Network(_)
        ));

        server.abort();
    }

    #[tokio::test]
    async fn proxy_midstream_drop_recovers_and_fails_closed() {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();

        let server = tokio::spawn(async move {
            for _ in 0..=MAX_RETRIES {
                if let Ok((sock, _)) = listener.accept().await {
                    drop(sock);
                }
            }
        });

        let ep = ProxyEndpoint {
            protocol: ProxyProtocol::Http,
            host: "127.0.0.1".to_owned(),
            port: addr.port(),
            username: None,
            password: None,
        };
        let client = HttpClient::with_policy(HttpPolicy {
            proxy: ProxyConfig {
                enabled: true,
                default_proxy: ep,
                allow_direct_fallback: false,
                domain_rules: Vec::new(),
            },
            ..HttpPolicy::default()
        })
        .unwrap();

        let err = client
            .fetch_html(&Url::parse("http://drop-test.example.com/ch").unwrap())
            .await
            .expect_err("proxy drop with fallback disabled must fail closed");
        assert!(matches!(err, ScrapeError::Proxy(_)));

        server.abort();
    }

    #[tokio::test]
    async fn doh_misconfigured_fail_closed_does_not_panic_startup_and_recovers_on_disable() {
        let broken_doh = DohConfig {
            enabled: true,
            provider_id: "nextdns".to_owned(),
            profile_id: "custom".to_owned(),
            custom_profile_id: None,
            allow_system_fallback: false,
        };
        let client = HttpClient::with_policy(HttpPolicy {
            doh: broken_doh,
            ..HttpPolicy::default()
        })
        .expect("misconfigured DoH must never panic or fail startup");

        assert!(!client.is_direct_client_ready());
        let err = client
            .fetch_html(&Url::parse("https://example.com/series").unwrap())
            .await
            .expect_err("fail-closed misconfigured DoH must block direct requests");
        assert!(matches!(err, ScrapeError::Proxy(_)));

        // Disabling / resetting DNS must immediately restore a ready System DNS direct client.
        client.set_doh_config(DohConfig::default());
        assert!(!client.doh_config().enabled);
        assert!(client.is_direct_client_ready());

        // Switching to a valid DoH provider and back to System DNS must keep direct client healthy.
        client.set_doh_config(DohConfig {
            enabled: true,
            provider_id: "cloudflare".to_owned(),
            profile_id: "default".to_owned(),
            custom_profile_id: None,
            allow_system_fallback: false,
        });
        assert!(client.doh_config().enabled);
        assert!(client.is_direct_client_ready());

        client.set_doh_config(DohConfig {
            enabled: false,
            ..client.doh_config()
        });
        assert!(!client.doh_config().enabled);
        assert!(client.is_direct_client_ready());
    }

    #[test]
    fn rate_limit_delay_respects_retry_after_and_caps_maximum() {
        assert_eq!(
            compute_rate_limit_delay(Some(0), 0),
            Duration::from_secs(1),
            "zero Retry-After must clamp up to 1s"
        );
        assert_eq!(
            compute_rate_limit_delay(Some(4), 0),
            Duration::from_secs(4),
            "moderate Retry-After must be honored verbatim"
        );
        assert_eq!(
            compute_rate_limit_delay(Some(120), 0),
            Duration::from_secs(MAX_RETRY_AFTER_SECS),
            "excessive Retry-After must be capped"
        );
        assert_eq!(
            compute_rate_limit_delay(None, 0),
            Duration::from_millis(1_200),
            "attempt 0 fallback backoff must be 1.2s"
        );
        assert_eq!(
            compute_rate_limit_delay(None, 1),
            Duration::from_millis(2_400),
            "attempt 1 fallback backoff must double to 2.4s"
        );
    }

    #[tokio::test]
    async fn image_fetch_retries_after_http_429_and_recovers() {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();

        let server = tokio::spawn(async move {
            for idx in 0..2 {
                if let Ok((mut sock, _)) = listener.accept().await {
                    let mut buf = [0_u8; 2048];
                    let _ = sock.read(&mut buf).await;
                    let resp: &[u8] = if idx == 0 {
                        b"HTTP/1.1 429 Too Many Requests\r\nRetry-After: 1\r\nContent-Length: 0\r\nConnection: close\r\n\r\n"
                    } else {
                        b"HTTP/1.1 200 OK\r\nContent-Type: image/png\r\nContent-Length: 45\r\nConnection: close\r\n\r\n\x89PNG\r\n\x1a\n\x00\x00\x00\x0dIHDR\x00\x00\x03\x20\x00\x00\x04\xb0\x08\x02\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00IEND\xaeB`\x82"
                    };
                    let _ = sock.write_all(resp).await;
                }
            }
        });

        let ep = ProxyEndpoint {
            protocol: ProxyProtocol::Http,
            host: "127.0.0.1".to_owned(),
            port: addr.port(),
            username: None,
            password: None,
        };
        let client = HttpClient::with_policy(HttpPolicy {
            proxy: ProxyConfig {
                enabled: true,
                default_proxy: ep,
                allow_direct_fallback: false,
                domain_rules: Vec::new(),
            },
            ..HttpPolicy::default()
        })
        .unwrap();

        let started = Instant::now();
        let img_url = Url::parse("http://rate-limit-test.example.com/page-1.png").unwrap();
        let fetched = client
            .fetch_image(&img_url, None)
            .await
            .expect("image fetch must recover after transient HTTP 429");
        assert_eq!(
            fetched.content_type, "image/png",
            "recovered response must preserve image content-type"
        );
        assert!(
            started.elapsed() >= Duration::from_millis(850),
            "Retry-After: 1 must pause before retrying"
        );
        assert!(
            client.is_host_rate_limited("rate-limit-test.example.com"),
            "host that returned 429 must enter adaptive throttle window"
        );
        assert!(
            !client.is_host_rate_limited("healthy-cdn.example.com"),
            "unrelated healthy hosts must stay unthrottled"
        );

        server.abort();
    }

    #[tokio::test]
    async fn background_priority_waits_until_foreground_requests_finish() {
        let client = HttpClient::new().expect("default http client");
        let url = Url::parse("https://priority-test.example.com/page").expect("valid url");

        // Hold an active foreground permit.
        let fg_permit = client
            .acquire_host_permit_with_priority(&url, RequestPriority::Foreground)
            .await;

        let bg_client = client.clone();
        let bg_url = url.clone();
        let bg_task = tokio::spawn(async move {
            let _bg = bg_client
                .acquire_host_permit_with_priority(&bg_url, RequestPriority::Background)
                .await;
            Instant::now()
        });

        // Background must stay blocked while foreground is active.
        tokio::time::sleep(Duration::from_millis(80)).await;
        assert!(
            !bg_task.is_finished(),
            "background request must yield while a foreground request is active"
        );

        let release_at = Instant::now();
        drop(fg_permit);

        let bg_acquired_at = tokio::time::timeout(Duration::from_secs(2), bg_task)
            .await
            .expect("background task should unblock after foreground completes")
            .expect("background task should not panic");
        assert!(
            bg_acquired_at >= release_at,
            "background permit must only be acquired after foreground finishes"
        );
    }

    #[tokio::test]
    async fn prefetch_priority_waits_until_foreground_requests_finish() {
        let client = HttpClient::new().expect("default http client");
        let url = Url::parse("https://priority-prefetch.example.com/img.jpg").expect("valid url");

        let fg_permit = client
            .acquire_img_permit_with_priority(&url, RequestPriority::Foreground)
            .await;

        let pf_client = client.clone();
        let pf_url = url.clone();
        let pf_task = tokio::spawn(async move {
            let _pf = pf_client
                .acquire_img_permit_with_priority(&pf_url, RequestPriority::Prefetch)
                .await;
            Instant::now()
        });

        // Prefetch must stay blocked even beyond the old 250ms timeout while foreground is active.
        tokio::time::sleep(Duration::from_millis(300)).await;
        assert!(
            !pf_task.is_finished(),
            "prefetch request must yield while a foreground request is active"
        );

        let release_at = Instant::now();
        drop(fg_permit);

        let pf_acquired_at = tokio::time::timeout(Duration::from_secs(2), pf_task)
            .await
            .expect("prefetch task should unblock after foreground completes")
            .expect("prefetch task should not panic");
        assert!(
            pf_acquired_at >= release_at,
            "prefetch permit must only be acquired after foreground finishes"
        );
    }

    #[tokio::test]
    async fn dedup_inflight_shares_single_execution_for_concurrent_callers() {
        let map: InFlightMap<String> = DashMap::new();
        let hits = Arc::new(AtomicUsize::new(0));

        let run = || {
            let map = &map;
            let hits = Arc::clone(&hits);
            async move {
                dedup_inflight(
                    map,
                    "https://example.com/catalog".to_owned(),
                    None,
                    || async move {
                        hits.fetch_add(1, Ordering::SeqCst);
                        tokio::time::sleep(Duration::from_millis(60)).await;
                        Ok("catalog-payload".to_owned())
                    },
                )
                .await
            }
        };

        let (r1, r2, r3) = tokio::join!(run(), run(), run());
        assert_eq!(r1.unwrap(), "catalog-payload");
        assert_eq!(r2.unwrap(), "catalog-payload");
        assert_eq!(r3.unwrap(), "catalog-payload");
        assert_eq!(
            hits.load(Ordering::SeqCst),
            1,
            "concurrent identical fetches must share one upstream execution"
        );
    }

    #[tokio::test]
    async fn dedup_inflight_leader_cancellation_does_not_poison_uncancelled_follower() {
        let map: InFlightMap<String> = DashMap::new();
        let hits = Arc::new(AtomicUsize::new(0));
        let leader_token = CancellationToken::new();

        let leader_cancel = leader_token.clone();
        let leader_hits = Arc::clone(&hits);
        let leader = dedup_inflight(
            &map,
            "img_strict|https://example.com/p1.png".to_owned(),
            Some(&leader_cancel),
            || async move {
                leader_hits.fetch_add(1, Ordering::SeqCst);
                tokio::time::sleep(Duration::from_secs(5)).await;
                Ok("slow".to_owned())
            },
        );

        let follower_hits = Arc::clone(&hits);
        let follower = async {
            tokio::time::sleep(Duration::from_millis(25)).await;
            dedup_inflight(
                &map,
                "img_strict|https://example.com/p1.png".to_owned(),
                None,
                || async move {
                    follower_hits.fetch_add(1, Ordering::SeqCst);
                    Ok("recovered-by-follower".to_owned())
                },
            )
            .await
        };

        let canceller = async {
            tokio::time::sleep(Duration::from_millis(50)).await;
            leader_token.cancel();
        };

        let (leader_res, follower_res, ()) = tokio::join!(leader, follower, canceller);
        assert!(
            matches!(leader_res, Err(ScrapeError::Cancelled)),
            "cancelled leader must abort immediately with ScrapeError::Cancelled"
        );
        assert_eq!(
            follower_res.expect("uncancelled follower must elect itself and succeed"),
            "recovered-by-follower"
        );
        assert_eq!(hits.load(Ordering::SeqCst), 2);
    }

    #[tokio::test]
    async fn image_fetch_deduplicates_concurrent_identical_requests() {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        let upstream_hits = Arc::new(AtomicUsize::new(0));
        let server_hits = Arc::clone(&upstream_hits);

        let server = tokio::spawn(async move {
            loop {
                if let Ok((mut sock, _)) = listener.accept().await {
                    let hits = Arc::clone(&server_hits);
                    tokio::spawn(async move {
                        let mut buf = [0_u8; 2048];
                        let _ = sock.read(&mut buf).await;
                        hits.fetch_add(1, Ordering::SeqCst);
                        tokio::time::sleep(Duration::from_millis(60)).await;
                        let resp = b"HTTP/1.1 200 OK\r\nContent-Type: image/png\r\nContent-Length: 45\r\nConnection: close\r\n\r\n\x89PNG\r\n\x1a\n\x00\x00\x00\x0dIHDR\x00\x00\x03\x20\x00\x00\x04\xb0\x08\x02\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00IEND\xaeB`\x82";
                        let _ = sock.write_all(resp).await;
                    });
                }
            }
        });

        let ep = ProxyEndpoint {
            protocol: ProxyProtocol::Http,
            host: "127.0.0.1".to_owned(),
            port: addr.port(),
            username: None,
            password: None,
        };
        let client = HttpClient::with_policy(HttpPolicy {
            proxy: ProxyConfig {
                enabled: true,
                default_proxy: ep,
                allow_direct_fallback: false,
                domain_rules: Vec::new(),
            },
            ..HttpPolicy::default()
        })
        .unwrap();

        let img_url = Url::parse("http://dedup-img.example.com/page-01.png").unwrap();
        let (a, b, c) = tokio::join!(
            client.fetch_image(&img_url, None),
            client.fetch_image(&img_url, None),
            client.fetch_image(&img_url, None),
        );
        assert_eq!(a.unwrap().content_type, "image/png");
        assert_eq!(b.unwrap().content_type, "image/png");
        assert_eq!(c.unwrap().content_type, "image/png");
        assert_eq!(
            upstream_hits.load(Ordering::SeqCst),
            1,
            "concurrent image requests for the same URL must hit upstream exactly once"
        );

        server.abort();
    }

    #[tokio::test]
    async fn http_client_with_cancellation_aborts_inflight_fetch_promptly() {
        let token = CancellationToken::new();
        token.cancel();
        let client = HttpClient::new().unwrap().with_cancellation(token);
        let url = Url::parse("https://cancel-test.example.com/chapter/1").unwrap();
        let err = client
            .fetch_html(&url)
            .await
            .expect_err("pre-cancelled client must abort before touching network");
        assert!(
            matches!(err, ScrapeError::Cancelled),
            "pre-cancelled fetch must return ScrapeError::Cancelled"
        );
    }

    #[test]
    fn parses_numeric_and_http_date_retry_after_and_computes_bounded_jittered_backoff() {
        let mut h_num = HeaderMap::new();
        h_num.insert(RETRY_AFTER, HeaderValue::from_static("7"));
        let base_now = UNIX_EPOCH + Duration::from_secs(1_760_000_000);
        assert_eq!(
            parse_retry_after_secs_at(&h_num, base_now),
            Some(7),
            "numeric Retry-After must parse verbatim"
        );

        // RFC 9110 IMF-fixdate: 2015-10-21T07:28:00Z = 1_445_412_480
        let rfc_now = UNIX_EPOCH + Duration::from_secs(1_445_412_472);
        let mut h_date = HeaderMap::new();
        h_date.insert(
            RETRY_AFTER,
            HeaderValue::from_static("Wed, 21 Oct 2015 07:28:00 GMT"),
        );
        assert_eq!(
            parse_retry_after_secs_at(&h_date, rfc_now),
            Some(8),
            "IMF-fixdate Retry-After must resolve delta seconds accurately"
        );

        // Past HTTP-date must clamp cleanly to 0 (then 1s minimum delay).
        let later_now = UNIX_EPOCH + Duration::from_secs(1_445_412_500);
        assert_eq!(
            parse_retry_after_secs_at(&h_date, later_now),
            Some(0),
            "past HTTP-date Retry-After must return 0 delta"
        );

        // Invalid header yields None.
        let mut h_bad = HeaderMap::new();
        h_bad.insert(RETRY_AFTER, HeaderValue::from_static("not-a-date"));
        assert_eq!(
            parse_retry_after_secs_at(&h_bad, rfc_now),
            None,
            "malformed Retry-After must return None"
        );

        // Bounded exponential backoff with jitter: strictly within [base*2^attempt, min(15s, base*2^attempt + max_jitter)].
        let d0 = compute_backoff_with_jitter(None, 0, 1_200, 11);
        let d1 = compute_backoff_with_jitter(None, 1, 1_200, 11);
        let d2 = compute_backoff_with_jitter(None, 2, 1_200, 11);
        let d_cap = compute_backoff_with_jitter(None, 8, 1_200, 99);
        assert!(
            d0 >= Duration::from_millis(1_200) && d0 <= Duration::from_millis(1_500),
            "attempt 0 jittered backoff must stay within [1200ms, 1500ms], got {d0:?}"
        );
        assert!(
            d1 >= Duration::from_millis(2_400) && d1 <= Duration::from_millis(2_900),
            "attempt 1 jittered backoff must double and stay bounded, got {d1:?}"
        );
        assert!(
            d2 >= Duration::from_millis(4_800) && d2 <= Duration::from_millis(5_300),
            "attempt 2 jittered backoff must stay bounded, got {d2:?}"
        );
        assert!(
            d_cap <= Duration::from_secs(MAX_RETRY_AFTER_SECS),
            "extreme attempts must clamp at MAX_RETRY_AFTER_SECS (15s), got {d_cap:?}"
        );

        let d_retry_cap = compute_backoff_with_jitter(Some(120), 0, 1_200, 42);
        assert_eq!(
            d_retry_cap,
            Duration::from_secs(MAX_RETRY_AFTER_SECS),
            "excessive Retry-After with jitter must never exceed 15s ceiling"
        );
    }

    #[tokio::test]
    async fn http_503_with_retry_after_backs_off_and_recovers() {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();

        let server = tokio::spawn(async move {
            for idx in 0..2 {
                if let Ok((mut sock, _)) = listener.accept().await {
                    let mut buf = [0_u8; 2048];
                    let _ = sock.read(&mut buf).await;
                    let resp: &[u8] = if idx == 0 {
                        b"HTTP/1.1 503 Service Unavailable\r\nRetry-After: 1\r\nContent-Length: 4\r\nConnection: close\r\n\r\nbusy"
                    } else {
                        b"HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: 11\r\nConnection: close\r\n\r\n{\"ok\":true}"
                    };
                    let _ = sock.write_all(resp).await;
                }
            }
        });

        let ep = ProxyEndpoint {
            protocol: ProxyProtocol::Http,
            host: "127.0.0.1".to_owned(),
            port: addr.port(),
            username: None,
            password: None,
        };
        let client = HttpClient::with_policy(HttpPolicy {
            proxy: ProxyConfig {
                enabled: true,
                default_proxy: ep,
                allow_direct_fallback: false,
                domain_rules: Vec::new(),
            },
            ..HttpPolicy::default()
        })
        .unwrap();

        let started = Instant::now();
        let url = Url::parse("http://retry503.example.com/api/list").unwrap();
        let fetched = client
            .fetch_text_with_headers(&url, &[("Accept", "application/json")], "test_503")
            .await
            .expect("HTTP 503 with Retry-After must back off and recover");
        assert_eq!(
            fetched.html, "{\"ok\":true}",
            "recovered 503 body must match"
        );
        assert!(
            started.elapsed() >= Duration::from_millis(850),
            "HTTP 503 Retry-After: 1 must honor backoff delay before retrying"
        );

        server.abort();
    }

    #[tokio::test]
    async fn dedup_inflight_preserves_error_variants_and_keys_custom_headers() {
        let url = Url::parse("https://example.com/api/title#frag").unwrap();
        let url_no_frag = Url::parse("https://example.com/api/title").unwrap();
        let h1 = headers_slice_to_map(&[("X-From", "https://viewer.example.jp/web")]);
        let h2 = headers_slice_to_map(&[("x-from", "https://viewer.example.jp/web")]);
        let h3 = headers_slice_to_map(&[("X-From", "https://other.example")]);

        assert_eq!(
            canonical_inflight_key("text", &url, None, &h1),
            canonical_inflight_key("text", &url_no_frag, None, &h2),
            "fragments and header name casing must normalize to identical single-flight keys"
        );
        assert_ne!(
            canonical_inflight_key("text", &url, None, &h1),
            canonical_inflight_key("text", &url, None, &h3),
            "distinct custom header values must NOT coalesce onto the same flight"
        );

        let map: InFlightMap<String> = DashMap::new();
        let target = Url::parse("https://example.com/missing").unwrap();
        let run = || {
            let map = &map;
            let target = target.clone();
            async move {
                dedup_inflight(
                    map,
                    "html|https://example.com/missing".to_owned(),
                    None,
                    || async move {
                        tokio::time::sleep(Duration::from_millis(30)).await;
                        Err(ScrapeError::HttpStatus {
                            status: 404,
                            url: target,
                        })
                    },
                )
                .await
            }
        };
        let (r1, r2) = tokio::join!(run(), run());
        assert!(
            matches!(r1, Err(ScrapeError::HttpStatus { status: 404, .. })),
            "leader error must remain HttpStatus(404)"
        );
        assert!(
            matches!(r2, Err(ScrapeError::HttpStatus { status: 404, .. })),
            "coalesced follower must preserve HttpStatus(404) instead of degrading to Proxy"
        );
        assert!(
            map.is_empty(),
            "in-flight map must be empty after completion"
        );
    }

    #[test]
    fn resolve_request_headers_preserves_explicit_profile_headers_and_falls_back_to_origin() {
        let mut explicit = BTreeMap::new();
        explicit.insert(
            "Referer".to_owned(),
            "https://custom-source.example/episode/42".to_owned(),
        );
        explicit.insert("User-Agent".to_owned(), "RtMaga-Adaptive/4.0".to_owned());
        explicit.insert("X-Requested-With".to_owned(), "XMLHttpRequest".to_owned());
        let api_url = Url::parse("https://api.example.invalid/manga").expect("valid synthetic url");
        let fallback_ref = Url::parse("https://ignored-fallback.example/").expect("valid url");
        let resolved =
            resolve_request_headers(&api_url, Some(&fallback_ref), &explicit, DEFAULT_USER_AGENT);
        assert_eq!(
            resolved.get(REFERER).and_then(|v| v.to_str().ok()),
            Some("https://custom-source.example/episode/42"),
            "explicit Referer must never be overwritten"
        );
        assert_eq!(
            resolved.get(USER_AGENT).and_then(|v| v.to_str().ok()),
            Some("RtMaga-Adaptive/4.0"),
            "explicit User-Agent must never be overwritten"
        );
        assert_eq!(
            resolved
                .get("x-requested-with")
                .and_then(|v| v.to_str().ok()),
            Some("XMLHttpRequest"),
            "safe custom profile headers must be forwarded"
        );

        let generic_url =
            Url::parse("https://cdn.generic-source.example.org/ch1/01.webp").expect("valid url");
        let generic_headers = resolve_request_headers(&generic_url, None, &BTreeMap::new(), "");
        assert_eq!(
            generic_headers.get(REFERER).and_then(|v| v.to_str().ok()),
            Some("https://cdn.generic-source.example.org/"),
            "unknown host must fall back cleanly to origin Referer"
        );
        assert_eq!(
            generic_headers
                .get(USER_AGENT)
                .and_then(|v| v.to_str().ok()),
            Some(DEFAULT_USER_AGENT),
            "empty policy UA must fall back cleanly to DEFAULT_USER_AGENT"
        );
    }

    #[tokio::test]
    async fn http_client_enforces_domain_agnostic_per_host_image_concurrency_cap() {
        let client = HttpClient::with_policy(HttpPolicy {
            max_conn_per_host: 8,
            ..HttpPolicy::default()
        })
        .expect("valid policy");
        let ext_url = Url::parse("https://images.source.example.org/p1.jpg").expect("valid url");
        assert_eq!(
            client
                .inner
                .img_limiter
                .effective_limit_for_host(ext_url.host_str().expect("host")),
            DEFAULT_MAX_CONCURRENT_PER_HOST,
            "external image fetches must clamp at default 4 concurrent requests"
        );

        let url = Url::parse("https://cdn.example.invalid/page-01.jpg").expect("valid url");
        let page_ref = Url::parse("https://reader.example.invalid/chapter/1").expect("valid url");
        let mut headers = BTreeMap::new();
        headers.insert(
            "Origin".to_owned(),
            "https://reader.example.invalid".to_owned(),
        );
        assert_eq!(
            proxy_image_max_in_flight(&url),
            DEFAULT_PROXY_IMAGE_MAX_IN_FLIGHT,
            "generic image hosts keep default proxy concurrency cap"
        );
        let (referer, resolved_headers) =
            resolve_proxy_image_headers(&url, Some(&page_ref), &headers);
        assert_eq!(
            referer.as_ref().map(Url::as_str),
            Some("https://reader.example.invalid/chapter/1"),
            "signed referer must be preserved verbatim without domain hardcoding"
        );
        assert_eq!(
            resolved_headers.get("Origin").map(String::as_str),
            Some("https://reader.example.invalid"),
            "explicit headers must be preserved verbatim"
        );
    }
}
