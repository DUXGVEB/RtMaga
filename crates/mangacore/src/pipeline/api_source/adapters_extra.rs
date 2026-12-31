use std::collections::BTreeMap;

use async_trait::async_trait;
use reqwest::Method;
use serde_json::{Value, json};
use url::Url;

use crate::pipeline::api_source::adapters::{
    ApiAdapterContext, ApiSourceAdapter, expand_url_template, find_prev_next_urls, join_api_path,
    parse_chapter_num,
};
use crate::pipeline::api_source::client::{ApiHttpCall, build_auth_headers, execute_json_request};
use crate::pipeline::api_source::config::ValidatedApiSource;
use crate::pipeline::api_source::{
    ApiChapterRef, ApiChapterResult, ApiSeriesResult, ApiSourceError,
};
use crate::url_manga::rating_sources::strip_html_markup;

const MAX_BOOK_SERVER_PAGES: usize = 50;
const SINGLE_STRIP_WINDOW_MAX: u64 = 300;

pub(crate) struct IiifPresentationV3Adapter;

impl IiifPresentationV3Adapter {
    fn extract_manifest_pages(manifest: &Value) -> Vec<String> {
        let mut urls = Vec::new();
        if let Some(items) = manifest.get("items").and_then(Value::as_array) {
            for canvas in items {
                if let Some(img) = canvas
                    .pointer("/items/0/items/0/body/id")
                    .and_then(Value::as_str)
                    .map(str::trim)
                    .filter(|s| s.starts_with("http://") || s.starts_with("https://"))
                {
                    urls.push(img.to_owned());
                }
            }
        }
        if !urls.is_empty() {
            return urls;
        }
        if let Some(canvases) = manifest
            .pointer("/sequences/0/canvases")
            .and_then(Value::as_array)
        {
            for canvas in canvases {
                if let Some(img) = canvas
                    .pointer("/images/0/resource/@id")
                    .and_then(Value::as_str)
                    .map(str::trim)
                    .filter(|s| s.starts_with("http://") || s.starts_with("https://"))
                {
                    urls.push(img.to_owned());
                }
            }
        }
        urls
    }

    async fn fetch_manifest_pages(
        ctx: &ApiAdapterContext<'_>,
        content_id: &str,
    ) -> Result<Vec<String>, ApiSourceError> {
        let cache_key = format!("iiif:{}:{content_id}", ctx.source.host);
        if let Some(cached) = ctx.cache.get_chapter_pages(&cache_key).await {
            return Ok(cached.page_urls);
        }
        let iiif_base = match ctx.source.extra.iiif_base_url.as_deref() {
            Some(raw) => Url::parse(raw).map_err(|_| ApiSourceError::FallbackEligible {
                reason: "invalid iiif_base_url".to_owned(),
            })?,
            None => ctx.source.api_base.clone(),
        };
        let manifest_url = join_api_path(&iiif_base, &format!("{content_id}/manifest.json"))?;
        let manifest = execute_json_request(
            ctx.client,
            ctx.source,
            ctx.rate_limiter,
            ApiHttpCall {
                method: Method::GET,
                url: manifest_url,
                endpoint: "iiif_manifest",
                body: None,
                content_id,
            },
            ctx.timing,
            ctx.cancel,
        )
        .await?;
        let pages = Self::extract_manifest_pages(&manifest);
        if pages.is_empty() {
            return Err(ApiSourceError::FallbackEligible {
                reason: "iiif manifest contained no page images".to_owned(),
            });
        }
        Ok(pages)
    }
    fn parse_metadata_fields(md: &Value, content_id: &str) -> (String, String, Vec<String>) {
        let title = md
            .get("title")
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .unwrap_or(content_id)
            .to_owned();
        let synopsis = md
            .get("description")
            .and_then(|v| {
                v.as_str().map(str::to_owned).or_else(|| {
                    v.as_array().map(|a| {
                        a.iter()
                            .filter_map(Value::as_str)
                            .collect::<Vec<_>>()
                            .join(" ")
                    })
                })
            })
            .map(|s| strip_html_markup(&s))
            .unwrap_or_default();
        let tags = extract_string_or_array(md.get("subject"));
        (title, synopsis, tags)
    }
}

