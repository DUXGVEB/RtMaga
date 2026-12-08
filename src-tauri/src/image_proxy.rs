//! Signed `img://` custom protocol proxy that fetches images with proper `Referer`,
//! scoped source/manga cache ownership, and structured diagnostic logging.

use std::collections::BTreeMap;
use std::future::Future;
use std::sync::Arc;
use std::sync::LazyLock;
use std::sync::atomic::Ordering;
use std::time::Duration;
use std::time::Instant;

use base64::Engine as _;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use bytes::Bytes;
use dashmap::DashMap;
use hmac::{Hmac, Mac};
use http::{Response, StatusCode};
use mangacore::{
    CancellationToken, DescrambleSpec, ImageFetchOptions, ImageValidationMode, PageImage,
    RequestPriority, ScrapeError, descramble_image, inspect_image_bytes,
};
use serde::{Deserialize, Serialize};
use sha2::Sha256;
use tokio::sync::{Semaphore, watch};
use tracing::warn;
use url::Url;

use crate::cache::ImageCache;
use crate::cache::image::{CacheEntryMeta, CachedImage, compress_cover_thumbnail};
use crate::repo::diagnostics::NewDiagnosticLog;
use crate::state::AppState;

type HmacSha256 = Hmac<Sha256>;

/// Failure classes that justify a short negative cache entry and a per-host cooldown.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ImageFailureKind {
    RateLimited,
    Challenge,
    InvalidHtml,
}

const NEGATIVE_TTL: Duration = Duration::from_secs(45);
const DEFAULT_HOST_COOLDOWN: Duration = Duration::from_secs(20);
const MAX_HOST_COOLDOWN: Duration = Duration::from_secs(300);
const DIAGNOSTIC_COOLDOWN: Duration = Duration::from_secs(45);

/// Shareable outcome of one upstream image fetch (success or classified failure).
#[derive(Clone)]
struct ImageFetchOutcome {
    bytes: Option<Bytes>,
    content_type: String,
    status: StatusCode,
    detail: String,
    failure: Option<ImageFailureKind>,
    retry_after_secs: Option<u64>,
}

impl ImageFetchOutcome {
    fn ok(bytes: Bytes, content_type: String) -> Self {
        Self {
            bytes: Some(bytes),
            content_type,
            status: StatusCode::OK,
            detail: String::new(),
            failure: None,
            retry_after_secs: None,
        }
    }

    fn from_error(err: &ScrapeError) -> Self {
        let (status, _) = classify_image_fetch_err(err);
        let retry_after_secs = match err {
            ScrapeError::RateLimited {
                retry_after_secs, ..
            } => *retry_after_secs,
            _ => None,
        };
        Self {
            bytes: None,
            content_type: String::new(),
            status,
            detail: err.to_string(),
            failure: image_failure_kind(err),
            retry_after_secs,
        }
    }

    fn failed(
        status: StatusCode,
        detail: impl Into<String>,
        failure: Option<ImageFailureKind>,
    ) -> Self {
        Self {
            bytes: None,
            content_type: String::new(),
            status,
            detail: detail.into(),
            failure,
            retry_after_secs: None,
        }
    }

    fn into_result(self, url: Url) -> Result<(Bytes, String), ScrapeError> {
        if let Some(bytes) = self.bytes {
            return Ok((bytes, self.content_type));
        }
        let status = self.status.as_u16();
        Err(match self.failure {
            Some(ImageFailureKind::RateLimited) => ScrapeError::RateLimited {
                url: url.to_string(),
                retry_after_secs: self.retry_after_secs,
            },
            Some(ImageFailureKind::InvalidHtml) => ScrapeError::InvalidImageFormat {
                url,
                detail: self.detail,
            },
            Some(ImageFailureKind::Challenge) | None => ScrapeError::HttpStatus { status, url },
        })
    }
}

/// Detects rate-limit, anti-bot challenge, and non-image HTML responses on the image path.
fn image_failure_kind(err: &ScrapeError) -> Option<ImageFailureKind> {
    match err {
        ScrapeError::RateLimited { .. } | ScrapeError::HttpStatus { status: 429, .. } => {
            Some(ImageFailureKind::RateLimited)
        }
        ScrapeError::HttpStatus { status: 415, .. } => Some(ImageFailureKind::InvalidHtml),
        ScrapeError::InvalidImageFormat { detail, .. }
            if {
                let lower = detail.to_ascii_lowercase();
                lower.contains("text/html")
                    || lower.contains("edge/challenge")
                    || lower.contains("html error/challenge")
            } =>
        {
            Some(ImageFailureKind::InvalidHtml)
        }
        _ => {
            let text = err.to_string().to_ascii_lowercase();
            if text.contains("edge/challenge")
                || mangacore::http::looks_like_challenge(StatusCode::FORBIDDEN, &text)
                || mangacore::http::looks_like_challenge(StatusCode::SERVICE_UNAVAILABLE, &text)
            {
                Some(ImageFailureKind::Challenge)
            } else {
                None
            }
        }
    }
}

/// Once a host is challenged or rate-limited, trying mirrors only multiplies the storm.
fn should_halt_fallbacks(failure: Option<ImageFailureKind>) -> bool {
    matches!(
        failure,
        Some(
            ImageFailureKind::RateLimited
                | ImageFailureKind::Challenge
                | ImageFailureKind::InvalidHtml
        )
    )
}

fn host_cooldown_duration(retry_after_secs: Option<u64>) -> Duration {
    match retry_after_secs {
        Some(secs) => Duration::from_secs(secs.clamp(1, MAX_HOST_COOLDOWN.as_secs())),
        None => DEFAULT_HOST_COOLDOWN,
    }
}

fn host_key(url: &Url) -> Option<String> {
    url.host_str()
        .map(|host| host.trim_start_matches("www.").to_ascii_lowercase())
}

static IMAGE_FLIGHTS: LazyLock<DashMap<String, watch::Sender<Option<Arc<ImageFetchOutcome>>>>> =
    LazyLock::new(DashMap::new);
static IMAGE_NEGATIVE_CACHE: LazyLock<DashMap<String, (Arc<ImageFetchOutcome>, Instant)>> =
    LazyLock::new(DashMap::new);
static HOST_COOLDOWNS: LazyLock<DashMap<String, Instant>> = LazyLock::new(DashMap::new);
static HOST_FETCH_PERMITS: LazyLock<DashMap<String, (usize, Arc<Semaphore>)>> =
    LazyLock::new(DashMap::new);
static DIAGNOSTIC_LAST_SEEN: LazyLock<DashMap<String, Instant>> = LazyLock::new(DashMap::new);

/// Canonical URL identity: strip fragments and common tracking parameters.
fn normalized_url_string(url: &Url) -> String {
    let without_fragment = url
        .as_str()
        .split('#')
        .next()
        .unwrap_or(url.as_str())
        .to_owned();
    let Some((base, query)) = without_fragment.split_once('?') else {
        return without_fragment;
    };
    let kept: Vec<&str> = query
        .split('&')
        .filter(|pair| {
            let key = pair.split('=').next().unwrap_or("").to_ascii_lowercase();
            !matches!(
                key.as_str(),
                "utm_source"
                    | "utm_medium"
                    | "utm_campaign"
                    | "utm_term"
                    | "utm_content"
                    | "fbclid"
                    | "gclid"
            )
        })
        .collect();
    if kept.is_empty() {
        base.to_owned()
    } else {
        format!("{base}?{}", kept.join("&"))
    }
}

/// Singleflight identity: normalized URL plus the safe request-shaping headers that affect bytes.
fn normalized_image_key(
    url: &Url,
    referer: Option<&Url>,
    headers: &BTreeMap<String, String>,
    descramble: Option<&DescrambleSpec>,
) -> String {
    let mut parts = vec![format!("img:{}", normalized_url_string(url))];
    if let Some(referer) = referer {
        parts.push(format!("ref:{}", normalized_url_string(referer)));
    }
    for (key, value) in headers {
        let key = key.to_ascii_lowercase();
        // Never put credentials or cookies into a cache key.
        if matches!(key.as_str(), "user-agent" | "origin" | "accept") {
            parts.push(format!("{key}={value}"));
        }
    }
    if let Some(spec) = descramble {
        parts.push(format!("descramble:{spec:?}"));
    }
    parts.join("|")
}

