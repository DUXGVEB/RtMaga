//! Official `Gangan Online` (`www.ganganonline.com` + apex) adapter.
//!
//! Extracts series metadata, chapter access states (`free`/`ticket`/`point`), age rating, and
//! chapter page images from `<script id="__NEXT_DATA__">` JSON payloads.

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
    extract_og_description, extract_og_image, extract_og_title, extract_script_json_by_id,
    finalize_chapter_order, find_matching_chapter_ref, host_in_domains, jp_image_headers,
    json_bool, json_str, json_u64, normalize_jp_age_rating, path_segments, paywall_error,
    portal_by_id,
};
use crate::source::{AdapterAuthSupport, AdapterMetadata, Source};

const DOMAINS: &[&str] = &["www.ganganonline.com", "ganganonline.com"];

/// Dedicated source adapter for `Gangan Online` (`www.ganganonline.com`).
#[derive(Debug, Default, Clone, Copy)]
pub struct GanganOnlineSource;

/// Classifies a `Gangan Online` URL into its semantic [`UrlKind`].
#[must_use]
pub fn classify_url(url: &Url) -> UrlKind {
    let segs = path_segments(url);
    match segs.as_slice() {
        [] => UrlKind::WebsiteHome,
        ["title", id, "chapter", ch, ..] if !id.is_empty() && !ch.is_empty() => {
            UrlKind::ChapterPage
        }
        ["title", id, ..] if !id.is_empty() => UrlKind::MangaDetail,
        ["search", ..] => UrlKind::SearchPage,
        _ => UrlKind::CatalogPage,
    }
}

/// Parses a `Gangan Online` title HTML page (`__NEXT_DATA__`) into [`Manga`].
///
/// # Errors
///
/// Returns [`ScrapeError::NotRecognized`] if `__NEXT_DATA__` or title fields are missing.
pub fn parse_series_html(html: &str, page_url: &Url) -> Result<Manga, ScrapeError> {
    let doc = Html::parse_document(html);
    let next = extract_script_json_by_id(&doc, "__NEXT_DATA__").ok_or_else(|| {
        ScrapeError::NotRecognized {
            url: page_url.clone(),
            reason: "missing_gangan_next_data",
        }
    })?;

    let detail = next
        .pointer("/props/pageProps/data/default")
        .or_else(|| next.pointer("/props/pageProps/data"))
        .or_else(|| next.pointer("/props/pageProps/titleDetail"))
        .unwrap_or(&next);

    let title = json_str(detail, &["titleName", "title", "name"])
        .map(str::to_owned)
        .or_else(|| extract_og_title(&doc))
        .ok_or_else(|| ScrapeError::NotRecognized {
            url: page_url.clone(),
            reason: "missing_gangan_title_name",
        })?;
    let title_id = json_u64(detail, &["titleId", "id"])
        .map(|n| n.to_string())
        .or_else(|| json_str(detail, &["titleId", "id"]).map(str::to_owned));
    let cover = json_str(detail, &["imageUrl", "coverUrl", "thumbnailUrl"])
        .and_then(|s| abs_url(page_url, s))
        .or_else(|| extract_og_image(&doc, page_url));

    let ch_arr = detail
        .get("chapters")
        .or_else(|| detail.pointer("/chapterGroups/0/chapters"))
        .and_then(Value::as_array);
    let chapters =
        finalize_chapter_order(parse_gangan_chapters(ch_arr, page_url, title_id.as_deref()));

    let mut manga = Manga::minimal(
        page_url.clone(),
        SiteId::known("gangan_online"),
        title.clone(),
        cover,
        chapters,
    );
    manga.source_id = title_id.map(|id| format!("gangan_online:{id}"));
    manga.description = json_str(detail, &["description", "synopsis"])
        .map(str::to_owned)
        .or_else(|| extract_og_description(&doc));
    if let Some(author) = json_str(detail, &["author", "authorName"]) {
        manga.authors = vec![author.to_owned()];
    }
    let raw_rating = json_str(detail, &["ageRating", "rating"]).or_else(|| {
        json_bool(detail, &["isAdult"])
            .filter(|&b| b)
            .map(|_| "18+")
    });
    manga.age_rating = normalize_jp_age_rating(raw_rating, &manga.tags, &title);
    manga.language = Some("ja".to_owned());
    manga.available_languages = vec!["ja".to_owned()];
    manga.scanlation_group = Some("Gangan Online".to_owned());
    Ok(manga)
}

fn parse_gangan_chapters(
    arr: Option<&Vec<Value>>,
    page_url: &Url,
    title_id: Option<&str>,
) -> Vec<ChapterRef> {
    let Some(items) = arr else {
        return Vec::new();
    };
    let mut out = Vec::new();
    for ch in items {
        let ch_id = json_u64(ch, &["id", "chapterId"])
            .map(|n| n.to_string())
            .or_else(|| json_str(ch, &["id", "chapterId"]).map(str::to_owned));
        let url = json_str(ch, &["url", "viewerUrl"])
            .and_then(|s| abs_url(page_url, s))
            .or_else(|| {
                let cid = ch_id.as_deref()?;
                let tid = title_id?;
                abs_url(page_url, &format!("/title/{tid}/chapter/{cid}"))
            });
        let Some(ep_url) = url else {
            continue;
        };
        let main = json_str(ch, &["mainText", "title", "name"]).unwrap_or("Chapter");
        let sub = json_str(ch, &["subText"]).unwrap_or("");
        let name = if sub.is_empty() {
            main.to_owned()
        } else {
            format!("{main} {sub}")
        };

        let status = json_str(ch, &["status", "accessStatus", "appStatus"]);
        let is_free = json_bool(ch, &["isFree"]);
        let is_wait_free = json_bool(ch, &["isWaitFree", "waitFree", "hasFreeTicket"]);
        let point = json_u64(ch, &["point", "coin", "price"]);
        let wait_free_at =
            json_str(ch, &["waitFreeAt", "freeAt", "publishingPeriod"]).map(str::to_owned);

        let mut cref = ChapterRef::simple(ep_url, name.clone(), extract_episode_number_jp(&name));
        cref.source_id = ch_id.map(|id| format!("gangan_online:{id}"));
        cref.access_state = classify_jp_access_state(is_free, is_wait_free, point, status);
        cref.wait_free_at = wait_free_at;
        cref.published_at = json_str(ch, &["publishingPeriod", "publishedAt"]).map(str::to_owned);
        cref.language = Some("ja".to_owned());
        cref.scanlation_group = Some("Gangan Online".to_owned());
        out.push(cref);
    }
    out
}

