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
use crate::network_foundation::DomainBaseline;
use crate::recognize::now_unix_secs;

static BODY_SEL: LazyLock<Selector> =
    LazyLock::new(|| Selector::parse("body").expect("static body selector is valid"));

static JITTER_COUNTER: AtomicU64 = AtomicU64::new(1);

pub const MAX_RELEARN_ATTEMPTS_PER_CYCLE: u32 = 1;

pub const DEFAULT_PROFILE_MAX_IN_FLIGHT: u32 = 8;

pub const MAX_PROFILE_COOLDOWN_SECS: i64 = 3600;

const BASE_BACKOFF_SECS: i64 = 30;

const MAX_BACKOFF_SECS: i64 = 1800;

const SKELETON_MAX_DEPTH: usize = 8;

const SKELETON_MAX_NODES: usize = 256;

const SKELETON_MIN_NODES: usize = 5;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
#[non_exhaustive]
pub enum AdaptiveLayer {
    L0Cache,
    L1StaticHtml,
    L2VariantsAndFrame,
    L3EngineApi,
    L4ExternalJs,
    L5LightJs,
    L6UrlSequence,
    L7PaginatedReader,
    L8HiddenWebView,
    L9ElementCapture,
}

impl AdaptiveLayer {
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

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
#[non_exhaustive]
pub enum ProfileStrategy {
    Api,
    EmbeddedJson,
    #[default]
    Html,
    Tier3Canvas,
}

impl ProfileStrategy {
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Api => "api",
            Self::EmbeddedJson => "embedded_json",
            Self::Html => "html",
            Self::Tier3Canvas => "tier3_canvas",
        }
    }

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

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
#[non_exhaustive]
pub enum RefererPolicy {
    #[default]
    PageUrl,
    Origin,
    None,
    Custom,
}

