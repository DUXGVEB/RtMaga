//! Shared `GigaViewer` / Hatena web manga engine adapter covering all 11 official Japanese
//! portals (`shonenjumpplus.com`, `tonarinoyj.jp`, `comic-days.com`, `www.sunday-webry.com`,
//! `kuragebunch.com`, `comic-zenon.com`, `comic-gardo.com`, `comic-earthstar.com`,
//! `comic-action.com`, `magcomi.com`, `ichicomi.com`).
//!
//! Supports `/episode/<id>`, `/series/<id>`, `/rss` & `/rss/series/<id>` Atom feeds,
//! `episode-json` / `data-episode-json` structured payloads, `Free`/`WaitFree`/`Locked` access
//! states, age rating normalization, and 4×4 `GigaViewerGrid` tile descrambling metadata.

use std::sync::LazyLock;

use async_trait::async_trait;
use regex::Regex;
use scraper::{Html, Selector};
use serde_json::Value;
use url::Url;

use crate::diagnostics::ExtractionStrategyKind;
use crate::error::ScrapeError;
use crate::http::HttpClient;
use crate::model::{
    CatalogEntry, CatalogPage, Chapter, ChapterAccessState, ChapterRef, DescrambleSpec, Manga,
    NavLink, PageImage, PaginationInfo, Resolved, SiteId,
};
use crate::parse::dom::{abs_url, clean_text};
use crate::parse::filters::SiteFilterSchema;
use crate::recognize::UrlKind;
use crate::source::jp::{
    JpPortalInfo, classify_jp_access_state, extract_episode_number_jp, extract_jp_catalog_page,
    extract_og_description, extract_og_image, extract_og_title, extract_script_json_by_id,
    finalize_chapter_order, host_in_domains, jp_image_headers, json_bool, json_str, json_u64,
    normalize_jp_age_rating, path_segments, paywall_error, unescape_html_entities,
};
use crate::source::{AdapterAuthSupport, AdapterMetadata, Source};

static EPISODE_JSON_ATTR_RE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r#"data-episode-json=["']([^"']+)["']"#).expect("static episode attr regex is valid")
});

static ATOM_ENTRY_RE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?s)<entry\b[^>]*>(.*?)</entry>").expect("static atom entry regex is valid")
});

static ATOM_TAG_RE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?s)<(title|published|updated|id|summary|name)\b[^>]*>(.*?)</(?:title|published|updated|id|summary|name)>")
        .expect("static atom tag regex is valid")
});

static ATOM_LINK_HREF_RE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r#"<link\b[^>]*href=["']([^"']+)["'][^>]*>"#)
        .expect("static atom link regex is valid")
});

static ATOM_THUMB_RE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r#"<(?:enclosure|media:thumbnail)\b[^>]*url=["']([^"']+)["'][^>]*>"#)
        .expect("static atom thumb regex is valid")
});

static EPISODE_ITEM_SEL: LazyLock<Selector> = LazyLock::new(|| {
    Selector::parse(
        "li.episode, li.series-episode-list-item, .series-episode-list a[href*='/episode/']",
    )
    .expect("static episode item selector is valid")
});

static LINK_SEL: LazyLock<Selector> =
    LazyLock::new(|| Selector::parse("a[href]").expect("static link selector is valid"));

/// Source adapter parameterized for any of the 11 official `GigaViewer` Japanese portals.
#[derive(Debug, Clone, Copy)]
pub struct GigaViewerSource {
    portal: &'static JpPortalInfo,
}

impl GigaViewerSource {
    /// Creates a [`GigaViewerSource`] bound to `portal`.
    #[must_use]
    pub const fn new(portal: &'static JpPortalInfo) -> Self {
        Self { portal }
    }
}

