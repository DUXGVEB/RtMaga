//! SQLite-backed [`mangacore::ProfileStore`] with a lock-free [`DashMap`] read-through cache
//! for sub-millisecond Tier 0 host and mirror-skeleton lookups.

use std::collections::BTreeMap;
use std::sync::Arc;

use async_trait::async_trait;
use dashmap::DashMap;
use mangacore::{
    AdaptiveLayer, CatalogApiTemplate, DEFAULT_PROFILE_MAX_IN_FLIGHT, LearnedApiTemplates,
    ProfileStore, ProfileStrategy, RefererPolicy, ScrapeError, SiteProfile, SiteSelectors,
    SkeletonRole, compute_cooldown_secs, normalize_host_key, sanitize_safe_headers,
};
use sqlx::FromRow;

use crate::repo::Database;

#[derive(Debug, Clone, FromRow)]
struct SiteProfileRow {
    host: String,
    dom_skeleton_hash: Option<String>,
    detail_skeleton_hash: Option<String>,
    chapter_skeleton_hash: Option<String>,
    inherited_from_host: Option<String>,
    strategy: String,
    selectors_json: String,
    lazy_attrs_json: String,
    headers_json: String,
    referer_policy: String,
    custom_referer: Option<String>,
    api_template: Option<String>,
    search_url_template: Option<String>,
    catalog_api_template: Option<String>,
    confidence: f64,
    max_in_flight: i64,
    stale: i64,
    stale_reason: Option<String>,
    relearn_attempts: i64,
    last_relearn_at: Option<i64>,
    cooldown_until: i64,
    consecutive_failures: i64,
    last_http_status: Option<i64>,
    created_at: i64,
    updated_at: i64,
    last_used_at: i64,
    winning_layer: Option<String>,
    image_url_template_json: Option<String>,
    has_signed_urls: i64,
    preferred_encoding: Option<String>,
    accept_language: Option<String>,
    baseline_json: Option<String>,
}

impl From<SiteProfileRow> for SiteProfile {
    fn from(row: SiteProfileRow) -> Self {
        let selectors = serde_json::from_str::<SiteSelectors>(&row.selectors_json)
            .unwrap_or_else(|_| SiteSelectors::default());
        let lazy_attrs =
            serde_json::from_str::<Vec<String>>(&row.lazy_attrs_json).unwrap_or_default();
        let headers_raw =
            serde_json::from_str::<BTreeMap<String, String>>(&row.headers_json).unwrap_or_default();
        let headers = sanitize_safe_headers(&headers_raw);
        let api_template = row
            .api_template
            .as_deref()
            .and_then(|s| serde_json::from_str::<LearnedApiTemplates>(s).ok());
        let catalog_api_template = row
            .catalog_api_template
            .as_deref()
            .and_then(|s| serde_json::from_str::<CatalogApiTemplate>(s).ok());
        #[expect(
            clippy::as_conversions,
            clippy::cast_possible_truncation,
            reason = "confidence is clamped to 0.0..=1.0 before f64 -> f32 narrowing"
        )]
        let confidence = row.confidence.clamp(0.0, 1.0) as f32;

        Self {
            host: normalize_host_key(&row.host),
            dom_skeleton_hash: row.dom_skeleton_hash,
            detail_skeleton_hash: row.detail_skeleton_hash,
            chapter_skeleton_hash: row.chapter_skeleton_hash,
            inherited_from_host: row.inherited_from_host,
            strategy: ProfileStrategy::from_storage_str(&row.strategy),
            selectors,
            lazy_attrs,
            headers,
            referer_policy: RefererPolicy::from_storage_str(&row.referer_policy),
            custom_referer: row.custom_referer,
            api_template,
            search_url_template: row.search_url_template,
            catalog_api_template,
            confidence,
            max_in_flight: u32::try_from(row.max_in_flight)
                .unwrap_or(DEFAULT_PROFILE_MAX_IN_FLIGHT)
                .max(1),
            stale: row.stale != 0,
            stale_reason: row.stale_reason,
            relearn_attempts: u32::try_from(row.relearn_attempts).unwrap_or(0),
            last_relearn_at: row.last_relearn_at,
            cooldown_until: row.cooldown_until,
            consecutive_failures: u32::try_from(row.consecutive_failures).unwrap_or(0),
            last_http_status: row.last_http_status.and_then(|s| u16::try_from(s).ok()),
            created_at: row.created_at,
            updated_at: row.updated_at,
            last_used_at: row.last_used_at,
            winning_layer: row
                .winning_layer
                .as_deref()
                .and_then(AdaptiveLayer::from_storage_str),
            image_url_template: row
                .image_url_template_json
                .as_deref()
                .and_then(|s| serde_json::from_str(s).ok()),
            has_signed_urls: row.has_signed_urls != 0,
            preferred_encoding: row.preferred_encoding,
            accept_language: row.accept_language,
            baseline: row
                .baseline_json
                .as_deref()
                .and_then(|s| serde_json::from_str(s).ok()),
        }
    }
}