fn negative_cached_image(key: &str) -> Option<Arc<ImageFetchOutcome>> {
    let expired = IMAGE_NEGATIVE_CACHE
        .get(key)
        .is_some_and(|entry| entry.1 <= Instant::now());
    if expired {
        IMAGE_NEGATIVE_CACHE.remove(key);
        return None;
    }
    IMAGE_NEGATIVE_CACHE
        .get(key)
        .map(|entry| Arc::clone(&entry.0))
}

fn remember_negative_image(key: String, outcome: &Arc<ImageFetchOutcome>) {
    if outcome.failure.is_some() {
        IMAGE_NEGATIVE_CACHE.insert(key, (Arc::clone(outcome), Instant::now() + NEGATIVE_TTL));
    }
}

fn record_host_cooldown(url: &Url, retry_after_secs: Option<u64>, failure: ImageFailureKind) {
    let Some(host) = host_key(url) else {
        return;
    };
    let duration = match failure {
        ImageFailureKind::RateLimited => host_cooldown_duration(retry_after_secs),
        ImageFailureKind::Challenge | ImageFailureKind::InvalidHtml => DEFAULT_HOST_COOLDOWN,
    };
    let until = Instant::now() + duration;
    HOST_COOLDOWNS
        .entry(host)
        .and_modify(|current| {
            if *current < until {
                *current = until;
            }
        })
        .or_insert(until);
}

fn host_is_cooling_down(url: &Url) -> Option<Duration> {
    let host = host_key(url)?;
    let remaining = HOST_COOLDOWNS
        .get(&host)?
        .saturating_duration_since(Instant::now());
    (!remaining.is_zero()).then_some(remaining)
}

fn host_fetch_permit(state: &AppState, url: &Url) -> Arc<Semaphore> {
    let host = host_key(url).unwrap_or_else(|| "unknown".to_owned());
    let permits = state
        .profiles
        .get_cached_sync(&host)
        .and_then(|p| usize::try_from(p.max_in_flight.clamp(1, 12)).ok())
        .unwrap_or_else(|| mangacore::http::proxy_image_max_in_flight(url));
    if let Some(existing) = HOST_FETCH_PERMITS.get(&host)
        && existing.0 == permits
    {
        return Arc::clone(&existing.1);
    }
    let sem = Arc::new(Semaphore::new(permits));
    HOST_FETCH_PERMITS.insert(host, (permits, Arc::clone(&sem)));
    sem
}

/// RAII guard removing an in-flight entry from [`IMAGE_FLIGHTS`] even when the leader future is
/// dropped mid-flight (e.g. cancelled prefetch or aborted `WebView` request).
struct ImageFlightGuard {
    key: String,
    tx: watch::Sender<Option<Arc<ImageFetchOutcome>>>,
}

impl Drop for ImageFlightGuard {
    fn drop(&mut self) {
        IMAGE_FLIGHTS.remove_if(&self.key, |_, current| current.same_channel(&self.tx));
    }
}

/// Runs one fetch per key; concurrent callers await the leader and receive its exact outcome.
async fn dedup_image_fetch<F, Fut>(key: String, fetch: F) -> Arc<ImageFetchOutcome>
where
    F: FnOnce() -> Fut,
    Fut: Future<Output = ImageFetchOutcome>,
{
    for _ in 0..3 {
        let (tx, initial_rx) = watch::channel(None);
        let follower_rx = match IMAGE_FLIGHTS.entry(key.clone()) {
            dashmap::mapref::entry::Entry::Occupied(occupied) => {
                let rx = occupied.get().subscribe();
                drop(occupied);
                drop(initial_rx);
                Some(rx)
            }
            dashmap::mapref::entry::Entry::Vacant(vacant) => {
                vacant.insert(tx.clone());
                None
            }
        };

        if let Some(mut rx) = follower_rx {
            drop(tx);
            loop {
                if let Some(outcome) = (*rx.borrow()).clone() {
                    return outcome;
                }
                if rx.changed().await.is_err() {
                    break;
                }
            }
            continue;
        }

        let _guard = ImageFlightGuard {
            key: key.clone(),
            tx: tx.clone(),
        };
        let outcome = Arc::new(fetch().await);
        let _ = tx.send(Some(Arc::clone(&outcome)));
        return outcome;
    }

    Arc::new(ImageFetchOutcome::failed(
        StatusCode::BAD_GATEWAY,
        "image fetch could not be coalesced",
        None,
    ))
}

/// Merges learned per-host [`mangacore::SiteProfile`] headers/referer policy with explicit
/// token headers before delegating canonical shaping to `mangacore::http`.
fn proxy_request_headers(
    url: &Url,
    referer: Option<&Url>,
    headers: &BTreeMap<String, String>,
    profile: Option<&mangacore::SiteProfile>,
) -> (Option<Url>, BTreeMap<String, String>) {
    let mut merged = BTreeMap::new();
    let mut effective_referer = referer.cloned();
    if let Some(p) = profile {
        match p.referer_policy {
            mangacore::RefererPolicy::None => {
                effective_referer = None;
            }
            mangacore::RefererPolicy::Origin => {
                if let Some(ref r) = effective_referer
                    && let Ok(origin) =
                        Url::parse(&format!("{}/", r.origin().ascii_serialization()))
                {
                    effective_referer = Some(origin);
                }
            }
            mangacore::RefererPolicy::Custom => {
                if let Some(ref custom) = p.custom_referer
                    && let Ok(parsed) = Url::parse(custom)
                {
                    effective_referer = Some(parsed);
                }
            }
            _ => {}
        }
        for (k, v) in
            mangacore::filter_profile_headers_for_image(&p.headers, url, effective_referer.as_ref())
        {
            merged.insert(k, v);
        }
    }
    for (k, v) in headers {
        merged.insert(k.clone(), v.clone());
    }
    mangacore::http::resolve_proxy_image_headers(url, effective_referer.as_ref(), &merged)
}

/// Coalesced, negatively cached, host-throttled image fetch used by every proxy path.
async fn fetch_image_candidate_dedup(
    state: &AppState,
    candidate_url: &Url,
    referer: Option<&Url>,
    headers: &BTreeMap<String, String>,
    descramble: Option<&DescrambleSpec>,
    opts: ImageFetchOptions,
    cancel: Option<CancellationToken>,
) -> Result<(Bytes, String), ScrapeError> {
    let profile = referer
        .and_then(|r| r.host_str())
        .and_then(|h| state.profiles.get_cached_sync(h))
        .or_else(|| {
            candidate_url
                .host_str()
                .and_then(|h| state.profiles.get_cached_sync(h))
        });
    let (effective_referer, effective_headers) =
        proxy_request_headers(candidate_url, referer, headers, profile.as_ref());
    let key = normalized_image_key(
        candidate_url,
        effective_referer.as_ref(),
        &effective_headers,
        descramble,
    );

    if let Some(cached) = negative_cached_image(&key) {
        return (*cached).clone().into_result(candidate_url.clone());
    }
    if let Some(remaining) = host_is_cooling_down(candidate_url) {
        let mut outcome = ImageFetchOutcome::failed(
            StatusCode::TOO_MANY_REQUESTS,
            format!(
                "host cooldown active for {} more seconds",
                remaining.as_secs()
            ),
            Some(ImageFailureKind::RateLimited),
        );
        outcome.retry_after_secs = Some(remaining.as_secs().max(1));
        return outcome.into_result(candidate_url.clone());
    }

    let fetch_state = state;
    let fetch_referer = effective_referer;
    let fetch_headers = effective_headers;
    let fetch_descramble = descramble.cloned();
    let outcome = dedup_image_fetch(key.clone(), move || {
        let fetch_url = candidate_url.clone();
        let fetch_referer = fetch_referer.clone();
        let fetch_headers = fetch_headers.clone();
        let fetch_descramble = fetch_descramble.clone();
        async move {
            let permit = host_fetch_permit(fetch_state, &fetch_url);
            let Ok(_permit) = permit.acquire().await else {
                return ImageFetchOutcome::failed(
                    StatusCode::BAD_GATEWAY,
                    "host fetch permit closed",
                    None,
                );
            };
            match fetch_and_descramble_candidate(
                fetch_state,
                &fetch_url,
                fetch_referer.as_ref(),
                &fetch_headers,
                fetch_descramble.as_ref(),
                opts,
                cancel,
            )
            .await
            {
                Ok((bytes, content_type)) => ImageFetchOutcome::ok(bytes, content_type),
                Err(err) => {
                    let outcome = ImageFetchOutcome::from_error(&err);
                    if let Some(failure) = outcome.failure {
                        record_host_cooldown(&fetch_url, outcome.retry_after_secs, failure);
                    }
                    outcome
                }
            }
        }
    })
    .await;

    if outcome.failure.is_some() {
        remember_negative_image(key, &outcome);
    }
    (*outcome).clone().into_result(candidate_url.clone())
}

