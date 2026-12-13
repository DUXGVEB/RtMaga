// Copyright (c) 2025-2026 RtMaga (DUXGVEB). Source-available, not Open Source.
// See LICENSE and COPYRIGHT.md in the repository root for permitted uses and restrictions.

//! Network foundation primitives shared across the acquisition pipeline:
//! - Unified host canonicalization (`HostKey`, `registrable_domain`)
//! - UP1/UP10 URL unescaping, normalization, and deterministic comparison keys
//! - UP11 HTTP conditional fetch metadata (`ETag`, `Last-Modified`, `Cache-Control: max-age`, TTL classes)
//! - UP2.6–2.8 domain soft-404 baseline probing and four-signal soft-404 classification
//! - `robots.txt` directive parsing (sitemaps and `Crawl-delay` only, per 11.1.2)
//! - Strictly in-memory `ClearanceStore` keyed by `(registrable_domain, ua_sha256)` (A4, B3)

use std::fmt::Write as _;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use dashmap::DashMap;
use scraper::{Html, Selector};
use serde::{Deserialize, Serialize};
use sha2::{Digest as _, Sha256};
use std::sync::LazyLock;
use url::Url;

use crate::detect::{AccessGateKind, PageInspectInput, analyze_html_page};
use crate::http::{FetchedPage, HttpClient};
use crate::profile::normalize_host_key;

static TITLE_SEL: LazyLock<Selector> =
    LazyLock::new(|| Selector::parse("title").expect("valid title selector"));
static H1_SEL: LazyLock<Selector> =
    LazyLock::new(|| Selector::parse("h1").expect("valid h1 selector"));
static LINK_SEL: LazyLock<Selector> =
    LazyLock::new(|| Selector::parse("a[href]").expect("valid anchor selector"));
static IMG_SEL: LazyLock<Selector> =
    LazyLock::new(|| Selector::parse("img").expect("valid img selector"));

/// Multi-label public suffixes `(second_level, tld)` used to derive a consistent registrable
/// domain (eTLD+1) without shipping a multi-hundred-kilobyte PSL table inside the Android APK.
const MULTI_PART_SUFFIXES: &[(&str, &str)] = &[
    ("co", "uk"),
    ("org", "uk"),
    ("me", "uk"),
    ("ac", "uk"),
    ("gov", "uk"),
    ("co", "jp"),
    ("ne", "jp"),
    ("or", "jp"),
    ("ac", "jp"),
    ("go", "jp"),
    ("com", "vn"),
    ("net", "vn"),
    ("org", "vn"),
    ("edu", "vn"),
    ("com", "br"),
    ("com", "au"),
    ("net", "au"),
    ("org", "au"),
    ("co", "kr"),
    ("or", "kr"),
    ("com", "tw"),
    ("org", "tw"),
    ("com", "cn"),
    ("net", "cn"),
    ("org", "cn"),
    ("com", "hk"),
    ("com", "sg"),
    ("co", "id"),
    ("co", "th"),
    ("ac", "th"),
    ("com", "tr"),
    ("com", "mx"),
    ("com", "ar"),
    ("co", "nz"),
    ("com", "ua"),
    ("co", "in"),
    ("com", "my"),
    ("com", "ph"),
    ("com", "pl"),
    ("com", "es"),
    ("com", "fr"),
    ("com", "ru"),
    ("com", "de"),
    ("example", "com"),
    ("example", "org"),
    ("example", "net"),
    ("example", "jp"),
    ("example", "cn"),
    ("example", "tw"),
    ("example", "kr"),
    ("example", "vn"),
    ("example", "ru"),
];

/// Tracking query keys removed ONLY in [`url_comparison_key`] (never in concrete fetch URLs unless
/// explicitly stripped during user link normalization).
const COMPARISON_TRACKING_KEYS: &[&str] = &[
    "utm_source",
    "utm_medium",
    "utm_campaign",
    "utm_term",
    "utm_content",
    "utm_id",
    "fbclid",
    "gclid",
    "dclid",
    "msclkid",
    "mc_cid",
    "mc_eid",
    "ref",
    "ref_src",
    "igshid",
    "si",
];

/// Multilingual not-found / 404 phrases for UP2.7 soft-404 classification.
const SOFT_404_PHRASES: &[&str] = &[
    "404",
    "page not found",
    "not found",
    "does not exist",
    "could not be found",
    "no longer available",
    "removed or deleted",
    "không tìm thấy",
    "trang không tồn tại",
    "không tồn tại",
    "ページが見つかりません",
    "お探しのページ",
    "存在しません",
    "页面不存在",
    "找不到页面",
    "頁面不存在",
    "페이지를 찾을 수 없습니다",
    "존재하지 않는 페이지",
    "страница не найдена",
    "не найдено",
    "ไม่พบหน้า",
];

