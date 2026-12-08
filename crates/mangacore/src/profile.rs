//! Domain-agnostic self-learning and self-healing [`SiteProfile`] definitions,
//! deterministic DOM skeleton fingerprinting for mirror inheritance, and the
//! storage-agnostic [`ProfileStore`] trait.

use std::collections::BTreeMap;
use std::fmt::Write as _;
use std::sync::atomic::{AtomicU64, Ordering};

use async_trait::async_trait;
use dashmap::DashMap;
use scraper::{ElementRef, Html, Selector};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::sync::LazyLock;
use url::Url;

use crate::error::ScrapeError;
use crate::recognize::now_unix_secs;
use crate::url_template::LearnedImageUrlTemplate;

static BODY_SEL: LazyLock<Selector> =
    LazyLock::new(|| Selector::parse("body").expect("static body selector is valid"));

/// Monotonic counter used to compute deterministic low-overhead jitter without extra dependencies.
static JITTER_COUNTER: AtomicU64 = AtomicU64::new(1);

/// Maximum number of re-learn attempts allowed per staleness cycle before enforcing cooldown.
pub const MAX_RELEARN_ATTEMPTS_PER_CYCLE: u32 = 1;

/// Default maximum concurrent image fetches per host before adaptive 429 step-down.
pub const DEFAULT_PROFILE_MAX_IN_FLIGHT: u32 = 8;

/// Maximum cooldown duration (seconds) honored even when upstream sends an excessive `Retry-After`.
pub const MAX_PROFILE_COOLDOWN_SECS: i64 = 3600;

/// Minimum cooldown duration (seconds) after a failed re-learn attempt.
const BASE_BACKOFF_SECS: i64 = 30;

/// Maximum exponential backoff ceiling (seconds) prior to `Retry-After` override.
const MAX_BACKOFF_SECS: i64 = 1800;

/// Maximum DOM depth traversed while computing [`compute_dom_skeleton_hash`].
const SKELETON_MAX_DEPTH: usize = 8;

/// Maximum structural nodes folded into [`compute_dom_skeleton_hash`].
const SKELETON_MAX_NODES: usize = 256;

/// Minimum distinct structural nodes required before a DOM skeleton hash is eligible for
/// cross-domain mirror matching (prevents collisions on empty SPA shells like `<div id="__next">`).
const SKELETON_MIN_NODES: usize = 5;

/// Winning extraction layer recorded on a [`SiteProfile`] for L0 fast-routing.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
#[non_exhaustive]
pub enum AdaptiveLayer {
    /// L0: Domain cache + learned URL template.
    L0Cache,
    /// L1: Single static HTML pass (`<img>` + embedded script/JSON).
    L1StaticHtml,
    /// L2: Cheap page variants (AMP, `?style=list`, `m.`, Next/Nuxt payload).
    L2VariantsAndFrame,
    /// L3: Recognized CMS/engine + standard JSON API.
    L3EngineApi,
    /// L4: External JS bundle scan -> discovered API.
    L4ExternalJs,
    /// L5: Sandboxed light JS (`boa_engine` / packer) deobfuscation.
    L5LightJs,
    /// L6: Sequential URL pattern probe.
    L6UrlSequence,
    /// L7: Paginated HTTP single-page reader (`rel=next`).
    L7PaginatedReader,
    /// L8: Hidden Android `WebView` (DOM + network log + canvas).
    L8HiddenWebView,
    /// L9: Element bitmap crop fallback in `WebView`.
    L9ElementCapture,
}

impl AdaptiveLayer {
    /// Canonical snake-case storage label for SQLite.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::L0Cache => "l0_cache",
            Self::L1StaticHtml => "l1_static_html",
            Self::L2VariantsAndFrame => "l2_variants_and_frame",
            Self::L3EngineApi => "l3_engine_api",
            Self::L4ExternalJs => "l4_external_js",
            Self::L5LightJs => "l5_light_js",
            Self::L6UrlSequence => "l6_url_sequence",
            Self::L7PaginatedReader => "l7_paginated_reader",
            Self::L8HiddenWebView => "l8_hidden_webview",
            Self::L9ElementCapture => "l9_element_capture",
        }
    }

    /// Parses a stored SQLite layer label.
    #[must_use]
    pub fn from_storage_str(raw: &str) -> Option<Self> {
        match raw.trim().to_ascii_lowercase().as_str() {
            "l0_cache" => Some(Self::L0Cache),
            "l1_static_html" => Some(Self::L1StaticHtml),
            "l2_variants_and_frame" => Some(Self::L2VariantsAndFrame),
            "l3_engine_api" => Some(Self::L3EngineApi),
            "l4_external_js" => Some(Self::L4ExternalJs),
            "l5_light_js" => Some(Self::L5LightJs),
            "l6_url_sequence" => Some(Self::L6UrlSequence),
            "l7_paginated_reader" => Some(Self::L7PaginatedReader),
            "l8_hidden_webview" => Some(Self::L8HiddenWebView),
            "l9_element_capture" => Some(Self::L9ElementCapture),
            _ => None,
        }
    }
}

/// Primary extraction strategy recorded on a learned [`SiteProfile`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
#[non_exhaustive]
pub enum ProfileStrategy {
    /// Pure Rust HTTP API JSON call using learned `api_template`.
    Api,
    /// Single HTML pass extracting structured JSON-LD / `__NEXT_DATA__` / embedded script JSON.
    EmbeddedJson,
    /// Pure Rust HTTP HTML fetch + cached CSS selectors & lazy-load attributes.
    #[default]
    Html,
    /// Ephemeral browser fallback required for Canvas / tile-scrambled rendering.
    Tier3Canvas,
}

