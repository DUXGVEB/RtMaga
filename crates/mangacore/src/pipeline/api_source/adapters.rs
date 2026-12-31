use std::collections::BTreeMap;

use async_trait::async_trait;
use reqwest::{Client, Method};
use serde_json::Value;
use url::Url;

use crate::http::CancellationToken;
use crate::pipeline::api_source::adapters_extra::{
    BookServerRestAdapter, EpisodeManifestJsonAdapter, IiifPresentationV3Adapter,
    MetadataGraphqlAdapter, MetadataRestAdapter, ReaderServerRestAdapter, SingleStripJsonAdapter,
};
use crate::pipeline::api_source::cache::ApiSourceCache;
use crate::pipeline::api_source::client::{ApiHttpCall, ApiRetryTiming, execute_json_request};
use crate::pipeline::api_source::config::{ApiAdapterKind, ValidatedApiSource};
use crate::pipeline::api_source::rate_limit::ApiRateLimiter;
use crate::pipeline::api_source::{
    ApiChapterRef, ApiChapterResult, ApiSeriesResult, ApiSourceError,
};
use crate::profile::ApiEndpointTemplate;

const MAX_PAGINATION_PAGES: usize = 50;
const REST_V5_FEED_LIMIT: usize = 100;

#[derive(Debug)]
pub struct ApiAdapterContext<'a> {
    pub client: &'a Client,
    pub source: &'a ValidatedApiSource,
    pub rate_limiter: &'a ApiRateLimiter,
    pub cache: &'a ApiSourceCache,
    pub timing: ApiRetryTiming,
    pub cancel: &'a CancellationToken,
    pub request_url: &'a str,
}

#[async_trait]
pub trait ApiSourceAdapter: Send + Sync {
    async fn fetch_series(
        &self,
        ctx: &ApiAdapterContext<'_>,
        content_id: &str,
        lang: Option<&str>,
    ) -> Result<ApiSeriesResult, ApiSourceError>;

    async fn fetch_chapter(
        &self,
        ctx: &ApiAdapterContext<'_>,
        chapter_id: &str,
        lang: Option<&str>,
    ) -> Result<ApiChapterResult, ApiSourceError>;
}

#[must_use]
pub fn adapter_for_kind(kind: ApiAdapterKind) -> Box<dyn ApiSourceAdapter> {
    match kind {
        ApiAdapterKind::RestMangaV5 => Box::new(RestMangaV5Adapter),
        ApiAdapterKind::IiifPresentationV3 => Box::new(IiifPresentationV3Adapter),
        ApiAdapterKind::SingleStripJson => Box::new(SingleStripJsonAdapter),
        ApiAdapterKind::EpisodeManifestJson => Box::new(EpisodeManifestJsonAdapter),
        ApiAdapterKind::BookServerRest => Box::new(BookServerRestAdapter),
        ApiAdapterKind::ReaderServerRest => Box::new(ReaderServerRestAdapter),
        ApiAdapterKind::MetadataGraphql => Box::new(MetadataGraphqlAdapter),
        ApiAdapterKind::MetadataRest => Box::new(MetadataRestAdapter),
    }
}

pub(crate) fn join_api_path(base: &Url, rel: &str) -> Result<Url, ApiSourceError> {
    let base_str = base.as_str().trim_end_matches('/');
    let rel_clean = rel.trim_start_matches('/');
    Url::parse(&format!("{base_str}/{rel_clean}")).map_err(|_| ApiSourceError::FallbackEligible {
        reason: "invalid constructed api url".to_owned(),
    })
}

pub(crate) fn expand_url_template(
    template: Option<&str>,
    fallback: String,
    host: &str,
    id: &str,
    lang: &str,
) -> String {
    match template.map(str::trim).filter(|s| !s.is_empty()) {
        Some(tpl) => tpl
            .replace("{host}", host)
            .replace("{id}", id)
            .replace("{lang}", lang),
        None => fallback,
    }
}

pub(crate) fn pick_localized_string(
    map: Option<&Value>,
    preferred_lang: Option<&str>,
) -> Option<String> {
    let obj = map?.as_object()?;
    if let Some(pref) = preferred_lang
        && let Some(val) = obj
            .get(pref)
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|s| !s.is_empty())
    {
        return Some(val.to_owned());
    }
    if let Some(en) = obj
        .get("en")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
        return Some(en.to_owned());
    }
    obj.values()
        .filter_map(Value::as_str)
        .map(str::trim)
        .find(|s| !s.is_empty())
        .map(str::to_owned)
}