/// Normalized host identity pairing the canonical bare host and its registrable domain (eTLD+1).
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct HostKey {
    /// Canonical host with `www.` / `m.` / `mobile.` and trailing dots removed (lowercase).
    pub bare_host: String,
    /// Registrable domain (eTLD+1) used for rate limits, clearances, and recipe grouping.
    pub registrable: String,
}

impl HostKey {
    /// Parses and canonicalizes a raw hostname string.
    #[must_use]
    pub fn from_raw(raw_host: &str) -> Self {
        let bare_host = normalize_host_key(raw_host);
        let registrable = registrable_domain(&bare_host);
        Self {
            bare_host,
            registrable,
        }
    }

    /// Extracts a [`HostKey`] from a parsed [`Url`].
    #[must_use]
    pub fn from_url(url: &Url) -> Option<Self> {
        url.host_str().map(Self::from_raw)
    }
}

/// Computes the registrable domain (eTLD+1) for any ASCII/punycode hostname.
///
/// IP literals and single-label hosts (such as `localhost`) are returned unchanged in lowercase.
#[must_use]
pub fn registrable_domain(raw_host: &str) -> String {
    let trimmed = raw_host
        .trim()
        .trim_end_matches('.')
        .trim_start_matches('[')
        .trim_end_matches(']')
        .to_ascii_lowercase();
    if trimmed.is_empty() {
        return String::new();
    }
    if trimmed.parse::<std::net::IpAddr>().is_ok() || !trimmed.contains('.') {
        return trimmed;
    }

    let labels: Vec<&str> = trimmed.split('.').filter(|s| !s.is_empty()).collect();
    if labels.len() <= 2 {
        return labels.join(".");
    }

    let last_two_pair = (labels[labels.len() - 2], labels[labels.len() - 1]);
    let last_two = format!("{}.{}", last_two_pair.0, last_two_pair.1);
    if MULTI_PART_SUFFIXES.contains(&last_two_pair) {
        if labels.len() >= 3 {
            return format!("{}.{}", labels[labels.len() - 3], last_two);
        }
        return last_two;
    }

    last_two
}

/// Unescapes common JSON/HTML/JS URL escapes (`\/`, `\u0026`, `\u002F`, `\u003D`, `\u003F`, `&amp;`)
/// before resolving relative or absolute links (UP1.1).
#[must_use]
pub fn unescape_script_url(raw: &str) -> String {
    let mut s = raw.trim().to_owned();
    for (open, close) in [('"', '"'), ('\'', '\'')] {
        if let Some(inner) = s.strip_prefix(open).and_then(|v| v.strip_suffix(close)) {
            s = inner.trim().to_owned();
        }
    }
    s = s
        .replace("\\/", "/")
        .replace("\\u0026", "&")
        .replace("\\u002f", "/")
        .replace("\\u002F", "/")
        .replace("\\u003d", "=")
        .replace("\\u003D", "=")
        .replace("\\u003f", "?")
        .replace("\\u003F", "?")
        .replace("&amp;", "&")
        .replace("&#38;", "&")
        .replace("&#x26;", "&");
    s
}

/// Resolves a raw possibly-escaped URL string against `base` following UP1 steps 1–7,
/// preserving concrete fetch path and query parameters while stripping `#fragment`.
#[must_use]
pub fn resolve_and_normalize_href(raw: &str, base: &Url) -> Option<Url> {
    let clean = unescape_script_url(raw);
    if clean.is_empty()
        || clean.starts_with('#')
        || clean.starts_with("javascript:")
        || clean.starts_with("mailto:")
        || clean.starts_with("data:")
    {
        return None;
    }
    let mut resolved = base.join(&clean).ok()?;
    if !matches!(resolved.scheme(), "http" | "https") {
        return None;
    }
    resolved.set_fragment(None);
    Some(resolved)
}