impl ProfileStrategy {
    /// Returns the canonical snake-case storage value stored in SQLite `site_profiles.strategy`.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Api => "api",
            Self::EmbeddedJson => "embedded_json",
            Self::Html => "html",
            Self::Tier3Canvas => "tier3_canvas",
        }
    }

    /// Parses a stored SQLite strategy label, defaulting to [`Self::Html`].
    #[must_use]
    pub fn from_storage_str(raw: &str) -> Self {
        match raw.trim().to_ascii_lowercase().as_str() {
            "api" => Self::Api,
            "embedded_json" => Self::EmbeddedJson,
            "tier3_canvas" => Self::Tier3Canvas,
            _ => Self::Html,
        }
    }
}

/// Referer header construction policy learned for a website and its image CDN.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
#[non_exhaustive]
pub enum RefererPolicy {
    /// Send the full manga/chapter page URL as `Referer`.
    #[default]
    PageUrl,
    /// Send only the clean origin (`https://host/`) as `Referer`.
    Origin,
    /// Omit the `Referer` header.
    None,
    /// Send [`SiteProfile::custom_referer`] verbatim.
    Custom,
}

impl RefererPolicy {
    /// Canonical storage string for SQLite.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::PageUrl => "page_url",
            Self::Origin => "origin",
            Self::None => "none",
            Self::Custom => "custom",
        }
    }

    /// Parses a stored SQLite `referer_policy` value.
    #[must_use]
    pub fn from_storage_str(raw: &str) -> Self {
        match raw.trim().to_ascii_lowercase().as_str() {
            "origin" => Self::Origin,
            "none" => Self::None,
            "custom" => Self::Custom,
            _ => Self::PageUrl,
        }
    }
}

/// Page role associated with a structural DOM skeleton hash for mirror matching.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum SkeletonRole {
    /// Manga series detail page (title, metadata, chapter list).
    Detail,
    /// Chapter reader page (ordered images or canvas viewer).
    Chapter,
    /// Homepage, catalog directory, or search listing page.
    Catalog,
}

/// Cached replayable CSS selectors learned by Tiers 1–3 for a website.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct SiteSelectors {
    /// CSS selector for the manga title heading.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub manga_title: Option<String>,
    /// CSS selector for the manga cover image.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub manga_cover: Option<String>,
    /// CSS selector for the manga synopsis/description element.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub manga_description: Option<String>,
    /// CSS selector for the container wrapping the chapter list.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub chapter_list_container: Option<String>,
    /// CSS selector for individual chapter anchor elements.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub chapter_link: Option<String>,
    /// CSS selector for the reader container holding chapter page images.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub chapter_image_container: Option<String>,
    /// CSS selector for individual chapter page image/media elements.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub chapter_image_item: Option<String>,
    /// CSS selector for reader `<canvas>` elements on canvas-rendered viewers.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub chapter_canvas_selector: Option<String>,
    /// CSS selector for previous-chapter navigation links.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub prev_link: Option<String>,
    /// CSS selector for next-chapter navigation links.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub next_link: Option<String>,
    /// CSS selector for catalog listing card containers.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub catalog_card: Option<String>,
    /// CSS selector for manga detail links inside catalog cards.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub catalog_link: Option<String>,
    /// CSS selector for thumbnail images inside catalog cards.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub catalog_cover: Option<String>,
}

/// Learned HTTP JSON API endpoint recipe for a single resource type (detail, chapters, or pages).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct ApiEndpointTemplate {
    /// HTTP method (`"GET"` or `"POST"`).
    pub method: String,
    /// URL template supporting `{host}` and named captures from `url_param_regex` (e.g. `{id}`).
    pub url_template: String,
    /// Regex applied to the target page URL (path + query) to extract named capture groups.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub url_param_regex: Option<String>,
    /// Optional JSON Pointer (RFC 6901) to the array of pages, chapters, or catalog items.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub items_pointer: Option<String>,
    /// Optional object key inside each item holding the primary image or item URL.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub url_field: Option<String>,
    /// Optional object key inside each item holding a display title/name.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub title_field: Option<String>,
    /// Optional object key inside each item holding chapter/item ID for URL templating.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub id_field: Option<String>,
    /// Optional URL template used to build item URLs from `{host}` and `{id}` / `{slug}`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub item_url_template: Option<String>,
    /// Optional JSON Pointer to the series/chapter title.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub title_pointer: Option<String>,
    /// Optional JSON Pointer to cover URL.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub cover_pointer: Option<String>,
    /// Optional JSON Pointer to previous chapter URL.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub prev_pointer: Option<String>,
    /// Optional JSON Pointer to next chapter URL.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub next_pointer: Option<String>,
    /// Optional URL prefix prepended when item URLs are relative filenames.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub image_base_prefix: Option<String>,
}

/// Bundle of learned JSON API templates persisted in `site_profiles.api_template`.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct LearnedApiTemplates {
    /// API recipe for fetching manga metadata & chapter list.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub detail: Option<ApiEndpointTemplate>,
    /// API recipe for fetching chapter page image URLs.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub chapter_pages: Option<ApiEndpointTemplate>,
}

/// Learned generic JSON catalog/search API recipe stored in `site_profiles.catalog_api_template`.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct CatalogApiTemplate {
    /// HTTP method (`"GET"`).
    pub method: String,
    /// URL template supporting `{host}`, `{query}`, and `{page}`.
    pub url_template: String,
    /// JSON Pointer to the array of catalog entries.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub items_pointer: Option<String>,
    /// Field name for entry URL or slug.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub url_field: Option<String>,
    /// Field name for entry title.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub title_field: Option<String>,
    /// Field name for entry cover image URL.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub cover_field: Option<String>,
    /// Optional URL template used when entries expose slugs/IDs instead of full URLs.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub item_url_template: Option<String>,
}