/// Classifies a `GigaViewer` URL into its semantic [`UrlKind`].
#[must_use]
pub fn classify_url(url: &Url) -> UrlKind {
    let segs = path_segments(url);
    match segs.as_slice() {
        [] => UrlKind::WebsiteHome,
        ["episode" | "magazine", id, ..] if is_numeric_or_slug(id) => UrlKind::ChapterPage,
        ["series", id, ..] | ["rss" | "atom", "series", id, ..] if is_numeric_or_slug(id) => {
            UrlKind::MangaDetail
        }
        ["search", ..] => UrlKind::SearchPage,
        _ => UrlKind::CatalogPage,
    }
}

fn is_numeric_or_slug(s: &str) -> bool {
    !s.is_empty()
        && s.bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
}

/// Parsed output from a `GigaViewer` episode HTML page (`episode-json` / `data-episode-json`).
#[derive(Debug, Clone)]
pub struct ParsedGigaViewerEpisode {
    /// Resolved chapter pages and prev/next navigation.
    pub chapter: Chapter,
    /// Parent manga summary and any sibling chapters discovered on the page.
    pub manga: Manga,
    /// Access state of this specific episode.
    pub access_state: ChapterAccessState,
    /// Optional unlock hint/timestamp for `WaitFree` episodes.
    pub wait_free_at: Option<String>,
}

/// Extracts the embedded `GigaViewer` episode JSON payload from an episode HTML document.
#[must_use]
pub fn extract_episode_json(html: &str, doc: &Html) -> Option<Value> {
    if let Some(val) = extract_script_json_by_id(doc, "episode-json") {
        return Some(val);
    }
    if let Some(caps) = EPISODE_JSON_ATTR_RE.captures(html) {
        let decoded = unescape_html_entities(&caps[1]);
        if let Ok(val) = serde_json::from_str::<Value>(&decoded) {
            return Some(val);
        }
    }
    None
}

