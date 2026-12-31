use std::sync::Arc;
use std::time::{Duration, Instant};

use moka::Expiry;
use moka::future::Cache;
use serde_json::Value;

use crate::pipeline::api_source::config::MAX_PAGE_SERVER_TTL_SECS;
use crate::pipeline::api_source::{ApiChapterRef, ApiChapterResult, ApiSeriesResult};

#[derive(Debug, Clone)]
#[non_exhaustive]
pub enum CachedApiValue {
    Series(Arc<ApiSeriesResult>),
    ChapterList(Arc<Vec<ApiChapterRef>>),
    ChapterPages(Arc<ApiChapterResult>),
    RawJson(Arc<Value>),
}

#[derive(Debug, Clone)]
struct CachedApiEntry {
    ttl: Duration,
    value: CachedApiValue,
}

#[derive(Debug, Clone, Copy)]
struct PerEntryExpiry;

impl Expiry<String, CachedApiEntry> for PerEntryExpiry {
    fn expire_after_create(
        &self,
        _key: &String,
        value: &CachedApiEntry,
        _created_at: Instant,
    ) -> Option<Duration> {
        Some(value.ttl)
    }

    fn expire_after_update(
        &self,
        _key: &String,
        value: &CachedApiEntry,
        _updated_at: Instant,
        _duration_until_expiry: Option<Duration>,
    ) -> Option<Duration> {
        Some(value.ttl)
    }
}

#[derive(Debug, Clone)]
pub struct ApiSourceCache {
    inner: Cache<String, CachedApiEntry>,
}

impl Default for ApiSourceCache {
    fn default() -> Self {
        Self::new(512)
    }
}

impl ApiSourceCache {
    #[must_use]
    pub fn new(max_capacity: u64) -> Self {
        let inner = Cache::builder()
            .max_capacity(max_capacity)
            .expire_after(PerEntryExpiry)
            .build();
        Self { inner }
    }

    pub async fn get_series(&self, key: &str) -> Option<ApiSeriesResult> {
        match self.inner.get(key).await?.value {
            CachedApiValue::Series(arc) => Some((*arc).clone()),
            _ => None,
        }
    }

    pub async fn put_series(&self, key: String, value: ApiSeriesResult, ttl_secs: u64) {
        self.inner
            .insert(
                key,
                CachedApiEntry {
                    ttl: Duration::from_secs(ttl_secs.max(1)),
                    value: CachedApiValue::Series(Arc::new(value)),
                },
            )
            .await;
    }

    pub async fn get_chapter_list(&self, key: &str) -> Option<Vec<ApiChapterRef>> {
        match self.inner.get(key).await?.value {
            CachedApiValue::ChapterList(arc) => Some((*arc).clone()),
            _ => None,
        }
    }

    pub async fn put_chapter_list(&self, key: String, value: Vec<ApiChapterRef>, ttl_secs: u64) {
        self.inner
            .insert(
                key,
                CachedApiEntry {
                    ttl: Duration::from_secs(ttl_secs.max(1)),
                    value: CachedApiValue::ChapterList(Arc::new(value)),
                },
            )
            .await;
    }

    pub async fn get_chapter_pages(&self, key: &str) -> Option<ApiChapterResult> {
        match self.inner.get(key).await?.value {
            CachedApiValue::ChapterPages(arc) => Some((*arc).clone()),
            _ => None,
        }
    }

    pub async fn put_chapter_pages(&self, key: String, value: ApiChapterResult, ttl_secs: u64) {
        let bounded = ttl_secs.clamp(1, MAX_PAGE_SERVER_TTL_SECS);
        self.inner
            .insert(
                key,
                CachedApiEntry {
                    ttl: Duration::from_secs(bounded),
                    value: CachedApiValue::ChapterPages(Arc::new(value)),
                },
            )
            .await;
    }

    pub async fn get_raw_json(&self, key: &str) -> Option<Value> {
        match self.inner.get(key).await?.value {
            CachedApiValue::RawJson(arc) => Some((*arc).clone()),
            _ => None,
        }
    }

    pub async fn put_raw_json(&self, key: String, value: Value, ttl_secs: u64) {
        self.inner
            .insert(
                key,
                CachedApiEntry {
                    ttl: Duration::from_secs(ttl_secs.max(1)),
                    value: CachedApiValue::RawJson(Arc::new(value)),
                },
            )
            .await;
    }

    pub async fn invalidate_all(&self) {
        self.inner.invalidate_all();
        self.inner.run_pending_tasks().await;
    }
}