/// Self-learning, self-healing per-host extraction profile persisted in SQLite `site_profiles`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SiteProfile {
    /// Normalized bare hostname (`example.com`, lowercase, stripped of `www.` / `m.`).
    pub host: String,
    /// Primary DOM structural fingerprint used for mirror inheritance.
    pub dom_skeleton_hash: Option<String>,
    /// DOM skeleton hash specifically learned from a manga detail page.
    pub detail_skeleton_hash: Option<String>,
    /// DOM skeleton hash specifically learned from a chapter page.
    pub chapter_skeleton_hash: Option<String>,
    /// Original host from which this profile was automatically inherited via skeleton match.
    pub inherited_from_host: Option<String>,
    /// Preferred extraction strategy for Tier 0 execution.
    pub strategy: ProfileStrategy,
    /// Learned replayable CSS selectors.
    pub selectors: SiteSelectors,
    /// Ordered lazy-load image attributes discovered on this host (highest priority first).
    pub lazy_attrs: Vec<String>,
    /// Safe non-secret HTTP headers required by this host/CDN (never `Cookie` or `Authorization`).
    pub headers: BTreeMap<String, String>,
    /// Learned `Referer` header policy.
    pub referer_policy: RefererPolicy,
    /// Explicit custom `Referer` URL when `referer_policy == RefererPolicy::Custom`.
    pub custom_referer: Option<String>,
    /// Learned JSON API templates for pure-Rust HTTP execution.
    pub api_template: Option<LearnedApiTemplates>,
    /// Optional generic search URL template containing `{query}` (and optional `{page}`).
    pub search_url_template: Option<String>,
    /// Optional learned JSON catalog/search API recipe.
    pub catalog_api_template: Option<CatalogApiTemplate>,
    /// Extraction confidence (`0.0..=1.0`).
    pub confidence: f32,
    /// Adaptive per-host concurrent image fetch limit (halved on HTTP 429).
    pub max_in_flight: u32,
    /// `true` when structural extraction yielded 0 items on an otherwise valid HTTP 200 page.
    pub stale: bool,
    /// Short machine-readable reason why this profile was marked stale.
    pub stale_reason: Option<String>,
    /// Re-learn attempts performed during the current staleness cycle (capped at 1).
    pub relearn_attempts: u32,
    /// Unix timestamp (seconds) of the last re-learn attempt.
    pub last_relearn_at: Option<i64>,
    /// Unix timestamp (seconds) until which retries/re-learns must pause (backoff + `Retry-After`).
    pub cooldown_until: i64,
    /// Consecutive failed extraction/re-learn count driving exponential backoff.
    pub consecutive_failures: u32,
    /// Most recent upstream HTTP status observed for this host.
    pub last_http_status: Option<u16>,
    /// Creation timestamp (Unix seconds).
    pub created_at: i64,
    /// Last profile update timestamp (Unix seconds).
    pub updated_at: i64,
    /// Last successful usage timestamp (Unix seconds).
    pub last_used_at: i64,
    /// Winning L0–L9 layer from the last successful chapter extraction.
    #[serde(default)]
    pub winning_layer: Option<AdaptiveLayer>,
    /// Cross-chapter image URL template learned from two chapters of a series.
    #[serde(default)]
    pub image_url_template: Option<LearnedImageUrlTemplate>,
    /// `true` when this domain uses expiring signed image URLs (disables template learning).
    #[serde(default)]
    pub has_signed_urls: bool,
    /// Preferred HTML charset label detected for this host (e.g. `"Shift_JIS"`).
    #[serde(default)]
    pub preferred_encoding: Option<String>,
    /// Preferred `Accept-Language` header learned for this host.
    #[serde(default)]
    pub accept_language: Option<String>,
}

impl SiteProfile {
    /// Creates a blank default profile for `host` stamped at `now_unix`.
    #[must_use]
    pub fn new(host: impl Into<String>, now_unix: i64) -> Self {
        Self {
            host: normalize_host_key(&host.into()),
            dom_skeleton_hash: None,
            detail_skeleton_hash: None,
            chapter_skeleton_hash: None,
            inherited_from_host: None,
            strategy: ProfileStrategy::Html,
            selectors: SiteSelectors::default(),
            lazy_attrs: Vec::new(),
            headers: BTreeMap::new(),
            referer_policy: RefererPolicy::PageUrl,
            custom_referer: None,
            api_template: None,
            search_url_template: None,
            catalog_api_template: None,
            confidence: 0.0,
            max_in_flight: DEFAULT_PROFILE_MAX_IN_FLIGHT,
            stale: false,
            stale_reason: None,
            relearn_attempts: 0,
            last_relearn_at: None,
            cooldown_until: 0,
            consecutive_failures: 0,
            last_http_status: None,
            created_at: now_unix,
            updated_at: now_unix,
            last_used_at: now_unix,
            winning_layer: None,
            image_url_template: None,
            has_signed_urls: false,
            preferred_encoding: None,
            accept_language: None,
        }
    }

    /// Returns `true` if this profile has exceeded the 30-day cache TTL.
    #[must_use]
    pub const fn is_expired(&self, now_unix: i64) -> bool {
        now_unix.saturating_sub(self.updated_at) > 30 * 86_400
    }