/// Parses a `GigaViewer` episode HTML page into structured chapter, descramble specs, access
/// state, and parent manga metadata.
///
/// # Errors
///
/// Returns [`ScrapeError::NotRecognized`] if the document lacks `GigaViewer` episode metadata.
pub fn parse_episode_html(
    html: &str,
    page_url: &Url,
    portal: &JpPortalInfo,
) -> Result<ParsedGigaViewerEpisode, ScrapeError> {
    let doc = Html::parse_document(html);
    let json = extract_episode_json(html, &doc).ok_or_else(|| ScrapeError::NotRecognized {
        url: page_url.clone(),
        reason: "missing_gigaviewer_episode_json",
    })?;

    let rp = json.get("readableProduct").unwrap_or(&json);
    let ep_title = json_str(rp, &["title", "name"])
        .map(str::to_owned)
        .or_else(|| extract_og_title(&doc))
        .unwrap_or_else(|| "Episode".to_owned());
    let ep_num = json_u64(rp, &["number"])
        .and_then(|n| u16::try_from(n).ok())
        .map(f32::from)
        .or_else(|| extract_episode_number_jp(&ep_title));

    let series_val = rp.get("series");
    let series_id = series_val
        .and_then(|s| json_str(s, &["id"]))
        .map(str::to_owned);
    let series_title = series_val
        .and_then(|s| json_str(s, &["title"]))
        .map_or_else(|| ep_title.clone(), str::to_owned);
    let series_cover = series_val
        .and_then(|s| json_str(s, &["thumbnailUri", "coverUri", "image"]))
        .and_then(|u| abs_url(page_url, u))
        .or_else(|| extract_og_image(&doc, page_url));
    let series_url = series_id
        .as_deref()
        .and_then(|sid| abs_url(page_url, &format!("/series/{sid}")))
        .unwrap_or_else(|| page_url.clone());

    let (access_state, wait_free_at) = parse_gigaviewer_access(rp);
    let images = parse_gigaviewer_pages(rp, page_url);

    let prev =
        json_str(rp, &["prevReadableProductUri", "prevUri"]).and_then(|u| abs_url(page_url, u));
    let next =
        json_str(rp, &["nextReadableProductUri", "nextUri"]).and_then(|u| abs_url(page_url, u));

    let mut chapters = parse_html_episode_list(&doc, page_url, portal);
    if !chapters.iter().any(|c| c.url == *page_url) {
        let mut current = ChapterRef::simple(page_url.clone(), ep_title.clone(), ep_num);
        current.access_state = access_state;
        current.wait_free_at.clone_from(&wait_free_at);
        current.language = Some("ja".to_owned());
        current.scanlation_group = Some(portal.name.to_owned());
        current.source_id = json_str(rp, &["id"]).map(|id| format!("{}:{id}", portal.id));
        chapters.push(current);
    }
    let chapters = finalize_chapter_order(chapters);

    let mut manga = Manga::minimal(
        series_url.clone(),
        SiteId::known(portal.id),
        series_title.clone(),
        series_cover,
        chapters,
    );
    manga.source_id = series_id.map(|id| format!("{}:{id}", portal.id));
    manga.language = Some("ja".to_owned());
    manga.available_languages = vec!["ja".to_owned()];
    manga.scanlation_group = Some(portal.name.to_owned());
    manga.description = series_val
        .and_then(|s| json_str(s, &["description"]))
        .map(str::to_owned)
        .or_else(|| extract_og_description(&doc));
    if let Some(author) = series_val.and_then(|s| json_str(s, &["author", "authorName"])) {
        manga.authors = vec![author.to_owned()];
    }
    let raw_rating = series_val
        .and_then(|s| json_str(s, &["ageRating", "rating"]))
        .or_else(|| {
            series_val
                .and_then(|s| json_bool(s, &["isAdult"]))
                .filter(|&b| b)
                .map(|_| "18+")
        });
    manga.age_rating = normalize_jp_age_rating(raw_rating, &manga.tags, &series_title);

    let chapter = Chapter {
        url: page_url.clone(),
        name: ep_title,
        images,
        prev,
        next,
        manga_url: Some(series_url),
    };

    Ok(ParsedGigaViewerEpisode {
        chapter,
        manga,
        access_state,
        wait_free_at,
    })
}

fn parse_gigaviewer_access(rp: &Value) -> (ChapterAccessState, Option<String>) {
    let is_public = json_bool(rp, &["isPublic", "isFree"]);
    let has_purchased = json_bool(rp, &["hasPurchased"]).unwrap_or(false);
    let is_wait_free = json_bool(rp, &["isWaitFree", "waitFree", "hasFreeTicket"]);
    let point = json_u64(rp, &["point", "price", "pointAmount"]);
    let label = json_str(rp, &["accessLabel", "status", "badge", "typeName"]);
    let wait_free_at = json_str(
        rp,
        &[
            "waitFreeAt",
            "wait_free_at",
            "freeAt",
            "nextFreeAt",
            "rentalAvailableAt",
        ],
    )
    .map(str::to_owned);

    if has_purchased {
        return (ChapterAccessState::Free, None);
    }
    let state = classify_jp_access_state(
        is_public,
        is_wait_free.or_else(|| wait_free_at.as_ref().map(|_| true)),
        point,
        label,
    );
    (state, wait_free_at)
}

