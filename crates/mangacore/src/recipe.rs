// Copyright (c) 2025-2026 RtMaga (DUXGVEB). Source-available, not Open Source.
// See LICENSE and COPYRIGHT.md in the repository root for permitted uses and restrictions.

//! Hidden Recipe Store (R10, UP12, Part 15).
//!
//! # Security & Privacy Invariant (R10)
//!
//! [`Recipe`] deliberately does **not** implement `serde::Serialize` or `serde::Deserialize`
//! publicly, making accidental exposure in any Tauri IPC command or frontend DTO a compile-time
//! error. Persistence uses explicit binary BLOB encoding ([`Recipe::encode_rules_blob`] and
//! [`Recipe::encode_probes_blob`]) ready for future hardware-backed encryption.

use std::collections::BTreeMap;
use std::fmt::Write as _;

use async_trait::async_trait;
use dashmap::DashMap;
use serde::{Deserialize, Serialize};
use sha2::{Digest as _, Sha256};
use url::Url;

use crate::error::ScrapeError;
use crate::network_foundation::registrable_domain;
use crate::profile::{
    AdaptiveLayer, CatalogApiTemplate, LearnedApiTemplates, SiteSelectors, normalize_host_key,
    sanitize_safe_headers,
};
use crate::url_template::LearnedImageUrlTemplate;

/// Monotonic acquisition pipeline version; bumping forces cheap probe revalidation on stored recipes.
pub const PIPELINE_VERSION: u32 = 1;

/// Number of consecutive failures before a recipe is automatically deleted (UP12.9).
pub const RECIPE_DELETE_FAILURE_THRESHOLD: u32 = 2;

/// Semantic page category owned by a [`Recipe`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
#[non_exhaustive]
pub enum RecipeUrlKind {
    /// Chapter page yielding ordered page images or canvas captures.
    ChapterReader,
    /// Series page yielding chapter list entries.
    ChapterList,
    /// Series page yielding title, cover, tags, and status metadata.
    SeriesMeta,
    /// Directory / search / tag listing yielding series cards.
    Catalog,
    /// Site-wide genre/tag taxonomy URL template.
    Taxonomy,
}

impl RecipeUrlKind {
    /// Canonical storage token for SQLite `recipe.url_kind`.
    #[must_use]
    pub const fn as_storage_str(self) -> &'static str {
        match self {
            Self::ChapterReader => "chapter_reader",
            Self::ChapterList => "chapter_list",
            Self::SeriesMeta => "series_meta",
            Self::Catalog => "catalog",
            Self::Taxonomy => "taxonomy",
        }
    }

    /// Parses a stored SQLite `url_kind` value.
    #[must_use]
    pub fn from_storage_str(raw: &str) -> Option<Self> {
        match raw.trim().to_ascii_lowercase().as_str() {
            "chapter_reader" => Some(Self::ChapterReader),
            "chapter_list" => Some(Self::ChapterList),
            "series_meta" => Some(Self::SeriesMeta),
            "catalog" => Some(Self::Catalog),
            "taxonomy" => Some(Self::Taxonomy),
            _ => None,
        }
    }
}

/// Page rendering category recorded on a [`Recipe`] (Part 7A).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
#[non_exhaustive]
pub enum RecipeRenderKind {
    /// Standard DOM `<img>` / URL-based pages.
    Img,
    /// `<canvas>` / WebGL / tile-composed pages requiring 7A canvas adapters.
    Canvas,
    /// Mixed DOM `<img>` + `<canvas>` pages.
    Mixed,
    /// Not yet classified.
    #[default]
    Unknown,
}

impl RecipeRenderKind {
    /// Canonical storage token for SQLite `recipe.render_kind`.
    #[must_use]
    pub const fn as_storage_str(self) -> &'static str {
        match self {
            Self::Img => "img",
            Self::Canvas => "canvas",
            Self::Mixed => "mixed",
            Self::Unknown => "unknown",
        }
    }

    /// Parses a stored SQLite `render_kind` value.
    #[must_use]
    pub fn from_storage_str(raw: &str) -> Self {
        match raw.trim().to_ascii_lowercase().as_str() {
            "img" => Self::Img,
            "canvas" => Self::Canvas,
            "mixed" => Self::Mixed,
            _ => Self::Unknown,
        }
    }
}