impl RefererPolicy {
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::PageUrl => "page_url",
            Self::Origin => "origin",
            Self::None => "none",
            Self::Custom => "custom",
        }
    }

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

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum SkeletonRole {
    Detail,
    Chapter,
    Catalog,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct SiteSelectors {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub manga_title: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub manga_cover: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub manga_description: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub chapter_list_container: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub chapter_link: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub chapter_image_container: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub chapter_image_item: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub chapter_canvas_selector: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub prev_link: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub next_link: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub catalog_card: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub catalog_link: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub catalog_cover: Option<String>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct ApiEndpointTemplate {
    pub method: String,
    pub url_template: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub url_param_regex: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub items_pointer: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub url_field: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub title_field: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub id_field: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub item_url_template: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub title_pointer: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub cover_pointer: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub prev_pointer: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub next_pointer: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub image_base_prefix: Option<String>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct LearnedApiTemplates {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub detail: Option<ApiEndpointTemplate>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub chapter_pages: Option<ApiEndpointTemplate>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct CatalogApiTemplate {
    pub method: String,
    pub url_template: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub items_pointer: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub url_field: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub title_field: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub cover_field: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub item_url_template: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SiteProfile {
    pub host: String,
    pub dom_skeleton_hash: Option<String>,
    pub detail_skeleton_hash: Option<String>,
    pub chapter_skeleton_hash: Option<String>,
    pub inherited_from_host: Option<String>,
    pub strategy: ProfileStrategy,
    pub selectors: SiteSelectors,
    pub lazy_attrs: Vec<String>,
    pub headers: BTreeMap<String, String>,
    pub referer_policy: RefererPolicy,
    pub custom_referer: Option<String>,
    pub api_template: Option<LearnedApiTemplates>,
    pub search_url_template: Option<String>,
    pub catalog_api_template: Option<CatalogApiTemplate>,
    pub confidence: f32,
    pub max_in_flight: u32,
    pub stale: bool,
    pub stale_reason: Option<String>,
    pub relearn_attempts: u32,
    pub last_relearn_at: Option<i64>,
    pub cooldown_until: i64,
    pub consecutive_failures: u32,
    pub last_http_status: Option<u16>,
    pub created_at: i64,
    pub updated_at: i64,
    pub last_used_at: i64,
    #[serde(default)]
    pub winning_layer: Option<AdaptiveLayer>,
    #[serde(default)]
    pub has_signed_urls: bool,
    #[serde(default)]
    pub preferred_encoding: Option<String>,
    #[serde(default)]
    pub accept_language: Option<String>,
    #[serde(default)]
    pub baseline: Option<DomainBaseline>,
}

impl SiteProfile {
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
            has_signed_urls: false,
            preferred_encoding: None,
            accept_language: None,
            baseline: None,
        }
    }

    #[must_use]
    pub const fn is_expired(&self, now_unix: i64) -> bool {
        now_unix.saturating_sub(self.updated_at) > 30 * 86_400
    }

    #[must_use]
    pub fn remaining_cooldown_secs(&self, now_unix: i64) -> Option<u64> {
        let diff = self.cooldown_until.saturating_sub(now_unix);
        if diff > 0 {
            u64::try_from(diff).ok()
        } else {
            None
        }
    }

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

#[must_use]
pub fn normalize_host_key(raw_host: &str) -> String {
    let lower = raw_host.trim().trim_end_matches('.').to_ascii_lowercase();
    let without_www = lower.strip_prefix("www.").unwrap_or(&lower);
    let without_mobile = without_www.strip_prefix("mobile.").unwrap_or(without_www);
    without_mobile
        .strip_prefix("m.")
        .unwrap_or(without_mobile)
        .to_owned()
}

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

#[async_trait]
pub trait ProfileStore: Send + Sync + std::fmt::Debug {
    async fn get_by_host(&self, host: &str) -> Result<Option<SiteProfile>, ScrapeError>;

    async fn find_by_skeleton_hash(
        &self,
        skeleton_hash: &str,
        role: SkeletonRole,
    ) -> Result<Option<SiteProfile>, ScrapeError>;

    async fn upsert(&self, profile: &SiteProfile) -> Result<(), ScrapeError>;

    async fn mark_stale(&self, host: &str, reason: &str, now_unix: i64) -> Result<(), ScrapeError>;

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

    async fn touch_used(&self, host: &str, now_unix: i64);

    async fn delete_host(&self, host: &str) -> Result<(), ScrapeError> {
        let _ = host;
        Ok(())
    }

    async fn delete_all(&self) -> Result<(), ScrapeError> {
        Ok(())
    }
}

#[derive(Debug, Default)]
pub struct InMemoryProfileStore {
    profiles: DashMap<String, SiteProfile>,
}

impl InMemoryProfileStore {
    #[must_use]
    pub fn new() -> Self {
        Self {
            profiles: DashMap::new(),
        }
    }

    #[must_use]
    pub fn len(&self) -> usize {
        self.profiles.len()
    }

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
            if entry.cooldown_until > 0 && now_unix >= entry.cooldown_until {
                entry.relearn_attempts = 0;
                entry.cooldown_until = 0;
            }
        }
    }

    async fn delete_host(&self, host: &str) -> Result<(), ScrapeError> {
        let key = normalize_host_key(host);
        self.profiles.remove(&key);
        Ok(())
    }

    async fn delete_all(&self) -> Result<(), ScrapeError> {
        self.profiles.clear();
        Ok(())
    }
}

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
                  <li class="chapter-row"><a href="https://beta-mirror.example.net/ch-1">Ch 1</a></li>
                  <li class="chapter-row"><a href="https://beta-mirror.example.net/ch-2">Ch 2</a></li>
                  <li class="chapter-row"><a href="https://beta-mirror.example.net/ch-3">Ch 3</a></li>
                  <li class="chapter-row"><a href="https://beta-mirror.example.net/ch-4">Ch 4</a></li>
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

        let cloned = p.clone_for_mirror("www.beta.example.net", 200);
        assert_eq!(
            cloned.host, "beta.example.net",
            "new host must be normalized"
        );
        assert_eq!(
            cloned.inherited_from_host.as_deref(),
            Some("alpha.example"),
            "mirror clone must record inherited host"
        );
        assert_eq!(
            cloned.search_url_template.as_deref(),
            Some("https://beta.example.net/search?q={query}"),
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
}