fn parse_gigaviewer_pages(rp: &Value, page_url: &Url) -> Vec<PageImage> {
    let Some(ps) = rp.get("pageStructure") else {
        return Vec::new();
    };
    let cho_ju_giga = json_str(ps, &["choJuGiga"]).unwrap_or("");
    let is_scrambled = cho_ju_giga.eq_ignore_ascii_case("baku")
        || json_bool(ps, &["isScrambled", "scrambled"]).unwrap_or(false);
    let divide_num = json_u64(ps, &["divideNum"])
        .and_then(|n| u32::try_from(n).ok())
        .filter(|&n| n > 0)
        .unwrap_or(4);
    let multiple = json_u64(ps, &["multiple"])
        .and_then(|n| u32::try_from(n).ok())
        .unwrap_or(8);

    let Some(pages) = ps.get("pages").and_then(Value::as_array) else {
        return Vec::new();
    };
    let headers = jp_image_headers(page_url, &[]);
    let mut out = Vec::new();
    for entry in pages {
        let kind = json_str(entry, &["type"]).unwrap_or("main");
        if kind != "main" {
            continue;
        }
        let Some(src) = json_str(entry, &["src", "url", "imageUrl"]) else {
            continue;
        };
        let Some(img_url) = abs_url(page_url, src) else {
            continue;
        };
        let page_scrambled = json_bool(entry, &["scrambled"]).unwrap_or(is_scrambled);
        let descramble = if page_scrambled {
            Some(DescrambleSpec::GigaViewerGrid {
                cols: divide_num,
                rows: divide_num,
                divide_num,
                multiple,
            })
        } else {
            None
        };
        out.push(PageImage {
            url: img_url,
            fallbacks: Vec::new(),
            referer: page_url.clone(),
            descramble,
            headers: headers.clone(),
        });
    }
    out
}

/// Parses a `GigaViewer` series HTML page (`/series/<id>`) into [`Manga`] with chapter access
/// states and age rating.
///
/// # Errors
///
/// Returns [`ScrapeError::NotRecognized`] if neither a title nor any episodes are found.
pub fn parse_series_html(
    html: &str,
    page_url: &Url,
    portal: &JpPortalInfo,
) -> Result<Manga, ScrapeError> {
    let doc = Html::parse_document(html);
    if let Ok(parsed) = parse_episode_html(html, page_url, portal) {
        return Ok(parsed.manga);
    }

    let title = extract_og_title(&doc).ok_or_else(|| ScrapeError::NotRecognized {
        url: page_url.clone(),
        reason: "missing_gigaviewer_series_title",
    })?;
    let cover = extract_og_image(&doc, page_url);
    let chapters = finalize_chapter_order(parse_html_episode_list(&doc, page_url, portal));
    if chapters.is_empty() {
        return Err(ScrapeError::NotRecognized {
            url: page_url.clone(),
            reason: "missing_gigaviewer_series_episodes",
        });
    }

    let mut manga = Manga::minimal(
        page_url.clone(),
        SiteId::known(portal.id),
        title.clone(),
        cover,
        chapters,
    );
    manga.description = extract_og_description(&doc);
    manga.language = Some("ja".to_owned());
    manga.available_languages = vec!["ja".to_owned()];
    manga.scanlation_group = Some(portal.name.to_owned());
    manga.age_rating = normalize_jp_age_rating(None, &manga.tags, &title);
    Ok(manga)
}

fn parse_html_episode_list(doc: &Html, base_url: &Url, portal: &JpPortalInfo) -> Vec<ChapterRef> {
    let mut chapters = Vec::new();
    for item in doc.select(&EPISODE_ITEM_SEL) {
        let link = if item.value().name() == "a" {
            Some(item)
        } else {
            item.select(&LINK_SEL).next()
        };
        let Some(anchor) = link else {
            continue;
        };
        let Some(href) = anchor.value().attr("href") else {
            continue;
        };
        if !href.contains("/episode/") {
            continue;
        }
        let Some(url) = abs_url(base_url, href) else {
            continue;
        };
        let raw_text = clean_text(&item.text().collect::<String>());
        let name = anchor
            .value()
            .attr("data-episode-title")
            .or_else(|| item.value().attr("data-episode-title"))
            .map(clean_text)
            .filter(|s| !s.is_empty())
            .unwrap_or_else(|| {
                if raw_text.is_empty() {
                    "Episode".to_owned()
                } else {
                    raw_text.clone()
                }
            });
        let class_str = item.value().attr("class").unwrap_or("");
        let is_free = item
            .value()
            .attr("data-is-free")
            .map(|v| v == "true" || v == "1")
            .or_else(|| class_str.contains("is-free").then_some(true));
        let is_wait_free = item
            .value()
            .attr("data-wait-free")
            .map(|v| v == "true" || v == "1")
            .or_else(|| class_str.contains("wait-free").then_some(true));
        let wait_free_at = item
            .value()
            .attr("data-wait-free-at")
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(str::to_owned);
        let point = item
            .value()
            .attr("data-point")
            .and_then(|s| s.parse::<u64>().ok());
        let label = item
            .value()
            .attr("data-access")
            .or(Some(class_str))
            .filter(|s| !s.is_empty());

        let mut ch = ChapterRef::simple(url, name.clone(), extract_episode_number_jp(&name));
        ch.access_state = classify_jp_access_state(is_free, is_wait_free, point, label);
        ch.wait_free_at = wait_free_at;
        ch.language = Some("ja".to_owned());
        ch.scanlation_group = Some(portal.name.to_owned());
        chapters.push(ch);
    }
    chapters
}