/// Cheap structural validation probe executed before reusing a stored recipe (UP12.6).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RecipeProbe {
    /// Optional CSS selector expected to match on the target HTML document.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub css_selector: Option<String>,
    /// Optional RFC 6901 JSON Pointer expected to resolve on an API JSON response.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub json_pointer: Option<String>,
    /// Minimum item count required for this probe to pass (defaults to 1).
    #[serde(default = "default_min_matches")]
    pub min_matches: usize,
}

const fn default_min_matches() -> usize {
    1
}

/// Structural extraction instructions stored inside `recipe.rules_blob` (UP12.11).
///
/// Strictly structural: never contains cookies, credentials, or concrete signed media URLs.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct RecipeRules {
    /// Learned structural CSS selectors.
    pub selectors: SiteSelectors,
    /// Ordered lazy-load image attributes discovered on this host.
    pub lazy_attrs: Vec<String>,
    /// Safe non-secret request headers (sanitized via [`sanitize_safe_headers`]).
    pub safe_headers: BTreeMap<String, String>,
    /// Learned detail / chapter JSON API templates.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub api_templates: Option<LearnedApiTemplates>,
    /// Learned catalog/search JSON API template.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub catalog_api_template: Option<CatalogApiTemplate>,
    /// Learned cross-chapter image URL template (always cleared when `signed_urls == true`).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub image_url_template: Option<LearnedImageUrlTemplate>,
    /// Optional learned search URL template (`{query}`, `{page}`).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub search_url_template: Option<String>,
    /// Optional learned taxonomy URL template (`{slug}`).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub taxonomy_url_template: Option<String>,
    /// Optional pagination template (`{page}`).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub pagination_template: Option<String>,
    /// Whether the domain emits short-lived signed image URLs (UP12.10 / 13.7).
    pub signed_urls: bool,
}

impl RecipeRules {
    /// Sanitizes headers and strips concrete image URL templates when `signed_urls` is set (UP12.11).
    #[must_use]
    pub fn sanitized(mut self) -> Self {
        self.safe_headers = sanitize_safe_headers(&self.safe_headers);
        if self.signed_urls {
            self.image_url_template = None;
        }
        self
    }
}

/// Hidden per-domain extraction recipe (Part 15, R10, UP12).
///
/// Deliberately non-`Serialize` to prevent accidental Tauri IPC exposure.
#[derive(Debug, Clone, PartialEq)]
pub struct Recipe {
    /// Deterministic recipe identifier (`sha256(domain|host_scope|url_kind|url_template)` prefix).
    pub id: String,
    /// Registrable domain (eTLD+1), folding `http`/`https` and `www.`/`m.` prefixes.
    pub domain: String,
    /// Canonical host scope keeping non-`www`/`m` subdomains distinct (UP12.2).
    pub host_scope: String,
    /// Semantic URL kind this recipe applies to.
    pub url_kind: RecipeUrlKind,
    /// Structural path template (e.g. `/series/{slug}/chapter-{n}` or `*` for domain default).
    pub url_template: String,
    /// Winning pipeline layer (`L1StaticHtml`, `L3EngineApi`, `L8HiddenWebView`, etc.).
    pub winning_layer: AdaptiveLayer,
    /// Observed rendering class (`Img`, `Canvas`, `Mixed`, `Unknown`).
    pub render_kind: RecipeRenderKind,
    /// Neutral canvas/extraction adapter identifier (e.g. `"a1.to_blob"`, `"a3.cors_fetch"`).
    pub adapter_id: Option<String>,
    /// Pure structural extraction rules.
    pub rules: RecipeRules,
    /// Cheap pre-reuse validation probes.
    pub probes: Vec<RecipeProbe>,
    /// Extraction confidence (`0.0..=1.0`).
    pub confidence: f32,
    /// Number of verified samples that confirmed this recipe.
    pub sample_count: u32,
    /// Creation timestamp (Unix seconds).
    pub created_at: i64,
    /// Timestamp of last successful probe/use (Unix seconds).
    pub last_verified_at: i64,
    /// Consecutive failure counter (deleted automatically at [`RECIPE_DELETE_FAILURE_THRESHOLD`]).
    pub consecutive_failures: u32,
    /// `true` when cloned from a DOM-skeleton match (A11): mandatory probe before trusting.
    pub inherited: bool,
    /// Pipeline version that authored or last revalidated this recipe.
    pub pipeline_version: u32,
}