pub(crate) fn parse_chapter_num(raw: Option<&str>) -> Option<f64> {
    raw.map(str::trim)
        .filter(|s| !s.is_empty())
        .and_then(|s| s.parse::<f64>().ok())
        .filter(|v| v.is_finite())
}

pub(crate) fn find_prev_next_urls(
    chapters: &[ApiChapterRef],
    target_id: &str,
) -> (Option<String>, Option<String>) {
    let Some(pos) = chapters.iter().position(|c| c.id == target_id) else {
        return (None, None);
    };
    let prev = pos
        .checked_sub(1)
        .and_then(|i| chapters.get(i))
        .map(|c| c.url.clone());
    let next = chapters.get(pos + 1).map(|c| c.url.clone());
    (prev, next)
}

struct RestMangaV5Adapter;

impl RestMangaV5Adapter {
    fn extract_cover_url(
        data: &Value,
        source: &ValidatedApiSource,
        manga_id: &str,
    ) -> Option<String> {
        let rels = data.get("relationships")?.as_array()?;
        let filename = rels.iter().find_map(|rel| {
            let is_cover = rel.get("type").and_then(Value::as_str) == Some("cover_art");
            is_cover.then(|| {
                rel.pointer("/attributes/fileName")
                    .and_then(Value::as_str)
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
            })?
        })?;
        let base = source
            .extra
            .cover_base_url
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map_or_else(
                || format!("https://{}/covers", source.host),
                |s| s.trim_end_matches('/').to_owned(),
            );
        Some(format!("{base}/{manga_id}/{filename}"))
    }

    fn parse_feed_item(
        item: &Value,
        source: &ValidatedApiSource,
        lang: &str,
    ) -> Option<ApiChapterRef> {
        let id = item.get("id")?.as_str()?.trim();
        if id.is_empty() {
            return None;
        }
        let attrs = item.get("attributes")?;
        let ch_str = attrs.get("chapter").and_then(Value::as_str);
        let ch_num = parse_chapter_num(ch_str);
        let raw_title = attrs
            .get("title")
            .and_then(Value::as_str)
            .map_or("", str::trim);
        let title = match (
            ch_str.map(str::trim).filter(|s| !s.is_empty()),
            raw_title.is_empty(),
        ) {
            (Some(n), false) => format!("Ch. {n} - {raw_title}"),
            (Some(n), true) => format!("Chapter {n}"),
            (None, false) => raw_title.to_owned(),
            (None, true) => "Oneshot".to_owned(),
        };
        let page_count = attrs
            .get("pages")
            .and_then(Value::as_u64)
            .and_then(|v| usize::try_from(v).ok());
        let external_url = attrs
            .get("externalUrl")
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(str::to_owned);
        let url = expand_url_template(
            source.extra.chapter_url_template.as_deref(),
            format!("https://{}/chapter/{id}", source.host),
            &source.host,
            id,
            lang,
        );
        Some(ApiChapterRef {
            id: id.to_owned(),
            url,
            title,
            chapter_num: ch_num,
            external_url,
            page_count,
        })
    }

    async fn fetch_feed_paginated(
        ctx: &ApiAdapterContext<'_>,
        series_id: &str,
        lang: Option<&str>,
    ) -> Result<Vec<ApiChapterRef>, ApiSourceError> {
        let lang_key = lang.unwrap_or("all");
        let cache_key = format!("feed:{}:{series_id}:{lang_key}", ctx.source.host);
        if let Some(cached) = ctx.cache.get_chapter_list(&cache_key).await {
            return Ok(cached);
        }
        let mut chapters = Self::collect_feed_pages(ctx, series_id, lang).await?;
        if chapters.is_empty() && lang.is_some() {
            chapters = Self::collect_feed_pages(ctx, series_id, None).await?;
        }
        if !chapters.is_empty() {
            ctx.cache
                .put_chapter_list(
                    cache_key,
                    chapters.clone(),
                    ctx.source.cache_ttls.chapter_list_secs,
                )
                .await;
        }
        Ok(chapters)
    }

