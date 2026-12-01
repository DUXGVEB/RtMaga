//! Official `GANMA!` (`ganma.jp`) adapter.
//!
//! Supports `/web/magazine/<alias>` series pages, `/web/viewer/<alias>/<story_id>` chapter pages,
//! JSON API parsing (`/api/2.2/magazines/<alias>`), `X-From` / `Referer` header rules,
//! `Free`/`WaitFree`/`Locked` premium episode states, and age rating normalization.

use async_trait::async_trait;
use scraper::Html;
use serde_json::Value;
use url::Url;

use crate::diagnostics::ExtractionStrategyKind;
use crate::error::ScrapeError;
use crate::http::HttpClient;
use crate::model::{Chapter, ChapterRef, Manga, PageImage, Resolved, SiteId};
use crate::parse::dom::abs_url;
use crate::recognize::UrlKind;
use crate::source::jp::{
    classify_jp_access_state, extract_episode_number_jp, extract_jp_catalog_page,
    finalize_chapter_order, host_in_domains, jp_image_headers, json_bool, json_str, json_u64,
    normalize_jp_age_rating, path_segments, paywall_error, portal_by_id,
};
use crate::source::{AdapterAuthSupport, AdapterMetadata, Source};

const DOMAINS: &[&str] = &["ganma.jp", "www.ganma.jp"];

/// Dedicated source adapter for `GANMA!` (`ganma.jp`).
#[derive(Debug, Default, Clone, Copy)]
pub struct GanmaSource;

/// Classifies a `GANMA!` URL into its semantic [`UrlKind`].
#[must_use]
pub fn classify_url(url: &Url) -> UrlKind {
    let segs = path_segments(url);
    match segs.as_slice() {
        [] => UrlKind::WebsiteHome,
        ["web", "viewer", alias, story_id, ..] if !alias.is_empty() && !story_id.is_empty() => {
            UrlKind::ChapterPage
        }
        ["web", "magazine", alias, ..] if !alias.is_empty() => UrlKind::MangaDetail,
        ["web", "search", ..] | ["search", ..] => UrlKind::SearchPage,
        ["web", ..] => UrlKind::CatalogPage,
        [alias] if !alias.is_empty() => UrlKind::MangaDetail,
        _ => UrlKind::CatalogPage,
    }
}

/// Extracts `(alias, optional_story_id)` from a `GANMA!` URL.
#[must_use]
pub fn extract_alias_and_story(url: &Url) -> Option<(String, Option<String>)> {
    let segs = path_segments(url);
    match segs.as_slice() {
        ["web", "viewer", alias, story_id, ..] => {
            Some(((*alias).to_owned(), Some((*story_id).to_owned())))
        }
        ["web", "magazine", alias, ..] => Some(((*alias).to_owned(), None)),
        [alias] if *alias != "web" && *alias != "search" => Some(((*alias).to_owned(), None)),
        _ => None,
    }
}

/// Parses a `GANMA!` magazine JSON API response into [`Manga`].
///
/// # Errors
///
/// Returns [`ScrapeError::ApiFailure`] if the JSON payload is invalid or missing magazine fields.
pub fn parse_magazine_json(
    json_text: &str,
    page_url: &Url,
    alias: &str,
) -> Result<Manga, ScrapeError> {
    let val: Value = serde_json::from_str(json_text).map_err(|e| ScrapeError::ApiFailure {
        service: "ganma".to_owned(),
        url: page_url.as_str().to_owned(),
        status: None,
        detail: format!("invalid GANMA magazine JSON: {e}"),
    })?;

    let root = val.get("root").unwrap_or(&val);
    let title = json_str(root, &["title", "name"])
        .ok_or_else(|| ScrapeError::NotRecognized {
            url: page_url.clone(),
            reason: "missing_ganma_title",
        })?
        .to_owned();
    let cover = root
        .pointer("/rectangleImage/url")
        .or_else(|| root.pointer("/squareImage/url"))
        .and_then(Value::as_str)
        .or_else(|| json_str(root, &["imageUrl", "thumbnail"]))
        .and_then(|s| abs_url(page_url, s));

    let items = root
        .get("items")
        .or_else(|| root.get("storyItems"))
        .and_then(Value::as_array);
    let chapters = finalize_chapter_order(parse_ganma_items(items, page_url, alias));

    let mut manga = Manga::minimal(
        page_url.clone(),
        SiteId::known("ganma"),
        title.clone(),
        cover,
        chapters,
    );
    manga.source_id = Some(format!("ganma:{alias}"));
    manga.description = json_str(root, &["overview", "description"]).map(str::to_owned);
    if let Some(author) = root
        .pointer("/author/penName")
        .and_then(Value::as_str)
        .or_else(|| json_str(root, &["author"]))
    {
        manga.authors = vec![author.to_owned()];
    }
    let raw_rating = json_str(root, &["ageRating", "rating"])
        .or_else(|| json_bool(root, &["isAdult"]).filter(|&b| b).map(|_| "18+"));
    manga.age_rating = normalize_jp_age_rating(raw_rating, &manga.tags, &title);
    manga.language = Some("ja".to_owned());
    manga.available_languages = vec!["ja".to_owned()];
    manga.scanlation_group = Some("GANMA!".to_owned());
    Ok(manga)
}