impl Recipe {
    /// Derives a deterministic recipe ID from `(domain, host_scope, url_kind, url_template)`.
    #[must_use]
    pub fn compute_id(
        domain: &str,
        host_scope: &str,
        url_kind: RecipeUrlKind,
        url_template: &str,
    ) -> String {
        let mut h = Sha256::new();
        h.update(domain.as_bytes());
        h.update(b"|");
        h.update(host_scope.as_bytes());
        h.update(b"|");
        h.update(url_kind.as_storage_str().as_bytes());
        h.update(b"|");
        h.update(url_template.trim().as_bytes());
        let digest = h.finalize();
        let mut out = String::with_capacity(32);
        for b in digest.iter().take(16) {
            let _ = write!(&mut out, "{b:02x}");
        }
        out
    }

    /// Constructs a new recipe for `url` and `url_kind` with sanitized structural rules.
    #[must_use]
    pub fn new_for_url(
        url: &Url,
        url_kind: RecipeUrlKind,
        url_template: impl Into<String>,
        winning_layer: AdaptiveLayer,
        rules: RecipeRules,
        now_unix: i64,
    ) -> Self {
        let raw_host = url.host_str().unwrap_or("");
        let host_scope = normalize_host_scope(raw_host);
        let domain = registrable_domain(&host_scope);
        let tmpl = url_template.into();
        let clean_tmpl = if tmpl.trim().is_empty() {
            "*".to_owned()
        } else {
            tmpl.trim().to_owned()
        };
        let id = Self::compute_id(&domain, &host_scope, url_kind, &clean_tmpl);
        Self {
            id,
            domain,
            host_scope,
            url_kind,
            url_template: clean_tmpl,
            winning_layer,
            render_kind: RecipeRenderKind::Img,
            adapter_id: None,
            rules: rules.sanitized(),
            probes: Vec::new(),
            confidence: 0.9,
            sample_count: 1,
            created_at: now_unix,
            last_verified_at: now_unix,
            consecutive_failures: 0,
            inherited: false,
            pipeline_version: PIPELINE_VERSION,
        }
    }

    /// Clones a proven recipe as an `inherited: true` candidate for `target_host` (A11).
    ///
    /// Does not count as verified for `target_host` until a cheap probe passes.
    #[must_use]
    pub fn clone_inherited_candidate(&self, target_host: &str, now_unix: i64) -> Self {
        let host_scope = normalize_host_scope(target_host);
        let domain = registrable_domain(&host_scope);
        let id = Self::compute_id(&domain, &host_scope, self.url_kind, &self.url_template);
        Self {
            id,
            domain,
            host_scope,
            url_kind: self.url_kind,
            url_template: self.url_template.clone(),
            winning_layer: self.winning_layer,
            render_kind: self.render_kind,
            adapter_id: self.adapter_id.clone(),
            rules: self.rules.clone().sanitized(),
            probes: self.probes.clone(),
            confidence: (self.confidence * 0.7).clamp(0.1, 0.8),
            sample_count: 0,
            created_at: now_unix,
            last_verified_at: 0,
            consecutive_failures: 0,
            inherited: true,
            pipeline_version: PIPELINE_VERSION,
        }
    }