#[async_trait]
impl ApiSourceAdapter for IiifPresentationV3Adapter {
    async fn fetch_series(
        &self,
        ctx: &ApiAdapterContext<'_>,
        content_id: &str,
        lang: Option<&str>,
    ) -> Result<ApiSeriesResult, ApiSourceError> {
        let meta_key = format!("series:{}:{content_id}", ctx.source.host);
        if let Some(cached) = ctx.cache.get_series(&meta_key).await {
            return Ok(cached);
        }
        let meta_url = join_api_path(&ctx.source.api_base, &format!("metadata/{content_id}"))?;
        let meta = execute_json_request(
            ctx.client,
            ctx.source,
            ctx.rate_limiter,
            ApiHttpCall {
                method: Method::GET,
                url: meta_url,
                endpoint: "series_metadata",
                body: None,
                content_id,
            },
            ctx.timing,
            ctx.cancel,
        )
        .await?;
        let md = meta
            .get("metadata")
            .filter(|v| v.is_object())
            .ok_or_else(|| ApiSourceError::NotFound {
                host: ctx.source.host.clone(),
                content_id: content_id.to_owned(),
            })?;
        let (title, synopsis, tags) = Self::parse_metadata_fields(md, content_id);
        let pages = Self::fetch_manifest_pages(ctx, content_id).await?;
        let canonical_url = expand_url_template(
            ctx.source.extra.series_url_template.as_deref(),
            format!("https://{}/details/{content_id}", ctx.source.host),
            &ctx.source.host,
            content_id,
            lang.unwrap_or("en"),
        );
        let chapter_url = expand_url_template(
            ctx.source.extra.chapter_url_template.as_deref(),
            canonical_url.clone(),
            &ctx.source.host,
            content_id,
            lang.unwrap_or("en"),
        );
        let cover_url = pages.first().cloned();
        let page_count = pages.len();
        let ch_res = ApiChapterResult {
            chapter_url: chapter_url.clone(),
            chapter_num: Some(1.0),
            title: title.clone(),
            prev_url: None,
            next_url: None,
            page_urls: pages,
            page_headers: BTreeMap::new(),
            series_url: Some(canonical_url.clone()),
            series_id: Some(content_id.to_owned()),
        };
        ctx.cache
            .put_chapter_pages(
                format!("iiif:{}:{content_id}", ctx.source.host),
                ch_res,
                ctx.source.cache_ttls.page_server_secs,
            )
            .await;
        let series = ApiSeriesResult {
            canonical_url,
            title: title.clone(),
            synopsis,
            tags,
            alt_titles: Vec::new(),
            cover_url,
            chapters: vec![ApiChapterRef {
                id: content_id.to_owned(),
                url: chapter_url,
                title,
                chapter_num: Some(1.0),
                external_url: None,
                page_count: Some(page_count),
            }],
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
        Ok(series)
    }

    async fn fetch_chapter(
        &self,
        ctx: &ApiAdapterContext<'_>,
        chapter_id: &str,
        lang: Option<&str>,
    ) -> Result<ApiChapterResult, ApiSourceError> {
        let cache_key = format!("iiif:{}:{chapter_id}", ctx.source.host);
        if let Some(cached) = ctx.cache.get_chapter_pages(&cache_key).await {
            return Ok(cached);
        }
        let pages = Self::fetch_manifest_pages(ctx, chapter_id).await?;
        let chapter_url = expand_url_template(
            ctx.source.extra.chapter_url_template.as_deref(),
            format!("https://{}/details/{chapter_id}", ctx.source.host),
            &ctx.source.host,
            chapter_id,
            lang.unwrap_or("en"),
        );
        let res = ApiChapterResult {
            chapter_url,
            chapter_num: Some(1.0),
            title: chapter_id.to_owned(),
            prev_url: None,
            next_url: None,
            page_urls: pages,
            page_headers: BTreeMap::new(),
            series_url: None,
            series_id: Some(chapter_id.to_owned()),
        };
        ctx.cache
            .put_chapter_pages(
                cache_key,
                res.clone(),
                ctx.source.cache_ttls.page_server_secs,
            )
            .await;
        Ok(res)
    }
}

pub(crate) struct SingleStripJsonAdapter;

impl SingleStripJsonAdapter {
    async fn fetch_latest_json(ctx: &ApiAdapterContext<'_>) -> Result<Value, ApiSourceError> {
        let key = format!("strip_latest:{}", ctx.source.host);
        if let Some(cached) = ctx.cache.get_raw_json(&key).await {
            return Ok(cached);
        }
        let url = join_api_path(&ctx.source.api_base, "info.0.json")?;
        let val = execute_json_request(
            ctx.client,
            ctx.source,
            ctx.rate_limiter,
            ApiHttpCall {
                method: Method::GET,
                url,
                endpoint: "strip_latest",
                body: None,
                content_id: "latest",
            },
            ctx.timing,
            ctx.cancel,
        )
        .await?;
        ctx.cache
            .put_raw_json(key, val.clone(), ctx.source.cache_ttls.chapter_list_secs)
            .await;
        Ok(val)
    }

    async fn fetch_strip_json(
        ctx: &ApiAdapterContext<'_>,
        strip_num: u64,
    ) -> Result<Value, ApiSourceError> {
        let key = format!("strip:{}:{strip_num}", ctx.source.host);
        if let Some(cached) = ctx.cache.get_raw_json(&key).await {
            return Ok(cached);
        }
        let url = join_api_path(&ctx.source.api_base, &format!("{strip_num}/info.0.json"))?;
        let val = execute_json_request(
            ctx.client,
            ctx.source,
            ctx.rate_limiter,
            ApiHttpCall {
                method: Method::GET,
                url,
                endpoint: "strip_item",
                body: None,
                content_id: &strip_num.to_string(),
            },
            ctx.timing,
            ctx.cancel,
        )
        .await?;
        ctx.cache
            .put_raw_json(key, val.clone(), ctx.source.cache_ttls.metadata_secs)
            .await;
        Ok(val)
    }

    fn build_strip_chapters(
        host: &str,
        tpl: Option<&str>,
        latest_num: u64,
        focus_num: u64,
    ) -> Vec<ApiChapterRef> {
        let start = latest_num.saturating_sub(SINGLE_STRIP_WINDOW_MAX).max(1);
        let mut nums: Vec<u64> = (start..=latest_num).collect();
        if focus_num >= 1 && focus_num < start {
            nums.insert(0, focus_num);
        }
        nums.into_iter()
            .map(|n| {
                let id = n.to_string();
                let url = expand_url_template(tpl, format!("https://{host}/{n}/"), host, &id, "en");
                #[expect(
                    clippy::as_conversions,
                    clippy::cast_precision_loss,
                    reason = "comic strip numbers fit safely in f64"
                )]
                let ch_num = Some(n as f64);
                ApiChapterRef {
                    id,
                    url,
                    title: format!("#{n}"),
                    chapter_num: ch_num,
                    external_url: None,
                    page_count: Some(1),
                }
            })
            .collect()
    }
}