    async fn collect_feed_pages(
        ctx: &ApiAdapterContext<'_>,
        series_id: &str,
        lang: Option<&str>,
    ) -> Result<Vec<ApiChapterRef>, ApiSourceError> {
        let mut out = Vec::new();
        let mut offset: usize = 0;
        let lang_label = lang.unwrap_or("en");
        for _ in 0..MAX_PAGINATION_PAGES {
            let mut url = join_api_path(&ctx.source.api_base, &format!("manga/{series_id}/feed"))?;
            {
                let mut pairs = url.query_pairs_mut();
                pairs.append_pair("limit", &REST_V5_FEED_LIMIT.to_string());
                pairs.append_pair("offset", &offset.to_string());
                pairs.append_pair("order[volume]", "asc");
                pairs.append_pair("order[chapter]", "asc");
                if let Some(l) = lang {
                    pairs.append_pair("translatedLanguage[]", l);
                }
            }
            let payload = execute_json_request(
                ctx.client,
                ctx.source,
                ctx.rate_limiter,
                ApiHttpCall {
                    method: Method::GET,
                    url,
                    endpoint: "chapter_feed",
                    body: None,
                    content_id: series_id,
                },
                ctx.timing,
                ctx.cancel,
            )
            .await?;
            let items = payload
                .get("data")
                .and_then(Value::as_array)
                .ok_or_else(|| ApiSourceError::FallbackEligible {
                    reason: "feed payload missing data array".to_owned(),
                })?;
            let total = payload
                .get("total")
                .and_then(Value::as_u64)
                .and_then(|v| usize::try_from(v).ok())
                .unwrap_or(items.len());
            if items.is_empty() {
                break;
            }
            for item in items {
                if let Some(ch) = Self::parse_feed_item(item, ctx.source, lang_label) {
                    out.push(ch);
                }
            }
            offset = offset.saturating_add(items.len());
            if offset >= total || items.len() < REST_V5_FEED_LIMIT {
                break;
            }
        }
        Ok(out)
    }
    async fn fetch_page_urls_from_server(
        ctx: &ApiAdapterContext<'_>,
        chapter_id: &str,
    ) -> Result<Vec<String>, ApiSourceError> {
        let server_url = join_api_path(
            &ctx.source.api_base,
            &format!("at-home/server/{chapter_id}"),
        )?;
        let server_json = execute_json_request(
            ctx.client,
            ctx.source,
            ctx.rate_limiter,
            ApiHttpCall {
                method: Method::GET,
                url: server_url,
                endpoint: "page_server",
                body: None,
                content_id: chapter_id,
            },
            ctx.timing,
            ctx.cancel,
        )
        .await?;
        let base_url = server_json
            .get("baseUrl")
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|s| s.starts_with("http://") || s.starts_with("https://"))
            .ok_or_else(|| ApiSourceError::FallbackEligible {
                reason: "page server payload missing baseUrl".to_owned(),
            })?
            .trim_end_matches('/');
        let hash = server_json
            .pointer("/chapter/hash")
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .ok_or_else(|| ApiSourceError::FallbackEligible {
                reason: "page server payload missing hash".to_owned(),
            })?;
        let (p_seg, p_ptr, f_seg, f_ptr) = if ctx.source.extra.data_saver {
            ("data-saver", "/chapter/dataSaver", "data", "/chapter/data")
        } else {
            ("data", "/chapter/data", "data-saver", "/chapter/dataSaver")
        };
        let (quality_seg, files) = if let Some(arr) = server_json
            .pointer(p_ptr)
            .and_then(Value::as_array)
            .filter(|a| !a.is_empty())
        {
            (p_seg, arr)
        } else if let Some(arr) = server_json
            .pointer(f_ptr)
            .and_then(Value::as_array)
            .filter(|a| !a.is_empty())
        {
            (f_seg, arr)
        } else {
            return Err(ApiSourceError::FallbackEligible {
                reason: "page server returned unexpected empty page list".to_owned(),
            });
        };
        let page_urls: Vec<String> = files
            .iter()
            .filter_map(Value::as_str)
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(|file| format!("{base_url}/{quality_seg}/{hash}/{file}"))
            .collect();
        if page_urls.is_empty() {
            return Err(ApiSourceError::FallbackEligible {
                reason: "page server returned unexpected empty page list".to_owned(),
            });
        }
        Ok(page_urls)
    }

    async fn fetch_chapter_meta_json(
        ctx: &ApiAdapterContext<'_>,
        chapter_id: &str,
    ) -> Result<Value, ApiSourceError> {
        let meta_key = format!("ch_meta:{}:{chapter_id}", ctx.source.host);
        if let Some(cached) = ctx.cache.get_raw_json(&meta_key).await {
            return Ok(cached);
        }
        let ch_url_api = join_api_path(&ctx.source.api_base, &format!("chapter/{chapter_id}"))?;
        let fetched = execute_json_request(
            ctx.client,
            ctx.source,
            ctx.rate_limiter,
            ApiHttpCall {
                method: Method::GET,
                url: ch_url_api,
                endpoint: "chapter_metadata",
                body: None,
                content_id: chapter_id,
            },
            ctx.timing,
            ctx.cancel,
        )
        .await?;
        ctx.cache
            .put_raw_json(
                meta_key,
                fetched.clone(),
                ctx.source.cache_ttls.chapter_list_secs,
            )
            .await;
        Ok(fetched)
    }
}

