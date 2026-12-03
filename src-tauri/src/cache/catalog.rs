//! Short-lived in-memory cache of resolved [`crate::services::library::CatalogPageView`] pages
//! so back/forward pagination, filter toggles, and next-page prefetches render instantaneously.

use std::time::Duration;

use mangacore::CatalogFilterQuery;
use moka::future::Cache;

use crate::services::library::CatalogPageView;

const CATALOG_CACHE_MAX_ENTRIES: u64 = 96;
const CATALOG_CACHE_TTL: Duration = Duration::from_mins(12);

/// Concurrent TTL cache for catalog/search pages keyed by canonical request signature.
#[derive(Debug, Clone)]
pub(crate) struct CatalogCache {
    inner: Cache<String, CatalogPageView>,
}

impl Default for CatalogCache {
    fn default() -> Self {
        Self::new()
    }
}

impl CatalogCache {
    /// Creates a catalog page cache with a 12-minute TTL and 96-page capacity.
    pub(crate) fn new() -> Self {
        Self {
            inner: Cache::builder()
                .max_capacity(CATALOG_CACHE_MAX_ENTRIES)
                .time_to_live(CATALOG_CACHE_TTL)
                .build(),
        }
    }

    /// Builds a canonical cache key for a saved-source catalog/filter query so filtered and
    /// unfiltered pages never collide and equivalent tag orderings share one entry.
    pub(crate) fn source_key(source_id: i64, page: u32, filters: &CatalogFilterQuery) -> String {
        let target_page = page.max(1);
        let sig = filters.canonical_cache_key();
        format!("src:{source_id}|p:{target_page}|f:{sig}")
    }

    /// Builds a canonical cache key for a direct catalog URL request.
    pub(crate) fn url_key(url: &str, page: u32, filters: &CatalogFilterQuery) -> String {
        let target_page = page.max(1);
        let sig = filters.canonical_cache_key();
        format!("url:{url}|p:{target_page}|f:{sig}")
    }

    /// Returns a cached [`CatalogPageView`] if present and not expired.
    pub(crate) async fn get(&self, key: &str) -> Option<CatalogPageView> {
        self.inner.get(key).await
    }

    /// Stores a resolved [`CatalogPageView`] in the RAM cache.
    pub(crate) async fn insert(&self, key: String, page: CatalogPageView) {
        self.inner.insert(key, page).await;
    }

    /// Invalidates all cached catalog pages.
    pub(crate) fn invalidate_all(&self) {
        self.inner.invalidate_all();
    }
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeMap;

    use mangacore::{CatalogFilterQuery, SiteFilterSchema, UpdatedWithinFilter, UrlKind};

    use super::CatalogCache;
    use crate::services::library::{CatalogPageView, PaginationView};

    fn sample_page(title: &str, url: &str) -> CatalogPageView {
        CatalogPageView {
            url: url.to_owned(),
            site: "demo".to_owned(),
            site_name: "Demo".to_owned(),
            title: title.to_owned(),
            url_kind: UrlKind::CatalogPage,
            query: None,
            search_url_template: None,
            entries: Vec::new(),
            categories: Vec::new(),
            pagination: PaginationView {
                current_page: 1,
                total_pages: None,
                prev_url: None,
                next_url: None,
                page_url_template: None,
            },
            filter_schema: SiteFilterSchema::default(),
            source_id: Some(7),
        }
    }

    #[tokio::test]
    async fn catalog_cache_keys_isolate_tags_filters_and_coalesce_tag_order() {
        let cache = CatalogCache::new();
        let unfiltered = CatalogFilterQuery::default();
        let action_comedy = CatalogFilterQuery {
            include_tags: vec!["action".to_owned(), "comedy".to_owned()],
            ..CatalogFilterQuery::default()
        };
        let comedy_action = CatalogFilterQuery {
            include_tags: vec!["Comedy".to_owned(), "action".to_owned()],
            ..CatalogFilterQuery::default()
        };
        let exclude_horror = CatalogFilterQuery {
            include_tags: vec!["action".to_owned(), "comedy".to_owned()],
            exclude_tags: vec!["horror".to_owned()],
            ..CatalogFilterQuery::default()
        };
        let mut extra = BTreeMap::new();
        extra.insert("status".to_owned(), vec!["0".to_owned()]);
        let with_status = CatalogFilterQuery {
            updated_within: UpdatedWithinFilter::Days7,
            extra,
            ..CatalogFilterQuery::default()
        };

        let k_unfiltered = CatalogCache::source_key(7, 1, &unfiltered);
        let k_ac = CatalogCache::source_key(7, 1, &action_comedy);
        let k_ca = CatalogCache::source_key(7, 1, &comedy_action);
        let k_exc = CatalogCache::source_key(7, 1, &exclude_horror);
        let k_status = CatalogCache::source_key(7, 1, &with_status);

        assert_eq!(
            k_ac, k_ca,
            "equivalent tag sets must coalesce to one cache key"
        );
        assert_ne!(
            k_unfiltered, k_ac,
            "unfiltered and filtered keys must never collide"
        );
        assert_ne!(
            k_ac, k_exc,
            "exclude_tags must produce a distinct cache key"
        );
        assert_ne!(
            k_unfiltered, k_status,
            "status and updated_within must produce distinct keys"
        );

        cache
            .insert(
                k_unfiltered.clone(),
                sample_page("Unfiltered", "https://demo.example/"),
            )
            .await;
        cache
            .insert(
                k_ac.clone(),
                sample_page(
                    "Action+Comedy",
                    "https://demo.example/?category=action,comedy",
                ),
            )
            .await;

        assert_eq!(
            cache.get(&k_unfiltered).await.map(|p| p.title),
            Some("Unfiltered".to_owned())
        );
        assert_eq!(
            cache.get(&k_ca).await.map(|p| p.title),
            Some("Action+Comedy".to_owned())
        );
        assert!(cache.get(&k_exc).await.is_none());
    }
}