#[async_trait]
impl ApiSourceAdapter for SingleStripJsonAdapter {
    async fn fetch_series(
        &self,
        ctx: &ApiAdapterContext<'_>,
        content_id: &str,
        _lang: Option<&str>,
    ) -> Result<ApiSeriesResult, ApiSourceError> {
        let latest = Self::fetch_latest_json(ctx).await?;
        let latest_num = latest
            .get("num")
            .and_then(Value::as_u64)
            .filter(|&n| n > 0)
            .ok_or_else(|| ApiSourceError::FallbackEligible {
                reason: "strip latest json missing num".to_owned(),
            })?;
        let focus_num = content_id
            .parse::<u64>()
            .ok()
            .filter(|&n| n > 0)
            .unwrap_or(latest_num);
        let item = if focus_num == latest_num {
            latest
        } else {
            Self::fetch_strip_json(ctx, focus_num).await?
        };
        let title = item
            .get("safe_title")
            .or_else(|| item.get("title"))
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .unwrap_or(&ctx.source.host)
            .to_owned();
        let synopsis = item
            .get("alt")
            .and_then(Value::as_str)
            .unwrap_or("")
            .trim()
            .to_owned();
        let cover_url = item
            .get("img")
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|s| s.starts_with("http://") || s.starts_with("https://"))
            .map(str::to_owned);
        let canonical_url = expand_url_template(
            ctx.source.extra.series_url_template.as_deref(),
            format!("https://{}/", ctx.source.host),
            &ctx.source.host,
            &focus_num.to_string(),
            "en",
        );
        let chapters = Self::build_strip_chapters(
            &ctx.source.host,
            ctx.source.extra.chapter_url_template.as_deref(),
            latest_num,
            focus_num,
        );
        Ok(ApiSeriesResult {
            canonical_url,
            title,
            synopsis,
            tags: Vec::new(),
            alt_titles: Vec::new(),
            cover_url,
            chapters,
            metadata_only: false,
            notice: None,
        })
    }

    async fn fetch_chapter(
        &self,
        ctx: &ApiAdapterContext<'_>,
        chapter_id: &str,
        _lang: Option<&str>,
    ) -> Result<ApiChapterResult, ApiSourceError> {
        let latest = Self::fetch_latest_json(ctx).await?;
        let latest_num = latest.get("num").and_then(Value::as_u64).unwrap_or(0);
        let num = chapter_id
            .parse::<u64>()
            .ok()
            .filter(|&n| n > 0)
            .unwrap_or(latest_num);
        if num == 0 {
            return Err(ApiSourceError::NotFound {
                host: ctx.source.host.clone(),
                content_id: chapter_id.to_owned(),
            });
        }
        let item = if num == latest_num {
            latest
        } else {
            Self::fetch_strip_json(ctx, num).await?
        };
        let img = item
            .get("img")
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|s| s.starts_with("http://") || s.starts_with("https://"))
            .ok_or_else(|| ApiSourceError::FallbackEligible {
                reason: "strip json missing img url".to_owned(),
            })?
            .to_owned();
        let title = item
            .get("safe_title")
            .or_else(|| item.get("title"))
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map_or_else(|| format!("#{num}"), |t| format!("#{num} - {t}"));
        let tpl = ctx.source.extra.chapter_url_template.as_deref();
        let chapter_url = expand_url_template(
            tpl,
            format!("https://{}/{num}/", ctx.source.host),
            &ctx.source.host,
            &num.to_string(),
            "en",
        );
        let prev_url = (num > 1).then(|| {
            let p = num - 1;
            expand_url_template(
                tpl,
                format!("https://{}/{p}/", ctx.source.host),
                &ctx.source.host,
                &p.to_string(),
                "en",
            )
        });
        let next_url = (latest_num > 0 && num < latest_num).then(|| {
            let n = num + 1;
            expand_url_template(
                tpl,
                format!("https://{}/{n}/", ctx.source.host),
                &ctx.source.host,
                &n.to_string(),
                "en",
            )
        });
        #[expect(
            clippy::as_conversions,
            clippy::cast_precision_loss,
            reason = "strip number fits in f64"
        )]
        let ch_num = Some(num as f64);
        Ok(ApiChapterResult {
            chapter_url,
            chapter_num: ch_num,
            title,
            prev_url,
            next_url,
            page_urls: vec![img],
            page_headers: BTreeMap::new(),
            series_url: Some(format!("https://{}/", ctx.source.host)),
            series_id: Some("latest".to_owned()),
        })
    }
}

pub(crate) struct EpisodeManifestJsonAdapter;

impl EpisodeManifestJsonAdapter {
    async fn fetch_manifest(ctx: &ApiAdapterContext<'_>) -> Result<Value, ApiSourceError> {
        let key = format!("ep_manifest:{}", ctx.source.host);
        if let Some(cached) = ctx.cache.get_raw_json(&key).await {
            return Ok(cached);
        }
        let path = ctx
            .source
            .extra
            .manifest_path
            .as_deref()
            .unwrap_or("episodes-v1.json");
        let url = join_api_path(&ctx.source.api_base, path)?;
        let val = execute_json_request(
            ctx.client,
            ctx.source,
            ctx.rate_limiter,
            ApiHttpCall {
                method: Method::GET,
                url,
                endpoint: "episode_manifest",
                body: None,
                content_id: "manifest",
            },
            ctx.timing,
            ctx.cancel,
        )
        .await?;
        ctx.cache
            .put_raw_json(key, val.clone(), ctx.source.cache_ttls.chapter_list_secs)
            .await;
        Ok(val)
    }