#[async_trait]
impl ApiSourceAdapter for RestMangaV5Adapter {
    async fn fetch_series(
        &self,
        ctx: &ApiAdapterContext<'_>,
        content_id: &str,
        lang: Option<&str>,
    ) -> Result<ApiSeriesResult, ApiSourceError> {
        let effective_lang = lang.or(ctx.source.language.as_deref());
        let meta_key = format!("series:{}:{content_id}", ctx.source.host);
        let mut base_series = if let Some(cached) = ctx.cache.get_series(&meta_key).await {
            cached
        } else {
            let mut url = join_api_path(&ctx.source.api_base, &format!("manga/{content_id}"))?;
            url.query_pairs_mut().append_pair("includes[]", "cover_art");
            let payload = execute_json_request(
                ctx.client,
                ctx.source,
                ctx.rate_limiter,
                ApiHttpCall {
                    method: Method::GET,
                    url,
                    endpoint: "series_metadata",
                    body: None,
                    content_id,
                },
                ctx.timing,
                ctx.cancel,
            )
            .await?;
            let data = payload
                .get("data")
                .ok_or_else(|| ApiSourceError::FallbackEligible {
                    reason: "series payload missing data object".to_owned(),
                })?;
            let attrs = data
                .get("attributes")
                .ok_or_else(|| ApiSourceError::FallbackEligible {
                    reason: "series payload missing attributes".to_owned(),
                })?;
            let title =
                pick_localized_string(attrs.get("title"), effective_lang).ok_or_else(|| {
                    ApiSourceError::FallbackEligible {
                        reason: "series payload missing title".to_owned(),
                    }
                })?;
            let synopsis =
                pick_localized_string(attrs.get("description"), effective_lang).unwrap_or_default();
            let mut alt_titles = Vec::new();
            if let Some(arr) = attrs.get("altTitles").and_then(Value::as_array) {
                for entry in arr {
                    if let Some(t) = pick_localized_string(Some(entry), effective_lang)
                        && !t.eq_ignore_ascii_case(&title)
                        && !alt_titles
                            .iter()
                            .any(|x: &String| x.eq_ignore_ascii_case(&t))
                    {
                        alt_titles.push(t);
                    }
                }
            }
            let mut tags = Vec::new();
            if let Some(arr) = attrs.get("tags").and_then(Value::as_array) {
                for tag in arr {
                    if let Some(name) =
                        pick_localized_string(tag.pointer("/attributes/name"), Some("en"))
                    {
                        tags.push(name);
                    }
                }
            }
            let cover_url = Self::extract_cover_url(data, ctx.source, content_id);
            let canonical_url = expand_url_template(
                ctx.source.extra.series_url_template.as_deref(),
                format!("https://{}/title/{content_id}", ctx.source.host),
                &ctx.source.host,
                content_id,
                effective_lang.unwrap_or("en"),
            );
            let series = ApiSeriesResult {
                canonical_url,
                title,
                synopsis,
                tags,
                alt_titles,
                cover_url,
                chapters: Vec::new(),
                metadata_only: false,
                notice: None,
            };
            ctx.cache
                .put_series(
                    meta_key,
                    series.clone(),
                    ctx.source.cache_ttls.metadata_secs,
                )
                .await;
            series
        };

        let chapters = Self::fetch_feed_paginated(ctx, content_id, effective_lang).await?;
        base_series.chapters = chapters;
        Ok(base_series)
    }

