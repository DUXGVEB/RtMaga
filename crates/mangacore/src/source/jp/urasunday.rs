//! Official `Ura Sunday` (`urasunday.com`) adapter.
//!
//! Supports `/title/<id>` series pages and `/title/<id>/<ch_id>` chapter viewer pages, extracting
//! embedded viewer `pages` arrays, `Free`/`WaitFree`/`Locked` chapter access states, and age rating.

use std::sync::LazyLock;

use async_trait::async_trait;
use regex::Regex;
use scraper::{Html, Selector};
use serde_json::Value;
use url::Url;

use crate::diagnostics::ExtractionStrategyKind;
use crate::error::ScrapeError;
use crate::http::HttpClient;
use crate::model::{Chapter, ChapterRef, Manga, PageImage, Resolved, SiteId};
use crate::parse::dom::{abs_url, clean_text};
use crate::recognize::UrlKind;
use crate::source::jp::{
    classify_jp_access_state, extract_episode_number_jp, extract_jp_catalog_page,
    extract_og_description, extract_og_image, extract_og_title, extract_prev_next_from_doc,
    finalize_chapter_order, find_matching_chapter_ref, host_in_domains, jp_image_headers, json_str,
    normalize_jp_age_rating, path_segments, paywall_error, portal_by_id,
};
use crate::source::{AdapterAuthSupport, AdapterMetadata, Source};

const DOMAINS: &[&str] = &["urasunday.com", "www.urasunday.com"];

static PAGES_JS_RE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?s)(?:const|let|var)\s+pages\s*=\s*(\[.*?\]);")
        .expect("static UraSunday pages regex is valid")
});

static SRC_URL_RE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r#"src\s*:\s*['"](https?://[^'"]+)['"]"#)
        .expect("static UraSunday src regex is valid")
});

static CHAPTER_LINK_SEL: LazyLock<Selector> = LazyLock::new(|| {
    Selector::parse(".chapter ul li, li.chapter-item, a[href*='/title/']")
        .expect("static UraSunday chapter selector is valid")
});

static LINK_SEL: LazyLock<Selector> =
    LazyLock::new(|| Selector::parse("a[href]").expect("static link selector is valid"));

/// Dedicated source adapter for `Ura Sunday` (`urasunday.com`).
#[derive(Debug, Default, Clone, Copy)]
pub struct UraSundaySource;

/// Classifies an `Ura Sunday` URL into its semantic [`UrlKind`].
#[must_use]
pub fn classify_url(url: &Url) -> UrlKind {
    let segs = path_segments(url);
    match segs.as_slice() {
        [] => UrlKind::WebsiteHome,
        ["title", id, ch, ..] if !id.is_empty() && !ch.is_empty() => UrlKind::ChapterPage,
        ["title", id] if !id.is_empty() => UrlKind::MangaDetail,
        ["search", ..] => UrlKind::SearchPage,
        _ => UrlKind::CatalogPage,
    }
}