    /// Returns remaining cooldown seconds if this host is currently cooling down at `now_unix`.
    #[must_use]
    pub fn remaining_cooldown_secs(&self, now_unix: i64) -> Option<u64> {
        let diff = self.cooldown_until.saturating_sub(now_unix);
        if diff > 0 {
            u64::try_from(diff).ok()
        } else {
            None
        }
    }

    /// Returns `true` if a stale profile is allowed to attempt a self-healing re-learn right now.
    ///
    /// Enforces strictly at most 1 re-learn attempt per cooldown cycle while allowing recovery
    /// once the backoff/Retry-After cooldown window has elapsed so hosts never brick permanently.
    #[must_use]
    pub fn can_attempt_relearn(&self, now_unix: i64) -> bool {
        if self.remaining_cooldown_secs(now_unix).is_some() {
            return false;
        }
        if !self.stale {
            return true;
        }
        if self.relearn_attempts < MAX_RELEARN_ATTEMPTS_PER_CYCLE {
            return true;
        }
        self.cooldown_until > 0 && now_unix >= self.cooldown_until
    }

    /// Clones this profile for a newly observed mirror domain (`a.com -> a.net`), rewriting
    /// host references inside URL templates and custom referers.
    #[must_use]
    pub fn clone_for_mirror(&self, new_host: &str, now_unix: i64) -> Self {
        let target_host = normalize_host_key(new_host);
        let old_host = self.host.clone();
        let mut cloned = self.clone();
        cloned.host.clone_from(&target_host);
        cloned.inherited_from_host = Some(old_host.clone());
        cloned.stale = false;
        cloned.stale_reason = None;
        cloned.relearn_attempts = 0;
        cloned.cooldown_until = 0;
        cloned.consecutive_failures = 0;
        cloned.created_at = now_unix;
        cloned.updated_at = now_unix;
        cloned.last_used_at = now_unix;

        if let Some(ref mut tmpl) = cloned.search_url_template {
            *tmpl = rewrite_host_in_template(tmpl, &old_host, &target_host);
        }
        if let Some(ref mut custom_ref) = cloned.custom_referer {
            *custom_ref = rewrite_host_in_template(custom_ref, &old_host, &target_host);
        }
        if let Some(ref mut api) = cloned.api_template {
            if let Some(ref mut detail) = api.detail {
                detail.url_template =
                    rewrite_host_in_template(&detail.url_template, &old_host, &target_host);
                if let Some(ref mut item_tmpl) = detail.item_url_template {
                    *item_tmpl = rewrite_host_in_template(item_tmpl, &old_host, &target_host);
                }
            }
            if let Some(ref mut chap) = api.chapter_pages {
                chap.url_template =
                    rewrite_host_in_template(&chap.url_template, &old_host, &target_host);
                if let Some(ref mut prefix) = chap.image_base_prefix {
                    *prefix = rewrite_host_in_template(prefix, &old_host, &target_host);
                }
            }
        }
        if let Some(ref mut cat_api) = cloned.catalog_api_template {
            cat_api.url_template =
                rewrite_host_in_template(&cat_api.url_template, &old_host, &target_host);
            if let Some(ref mut item_tmpl) = cat_api.item_url_template {
                *item_tmpl = rewrite_host_in_template(item_tmpl, &old_host, &target_host);
            }
        }
        cloned
    }

    /// Computes the effective `Referer` URL to send for a request against `page_url`.
    #[must_use]
    pub fn resolve_referer(&self, page_url: &Url) -> Option<Url> {
        match self.referer_policy {
            RefererPolicy::PageUrl => Some(page_url.clone()),
            RefererPolicy::Origin => {
                let host = page_url.host_str()?;
                let origin = match page_url.port() {
                    Some(port) => format!("{}://{host}:{port}/", page_url.scheme()),
                    None => format!("{}://{host}/", page_url.scheme()),
                };
                Url::parse(&origin).ok()
            }
            RefererPolicy::None => None,
            RefererPolicy::Custom => self
                .custom_referer
                .as_deref()
                .and_then(|s| Url::parse(s).ok())
                .or_else(|| Some(page_url.clone())),
        }
    }
}

/// Normalizes a hostname for consistent `site_profiles` lookup (lowercase, no `www.` or `m.`).
#[must_use]
pub fn normalize_host_key(raw_host: &str) -> String {
    let lower = raw_host.trim().to_ascii_lowercase();
    let without_www = lower.strip_prefix("www.").unwrap_or(&lower);
    without_www
        .strip_prefix("m.")
        .unwrap_or(without_www)
        .to_owned()
}

/// Strips sensitive headers (`Cookie`, `Authorization`, `Proxy-Authorization`, etc.) so only
/// safe non-secret request headers are persisted inside [`SiteProfile::headers`].
#[must_use]
pub fn sanitize_safe_headers(raw: &BTreeMap<String, String>) -> BTreeMap<String, String> {
    let mut clean = BTreeMap::new();
    for (k, v) in raw {
        let key = k.trim();
        let val = v.trim();
        if key.is_empty() || val.is_empty() || val.len() > 512 {
            continue;
        }
        let lower = key.to_ascii_lowercase();
        let forbidden = matches!(
            lower.as_str(),
            "cookie"
                | "set-cookie"
                | "authorization"
                | "proxy-authorization"
                | "host"
                | "content-length"
                | "transfer-encoding"
                | "connection"
                | "x-api-key"
                | "x-auth-token"
        ) || lower.contains("token")
            || lower.contains("secret")
            || lower.contains("session")
            || lower.contains("passwd")
            || lower.contains("password");
        if forbidden {
            continue;
        }
        if key
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
            && !val.contains(['\r', '\n'])
        {
            clean.insert(key.to_owned(), val.to_owned());
        }
    }
    clean
}