    fn episode_page_urls(
        ep: &Value,
        source: &ValidatedApiSource,
        ep_name: &str,
        lang: &str,
    ) -> (Option<String>, Vec<String>) {
        let base = source.api_base.as_str().trim_end_matches('/');
        let tpl = source
            .extra
            .page_url_template
            .as_deref()
            .unwrap_or("{base}/{episode}/hi-res/{lang}_{file}");
        let make_url = |file: &str| {
            tpl.replace("{base}", base)
                .replace("{episode}", ep_name)
                .replace("{lang}", lang)
                .replace("{file}", file)
        };
        let Some(pages_obj) = ep.get("pages").and_then(Value::as_object) else {
            return (None, Vec::new());
        };
        let cover = pages_obj.get("cover").and_then(Value::as_str).map(make_url);
        let mut numeric_pages: Vec<(u32, String)> = Vec::new();
        for (k, v) in pages_obj {
            if let (Ok(num), Some(file)) = (k.parse::<u32>(), v.as_str()) {
                numeric_pages.push((num, make_url(file)));
            }
        }
        numeric_pages.sort_by_key(|(n, _)| *n);
        let mut ordered = Vec::with_capacity(numeric_pages.len() + 1);
        if let Some(title_file) = pages_obj.get("title").and_then(Value::as_str) {
            ordered.push(make_url(title_file));
        }
        ordered.extend(numeric_pages.into_iter().map(|(_, u)| u));
        (cover, ordered)
    }

    fn parse_episodes(
        manifest: &Value,
        source: &ValidatedApiSource,
        lang: &str,
    ) -> Result<Vec<ParsedEpisode>, ApiSourceError> {
        let arr = manifest
            .as_array()
            .ok_or_else(|| ApiSourceError::FallbackEligible {
                reason: "episode manifest is not a json array".to_owned(),
            })?;
        let mut out = Vec::with_capacity(arr.len());
        for (idx, ep) in arr.iter().enumerate() {
            let Some(name) = ep
                .get("name")
                .and_then(Value::as_str)
                .map(str::trim)
                .filter(|s| !s.is_empty())
            else {
                continue;
            };
            let (cover, pages) = Self::episode_page_urls(ep, source, name, lang);
            let url = expand_url_template(
                source.extra.chapter_url_template.as_deref(),
                format!("https://{}/{lang}/webcomic/{name}.html", source.host),
                &source.host,
                name,
                lang,
            );
            let display = name.replace(['_', '-'], " ");
            #[expect(
                clippy::as_conversions,
                clippy::cast_precision_loss,
                reason = "episode index is small"
            )]
            let ch_num = Some((idx + 1) as f64);
            out.push((
                ApiChapterRef {
                    id: name.to_owned(),
                    url,
                    title: display,
                    chapter_num: ch_num,
                    external_url: None,
                    page_count: Some(pages.len()),
                },
                cover,
                pages,
            ));
        }
        if out.is_empty() {
            return Err(ApiSourceError::FallbackEligible {
                reason: "episode manifest contained no valid episodes".to_owned(),
            });
        }
        Ok(out)
    }
}

#[async_trait]
impl ApiSourceAdapter for EpisodeManifestJsonAdapter {
    async fn fetch_series(
        &self,
        ctx: &ApiAdapterContext<'_>,
        content_id: &str,
        lang: Option<&str>,
    ) -> Result<ApiSeriesResult, ApiSourceError> {
        let effective_lang = lang.or(ctx.source.language.as_deref()).unwrap_or("en");
        let manifest = Self::fetch_manifest(ctx).await?;
        let parsed = Self::parse_episodes(&manifest, ctx.source, effective_lang)?;
        let cover_url = parsed
            .last()
            .and_then(|(_, c, p)| c.clone().or_else(|| p.first().cloned()));
        let chapters: Vec<ApiChapterRef> = parsed.into_iter().map(|(c, _, _)| c).collect();
        let canonical_url = expand_url_template(
            ctx.source.extra.series_url_template.as_deref(),
            ctx.request_url.to_owned(),
            &ctx.source.host,
            content_id,
            effective_lang,
        );
        Ok(ApiSeriesResult {
            canonical_url,
            title: ctx.source.host.clone(),
            synopsis: String::new(),
            tags: Vec::new(),
            alt_titles: Vec::new(),
            cover_url,
            chapters,
            metadata_only: false,
            notice: None,
        })
    }