/// Parses an `Ura Sunday` series HTML page (`/title/<id>`) into [`Manga`].
///
/// # Errors
///
/// Returns [`ScrapeError::NotRecognized`] if title or chapter entries are absent.
pub fn parse_series_html(html: &str, page_url: &Url) -> Result<Manga, ScrapeError> {
    let doc = Html::parse_document(html);
    let title = extract_og_title(&doc).ok_or_else(|| ScrapeError::NotRecognized {
        url: page_url.clone(),
        reason: "missing_urasunday_series_title",
    })?;

    let mut chapters = Vec::new();
    for item in doc.select(&CHAPTER_LINK_SEL) {
        let anchor = if item.value().name() == "a" {
            Some(item)
        } else {
            item.select(&LINK_SEL).next()
        };
        let Some(a) = anchor else {
            continue;
        };
        let Some(href) = a.value().attr("href") else {
            continue;
        };
        let Some(ep_url) = abs_url(page_url, href) else {
            continue;
        };
        if classify_url(&ep_url) != UrlKind::ChapterPage {
            continue;
        }
        let raw_name = clean_text(&item.text().collect::<String>());
        let name = if raw_name.is_empty() {
            "Episode".to_owned()
        } else {
            raw_name
        };
        let access_hint = item
            .value()
            .attr("data-access")
            .or_else(|| item.value().attr("class"))
            .or(Some(name.as_str()));
        let is_free = item
            .value()
            .attr("data-is-free")
            .map(|v| v == "true" || v == "1");
        let is_wait_free = item
            .value()
            .attr("data-wait-free")
            .map(|v| v == "true" || v == "1");
        let point = item
            .value()
            .attr("data-point")
            .and_then(|s| s.parse::<u64>().ok());
        let wait_free_at = item
            .value()
            .attr("data-wait-free-at")
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(str::to_owned);

        let mut ch = ChapterRef::simple(ep_url, name.clone(), extract_episode_number_jp(&name));
        ch.access_state = classify_jp_access_state(is_free, is_wait_free, point, access_hint);
        ch.wait_free_at = wait_free_at;
        ch.language = Some("ja".to_owned());
        ch.scanlation_group = Some("Ura Sunday".to_owned());
        chapters.push(ch);
    }

    let chapters = finalize_chapter_order(chapters);
    if chapters.is_empty() {
        return Err(ScrapeError::NotRecognized {
            url: page_url.clone(),
            reason: "missing_urasunday_chapters",
        });
    }

    let mut manga = Manga::minimal(
        page_url.clone(),
        SiteId::known("urasunday"),
        title.clone(),
        extract_og_image(&doc, page_url),
        chapters,
    );
    manga.description = extract_og_description(&doc);
    manga.language = Some("ja".to_owned());
    manga.available_languages = vec!["ja".to_owned()];
    manga.scanlation_group = Some("Ura Sunday".to_owned());
    manga.age_rating = normalize_jp_age_rating(
        doc.root_element().value().attr("data-age-rating"),
        &manga.tags,
        &title,
    );
    Ok(manga)
}

/// Parses an `Ura Sunday` chapter viewer HTML page (`/title/<id>/<ch_id>`) into [`Chapter`].
///
/// # Errors
///
/// Returns [`ScrapeError`] with `PaywallOrSubscriptionRequired` for app-only/locked chapters or
/// [`ScrapeError::MissingImages`] when zero page URLs are extracted.
pub fn parse_chapter_html(html: &str, chapter_url: &Url) -> Result<Chapter, ScrapeError> {
    let doc = Html::parse_document(html);
    let headers = jp_image_headers(chapter_url, &[]);
    let mut images = Vec::new();

    if let Some(caps) = PAGES_JS_RE.captures(html) {
        let raw_arr = &caps[1];
        if let Ok(Value::Array(items)) = serde_json::from_str::<Value>(raw_arr) {
            for item in items {
                if let Some(src) = item
                    .as_str()
                    .or_else(|| json_str(&item, &["src", "url", "image"]))
                    && let Some(u) = abs_url(chapter_url, src)
                {
                    images.push(PageImage {
                        url: u,
                        fallbacks: Vec::new(),
                        referer: chapter_url.clone(),
                        descramble: None,
                        headers: headers.clone(),
                    });
                }
            }
        }
        if images.is_empty() {
            for m in SRC_URL_RE.captures_iter(raw_arr) {
                if let Some(u) = abs_url(chapter_url, &m[1]) {
                    images.push(PageImage {
                        url: u,
                        fallbacks: Vec::new(),
                        referer: chapter_url.clone(),
                        descramble: None,
                        headers: headers.clone(),
                    });
                }
            }
        }
    }

    if images.is_empty() {
        let lower = html.to_ascii_lowercase();
        if lower.contains("paywall")
            || lower.contains("data-locked=\"true\"")
            || html.contains("先読み")
            || html.contains("アプリで読む")
        {
            return Err(paywall_error(
                chapter_url,
                "Ura Sunday chapter is locked or app-exclusive",
            ));
        }
        return Err(ScrapeError::MissingImages {
            url: chapter_url.clone(),
        });
    }

    let segs = path_segments(chapter_url);
    let manga_url = match segs.as_slice() {
        ["title", id, ..] => abs_url(chapter_url, &format!("/title/{id}")),
        _ => None,
    };
    let name = extract_og_title(&doc).unwrap_or_else(|| "Chapter".to_owned());
    let (prev, next) = extract_prev_next_from_doc(&doc, chapter_url, |p| {
        let parts: Vec<&str> = p.split('/').filter(|s| !s.is_empty()).collect();
        matches!(parts.as_slice(), ["title", _, ch, ..] if !ch.is_empty())
    });

    Ok(Chapter {
        url: chapter_url.clone(),
        name,
        images,
        prev,
        next,
        manga_url,
    })
}