/// Filters learned [`SiteProfile`] or XHR request headers down to headers that are safe and
/// valid to attach to an outbound `<img src>` / CDN image `GET` request.
///
/// Drops JSON/RPC-only headers (`Accept: application/json`, `Content-Type`, `X-Requested-With`,
/// CSRF/client-signature headers) and prevents leaking first-party custom `X-*` headers to
/// cross-domain image CDNs while preserving `User-Agent` and `Referer`.
#[must_use]
pub fn filter_profile_headers_for_image(
    raw: &BTreeMap<String, String>,
    image_url: &Url,
    referer: Option<&Url>,
) -> BTreeMap<String, String> {
    let safe = sanitize_safe_headers(raw);
    let same_host = match (image_url.host_str(), referer.and_then(Url::host_str)) {
        (Some(ih), Some(rh)) => normalize_host_key(ih) == normalize_host_key(rh),
        _ => false,
    };
    let mut out = BTreeMap::new();
    for (k, v) in safe {
        let lower = k.to_ascii_lowercase();
        if lower == "content-type" {
            continue;
        }
        if lower == "accept" && !v.to_ascii_lowercase().contains("image/") {
            continue;
        }
        let is_ajax_or_rpc_only = matches!(
            lower.as_str(),
            "x-requested-with"
                | "x-csrf-token"
                | "x-xsrf-token"
                | "sec-fetch-mode"
                | "sec-fetch-dest"
                | "sec-fetch-site"
        ) || lower.starts_with("x-client-")
            || lower.starts_with("x-apollo-")
            || lower.starts_with("apollo-")
            || lower.starts_with("graphql-");
        if is_ajax_or_rpc_only {
            continue;
        }
        if !same_host
            && !matches!(
                lower.as_str(),
                "user-agent" | "referer" | "origin" | "accept"
            )
        {
            continue;
        }
        out.insert(k, v);
    }
    out
}

/// Computes exponential backoff + jitter combined with any upstream `Retry-After` hint.
#[must_use]
pub fn compute_cooldown_secs(consecutive_failures: u32, retry_after_secs: Option<u64>) -> i64 {
    let shift = consecutive_failures.min(5);
    let exp = BASE_BACKOFF_SECS
        .saturating_mul(1_i64 << shift)
        .min(MAX_BACKOFF_SECS);
    let jitter_span = (exp / 4).max(1);
    let tick = JITTER_COUNTER.fetch_add(1, Ordering::Relaxed);
    let jitter = i64::try_from(tick % u64::try_from(jitter_span).unwrap_or(1)).unwrap_or(0);
    let backoff = exp.saturating_add(jitter);
    let retry_after = retry_after_secs
        .and_then(|s| i64::try_from(s).ok())
        .unwrap_or(0);
    backoff.max(retry_after).clamp(5, MAX_PROFILE_COOLDOWN_SECS)
}

/// Computes a deterministic structural DOM fingerprint (32 lowercase hex chars) from an
/// already-parsed HTML document so mirror domains (`a.com` -> `a.net`) share learned profiles
/// regardless of series titles, URLs, or chapter counts.
#[must_use]
pub fn compute_dom_skeleton_hash(doc: &Html) -> String {
    let mut sig = String::with_capacity(2048);
    let mut nodes_visited = 0_usize;

    if let Some(body) = doc.select(&BODY_SEL).next() {
        walk_skeleton_node(body, 0, &mut nodes_visited, &mut sig);
    } else {
        walk_skeleton_node(doc.root_element(), 0, &mut nodes_visited, &mut sig);
    }

    if nodes_visited < SKELETON_MIN_NODES {
        return String::new();
    }

    let digest = Sha256::digest(sig.as_bytes());
    let mut hex = String::with_capacity(32);
    for b in digest.iter().take(16) {
        let _ = write!(&mut hex, "{b:02x}");
    }
    hex
}

fn walk_skeleton_node(el: ElementRef<'_>, depth: usize, visited: &mut usize, out: &mut String) {
    if depth > SKELETON_MAX_DEPTH || *visited >= SKELETON_MAX_NODES {
        return;
    }
    let tag = el.value().name();
    if matches!(
        tag,
        "script" | "style" | "noscript" | "svg" | "path" | "template" | "iframe" | "br" | "hr"
    ) {
        return;
    }
    *visited += 1;
    let token = element_skeleton_token(el);
    out.push_str(&token);
    out.push('{');

    let mut prev_child_token: Option<String> = None;
    for child in el.children() {
        let Some(child_el) = ElementRef::wrap(child) else {
            continue;
        };
        let child_tag = child_el.value().name();
        if matches!(
            child_tag,
            "script" | "style" | "noscript" | "svg" | "path" | "template" | "iframe" | "br" | "hr"
        ) {
            continue;
        }
        let child_tok = element_skeleton_token(child_el);
        // Collapse repeated sibling items (e.g. 50 chapter <li> rows or 40 page <div> wrappers)
        // so pages with different item counts still produce the exact same structural hash.
        if prev_child_token.as_deref() == Some(child_tok.as_str()) {
            continue;
        }
        prev_child_token = Some(child_tok);
        walk_skeleton_node(child_el, depth + 1, visited, out);
        if *visited >= SKELETON_MAX_NODES {
            break;
        }
    }
    out.push('}');
}

fn element_skeleton_token(el: ElementRef<'_>) -> String {
    let val = el.value();
    let mut buf = String::from(val.name());
    if let Some(id) = val.attr("id") {
        let norm = normalize_ident_token(id);
        if !norm.is_empty() && !looks_like_random_hash(&norm) {
            buf.push('#');
            buf.push_str(&norm);
        }
    }
    if let Some(cls) = val.attr("class") {
        let mut classes: Vec<String> = cls
            .split_whitespace()
            .map(normalize_ident_token)
            .filter(|c| !c.is_empty() && c.len() <= 32 && !looks_like_random_hash(c))
            .collect();
        classes.sort_unstable();
        classes.dedup();
        for c in classes.into_iter().take(4) {
            buf.push('.');
            buf.push_str(&c);
        }
    }
    buf
}