/// Parses a `GigaViewer` Atom/RSS XML feed (`/rss/series/<id>` or `/rss`) into a [`Manga`]
/// series listing (for series feeds) or a [`CatalogPage`] (for site-wide `/rss`).
///
/// # Errors
///
/// Returns [`ScrapeError::NotRecognized`] if the XML contains zero valid `<entry>` items.
pub fn parse_atom_series_rss(
    xml: &str,
    feed_url: &Url,
    portal: &JpPortalInfo,
) -> Result<Manga, ScrapeError> {
    let feed_title =
        extract_feed_header_tag(xml, "title").unwrap_or_else(|| portal.name.to_owned());
    let feed_author = extract_feed_header_tag(xml, "name");
    let mut chapters = Vec::new();
    let mut cover: Option<Url> = None;

    for caps in ATOM_ENTRY_RE.captures_iter(xml) {
        let block = &caps[1];
        let Some(href) = ATOM_LINK_HREF_RE
            .captures(block)
            .and_then(|c| c.get(1))
            .map(|m| unescape_html_entities(m.as_str()))
        else {
            continue;
        };
        let Some(ep_url) = abs_url(feed_url, &href) else {
            continue;
        };
        let mut ep_title = String::new();
        let mut published: Option<String> = None;
        for tag in ATOM_TAG_RE.captures_iter(block) {
            let name = &tag[1];
            let val = clean_text(&unescape_html_entities(&tag[2]));
            if name == "title" && ep_title.is_empty() {
                ep_title = val;
            } else if matches!(name, "published" | "updated") && published.is_none() {
                published = Some(val);
            }
        }
        if cover.is_none()
            && let Some(thumb) = ATOM_THUMB_RE
                .captures(block)
                .and_then(|c| c.get(1))
                .and_then(|m| abs_url(feed_url, &unescape_html_entities(m.as_str())))
        {
            cover = Some(thumb);
        }
        if ep_title.is_empty() {
            "Episode".clone_into(&mut ep_title);
        }
        let mut ch = ChapterRef::simple(
            ep_url,
            ep_title.clone(),
            extract_episode_number_jp(&ep_title),
        );
        ch.published_at = published;
        ch.language = Some("ja".to_owned());
        ch.scanlation_group = Some(portal.name.to_owned());
        chapters.push(ch);
    }

    if chapters.is_empty() {
        return Err(ScrapeError::NotRecognized {
            url: feed_url.clone(),
            reason: "empty_gigaviewer_atom_feed",
        });
    }

    let chapters = finalize_chapter_order(chapters);
    let mut manga = Manga::minimal(
        feed_url.clone(),
        SiteId::known(portal.id),
        feed_title.clone(),
        cover,
        chapters,
    );
    if let Some(author) = feed_author {
        manga.authors = vec![author];
    }
    manga.language = Some("ja".to_owned());
    manga.available_languages = vec!["ja".to_owned()];
    manga.scanlation_group = Some(portal.name.to_owned());
    manga.age_rating = normalize_jp_age_rating(None, &manga.tags, &feed_title);
    Ok(manga)
}

