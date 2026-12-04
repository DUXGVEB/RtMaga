//! Official `Manga Library Z` / `MangaZ` (`www.mangaz.com` + apex) adapter.
//!
//! Supports `/series/detail/<id>`, `/book/detail/<id>`, `/virgo/view/<id>`, viewer JSON
//! `TilePermutation` descrambling, `Free`/`WaitFree`/`Locked` access states, and age rating.

use std::sync::LazyLock;

use async_trait::async_trait;
use scraper::{Html, Selector};
use serde_json::Value;
use url::Url;

use crate::descramble::{parse_comici_tile_order, seeded_tile_order};
use crate::diagnostics::ExtractionStrategyKind;
use crate::error::ScrapeError;
use crate::http::HttpClient;
use crate::model::{Chapter, ChapterRef, DescrambleSpec, Manga, PageImage, Resolved, SiteId};
use crate::parse::dom::{abs_url, clean_text};
use crate::recognize::UrlKind;
use crate::source::jp::{
    classify_jp_access_state, extract_episode_number_jp, extract_jp_catalog_page,
    extract_og_description, extract_og_image, extract_og_title, extract_prev_next_from_doc,
    extract_prev_next_from_json, extract_script_json_by_id, finalize_chapter_order,
    find_matching_chapter_ref, host_in_domains, jp_image_headers, json_bool, json_str, json_u64,
    normalize_jp_age_rating, path_segments, paywall_error, portal_by_id,
};
use crate::source::{AdapterAuthSupport, AdapterMetadata, Source};

const DOMAINS: &[&str] = &["www.mangaz.com", "mangaz.com"];

static BOOK_LINK_SEL: LazyLock<Selector> = LazyLock::new(|| {
    Selector::parse("a[href*='/virgo/view/'], .book-item, li.volume-item")
        .expect("static MangaZ book selector is valid")
});

static LINK_SEL: LazyLock<Selector> =
    LazyLock::new(|| Selector::parse("a[href]").expect("static link selector is valid"));

static DOC_SPAN_SEL: LazyLock<Selector> = LazyLock::new(|| {
    Selector::parse("span#doc, div#doc, [data-mangaz-doc]")
        .expect("static MangaZ doc selector is valid")
});

/// Dedicated source adapter for `Manga Library Z` / `MangaZ` (`www.mangaz.com`).
#[derive(Debug, Default, Clone, Copy)]
pub struct MangaZSource;

/// Classifies a `MangaZ` URL into its semantic [`UrlKind`].
#[must_use]
pub fn classify_url(url: &Url) -> UrlKind {
    let segs = path_segments(url);
    match segs.as_slice() {
        [] => UrlKind::WebsiteHome,
        ["virgo", "view", id, ..] if !id.is_empty() => UrlKind::ChapterPage,
        ["series" | "book", "detail", id, ..] if !id.is_empty() => UrlKind::MangaDetail,
        ["title", "index", ..] | ["search", ..] => UrlKind::SearchPage,
        _ => UrlKind::CatalogPage,
    }
}

