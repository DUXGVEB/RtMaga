// Copyright (c) 2025-2026 RtMaga (DUXGVEB)
// SPDX-License-Identifier: AGPL-3.0-only

use std::fmt::Write as _;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use dashmap::DashMap;
use scraper::{Html, Selector};
use serde::{Deserialize, Serialize};
use sha2::{Digest as _, Sha256};
use std::sync::LazyLock;
use url::Url;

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

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct HostKey {
    pub bare_host: String,
    pub registrable: String,
}

impl HostKey {
    #[must_use]
    pub fn from_raw(raw_host: &str) -> Self {
        let bare_host = normalize_host_key(raw_host);
        let registrable = registrable_domain(&bare_host);
        Self {
            bare_host,
            registrable,
        }
    }

    #[must_use]
    pub fn from_url(url: &Url) -> Option<Self> {
        url.host_str().map(Self::from_raw)
    }
}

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

#[must_use]
pub fn is_same_origin_domain_host(candidate_host: &str, origin_host: &str) -> bool {
    let normalize = |raw: &str| -> String {
        let trimmed = raw
            .trim()
            .trim_start_matches('[')
            .trim_end_matches(']')
            .trim_end_matches('.')
            .to_ascii_lowercase();
        trimmed.strip_prefix("www.").unwrap_or(&trimmed).to_owned()
    };
    let cand = normalize(candidate_host);
    let orig = normalize(origin_host);
    if cand.is_empty() || orig.is_empty() {
        return false;
    }
    if cand == orig {
        return true;
    }
    if cand.parse::<std::net::IpAddr>().is_ok() || orig.parse::<std::net::IpAddr>().is_ok() {
        return false;
    }
    if cand.ends_with(&format!(".{orig}")) || orig.ends_with(&format!(".{cand}")) {
        return true;
    }
    let reg_cand = registrable_domain(&cand);
    let reg_orig = registrable_domain(&orig);
    !reg_cand.is_empty() && reg_cand == reg_orig
}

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