    async fn fetch_chapter(
        &self,
        ctx: &ApiAdapterContext<'_>,
        chapter_id: &str,
        lang: Option<&str>,
    ) -> Result<ApiChapterResult, ApiSourceError> {
        let effective_lang = lang.or(ctx.source.language.as_deref()).unwrap_or("en");
        let manifest = Self::fetch_manifest(ctx).await?;
        let parsed = Self::parse_episodes(&manifest, ctx.source, effective_lang)?;
        let idx = parsed
            .iter()
            .position(|(c, _, _)| c.id.eq_ignore_ascii_case(chapter_id))
            .ok_or_else(|| ApiSourceError::NotFound {
                host: ctx.source.host.clone(),
                content_id: chapter_id.to_owned(),
            })?;
        let prev_url = idx
            .checked_sub(1)
            .and_then(|i| parsed.get(i))
            .map(|(c, _, _)| c.url.clone());
        let next_url = parsed.get(idx + 1).map(|(c, _, _)| c.url.clone());
        let (ch_ref, _, pages) = &parsed[idx];
        if pages.is_empty() {
            return Err(ApiSourceError::ExternalOrEmptyChapter {
                external_url: None,
                message: "Episode has no pages in manifest.".to_owned(),
            });
        }
        let series_url = ctx.source.extra.series_url_template.as_deref().map(|tpl| {
            expand_url_template(
                Some(tpl),
                String::new(),
                &ctx.source.host,
                "series",
                effective_lang,
            )
        });
        Ok(ApiChapterResult {
            chapter_url: ch_ref.url.clone(),
            chapter_num: ch_ref.chapter_num,
            title: ch_ref.title.clone(),
            prev_url,
            next_url,
            page_urls: pages.clone(),
            page_headers: BTreeMap::new(),
            series_url,
            series_id: Some("series".to_owned()),
        })
    }
}

type ParsedEpisode = (ApiChapterRef, Option<String>, Vec<String>);

pub(crate) struct BookServerRestAdapter;

impl BookServerRestAdapter {
    fn parse_book_ref(book: &Value, source: &ValidatedApiSource) -> Option<ApiChapterRef> {
        let bid = book.get("id").and_then(Value::as_str).map(str::trim)?;
        let b_title = book
            .pointer("/metadata/title")
            .or_else(|| book.get("name"))
            .and_then(Value::as_str)
            .unwrap_or(bid)
            .trim()
            .to_owned();
        let ch_num = book
            .pointer("/metadata/numberSort")
            .and_then(Value::as_f64)
            .or_else(|| {
                parse_chapter_num(book.pointer("/metadata/number").and_then(Value::as_str))
            });
        let pages_cnt = book
            .pointer("/media/pagesCount")
            .and_then(Value::as_u64)
            .and_then(|v| usize::try_from(v).ok());
        let ch_url = expand_url_template(
            source.extra.chapter_url_template.as_deref(),
            format!("https://{}/book/{bid}/read", source.host),
            &source.host,
            bid,
            "en",
        );
        Some(ApiChapterRef {
            id: bid.to_owned(),
            url: ch_url,
            title: b_title,
            chapter_num: ch_num,
            external_url: None,
            page_count: pages_cnt,
        })
    }

    async fn fetch_all_books(
        ctx: &ApiAdapterContext<'_>,
        content_id: &str,
    ) -> Result<Vec<ApiChapterRef>, ApiSourceError> {
        let mut chapters = Vec::new();
        for page in 0..MAX_BOOK_SERVER_PAGES {
            let mut books_url = join_api_path(
                &ctx.source.api_base,
                &format!("api/v1/series/{content_id}/books"),
            )?;
            books_url
                .query_pairs_mut()
                .append_pair("page", &page.to_string())
                .append_pair("size", "100")
                .append_pair("sort", "metadata.numberSort,asc");
            let books_json = execute_json_request(
                ctx.client,
                ctx.source,
                ctx.rate_limiter,
                ApiHttpCall {
                    method: Method::GET,
                    url: books_url,
                    endpoint: "chapter_feed",
                    body: None,
                    content_id,
                },
                ctx.timing,
                ctx.cancel,
            )
            .await?;
            let content = books_json
                .get("content")
                .and_then(Value::as_array)
                .ok_or_else(|| ApiSourceError::FallbackEligible {
                    reason: "book server books response missing content".to_owned(),
                })?;
            if content.is_empty() {
                break;
            }
            for book in content {
                if let Some(ch) = Self::parse_book_ref(book, ctx.source) {
                    chapters.push(ch);
                }
            }
            if books_json
                .get("last")
                .and_then(Value::as_bool)
                .unwrap_or(true)
            {
                break;
            }
        }
        Ok(chapters)
    }
}

#[async_trait]
impl ApiSourceAdapter for BookServerRestAdapter {
    async fn fetch_series(
        &self,
        ctx: &ApiAdapterContext<'_>,
        content_id: &str,
        _lang: Option<&str>,
    ) -> Result<ApiSeriesResult, ApiSourceError> {
        let series_url_api =
            join_api_path(&ctx.source.api_base, &format!("api/v1/series/{content_id}"))?;
        let series_json = execute_json_request(
            ctx.client,
            ctx.source,
            ctx.rate_limiter,
            ApiHttpCall {
                method: Method::GET,
                url: series_url_api,
                endpoint: "series_metadata",
                body: None,
                content_id,
            },
            ctx.timing,
            ctx.cancel,
        )
        .await?;
        let title = series_json
            .pointer("/metadata/title")
            .or_else(|| series_json.get("name"))
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .ok_or_else(|| ApiSourceError::FallbackEligible {
                reason: "book server series missing title".to_owned(),
            })?
            .to_owned();
        let synopsis = series_json
            .pointer("/metadata/summary")
            .and_then(Value::as_str)
            .unwrap_or("")
            .trim()
            .to_owned();
        let mut tags = extract_string_or_array(series_json.pointer("/metadata/genres"));
        tags.extend(extract_string_or_array(
            series_json.pointer("/metadata/tags"),
        ));
        let cover_url = Some(
            join_api_path(
                &ctx.source.api_base,
                &format!("api/v1/series/{content_id}/thumbnail"),
            )?
            .to_string(),
        );
        let chapters = Self::fetch_all_books(ctx, content_id).await?;
        let canonical_url = expand_url_template(
            ctx.source.extra.series_url_template.as_deref(),
            format!("https://{}/series/{content_id}", ctx.source.host),
            &ctx.source.host,
            content_id,
            "en",
        );
        Ok(ApiSeriesResult {
            canonical_url,
            title,
            synopsis,
            tags,
            alt_titles: Vec::new(),
            cover_url,
            chapters,
            metadata_only: false,
            notice: None,
        })
    }

