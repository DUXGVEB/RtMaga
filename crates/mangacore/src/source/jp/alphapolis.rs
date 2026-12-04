//! Official `AlphaPolis Official Manga` (`www.alphapolis.co.jp/manga/official` + apex) adapter.
//!
//! Scoped to `/manga/official/...`, supporting official catalog pages, series detail pages
//! (`/manga/official/<author_id>/<work_id>`), episode viewer pages
//! (`/manga/official/<author_id>/<work_id>/episode/<ep_id>`), rental/wait-free/locked access
//! states, and age rating normalization.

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
    finalize_chapter_order, find_matching_chapter_ref, jp_image_headers, json_str,
    normalize_jp_age_rating, path_segments, paywall_error, portal_by_id,
};
use crate::source::{AdapterAuthSupport, AdapterMetadata, Source};

const DOMAINS: &[&str] = &["www.alphapolis.co.jp", "alphapolis.co.jp"];

static EPISODE_ITEM_SEL: LazyLock<Selector> = LazyLock::new(|| {
    Selector::parse(".episode-unit, .manga-episode-item, a[href*='/manga/official/']")
        .expect("static AlphaPolis episode selector is valid")
});

static LINK_SEL: LazyLock<Selector> =
    LazyLock::new(|| Selector::parse("a[href]").expect("static link selector is valid"));

static PAGES_VAR_RE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?s)(?:_pages|pages)\s*=\s*(\[.*?\]);")
        .expect("static AlphaPolis pages regex is valid")
});

/// Dedicated source adapter for `AlphaPolis Official Manga`.
#[derive(Debug, Default, Clone, Copy)]
pub struct AlphaPolisSource;

/// Returns `true` if `url` targets `alphapolis.co.jp` official manga routes.
#[must_use]
pub fn matches_alphapolis_url(url: &Url) -> bool {
    let Some(host) = url.host_str().map(str::to_ascii_lowercase) else {
        return false;
    };
    if !DOMAINS.contains(&host.as_str()) {
        return false;
    }
    let path = url.path();
    path.is_empty() || path == "/" || path.starts_with("/manga/official")
}

/// Classifies an `AlphaPolis Official Manga` URL into its semantic [`UrlKind`].
#[must_use]
pub fn classify_url(url: &Url) -> UrlKind {
    let segs = path_segments(url);
    match segs.as_slice() {
        ["manga", "official", a, b, "episode", ep, ..] | ["manga", "official", a, b, ep]
            if !a.is_empty() && !b.is_empty() && !ep.is_empty() =>
        {
            UrlKind::ChapterPage
        }
        ["manga", "official", a, b] if !a.is_empty() && !b.is_empty() => UrlKind::MangaDetail,
        _ => UrlKind::CatalogPage,
    }
}

/// Parses an `AlphaPolis Official Manga` series HTML page into [`Manga`].
///
/// # Errors
///
/// Returns [`ScrapeError::NotRecognized`] if title or official episodes are absent.
pub fn parse_series_html(html: &str, page_url: &Url) -> Result<Manga, ScrapeError> {
    let doc = Html::parse_document(html);
    let title = extract_og_title(&doc).ok_or_else(|| ScrapeError::NotRecognized {
        url: page_url.clone(),
        reason: "missing_alphapolis_title",
    })?;

    let mut chapters = Vec::new();
    for item in doc.select(&EPISODE_ITEM_SEL) {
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
        let is_free = item
            .value()
            .attr("data-is-free")
            .map(|v| v == "true" || v == "1");
        let is_wait_free = item
            .value()
            .attr("data-rental")
            .or_else(|| item.value().attr("data-wait-free"))
            .map(|v| v == "true" || v == "1");
        let point = item
            .value()
            .attr("data-point")
            .and_then(|s| s.parse::<u64>().ok());
        let label = item
            .value()
            .attr("data-access")
            .or_else(|| item.value().attr("class"))
            .or(Some(name.as_str()));
        let wait_free_at = item
            .value()
            .attr("data-wait-free-at")
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(str::to_owned);

        let mut ch = ChapterRef::simple(ep_url, name.clone(), extract_episode_number_jp(&name));
        ch.access_state = classify_jp_access_state(is_free, is_wait_free, point, label);
        ch.wait_free_at = wait_free_at;
        ch.language = Some("ja".to_owned());
        ch.scanlation_group = Some("AlphaPolis".to_owned());
        chapters.push(ch);
    }

    let chapters = finalize_chapter_order(chapters);
    if chapters.is_empty() {
        return Err(ScrapeError::NotRecognized {
            url: page_url.clone(),
            reason: "missing_alphapolis_episodes",
        });
    }

    let mut manga = Manga::minimal(
        page_url.clone(),
        SiteId::known("alphapolis"),
        title.clone(),
        extract_og_image(&doc, page_url),
        chapters,
    );
    manga.description = extract_og_description(&doc);
    manga.language = Some("ja".to_owned());
    manga.available_languages = vec!["ja".to_owned()];
    manga.scanlation_group = Some("AlphaPolis".to_owned());
    let rating_hint = doc
        .root_element()
        .value()
        .attr("data-age-rating")
        .or_else(|| html.contains("R18").then_some("18+"))
        .or_else(|| html.contains("R15").then_some("suggestive"));
    manga.age_rating = normalize_jp_age_rating(rating_hint, &manga.tags, &title);
    Ok(manga)
}