/// Suppresses repeated `(url, error_code)` diagnostic entries during a cooldown window.
fn should_record_diagnostic(key: String) -> bool {
    let now = Instant::now();
    match DIAGNOSTIC_LAST_SEEN.entry(key) {
        dashmap::mapref::entry::Entry::Occupied(mut entry) => {
            if now.duration_since(*entry.get()) < DIAGNOSTIC_COOLDOWN {
                false
            } else {
                entry.insert(now);
                true
            }
        }
        dashmap::mapref::entry::Entry::Vacant(entry) => {
            entry.insert(now);
            true
        }
    }
}

#[expect(
    clippy::trivially_copy_pass_by_ref,
    reason = "serde skip_serializing_if requires &T signature"
)]
const fn is_false(value: &bool) -> bool {
    !*value
}

#[derive(Debug, Serialize, Deserialize)]
struct TokenPayload {
    /// Primary image URL (or `rtmaga-canvas://` cache-only key).
    u: String,
    /// Fallback mirror URLs.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    f: Vec<String>,
    /// Required `Referer` header URL.
    r: String,
    /// Optional owning manga ID for scoped cache management.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    m: Option<i64>,
    /// Optional owning source site hostname for scoped cache management.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    s: Option<String>,
    /// `true` for persistent cover thumbnails, `false` for transient chapter page images.
    #[serde(default)]
    c: bool,
    /// `true` for Tier 3 streamed canvas pages served strictly from local disk/RAM cache (never HTTP).
    #[serde(default, skip_serializing_if = "is_false")]
    co: bool,
    /// Optional owning chapter URL for post-chapter cache reclamation.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    ch: Option<String>,
    /// Optional metadata-driven tile/XOR descrambling instructions signed into the token.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    d: Option<DescrambleSpec>,
    /// Optional extra HTTP request headers signed into the token.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    h: BTreeMap<String, String>,
}

/// Encodes a [`PageImage`] into an HMAC-signed token safe for the `img://` protocol.
pub(crate) fn encode_page_token(
    image: &PageImage,
    manga_id: Option<i64>,
    site: Option<&str>,
    chapter_url: Option<&str>,
    key: &[u8; 32],
) -> String {
    let derived_site = site.map(str::to_owned).or_else(|| {
        image
            .referer
            .host_str()
            .map(|h| h.trim_start_matches("www.").to_ascii_lowercase())
    });
    let cache_only = image
        .url
        .as_str()
        .starts_with(mangacore::CANVAS_CACHE_SCHEME_PREFIX);
    let payload = TokenPayload {
        u: image.url.as_str().to_owned(),
        f: image
            .fallbacks
            .iter()
            .map(|u| u.as_str().to_owned())
            .collect(),
        r: image.referer.as_str().to_owned(),
        m: manga_id,
        s: derived_site,
        c: false,
        co: cache_only,
        ch: chapter_url.map(str::to_owned),
        d: image.descramble.clone(),
        h: image.headers.clone(),
    };
    sign_payload(&payload, key)
}

/// Encodes a Tier 3 streamed canvas page cache URI (`rtmaga-canvas://...`) into a cache-only
/// signed `img://` token that never falls through to upstream HTTP.
pub(crate) fn encode_canvas_page_token(
    cache_uri: &str,
    referer_url: &str,
    manga_id: Option<i64>,
    site: Option<&str>,
    chapter_url: Option<&str>,
    key: &[u8; 32],
) -> String {
    let derived_site = site.map(str::to_owned).or_else(|| {
        Url::parse(referer_url).ok().and_then(|u| {
            u.host_str()
                .map(|h| h.trim_start_matches("www.").to_ascii_lowercase())
        })
    });
    let payload = TokenPayload {
        u: cache_uri.to_owned(),
        f: Vec::new(),
        r: referer_url.to_owned(),
        m: manga_id,
        s: derived_site,
        c: false,
        co: true,
        ch: chapter_url.map(str::to_owned),
        d: None,
        h: BTreeMap::new(),
    };
    sign_payload(&payload, key)
}

/// Encodes a cover image URL (with its manga page URL as referer) into a signed proxy token.
pub(crate) fn encode_cover_token(
    cover_url: &str,
    referer_url: &str,
    manga_id: Option<i64>,
    site: Option<&str>,
    key: &[u8; 32],
) -> String {
    let derived_site = site.map(str::to_owned).or_else(|| {
        Url::parse(referer_url).ok().and_then(|u| {
            u.host_str()
                .map(|h| h.trim_start_matches("www.").to_ascii_lowercase())
        })
    });
    let payload = TokenPayload {
        u: cover_url.to_owned(),
        f: Vec::new(),
        r: referer_url.to_owned(),
        m: manga_id,
        s: derived_site,
        c: true,
        co: false,
        ch: None,
        d: None,
        h: BTreeMap::new(),
    };
    sign_payload(&payload, key)
}

fn sign_payload(payload: &TokenPayload, key: &[u8; 32]) -> String {
    let json = serde_json::to_vec(payload).expect("TokenPayload serialization cannot fail");
    let encoded_body = URL_SAFE_NO_PAD.encode(&json);

    let mut mac = HmacSha256::new_from_slice(key).expect("HMAC accepts 32-byte keys");
    mac.update(encoded_body.as_bytes());
    let sig = URL_SAFE_NO_PAD.encode(mac.finalize().into_bytes());

    format!("{encoded_body}.{sig}")
}

fn decode_and_verify(token: &str, key: &[u8; 32]) -> Option<TokenPayload> {
    let (body_b64, sig_b64) = token.split_once('.')?;
    let sig_bytes = URL_SAFE_NO_PAD.decode(sig_b64).ok()?;

    let mut mac = HmacSha256::new_from_slice(key).ok()?;
    mac.update(body_b64.as_bytes());
    mac.verify_slice(&sig_bytes).ok()?;

    let json_bytes = URL_SAFE_NO_PAD.decode(body_b64).ok()?;
    serde_json::from_slice(&json_bytes).ok()
}

/// Verified contents extracted from an HMAC-signed `img://` token.
#[derive(Debug, Clone)]
pub(crate) struct VerifiedImageToken {
    pub url: String,
    pub fallbacks: Vec<String>,
    pub referer: String,
    pub manga_id: Option<i64>,
    pub site: Option<String>,
    pub is_cover: bool,
    pub cache_only: bool,
    pub chapter_url: Option<String>,
    pub descramble: Option<DescrambleSpec>,
    pub headers: BTreeMap<String, String>,
}

/// Verifies an HMAC-signed `img://` token and returns its trusted metadata.
pub(crate) fn verify_image_token(token: &str, key: &[u8; 32]) -> Option<VerifiedImageToken> {
    let payload = decode_and_verify(token, key)?;
    let cache_only = payload.co || payload.u.starts_with(mangacore::CANVAS_CACHE_SCHEME_PREFIX);
    Some(VerifiedImageToken {
        url: payload.u,
        fallbacks: payload.f,
        referer: payload.r,
        manga_id: payload.m,
        site: payload.s,
        is_cover: payload.c,
        cache_only,
        chapter_url: payload.ch,
        descramble: payload.d,
        headers: payload.h,
    })
}

fn cache_key_for_token(url: &str, descramble: Option<&DescrambleSpec>) -> String {
    match descramble {
        None => ImageCache::key_for_url(url),
        Some(spec) => {
            use sha2::Digest as _;
            use std::fmt::Write as _;

            let base_key = ImageCache::key_for_url(url);
            let sig = serde_json::to_string(spec).unwrap_or_default();
            let mut hasher = Sha256::new();
            hasher.update(base_key.as_bytes());
            hasher.update(b"|descramble|");
            hasher.update(sig.as_bytes());
            let digest = hasher.finalize();
            let mut out = String::with_capacity(64);
            for b in digest {
                let _ = write!(&mut out, "{b:02x}");
            }
            out
        }
    }
}