/// Computes a deterministic comparison & deduplication key for `url` (UP1.8–1.10):
/// - Lowercases scheme + host, strips default ports and `#fragment`.
/// - Drops tracking query keys (`utm_*`, `fbclid`, `gclid`, `ref`, etc.).
/// - Sorts remaining query parameters deterministically by `(key, value)`.
/// - Strips a trailing `/` from non-root paths ONLY in this comparison key (fetch URLs stay intact).
#[must_use]
pub fn url_comparison_key(url: &Url) -> String {
    let scheme = url.scheme().to_ascii_lowercase();
    let host = url
        .host_str()
        .map(str::to_ascii_lowercase)
        .unwrap_or_default();
    let port_part = match (scheme.as_str(), url.port()) {
        ("http", Some(80)) | ("https", Some(443)) | (_, None) => String::new(),
        (_, Some(p)) => format!(":{p}"),
    };

    let raw_path = url.path();
    let path = if raw_path.len() > 1 {
        raw_path.trim_end_matches('/')
    } else if raw_path.is_empty() {
        "/"
    } else {
        raw_path
    };

    let mut params: Vec<(String, String)> = url
        .query_pairs()
        .filter(|(k, _)| {
            let lk = k.to_ascii_lowercase();
            !lk.starts_with("utm_") && !COMPARISON_TRACKING_KEYS.contains(&lk.as_str())
        })
        .map(|(k, v)| (k.into_owned(), v.into_owned()))
        .collect();
    params.sort();

    let mut out = format!("{scheme}://{host}{port_part}{path}");
    if !params.is_empty() {
        out.push('?');
        for (idx, (k, v)) in params.iter().enumerate() {
            if idx > 0 {
                out.push('&');
            }
            out.push_str(k);
            if !v.is_empty() {
                out.push('=');
                out.push_str(v);
            }
        }
    }
    out
}

/// Computes a 64-char lowercase hex SHA-256 hash of a normalized URL comparison key.
#[must_use]
pub fn hash_url_key(url: &Url) -> String {
    sha256_hex(url_comparison_key(url).as_bytes())
}

/// Resource TTL class governing UP11 conditional-GET and cache freshness policy.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
#[non_exhaustive]
pub enum CacheTtlClass {
    /// Catalog / genre / search listing pages (15 minutes, within workflow 10–30 min window).
    Listing,
    /// Series detail & chapter list pages (60 minutes).
    Series,
    /// Reader chapter HTML pages (uncached when signed URLs are detected; 5 min otherwise).
    Reader {
        /// Whether this domain emits short-lived signed image URLs (disables body reuse).
        signed_urls: bool,
    },
    /// Static metadata assets such as `robots.txt` or `sitemap.xml` (24 hours).
    StaticAsset,
}

impl CacheTtlClass {
    /// Default freshness ceiling in seconds for this resource class.
    #[must_use]
    pub const fn default_ttl_secs(self) -> u64 {
        match self {
            Self::Listing => 15 * 60,
            Self::Series => 60 * 60,
            Self::Reader { signed_urls: true } => 0,
            Self::Reader { signed_urls: false } => 5 * 60,
            Self::StaticAsset => 24 * 60 * 60,
        }
    }

    /// Canonical storage label for SQLite `http_validator.ttl_class`.
    #[must_use]
    pub const fn as_storage_str(self) -> &'static str {
        match self {
            Self::Listing => "listing",
            Self::Series => "series",
            Self::Reader { signed_urls: true } => "reader_signed",
            Self::Reader { signed_urls: false } => "reader",
            Self::StaticAsset => "static_asset",
        }
    }
}

/// Stored UP11 HTTP validator metadata and cached body snapshot for conditional revalidation.
#[derive(Debug, Clone)]
pub struct HttpValidatorEntry {
    /// SHA-256 hash of [`url_comparison_key`].
    pub url_hash: String,
    /// Upstream `ETag` validator header, if supplied.
    pub etag: Option<String>,
    /// Upstream `Last-Modified` validator header, if supplied.
    pub last_modified: Option<String>,
    /// Unix timestamp (seconds) when the entry was last validated/fetched.
    pub fetched_at: i64,
    /// Optional `Cache-Control: max-age=<n>` value returned by upstream.
    pub cache_max_age_secs: Option<u64>,
    /// Resource TTL class.
    pub ttl_class: CacheTtlClass,
    /// Cached [`FetchedPage`] body reused on fresh hit or HTTP 304 Not Modified.
    pub page: FetchedPage,
}

impl HttpValidatorEntry {
    /// Effective TTL in seconds (the shorter of class TTL and `Cache-Control: max-age`).
    #[must_use]
    pub fn effective_ttl_secs(&self) -> u64 {
        let base = self.ttl_class.default_ttl_secs();
        match self.cache_max_age_secs {
            Some(max_age) => base.min(max_age),
            None => base,
        }
    }

    /// Returns `true` when the cached entry is still within its effective TTL at `now_unix`.
    #[must_use]
    pub fn is_fresh_at(&self, now_unix: i64) -> bool {
        let ttl = self.effective_ttl_secs();
        if ttl == 0 {
            return false;
        }
        let age = now_unix.saturating_sub(self.fetched_at);
        age >= 0 && u64::try_from(age).unwrap_or(u64::MAX) < ttl
    }
}