/// Parses a `MangaZ` series/book HTML page (`/series/detail/<id>` or `/book/detail/<id>`) into
/// [`Manga`].
///
/// # Errors
///
/// Returns [`ScrapeError::NotRecognized`] if title or readable volume links are missing.
pub fn parse_series_html(html: &str, page_url: &Url) -> Result<Manga, ScrapeError> {
    let doc = Html::parse_document(html);
    let title = extract_og_title(&doc).ok_or_else(|| ScrapeError::NotRecognized {
        url: page_url.clone(),
        reason: "missing_mangaz_title",
    })?;

    let mut chapters = Vec::new();
    for item in doc.select(&BOOK_LINK_SEL) {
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
        if !href.contains("/virgo/view/") {
            continue;
        }
        let Some(vol_url) = abs_url(page_url, href) else {
            continue;
        };
        let raw_name = clean_text(&item.text().collect::<String>());
        let name = if raw_name.is_empty() {
            "Volume".to_owned()
        } else {
            raw_name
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
            .attr("data-price")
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

        let mut ch = ChapterRef::simple(vol_url, name.clone(), extract_episode_number_jp(&name));
        ch.access_state = classify_jp_access_state(is_free, is_wait_free, point, access_label);
        ch.wait_free_at = wait_free_at;
        ch.language = Some("ja".to_owned());
        ch.scanlation_group = Some("MangaZ".to_owned());
        chapters.push(ch);
    }

    let chapters = finalize_chapter_order(chapters);
    if chapters.is_empty() {
        return Err(ScrapeError::NotRecognized {
            url: page_url.clone(),
            reason: "missing_mangaz_volumes",
        });
    }

    let mut manga = Manga::minimal(
        page_url.clone(),
        SiteId::known("mangaz"),
        title.clone(),
        extract_og_image(&doc, page_url),
        chapters,
    );
    manga.description = extract_og_description(&doc);
    manga.language = Some("ja".to_owned());
    manga.available_languages = vec!["ja".to_owned()];
    manga.scanlation_group = Some("MangaZ".to_owned());
    let rating_hint = doc
        .root_element()
        .value()
        .attr("data-age-rating")
        .or_else(|| html.contains("R18").then_some("18+"));
    manga.age_rating = normalize_jp_age_rating(rating_hint, &manga.tags, &title);
    Ok(manga)
}

/// Parses a `MangaZ` `/virgo/view/<id>` HTML page or viewer JSON descriptor into [`Chapter`]
/// with optional `TilePermutation` descrambling specs.
///
/// # Errors
///
/// Returns [`ScrapeError`] with `PaywallOrSubscriptionRequired` for restricted volumes or
/// [`ScrapeError::MissingImages`] if zero page images are found.
pub fn parse_viewer_html(html: &str, viewer_url: &Url) -> Result<Chapter, ScrapeError> {
    let doc = Html::parse_document(html);
    let val = extract_script_json_by_id(&doc, "mangaz-viewer-json")
        .or_else(|| {
            doc.select(&DOC_SPAN_SEL).next().and_then(|el| {
                let raw = el
                    .value()
                    .attr("data-mangaz-doc")
                    .map_or_else(|| el.text().collect::<String>(), str::to_owned);
                serde_json::from_str::<Value>(raw.trim()).ok()
            })
        })
        .ok_or_else(|| ScrapeError::NotRecognized {
            url: viewer_url.clone(),
            reason: "missing_mangaz_viewer_doc",
        })?;

    let mut chapter = parse_viewer_json(&val, viewer_url, extract_og_title(&doc))?;
    if chapter.prev.is_none() || chapter.next.is_none() {
        let (doc_prev, doc_next) =
            extract_prev_next_from_doc(&doc, viewer_url, |p| p.starts_with("/virgo/view/"));
        if chapter.prev.is_none() {
            chapter.prev = doc_prev;
        }
        if chapter.next.is_none() {
            chapter.next = doc_next;
        }
    }
    if chapter.manga_url.is_none() {
        chapter.manga_url = doc
            .select(&LINK_SEL)
            .filter_map(|el| el.value().attr("href"))
            .filter_map(|href| abs_url(viewer_url, href))
            .find(|u| {
                u.path().starts_with("/series/detail/") || u.path().starts_with("/book/detail/")
            });
    }
    Ok(chapter)
}

/// Parses a `MangaZ` viewer JSON descriptor (`Location` + `Orders` + `Scramble`) into [`Chapter`].
///
/// # Errors
///
/// Returns [`ScrapeError`] with `PaywallOrSubscriptionRequired` for locked volumes or
/// [`ScrapeError::MissingImages`] when zero pages exist.
pub fn parse_viewer_json(
    val: &Value,
    viewer_url: &Url,
    fallback_title: Option<String>,
) -> Result<Chapter, ScrapeError> {
    let access_state = classify_jp_access_state(
        json_bool(val, &["isFree", "free"]),
        json_bool(val, &["isWaitFree"]),
        json_u64(val, &["price", "point"]),
        json_str(val, &["status", "accessType"]),
    );

    let base = val
        .pointer("/Location/base")
        .and_then(Value::as_str)
        .or_else(|| json_str(val, &["baseUrl"]))
        .unwrap_or("");
    let orders = val
        .get("Orders")
        .or_else(|| val.get("pages"))
        .and_then(Value::as_array);
    let headers = jp_image_headers(viewer_url, &[]);

    let mut images = Vec::new();
    if let Some(items) = orders {
        for item in items {
            let raw_name = item
                .as_str()
                .or_else(|| json_str(item, &["name", "url", "src"]));
            let Some(name_str) = raw_name else {
                continue;
            };
            let full = if name_str.starts_with("http://") || name_str.starts_with("https://") {
                name_str.to_owned()
            } else if !base.is_empty() {
                format!(
                    "{}/{}",
                    base.trim_end_matches('/'),
                    name_str.trim_start_matches('/')
                )
            } else {
                continue;
            };
            let Some(img_url) = abs_url(viewer_url, &full) else {
                continue;
            };

            let descramble = build_mangaz_descramble(item, val);

            images.push(PageImage {
                url: img_url,
                fallbacks: Vec::new(),
                referer: viewer_url.clone(),
                descramble,
                headers: headers.clone(),
            });
        }
    }

    if images.is_empty() {
        if access_state.is_restricted() {
            return Err(paywall_error(
                viewer_url,
                "MangaZ volume requires premium membership or purchase",
            ));
        }
        return Err(ScrapeError::MissingImages {
            url: viewer_url.clone(),
        });
    }

    let title = json_str(val, &["title", "name"])
        .map(str::to_owned)
        .or(fallback_title)
        .unwrap_or_else(|| "Volume".to_owned());

    let (prev, next) = extract_prev_next_from_json(val, viewer_url);

    Ok(Chapter {
        url: viewer_url.clone(),
        name: title,
        images,
        prev,
        next,
        manga_url: json_str(val, &["seriesUrl", "series_url", "bookUrl"])
            .and_then(|u| abs_url(viewer_url, u)),
    })
}

fn build_mangaz_descramble(item: &Value, root: &Value) -> Option<DescrambleSpec> {
    let cols = json_u64(item, &["cols"])
        .or_else(|| json_u64(root, &["cols"]))
        .and_then(|n| u32::try_from(n).ok())
        .filter(|&n| n > 0)
        .unwrap_or(4);
    let rows = json_u64(item, &["rows"])
        .or_else(|| json_u64(root, &["rows"]))
        .and_then(|n| u32::try_from(n).ok())
        .filter(|&n| n > 0)
        .unwrap_or(4);

    json_str(item, &["scramble", "order"])
        .and_then(|s| parse_comici_tile_order(s, cols, rows))
        .map(|order| DescrambleSpec::TilePermutation {
            cols,
            rows,
            order,
            tile_width: None,
            tile_height: None,
        })
        .or_else(|| {
            json_u64(item, &["seed"])
                .or_else(|| json_u64(root, &["scrambleSeed"]))
                .map(|seed| DescrambleSpec::TilePermutation {
                    cols,
                    rows,
                    order: seeded_tile_order(seed, cols, rows),
                    tile_width: None,
                    tile_height: None,
                })
        })
}

#[async_trait]
impl Source for MangaZSource {
    fn id(&self) -> &'static str {
        "mangaz"
    }

    fn metadata(&self) -> AdapterMetadata {
        AdapterMetadata {
            id: "mangaz",
            name: "Manga Library Z",
            version: "1.0.0",
            domains: DOMAINS,
            auth_support: AdapterAuthSupport::OptionalUserSession,
            strategies: &[
                ExtractionStrategyKind::SiteAdapter,
                ExtractionStrategyKind::StructuredDataAndApi,
            ],
            known_limitations: &["Supports MangaZ viewer JSON tile descrambling"],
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
                let chapter = parse_viewer_html(&page.html, &page.final_url)?;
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
                    SiteId::known("mangaz"),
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
                let portal = portal_by_id("mangaz").expect("mangaz portal registered");
                let cat = extract_jp_catalog_page(&doc, &page.final_url, portal, kind, |p| {
                    p.starts_with("/series/detail/") || p.starts_with("/book/detail/")
                });
                if cat.entries.is_empty() && kind != UrlKind::SearchPage {
                    return Err(ScrapeError::NotRecognized {
                        url: page.final_url,
                        reason: "empty_mangaz_catalog",
                    });
                }
                Ok(Resolved::Catalog(Box::new(cat)))
            }
        }
    }

    async fn chapter(&self, http: &HttpClient, url: &Url) -> Result<Chapter, ScrapeError> {
        let page = http.fetch_html(url).await?;
        parse_viewer_html(&page.html, &page.final_url)
    }
}