fn parse_ganma_items(items: Option<&Vec<Value>>, page_url: &Url, alias: &str) -> Vec<ChapterRef> {
    let Some(list) = items else {
        return Vec::new();
    };
    let mut out = Vec::new();
    for item in list {
        let Some(story_id) = json_str(item, &["id", "storyId"]) else {
            continue;
        };
        let Some(ep_url) = abs_url(page_url, &format!("/web/viewer/{alias}/{story_id}")) else {
            continue;
        };
        let title = json_str(item, &["title", "name"]).unwrap_or("Story");
        let sub = json_str(item, &["subtitle"]).unwrap_or("");
        let name = if sub.is_empty() {
            title.to_owned()
        } else {
            format!("{title} {sub}")
        };
        let kind = json_str(item, &["kind", "accessKind", "status"]);
        let is_free = json_bool(item, &["isFree"]);
        let is_wait_free = json_bool(item, &["isWaitFree", "waitFree"]);
        let point = json_u64(item, &["point", "price"]);
        let wait_free_at =
            json_str(item, &["freeReleaseAt", "waitFreeAt", "releaseAt"]).map(str::to_owned);

        let mut ch = ChapterRef::simple(ep_url, name.clone(), extract_episode_number_jp(&name));
        ch.source_id = Some(format!("ganma:{story_id}"));
        ch.access_state = classify_jp_access_state(is_free, is_wait_free, point, kind);
        ch.wait_free_at = wait_free_at;
        ch.published_at = json_str(item, &["releaseAt", "publishedAt"]).map(str::to_owned);
        ch.language = Some("ja".to_owned());
        ch.scanlation_group = Some("GANMA!".to_owned());
        out.push(ch);
    }
    out
}

/// Parses a `GANMA!` story viewer JSON payload (either single story or magazine response filtered
/// by `story_id`) into [`Chapter`].
///
/// # Errors
///
/// Returns [`ScrapeError`] with `PaywallOrSubscriptionRequired` for premium/locked stories or
/// [`ScrapeError::MissingImages`] when zero page images exist.
pub fn parse_story_json(
    json_text: &str,
    story_url: &Url,
    story_id: &str,
) -> Result<Chapter, ScrapeError> {
    let val: Value = serde_json::from_str(json_text).map_err(|e| ScrapeError::ApiFailure {
        service: "ganma".to_owned(),
        url: story_url.as_str().to_owned(),
        status: None,
        detail: format!("invalid GANMA story JSON: {e}"),
    })?;

    let root = val.get("root").unwrap_or(&val);
    let target = root
        .get("items")
        .or_else(|| root.get("storyItems"))
        .and_then(Value::as_array)
        .and_then(|arr| {
            arr.iter()
                .find(|it| json_str(it, &["id", "storyId"]) == Some(story_id))
        })
        .unwrap_or(root);

    let access_state = classify_jp_access_state(
        json_bool(target, &["isFree"]),
        json_bool(target, &["isWaitFree", "waitFree"]),
        json_u64(target, &["point", "price"]),
        json_str(target, &["kind", "accessKind", "status"]),
    );

    let page_obj = target.get("page").unwrap_or(target);
    let base_url = json_str(page_obj, &["baseUrl"]).unwrap_or("");
    let token = json_str(page_obj, &["token"]).unwrap_or("");
    let headers = jp_image_headers(story_url, &[("X-From", "https://ganma.jp/web")]);

    let mut images = Vec::new();
    if let Some(files) = page_obj.get("files").and_then(Value::as_array) {
        for f in files {
            let Some(file_name) = f.as_str().or_else(|| json_str(f, &["url", "file"])) else {
                continue;
            };
            let full = if file_name.starts_with("http://") || file_name.starts_with("https://") {
                file_name.to_owned()
            } else if !base_url.is_empty() {
                if token.is_empty() {
                    format!("{}/{file_name}", base_url.trim_end_matches('/'))
                } else {
                    format!("{}/{file_name}?{token}", base_url.trim_end_matches('/'))
                }
            } else {
                continue;
            };
            if let Ok(u) = Url::parse(&full) {
                images.push(PageImage {
                    url: u,
                    fallbacks: Vec::new(),
                    referer: story_url.clone(),
                    descramble: None,
                    headers: headers.clone(),
                });
            }
        }
    }

    if images.is_empty() {
        if access_state.is_restricted() {
            return Err(paywall_error(
                story_url,
                "GANMA! story requires wait-for-free or premium membership",
            ));
        }
        return Err(ScrapeError::MissingImages {
            url: story_url.clone(),
        });
    }

    Ok(Chapter {
        url: story_url.clone(),
        name: json_str(target, &["title", "name"])
            .unwrap_or("Story")
            .to_owned(),
        images,
        prev: None,
        next: None,
        manga_url: None,
    })
}