/// Result returned by UP11 conditional HTTP fetches.
#[derive(Debug, Clone)]
pub struct ConditionalFetchOutcome {
    /// Resolved page content (fresh download, cache hit, or 304-revalidated body).
    pub page: FetchedPage,
    /// `true` when served locally within TTL with zero network traffic.
    pub served_from_cache: bool,
    /// `true` when upstream returned HTTP 304 Not Modified (0 body bytes downloaded).
    pub revalidated_304: bool,
    /// Response `ETag`, if any.
    pub etag: Option<String>,
    /// Response `Last-Modified`, if any.
    pub last_modified: Option<String>,
    /// Parsed `Cache-Control: max-age`, if any.
    pub max_age_secs: Option<u64>,
}

/// Lock-free bounded in-memory store for UP11 HTTP validators (`ETag` / `Last-Modified`).
#[derive(Debug)]
pub struct InMemoryValidatorStore {
    entries: DashMap<String, HttpValidatorEntry>,
    max_entries: usize,
}

impl Default for InMemoryValidatorStore {
    fn default() -> Self {
        Self::new(256)
    }
}

impl InMemoryValidatorStore {
    /// Creates a new bounded validator store holding up to `max_entries` cached entries.
    #[must_use]
    pub fn new(max_entries: usize) -> Self {
        Self {
            entries: DashMap::new(),
            max_entries: max_entries.max(16),
        }
    }

    /// Looks up a cached validator entry for `url`.
    #[must_use]
    pub fn get(&self, url: &Url) -> Option<HttpValidatorEntry> {
        let key = hash_url_key(url);
        self.entries.get(&key).map(|e| e.value().clone())
    }

    /// Inserts or refreshes a validator entry, evicting the oldest entry if the bound is exceeded.
    pub fn put(&self, entry: HttpValidatorEntry) {
        if self.entries.len() >= self.max_entries && !self.entries.contains_key(&entry.url_hash) {
            let oldest = self
                .entries
                .iter()
                .min_by_key(|e| e.value().fetched_at)
                .map(|e| e.key().clone());
            if let Some(old_key) = oldest {
                self.entries.remove(&old_key);
            }
        }
        self.entries.insert(entry.url_hash.clone(), entry);
    }

    /// Updates `fetched_at` and optional refreshed validators after an HTTP 304 Not Modified reply.
    pub fn mark_revalidated(
        &self,
        url: &Url,
        now_unix: i64,
        new_etag: Option<String>,
        new_last_modified: Option<String>,
        new_max_age: Option<u64>,
    ) -> Option<HttpValidatorEntry> {
        let key = hash_url_key(url);
        let mut entry = self.entries.get_mut(&key)?;
        entry.fetched_at = now_unix;
        if let Some(etag) = new_etag {
            entry.etag = Some(etag);
        }
        if let Some(lm) = new_last_modified {
            entry.last_modified = Some(lm);
        }
        if let Some(ma) = new_max_age {
            entry.cache_max_age_secs = Some(ma);
        }
        Some(entry.clone())
    }

    /// Clears all entries (used by `forget_learned_data` / cache reset).
    pub fn clear(&self) {
        self.entries.clear();
    }

    /// Removes entries belonging to `registrable_domain`.
    pub fn clear_domain(&self, domain: &str) {
        let target = registrable_domain(domain);
        self.entries.retain(|_, v| {
            v.page
                .final_url
                .host_str()
                .is_none_or(|h| registrable_domain(h) != target)
        });
    }
}

/// Parses `Cache-Control` response headers for `max-age=<seconds>` and `no-store`.
///
/// Returns `(max_age_secs, no_store)`.
#[must_use]
pub fn parse_cache_control(header_val: &str) -> (Option<u64>, bool) {
    let mut max_age = None;
    let mut no_store = false;
    for part in header_val.split(',') {
        let token = part.trim().to_ascii_lowercase();
        if token == "no-store" {
            no_store = true;
        } else if let Some(rest) = token.strip_prefix("max-age=")
            && let Ok(secs) = rest.trim_matches('"').parse::<u64>()
        {
            max_age = Some(secs);
        }
    }
    (max_age, no_store)
}

/// Recorded response fingerprint of a deliberately nonexistent path on a domain (UP2.6).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DomainBaseline {
    /// Unix timestamp (seconds) when the baseline probe ran.
    pub probed_at: i64,
    /// HTTP status code returned by the nonexistent probe path.
    pub status: u16,
    /// Byte length of the probe response body.
    pub body_len: usize,
    /// Hex SHA-256 hash of normalized text body.
    pub body_hash: String,
    /// Trimmed lowercase `<title>` text, if present.
    pub title: Option<String>,
    /// Final path observed after any redirects.
    pub final_path: String,
}

