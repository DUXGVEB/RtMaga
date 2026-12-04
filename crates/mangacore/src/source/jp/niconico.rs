//! Official `Niconico Manga` / `Niconico Seiga` (`manga.nicovideo.jp` &
//! `seiga.nicovideo.jp/manga/`) adapter.
//!
//! Supports series pages (`/comic/<id>`, `/manga/<id>`), chapter viewer pages (`/watch/<id>`),
//! DRM `XorMask` (`meta.drm_hash`) descrambling, `Free`/`WaitFree`/`Locked` access states, and
//! age rating normalization.

use std::sync::LazyLock;

use async_trait::async_trait;
use scraper::{Html, Selector};
use serde_json::Value;
use url::Url;

use crate::diagnostics::ExtractionStrategyKind;
use crate::error::ScrapeError;
use crate::http::HttpClient;
use crate::model::{Chapter, ChapterRef, DescrambleSpec, Manga, PageImage, Resolved, SiteId};
use crate::parse::dom::{abs_url, clean_text};
use crate::recognize::UrlKind;
use crate::source::jp::{
    classify_jp_access_state, extract_episode_number_jp, extract_jp_catalog_page,
    extract_og_description, extract_og_image, extract_og_title, finalize_chapter_order,
    find_matching_chapter_ref, jp_image_headers, json_bool, json_str, json_u64,
    normalize_jp_age_rating, path_segments, paywall_error, portal_by_id,
};
use crate::source::{AdapterAuthSupport, AdapterMetadata, Source};

const DOMAINS: &[&str] = &[
    "manga.nicovideo.jp",
    "sp.manga.nicovideo.jp",
    "seiga.nicovideo.jp",
];

static EPISODE_ITEM_SEL: LazyLock<Selector> = LazyLock::new(|| {
    Selector::parse("li.episode_item, .episode_item, a[href*='/watch/']")
        .expect("static niconico episode selector is valid")
});

static LINK_SEL: LazyLock<Selector> =
    LazyLock::new(|| Selector::parse("a[href]").expect("static link selector is valid"));

/// Dedicated source adapter for `Niconico Manga` and `Niconico Seiga` (`/manga/`).
#[derive(Debug, Default, Clone, Copy)]
pub struct NiconicoMangaSource;

/// Returns `true` if `url` targets `Niconico Manga` or `seiga.nicovideo.jp/manga/...`.
#[must_use]
pub fn matches_niconico_url(url: &Url) -> bool {
    let Some(host) = url.host_str().map(str::to_ascii_lowercase) else {
        return false;
    };
    if matches!(
        host.as_str(),
        "manga.nicovideo.jp" | "sp.manga.nicovideo.jp"
    ) {
        return true;
    }
    host == "seiga.nicovideo.jp" && url.path().starts_with("/manga")
}

/// Classifies a `Niconico Manga` / `Seiga` URL into its semantic [`UrlKind`].
#[must_use]
pub fn classify_url(url: &Url) -> UrlKind {
    let segs = path_segments(url);
    match segs.as_slice() {
        [] | ["manga"] => UrlKind::WebsiteHome,
        ["comic" | "manga", id, ..] if !id.is_empty() && *id != "list" => UrlKind::MangaDetail,
        ["watch", id, ..] if !id.is_empty() => UrlKind::ChapterPage,
        ["search", ..] => UrlKind::SearchPage,
        _ => UrlKind::CatalogPage,
    }
}

/// Extracts the watch episode ID from `/watch/<id>`.
#[must_use]
pub fn extract_watch_id(url: &Url) -> Option<String> {
    let segs = path_segments(url);
    match segs.as_slice() {
        ["watch", id, ..] if !id.is_empty() => Some(id.strip_prefix("mg").unwrap_or(id).to_owned()),
        _ => None,
    }
}