/// Executes metadata-driven tile or XOR descrambling off the async runtime via `spawn_blocking`
/// and validates the resulting image bytes via magic-byte header inspection.
async fn descramble_if_needed(
    raw_bytes: Bytes,
    content_type: String,
    descramble: Option<DescrambleSpec>,
) -> Result<(Bytes, String), ScrapeError> {
    let Some(spec) = descramble else {
        return Ok((raw_bytes, content_type));
    };

    tokio::task::spawn_blocking(move || -> Result<(Bytes, String), ScrapeError> {
        let out = descramble_image(&raw_bytes, &spec, Some(&content_type))?;
        inspect_image_bytes(&out.bytes).map_err(|err| ScrapeError::CorruptedData {
            detail: format!("descrambled image failed header validation: {err:?}"),
        })?;
        Ok((Bytes::from(out.bytes), out.content_type))
    })
    .await
    .map_err(|err| ScrapeError::CorruptedData {
        detail: format!("image descramble worker panicked or cancelled: {err}"),
    })?
}

async fn fetch_and_descramble_candidate(
    state: &AppState,
    candidate_url: &Url,
    referer: Option<&Url>,
    headers: &BTreeMap<String, String>,
    descramble: Option<&DescrambleSpec>,
    opts: ImageFetchOptions,
    cancel: Option<CancellationToken>,
) -> Result<(Bytes, String), ScrapeError> {
    let validation = if matches!(descramble, Some(DescrambleSpec::XorMask { .. })) {
        ImageValidationMode::DeferredForDescramble
    } else {
        ImageValidationMode::StrictMagicBytes
    };
    let base_http = state.registry.http();
    let http = match cancel {
        Some(token) => base_http.with_cancellation(token),
        None => base_http.clone(),
    };
    let fetched = http
        .fetch_image_with_headers(candidate_url, referer, headers, validation, opts)
        .await?;
    if fetched.bytes.is_empty() {
        return Err(ScrapeError::CorruptedData {
            detail: "upstream returned an empty image".to_owned(),
        });
    }
    if descramble.is_none() {
        let bytes_check = fetched.bytes.clone();
        let ct_check = fetched.content_type.clone();
        tokio::task::spawn_blocking(move || {
            let info = mangacore::inspect_image_bytes(&bytes_check)
                .map_err(|err| format!("invalid image header: {err:?}"))?;
            if !ct_check.eq_ignore_ascii_case("image/svg+xml")
                && matches!(
                    info.format,
                    mangacore::DetectedImageFormat::Jpeg
                        | mangacore::DetectedImageFormat::Png
                        | mangacore::DetectedImageFormat::Webp
                        | mangacore::DetectedImageFormat::Gif
                        | mangacore::DetectedImageFormat::Bmp
                )
            {
                image::load_from_memory(&bytes_check)
                    .map_err(|e| format!("corrupted raster image failed codec decode: {e}"))?;
            }
            Ok::<(), String>(())
        })
        .await
        .map_err(|e| ScrapeError::CorruptedData {
            detail: format!("image integrity check panicked: {e}"),
        })?
        .map_err(|detail| ScrapeError::CorruptedData { detail })?;
    }
    descramble_if_needed(fetched.bytes, fetched.content_type, descramble.cloned()).await
}

/// Resolves raw image bytes and MIME content-type for a verified `img://` page or cover token
/// without re-fetching from the network when already cached locally or stored in a local archive.
///
/// # Errors
///
/// Returns [`crate::error::AppError`] if the token is invalid or fetching the image fails.
fn clear_retry_caches_for_url(raw_url: &str) {
    if let Ok(parsed_target) = Url::parse(raw_url) {
        if let Some(host) = host_key(&parsed_target) {
            HOST_COOLDOWNS.remove(&host);
        }
        if let Ok(norm) = mangacore::normalize_url(raw_url) {
            let norm_str = norm.to_string();
            IMAGE_NEGATIVE_CACHE
                .retain(|k, _| !k.contains(raw_url) && !k.contains(norm_str.as_str()));
        } else {
            IMAGE_NEGATIVE_CACHE.retain(|k, _| !k.contains(raw_url));
        }
    }
}