    /// Returns `true` when this recipe requires mandatory probe verification before trusting
    /// (inherited candidate or authored by an older `PIPELINE_VERSION`).
    #[must_use]
    pub const fn requires_revalidation(&self) -> bool {
        self.inherited || self.pipeline_version != PIPELINE_VERSION
    }

    /// Encodes `rules` into a compact UTF-8 JSON BLOB for SQLite `recipe.rules_blob`.
    ///
    /// # Errors
    ///
    /// Returns [`ScrapeError::CorruptedData`] if serialization fails.
    pub fn encode_rules_blob(&self) -> Result<Vec<u8>, ScrapeError> {
        serde_json::to_vec(&self.rules.clone().sanitized()).map_err(|e| {
            ScrapeError::CorruptedData {
                detail: format!("failed to encode recipe rules blob: {e}"),
            }
        })
    }

    /// Decodes `rules` from SQLite `recipe.rules_blob`.
    #[must_use]
    pub fn decode_rules_blob(bytes: &[u8]) -> RecipeRules {
        serde_json::from_slice::<RecipeRules>(bytes)
            .map(RecipeRules::sanitized)
            .unwrap_or_default()
    }

    /// Encodes `probes` into a compact UTF-8 JSON BLOB for SQLite `recipe.probes_blob`.
    ///
    /// # Errors
    ///
    /// Returns [`ScrapeError::CorruptedData`] if serialization fails.
    pub fn encode_probes_blob(&self) -> Result<Vec<u8>, ScrapeError> {
        serde_json::to_vec(&self.probes).map_err(|e| ScrapeError::CorruptedData {
            detail: format!("failed to encode recipe probes blob: {e}"),
        })
    }

    /// Decodes `probes` from SQLite `recipe.probes_blob`.
    #[must_use]
    pub fn decode_probes_blob(bytes: &[u8]) -> Vec<RecipeProbe> {
        serde_json::from_slice::<Vec<RecipeProbe>>(bytes).unwrap_or_default()
    }
}

/// Normalizes a hostname for recipe scoping: folds `www.`, `m.`, `mobile.` prefixes and lowercases,
/// while preserving distinct functional subdomains (e.g. `api.site.example` vs `site.example`).
#[must_use]
pub fn normalize_host_scope(raw_host: &str) -> String {
    normalize_host_key(raw_host)
}

/// Derives a structural URL path template from a concrete URL for UP3 / UP12 matching.
///
/// Numeric segments become `{n}`, hex/uuid-like IDs become `{id}`, and trailing slugs after known
/// path prefixes become `{slug}`.
#[must_use]
pub fn derive_url_path_template(url: &Url) -> String {
    let segs: Vec<&str> = url
        .path_segments()
        .map(|it| it.filter(|s| !s.is_empty()).collect())
        .unwrap_or_default();
    if segs.is_empty() {
        return "/".to_owned();
    }
    let mut parts = Vec::with_capacity(segs.len());
    for (idx, seg) in segs.iter().enumerate() {
        if seg.chars().all(|c| c.is_ascii_digit()) {
            parts.push("{n}".to_owned());
        } else if seg.len() >= 16 && seg.chars().all(|c| c.is_ascii_hexdigit() || c == '-') {
            parts.push("{id}".to_owned());
        } else if idx + 1 == segs.len() && seg.contains('-') && seg.len() >= 4 {
            parts.push("{slug}".to_owned());
        } else if seg.to_ascii_lowercase().starts_with("chapter-")
            || seg.to_ascii_lowercase().starts_with("chap-")
            || seg.to_ascii_lowercase().starts_with("ch-")
            || seg.to_ascii_lowercase().starts_with("ep-")
        {
            parts.push("{chapter}".to_owned());
        } else {
            parts.push(seg.to_ascii_lowercase());
        }
    }
    format!("/{}", parts.join("/"))
}