/// Persistent SQLite [`ProfileStore`] wrapped with an in-memory read-through host cache.
#[derive(Debug, Clone)]
pub(crate) struct SqliteProfileStore {
    db: Database,
    cache: Arc<DashMap<String, SiteProfile>>,
    write_lock: Arc<tokio::sync::Mutex<()>>,
}

impl SqliteProfileStore {
    /// Creates a new [`SqliteProfileStore`] over `db`.
    pub(crate) fn new(db: Database) -> Self {
        Self {
            db,
            cache: Arc::new(DashMap::new()),
            write_lock: Arc::new(tokio::sync::Mutex::new(())),
        }
    }

    /// Preloads recently used profiles from SQLite into the lock-free cache at startup so hot
    /// synchronous paths (e.g. `img://` concurrency caps and headers) observe learned profiles
    /// immediately on cold boot.
    pub(crate) async fn warm_cache(&self) {
        let Ok(rows) = sqlx::query_as::<_, SiteProfileRow>(
            "SELECT host, dom_skeleton_hash, detail_skeleton_hash, chapter_skeleton_hash,
                    inherited_from_host, strategy, selectors_json, lazy_attrs_json, headers_json,
                    referer_policy, custom_referer, api_template, search_url_template,
                    catalog_api_template, confidence, max_in_flight, stale, stale_reason,
                    relearn_attempts, last_relearn_at, cooldown_until, consecutive_failures,
                    last_http_status, created_at, updated_at, last_used_at, winning_layer, image_url_template_json, has_signed_urls, preferred_encoding, accept_language, baseline_json
             FROM site_profiles
             ORDER BY last_used_at DESC
             LIMIT 500",
        )
        .fetch_all(self.db.pool())
        .await
        else {
            return;
        };
        for row in rows {
            let p = SiteProfile::from(row);
            self.cache.insert(p.host.clone(), p);
        }
    }

    /// Synchronous lock-free lookup used on hot paths (e.g. `img://` proxy header/concurrency hints).
    pub(crate) fn get_cached_sync(&self, host: &str) -> Option<SiteProfile> {
        let key = normalize_host_key(host);
        self.cache.get(&key).map(|e| e.value().clone())
    }
}

fn db_err_to_scrape(err: &sqlx::Error) -> ScrapeError {
    ScrapeError::CorruptedData {
        detail: format!("site_profiles sqlite error: {err}"),
    }
}

#[async_trait]
impl ProfileStore for SqliteProfileStore {
    async fn get_by_host(&self, host: &str) -> Result<Option<SiteProfile>, ScrapeError> {
        let key = normalize_host_key(host);
        if let Some(hit) = self.cache.get(&key) {
            return Ok(Some(hit.value().clone()));
        }

        let row = sqlx::query_as::<_, SiteProfileRow>(
            "SELECT host, dom_skeleton_hash, detail_skeleton_hash, chapter_skeleton_hash,
                    inherited_from_host, strategy, selectors_json, lazy_attrs_json, headers_json,
                    referer_policy, custom_referer, api_template, search_url_template,
                    catalog_api_template, confidence, max_in_flight, stale, stale_reason,
                    relearn_attempts, last_relearn_at, cooldown_until, consecutive_failures,
                    last_http_status, created_at, updated_at, last_used_at, winning_layer, image_url_template_json, has_signed_urls, preferred_encoding, accept_language, baseline_json
             FROM site_profiles
             WHERE host = ?
             LIMIT 1",
        )
        .bind(&key)
        .fetch_optional(self.db.pool())
        .await
        .map_err(|e| db_err_to_scrape(&e))?;

        let profile = row.map(SiteProfile::from);
        if let Some(ref p) = profile {
            self.cache.insert(key, p.clone());
        }
        Ok(profile)
    }