fn normalize_ident_token(raw: &str) -> String {
    let mut out = String::with_capacity(raw.len().min(32));
    let mut in_digits = false;
    for ch in raw.trim().chars() {
        if ch.is_ascii_digit() {
            if !in_digits {
                out.push_str("{n}");
                in_digits = true;
            }
        } else if ch.is_ascii_alphanumeric() || ch == '-' || ch == '_' {
            in_digits = false;
            out.push(ch.to_ascii_lowercase());
        }
    }
    out
}

fn looks_like_random_hash(token: &str) -> bool {
    if token.len() < 12 {
        return false;
    }
    let has_digit_placeholder = token.contains("{n}");
    let alpha_only = token.chars().all(|c| c.is_ascii_alphabetic());
    if alpha_only {
        return false;
    }
    let hex_ratio = token
        .bytes()
        .filter(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f'))
        .count();
    has_digit_placeholder && hex_ratio * 10 >= token.len() * 6
}

fn rewrite_host_in_template(template: &str, old_host: &str, new_host: &str) -> String {
    if old_host.is_empty() || old_host.eq_ignore_ascii_case(new_host) {
        return template.to_owned();
    }
    let Some(scheme_end) = template.find("://") else {
        return template.to_owned();
    };
    let authority_start = scheme_end + 3;
    let rest = &template[authority_start..];
    let authority_end = rest
        .find(['/', '?', '#'])
        .map_or(template.len(), |i| authority_start + i);
    let authority = &template[authority_start..authority_end];
    let (host_part, port_part) = match authority.rfind(':') {
        Some(colon) if !authority[colon + 1..].contains(']') => {
            (&authority[..colon], &authority[colon..])
        }
        _ => (authority, ""),
    };
    let host_lower = host_part.to_ascii_lowercase();
    let old_lower = old_host.to_ascii_lowercase();
    let new_authority_host = if host_lower == old_lower
        || host_lower == format!("www.{old_lower}")
        || host_lower == format!("m.{old_lower}")
    {
        new_host.to_owned()
    } else if let Some(prefix) = host_lower.strip_suffix(&format!(".{old_lower}")) {
        format!("{prefix}.{new_host}")
    } else {
        return template.to_owned();
    };
    format!(
        "{}{}{}{}",
        &template[..authority_start],
        new_authority_host,
        port_part,
        &template[authority_end..]
    )
}

/// Async persistence contract implemented by SQLite in `src-tauri` and [`InMemoryProfileStore`] in tests.
#[async_trait]
pub trait ProfileStore: Send + Sync + std::fmt::Debug {
    /// Looks up a profile by normalized host.
    ///
    /// # Errors
    ///
    /// Returns [`ScrapeError`] if underlying storage fails.
    async fn get_by_host(&self, host: &str) -> Result<Option<SiteProfile>, ScrapeError>;

    /// Looks up the highest-confidence fresh (`stale == false`) profile sharing `skeleton_hash`
    /// for automatic mirror domain inheritance (`a.com -> a.net`).
    ///
    /// # Errors
    ///
    /// Returns [`ScrapeError`] if underlying storage fails.
    async fn find_by_skeleton_hash(
        &self,
        skeleton_hash: &str,
        role: SkeletonRole,
    ) -> Result<Option<SiteProfile>, ScrapeError>;

    /// Inserts or replaces a learned [`SiteProfile`].
    ///
    /// # Errors
    ///
    /// Returns [`ScrapeError`] if persistence fails.
    async fn upsert(&self, profile: &SiteProfile) -> Result<(), ScrapeError>;

    /// Marks `host` stale on a structural extraction failure (never on transient network/gate errors).
    ///
    /// # Errors
    ///
    /// Returns [`ScrapeError`] if persistence fails.
    async fn mark_stale(&self, host: &str, reason: &str, now_unix: i64) -> Result<(), ScrapeError>;

    /// Records a re-learn attempt or rate-limit cooldown update for `host`.
    ///
    /// # Errors
    ///
    /// Returns [`ScrapeError`] if persistence fails.
    #[expect(
        clippy::fn_params_excessive_bools,
        reason = "boolean flag selects whether this failure consumes the single re-learn attempt budget"
    )]
    async fn record_failure_cooldown(
        &self,
        host: &str,
        http_status: Option<u16>,
        retry_after_secs: Option<u64>,
        increment_relearn: bool,
        now_unix: i64,
    ) -> Result<i64, ScrapeError>;

    /// Touches `last_used_at` on a Tier 0 cache hit (best-effort).
    async fn touch_used(&self, host: &str, now_unix: i64);
}

/// Thread-safe in-memory [`ProfileStore`] backed by [`DashMap`] for offline tests and defaults.
#[derive(Debug, Default)]
pub struct InMemoryProfileStore {
    profiles: DashMap<String, SiteProfile>,
}

impl InMemoryProfileStore {
    /// Creates an empty [`InMemoryProfileStore`].
    #[must_use]
    pub fn new() -> Self {
        Self {
            profiles: DashMap::new(),
        }
    }

    /// Returns the number of cached profiles.
    #[must_use]
    pub fn len(&self) -> usize {
        self.profiles.len()
    }

    /// Returns `true` when no profiles are stored.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.profiles.is_empty()
    }
}