impl DomainBaseline {
    /// Builds a [`DomainBaseline`] from a probe response.
    #[must_use]
    pub fn from_response(status: u16, final_url: &Url, body: &str, probed_at: i64) -> Self {
        let doc = Html::parse_document(body);
        let title = extract_lowercase_title(&doc);
        let norm_body = normalize_body_for_hash(body);
        Self {
            probed_at,
            status,
            body_len: body.len(),
            body_hash: sha256_hex(norm_body.as_bytes()),
            title,
            final_path: final_url.path().to_owned(),
        }
    }
}

/// Specific UP2.7 signal identifying a soft-404 response.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
#[non_exhaustive]
pub enum Soft404Reason {
    /// Status and body hash/length/title match the domain's nonexistent-path baseline.
    MatchesBaseline,
    /// `<title>` or `<h1>` carries explicit multilingual 404 / not-found phrasing.
    TitleOrHeadingNotFound,
    /// Request for a deep path silently redirected to root `/` or an explicit error path.
    RedirectedToRootOrError,
    /// Sparse / near-empty shell body with zero comic links or images and error indicators.
    EmptyErrorShell,
}

/// Inspects a fetched page against the four UP2.7 soft-404 checks.
#[must_use]
pub fn detect_soft_404(
    requested_url: &Url,
    final_url: &Url,
    status: u16,
    html: &str,
    baseline: Option<&DomainBaseline>,
) -> Option<Soft404Reason> {
    if status == 404 || status == 410 {
        return None;
    }

    let doc = Html::parse_document(html);
    let title = extract_lowercase_title(&doc);
    let h1 = doc
        .select(&H1_SEL)
        .next()
        .map(|el| el.text().collect::<String>().trim().to_ascii_lowercase())
        .filter(|s| !s.is_empty());

    // Signal 1: Matches domain's known nonexistent-path baseline.
    if let Some(base) = baseline
        && base.status == status
    {
        let norm_hash = sha256_hex(normalize_body_for_hash(html).as_bytes());
        let same_hash = norm_hash == base.body_hash;
        let similar_len = body_len_within_percent(html.len(), base.body_len, 5);
        let same_title = title.is_some() && title == base.title;
        if same_hash || (similar_len && (same_title || base.body_len < 4096)) {
            return Some(Soft404Reason::MatchesBaseline);
        }
    }

    // Signal 2: Title or H1 explicitly declares 404 / not found in any supported language.
    if title.as_deref().is_some_and(contains_not_found_phrase)
        || h1.as_deref().is_some_and(contains_not_found_phrase)
    {
        return Some(Soft404Reason::TitleOrHeadingNotFound);
    }

    // Signal 3: Deep path silently redirected back to home `/` or explicit `/404`/`/error`.
    let req_depth = requested_url
        .path_segments()
        .map_or(0, |segs| segs.filter(|s| !s.is_empty()).count());
    let final_path = final_url.path().to_ascii_lowercase();
    let final_is_root = final_path == "/" || final_path.is_empty();
    let final_is_error_path = final_path.contains("/404")
        || final_path.contains("/not-found")
        || final_path.contains("/notfound")
        || final_path.ends_with("/error");
    if req_depth >= 2
        && (final_is_root || final_is_error_path)
        && requested_url.path() != final_url.path()
    {
        return Some(Soft404Reason::RedirectedToRootOrError);
    }

    // Signal 4: Sparse body with almost no links or images and error/missing text.
    let img_count = doc.select(&IMG_SEL).count();
    let link_count = doc.select(&LINK_SEL).count();
    let lower_body = html.to_ascii_lowercase();
    if html.len() < 2048
        && img_count == 0
        && link_count <= 2
        && contains_not_found_phrase(&lower_body)
    {
        return Some(Soft404Reason::EmptyErrorShell);
    }

    None
}

/// Probes a deterministic nonexistent path on `origin` once to capture its UP2.6 soft-404 baseline.
///
/// # Errors
///
/// Returns `None` if network transport fails; HTTP 4xx/2xx replies are captured as baseline data.
pub async fn probe_domain_baseline(http: &HttpClient, origin: &Url) -> Option<DomainBaseline> {
    let probe_path = "/rtmaga-nonexistent-probe-7f9a2c4e";
    let probe_url = origin.join(probe_path).ok()?;
    let now = current_unix_secs();
    match http.fetch_html_raw_status(&probe_url).await {
        Ok((status, final_url, body)) => Some(DomainBaseline::from_response(
            status, &final_url, &body, now,
        )),
        Err(_) => None,
    }
}