    async fn fetch_chapter(
        &self,
        ctx: &ApiAdapterContext<'_>,
        chapter_id: &str,
        _lang: Option<&str>,
    ) -> Result<ApiChapterResult, ApiSourceError> {
        let pages_url = join_api_path(
            &ctx.source.api_base,
            &format!("api/v1/books/{chapter_id}/pages"),
        )?;
        let pages_json = execute_json_request(
            ctx.client,
            ctx.source,
            ctx.rate_limiter,
            ApiHttpCall {
                method: Method::GET,
                url: pages_url,
                endpoint: "page_server",
                body: None,
                content_id: chapter_id,
            },
            ctx.timing,
            ctx.cancel,
        )
        .await?;
        let arr = pages_json
            .as_array()
            .ok_or_else(|| ApiSourceError::FallbackEligible {
                reason: "book server pages payload is not array".to_owned(),
            })?;
        if arr.is_empty() {
            return Err(ApiSourceError::ExternalOrEmptyChapter {
                external_url: None,
                message: "Book contains zero pages.".to_owned(),
            });
        }
        let mut page_urls = Vec::with_capacity(arr.len());
        for page in arr {
            if let Some(num) = page.get("number").and_then(Value::as_u64) {
                let u = join_api_path(
                    &ctx.source.api_base,
                    &format!("api/v1/books/{chapter_id}/pages/{num}"),
                )?;
                page_urls.push(u.to_string());
            }
        }
        if page_urls.is_empty() {
            return Err(ApiSourceError::FallbackEligible {
                reason: "book server pages missing number field".to_owned(),
            });
        }
        let chapter_url = expand_url_template(
            ctx.source.extra.chapter_url_template.as_deref(),
            format!("https://{}/book/{chapter_id}/read", ctx.source.host),
            &ctx.source.host,
            chapter_id,
            "en",
        );
        Ok(ApiChapterResult {
            chapter_url,
            chapter_num: None,
            title: format!("Book {chapter_id}"),
            prev_url: None,
            next_url: None,
            page_urls,
            page_headers: build_auth_headers(&ctx.source.auth),
            series_url: None,
            series_id: None,
        })
    }
}

pub(crate) struct ReaderServerRestAdapter;

impl ReaderServerRestAdapter {
    fn collect_volume_chapters(
        vols_json: &Value,
        source: &ValidatedApiSource,
    ) -> Vec<ApiChapterRef> {
        let mut chapters = Vec::new();
        for vol in vols_json.as_array().into_iter().flatten() {
            for ch in vol
                .get("chapters")
                .and_then(Value::as_array)
                .into_iter()
                .flatten()
            {
                let Some(cid_u64) = ch.get("id").and_then(Value::as_u64) else {
                    continue;
                };
                let cid = cid_u64.to_string();
                let cname = ch
                    .get("titleName")
                    .or_else(|| ch.get("title"))
                    .or_else(|| ch.get("range"))
                    .and_then(Value::as_str)
                    .unwrap_or(&cid)
                    .trim()
                    .to_owned();
                let ch_num = ch
                    .get("minNumber")
                    .and_then(Value::as_f64)
                    .or_else(|| parse_chapter_num(ch.get("number").and_then(Value::as_str)));
                let pages_cnt = ch
                    .get("pages")
                    .and_then(Value::as_u64)
                    .and_then(|v| usize::try_from(v).ok());
                let ch_url = expand_url_template(
                    source.extra.chapter_url_template.as_deref(),
                    format!("https://{}/library/chapter/{cid}", source.host),
                    &source.host,
                    &cid,
                    "en",
                );
                chapters.push(ApiChapterRef {
                    id: cid,
                    url: ch_url,
                    title: cname,
                    chapter_num: ch_num,
                    external_url: None,
                    page_count: pages_cnt,
                });
            }
        }
        chapters
    }
}

#[async_trait]
impl ApiSourceAdapter for ReaderServerRestAdapter {
    async fn fetch_series(
        &self,
        ctx: &ApiAdapterContext<'_>,
        content_id: &str,
        _lang: Option<&str>,
    ) -> Result<ApiSeriesResult, ApiSourceError> {
        let series_url_api =
            join_api_path(&ctx.source.api_base, &format!("api/Series/{content_id}"))?;
        let series_json = execute_json_request(
            ctx.client,
            ctx.source,
            ctx.rate_limiter,
            ApiHttpCall {
                method: Method::GET,
                url: series_url_api,
                endpoint: "series_metadata",
                body: None,
                content_id,
            },
            ctx.timing,
            ctx.cancel,
        )
        .await?;
        let title = series_json
            .get("name")
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .ok_or_else(|| ApiSourceError::FallbackEligible {
                reason: "reader server series missing name".to_owned(),
            })?
            .to_owned();
        let mut vols_url = join_api_path(&ctx.source.api_base, "api/Series/volumes")?;
        vols_url
            .query_pairs_mut()
            .append_pair("seriesId", content_id);
        let vols_json = execute_json_request(
            ctx.client,
            ctx.source,
            ctx.rate_limiter,
            ApiHttpCall {
                method: Method::GET,
                url: vols_url,
                endpoint: "chapter_feed",
                body: None,
                content_id,
            },
            ctx.timing,
            ctx.cancel,
        )
        .await?;
        let chapters = Self::collect_volume_chapters(&vols_json, ctx.source);
        let canonical_url = expand_url_template(
            ctx.source.extra.series_url_template.as_deref(),
            format!("https://{}/series/{content_id}", ctx.source.host),
            &ctx.source.host,
            content_id,
            "en",
        );
        Ok(ApiSeriesResult {
            canonical_url,
            title,
            synopsis: String::new(),
            tags: Vec::new(),
            alt_titles: Vec::new(),
            cover_url: None,
            chapters,
            metadata_only: false,
            notice: None,
        })
    }