#[async_trait]
impl ProfileStore for InMemoryProfileStore {
    async fn get_by_host(&self, host: &str) -> Result<Option<SiteProfile>, ScrapeError> {
        let key = normalize_host_key(host);
        Ok(self.profiles.get(&key).map(|entry| entry.value().clone()))
    }

    async fn find_by_skeleton_hash(
        &self,
        skeleton_hash: &str,
        role: SkeletonRole,
    ) -> Result<Option<SiteProfile>, ScrapeError> {
        if skeleton_hash.trim().is_empty() {
            return Ok(None);
        }
        let mut best: Option<SiteProfile> = None;
        for entry in &self.profiles {
            let p = entry.value();
            if p.stale {
                continue;
            }
            let matches = match role {
                SkeletonRole::Detail => {
                    p.detail_skeleton_hash.as_deref() == Some(skeleton_hash)
                        || p.dom_skeleton_hash.as_deref() == Some(skeleton_hash)
                }
                SkeletonRole::Chapter => {
                    p.chapter_skeleton_hash.as_deref() == Some(skeleton_hash)
                        || p.dom_skeleton_hash.as_deref() == Some(skeleton_hash)
                }
                SkeletonRole::Catalog => p.dom_skeleton_hash.as_deref() == Some(skeleton_hash),
            };
            if matches && best.as_ref().is_none_or(|b| p.confidence > b.confidence) {
                best = Some(p.clone());
            }
        }
        Ok(best)
    }

    async fn upsert(&self, profile: &SiteProfile) -> Result<(), ScrapeError> {
        let mut clean = profile.clone();
        clean.host = normalize_host_key(&clean.host);
        clean.headers = sanitize_safe_headers(&clean.headers);
        self.profiles.insert(clean.host.clone(), clean);
        Ok(())
    }

    async fn mark_stale(&self, host: &str, reason: &str, now_unix: i64) -> Result<(), ScrapeError> {
        let key = normalize_host_key(host);
        if let Some(mut entry) = self.profiles.get_mut(&key) {
            entry.stale = true;
            entry.stale_reason = Some(reason.to_owned());
            entry.updated_at = now_unix;
        }
        Ok(())
    }

    async fn record_failure_cooldown(
        &self,
        host: &str,
        http_status: Option<u16>,
        retry_after_secs: Option<u64>,
        increment_relearn: bool,
        now_unix: i64,
    ) -> Result<i64, ScrapeError> {
        let key = normalize_host_key(host);
        let mut profile = self
            .profiles
            .get(&key)
            .map_or_else(|| SiteProfile::new(&key, now_unix), |e| e.value().clone());
        profile.consecutive_failures = profile.consecutive_failures.saturating_add(1);
        if increment_relearn {
            profile.relearn_attempts = profile.relearn_attempts.saturating_add(1);
            profile.last_relearn_at = Some(now_unix);
        }
        if let Some(st) = http_status {
            profile.last_http_status = Some(st);
            if st == 429 {
                profile.max_in_flight = (profile.max_in_flight / 2).max(1);
            }
        }
        let wait_secs = compute_cooldown_secs(profile.consecutive_failures, retry_after_secs);
        let until = now_unix.saturating_add(wait_secs);
        profile.cooldown_until = profile.cooldown_until.max(until);
        profile.updated_at = now_unix;
        let cooldown_until = profile.cooldown_until;
        self.profiles.insert(key, profile);
        Ok(cooldown_until)
    }

    async fn touch_used(&self, host: &str, now_unix: i64) {
        let key = normalize_host_key(host);
        if let Some(mut entry) = self.profiles.get_mut(&key) {
            entry.last_used_at = now_unix;
            // Reset relearn_attempts after cooldown expires so future drift can self-heal once.
            if entry.cooldown_until > 0 && now_unix >= entry.cooldown_until {
                entry.relearn_attempts = 0;
                entry.cooldown_until = 0;
            }
        }
    }
}

