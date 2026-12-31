pub mod adapters;
pub(crate) mod adapters_extra;
pub mod cache;
pub mod client;
pub mod config;
pub mod rate_limit;
pub mod router;

use std::collections::BTreeMap;
use std::sync::Arc;

use reqwest::Client;
use thiserror::Error;

use crate::http::CancellationToken;
use crate::pipeline::api_source::adapters::{
    ApiAdapterContext, adapter_for_kind, execute_discovery_recipe_chapter,
};
use crate::pipeline::api_source::cache::ApiSourceCache;
use crate::pipeline::api_source::client::ApiRetryTiming;
use crate::pipeline::api_source::config::{ApiSourceRegistry, load_api_sources_from_str};
use crate::pipeline::api_source::rate_limit::ApiRateLimiter;
use crate::pipeline::api_source::router::{ApiContentKind, RoutedApiTarget, route_api_url};
use crate::profile::LearnedApiTemplates;
use crate::url_manga::meta::{FoundChapter, SeriesInfo};

pub use adapters::ApiSourceAdapter;
pub use cache::ApiSourceCache as ApiCache;
pub use client::{API_USER_AGENT, MAX_RATE_LIMIT_RETRIES, parse_retry_after_secs};
pub use config::{
    API_SOURCES_SCHEMA_VERSION, ApiAdapterExtra, ApiAdapterKind, ApiAuthConfig, ApiCacheTtls,
    ApiPathPatterns, DEFAULT_CHAPTER_LIST_TTL_SECS, DEFAULT_METADATA_TTL_SECS,
    DEFAULT_PAGE_SERVER_TTL_SECS, LocalHostPolicy, MAX_PAGE_SERVER_TTL_SECS, RateLimitRule,
    RawApiSourceEntry, ValidatedApiSource, normalize_api_host,
};
pub use rate_limit::ApiRateLimiter as ApiQueueLimiter;
pub use router::{ParsedApiUrl, route_api_url as match_api_url};