    async fn find_by_skeleton_hash(
        &self,
        skeleton_hash: &str,
        role: SkeletonRole,
    ) -> Result<Option<SiteProfile>, ScrapeError> {
        let hash = skeleton_hash.trim();
        if hash.is_empty() {
            return Ok(None);
        }

        let query = match role {
            SkeletonRole::Detail => {
                "SELECT host, dom_skeleton_hash, detail_skeleton_hash, chapter_skeleton_hash,
                        inherited_from_host, strategy, selectors_json, lazy_attrs_json, headers_json,
                        referer_policy, custom_referer, api_template, search_url_template,
                        catalog_api_template, confidence, max_in_flight, stale, stale_reason,
                        relearn_attempts, last_relearn_at, cooldown_until, consecutive_failures,
                        last_http_status, created_at, updated_at, last_used_at, winning_layer, image_url_template_json, has_signed_urls, preferred_encoding, accept_language, baseline_json
                 FROM site_profiles
                 WHERE stale = 0 AND (detail_skeleton_hash = ? OR dom_skeleton_hash = ?)
                 ORDER BY confidence DESC, updated_at DESC
                 LIMIT 1"
            }
            SkeletonRole::Chapter => {
                "SELECT host, dom_skeleton_hash, detail_skeleton_hash, chapter_skeleton_hash,
                        inherited_from_host, strategy, selectors_json, lazy_attrs_json, headers_json,
                        referer_policy, custom_referer, api_template, search_url_template,
                        catalog_api_template, confidence, max_in_flight, stale, stale_reason,
                        relearn_attempts, last_relearn_at, cooldown_until, consecutive_failures,
                        last_http_status, created_at, updated_at, last_used_at, winning_layer, image_url_template_json, has_signed_urls, preferred_encoding, accept_language, baseline_json
                 FROM site_profiles
                 WHERE stale = 0 AND (chapter_skeleton_hash = ? OR dom_skeleton_hash = ?)
                 ORDER BY confidence DESC, updated_at DESC
                 LIMIT 1"
            }
            SkeletonRole::Catalog | _ => {
                "SELECT host, dom_skeleton_hash, detail_skeleton_hash, chapter_skeleton_hash,
                        inherited_from_host, strategy, selectors_json, lazy_attrs_json, headers_json,
                        referer_policy, custom_referer, api_template, search_url_template,
                        catalog_api_template, confidence, max_in_flight, stale, stale_reason,
                        relearn_attempts, last_relearn_at, cooldown_until, consecutive_failures,
                        last_http_status, created_at, updated_at, last_used_at, winning_layer, image_url_template_json, has_signed_urls, preferred_encoding, accept_language, baseline_json
                 FROM site_profiles
                 WHERE stale = 0 AND (dom_skeleton_hash = ? OR detail_skeleton_hash = ?)
                 ORDER BY confidence DESC, updated_at DESC
                 LIMIT 1"
            }
        };

        let row = sqlx::query_as::<_, SiteProfileRow>(query)
            .bind(hash)
            .bind(hash)
            .fetch_optional(self.db.pool())
            .await
            .map_err(|e| db_err_to_scrape(&e))?;

        Ok(row.map(SiteProfile::from))
    }