    async fn fetch_chapter(
        &self,
        ctx: &ApiAdapterContext<'_>,
        chapter_id: &str,
        lang: Option<&str>,
    ) -> Result<ApiChapterResult, ApiSourceError> {
        let effective_lang = lang.or(ctx.source.language.as_deref()).unwrap_or("en");
        let ch_json = Self::fetch_chapter_meta_json(ctx, chapter_id).await?;
        let data = ch_json
            .get("data")
            .ok_or_else(|| ApiSourceError::FallbackEligible {
                reason: "chapter payload missing data object".to_owned(),
            })?;
        let attrs = data
            .get("attributes")
            .ok_or_else(|| ApiSourceError::FallbackEligible {
                reason: "chapter payload missing attributes".to_owned(),
            })?;
        let external_url = attrs
            .get("externalUrl")
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(str::to_owned);
        let declared_pages = attrs.get("pages").and_then(Value::as_u64).unwrap_or(0);
        if external_url.is_some() || declared_pages == 0 {
            let msg = if external_url.is_some() {
                "This chapter is hosted on an external publisher site.".to_owned()
            } else {
                "This chapter currently has no hosted pages.".to_owned()
            };
            return Err(ApiSourceError::ExternalOrEmptyChapter {
                external_url,
                message: msg,
            });
        }

        let pages_cache_key = format!("pages:{}:{chapter_id}", ctx.source.host);
        if let Some(cached_pages) = ctx.cache.get_chapter_pages(&pages_cache_key).await {
            return Ok(cached_pages);
        }

        let chapter_num = parse_chapter_num(attrs.get("chapter").and_then(Value::as_str));
        let title = attrs
            .get("title")
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map_or_else(
                || chapter_num.map_or_else(|| "Chapter".to_owned(), |n| format!("Chapter {n}")),
                str::to_owned,
            );
        let parent_series_id = data
            .get("relationships")
            .and_then(Value::as_array)
            .and_then(|rels| {
                rels.iter().find_map(|r| {
                    (r.get("type").and_then(Value::as_str) == Some("manga"))
                        .then(|| r.get("id").and_then(Value::as_str).map(str::to_owned))?
                })
            });
        let (prev_url, next_url) = if let Some(ref sid) = parent_series_id {
            match Self::fetch_feed_paginated(ctx, sid, Some(effective_lang)).await {
                Ok(list) => find_prev_next_urls(&list, chapter_id),
                Err(_) => (None, None),
            }
        } else {
            (None, None)
        };
        let series_url = parent_series_id.as_deref().map(|sid| {
            expand_url_template(
                ctx.source.extra.series_url_template.as_deref(),
                format!("https://{}/title/{sid}", ctx.source.host),
                &ctx.source.host,
                sid,
                effective_lang,
            )
        });
        let chapter_url = expand_url_template(
            ctx.source.extra.chapter_url_template.as_deref(),
            format!("https://{}/chapter/{chapter_id}", ctx.source.host),
            &ctx.source.host,
            chapter_id,
            effective_lang,
        );
        let page_urls = Self::fetch_page_urls_from_server(ctx, chapter_id).await?;
        let result = ApiChapterResult {
            chapter_url,
            chapter_num,
            title,
            prev_url,
            next_url,
            page_urls,
            page_headers: BTreeMap::new(),
            series_url,
            series_id: parent_series_id,
        };
        ctx.cache
            .put_chapter_pages(
                pages_cache_key,
                result.clone(),
                ctx.source.cache_ttls.page_server_secs,
            )
            .await;
        Ok(result)
    }
}