#[async_trait]
impl Source for UraSundaySource {
    fn id(&self) -> &'static str {
        "urasunday"
    }

    fn metadata(&self) -> AdapterMetadata {
        AdapterMetadata {
            id: "urasunday",
            name: "Ura Sunday",
            version: "1.0.0",
            domains: DOMAINS,
            auth_support: AdapterAuthSupport::OptionalUserSession,
            strategies: &[ExtractionStrategyKind::SiteAdapter],
            known_limitations: &["SP Life / app-only chapters surface structured lock states"],
        }
    }

    fn matches(&self, url: &Url) -> bool {
        host_in_domains(url, DOMAINS)
    }

    async fn resolve(&self, http: &HttpClient, url: &Url) -> Result<Resolved, ScrapeError> {
        let kind = classify_url(url);
        let page = http.fetch_html(url).await?;
        match kind {
            UrlKind::MangaDetail => {
                let manga = parse_series_html(&page.html, &page.final_url)?;
                Ok(Resolved::Manga(Box::new(manga)))
            }
            UrlKind::ChapterPage => {
                let chapter = parse_chapter_html(&page.html, &page.final_url)?;
                let ch_ref = ChapterRef::simple(
                    page.final_url.clone(),
                    chapter.name.clone(),
                    extract_episode_number_jp(&chapter.name),
                );
                if let Some(ref series_url) = chapter.manga_url
                    && let Ok(series_page) = http.fetch_html(series_url).await
                    && let Ok(manga) = parse_series_html(&series_page.html, &series_page.final_url)
                {
                    let at = find_matching_chapter_ref(&manga.chapters, &page.final_url, ch_ref);
                    return Ok(Resolved::Chapter {
                        manga: Box::new(manga),
                        at: Box::new(at),
                    });
                }
                let mut manga = Manga::minimal(
                    chapter.manga_url.unwrap_or_else(|| page.final_url.clone()),
                    SiteId::known("urasunday"),
                    chapter.name,
                    None,
                    vec![ch_ref.clone()],
                );
                manga.language = Some("ja".to_owned());
                Ok(Resolved::Chapter {
                    manga: Box::new(manga),
                    at: Box::new(ch_ref),
                })
            }
            _ => {
                let doc = Html::parse_document(&page.html);
                let portal = portal_by_id("urasunday").expect("urasunday portal registered");
                let cat = extract_jp_catalog_page(&doc, &page.final_url, portal, kind, |p| {
                    p.starts_with("/title/")
                });
                if cat.entries.is_empty() && kind != UrlKind::SearchPage {
                    return Err(ScrapeError::NotRecognized {
                        url: page.final_url,
                        reason: "empty_urasunday_catalog",
                    });
                }
                Ok(Resolved::Catalog(Box::new(cat)))
            }
        }
    }

    async fn chapter(&self, http: &HttpClient, url: &Url) -> Result<Chapter, ScrapeError> {
        let page = http.fetch_html(url).await?;
        parse_chapter_html(&page.html, &page.final_url)
    }
}