#[derive(Debug, Clone, PartialEq)]
pub struct ApiChapterRef {
    pub id: String,
    pub url: String,
    pub title: String,
    pub chapter_num: Option<f64>,
    pub external_url: Option<String>,
    pub page_count: Option<usize>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct ApiSeriesResult {
    pub canonical_url: String,
    pub title: String,
    pub synopsis: String,
    pub tags: Vec<String>,
    pub alt_titles: Vec<String>,
    pub cover_url: Option<String>,
    pub chapters: Vec<ApiChapterRef>,
    pub metadata_only: bool,
    pub notice: Option<String>,
}

impl ApiSeriesResult {
    #[must_use]
    pub fn into_series_info(self, start_chapter_url: Option<String>) -> SeriesInfo {
        let found_chapters = self
            .chapters
            .into_iter()
            .map(|c| FoundChapter {
                url: c.url,
                display_name: c.title,
                chapter_num: c.chapter_num,
            })
            .collect();
        SeriesInfo {
            url: self.canonical_url,
            series_title: self.title,
            tags: self.tags,
            synopsis: self.synopsis,
            display_name: Vec::new(),
            alt_titles_list: self.alt_titles,
            cover_data: None,
            cover_image_url: self.cover_url,
            found_chapters,
            start_chapter_url,
            metadata_missing: false,
            used_webview: false,
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct ApiChapterResult {
    pub chapter_url: String,
    pub chapter_num: Option<f64>,
    pub title: String,
    pub prev_url: Option<String>,
    pub next_url: Option<String>,
    pub page_urls: Vec<String>,
    pub page_headers: BTreeMap<String, String>,
    pub series_url: Option<String>,
    pub series_id: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Error)]
#[non_exhaustive]
pub enum ApiSourceError {
    #[error("API_RATE_LIMITED: host rate limit exceeded after {attempts} attempts")]
    RateLimited {
        host: String,
        retry_after_secs: Option<u64>,
        attempts: u8,
    },
    #[error("API_UNAUTHORIZED: authentication required for API source")]
    Unauthorized { host: String },
    #[error("API_FORBIDDEN: access forbidden by API source")]
    Forbidden { host: String },
    #[error("API_NOT_FOUND: requested item was not found")]
    NotFound { host: String, content_id: String },
    #[error("API_EXTERNAL_CHAPTER: {message}")]
    ExternalOrEmptyChapter {
        external_url: Option<String>,
        message: String,
    },
    #[error("API_FALLBACK_ELIGIBLE: {reason}")]
    FallbackEligible { reason: String },
    #[error("CANCELLED")]
    Cancelled,
}

impl ApiSourceError {
    #[must_use]
    pub const fn blocks_fallback(&self) -> bool {
        matches!(
            self,
            Self::RateLimited { .. }
                | Self::Unauthorized { .. }
                | Self::Forbidden { .. }
                | Self::NotFound { .. }
                | Self::ExternalOrEmptyChapter { .. }
                | Self::Cancelled
        )
    }
}

#[derive(Debug, Clone)]
#[non_exhaustive]
pub enum Layer0SeriesOutcome {
    Matched {
        series: ApiSeriesResult,
        start_chapter_url: Option<String>,
    },
    NoMatch,
    FallbackToChain {
        reason: String,
    },
    TerminalError(ApiSourceError),
}

#[derive(Debug, Clone)]
#[non_exhaustive]
pub enum Layer0ChapterOutcome {
    Matched(ApiChapterResult),
    NoMatch,
    FallbackToChain { reason: String },
    TerminalError(ApiSourceError),
}

#[derive(Debug, Clone)]
pub struct ApiSourceLayer {
    registry: Arc<ApiSourceRegistry>,
    rate_limiter: ApiRateLimiter,
    cache: ApiSourceCache,
    timing: ApiRetryTiming,
}

impl Default for ApiSourceLayer {
    fn default() -> Self {
        Self::new(ApiSourceRegistry::default(), ApiRetryTiming::Production)
    }
}

impl ApiSourceLayer {
    #[must_use]
    pub fn new(registry: ApiSourceRegistry, timing: ApiRetryTiming) -> Self {
        Self {
            registry: Arc::new(registry),
            rate_limiter: ApiRateLimiter::new(),
            cache: ApiSourceCache::default(),
            timing,
        }
    }

    #[must_use]
    pub fn from_json_str(raw: &str, policy: LocalHostPolicy, timing: ApiRetryTiming) -> Self {
        let reg = load_api_sources_from_str(raw, policy);
        Self::new(reg, timing)
    }

    #[must_use]
    pub fn registry(&self) -> &ApiSourceRegistry {
        &self.registry
    }

    #[must_use]
    pub fn cache(&self) -> &ApiSourceCache {
        &self.cache
    }

    pub async fn resolve_series(
        &self,
        client: &Client,
        raw_url: &str,
        saved_recipe: Option<&LearnedApiTemplates>,
        cancel: &CancellationToken,
    ) -> Layer0SeriesOutcome {
        let Some(route) = route_api_url(raw_url, &self.registry, saved_recipe) else {
            return Layer0SeriesOutcome::NoMatch;
        };
        match route {
            RoutedApiTarget::Config { source, parsed } => {
                let adapter = adapter_for_kind(source.adapter_type);
                let ctx = ApiAdapterContext {
                    client,
                    source: &source,
                    rate_limiter: &self.rate_limiter,
                    cache: &self.cache,
                    timing: self.timing,
                    cancel,
                    request_url: &parsed.normalized_url,
                };
                match parsed.content_kind {
                    ApiContentKind::Series => {
                        match adapter
                            .fetch_series(&ctx, &parsed.content_id, parsed.lang.as_deref())
                            .await
                        {
                            Ok(series) => Layer0SeriesOutcome::Matched {
                                series,
                                start_chapter_url: None,
                            },
                            Err(ApiSourceError::FallbackEligible { reason }) => {
                                Layer0SeriesOutcome::FallbackToChain { reason }
                            }
                            Err(err) => Layer0SeriesOutcome::TerminalError(err),
                        }
                    }
                    ApiContentKind::Chapter => {
                        match adapter
                            .fetch_chapter(&ctx, &parsed.content_id, parsed.lang.as_deref())
                            .await
                        {
                            Ok(ch) => {
                                let start = Some(ch.chapter_url.clone());
                                if let Some(ref sid) = ch.series_id {
                                    match adapter
                                        .fetch_series(&ctx, sid, parsed.lang.as_deref())
                                        .await
                                    {
                                        Ok(series) => Layer0SeriesOutcome::Matched {
                                            series,
                                            start_chapter_url: start,
                                        },
                                        Err(ApiSourceError::FallbackEligible { reason }) => {
                                            Layer0SeriesOutcome::FallbackToChain { reason }
                                        }
                                        Err(err) => Layer0SeriesOutcome::TerminalError(err),
                                    }
                                } else {
                                    let single_series = ApiSeriesResult {
                                        canonical_url: ch
                                            .series_url
                                            .unwrap_or_else(|| ch.chapter_url.clone()),
                                        title: ch.title.clone(),
                                        synopsis: String::new(),
                                        tags: Vec::new(),
                                        alt_titles: Vec::new(),
                                        cover_url: ch.page_urls.first().cloned(),
                                        chapters: vec![ApiChapterRef {
                                            id: parsed.content_id,
                                            url: ch.chapter_url,
                                            title: ch.title,
                                            chapter_num: ch.chapter_num,
                                            external_url: None,
                                            page_count: Some(ch.page_urls.len()),
                                        }],
                                        metadata_only: false,
                                        notice: None,
                                    };
                                    Layer0SeriesOutcome::Matched {
                                        series: single_series,
                                        start_chapter_url: start,
                                    }
                                }
                            }
                            Err(ApiSourceError::FallbackEligible { reason }) => {
                                Layer0SeriesOutcome::FallbackToChain { reason }
                            }
                            Err(err) => Layer0SeriesOutcome::TerminalError(err),
                        }
                    }
                }
            }
            RoutedApiTarget::DiscoveryRecipe { .. } => Layer0SeriesOutcome::NoMatch,
        }
    }

    pub async fn resolve_chapter(
        &self,
        client: &Client,
        raw_url: &str,
        saved_recipe: Option<&LearnedApiTemplates>,
        cancel: &CancellationToken,
    ) -> Layer0ChapterOutcome {
        let Some(route) = route_api_url(raw_url, &self.registry, saved_recipe) else {
            return Layer0ChapterOutcome::NoMatch;
        };
        match route {
            RoutedApiTarget::Config { source, parsed } => {
                let adapter = adapter_for_kind(source.adapter_type);
                let ctx = ApiAdapterContext {
                    client,
                    source: &source,
                    rate_limiter: &self.rate_limiter,
                    cache: &self.cache,
                    timing: self.timing,
                    cancel,
                    request_url: &parsed.normalized_url,
                };
                match adapter
                    .fetch_chapter(&ctx, &parsed.content_id, parsed.lang.as_deref())
                    .await
                {
                    Ok(ch) => Layer0ChapterOutcome::Matched(ch),
                    Err(ApiSourceError::FallbackEligible { reason }) => {
                        Layer0ChapterOutcome::FallbackToChain { reason }
                    }
                    Err(err) => Layer0ChapterOutcome::TerminalError(err),
                }
            }
            RoutedApiTarget::DiscoveryRecipe {
                host,
                normalized_url,
                content_kind,
                template,
                ..
            } => {
                if content_kind != ApiContentKind::Chapter {
                    return Layer0ChapterOutcome::NoMatch;
                }
                match execute_discovery_recipe_chapter(
                    client,
                    &template,
                    &normalized_url,
                    &host,
                    cancel,
                )
                .await
                {
                    Ok(ch) => Layer0ChapterOutcome::Matched(ch),
                    Err(ApiSourceError::FallbackEligible { reason }) => {
                        Layer0ChapterOutcome::FallbackToChain { reason }
                    }
                    Err(err) => Layer0ChapterOutcome::TerminalError(err),
                }
            }
        }
    }
}