fn parse_recipe_chapter_pages(
    template: &ApiEndpointTemplate,
    json: &Value,
) -> Result<Vec<String>, ApiSourceError> {
    let items_ptr = template.items_pointer.as_deref().unwrap_or("");
    let items = if items_ptr.is_empty() {
        json.as_array()
    } else {
        json.pointer(items_ptr).and_then(Value::as_array)
    }
    .ok_or_else(|| ApiSourceError::FallbackEligible {
        reason: "discovery recipe missing items array".to_owned(),
    })?;
    let prefix = template.image_base_prefix.as_deref().map_or("", str::trim);
    let url_field = template.url_field.as_deref().unwrap_or("");
    let mut page_urls = Vec::new();
    for item in items {
        let raw_item = if url_field.is_empty() {
            item.as_str()
        } else {
            item.get(url_field).and_then(Value::as_str)
        };
        if let Some(s) = raw_item.map(str::trim).filter(|s| !s.is_empty()) {
            if s.starts_with("http://") || s.starts_with("https://") {
                page_urls.push(s.to_owned());
            } else if !prefix.is_empty() {
                page_urls.push(format!(
                    "{}/{}",
                    prefix.trim_end_matches('/'),
                    s.trim_start_matches('/')
                ));
            }
        }
    }
    if page_urls.is_empty() {
        return Err(ApiSourceError::FallbackEligible {
            reason: "discovery recipe returned empty page list".to_owned(),
        });
    }
    Ok(page_urls)
}

pub(crate) async fn execute_discovery_recipe_chapter(
    client: &Client,
    template: &ApiEndpointTemplate,
    raw_url: &str,
    host: &str,
    cancel: &CancellationToken,
) -> Result<ApiChapterResult, ApiSourceError> {
    let target_url = render_recipe_endpoint_url(template, raw_url)?;
    let resp = tokio::select! {
        biased;
        () = cancel.cancelled() => return Err(ApiSourceError::Cancelled),
        res = client
            .get(target_url)
            .header(reqwest::header::USER_AGENT, crate::pipeline::api_source::client::API_USER_AGENT)
            .header(reqwest::header::ACCEPT, "application/json")
            .send() => res,
    }
    .map_err(|_| ApiSourceError::FallbackEligible {
        reason: "discovery recipe request failed".to_owned(),
    })?;
    let status = resp.status().as_u16();
    match status {
        429 => {
            return Err(ApiSourceError::RateLimited {
                host: host.to_owned(),
                retry_after_secs: None,
                attempts: 1,
            });
        }
        401 => {
            return Err(ApiSourceError::Unauthorized {
                host: host.to_owned(),
            });
        }
        403 => {
            return Err(ApiSourceError::Forbidden {
                host: host.to_owned(),
            });
        }
        404 => {
            return Err(ApiSourceError::NotFound {
                host: host.to_owned(),
                content_id: raw_url.to_owned(),
            });
        }
        s if !(200..300).contains(&s) => {
            return Err(ApiSourceError::FallbackEligible {
                reason: format!("discovery recipe status {s}"),
            });
        }
        _ => {}
    }
    let text = resp
        .text()
        .await
        .map_err(|_| ApiSourceError::FallbackEligible {
            reason: "discovery recipe body read failed".to_owned(),
        })?;
    let json: Value =
        serde_json::from_str(&text).map_err(|_| ApiSourceError::FallbackEligible {
            reason: "discovery recipe json parse failed".to_owned(),
        })?;
    let page_urls = parse_recipe_chapter_pages(template, &json)?;
    let prev_url = template
        .prev_pointer
        .as_deref()
        .and_then(|p| json.pointer(p))
        .and_then(Value::as_str)
        .map(str::to_owned);
    let next_url = template
        .next_pointer
        .as_deref()
        .and_then(|p| json.pointer(p))
        .and_then(Value::as_str)
        .map(str::to_owned);
    Ok(ApiChapterResult {
        chapter_url: raw_url.to_owned(),
        chapter_num: None,
        title: "Chapter".to_owned(),
        prev_url,
        next_url,
        page_urls,
        page_headers: BTreeMap::new(),
        series_url: None,
        series_id: None,
    })
}

fn render_recipe_endpoint_url(
    template: &ApiEndpointTemplate,
    raw_url: &str,
) -> Result<Url, ApiSourceError> {
    let mut rendered = template.url_template.trim().to_owned();
    if let Some(re_str) = template.url_param_regex.as_deref()
        && let Ok(re) = regex::Regex::new(re_str)
        && let Some(caps) = re.captures(raw_url)
    {
        if let Some(m) = caps.name("id").or_else(|| caps.get(1)) {
            rendered = rendered.replace("{id}", m.as_str());
        }
        if let Some(m) = caps.name("slug").or_else(|| caps.get(2)) {
            rendered = rendered.replace("{slug}", m.as_str());
        }
    }
    Url::parse(&rendered).map_err(|_| ApiSourceError::FallbackEligible {
        reason: "invalid discovery recipe endpoint url".to_owned(),
    })
}