    #[expect(
        clippy::too_many_lines,
        reason = "SQLite upsert binding adaptive layer, URL template, and encoding columns"
    )]
    async fn upsert(&self, profile: &SiteProfile) -> Result<(), ScrapeError> {
        let mut clean = profile.clone();
        clean.host = normalize_host_key(&clean.host);
        clean.headers = sanitize_safe_headers(&clean.headers);

        let selectors_json =
            serde_json::to_string(&clean.selectors).unwrap_or_else(|_| "{}".to_owned());
        let lazy_attrs_json =
            serde_json::to_string(&clean.lazy_attrs).unwrap_or_else(|_| "[]".to_owned());
        let headers_json =
            serde_json::to_string(&clean.headers).unwrap_or_else(|_| "{}".to_owned());
        let api_template = clean
            .api_template
            .as_ref()
            .and_then(|v| serde_json::to_string(v).ok());
        let catalog_api_template = clean
            .catalog_api_template
            .as_ref()
            .and_then(|v| serde_json::to_string(v).ok());
        let image_url_template_json = clean
            .image_url_template
            .as_ref()
            .and_then(|v| serde_json::to_string(v).ok());
        let winning_layer_str = clean.winning_layer.map(AdaptiveLayer::as_str);
        let baseline_json = clean
            .baseline
            .as_ref()
            .and_then(|v| serde_json::to_string(v).ok());

        let row = sqlx::query_as::<_, SiteProfileRow>(
            "INSERT INTO site_profiles (
                host, dom_skeleton_hash, detail_skeleton_hash, chapter_skeleton_hash,
                inherited_from_host, strategy, selectors_json, lazy_attrs_json, headers_json,
                referer_policy, custom_referer, api_template, search_url_template,
                catalog_api_template, confidence, max_in_flight, stale, stale_reason,
                relearn_attempts, last_relearn_at, cooldown_until, consecutive_failures,
                last_http_status, created_at, updated_at, last_used_at, winning_layer, image_url_template_json, has_signed_urls, preferred_encoding, accept_language, baseline_json
            ) VALUES (
                ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?,
                ?, ?, ?, ?, ?, ?
            )
            ON CONFLICT(host) DO UPDATE SET
                dom_skeleton_hash     = COALESCE(excluded.dom_skeleton_hash, site_profiles.dom_skeleton_hash),
                detail_skeleton_hash  = COALESCE(excluded.detail_skeleton_hash, site_profiles.detail_skeleton_hash),
                chapter_skeleton_hash = COALESCE(excluded.chapter_skeleton_hash, site_profiles.chapter_skeleton_hash),
                inherited_from_host   = COALESCE(excluded.inherited_from_host, site_profiles.inherited_from_host),
                strategy              = excluded.strategy,
                selectors_json        = excluded.selectors_json,
                lazy_attrs_json       = excluded.lazy_attrs_json,
                headers_json          = excluded.headers_json,
                referer_policy        = excluded.referer_policy,
                custom_referer        = excluded.custom_referer,
                api_template          = COALESCE(excluded.api_template, site_profiles.api_template),
                search_url_template   = COALESCE(excluded.search_url_template, site_profiles.search_url_template),
                catalog_api_template  = COALESCE(excluded.catalog_api_template, site_profiles.catalog_api_template),
                confidence            = excluded.confidence,
                max_in_flight         = excluded.max_in_flight,
                stale                 = excluded.stale,
                stale_reason          = excluded.stale_reason,
                relearn_attempts      = excluded.relearn_attempts,
                last_relearn_at       = excluded.last_relearn_at,
                cooldown_until        = excluded.cooldown_until,
                consecutive_failures  = excluded.consecutive_failures,
                last_http_status      = excluded.last_http_status,
                updated_at            = excluded.updated_at,
                last_used_at          = excluded.last_used_at,
                winning_layer         = COALESCE(excluded.winning_layer, site_profiles.winning_layer),
                image_url_template_json = COALESCE(excluded.image_url_template_json, site_profiles.image_url_template_json),
                has_signed_urls       = excluded.has_signed_urls,
                preferred_encoding    = COALESCE(excluded.preferred_encoding, site_profiles.preferred_encoding),
                accept_language       = COALESCE(excluded.accept_language, site_profiles.accept_language),
                baseline_json         = COALESCE(excluded.baseline_json, site_profiles.baseline_json)
            RETURNING host, dom_skeleton_hash, detail_skeleton_hash, chapter_skeleton_hash,
                      inherited_from_host, strategy, selectors_json, lazy_attrs_json, headers_json,
                      referer_policy, custom_referer, api_template, search_url_template,
                      catalog_api_template, confidence, max_in_flight, stale, stale_reason,
                      relearn_attempts, last_relearn_at, cooldown_until, consecutive_failures,
                      last_http_status, created_at, updated_at, last_used_at, winning_layer, image_url_template_json, has_signed_urls, preferred_encoding, accept_language, baseline_json",
        )
        .bind(&clean.host)
        .bind(&clean.dom_skeleton_hash)
        .bind(&clean.detail_skeleton_hash)
        .bind(&clean.chapter_skeleton_hash)
        .bind(&clean.inherited_from_host)
        .bind(clean.strategy.as_str())
        .bind(&selectors_json)
        .bind(&lazy_attrs_json)
        .bind(&headers_json)
        .bind(clean.referer_policy.as_str())
        .bind(&clean.custom_referer)
        .bind(&api_template)
        .bind(&clean.search_url_template)
        .bind(&catalog_api_template)
        .bind(f64::from(clean.confidence.clamp(0.0, 1.0)))
        .bind(i64::from(clean.max_in_flight.max(1)))
        .bind(i64::from(clean.stale))
        .bind(&clean.stale_reason)
        .bind(i64::from(clean.relearn_attempts))
        .bind(clean.last_relearn_at)
        .bind(clean.cooldown_until)
        .bind(i64::from(clean.consecutive_failures))
        .bind(clean.last_http_status.map(i64::from))
        .bind(clean.created_at)
        .bind(clean.updated_at)
        .bind(clean.last_used_at)
        .bind(winning_layer_str)
        .bind(&image_url_template_json)
        .bind(i64::from(clean.has_signed_urls))
        .bind(&clean.preferred_encoding)
        .bind(&clean.accept_language)
        .bind(&baseline_json)
        .fetch_one(self.db.pool())
        .await
        .map_err(|e| db_err_to_scrape(&e))?;

        let merged = SiteProfile::from(row);
        self.cache.insert(merged.host.clone(), merged);
        Ok(())
    }

    async fn mark_stale(&self, host: &str, reason: &str, now_unix: i64) -> Result<(), ScrapeError> {
        let key = normalize_host_key(host);
        sqlx::query(
            "UPDATE site_profiles
             SET stale = 1, stale_reason = ?, updated_at = ?
             WHERE host = ?",
        )
        .bind(reason)
        .bind(now_unix)
        .bind(&key)
        .execute(self.db.pool())
        .await
        .map_err(|e| db_err_to_scrape(&e))?;

        if let Some(mut entry) = self.cache.get_mut(&key) {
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
        let _guard = self.write_lock.lock().await;
        let key = normalize_host_key(host);
        let mut profile = self
            .get_by_host(&key)
            .await?
            .unwrap_or_else(|| SiteProfile::new(&key, now_unix));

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

        self.upsert(&profile).await?;
        Ok(profile.cooldown_until)
    }

    async fn touch_used(&self, host: &str, now_unix: i64) {
        let key = normalize_host_key(host);
        let reset_cooldown = self
            .cache
            .get(&key)
            .is_some_and(|e| e.cooldown_until > 0 && now_unix >= e.cooldown_until);
        if reset_cooldown {
            let _ = sqlx::query(
                "UPDATE site_profiles
                 SET last_used_at = ?, cooldown_until = 0, relearn_attempts = 0
                 WHERE host = ?",
            )
            .bind(now_unix)
            .bind(&key)
            .execute(self.db.pool())
            .await;
            if let Some(mut entry) = self.cache.get_mut(&key) {
                entry.last_used_at = now_unix;
                entry.cooldown_until = 0;
                entry.relearn_attempts = 0;
            }
        } else {
            let _ = sqlx::query("UPDATE site_profiles SET last_used_at = ? WHERE host = ?")
                .bind(now_unix)
                .bind(&key)
                .execute(self.db.pool())
                .await;
            if let Some(mut entry) = self.cache.get_mut(&key) {
                entry.last_used_at = now_unix;
            }
        }
    }

    async fn delete_host(&self, host: &str) -> Result<(), ScrapeError> {
        let key = normalize_host_key(host);
        sqlx::query("DELETE FROM site_profiles WHERE host = ?")
            .bind(&key)
            .execute(self.db.pool())
            .await
            .map_err(|e| db_err_to_scrape(&e))?;
        self.cache.remove(&key);
        Ok(())
    }

    async fn delete_all(&self) -> Result<(), ScrapeError> {
        sqlx::query("DELETE FROM site_profiles")
            .execute(self.db.pool())
            .await
            .map_err(|e| db_err_to_scrape(&e))?;
        self.cache.clear();
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use mangacore::SiteSelectors;

    #[tokio::test]
    async fn sqlite_profile_store_persists_and_inherits_by_dom_skeleton_hash() {
        let db = Database::open_in_memory()
            .await
            .expect("in-memory sqlite migration 0013 must succeed");
        let store = SqliteProfileStore::new(db);

        let mut p = SiteProfile::new("alpha.example", 1_000);
        p.dom_skeleton_hash = Some("deadbeef00112233445566778899aabb".to_owned());
        p.chapter_skeleton_hash = Some("deadbeef00112233445566778899aabb".to_owned());
        p.confidence = 0.92;
        p.selectors = SiteSelectors {
            chapter_image_container: Some(".reading-content".to_owned()),
            chapter_image_item: Some(".reading-content img".to_owned()),
            ..SiteSelectors::default()
        };
        store.upsert(&p).await.expect("upsert site_profile");

        let loaded = store
            .get_by_host("www.alpha.example")
            .await
            .expect("lookup by host")
            .expect("profile exists");
        assert_eq!(
            loaded.selectors.chapter_image_container.as_deref(),
            Some(".reading-content"),
            "selectors must round-trip through SQLite"
        );

        let inherited = store
            .find_by_skeleton_hash("deadbeef00112233445566778899aabb", SkeletonRole::Chapter)
            .await
            .expect("skeleton lookup")
            .expect("mirror skeleton must match");
        assert_eq!(
            inherited.host, "alpha.example",
            "skeleton match must locate original host profile"
        );

        store
            .mark_stale("alpha.example", "empty_200", 1_010)
            .await
            .expect("mark stale");
        let after_stale = store
            .find_by_skeleton_hash("deadbeef00112233445566778899aabb", SkeletonRole::Chapter)
            .await
            .expect("skeleton lookup after stale");
        assert!(
            after_stale.is_none(),
            "stale profiles must not be inherited by mirrors"
        );
    }

    #[tokio::test]
    async fn upsert_preserves_coalesced_fields_in_cache_and_warm_cache_hydrates_cold_store() {
        let db = Database::open_in_memory()
            .await
            .expect("in-memory sqlite migration must succeed");
        let store = SqliteProfileStore::new(db.clone());

        let mut initial = SiteProfile::new("merge.example", 1_000);
        initial.dom_skeleton_hash = Some("aa11bb22cc33dd44ee55ff6677889900".to_owned());
        initial.search_url_template = Some("https://merge.example/search?q={query}".to_owned());
        store.upsert(&initial).await.expect("initial upsert");

        // Second upsert omits dom_skeleton_hash & search_url_template: SQLite COALESCE preserves
        // them, and RETURNING must keep DashMap cache 100% consistent with SQLite.
        let mut partial = SiteProfile::new("merge.example", 1_050);
        partial.chapter_skeleton_hash = Some("11223344556677889900aabbccddeeff".to_owned());
        store.upsert(&partial).await.expect("partial upsert");

        let cached = store
            .get_cached_sync("merge.example")
            .expect("cached profile must exist");
        assert_eq!(
            cached.dom_skeleton_hash.as_deref(),
            Some("aa11bb22cc33dd44ee55ff6677889900"),
            "DashMap cache must retain COALESCE-preserved dom_skeleton_hash"
        );
        assert_eq!(
            cached.search_url_template.as_deref(),
            Some("https://merge.example/search?q={query}"),
            "DashMap cache must retain COALESCE-preserved search_url_template"
        );

        // Cold store over same DB: warm_cache() must populate get_cached_sync immediately.
        let cold_store = SqliteProfileStore::new(db);
        assert!(
            cold_store.get_cached_sync("merge.example").is_none(),
            "fresh store starts with empty DashMap before warm_cache"
        );
        cold_store.warm_cache().await;
        assert!(
            cold_store.get_cached_sync("merge.example").is_some(),
            "warm_cache must hydrate get_cached_sync on cold boot"
        );

        // Concurrent 429 failure increments must serialize without lost updates.
        let (r1, r2) = tokio::join!(
            cold_store.record_failure_cooldown("merge.example", Some(429), Some(10), false, 2_000),
            cold_store.record_failure_cooldown("merge.example", Some(429), Some(10), false, 2_000),
        );
        assert!(
            r1.is_ok() && r2.is_ok(),
            "both failure updates must succeed"
        );
        let after = cold_store
            .get_by_host("merge.example")
            .await
            .expect("lookup")
            .expect("profile exists");
        assert_eq!(
            after.consecutive_failures, 2,
            "concurrent record_failure_cooldown calls must not lose failure increments"
        );
    }
}