/// Parses a `Niconico Manga` series HTML page (`/comic/<id>` or `/manga/<id>`) into [`Manga`].
///
/// # Errors
///
/// Returns [`ScrapeError::NotRecognized`] if title or episodes are absent.
pub fn parse_series_html(html: &str, page_url: &Url) -> Result<Manga, ScrapeError> {
    let doc = Html::parse_document(html);
    let title = extract_og_title(&doc).ok_or_else(|| ScrapeError::NotRecognized {
        url: page_url.clone(),
        reason: "missing_niconico_series_title",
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
        if !href.contains("/watch/") {
            continue;
        }
        let Some(ep_url) = abs_url(page_url, href) else {
            continue;
        };
        let name = item
            .value()
            .attr("data-title")
            .map(clean_text)
            .filter(|s| !s.is_empty())
            .unwrap_or_else(|| clean_text(&item.text().collect::<String>()));
        let clean_name = if name.is_empty() {
            "Episode".to_owned()
        } else {
            name
        };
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
        let access_label = item
            .value()
            .attr("data-access")
            .or_else(|| item.value().attr("class"));
        let wait_free_at = item
            .value()
            .attr("data-wait-free-at")
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(str::to_owned);

        let mut ch = ChapterRef::simple(
            ep_url,
            clean_name.clone(),
            extract_episode_number_jp(&clean_name),
        );
        ch.access_state = classify_jp_access_state(is_free, is_wait_free, point, access_label);
        ch.wait_free_at = wait_free_at;
        ch.language = Some("ja".to_owned());
        ch.scanlation_group = Some("Niconico Manga".to_owned());
        chapters.push(ch);
    }

    let chapters = finalize_chapter_order(chapters);
    if chapters.is_empty() {
        return Err(ScrapeError::NotRecognized {
            url: page_url.clone(),
            reason: "missing_niconico_episodes",
        });
    }

    let mut manga = Manga::minimal(
        page_url.clone(),
        SiteId::known("niconico_manga"),
        title.clone(),
        extract_og_image(&doc, page_url),
        chapters,
    );
    manga.description = extract_og_description(&doc);
    manga.language = Some("ja".to_owned());
    manga.available_languages = vec!["ja".to_owned()];
    manga.scanlation_group = Some("Niconico Manga".to_owned());
    let rating_attr = doc
        .root_element()
        .value()
        .attr("data-age-rating")
        .or_else(|| html.contains("R18").then_some("18+"));
    manga.age_rating = normalize_jp_age_rating(rating_attr, &manga.tags, &title);
    Ok(manga)
}

/// Parses a `Niconico Manga` episode frames API JSON payload into [`Chapter`] with `XorMask`
/// descrambling when `drm_hash` is provided.
///
/// # Errors
///
/// Returns [`ScrapeError`] with `PaywallOrSubscriptionRequired` for locked episodes or
/// [`ScrapeError::MissingImages`] if zero frames exist.
pub fn parse_frames_json(json_text: &str, watch_url: &Url) -> Result<Chapter, ScrapeError> {
    let val: Value = serde_json::from_str(json_text).map_err(|e| ScrapeError::ApiFailure {
        service: "niconico_manga".to_owned(),
        url: watch_url.as_str().to_owned(),
        status: None,
        detail: format!("invalid Niconico frames JSON: {e}"),
    })?;

    let meta = val.get("meta").unwrap_or(&val);
    let status = json_u64(meta, &["status"]).unwrap_or(200);
    let message = json_str(meta, &["message", "error"]);
    let access_state = classify_jp_access_state(
        json_bool(meta, &["is_free"]),
        json_bool(meta, &["is_wait_free"]),
        json_u64(meta, &["point"]),
        message,
    );

    let frames = val
        .pointer("/data/result")
        .or_else(|| val.pointer("/data/frames"))
        .or_else(|| val.get("frames"))
        .and_then(Value::as_array);
    let headers = jp_image_headers(watch_url, &[]);

    let mut images = Vec::new();
    if let Some(items) = frames {
        for frame in items {
            let fmeta = frame.get("meta").unwrap_or(frame);
            let Some(raw_url) = json_str(fmeta, &["source_url", "image_url", "url"]) else {
                continue;
            };
            let Some(img_url) = abs_url(watch_url, raw_url) else {
                continue;
            };
            let descramble =
                json_str(fmeta, &["drm_hash", "xor_key"]).map(|hex| DescrambleSpec::XorMask {
                    key_hex: hex.to_owned(),
                });
            images.push(PageImage {
                url: img_url,
                fallbacks: Vec::new(),
                referer: watch_url.clone(),
                descramble,
                headers: headers.clone(),
            });
        }
    }

    if images.is_empty() {
        if status == 402 || status == 403 || access_state.is_restricted() {
            return Err(paywall_error(
                watch_url,
                message.unwrap_or("Niconico Manga episode is locked or requires wait-for-free"),
            ));
        }
        return Err(ScrapeError::MissingImages {
            url: watch_url.clone(),
        });
    }

    Ok(Chapter {
        url: watch_url.clone(),
        name: json_str(&val, &["title"]).unwrap_or("Episode").to_owned(),
        images,
        prev: json_str(&val, &["prev_url"]).and_then(|u| abs_url(watch_url, u)),
        next: json_str(&val, &["next_url"]).and_then(|u| abs_url(watch_url, u)),
        manga_url: json_str(&val, &["comic_url"]).and_then(|u| abs_url(watch_url, u)),
    })
}

#[async_trait]
impl Source for NiconicoMangaSource {
    fn id(&self) -> &'static str {
        "niconico_manga"
    }

    fn metadata(&self) -> AdapterMetadata {
        AdapterMetadata {
            id: "niconico_manga",
            name: "Niconico Manga",
            version: "1.0.0",
            domains: DOMAINS,
            auth_support: AdapterAuthSupport::OptionalUserSession,
            strategies: &[
                ExtractionStrategyKind::SiteAdapter,
                ExtractionStrategyKind::StructuredDataAndApi,
            ],
            known_limitations: &["Supports Niconico Seiga DRM XOR unmasking"],
        }
    }

    fn matches(&self, url: &Url) -> bool {
        matches_niconico_url(url)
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
                let (title, og_img, parent_url) = {
                    let doc = Html::parse_document(&page.html);
                    let title = extract_og_title(&doc).unwrap_or_else(|| "Episode".to_owned());
                    let og_img = extract_og_image(&doc, &page.final_url);
                    let parent_url = doc
                        .select(&LINK_SEL)
                        .filter_map(|el| el.value().attr("href"))
                        .filter_map(|href| abs_url(&page.final_url, href))
                        .find(|u| {
                            matches_niconico_url(u) && classify_url(u) == UrlKind::MangaDetail
                        });
                    (title, og_img, parent_url)
                };
                let ch_ref = ChapterRef::simple(
                    page.final_url.clone(),
                    title.clone(),
                    extract_episode_number_jp(&title),
                );
                if let Some(series_url) = parent_url
                    && let Ok(series_page) = http.fetch_html(&series_url).await
                    && let Ok(manga) = parse_series_html(&series_page.html, &series_page.final_url)
                {
                    let at = find_matching_chapter_ref(&manga.chapters, &page.final_url, ch_ref);
                    return Ok(Resolved::Chapter {
                        manga: Box::new(manga),
                        at: Box::new(at),
                    });
                }
                let mut manga = Manga::minimal(
                    page.final_url.clone(),
                    SiteId::known("niconico_manga"),
                    title,
                    og_img,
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
                let portal =
                    portal_by_id("niconico_manga").expect("niconico_manga portal registered");
                let cat = extract_jp_catalog_page(&doc, &page.final_url, portal, kind, |p| {
                    p.starts_with("/comic/") || p.starts_with("/manga/")
                });
                if cat.entries.is_empty() && kind != UrlKind::SearchPage {
                    return Err(ScrapeError::NotRecognized {
                        url: page.final_url,
                        reason: "empty_niconico_catalog",
                    });
                }
                Ok(Resolved::Catalog(Box::new(cat)))
            }
        }
    }

    async fn chapter(&self, http: &HttpClient, url: &Url) -> Result<Chapter, ScrapeError> {
        let ep_id = extract_watch_id(url).ok_or_else(|| ScrapeError::NotRecognized {
            url: url.clone(),
            reason: "missing_niconico_watch_id",
        })?;
        let api_url = Url::parse(&format!(
            "https://api.nicomanga.jp/api/v1/app/manga/episodes/{ep_id}/frames"
        ))
        .map_err(|e| ScrapeError::InvalidUrl(e.to_string()))?;
        let resp = http
            .fetch_text_with_headers(
                &api_url,
                &[("Accept", "application/json"), ("Referer", url.as_str())],
                "niconico_manga",
            )
            .await?;
        parse_frames_json(&resp.html, url)
    }
}
