use std::collections::HashMap;
use std::net::IpAddr;
use std::sync::Arc;
use std::time::Duration;

use regex::Regex;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use url::Url;

pub const API_SOURCES_SCHEMA_VERSION: u32 = 1;
pub const DEFAULT_METADATA_TTL_SECS: u64 = 86_400;
pub const DEFAULT_CHAPTER_LIST_TTL_SECS: u64 = 1_800;
pub const DEFAULT_PAGE_SERVER_TTL_SECS: u64 = 720;
pub const MAX_PAGE_SERVER_TTL_SECS: u64 = 840;
pub const DEFAULT_MIN_INTERVAL_MS: u64 = 250;
pub const MAX_MIN_INTERVAL_MS: u64 = 60_000;
pub const MAX_API_SOURCES_BYTES: usize = 512 * 1024;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
#[non_exhaustive]
pub enum ApiAdapterKind {
    RestMangaV5,
    IiifPresentationV3,
    SingleStripJson,
    EpisodeManifestJson,
    BookServerRest,
    ReaderServerRest,
    MetadataGraphql,
    MetadataRest,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
#[non_exhaustive]
pub enum ApiAuthConfig {
    #[default]
    None,
    ApiKeyHeader {
        header: String,
        value: String,
    },
    Basic {
        username: String,
        password: String,
    },
    Bearer {
        token: String,
    },
    QueryParam {
        param: String,
        value: String,
    },
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct RateLimitRule {
    pub requests_per_sec: Option<f64>,
    pub min_interval_ms: Option<u64>,
}

impl Default for RateLimitRule {
    fn default() -> Self {
        Self {
            requests_per_sec: None,
            min_interval_ms: Some(DEFAULT_MIN_INTERVAL_MS),
        }
    }
}

impl RateLimitRule {
    pub fn to_interval(&self) -> Result<Duration, String> {
        if let Some(ms) = self.min_interval_ms {
            if ms == 0 {
                return Err("min_interval_ms must be > 0".to_owned());
            }
            return Ok(Duration::from_millis(ms.min(MAX_MIN_INTERVAL_MS)));
        }
        if let Some(rps) = self.requests_per_sec {
            if !rps.is_finite() || rps <= 0.0 {
                return Err("requests_per_sec must be finite and > 0".to_owned());
            }
            #[expect(
                clippy::as_conversions,
                clippy::cast_possible_truncation,
                clippy::cast_sign_loss,
                reason = "bounded positive interval in milliseconds"
            )]
            let ms = ((1000.0 / rps).ceil().clamp(1.0, 60_000.0)) as u64;
            return Ok(Duration::from_millis(ms));
        }
        Ok(Duration::from_millis(DEFAULT_MIN_INTERVAL_MS))
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct ApiCacheTtls {
    pub metadata_secs: u64,
    pub chapter_list_secs: u64,
    pub page_server_secs: u64,
}

impl Default for ApiCacheTtls {
    fn default() -> Self {
        Self {
            metadata_secs: DEFAULT_METADATA_TTL_SECS,
            chapter_list_secs: DEFAULT_CHAPTER_LIST_TTL_SECS,
            page_server_secs: DEFAULT_PAGE_SERVER_TTL_SECS,
        }
    }
}

impl ApiCacheTtls {
    #[must_use]
    pub fn clamped(self) -> Self {
        Self {
            metadata_secs: self.metadata_secs.clamp(60, 7 * 86_400),
            chapter_list_secs: self.chapter_list_secs.clamp(30, 86_400),
            page_server_secs: self.page_server_secs.clamp(30, MAX_PAGE_SERVER_TTL_SECS),
        }
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct ApiPathPatterns {
    pub series_regex: Option<String>,
    pub chapter_regex: Option<String>,
    pub id_group: Option<String>,
    pub lang_group: Option<String>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct ApiAdapterExtra {
    pub cover_base_url: Option<String>,
    pub iiif_base_url: Option<String>,
    pub manifest_path: Option<String>,
    pub page_url_template: Option<String>,
    pub series_url_template: Option<String>,
    pub chapter_url_template: Option<String>,
    pub data_saver: bool,
    pub accept_header: Option<String>,
    pub graphql_query: Option<String>,
    pub graphql_id_var: Option<String>,
    pub metadata_item_path: Option<String>,
    pub metadata_title_paths: Vec<String>,
    pub metadata_synopsis_path: Option<String>,
    pub metadata_cover_path: Option<String>,
    pub metadata_tags_path: Option<String>,
    pub metadata_tag_name_field: Option<String>,
    pub series_endpoint_template: Option<String>,
    pub id_is_numeric: bool,
    pub allow_local: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct RawApiSourceEntry {
    pub host: String,
    pub api_base: String,
    #[serde(default)]
    pub path_patterns: ApiPathPatterns,
    pub adapter_type: ApiAdapterKind,
    #[serde(default)]
    pub global_rate_limit: RateLimitRule,
    #[serde(default)]
    pub endpoint_rate_limits: HashMap<String, RateLimitRule>,
    #[serde(default)]
    pub language: Option<String>,
    #[serde(default)]
    pub cache_ttls: ApiCacheTtls,
    #[serde(default = "default_enabled")]
    pub enabled: bool,
    #[serde(default)]
    pub auth: ApiAuthConfig,
    #[serde(default)]
    pub extra: ApiAdapterExtra,
}

const fn default_enabled() -> bool {
    true
}

#[derive(Debug, Clone)]
pub struct ValidatedApiSource {
    pub host: String,
    pub api_base: Url,
    pub series_regex: Option<Regex>,
    pub chapter_regex: Option<Regex>,
    pub id_group: String,
    pub lang_group: Option<String>,
    pub adapter_type: ApiAdapterKind,
    pub global_interval: Duration,
    pub endpoint_intervals: HashMap<String, Duration>,
    pub language: Option<String>,
    pub cache_ttls: ApiCacheTtls,
    pub auth: ApiAuthConfig,
    pub extra: ApiAdapterExtra,
}

impl ValidatedApiSource {
    #[must_use]
    pub fn endpoint_interval(&self, endpoint: &str) -> Option<Duration> {
        self.endpoint_intervals.get(endpoint).copied()
    }
}

#[derive(Debug, Clone, Default)]
pub struct ApiSourceRegistry {
    by_host: HashMap<String, Arc<ValidatedApiSource>>,
    skipped_invalid: usize,
}

impl ApiSourceRegistry {
    #[must_use]
    pub fn new(sources: Vec<ValidatedApiSource>, skipped_invalid: usize) -> Self {
        let mut by_host = HashMap::with_capacity(sources.len());
        for src in sources {
            by_host.insert(src.host.clone(), Arc::new(src));
        }
        Self {
            by_host,
            skipped_invalid,
        }
    }

    #[must_use]
    pub fn get_exact(&self, normalized_host: &str) -> Option<Arc<ValidatedApiSource>> {
        self.by_host.get(normalized_host).map(Arc::clone)
    }

    #[must_use]
    pub fn len(&self) -> usize {
        self.by_host.len()
    }

    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.by_host.is_empty()
    }

    #[must_use]
    pub const fn skipped_invalid(&self) -> usize {
        self.skipped_invalid
    }
}

#[must_use]
pub fn normalize_api_host(raw: &str) -> String {
    let trimmed = raw.trim().trim_end_matches('.').to_ascii_lowercase();
    let no_port = if trimmed.starts_with('[') {
        trimmed.as_str()
    } else {
        trimmed.split(':').next().unwrap_or(&trimmed)
    };
    no_port.strip_prefix("www.").unwrap_or(no_port).to_owned()
}

fn short_hash(value: &str) -> String {
    let digest = Sha256::digest(value.as_bytes());
    let mut out = String::with_capacity(12);
    for b in &digest[..6] {
        use std::fmt::Write as _;
        let _ = write!(out, "{b:02x}");
    }
    out
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub enum LocalHostPolicy {
    PublicOnly,
    AllowLocal,
}

fn is_disallowed_private_host(url: &Url, policy: LocalHostPolicy) -> bool {
    if policy == LocalHostPolicy::AllowLocal {
        return false;
    }
    let Some(host) = url.host_str() else {
        return true;
    };
    let low = host.to_ascii_lowercase();
    let last_label = low.rsplit('.').next().unwrap_or("");
    if low == "localhost" || last_label == "localhost" || last_label == "local" {
        return true;
    }
    if let Ok(ip) = host.trim_matches(['[', ']']).parse::<IpAddr>() {
        return match ip {
            IpAddr::V4(v4) => {
                v4.is_loopback()
                    || v4.is_private()
                    || v4.is_link_local()
                    || v4.is_unspecified()
                    || v4.is_multicast()
            }
            IpAddr::V6(v6) => {
                v6.is_loopback()
                    || v6.is_unspecified()
                    || v6.is_multicast()
                    || (v6.segments()[0] & 0xfe00) == 0xfc00
            }
        };
    }
    false
}

fn validate_optional_http_base(raw: Option<&str>, policy: LocalHostPolicy) -> Result<(), String> {
    let Some(value) = raw.map(str::trim).filter(|s| !s.is_empty()) else {
        return Ok(());
    };
    let parsed = Url::parse(value).map_err(|e| format!("invalid auxiliary url: {e}"))?;
    if !matches!(parsed.scheme(), "http" | "https") {
        return Err("auxiliary url must use http or https".to_owned());
    }
    if is_disallowed_private_host(&parsed, policy) {
        return Err("auxiliary url points to disallowed local/private host".to_owned());
    }
    Ok(())
}

fn validate_entry(
    raw: RawApiSourceEntry,
    policy_override: LocalHostPolicy,
) -> Result<Option<ValidatedApiSource>, String> {
    if !raw.enabled {
        return Ok(None);
    }
    let host = normalize_api_host(&raw.host);
    if host.is_empty()
        || host.contains('/')
        || host.contains(char::is_whitespace)
        || (!host.contains('.') && host != "localhost")
    {
        return Err("invalid host".to_owned());
    }
    let policy = if policy_override == LocalHostPolicy::AllowLocal || raw.extra.allow_local {
        LocalHostPolicy::AllowLocal
    } else {
        LocalHostPolicy::PublicOnly
    };
    let api_base = Url::parse(raw.api_base.trim()).map_err(|e| format!("invalid api_base: {e}"))?;
    if !matches!(api_base.scheme(), "http" | "https") {
        return Err("api_base must use http or https".to_owned());
    }
    if is_disallowed_private_host(&api_base, policy) {
        return Err("api_base points to disallowed local/private host".to_owned());
    }
    validate_optional_http_base(raw.extra.cover_base_url.as_deref(), policy)?;
    validate_optional_http_base(raw.extra.iiif_base_url.as_deref(), policy)?;

    let series_regex = raw
        .path_patterns
        .series_regex
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(Regex::new)
        .transpose()
        .map_err(|e| format!("invalid series_regex: {e}"))?;
    let chapter_regex = raw
        .path_patterns
        .chapter_regex
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(Regex::new)
        .transpose()
        .map_err(|e| format!("invalid chapter_regex: {e}"))?;
    if series_regex.is_none() && chapter_regex.is_none() {
        return Err("at least one of series_regex or chapter_regex is required".to_owned());
    }
    let global_interval = raw.global_rate_limit.to_interval()?;
    let mut endpoint_intervals = HashMap::with_capacity(raw.endpoint_rate_limits.len());
    for (ep, rule) in raw.endpoint_rate_limits {
        let key = ep.trim().to_owned();
        if key.is_empty() {
            return Err("endpoint rate limit key must not be empty".to_owned());
        }
        endpoint_intervals.insert(key, rule.to_interval()?);
    }
    let id_group = raw
        .path_patterns
        .id_group
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or("id")
        .to_owned();
    let lang_group = raw
        .path_patterns
        .lang_group
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_owned);
    let language = raw
        .language
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_owned);

    Ok(Some(ValidatedApiSource {
        host,
        api_base,
        series_regex,
        chapter_regex,
        id_group,
        lang_group,
        adapter_type: raw.adapter_type,
        global_interval,
        endpoint_intervals,
        language,
        cache_ttls: raw.cache_ttls.clamped(),
        auth: raw.auth,
        extra: raw.extra,
    }))
}

#[must_use]
pub fn load_api_sources_from_str(raw: &str, policy: LocalHostPolicy) -> ApiSourceRegistry {
    if raw.len() > MAX_API_SOURCES_BYTES {
        tracing::warn!(
            bytes = raw.len(),
            limit = MAX_API_SOURCES_BYTES,
            "api source config exceeded size cap; ignoring"
        );
        return ApiSourceRegistry::new(Vec::new(), 1);
    }
    let root: serde_json::Value = match serde_json::from_str(raw) {
        Ok(v) => v,
        Err(err) => {
            tracing::warn!(error = %err, "api source config is invalid json; skipping");
            return ApiSourceRegistry::new(Vec::new(), 1);
        }
    };
    let entries_val = if let Some(arr) = root.as_array() {
        arr
    } else if let Some(obj) = root.as_object() {
        if let Some(ver) = obj
            .get("schema_version")
            .and_then(serde_json::Value::as_u64)
            && ver != u64::from(API_SOURCES_SCHEMA_VERSION)
        {
            tracing::warn!(
                schema_version = ver,
                "unsupported api source config schema_version; skipping"
            );
            return ApiSourceRegistry::new(Vec::new(), 1);
        }
        let Some(arr) = obj.get("sources").and_then(serde_json::Value::as_array) else {
            tracing::warn!("api source config missing sources array; skipping");
            return ApiSourceRegistry::new(Vec::new(), 1);
        };
        arr
    } else {
        tracing::warn!("api source config root must be array or object; skipping");
        return ApiSourceRegistry::new(Vec::new(), 1);
    };

    let mut valid = Vec::new();
    let mut skipped = 0usize;
    for (idx, item) in entries_val.iter().enumerate() {
        let parsed: RawApiSourceEntry = match serde_json::from_value(item.clone()) {
            Ok(v) => v,
            Err(err) => {
                skipped += 1;
                tracing::warn!(
                    entry_index = idx,
                    reason = %err,
                    "skipping invalid api source config entry"
                );
                continue;
            }
        };
        let host_digest = short_hash(&parsed.host);
        match validate_entry(parsed, policy) {
            Ok(Some(v)) => valid.push(v),
            Ok(None) => {}
            Err(reason) => {
                skipped += 1;
                tracing::warn!(
                    entry_index = idx,
                    host_hash = %host_digest,
                    reason = %reason,
                    "skipping invalid api source config entry"
                );
            }
        }
    }
    ApiSourceRegistry::new(valid, skipped)
}