    async fn fetch_chapter(
        &self,
        ctx: &ApiAdapterContext<'_>,
        chapter_id: &str,
        _lang: Option<&str>,
    ) -> Result<ApiChapterResult, ApiSourceError> {
        let mut info_url = join_api_path(&ctx.source.api_base, "api/Reader/chapter-info")?;
        info_url
            .query_pairs_mut()
            .append_pair("chapterId", chapter_id);
        let info = execute_json_request(
            ctx.client,
            ctx.source,
            ctx.rate_limiter,
            ApiHttpCall {
                method: Method::GET,
                url: info_url,
                endpoint: "page_server",
                body: None,
                content_id: chapter_id,
            },
            ctx.timing,
            ctx.cancel,
        )
        .await?;
        let pages_total = info.get("pages").and_then(Value::as_u64).unwrap_or(0);
        if pages_total == 0 {
            return Err(ApiSourceError::ExternalOrEmptyChapter {
                external_url: None,
                message: "Chapter contains zero pages on server.".to_owned(),
            });
        }
        let cap = usize::try_from(pages_total.min(1000)).unwrap_or(0);
        let mut page_urls = Vec::with_capacity(cap);
        for p in 0..cap {
            let mut img_url = join_api_path(&ctx.source.api_base, "api/Reader/image")?;
            img_url
                .query_pairs_mut()
                .append_pair("chapterId", chapter_id)
                .append_pair("page", &p.to_string());
            page_urls.push(img_url.to_string());
        }
        let title = info
            .get("chapterTitle")
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .unwrap_or("Chapter")
            .to_owned();
        let chapter_url = expand_url_template(
            ctx.source.extra.chapter_url_template.as_deref(),
            format!("https://{}/library/chapter/{chapter_id}", ctx.source.host),
            &ctx.source.host,
            chapter_id,
            "en",
        );
        Ok(ApiChapterResult {
            chapter_url,
            chapter_num: parse_chapter_num(info.get("chapterNumber").and_then(Value::as_str)),
            title,
            prev_url: None,
            next_url: None,
            page_urls,
            page_headers: build_auth_headers(&ctx.source.auth),
            series_url: None,
            series_id: None,
        })
    }
}

pub(crate) struct MetadataGraphqlAdapter;

#[async_trait]
impl ApiSourceAdapter for MetadataGraphqlAdapter {
    async fn fetch_series(
        &self,
        ctx: &ApiAdapterContext<'_>,
        content_id: &str,
        _lang: Option<&str>,
    ) -> Result<ApiSeriesResult, ApiSourceError> {
        let cache_key = format!("meta_gql:{}:{content_id}", ctx.source.host);
        if let Some(cached) = ctx.cache.get_series(&cache_key).await {
            return Ok(cached);
        }
        let query = ctx
            .source
            .extra
            .graphql_query
            .as_deref()
            .filter(|s| !s.trim().is_empty())
            .ok_or_else(|| ApiSourceError::FallbackEligible {
                reason: "graphql adapter missing query in config".to_owned(),
            })?;
        let var_name = ctx.source.extra.graphql_id_var.as_deref().unwrap_or("id");
        let parsed_id = if ctx.source.extra.id_is_numeric {
            let parsed = content_id
                .parse::<i64>()
                .map_err(|_| ApiSourceError::NotFound {
                    host: ctx.source.host.clone(),
                    content_id: content_id.to_owned(),
                })?;
            json!(parsed)
        } else {
            json!(content_id)
        };
        let mut vars = serde_json::Map::new();
        vars.insert(var_name.to_owned(), parsed_id);
        let body = json!({ "query": query, "variables": Value::Object(vars) });
        let resp = execute_json_request(
            ctx.client,
            ctx.source,
            ctx.rate_limiter,
            ApiHttpCall {
                method: Method::POST,
                url: ctx.source.api_base.clone(),
                endpoint: "series_metadata",
                body: Some(body),
                content_id,
            },
            ctx.timing,
            ctx.cancel,
        )
        .await?;
        let series = parse_metadata_response(ctx, content_id, &resp)?;
        ctx.cache
            .put_series(
                cache_key,
                series.clone(),
                ctx.source.cache_ttls.metadata_secs,
            )
            .await;
        Ok(series)
    }

    async fn fetch_chapter(
        &self,
        _ctx: &ApiAdapterContext<'_>,
        _chapter_id: &str,
        _lang: Option<&str>,
    ) -> Result<ApiChapterResult, ApiSourceError> {
        Err(ApiSourceError::ExternalOrEmptyChapter {
            external_url: None,
            message: "Metadata database source has no hosted chapter pages.".to_owned(),
        })
    }
}