/// Parses an `AlphaPolis Official Manga` episode HTML page into [`Chapter`].
///
/// # Errors
///
/// Returns [`ScrapeError`] with `PaywallOrSubscriptionRequired` for locked/rental episodes or
/// [`ScrapeError::MissingImages`] if zero page images are present.
pub fn parse_chapter_html(html: &str, chapter_url: &Url) -> Result<Chapter, ScrapeError> {
    let doc = Html::parse_document(html);
    let headers = jp_image_headers(chapter_url, &[]);
    let mut images = Vec::new();

    if let Some(caps) = PAGES_VAR_RE.captures(html)
        && let Ok(Value::Array(items)) = serde_json::from_str::<Value>(&caps[1])
    {
        for item in items {
            if let Some(src) = item
                .as_str()
                .or_else(|| json_str(&item, &["url", "image", "src"]))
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
        let lower = html.to_ascii_lowercase();
        if lower.contains("rental-required")
            || lower.contains("data-locked=\"true\"")
            || html.contains("レンタル")
            || html.contains("ポイントで購入")
        {
            return Err(paywall_error(
                chapter_url,
                "AlphaPolis official episode requires rental ticket or points",
            ));
        }
        return Err(ScrapeError::MissingImages {
            url: chapter_url.clone(),
        });
    }

    let segs = path_segments(chapter_url);
    let manga_url = match segs.as_slice() {
        ["manga", "official", a, b, ..] => {
            abs_url(chapter_url, &format!("/manga/official/{a}/{b}"))
        }
        _ => None,
    };

    let (prev, next) = extract_prev_next_from_doc(&doc, chapter_url, |p| {
        p.starts_with("/manga/official/") && p.contains("/episode/")
    });

    Ok(Chapter {
        url: chapter_url.clone(),
        name: extract_og_title(&doc).unwrap_or_else(|| "Episode".to_owned()),
        images,
        prev,
        next,
        manga_url,
    })
}

#[async_trait]
impl Source for AlphaPolisSource {
    fn id(&self) -> &'static str {
        "alphapolis"
    }

    fn metadata(&self) -> AdapterMetadata {
        AdapterMetadata {
            id: "alphapolis",
            name: "AlphaPolis Official",
            version: "1.0.0",
            domains: DOMAINS,
            auth_support: AdapterAuthSupport::OptionalUserSession,
            strategies: &[ExtractionStrategyKind::SiteAdapter],
            known_limitations: &["Rental/ticket official episodes display structured lock state"],
        }
    }

    fn matches(&self, url: &Url) -> bool {
        matches_alphapolis_url(url)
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
                    SiteId::known("alphapolis"),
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
                let portal = portal_by_id("alphapolis").expect("alphapolis portal registered");
                let cat = extract_jp_catalog_page(&doc, &page.final_url, portal, kind, |p| {
                    p.starts_with("/manga/official/")
                });
                if cat.entries.is_empty() && kind != UrlKind::SearchPage {
                    return Err(ScrapeError::NotRecognized {
                        url: page.final_url,
                        reason: "empty_alphapolis_catalog",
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