#[expect(
    clippy::too_many_lines,
    reason = "resolves local, cached, and network image paths with fallback cancellation"
)]
pub(crate) async fn resolve_image_bytes(
    state: &AppState,
    token: &str,
) -> Result<(Vec<u8>, String, VerifiedImageToken), crate::error::AppError> {
    let verified = verify_image_token(token, &state.proxy_key).ok_or_else(|| {
        crate::error::AppError::InvalidUrl {
            message: "invalid or expired image token".to_owned(),
        }
    })?;

    if crate::services::comics::is_local_comic_url(&verified.url)
        && let Ok(local_url) = Url::parse(&verified.url)
        && local_url.path().starts_with("/page/")
    {
        let (bytes, mime) =
            crate::services::comics::read_local_page_bytes(&state.data_dir, state, &local_url)
                .await?;
        return Ok((bytes, mime, verified));
    }

    let cache_key = cache_key_for_token(&verified.url, verified.descramble.as_ref());
    let meta = CacheEntryMeta {
        site: verified.site.as_deref(),
        manga_id: verified.manga_id,
        is_cover: verified.is_cover,
        chapter_url: verified.chapter_url.as_deref(),
    };

    let cached_hit = if verified.is_cover {
        state.images.get_cover(&cache_key, meta.clone()).await
    } else {
        state.images.get(&cache_key, meta.clone()).await
    };
    if let Some(hit) = cached_hit
        && mangacore::inspect_image_bytes(&hit.bytes).is_ok()
    {
        return Ok((hit.bytes.to_vec(), hit.content_type, verified));
    }

    if verified.cache_only {
        return Err(crate::error::AppError::NotFound {
            message: "streamed canvas page evicted from local cache; reload chapter".to_owned(),
        });
    }

    if crate::services::comics::is_local_comic_url(&verified.url) {
        return Err(crate::error::AppError::NotFound {
            message: "local comic image not found".to_owned(),
        });
    }

    // Coalesce with any concurrent `img://` protocol or prefetch download + descramble for the
    // exact same cache key (which already incorporates `DescrambleSpec`).
    let _flight_guard = {
        let guard = state.images.begin_single_flight(&cache_key).await;
        if guard.is_none() {
            let cached_after_wait = if verified.is_cover {
                state.images.get_cover(&cache_key, meta.clone()).await
            } else {
                state.images.get(&cache_key, meta.clone()).await
            };
            if let Some(hit) = cached_after_wait {
                return Ok((hit.bytes.to_vec(), hit.content_type, verified));
            }
        }
        guard
    };

    let referer = Url::parse(&verified.referer).ok();
    let max_mb = state.max_cache_mb.load(Ordering::Relaxed);

    let mut urls_to_try = Vec::with_capacity(1 + verified.fallbacks.len());
    urls_to_try.push(verified.url.as_str());
    for fb in &verified.fallbacks {
        urls_to_try.push(fb.as_str());
    }

    let mut last_err: Option<crate::error::AppError> = None;
    for candidate_str in urls_to_try {
        let Ok(candidate_url) = Url::parse(candidate_str) else {
            continue;
        };
        match fetch_image_candidate_dedup(
            state,
            &candidate_url,
            referer.as_ref(),
            &verified.headers,
            verified.descramble.as_ref(),
            ImageFetchOptions::default(),
            None,
        )
        .await
        {
            Ok((bytes, content_type)) => {
                if verified.is_cover {
                    let (thumb_bytes, thumb_ct) =
                        compress_cover_thumbnail(bytes, &content_type).await;
                    state
                        .images
                        .put_cover(&cache_key, &thumb_bytes, &thumb_ct, meta.clone())
                        .await;
                    return Ok((thumb_bytes.to_vec(), thumb_ct, verified));
                }
                state
                    .images
                    .put(&cache_key, &bytes, &content_type, max_mb, meta.clone())
                    .await;
                return Ok((bytes.to_vec(), content_type, verified));
            }
            Err(err) => {
                let halt = should_halt_fallbacks(image_failure_kind(&err));
                last_err = Some(crate::error::AppError::from(err));
                if halt {
                    break;
                }
            }
        }
    }

    Err(
        last_err.unwrap_or_else(|| crate::error::AppError::NotFound {
            message: "unable to load image bytes".to_owned(),
        }),
    )
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ResponseCachePolicy {
    Cover,
    NoStorePage,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum CacheLookupMode {
    UseCache,
    BypassCache,
}

/// Pre-warms a chapter page image at [`RequestPriority::Prefetch`] priority into hot RAM and
/// disk cache, aborting immediately if `state.chapter_load_seq` advances past `expected_seq`
/// (e.g. when the user opens a newer chapter or leaves the reader).
pub(crate) async fn prefetch_page_token_for_generation(
    state: &AppState,
    token: &str,
    expected_seq: u64,
) {
    if state.chapter_load_seq.load(Ordering::Acquire) != expected_seq {
        return;
    }
    let Some(payload) = decode_and_verify(token, &state.proxy_key) else {
        return;
    };
    if payload.c || crate::services::comics::is_local_comic_url(&payload.u) {
        return;
    }
    let cache_key = cache_key_for_token(&payload.u, payload.d.as_ref());
    let meta = CacheEntryMeta {
        site: payload.s.as_deref(),
        manga_id: payload.m,
        is_cover: false,
        chapter_url: payload.ch.as_deref(),
    };
    if is_page_already_cached(state, &payload, &cache_key, &meta).await {
        return;
    }

    let mut cancel_rx = state.chapter_cancel_tx.subscribe();

    let prefetch_fut = async {
        let Some(_flight_guard) = state.images.begin_single_flight(&cache_key).await else {
            return;
        };
        if state.chapter_load_seq.load(Ordering::Acquire) != expected_seq {
            return;
        }
        if is_page_already_cached(state, &payload, &cache_key, &meta).await {
            return;
        }
        let referer = Url::parse(&payload.r).ok();
        let max_mb = state.max_cache_mb.load(Ordering::Relaxed);
        let opts = ImageFetchOptions {
            priority: RequestPriority::Prefetch,
            max_retries: Some(0),
            timeout: Some(Duration::from_secs(10)),
        };
        let mut urls_to_try = Vec::with_capacity(1 + payload.f.len());
        urls_to_try.push(payload.u.as_str());
        for fb in &payload.f {
            urls_to_try.push(fb.as_str());
        }
        for candidate_str in urls_to_try {
            if state.chapter_load_seq.load(Ordering::Acquire) != expected_seq {
                return;
            }
            let Ok(candidate_url) = Url::parse(candidate_str) else {
                continue;
            };
            // Do not pass a prefetch-scoped CancellationToken into shared `dedup_image_fetch`;
            // dropping `prefetch_fut` in `tokio::select!` triggers `ImageFlightGuard` cleanly so
            // coalesced foreground requests re-elect a leader instead of inheriting a 502 cancel.
            match fetch_image_candidate_dedup(
                state,
                &candidate_url,
                referer.as_ref(),
                &payload.h,
                payload.d.as_ref(),
                opts,
                None,
            )
            .await
            {
                Ok((bytes, content_type)) => {
                    state
                        .images
                        .put_write_behind(&cache_key, bytes, content_type, max_mb, meta.clone())
                        .await;
                    return;
                }
                Err(err) if should_halt_fallbacks(image_failure_kind(&err)) => return,
                Err(_) => {}
            }
        }
    };

    tokio::select! {
        biased;
        () = async move {
            loop {
                if *cancel_rx.borrow() != expected_seq {
                    break;
                }
                if cancel_rx.changed().await.is_err() {
                    break;
                }
            }
        } => {}
        () = prefetch_fut => {}
    }
}

async fn is_page_already_cached(
    state: &AppState,
    payload: &TokenPayload,
    cache_key: &str,
    meta: &CacheEntryMeta<'_>,
) -> bool {
    if payload.d.is_none() {
        state.images.has_cached_url(&payload.u)
    } else {
        state.images.get(cache_key, meta.clone()).await.is_some()
    }
}

/// Handles an incoming `img://` (or `http://img.localhost/`) protocol request asynchronously.
#[expect(
    clippy::too_many_lines,
    reason = "verifies signed token and routes local, cache-only canvas, cover, and HTTP image paths"
)]
pub(crate) async fn handle_protocol_request(state: &AppState, uri: &str) -> Response<Vec<u8>> {
    let Ok(parsed_uri) = Url::parse(uri) else {
        return error_response(StatusCode::BAD_REQUEST, "invalid proxy uri");
    };

    let token = parsed_uri.path().trim_start_matches('/');
    let mut bypass_cache = false;
    let mut want_full = false;
    let mut priority = RequestPriority::Foreground;
    for (k, v) in parsed_uri.query_pairs() {
        if k == "retry" && v == "1" {
            bypass_cache = true;
        } else if k == "full" && v == "1" {
            want_full = true;
        } else if k == "p" && (v == "bg" || v == "prefetch") {
            priority = RequestPriority::Prefetch;
        }
    }

    let Some(payload) = decode_and_verify(token, &state.proxy_key) else {
        return error_response(StatusCode::FORBIDDEN, "invalid image token");
    };

    let policy = if payload.c {
        ResponseCachePolicy::Cover
    } else {
        ResponseCachePolicy::NoStorePage
    };
    let cache_key = cache_key_for_token(&payload.u, payload.d.as_ref());
    let meta = CacheEntryMeta {
        site: payload.s.as_deref(),
        manga_id: payload.m,
        is_cover: payload.c,
        chapter_url: payload.ch.as_deref(),
    };

    if crate::services::comics::is_local_comic_url(&payload.u)
        && let Ok(local_url) = Url::parse(&payload.u)
        && local_url.path().starts_with("/page/")
    {
        return match crate::services::comics::read_local_page_bytes(
            &state.data_dir,
            state,
            &local_url,
        )
        .await
        {
            Ok((bytes, mime)) => image_ok_response(bytes, &mime, ResponseCachePolicy::NoStorePage),
            Err(err) => error_response(StatusCode::UNPROCESSABLE_ENTITY, &err.to_string()),
        };
    }

    if bypass_cache {
        clear_retry_caches_for_url(&payload.u);
    }

    // Original full-resolution cover request (triggered only when the user clicks to view a cover).
    // Serves from short-lived full_cover_ram or fetches original bytes without overwriting the
    // lightweight compressed thumbnail persisted in `<data_dir>/covers/`.
    if payload.c && want_full {
        if crate::services::comics::is_local_comic_url(&payload.u) {
            return match state.images.get_cover(&cache_key, meta).await {
                Some(hit) => image_ok_response(
                    hit.bytes.to_vec(),
                    &hit.content_type,
                    ResponseCachePolicy::Cover,
                ),
                None => error_response(StatusCode::NOT_FOUND, "local comic cover not found"),
            };
        }
        let lookup = if bypass_cache {
            CacheLookupMode::BypassCache
        } else {
            CacheLookupMode::UseCache
        };
        return fetch_full_cover_image(state, &payload, &cache_key, lookup).await;
    }

    let cache_only = payload.co || payload.u.starts_with(mangacore::CANVAS_CACHE_SCHEME_PREFIX);

    if !bypass_cache || cache_only {
        let cached = if payload.c {
            state.images.get_cover(&cache_key, meta.clone()).await
        } else {
            state.images.get(&cache_key, meta.clone()).await
        };
        if let Some(hit) = cached
            && (hit.content_type.eq_ignore_ascii_case("image/svg+xml")
                || mangacore::inspect_image_bytes(&hit.bytes).is_ok())
        {
            return image_ok_response(hit.bytes.to_vec(), &hit.content_type, policy);
        }
    }

    if cache_only {
        return error_response(
            StatusCode::GONE,
            "streamed canvas page evicted from cache; reload chapter",
        );
    }

    if crate::services::comics::is_local_comic_url(&payload.u) {
        return error_response(StatusCode::NOT_FOUND, "local comic cover not found");
    }

    let _flight_guard = if bypass_cache {
        None
    } else {
        let guard = state.images.begin_single_flight(&cache_key).await;
        if guard.is_none() {
            let cached = if payload.c {
                state.images.get_cover(&cache_key, meta.clone()).await
            } else {
                state.images.get(&cache_key, meta.clone()).await
            };
            if let Some(hit) = cached {
                return image_ok_response(hit.bytes.to_vec(), &hit.content_type, policy);
            }
        }
        guard
    };

    fetch_and_cache_image(state, &payload, &cache_key, meta, policy, priority).await
}