/// Parses a `GigaViewer` site-wide `/rss` Atom feed into a [`CatalogPage`].
///
/// # Errors
///
/// Returns [`ScrapeError::NotRecognized`] if zero entries are present.
pub fn parse_atom_catalog_rss(
    xml: &str,
    feed_url: &Url,
    portal: &JpPortalInfo,
) -> Result<CatalogPage, ScrapeError> {
    let mut entries = Vec::new();
    for caps in ATOM_ENTRY_RE.captures_iter(xml) {
        let block = &caps[1];
        let Some(href) = ATOM_LINK_HREF_RE
            .captures(block)
            .and_then(|c| c.get(1))
            .and_then(|m| abs_url(feed_url, &unescape_html_entities(m.as_str())))
        else {
            continue;
        };
        let title = ATOM_TAG_RE
            .captures_iter(block)
            .find(|t| &t[1] == "title")
            .map(|t| clean_text(&unescape_html_entities(&t[2])))
            .unwrap_or_default();
        if title.is_empty() {
            continue;
        }
        let cover = ATOM_THUMB_RE
            .captures(block)
            .and_then(|c| c.get(1))
            .and_then(|m| abs_url(feed_url, &unescape_html_entities(m.as_str())));
        let updated_at = ATOM_TAG_RE
            .captures_iter(block)
            .find(|t| matches!(&t[1], "published" | "updated"))
            .map(|t| clean_text(&unescape_html_entities(&t[2])));
        entries.push(CatalogEntry {
            url: href,
            title,
            alt_titles: Vec::new(),
            cover,
            latest_chapter: None,
            status: None,
            genres: Vec::new(),
            source_id: None,
            chapter_count: None,
            updated_at,
        });
    }
    if entries.is_empty() {
        return Err(ScrapeError::NotRecognized {
            url: feed_url.clone(),
            reason: "empty_gigaviewer_catalog_rss",
        });
    }
    Ok(CatalogPage {
        url: feed_url.clone(),
        site: SiteId::known(portal.id),
        site_name: portal.name.to_owned(),
        title: extract_feed_header_tag(xml, "title").unwrap_or_else(|| portal.name.to_owned()),
        url_kind: UrlKind::CatalogPage,
        query: None,
        search_url_template: portal.search_template.map(str::to_owned),
        entries,
        categories: vec![NavLink {
            label: portal.name.to_owned(),
            url: Url::parse(portal.base_url).unwrap_or_else(|_| feed_url.clone()),
            kind: UrlKind::WebsiteHome,
        }],
        pagination: PaginationInfo {
            current_page: 1,
            total_pages: None,
            prev_url: None,
            next_url: None,
            page_url_template: None,
        },
        filter_schema: SiteFilterSchema::default(),
    })
}

fn extract_feed_header_tag(xml: &str, tag: &str) -> Option<String> {
    let head = xml.split("<entry").next().unwrap_or(xml);
    for caps in ATOM_TAG_RE.captures_iter(head) {
        if &caps[1] == tag {
            let val = clean_text(&unescape_html_entities(&caps[2]));
            if !val.is_empty() {
                return Some(val);
            }
        }
    }
    None
}