/// Convenience helper returning current Unix timestamp for profile mutations.
#[must_use]
pub fn current_profile_ts() -> i64 {
    now_unix_secs()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dom_skeleton_hash_matches_across_mirrors_and_varying_item_counts() {
        let html_a = r#"
            <html><body>
              <div class="reader-shell">
                <h1 class="series-title">Dragon Quest A</h1>
                <ul class="chapter-list">
                  <li class="chapter-row"><a href="https://alpha.example/ch-1">Chapter 1</a></li>
                  <li class="chapter-row"><a href="https://alpha.example/ch-2">Chapter 2</a></li>
                </ul>
              </div>
            </body></html>
        "#;
        let html_b = r#"
            <html><body>
              <div class="reader-shell">
                <h1 class="series-title">Totally Different Mirror Title</h1>
                <ul class="chapter-list">
                  <li class="chapter-row"><a href="https://beta-mirror.net/ch-1">Ch 1</a></li>
                  <li class="chapter-row"><a href="https://beta-mirror.net/ch-2">Ch 2</a></li>
                  <li class="chapter-row"><a href="https://beta-mirror.net/ch-3">Ch 3</a></li>
                  <li class="chapter-row"><a href="https://beta-mirror.net/ch-4">Ch 4</a></li>
                </ul>
              </div>
            </body></html>
        "#;
        let doc_a = Html::parse_document(html_a);
        let doc_b = Html::parse_document(html_b);
        let hash_a = compute_dom_skeleton_hash(&doc_a);
        let hash_b = compute_dom_skeleton_hash(&doc_b);
        assert_eq!(
            hash_a.len(),
            32,
            "DOM skeleton hash must be 32 lowercase hex chars"
        );
        assert_eq!(
            hash_a, hash_b,
            "mirror sites with identical structure and differing chapter counts must share skeleton hash"
        );
    }

    #[test]
    fn mirror_clone_rewrites_origin_and_resets_staleness() {
        let mut p = SiteProfile::new("alpha.example", 100);
        p.search_url_template = Some("https://alpha.example/search?q={query}".to_owned());
        p.custom_referer = Some("https://alpha.example/".to_owned());
        p.stale = true;
        p.relearn_attempts = 1;

        let cloned = p.clone_for_mirror("www.beta.net", 200);
        assert_eq!(cloned.host, "beta.net", "new host must be normalized");
        assert_eq!(
            cloned.inherited_from_host.as_deref(),
            Some("alpha.example"),
            "mirror clone must record inherited host"
        );
        assert_eq!(
            cloned.search_url_template.as_deref(),
            Some("https://beta.net/search?q={query}"),
            "search template origin must rewrite to mirror host"
        );
        assert!(!cloned.stale, "cloned mirror profile must start fresh");
        assert_eq!(
            cloned.relearn_attempts, 0,
            "cloned mirror profile must reset relearn attempts"
        );
    }

    #[test]
    fn sanitize_safe_headers_strips_cookies_and_auth_tokens() {
        let mut raw = BTreeMap::new();
        raw.insert("Accept".to_owned(), "application/json".to_owned());
        raw.insert("X-Requested-With".to_owned(), "XMLHttpRequest".to_owned());
        raw.insert("Cookie".to_owned(), "sid=supersecret".to_owned());
        raw.insert("Authorization".to_owned(), "Bearer secret".to_owned());
        raw.insert("X-Auth-Token".to_owned(), "abc".to_owned());

        let clean = sanitize_safe_headers(&raw);
        assert_eq!(
            clean.len(),
            2,
            "only safe non-secret headers should survive"
        );
        assert!(
            !clean.contains_key("Cookie") && !clean.contains_key("Authorization"),
            "sensitive auth headers must never be stored in site_profiles"
        );
    }

    #[test]
    fn cooldown_respects_retry_after_and_caps_upper_bound() {
        let w1 = compute_cooldown_secs(1, Some(120));
        assert!(
            w1 >= 120,
            "Retry-After larger than exponential backoff must be honored"
        );
        let w_cap = compute_cooldown_secs(10, Some(99_999));
        assert_eq!(
            w_cap, MAX_PROFILE_COOLDOWN_SECS,
            "excessive Retry-After must be capped at MAX_PROFILE_COOLDOWN_SECS"
        );
    }

    #[test]
    fn relearn_recovers_after_cooldown_and_spa_shell_hash_is_empty() {
        let mut p = SiteProfile::new("broken.example", 1_000);
        p.stale = true;
        p.relearn_attempts = 1;
        p.cooldown_until = 1_120;
        assert!(
            !p.can_attempt_relearn(1_050),
            "must block re-learn while cooldown is active"
        );
        assert!(
            p.can_attempt_relearn(1_120),
            "must allow fresh re-learn once cooldown expires instead of bricking host forever"
        );

        let empty_spa = Html::parse_document(
            r#"<html><body><div id="__next"></div><script src="/app.js"></script></body></html>"#,
        );
        assert!(
            compute_dom_skeleton_hash(&empty_spa).is_empty(),
            "minimal empty SPA shell must not emit a mirror-colliding skeleton hash"
        );

        p.api_template = Some(LearnedApiTemplates {
            detail: None,
            chapter_pages: Some(ApiEndpointTemplate {
                method: "GET".to_owned(),
                url_template: "https://api.broken.example/v1/ch/{id}".to_owned(),
                ..ApiEndpointTemplate::default()
            }),
        });
        let cloned = p.clone_for_mirror("mirror.example", 2_000);
        assert_eq!(
            cloned
                .api_template
                .as_ref()
                .and_then(|a| a.chapter_pages.as_ref())
                .map(|c| c.url_template.as_str()),
            Some("https://api.mirror.example/v1/ch/{id}"),
            "mirror clone must rewrite API subdomain hosts accurately"
        );
    }

    #[test]
    fn filter_profile_headers_for_image_strips_rpc_headers_from_cdn_fetches() {
        let mut raw = BTreeMap::new();
        raw.insert("Accept".to_owned(), "application/json".to_owned());
        raw.insert("Content-Type".to_owned(), "application/json".to_owned());
        raw.insert("X-Requested-With".to_owned(), "viewer-client".to_owned());
        raw.insert("X-Client-Hash".to_owned(), "deadbeef".to_owned());
        raw.insert(
            "X-Client-Time".to_owned(),
            "2026-12-08T00:00:00Z".to_owned(),
        );
        raw.insert("User-Agent".to_owned(), "MobileWebView/1.0".to_owned());

        let page_ref = Url::parse("https://viewer.example/viewer/stories/250001").expect("url");
        let cdn_img =
            Url::parse("https://cdn.media-host.example/c!/q=90,f=webp:jpeg/images/page/001.jpg")
                .expect("url");

        let filtered = filter_profile_headers_for_image(&raw, &cdn_img, Some(&page_ref));
        assert_eq!(
            filtered.get("User-Agent").map(String::as_str),
            Some("MobileWebView/1.0"),
            "User-Agent must be preserved across CDN image requests"
        );
        assert!(
            !filtered.contains_key("Accept")
                && !filtered.contains_key("Content-Type")
                && !filtered.contains_key("X-Requested-With")
                && !filtered.contains_key("X-Client-Hash")
                && !filtered.contains_key("X-Client-Time"),
            "JSON/RPC headers must never leak onto cross-domain image CDN requests: {filtered:?}"
        );
    }
}