pub(crate) struct MetadataRestAdapter;

#[async_trait]
impl ApiSourceAdapter for MetadataRestAdapter {
    async fn fetch_series(
        &self,
        ctx: &ApiAdapterContext<'_>,
        content_id: &str,
        _lang: Option<&str>,
    ) -> Result<ApiSeriesResult, ApiSourceError> {
        let cache_key = format!("meta_rest:{}:{content_id}", ctx.source.host);
        if let Some(cached) = ctx.cache.get_series(&cache_key).await {
            return Ok(cached);
        }
        let endpoint_tpl = ctx
            .source
            .extra
            .series_endpoint_template
            .as_deref()
            .filter(|s| !s.trim().is_empty())
            .ok_or_else(|| ApiSourceError::FallbackEligible {
                reason: "metadata rest adapter missing series_endpoint_template".to_owned(),
            })?;
        let rendered = endpoint_tpl
            .replace(
                "{api_base}",
                ctx.source.api_base.as_str().trim_end_matches('/'),
            )
            .replace("{id}", content_id);
        let url = Url::parse(&rendered).map_err(|_| ApiSourceError::FallbackEligible {
            reason: "invalid metadata rest endpoint url".to_owned(),
        })?;
        let resp = execute_json_request(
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
        let series = parse_metadata_response(ctx, content_id, &resp)?;
        ctx.cache
            .put_series(
                cache_key,
                series.clone(),
                ctx.source.cache_ttls.metadata_secs,
            )
            .await;
        Ok(series)
    }

    async fn fetch_chapter(
        &self,
        _ctx: &ApiAdapterContext<'_>,
        _chapter_id: &str,
        _lang: Option<&str>,
    ) -> Result<ApiChapterResult, ApiSourceError> {
        Err(ApiSourceError::ExternalOrEmptyChapter {
            external_url: None,
            message: "Metadata database source has no hosted chapter pages.".to_owned(),
        })
    }
}

fn parse_metadata_response(
    ctx: &ApiAdapterContext<'_>,
    content_id: &str,
    root: &Value,
) -> Result<ApiSeriesResult, ApiSourceError> {
    let item = match ctx.source.extra.metadata_item_path.as_deref() {
        Some(ptr) if !ptr.is_empty() => root.pointer(ptr),
        _ => Some(root),
    }
    .filter(|v| !v.is_null())
    .ok_or_else(|| ApiSourceError::NotFound {
        host: ctx.source.host.clone(),
        content_id: content_id.to_owned(),
    })?;
    let mut titles = Vec::new();
    for ptr in &ctx.source.extra.metadata_title_paths {
        if let Some(node) = item.pointer(ptr) {
            collect_strings(node, &mut titles);
        }
    }
    let title = titles
        .first()
        .cloned()
        .ok_or_else(|| ApiSourceError::FallbackEligible {
            reason: "metadata response missing title".to_owned(),
        })?;
    let alt_titles = titles.into_iter().skip(1).collect();
    let synopsis = ctx
        .source
        .extra
        .metadata_synopsis_path
        .as_deref()
        .and_then(|p| item.pointer(p))
        .and_then(Value::as_str)
        .map(strip_html_markup)
        .unwrap_or_default();
    let cover_url = ctx
        .source
        .extra
        .metadata_cover_path
        .as_deref()
        .and_then(|p| item.pointer(p))
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| s.starts_with("http://") || s.starts_with("https://"))
        .map(str::to_owned);
    let mut tags = Vec::new();
    if let Some(tags_ptr) = ctx.source.extra.metadata_tags_path.as_deref()
        && let Some(arr) = item.pointer(tags_ptr).and_then(Value::as_array)
    {
        let name_field = ctx.source.extra.metadata_tag_name_field.as_deref();
        for entry in arr {
            let val = match name_field {
                Some(field) if !field.is_empty() => entry.pointer(field).and_then(Value::as_str),
                _ => entry.as_str(),
            };
            if let Some(clean) = val.map(str::trim).filter(|s| !s.is_empty()) {
                tags.push(clean.to_owned());
            }
        }
    }
    Ok(ApiSeriesResult {
        canonical_url: ctx.request_url.to_owned(),
        title,
        synopsis,
        tags,
        alt_titles,
        cover_url,
        chapters: Vec::new(),
        metadata_only: true,
        notice: Some(
            "Metadata-only database source: no readable chapters available via API.".to_owned(),
        ),
    })
}

fn collect_strings(node: &Value, out: &mut Vec<String>) {
    match node {
        Value::String(s) => {
            let clean = s.trim();
            if !clean.is_empty() && !out.iter().any(|x| x.eq_ignore_ascii_case(clean)) {
                out.push(clean.to_owned());
            }
        }
        Value::Array(arr) => {
            for item in arr {
                collect_strings(item, out);
            }
        }
        Value::Object(map) => {
            for item in map.values() {
                collect_strings(item, out);
            }
        }
        _ => {}
    }
}

fn extract_string_or_array(node: Option<&Value>) -> Vec<String> {
    let mut out = Vec::new();
    if let Some(v) = node {
        collect_strings(v, &mut out);
    }
    out
}

#[expect(
    dead_code,
    reason = "helper re-exported for adapter chapter navigation tests"
)]
pub(crate) fn find_chapter_neighbors(
    chapters: &[ApiChapterRef],
    target_id: &str,
) -> (Option<String>, Option<String>) {
    find_prev_next_urls(chapters, target_id)
}