/// Checks whether a stored `url_template` matches a concrete `url` path (UP3).
#[must_use]
pub fn template_matches_url(template: &str, url: &Url) -> bool {
    let t = template.trim();
    if t.is_empty() || t == "*" {
        return true;
    }
    let derived = derive_url_path_template(url);
    if derived == t {
        return true;
    }
    let t_segs: Vec<&str> = t
        .trim_matches('/')
        .split('/')
        .filter(|s| !s.is_empty())
        .collect();
    let u_segs: Vec<&str> = url
        .path_segments()
        .map(|it| it.filter(|s| !s.is_empty()).collect())
        .unwrap_or_default();
    if t_segs.len() != u_segs.len() {
        return false;
    }
    t_segs
        .iter()
        .zip(u_segs.iter())
        .all(|(ts, us)| (ts.starts_with('{') && ts.ends_with('}')) || ts.eq_ignore_ascii_case(us))
}

/// Storage-agnostic persistence contract for hidden [`Recipe`] records (R10, UP12).
#[async_trait]
pub trait RecipeStore: Send + Sync + std::fmt::Debug {
    /// Looks up the highest-priority matching recipe using UP3 precedence:
    /// 1. Exact host scope + exact template match
    /// 2. Exact host scope + same `url_kind` domain default (`*`)
    /// 3. Exact host scope + same `url_kind` highest confidence
    ///
    /// `http` and `https` match identically; `www.` and `m.` fold to the same host scope;
    /// distinct subdomains stay isolated.
    ///
    /// # Errors
    ///
    /// Returns [`ScrapeError`] if underlying storage fails.
    async fn lookup_best(
        &self,
        url: &Url,
        url_kind: RecipeUrlKind,
    ) -> Result<Option<Recipe>, ScrapeError>;

    /// Inserts or replaces a [`Recipe`].
    ///
    /// # Errors
    ///
    /// Returns [`ScrapeError`] if persistence fails.
    async fn upsert(&self, recipe: &Recipe) -> Result<(), ScrapeError>;

    /// Marks `recipe_id` verified after a successful probe + extraction, clearing failures and
    /// promoting inherited candidates.
    ///
    /// # Errors
    ///
    /// Returns [`ScrapeError`] if persistence fails.
    async fn record_success(&self, recipe_id: &str, now_unix: i64) -> Result<(), ScrapeError>;

    /// Records a failure on `recipe_id`; deletes ONLY this recipe when `consecutive_failures`
    /// reaches [`RECIPE_DELETE_FAILURE_THRESHOLD`] (2). Returns `true` if deleted.
    ///
    /// # Errors
    ///
    /// Returns [`ScrapeError`] if persistence fails.
    async fn record_failure_and_prune(
        &self,
        recipe_id: &str,
        now_unix: i64,
    ) -> Result<bool, ScrapeError>;

    /// Deletes all recipes for `domain` (registrable domain or host scope).
    ///
    /// # Errors
    ///
    /// Returns [`ScrapeError`] if persistence fails.
    async fn delete_for_domain(&self, domain: &str) -> Result<u64, ScrapeError>;

    /// Deletes all stored recipes (`forget_learned_data(None)`).
    ///
    /// # Errors
    ///
    /// Returns [`ScrapeError`] if persistence fails.
    async fn delete_all(&self) -> Result<u64, ScrapeError>;

    /// Lists all recipes stored for `domain` (internal inspection / tests only).
    ///
    /// # Errors
    ///
    /// Returns [`ScrapeError`] if persistence fails.
    async fn list_for_domain(&self, domain: &str) -> Result<Vec<Recipe>, ScrapeError>;
}

/// Thread-safe in-memory [`RecipeStore`] for offline tests and defaults.
#[derive(Debug, Default)]
pub struct InMemoryRecipeStore {
    recipes: DashMap<String, Recipe>,
}

impl InMemoryRecipeStore {
    /// Creates an empty [`InMemoryRecipeStore`].
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }
}