#[must_use]
pub fn hash_url_key(url: &Url) -> String {
    sha256_hex(url_comparison_key(url).as_bytes())
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
#[non_exhaustive]
pub enum CacheTtlClass {
    Listing,
    Series,
    Reader { signed_urls: bool },
    StaticAsset,
}

impl CacheTtlClass {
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

#[derive(Debug, Clone)]
pub struct HttpValidatorEntry {
    pub url_hash: String,
    pub etag: Option<String>,
    pub last_modified: Option<String>,
    pub fetched_at: i64,
    pub cache_max_age_secs: Option<u64>,
    pub ttl_class: CacheTtlClass,
    pub page: FetchedPage,
}

impl HttpValidatorEntry {
    #[must_use]
    pub fn effective_ttl_secs(&self) -> u64 {
        let base = self.ttl_class.default_ttl_secs();
        match self.cache_max_age_secs {
            Some(max_age) => base.min(max_age),
            None => base,
        }
    }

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

#[derive(Debug, Clone)]
pub struct ConditionalFetchOutcome {
    pub page: FetchedPage,
    pub served_from_cache: bool,
    pub revalidated_304: bool,
    pub etag: Option<String>,
    pub last_modified: Option<String>,
    pub max_age_secs: Option<u64>,
}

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
    #[must_use]
    pub fn new(max_entries: usize) -> Self {
        Self {
            entries: DashMap::new(),
            max_entries: max_entries.max(16),
        }
    }

    #[must_use]
    pub fn get(&self, url: &Url) -> Option<HttpValidatorEntry> {
        let key = hash_url_key(url);
        self.entries.get(&key).map(|e| e.value().clone())
    }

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

    pub fn clear(&self) {
        self.entries.clear();
    }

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

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DomainBaseline {
    pub probed_at: i64,
    pub status: u16,
    pub body_len: usize,
    pub body_hash: String,
    pub title: Option<String>,
    pub final_path: String,
}

impl DomainBaseline {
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

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
#[non_exhaustive]
pub enum Soft404Reason {
    MatchesBaseline,
    TitleOrHeadingNotFound,
    RedirectedToRootOrError,
    EmptyErrorShell,
}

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

    if title.as_deref().is_some_and(contains_not_found_phrase)
        || h1.as_deref().is_some_and(contains_not_found_phrase)
    {
        return Some(Soft404Reason::TitleOrHeadingNotFound);
    }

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

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
#[non_exhaustive]
pub enum FetchClassification {
    Ok,
    Missing,
    Soft404(Soft404Reason),
    GatedLogin,
    GatedChallenge,
    GatedCaptcha,
    Blocked,
    RateLimited,
    GeoRestricted,
}

#[must_use]
pub fn classify_fetch_outcome(
    status: u16,
    _baseline: Option<&DomainBaseline>,
) -> FetchClassification {
    if status == 429 {
        return FetchClassification::RateLimited;
    }
    if status == 451 {
        return FetchClassification::GeoRestricted;
    }
    if status == 404 || status == 410 {
        return FetchClassification::Missing;
    }
    if status == 403 {
        return FetchClassification::Blocked;
    }
    FetchClassification::Ok
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct RobotsDirectives {
    pub sitemaps: Vec<Url>,
    pub crawl_delay_secs: Option<f32>,
}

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

#[derive(Clone)]
pub struct ClearanceEntry {
    pub domain: String,
    pub ua_hash: String,
    pub user_agent: String,
    pub cookie_header: String,
    pub expires_at_unix: i64,
}

impl std::fmt::Debug for ClearanceEntry {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ClearanceEntry")
            .field("domain", &self.domain)
            .field("ua_hash", &self.ua_hash)
            .field("user_agent", &self.user_agent)
            .field("cookie_header", &"<redacted>")
            .field("expires_at_unix", &self.expires_at_unix)
            .finish()
    }
}

#[derive(Debug, Default)]
pub struct ClearanceStore {
    entries: DashMap<(String, String), ClearanceEntry>,
}

impl ClearanceStore {
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    pub fn set(&self, raw_domain: &str, user_agent: &str, cookie_header: &str, ttl: Duration) {
        let clean_cookie = cookie_header.trim();
        if clean_cookie.is_empty() || clean_cookie.contains(['\r', '\n']) {
            return;
        }
        let domain = registrable_domain(raw_domain);
        if domain.is_empty() {
            return;
        }
        let clean_ua = user_agent.trim();
        let ua_hash = sha256_hex(clean_ua.as_bytes());
        let clamped_secs = i64::try_from(ttl.as_secs().clamp(60, 86_400)).unwrap_or(86_400);
        let expires_at_unix = current_unix_secs().saturating_add(clamped_secs);
        self.entries.insert(
            (domain.clone(), ua_hash.clone()),
            ClearanceEntry {
                domain,
                ua_hash,
                user_agent: clean_ua.to_owned(),
                cookie_header: clean_cookie.to_owned(),
                expires_at_unix,
            },
        );
    }

    #[must_use]
    pub fn get_for(&self, raw_domain: &str, user_agent: &str) -> Option<String> {
        self.get_for_at(raw_domain, user_agent, current_unix_secs())
    }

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

    #[must_use]
    pub fn get_active_for_domain(&self, raw_domain: &str) -> Option<ClearanceEntry> {
        self.get_active_for_domain_at(raw_domain, current_unix_secs())
    }

    #[must_use]
    pub fn get_active_for_domain_at(
        &self,
        raw_domain: &str,
        now_unix: i64,
    ) -> Option<ClearanceEntry> {
        let target = registrable_domain(raw_domain);
        if target.is_empty() {
            return None;
        }
        let mut expired_keys = Vec::new();
        let mut best: Option<ClearanceEntry> = None;
        for item in &self.entries {
            if item.key().0 != target {
                continue;
            }
            if item.value().expires_at_unix <= now_unix {
                expired_keys.push(item.key().clone());
                continue;
            }
            let replace = best
                .as_ref()
                .is_none_or(|cur| item.value().expires_at_unix >= cur.expires_at_unix);
            if replace {
                best = Some(item.value().clone());
            }
        }
        for key in expired_keys {
            self.entries.remove(&key);
        }
        best
    }

    pub fn clear(&self, domain: Option<&str>) {
        match domain {
            Some(d) => {
                let target = registrable_domain(d);
                self.entries.retain(|(dom, _), _| dom != &target);
            }
            None => self.entries.clear(),
        }
    }

    #[must_use]
    pub fn len(&self) -> usize {
        self.entries.len()
    }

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
    fn same_origin_domain_host_matches_www_subdomains_and_rejects_ads() {
        assert!(is_same_origin_domain_host(
            "www.reader.example.org",
            "reader.example.org"
        ));
        assert!(is_same_origin_domain_host(
            "m.reader.example.org",
            "reader.example.org"
        ));
        assert!(is_same_origin_domain_host(
            "cdn.reader.example.org",
            "m.reader.example.org"
        ));
        let jp_sub = ["sub", "site", "co", "jp"].join(".");
        let jp_www = ["www", "site", "co", "jp"].join(".");
        assert!(is_same_origin_domain_host(&jp_sub, &jp_www));
        assert!(!is_same_origin_domain_host(
            "ads.tracker.example.net",
            "reader.example.org"
        ));
        assert!(!is_same_origin_domain_host(
            "reader.example.org.evil.invalid",
            "reader.example.org"
        ));
        assert!(is_same_origin_domain_host("10.0.2.2", "10.0.2.2"));
        assert!(!is_same_origin_domain_host("10.0.2.3", "10.0.2.2"));
        assert!(!is_same_origin_domain_host("", "reader.example.org"));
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