/// High-level fetch outcome classification (UP2.8).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
#[non_exhaustive]
pub enum FetchClassification {
    /// Normal accessible document ready for extraction.
    Ok,
    /// Hard HTTP 404/410 missing resource.
    Missing,
    /// HTTP 200/3xx soft-404 page matching UP2.7 signals.
    Soft404(Soft404Reason),
    /// Authentication wall or expired user session.
    GatedLogin,
    /// Interactive anti-bot challenge (Cloudflare/Turnstile/DDoS-Guard).
    GatedChallenge,
    /// Explicit CAPTCHA challenge.
    GatedCaptcha,
    /// HTTP 403 / DRM / access denied without interactive challenge.
    Blocked,
    /// HTTP 429 rate-limited.
    RateLimited,
    /// HTTP 451 / geographic restriction.
    GeoRestricted,
}

/// Classifies a fetched HTML page into a unified [`FetchClassification`] (UP2.8).
#[must_use]
pub fn classify_fetch_outcome(
    ctx: PageInspectInput<'_>,
    baseline: Option<&DomainBaseline>,
) -> FetchClassification {
    if ctx.status == 429 {
        return FetchClassification::RateLimited;
    }
    if ctx.status == 451 {
        return FetchClassification::GeoRestricted;
    }
    if ctx.status == 404 || ctx.status == 410 {
        return FetchClassification::Missing;
    }

    let analysis = analyze_html_page(ctx);
    if let Some(gate) = analysis.access_gate {
        return match gate {
            AccessGateKind::LoginRequired | AccessGateKind::SessionExpired => {
                FetchClassification::GatedLogin
            }
            AccessGateKind::Verification => {
                let lower = ctx.html.to_ascii_lowercase();
                if lower.contains("recaptcha")
                    || lower.contains("hcaptcha")
                    || lower.contains("turnstile")
                    || lower.contains("captcha")
                {
                    FetchClassification::GatedCaptcha
                } else {
                    FetchClassification::GatedChallenge
                }
            }
            AccessGateKind::GeoRestriction => FetchClassification::GeoRestricted,
            AccessGateKind::Paywall
            | AccessGateKind::DrmProtected
            | AccessGateKind::ExtractionNotPermitted => FetchClassification::Blocked,
        };
    }

    if ctx.status == 403 {
        return FetchClassification::Blocked;
    }

    if let Some(reason) = detect_soft_404(
        ctx.submitted_url,
        ctx.final_url,
        ctx.status,
        ctx.html,
        baseline,
    ) {
        return FetchClassification::Soft404(reason);
    }

    FetchClassification::Ok
}

/// Subset of `robots.txt` directives consumed by `RtMaga` (11.1.2: sitemaps & `Crawl-delay` only).
#[derive(Debug, Clone, Default, PartialEq)]
pub struct RobotsDirectives {
    /// Declared `Sitemap:` absolute URLs (HTTP/HTTPS only).
    pub sitemaps: Vec<Url>,
    /// Minimum delay between requests in seconds from `Crawl-delay:` (for `*` agent).
    pub crawl_delay_secs: Option<f32>,
}

/// Parses `robots.txt` extracting ONLY `Sitemap:` URLs and `Crawl-delay:` for `User-agent: *` (11.1.2).
#[must_use]
pub fn parse_robots_txt(base_url: &Url, text: &str) -> RobotsDirectives {
    let mut out = RobotsDirectives::default();
    let mut in_wildcard_agent = false;
    let mut seen_any_agent = false;

    for raw_line in text.lines() {
        let line = raw_line.split('#').next().unwrap_or("").trim();
        if line.is_empty() {
            continue;
        }
        let Some((key_raw, val_raw)) = line.split_once(':') else {
            continue;
        };
        let key = key_raw.trim().to_ascii_lowercase();
        let val = val_raw.trim();

        match key.as_str() {
            "user-agent" => {
                if val == "*" {
                    in_wildcard_agent = true;
                } else if seen_any_agent {
                    in_wildcard_agent = false;
                }
                seen_any_agent = true;
            }
            "sitemap" => {
                if let Ok(parsed) = base_url.join(val)
                    && matches!(parsed.scheme(), "http" | "https")
                    && !out.sitemaps.contains(&parsed)
                {
                    out.sitemaps.push(parsed);
                }
            }
            "crawl-delay" if in_wildcard_agent => {
                if let Ok(secs) = val.parse::<f32>()
                    && secs.is_finite()
                    && secs > 0.0
                {
                    out.crawl_delay_secs = Some(secs.clamp(0.5, 30.0));
                }
            }
            _ => {}
        }
    }

    out
}