#[async_trait]
impl Source for GigaViewerSource {
    fn id(&self) -> &'static str {
        self.portal.id
    }

    fn metadata(&self) -> AdapterMetadata {
        AdapterMetadata {
            id: self.portal.id,
            name: self.portal.name,
            version: "1.0.0",
            domains: self.portal.domains,
            auth_support: AdapterAuthSupport::OptionalUserSession,
            strategies: &[
                ExtractionStrategyKind::SiteAdapter,
                ExtractionStrategyKind::StructuredDataAndApi,
            ],
            known_limitations: &[
                "Wait-for-free and coin-locked episodes display structured lock status",
            ],
        }
    }

    fn matches(&self, url: &Url) -> bool {
        host_in_domains(url, self.portal.domains)
    }

    async fn resolve(&self, http: &HttpClient, url: &Url) -> Result<Resolved, ScrapeError> {
        let kind = classify_url(url);
        let page = http.fetch_html(url).await?;
        let segs = path_segments(&page.final_url);

        if matches!(segs.as_slice(), ["rss" | "atom", "series", ..])
            || page.html.trim_start().starts_with("<?xml")
            || page.html.contains("<feed")
        {
            if matches!(segs.as_slice(), ["rss" | "atom", "series", ..]) {
                let manga = parse_atom_series_rss(&page.html, &page.final_url, self.portal)?;
                return Ok(Resolved::Manga(Box::new(manga)));
            }
            if let Ok(cat) = parse_atom_catalog_rss(&page.html, &page.final_url, self.portal) {
                return Ok(Resolved::Catalog(Box::new(cat)));
            }
        }

        match kind {
            UrlKind::ChapterPage => {
                let parsed = parse_episode_html(&page.html, &page.final_url, self.portal)?;
                let at = parsed
                    .manga
                    .chapters
                    .iter()
                    .find(|c| c.url == page.final_url)
                    .cloned()
                    .unwrap_or_else(|| {
                        let mut ch = ChapterRef::simple(
                            page.final_url.clone(),
                            parsed.chapter.name.clone(),
                            extract_episode_number_jp(&parsed.chapter.name),
                        );
                        ch.access_state = parsed.access_state;
                        ch.wait_free_at = parsed.wait_free_at;
                        ch
                    });
                Ok(Resolved::Chapter {
                    manga: Box::new(parsed.manga),
                    at: Box::new(at),
                })
            }
            UrlKind::MangaDetail => {
                let manga = parse_series_html(&page.html, &page.final_url, self.portal)?;
                Ok(Resolved::Manga(Box::new(manga)))
            }
            _ => {
                let cat = {
                    let doc = Html::parse_document(&page.html);
                    extract_jp_catalog_page(&doc, &page.final_url, self.portal, kind, |p| {
                        p.starts_with("/episode/") || p.starts_with("/series/")
                    })
                };
                if !cat.entries.is_empty() || kind == UrlKind::SearchPage {
                    return Ok(Resolved::Catalog(Box::new(cat)));
                }
                let rss_url = format!("{}/rss", self.portal.base_url.trim_end_matches('/'));
                if let Ok(parsed_rss) = Url::parse(&rss_url)
                    && let Ok(rss_page) = http.fetch_html(&parsed_rss).await
                    && let Ok(rss_cat) =
                        parse_atom_catalog_rss(&rss_page.html, &rss_page.final_url, self.portal)
                {
                    return Ok(Resolved::Catalog(Box::new(rss_cat)));
                }
                Err(ScrapeError::NotRecognized {
                    url: page.final_url,
                    reason: "empty_gigaviewer_catalog",
                })
            }
        }
    }

    async fn chapter(&self, http: &HttpClient, url: &Url) -> Result<Chapter, ScrapeError> {
        let page = http.fetch_html(url).await?;
        let parsed = parse_episode_html(&page.html, &page.final_url, self.portal)?;
        if parsed.chapter.images.is_empty() {
            if parsed.access_state.is_restricted() {
                return Err(paywall_error(
                    &page.final_url,
                    format!(
                        "episode on {} requires {} unlock",
                        self.portal.name,
                        parsed.access_state.as_str()
                    ),
                ));
            }
            return Err(ScrapeError::MissingImages {
                url: page.final_url,
            });
        }
        Ok(parsed.chapter)
    }
}