fn build_full_cover_candidates<'a>(
    payload: &'a TokenPayload,
    upgraded: Option<&'a str>,
) -> Vec<&'a str> {
    let mut urls_to_try: Vec<&'a str> = Vec::with_capacity(2 + payload.f.len());
    if let Some(high_res) = upgraded {
        urls_to_try.push(high_res);
    }
    urls_to_try.push(payload.u.as_str());
    for fb in &payload.f {
        urls_to_try.push(fb.as_str());
    }
    urls_to_try
}

async fn fetch_full_cover_image(
    state: &AppState,
    payload: &TokenPayload,
    cache_key: &str,
    lookup: CacheLookupMode,
) -> Response<Vec<u8>> {
    let bypass_cache = lookup == CacheLookupMode::BypassCache;
    if !bypass_cache && let Some(hit) = state.images.get_full_cover_ram(cache_key).await {
        return image_ok_response(
            hit.bytes.to_vec(),
            &hit.content_type,
            ResponseCachePolicy::Cover,
        );
    }

    let flight_key = format!("full:{cache_key}");
    let _flight_guard = if bypass_cache {
        None
    } else {
        let guard = state.images.begin_single_flight(&flight_key).await;
        if guard.is_none()
            && let Some(hit) = state.images.get_full_cover_ram(cache_key).await
        {
            return image_ok_response(
                hit.bytes.to_vec(),
                &hit.content_type,
                ResponseCachePolicy::Cover,
            );
        }
        guard
    };

    let referer = Url::parse(&payload.r).ok();
    let urls_to_try = build_full_cover_candidates(payload, None);

    let mut last_status = StatusCode::BAD_GATEWAY;
    let mut last_detail = "failed to fetch full cover image".to_owned();
    let total = urls_to_try.len();

    for (idx, candidate_str) in urls_to_try.into_iter().enumerate() {
        let Ok(candidate_url) = Url::parse(candidate_str) else {
            continue;
        };
        let opts = ImageFetchOptions {
            priority: RequestPriority::Foreground,
            max_retries: Some(if total > 1 && idx + 1 < total { 1 } else { 2 }),
            timeout: Some(Duration::from_secs(15)),
        };
        match fetch_image_candidate_dedup(
            state,
            &candidate_url,
            referer.as_ref(),
            &payload.h,
            None,
            opts,
            None,
        )
        .await
        {
            Ok((bytes, content_type)) if !bytes.is_empty() => {
                state
                    .images
                    .put_full_cover_ram(
                        cache_key,
                        CachedImage {
                            bytes: bytes.clone(),
                            content_type: content_type.clone(),
                        },
                    )
                    .await;
                return image_ok_response(
                    bytes.to_vec(),
                    &content_type,
                    ResponseCachePolicy::Cover,
                );
            }
            Ok(_) => {
                last_status = StatusCode::UNPROCESSABLE_ENTITY;
                "upstream returned an empty 0-byte cover image".clone_into(&mut last_detail);
            }
            Err(err) => {
                let (st, _) = classify_image_fetch_err(&err);
                let halt = should_halt_fallbacks(image_failure_kind(&err));
                last_status = st;
                last_detail = err.to_string();
                if halt {
                    break;
                }
            }
        }
    }

    // Graceful offline fallback: if network is unreachable, serve the cached thumbnail.
    let meta = CacheEntryMeta {
        site: payload.s.as_deref(),
        manga_id: payload.m,
        is_cover: true,
        chapter_url: None,
    };
    if let Some(hit) = state.images.get_cover(cache_key, meta).await {
        return image_ok_response(
            hit.bytes.to_vec(),
            &hit.content_type,
            ResponseCachePolicy::Cover,
        );
    }

    error_response(last_status, &last_detail)
}

async fn fetch_and_cache_image(
    state: &AppState,
    payload: &TokenPayload,
    cache_key: &str,
    meta: CacheEntryMeta<'_>,
    policy: ResponseCachePolicy,
    priority: RequestPriority,
) -> Response<Vec<u8>> {
    let referer = Url::parse(&payload.r).ok();
    let max_mb = state.max_cache_mb.load(Ordering::Relaxed);

    let mut urls_to_try = Vec::with_capacity(1 + payload.f.len());
    urls_to_try.push(payload.u.as_str());
    for fb in &payload.f {
        urls_to_try.push(fb.as_str());
    }

    let mut last_status = StatusCode::BAD_GATEWAY;
    let mut last_category = "network";
    let mut last_detail = "failed to fetch image".to_owned();
    let total_candidates = urls_to_try.len();

    for (idx, candidate_str) in urls_to_try.into_iter().enumerate() {
        let Ok(candidate_url) = Url::parse(candidate_str) else {
            continue;
        };
        let has_more_mirrors = total_candidates > 1 && idx + 1 < total_candidates;
        let opts = ImageFetchOptions {
            priority,
            max_retries: Some(if has_more_mirrors { 1 } else { 2 }),
            timeout: Some(Duration::from_secs(if has_more_mirrors { 12 } else { 16 })),
        };
        match fetch_image_candidate_dedup(
            state,
            &candidate_url,
            referer.as_ref(),
            &payload.h,
            payload.d.as_ref(),
            opts,
            None,
        )
        .await
        {
            Ok((bytes, content_type)) => {
                if payload.c {
                    let (thumb_bytes, thumb_ct) =
                        compress_cover_thumbnail(bytes, &content_type).await;
                    state
                        .images
                        .put_cover_write_behind(
                            cache_key,
                            thumb_bytes.clone(),
                            thumb_ct.clone(),
                            meta.clone(),
                        )
                        .await;
                    return image_ok_response(thumb_bytes.to_vec(), &thumb_ct, policy);
                }
                state
                    .images
                    .put_write_behind(
                        cache_key,
                        bytes.clone(),
                        content_type.clone(),
                        max_mb,
                        meta.clone(),
                    )
                    .await;
                return image_ok_response(bytes.to_vec(), &content_type, policy);
            }
            Err(err) => {
                warn!(%candidate_url, %err, "failed to fetch or descramble image candidate");
                let halt = should_halt_fallbacks(image_failure_kind(&err));
                let (st, cat) = classify_image_fetch_err(&err);
                last_status = st;
                last_category = cat;
                last_detail = err.to_string();
                if halt {
                    break;
                }
            }
        }
    }

    let dedup_key = Url::parse(&payload.u).map_or_else(
        |_| format!("{}|{}", payload.u, last_category),
        |url| format!("{}|{}", normalized_url_string(&url), last_category),
    );
    if should_record_diagnostic(dedup_key) {
        let _ = state
            .db
            .record_diagnostic_log(&NewDiagnosticLog {
                level: "warn".to_owned(),
                category: last_category.to_owned(),
                message: "Image failed to load after fallback attempts".to_owned(),
                detail: Some(last_detail.clone()),
                source: payload.s.clone(),
                chapter_url: Some(payload.r.clone()),
                failed_url: Some(payload.u.clone()),
                http_status: Some(i64::from(last_status.as_u16())),
                parsing_stage: Some("image_proxy_fetch".to_owned()),
                ..NewDiagnosticLog::default()
            })
            .await;
    }

    error_response(last_status, &last_detail)
}