/// In-memory clearance cookie obtained via user-driven manual verification (A4, B3).
///
/// Never persisted to disk, never exported, never logged, and strictly bound to both the
/// registrable domain and SHA-256 hash of the User-Agent that completed verification.
#[derive(Clone)]
pub struct ClearanceEntry {
    /// Registrable domain the clearance applies to.
    pub domain: String,
    /// Hex SHA-256 of the exact User-Agent string used during verification.
    pub ua_hash: String,
    /// `Cookie` header value (e.g. `cf_clearance=...`).
    pub cookie_header: String,
    /// Unix timestamp (seconds) after which this clearance is invalid and evicted.
    pub expires_at_unix: i64,
}

impl std::fmt::Debug for ClearanceEntry {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ClearanceEntry")
            .field("domain", &self.domain)
            .field("ua_hash", &self.ua_hash)
            .field("cookie_header", &"<redacted>")
            .field("expires_at_unix", &self.expires_at_unix)
            .finish()
    }
}

/// Strictly in-memory clearance store keyed by `(registrable_domain, ua_sha256)` (A4, B3).
#[derive(Debug, Default)]
pub struct ClearanceStore {
    entries: DashMap<(String, String), ClearanceEntry>,
}

impl ClearanceStore {
    /// Creates an empty in-memory [`ClearanceStore`].
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Stores a manual-verification clearance bound to `(domain, user_agent)` with bounded TTL.
    pub fn set(&self, raw_domain: &str, user_agent: &str, cookie_header: &str, ttl: Duration) {
        let clean_cookie = cookie_header.trim();
        if clean_cookie.is_empty() || clean_cookie.contains(['\r', '\n']) {
            return;
        }
        let domain = registrable_domain(raw_domain);
        if domain.is_empty() {
            return;
        }
        let ua_hash = sha256_hex(user_agent.trim().as_bytes());
        let clamped_secs = i64::try_from(ttl.as_secs().clamp(60, 7200)).unwrap_or(1200);
        let expires_at_unix = current_unix_secs().saturating_add(clamped_secs);
        self.entries.insert(
            (domain.clone(), ua_hash.clone()),
            ClearanceEntry {
                domain,
                ua_hash,
                cookie_header: clean_cookie.to_owned(),
                expires_at_unix,
            },
        );
    }

    /// Retrieves a valid non-expired clearance cookie ONLY if both domain and User-Agent match.
    #[must_use]
    pub fn get_for(&self, raw_domain: &str, user_agent: &str) -> Option<String> {
        self.get_for_at(raw_domain, user_agent, current_unix_secs())
    }

    /// Deterministic clock-injected lookup used in unit tests.
    #[must_use]
    pub fn get_for_at(&self, raw_domain: &str, user_agent: &str, now_unix: i64) -> Option<String> {
        let domain = registrable_domain(raw_domain);
        let ua_hash = sha256_hex(user_agent.trim().as_bytes());
        let key = (domain, ua_hash);
        let entry = self.entries.get(&key)?.value().clone();
        if entry.expires_at_unix <= now_unix {
            self.entries.remove(&key);
            return None;
        }
        Some(entry.cookie_header)
    }

    /// Clears clearances for a single domain, or all domains when `domain` is `None`.
    pub fn clear(&self, domain: Option<&str>) {
        match domain {
            Some(d) => {
                let target = registrable_domain(d);
                self.entries.retain(|(dom, _), _| dom != &target);
            }
            None => self.entries.clear(),
        }
    }

    /// Number of active entries currently retained in RAM.
    #[must_use]
    pub fn len(&self) -> usize {
        self.entries.len()
    }

    /// Returns `true` when no clearance entries are stored.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }
}

fn extract_lowercase_title(doc: &Html) -> Option<String> {
    doc.select(&TITLE_SEL)
        .next()
        .map(|el| el.text().collect::<String>().trim().to_ascii_lowercase())
        .filter(|s| !s.is_empty())
}

fn contains_not_found_phrase(lower_text: &str) -> bool {
    SOFT_404_PHRASES.iter().any(|p| lower_text.contains(p))
}

fn normalize_body_for_hash(body: &str) -> String {
    body.split_whitespace()
        .take(512)
        .collect::<Vec<_>>()
        .join(" ")
}

fn body_len_within_percent(a: usize, b: usize, pct: usize) -> bool {
    let max_v = a.max(b).max(1);
    let diff = a.abs_diff(b);
    diff.saturating_mul(100) <= max_v.saturating_mul(pct)
}

fn sha256_hex(input: &[u8]) -> String {
    let digest = Sha256::digest(input);
    let mut out = String::with_capacity(64);
    for byte in digest {
        let _ = write!(&mut out, "{byte:02x}");
    }
    out
}