#[async_trait]
impl RecipeStore for InMemoryRecipeStore {
    async fn lookup_best(
        &self,
        url: &Url,
        url_kind: RecipeUrlKind,
    ) -> Result<Option<Recipe>, ScrapeError> {
        let raw_host = url.host_str().unwrap_or("");
        let target_scope = normalize_host_scope(raw_host);
        let mut best: Option<(u8, Recipe)> = None;

        for entry in &self.recipes {
            let r = entry.value();
            if r.url_kind != url_kind || r.host_scope != target_scope {
                continue;
            }
            let tier = if r.url_template != "*" && template_matches_url(&r.url_template, url) {
                3_u8
            } else if r.url_template == "*" {
                2_u8
            } else {
                1_u8
            };
            let take = match best.as_ref() {
                None => true,
                Some((best_tier, best_r)) => {
                    tier > *best_tier
                        || (tier == *best_tier
                            && (!r.inherited && best_r.inherited
                                || r.confidence > best_r.confidence))
                }
            };
            if take {
                best = Some((tier, r.clone()));
            }
        }
        Ok(best.map(|(_, r)| r))
    }

    async fn upsert(&self, recipe: &Recipe) -> Result<(), ScrapeError> {
        let mut clean = recipe.clone();
        clean.rules = clean.rules.sanitized();
        self.recipes.insert(clean.id.clone(), clean);
        Ok(())
    }

    async fn record_success(&self, recipe_id: &str, now_unix: i64) -> Result<(), ScrapeError> {
        if let Some(mut entry) = self.recipes.get_mut(recipe_id) {
            entry.consecutive_failures = 0;
            entry.inherited = false;
            entry.sample_count = entry.sample_count.saturating_add(1);
            entry.last_verified_at = now_unix;
            entry.pipeline_version = PIPELINE_VERSION;
            entry.confidence = (entry.confidence + 0.05).min(1.0);
        }
        Ok(())
    }

    async fn record_failure_and_prune(
        &self,
        recipe_id: &str,
        _now_unix: i64,
    ) -> Result<bool, ScrapeError> {
        let should_delete = if let Some(mut entry) = self.recipes.get_mut(recipe_id) {
            entry.consecutive_failures = entry.consecutive_failures.saturating_add(1);
            entry.consecutive_failures >= RECIPE_DELETE_FAILURE_THRESHOLD
        } else {
            return Ok(false);
        };
        if should_delete {
            self.recipes.remove(recipe_id);
            return Ok(true);
        }
        Ok(false)
    }

    async fn delete_for_domain(&self, domain: &str) -> Result<u64, ScrapeError> {
        let reg = registrable_domain(domain);
        let scope = normalize_host_scope(domain);
        let before = self.recipes.len();
        self.recipes
            .retain(|_, r| r.domain != reg && r.host_scope != scope);
        let removed = before.saturating_sub(self.recipes.len());
        Ok(u64::try_from(removed).unwrap_or(u64::MAX))
    }

    async fn delete_all(&self) -> Result<u64, ScrapeError> {
        let count = self.recipes.len();
        self.recipes.clear();
        Ok(u64::try_from(count).unwrap_or(u64::MAX))
    }

    async fn list_for_domain(&self, domain: &str) -> Result<Vec<Recipe>, ScrapeError> {
        let reg = registrable_domain(domain);
        let scope = normalize_host_scope(domain);
        Ok(self
            .recipes
            .iter()
            .filter(|e| e.value().domain == reg || e.value().host_scope == scope)
            .map(|e| e.value().clone())
            .collect())
    }
}

/// Evaluates whether a cheap [`RecipeProbe`] passes against an HTML document.
#[must_use]
pub fn evaluate_html_probes(html: &str, probes: &[RecipeProbe]) -> bool {
    if probes.is_empty() {
        return true;
    }
    let doc = scraper::Html::parse_document(html);
    probes.iter().all(|probe| {
        if let Some(ref sel_str) = probe.css_selector {
            scraper::Selector::parse(sel_str)
                .is_ok_and(|sel| doc.select(&sel).count() >= probe.min_matches.max(1))
        } else {
            true
        }
    })
}