fn classify_image_fetch_err(err: &ScrapeError) -> (StatusCode, &'static str) {
    match err {
        ScrapeError::Timeout { .. } => (StatusCode::REQUEST_TIMEOUT, "timeout"),
        ScrapeError::RateLimited { .. } => (StatusCode::TOO_MANY_REQUESTS, "rate_limited"),
        ScrapeError::InvalidImageFormat { .. } => {
            (StatusCode::UNSUPPORTED_MEDIA_TYPE, "invalid_image_format")
        }
        ScrapeError::CorruptedData { .. } => (StatusCode::UNPROCESSABLE_ENTITY, "corrupted_data"),
        ScrapeError::Classified(detail) => {
            let status = detail
                .status
                .and_then(|code| StatusCode::from_u16(code).ok())
                .unwrap_or(match detail.code {
                    mangacore::SourceErrorCode::ImageSourceChanged => StatusCode::GONE,
                    mangacore::SourceErrorCode::ImageDecodeFailed => {
                        StatusCode::UNPROCESSABLE_ENTITY
                    }
                    _ => StatusCode::BAD_GATEWAY,
                });
            let cat = match detail.code {
                mangacore::SourceErrorCode::ImageSourceChanged => "image_source_changed",
                mangacore::SourceErrorCode::ImageDecodeFailed => "image_decode_failed",
                mangacore::SourceErrorCode::ImageRequestFailed => "image_request_failed",
                _ => "network",
            };
            (status, cat)
        }
        ScrapeError::HttpStatus { status, .. } => (
            StatusCode::from_u16(*status).unwrap_or(StatusCode::BAD_GATEWAY),
            "http_error",
        ),
        _ => (StatusCode::BAD_GATEWAY, "network"),
    }
}

fn image_ok_response(
    body: Vec<u8>,
    content_type: &str,
    policy: ResponseCachePolicy,
) -> Response<Vec<u8>> {
    let safe_ct = http::HeaderValue::from_str(content_type)
        .unwrap_or_else(|_| http::HeaderValue::from_static("application/octet-stream"));
    // Chapter pages return `no-store` so Android WebView / WebView2 never duplicate large chapter
    // images into their own opaque HTTP disk cache; small covers remain cacheable for instant lists.
    let cache_control = match policy {
        ResponseCachePolicy::Cover => "private, max-age=604800",
        ResponseCachePolicy::NoStorePage => "no-store",
    };
    Response::builder()
        .status(StatusCode::OK)
        .header("Content-Type", safe_ct)
        .header("Cache-Control", cache_control)
        .header("Access-Control-Allow-Origin", "*")
        .body(body)
        .expect("valid static response headers")
}