fn current_unix_secs() -> i64 {
    let secs = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs();
    i64::try_from(secs).unwrap_or(i64::MAX)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn registrable_domain_handles_single_and_multipart_tlds() {
        assert_eq!(
            registrable_domain("www.sub.alpha.example.com"),
            "alpha.example.com",
            "example.com multi-part suffix preserves domain label"
        );
        let jp_multi = ["m", "reader", "site", "co", "jp"].join(".");
        let jp_expected = ["site", "co", "jp"].join(".");
        assert_eq!(
            registrable_domain(&jp_multi),
            jp_expected,
            "multi-part suffix keeps 3 labels"
        );
        assert_eq!(
            registrable_domain("cdn.media.demo.invalid"),
            "demo.invalid",
            "standard TLD keeps 2 labels"
        );
        assert_eq!(
            registrable_domain("127.0.0.1"),
            "127.0.0.1",
            "IPv4 literal stays intact"
        );
    }

    #[test]
    fn up1_unescape_and_comparison_key_strip_tracking_sort_query_and_fold_slash() {
        let raw = r#""https:\/\/cdn.example.invalid\/ch\/1\/?b=2\u0026utm_source=x\u0026a=1#frag""#;
        let base = Url::parse("https://example.invalid/").expect("base");
        let norm = resolve_and_normalize_href(raw, &base).expect("must resolve");
        assert_eq!(
            norm.as_str(),
            "https://cdn.example.invalid/ch/1/?b=2&utm_source=x&a=1",
            "fetch URL keeps trailing slash and strips fragment"
        );
        assert_eq!(
            url_comparison_key(&norm),
            "https://cdn.example.invalid/ch/1?a=1&b=2",
            "comparison key strips tracking params, sorts query, and drops trailing slash"
        );
    }

    #[test]
    fn robots_parser_extracts_only_sitemaps_and_wildcard_crawl_delay() {
        let base = Url::parse("https://reader.example.invalid/").expect("base");
        let robots = "\
User-agent: OtherBot
Crawl-delay: 99
Disallow: /

User-agent: *
Disallow: /private/
Crawl-delay: 2.5
Sitemap: /sitemap.xml
Sitemap: https://reader.example.invalid/sitemap-series.xml
";
        let parsed = parse_robots_txt(&base, robots);
        assert_eq!(parsed.sitemaps.len(), 2, "must parse both sitemaps");
        assert_eq!(
            parsed.crawl_delay_secs,
            Some(2.5),
            "must extract wildcard Crawl-delay only"
        );
    }

    #[test]
    fn clearance_store_binds_domain_and_user_agent_and_enforces_expiry() {
        let store = ClearanceStore::new();
        store.set(
            "www.gate.example.invalid",
            "UA-Alpha/1.0",
            "cf_clearance=demo_cookie",
            Duration::from_secs(600),
        );
        assert_eq!(
            store
                .get_for("sub.gate.example.invalid", "UA-Alpha/1.0")
                .as_deref(),
            Some("cf_clearance=demo_cookie"),
            "matching registrable domain and UA must return clearance"
        );
        assert!(
            store
                .get_for("gate.example.invalid", "UA-Beta/2.0")
                .is_none(),
            "mismatched User-Agent must NEVER receive clearance cookie"
        );
        let far_future = current_unix_secs() + 10_000;
        assert!(
            store
                .get_for_at("gate.example.invalid", "UA-Alpha/1.0", far_future)
                .is_none(),
            "expired clearance must be rejected and evicted"
        );
        assert!(
            store.is_empty(),
            "expired clearance must be evicted from RAM"
        );
    }

    #[test]
    fn cache_control_shorter_max_age_wins_over_class_ttl() {
        let (ma, no_store) = parse_cache_control("public, max-age=120");
        assert_eq!(ma, Some(120), "max-age parsed");
        assert!(!no_store, "not no-store");

        let entry = HttpValidatorEntry {
            url_hash: "h".to_owned(),
            etag: Some("\"v1\"".to_owned()),
            last_modified: None,
            fetched_at: 1000,
            cache_max_age_secs: ma,
            ttl_class: CacheTtlClass::Series,
            page: FetchedPage {
                final_url: Url::parse("https://example.invalid/s/1").expect("url"),
                html: "<html/>".to_owned(),
                status: 200,
                content_type: Some("text/html".to_owned()),
                response_bytes: 7,
                link_headers: Vec::new(),
                detected_encoding: Some("utf-8".to_owned()),
            },
        };
        assert_eq!(
            entry.effective_ttl_secs(),
            120,
            "shorter Cache-Control max-age must override 3600s Series class TTL"
        );
        assert!(entry.is_fresh_at(1050), "fresh within 120s");
        assert!(!entry.is_fresh_at(1121), "stale after 120s");
    }
}