/// Parses a `Gangan Online` chapter HTML page (`__NEXT_DATA__`) into [`Chapter`].
///
/// # Errors
///
/// Returns [`ScrapeError`] with `PaywallOrSubscriptionRequired` for locked chapters or
/// [`ScrapeError::MissingImages`] if zero pages are present.
pub fn parse_chapter_html(html: &str, chapter_url: &Url) -> Result<Chapter, ScrapeError> {
    let doc = Html::parse_document(html);
    let next = extract_script_json_by_id(&doc, "__NEXT_DATA__").ok_or_else(|| {
        ScrapeError::NotRecognized {
            url: chapter_url.clone(),
            reason: "missing_gangan_chapter_next_data",
        }
    })?;

    let viewer = next
        .pointer("/props/pageProps/data")
        .or_else(|| next.pointer("/props/pageProps/chapterViewer"))
        .unwrap_or(&next);

    let access_state = classify_jp_access_state(
        json_bool(viewer, &["isFree"]),
        json_bool(viewer, &["isWaitFree", "hasFreeTicket"]),
        json_u64(viewer, &["point", "coin"]),
        json_str(viewer, &["status", "accessStatus"]),
    );

    let pages = viewer
        .get("pages")
        .or_else(|| viewer.pointer("/chapterViewer/pages"))
        .and_then(Value::as_array);
    let headers = jp_image_headers(chapter_url, &[]);

    let mut images = Vec::new();
    if let Some(items) = pages {
        for page in items {
            let raw = page
                .pointer("/image/imageUrl")
                .and_then(Value::as_str)
                .or_else(|| json_str(page, &["imageUrl", "url", "src"]));
            let Some(u) = raw.and_then(|s| abs_url(chapter_url, s)) else {
                continue;
            };
            images.push(PageImage {
                url: u,
                fallbacks: Vec::new(),
                referer: chapter_url.clone(),
                descramble: None,
                headers: headers.clone(),
            });
        }
    }

    if images.is_empty() {
        if access_state.is_restricted() {
            return Err(paywall_error(
                chapter_url,
                "Gangan Online chapter requires ticket or point unlock",
            ));
        }
        return Err(ScrapeError::MissingImages {
            url: chapter_url.clone(),
        });
    }

    let name = json_str(viewer, &["chapterName", "title", "name"])
        .map(str::to_owned)
        .or_else(|| extract_og_title(&doc))
        .unwrap_or_else(|| "Chapter".to_owned());

    let segs = path_segments(chapter_url);
    let manga_url = json_u64(viewer, &["titleId"])
        .and_then(|tid| abs_url(chapter_url, &format!("/title/{tid}")))
        .or_else(|| match segs.as_slice() {
            ["title", id, ..] if !id.is_empty() => abs_url(chapter_url, &format!("/title/{id}")),
            _ => None,
        });

    Ok(Chapter {
        url: chapter_url.clone(),
        name,
        images,
        prev: json_str(viewer, &["prevChapterUrl"]).and_then(|u| abs_url(chapter_url, u)),
        next: json_str(viewer, &["nextChapterUrl"]).and_then(|u| abs_url(chapter_url, u)),
        manga_url,
    })
}

#[async_trait]
impl Source for GanganOnlineSource {
    fn id(&self) -> &'static str {
        "gangan_online"
    }

    fn metadata(&self) -> AdapterMetadata {
        AdapterMetadata {
            id: "gangan_online",
            name: "Gangan Online",
            version: "1.0.0",
            domains: DOMAINS,
            auth_support: AdapterAuthSupport::OptionalUserSession,
            strategies: &[
                ExtractionStrategyKind::SiteAdapter,
                ExtractionStrategyKind::StructuredDataAndApi,
            ],
            known_limitations: &["App-exclusive and point-gated chapters report locked state"],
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
                    SiteId::known("gangan_online"),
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
                let portal =
                    portal_by_id("gangan_online").expect("gangan_online portal registered");
                let mut cat = extract_jp_catalog_page(&doc, &page.final_url, portal, kind, |p| {
                    p.starts_with("/title/")
                });
                if cat.entries.is_empty()
                    && let Some(next) = extract_script_json_by_id(&doc, "__NEXT_DATA__")
                {
                    cat.entries = crate::source::jp::extract_jp_catalog_entries_from_json(
                        &next,
                        &page.final_url,
                        "gangan_online",
                        &["titleId", "id"],
                        &["titleName", "title", "name"],
                        &["imageUrl", "coverUrl", "thumbnailUrl"],
                        |id| format!("/title/{id}"),
                    );
                }
                if cat.entries.is_empty() && kind != UrlKind::SearchPage {
                    return Err(ScrapeError::NotRecognized {
                        url: page.final_url,
                        reason: "empty_gangan_catalog",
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