#[async_trait]
impl Source for GanmaSource {
    fn id(&self) -> &'static str {
        "ganma"
    }

    fn metadata(&self) -> AdapterMetadata {
        AdapterMetadata {
            id: "ganma",
            name: "GANMA!",
            version: "1.0.0",
            domains: DOMAINS,
            auth_support: AdapterAuthSupport::OptionalUserSession,
            strategies: &[
                ExtractionStrategyKind::SiteAdapter,
                ExtractionStrategyKind::StructuredDataAndApi,
            ],
            known_limitations: &["GANMA! Premium early-access episodes report locked state"],
        }
    }

    fn matches(&self, url: &Url) -> bool {
        host_in_domains(url, DOMAINS)
    }

    async fn resolve(&self, http: &HttpClient, url: &Url) -> Result<Resolved, ScrapeError> {
        let kind = classify_url(url);
        if let Some((alias, maybe_story)) = extract_alias_and_story(url) {
            let api_url = Url::parse(&format!("https://ganma.jp/api/2.2/magazines/{alias}"))
                .map_err(|e| ScrapeError::InvalidUrl(e.to_string()))?;
            let resp = http
                .fetch_text_with_headers(
                    &api_url,
                    &[
                        ("Accept", "application/json"),
                        ("X-From", "https://ganma.jp/web"),
                        ("Referer", "https://ganma.jp/web"),
                    ],
                    "ganma",
                )
                .await?;
            let manga = parse_magazine_json(&resp.html, url, &alias)?;
            if let Some(story_id) = maybe_story {
                let target_suffix = format!("/{story_id}");
                let at = manga
                    .chapters
                    .iter()
                    .find(|c| c.url.path().ends_with(&target_suffix))
                    .cloned()
                    .unwrap_or_else(|| ChapterRef::simple(url.clone(), story_id, None));
                return Ok(Resolved::Chapter {
                    manga: Box::new(manga),
                    at: Box::new(at),
                });
            }
            return Ok(Resolved::Manga(Box::new(manga)));
        }

        let page = http.fetch_html(url).await?;
        let doc = Html::parse_document(&page.html);
        let portal = portal_by_id("ganma").expect("ganma portal registered");
        let cat = extract_jp_catalog_page(&doc, &page.final_url, portal, kind, |p| {
            p.starts_with("/web/magazine/")
        });
        if cat.entries.is_empty() {
            return Err(ScrapeError::NotRecognized {
                url: page.final_url,
                reason: "empty_ganma_catalog",
            });
        }
        Ok(Resolved::Catalog(Box::new(cat)))
    }

    async fn chapter(&self, http: &HttpClient, url: &Url) -> Result<Chapter, ScrapeError> {
        let (alias, Some(story_id)) =
            extract_alias_and_story(url).ok_or_else(|| ScrapeError::NotRecognized {
                url: url.clone(),
                reason: "missing_ganma_story_route",
            })?
        else {
            return Err(ScrapeError::NotRecognized {
                url: url.clone(),
                reason: "missing_ganma_story_id",
            });
        };
        let api_url = Url::parse(&format!("https://ganma.jp/api/2.2/magazines/{alias}"))
            .map_err(|e| ScrapeError::InvalidUrl(e.to_string()))?;
        let resp = http
            .fetch_text_with_headers(
                &api_url,
                &[
                    ("Accept", "application/json"),
                    ("X-From", "https://ganma.jp/web"),
                    ("Referer", url.as_str()),
                ],
                "ganma",
            )
            .await?;
        parse_story_json(&resp.html, url, &story_id)
    }
}