fn error_response(status: StatusCode, msg: &str) -> Response<Vec<u8>> {
    Response::builder()
        .status(status)
        .header("Content-Type", "text/plain; charset=utf-8")
        .header("Cache-Control", "no-store")
        .header("Access-Control-Allow-Origin", "*")
        .body(msg.as_bytes().to_vec())
        .expect("valid static error response")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn signed_token_round_trips_and_rejects_tampering() {
        let key = [42_u8; 32];
        let img = PageImage::simple(
            Url::parse("https://cdn.example.com/16695/44/0.jpg").expect("valid test url"),
            vec![
                Url::parse("https://cdn2.example.com/16695/44/0.jpg?cdn=1")
                    .expect("valid fallback url"),
            ],
            Url::parse("https://example.com/series/demo-chap-44").expect("valid referer url"),
        );

        let token = encode_page_token(
            &img,
            Some(7),
            Some("example.com"),
            Some("https://example.com/series/demo-chap-44"),
            &key,
        );
        let decoded = decode_and_verify(&token, &key).expect("valid token must decode");
        assert_eq!(decoded.u, img.url.as_str(), "primary URL must round-trip");
        assert_eq!(decoded.f.len(), 1, "fallback count must round-trip");
        assert_eq!(decoded.r, img.referer.as_str(), "referer must round-trip");
        assert_eq!(decoded.m, Some(7), "manga_id must round-trip");
        assert_eq!(
            decoded.s.as_deref(),
            Some("example.com"),
            "site must round-trip"
        );
        assert!(!decoded.c, "page tokens must not be marked as cover");
        assert_eq!(
            decoded.ch.as_deref(),
            Some("https://example.com/series/demo-chap-44"),
            "page tokens must carry chapter url for post-chapter cache cleanup"
        );

        let cover_token = encode_cover_token(
            "https://cdn.example.com/cover.jpg",
            "https://example.com/series/demo",
            Some(7),
            Some("example.com"),
            &key,
        );
        let cover_decoded = decode_and_verify(&cover_token, &key).expect("cover token decodes");
        assert!(cover_decoded.c, "cover tokens must be marked as cover");

        let tampered = format!("{token}x");
        assert!(
            decode_and_verify(&tampered, &key).is_none(),
            "tampered token must be rejected"
        );
        assert!(
            decode_and_verify(&token, &[7_u8; 32]).is_none(),
            "wrong key must reject token"
        );
    }

    #[test]
    fn signed_token_preserves_descramble_spec_and_custom_headers() {
        let key = [99_u8; 32];
        let mut img = PageImage::simple(
            Url::parse("https://cdn.example.invalid/pages/p01.jpg").expect("valid synthetic url"),
            Vec::new(),
            Url::parse("https://shonenjumpplus.com/episode/900001").expect("valid referer"),
        );
        img.descramble = Some(DescrambleSpec::GigaViewerGrid {
            cols: 4,
            rows: 4,
            divide_num: 4,
            multiple: 8,
        });
        img.headers
            .insert("Origin".to_owned(), "https://shonenjumpplus.com".to_owned());

        let token = encode_page_token(
            &img,
            Some(101),
            Some("shonenjumpplus"),
            Some("https://shonenjumpplus.com/episode/900001"),
            &key,
        );
        let verified = verify_image_token(&token, &key).expect("signed token verifies");
        assert_eq!(
            verified.descramble, img.descramble,
            "DescrambleSpec must survive HMAC signing"
        );
        assert_eq!(
            verified.headers, img.headers,
            "custom per-page headers must survive HMAC signing"
        );
        assert_ne!(
            cache_key_for_token(&verified.url, verified.descramble.as_ref()),
            cache_key_for_token(&verified.url, None),
            "descrambled images must use a distinct cache key from raw unscrambled entries"
        );
    }

    #[tokio::test]
    async fn descramble_if_needed_restores_tile_and_xor_payloads_off_runtime() {
        use std::io::Cursor;

        use image::{DynamicImage, ImageFormat, Rgba, RgbaImage};
        use mangacore::scramble_image_for_spec;

        let mut img = RgbaImage::new(72, 72);
        for y in 0..72_u32 {
            for x in 0..72_u32 {
                let r = u8::try_from((x * 3 + y * 5) % 256).expect("fits u8");
                let g = u8::try_from((x * 7 + y * 2) % 256).expect("fits u8");
                let b = u8::try_from((x + y * 9) % 256).expect("fits u8");
                img.put_pixel(x, y, Rgba([r, g, b, 255]));
            }
        }
        let mut png_buf = Cursor::new(Vec::new());
        DynamicImage::ImageRgba8(img.clone())
            .write_to(&mut png_buf, ImageFormat::Png)
            .expect("synthetic PNG encodes");
        let plain_png = png_buf.into_inner();

        let gv_spec = DescrambleSpec::GigaViewerGrid {
            cols: 4,
            rows: 4,
            divide_num: 4,
            multiple: 8,
        };
        let scrambled = scramble_image_for_spec(&plain_png, &gv_spec).expect("gv scramble works");
        let (restored_bytes, restored_ct) = descramble_if_needed(
            Bytes::from(scrambled),
            "image/png".to_owned(),
            Some(gv_spec),
        )
        .await
        .expect("spawn_blocking GigaViewer descramble succeeds");
        assert_eq!(restored_ct, "image/png", "tile descramble emits PNG");
        let restored_rgba = image::load_from_memory(&restored_bytes)
            .expect("restored PNG decodes")
            .to_rgba8();
        assert_eq!(
            restored_rgba.as_raw(),
            img.as_raw(),
            "off-runtime GigaViewer descramble must restore exact pixels"
        );

        let xor_spec = DescrambleSpec::XorMask {
            key_hex: format!("{:016x}", 0x0123_4567_89ab_cdef_u64),
        };
        let masked = scramble_image_for_spec(&plain_png, &xor_spec).expect("xor mask works");
        let (unmasked_bytes, unmasked_ct) = descramble_if_needed(
            Bytes::from(masked),
            "application/octet-stream".to_owned(),
            Some(xor_spec),
        )
        .await
        .expect("spawn_blocking XOR descramble succeeds");
        assert_eq!(
            unmasked_ct, "image/png",
            "XOR unmasking must recover canonical image MIME"
        );
        assert_eq!(
            unmasked_bytes.as_ref(),
            plain_png.as_slice(),
            "XOR unmasking must recover byte-exact original PNG"
        );
    }

    #[test]
    fn descrambled_cache_keys_isolate_distinct_specs_for_single_flight_coalescing() {
        let url = "https://cdn.example.invalid/episode/page-01.jpg";
        let plain_key = cache_key_for_token(url, None);
        let gv_spec = DescrambleSpec::GigaViewerGrid {
            cols: 4,
            rows: 4,
            divide_num: 4,
            multiple: 8,
        };
        let xor_spec = DescrambleSpec::XorMask {
            key_hex: "0123456789abcdef".to_owned(), // gitleaks:allow synthetic XOR key in unit test
        };
        let gv_key_a = cache_key_for_token(url, Some(&gv_spec));
        let gv_key_b = cache_key_for_token(url, Some(&gv_spec));
        let xor_key = cache_key_for_token(url, Some(&xor_spec));

        assert_eq!(
            gv_key_a, gv_key_b,
            "identical descrambled tokens must map to the exact same single-flight & cache key"
        );
        assert_ne!(
            plain_key, gv_key_a,
            "descrambled image key must differ from raw image key"
        );
        assert_ne!(
            gv_key_a, xor_key,
            "distinct descramble specs must not collide in single-flight or cache"
        );
    }

    #[tokio::test]
    async fn concurrent_fetches_for_same_url_coalesce_to_one_upstream_request() {
        use std::sync::atomic::AtomicUsize;

        let calls = Arc::new(AtomicUsize::new(0));
        let key =
            "img:https://cdn.example.invalid/shared/page-01.jpg|ref:https://example.invalid/reader"
                .to_owned();
        let mut tasks = Vec::new();
        for _ in 0..16 {
            let calls = Arc::clone(&calls);
            let key = key.clone();
            tasks.push(tokio::spawn(async move {
                dedup_image_fetch(key, move || {
                    let calls = Arc::clone(&calls);
                    async move {
                        calls.fetch_add(1, Ordering::Relaxed);
                        tokio::time::sleep(Duration::from_millis(20)).await;
                        ImageFetchOutcome::ok(
                            Bytes::from_static(b"synthetic-image"),
                            "image/jpeg".to_owned(),
                        )
                    }
                })
                .await
            }));
        }
        for task in tasks {
            let outcome = task.await.expect("coalesced fetch task must complete");
            assert_eq!(
                outcome.bytes.as_deref(),
                Some(b"synthetic-image".as_slice())
            );
        }
        assert_eq!(
            calls.load(Ordering::Relaxed),
            1,
            "concurrent mounts must share a single upstream fetch"
        );
    }

    #[test]
    fn negative_cache_and_host_cooldown_honor_retry_after_and_expire() {
        let key = "img:https://cdn.example.invalid/negative/page-02.jpg".to_owned();
        let outcome = Arc::new(ImageFetchOutcome::failed(
            StatusCode::TOO_MANY_REQUESTS,
            "429 rate limited",
            Some(ImageFailureKind::RateLimited),
        ));
        remember_negative_image(key.clone(), &outcome);
        assert!(negative_cached_image(&key).is_some());
        IMAGE_NEGATIVE_CACHE.insert(
            key.clone(),
            (
                outcome,
                Instant::now()
                    .checked_sub(NEGATIVE_TTL)
                    .expect("test TTL is representable"),
            ),
        );
        assert!(
            negative_cached_image(&key).is_none(),
            "expired negative entries must be discarded"
        );

        let generic_key = "img:https://cdn.example.invalid/generic.jpg".to_owned();
        let generic = Arc::new(ImageFetchOutcome::failed(
            StatusCode::BAD_GATEWAY,
            "transient",
            None,
        ));
        remember_negative_image(generic_key.clone(), &generic);
        assert!(
            negative_cached_image(&generic_key).is_none(),
            "genuine transient failures must not be negatively cached"
        );

        assert_eq!(host_cooldown_duration(Some(7)), Duration::from_secs(7));
        let default_cooldown = host_cooldown_duration(None);
        assert!(default_cooldown >= Duration::from_secs(15));
        assert!(default_cooldown <= Duration::from_secs(30));

        let url = Url::parse("https://cdn.example.invalid/data/abc/page.jpg")
            .expect("valid synthetic CDN url");
        record_host_cooldown(&url, Some(7), ImageFailureKind::RateLimited);
        assert!(host_is_cooling_down(&url).is_some());
        HOST_COOLDOWNS.remove("cdn.example.invalid");
    }

    #[test]
    fn challenge_and_html_failures_halt_fallbacks_and_set_cooldown() {
        let html_err = ScrapeError::InvalidImageFormat {
            url: Url::parse("https://cdn.example.invalid/edge/challenge")
                .expect("valid synthetic url"),
            detail: "non-image MIME type 'text/html'".to_owned(),
        };
        let status_415 = ScrapeError::HttpStatus {
            status: 415,
            url: Url::parse("https://cdn.example.invalid/data/page.jpg")
                .expect("valid synthetic url"),
        };
        let rate_err = ScrapeError::RateLimited {
            url: "https://cdn.example.invalid/data/page.jpg".to_owned(),
            retry_after_secs: Some(9),
        };
        let generic_err = ScrapeError::CorruptedData {
            detail: "truncated payload".to_owned(),
        };

        assert_eq!(
            image_failure_kind(&html_err),
            Some(ImageFailureKind::InvalidHtml)
        );
        assert_eq!(
            image_failure_kind(&status_415),
            Some(ImageFailureKind::InvalidHtml)
        );
        assert_eq!(
            image_failure_kind(&rate_err),
            Some(ImageFailureKind::RateLimited)
        );
        assert_eq!(image_failure_kind(&generic_err), None);
        assert!(should_halt_fallbacks(image_failure_kind(&html_err)));
        assert!(should_halt_fallbacks(image_failure_kind(&rate_err)));
        assert!(!should_halt_fallbacks(image_failure_kind(&generic_err)));

        let url = Url::parse("https://cdn.example.invalid/edge/challenge")
            .expect("valid synthetic challenge url");
        record_host_cooldown(&url, None, ImageFailureKind::Challenge);
        assert!(host_is_cooling_down(&url).is_some());
        HOST_COOLDOWNS.remove("cdn.example.invalid");
    }

    #[test]
    fn generic_cdn_proxy_requests_preserve_signed_referer_and_headers() {
        let other =
            Url::parse("https://cdn.example.invalid/page.jpg").expect("valid synthetic url");
        let signed =
            Url::parse("https://reader.example.invalid/chapter/1").expect("valid synthetic url");
        let mut headers = BTreeMap::new();
        headers.insert("Accept".to_owned(), "image/webp,*/*".to_owned());

        let (other_referer, resolved_headers) =
            proxy_request_headers(&other, Some(&signed), &headers, None);
        assert_eq!(
            other_referer.as_ref().map(Url::as_str),
            Some("https://reader.example.invalid/chapter/1"),
            "generic image hosts must keep their signed referer"
        );
        assert_eq!(
            resolved_headers.get("Accept").map(String::as_str),
            Some("image/webp,*/*"),
            "generic image hosts must preserve explicit headers"
        );
    }

    #[test]
    fn normalized_image_key_ignores_tracking_parameters_and_fragments() {
        let a = Url::parse("https://cdn.example.invalid/p.jpg?utm_source=x&v=1#frag")
            .expect("valid synthetic url");
        let b = Url::parse("https://cdn.example.invalid/p.jpg?v=1").expect("valid synthetic url");
        assert_eq!(
            normalized_image_key(&a, None, &BTreeMap::new(), None),
            normalized_image_key(&b, None, &BTreeMap::new(), None)
        );
    }

    #[test]
    fn diagnostic_logs_are_coalesced_per_url_and_error_code() {
        let key = "https://cdn.example.invalid/dup.jpg|http_error".to_owned();
        assert!(should_record_diagnostic(key.clone()));
        assert!(
            !should_record_diagnostic(key.clone()),
            "duplicate (url, error_code) must be suppressed"
        );
        DIAGNOSTIC_LAST_SEEN.insert(
            key.clone(),
            Instant::now()
                .checked_sub(DIAGNOSTIC_COOLDOWN)
                .expect("test cooldown is representable"),
        );
        assert!(
            should_record_diagnostic(key),
            "a fresh entry must be recorded after the cooldown window"
        );
    }
}