/// Evaluates whether a cheap [`RecipeProbe`] passes against a JSON payload.
#[must_use]
pub fn evaluate_json_probes(value: &serde_json::Value, probes: &[RecipeProbe]) -> bool {
    if probes.is_empty() {
        return true;
    }
    probes.iter().all(|probe| {
        if let Some(ref ptr) = probe.json_pointer {
            match value.pointer(ptr) {
                Some(serde_json::Value::Array(arr)) => arr.len() >= probe.min_matches.max(1),
                Some(serde_json::Value::Object(obj)) => obj.len() >= probe.min_matches.max(1),
                Some(_) => probe.min_matches <= 1,
                None => false,
            }
        } else {
            true
        }
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn recipe_store_matches_http_https_and_isolates_subdomains_and_prunes_after_two_fails() {
        let store = InMemoryRecipeStore::new();
        let url_https = Url::parse("https://www.demo.example.org/series/alpha/chapter-1").unwrap();
        let url_http_m = Url::parse("http://m.demo.example.org/series/beta/chapter-2").unwrap();
        let url_sub = Url::parse("https://blog.demo.example.org/series/alpha/chapter-1").unwrap();

        let tmpl = derive_url_path_template(&url_https);
        let recipe = Recipe::new_for_url(
            &url_https,
            RecipeUrlKind::ChapterReader,
            tmpl,
            AdaptiveLayer::L1StaticHtml,
            RecipeRules::default(),
            1000,
        );
        let id = recipe.id.clone();
        store.upsert(&recipe).await.expect("upsert");

        // http + m. matches https + www.
        let hit = store
            .lookup_best(&url_http_m, RecipeUrlKind::ChapterReader)
            .await
            .expect("lookup")
            .expect("http + m. must match https + www.");
        assert_eq!(
            hit.id, id,
            "same recipe returned across http/https and www/m"
        );

        // Distinct subdomain stays isolated!
        assert!(
            store
                .lookup_best(&url_sub, RecipeUrlKind::ChapterReader)
                .await
                .expect("lookup sub")
                .is_none(),
            "non-www/m subdomain must remain isolated"
        );

        // 1st failure keeps recipe; 2nd consecutive failure deletes ONLY this recipe.
        assert!(
            !store
                .record_failure_and_prune(&id, 1010)
                .await
                .expect("fail 1"),
            "1st consecutive failure must not delete recipe yet"
        );
        assert!(
            store
                .lookup_best(&url_https, RecipeUrlKind::ChapterReader)
                .await
                .expect("still present")
                .is_some(),
            "recipe still exists after 1 fail"
        );
        assert!(
            store
                .record_failure_and_prune(&id, 1020)
                .await
                .expect("fail 2"),
            "2nd consecutive failure must prune recipe"
        );
        assert!(
            store
                .lookup_best(&url_https, RecipeUrlKind::ChapterReader)
                .await
                .expect("lookup after prune")
                .is_none(),
            "pruned recipe must be deleted"
        );
    }

    #[test]
    fn signed_url_domain_strips_concrete_image_template_and_secret_headers() {
        let mut headers = BTreeMap::new();
        headers.insert("Cookie".to_owned(), "sid=secret".to_owned());
        headers.insert("Referer".to_owned(), "https://demo.example.org/".to_owned());
        let rules = RecipeRules {
            safe_headers: headers,
            signed_urls: true,
            image_url_template: Some(LearnedImageUrlTemplate {
                prefix_before_chapter: "https://cdn.example.invalid/".to_owned(),
                sep_between_chapter_and_page: "/".to_owned(),
                suffix_after_page: ".jpg".to_owned(),
                page_zero_pad: 3,
                start_index: 1,
                extension: "jpg".to_owned(),
                sample_chapter_key: "ch-1".to_owned(),
                sample_chapter_page_urls: Vec::new(),
                confidence: 1.0,
                consecutive_failures: 0,
            }),
            ..RecipeRules::default()
        }
        .sanitized();
        assert!(
            !rules.safe_headers.contains_key("Cookie"),
            "Cookie header must be stripped"
        );
        assert!(
            rules.image_url_template.is_none(),
            "signed URL domains must not retain concrete image URL template"
        );
    }
}
