//! Generic heuristic adapter that works across arbitrary manga websites.

use std::collections::HashSet;
use std::sync::LazyLock;

use async_trait::async_trait;
use scraper::{ElementRef, Html, Selector};
use url::Url;

use crate::ExtractionStrategyKind;
use crate::detect::{AccessGateKind, PageInspectInput, SessionPresence, analyze_html_page};
use crate::diagnostics::{SourceErrorCode, redact_url_for_diagnostics};
use crate::error::{ClassifiedFailureDetail, ScrapeError};
use crate::extract::{
    HtmlMinimumPolicy, extract_chapter_html_adaptive, extract_structured_chapter,
    extract_structured_manga,
};
use crate::http::HttpClient;
use crate::model::{
    CatalogEntry, CatalogPage, Chapter, ChapterRef, Manga, NavLink, Resolved, SiteId,
};
use crate::parse::chapters::{extract_chapter_number, extract_chapters, format_chapter_num};
use crate::parse::classify::{PageKind, classify_page};
use crate::parse::dom::{
    abs_url, clean_text, effective_base_url, image_candidates, is_inside_chrome,
};
use crate::parse::gallery::{parse_gallery_chapter, parse_gallery_manga};
use crate::parse::meta::{
    extract_cover, extract_creators, extract_description, extract_status, extract_tags_and_genres,
    extract_title,
};
use crate::parse::nav::{extract_manga_url_from_chapter, extract_prev_next};
use crate::recognize::{UrlKind, classify_normalized_url};
use crate::source::{AdapterAuthSupport, AdapterMetadata, Source};

static CARD_LINK_SEL: LazyLock<Selector> =
    LazyLock::new(|| Selector::parse("a[href]").expect("valid static selector"));
static IMG_SEL: LazyLock<Selector> =
    LazyLock::new(|| Selector::parse("img").expect("valid static selector"));
static SEARCH_FORM_SEL: LazyLock<Selector> =
    LazyLock::new(|| Selector::parse("form").expect("valid static selector"));
static INPUT_NAME_SEL: LazyLock<Selector> =
    LazyLock::new(|| Selector::parse("input[name]").expect("valid static selector"));
static CARD_GENRE_SEL: LazyLock<Selector> = LazyLock::new(|| {
    Selector::parse(
        "a[href*='/genre/'], a[href*='/genres/'], a[href*='/the-loai/'], a[href*='/tim-truyen/'], a[href*='/manga-genre/'], a[href*='/fenlei/'], a[href*='/leibie/'], a[href*='/theme/'], a[href*='/genero/'], a[href*='/tag/'], a[href*='/tags/'], .genre, .genres a, .tag, .tags a, .list-tags a, .meta-tags a",
    )
    .expect("valid static selector")
});
static CARD_CHAPTER_SEL: LazyLock<Selector> = LazyLock::new(|| {
    Selector::parse(".chapter, .latest-chapter, .last-chapter, .epxs, .chapter-item a, .chap, .latest, .newest, .ep, .episode, .chapter-title")
        .expect("valid static selector")
});
static CARD_TIME_SEL: LazyLock<Selector> = LazyLock::new(|| {
    Selector::parse("time, .time, .date, .post-on, .time-ago, .updated-at, .update, .updated, .update-time, .release-date")
        .expect("valid static selector")
});
static CARD_TITLE_SEL: LazyLock<Selector> = LazyLock::new(|| {
    Selector::parse(
        "h2, h3, h4, .title, .name, .post-title, .tt, .book-title, .comic-title, figcaption",
    )
    .expect("valid static selector")
});

const NON_SERIES_PROMO_PREFIXES: &[&str] = &[
    "/subscription",
    "/subscribe",
    "/campaign",
    "/news",
    "/info",
    "/about",
    "/contact",
    "/login",
    "/signin",
    "/signup",
    "/register",
    "/account",
    "/help",
    "/faq",
    "/terms",
    "/privacy",
    "/policy",
    "/app",
    "/store",
    "/shop",
    "/article",
    "/notice",
];

fn is_non_series_promo_path(path: &str) -> bool {
    let lower = path.trim().to_ascii_lowercase();
    NON_SERIES_PROMO_PREFIXES
        .iter()
        .any(|prefix| lower == *prefix || lower.starts_with(&format!("{prefix}/")))
}

fn generic_access_gate_error(gate: AccessGateKind, url: &Url, signals: &[String]) -> ScrapeError {
    let code = match gate {
        AccessGateKind::Verification => SourceErrorCode::VerificationRequired,
        AccessGateKind::LoginRequired => SourceErrorCode::LoginRequired,
        AccessGateKind::SessionExpired => SourceErrorCode::SessionExpired,
        AccessGateKind::Paywall => SourceErrorCode::PaywallOrSubscriptionRequired,
        AccessGateKind::GeoRestriction => SourceErrorCode::GeoRestriction,
        AccessGateKind::DrmProtected => SourceErrorCode::DrmProtectedContent,
        AccessGateKind::ExtractionNotPermitted => SourceErrorCode::ExtractionNotPermitted,
    };
    let safe_url = redact_url_for_diagnostics(url.as_str());
    ScrapeError::classified(ClassifiedFailureDetail {
        code,
        url: safe_url.clone(),
        host: url.host_str().map(str::to_owned),
        status: Some(200),
        stage: "access_gate_detection".to_owned(),
        detail: format!("access gate detected ({code:?}) at {safe_url}"),
        evidence: signals.to_vec(),
    })
}

/// Generic heuristic manga source for websites without a dedicated adapter.
#[derive(Debug, Default, Clone, Copy)]
pub struct GenericSource;

impl GenericSource {
    /// Parses a manga overview page using generic HTML heuristics and structured JSON-LD / Next.js fallback.
    ///
    /// # Errors
    ///
    /// Returns [`ScrapeError::NotRecognized`] if no chapter list can be discovered.
    pub fn parse_manga_html(html: &str, page_url: &Url) -> Result<Manga, ScrapeError> {
        let doc = Html::parse_document(html);
        let base = effective_base_url(&doc, page_url);

        let chapters = extract_chapters(&doc, &base);
        if chapters.is_empty() {
            if let Some(structured) = extract_structured_manga(&doc, page_url, &base) {
                return Ok(structured);
            }
            if let Some(gallery_manga) = parse_gallery_manga(html, page_url, &base) {
                return Ok(gallery_manga);
            }
            return Err(ScrapeError::NotRecognized {
                url: page_url.clone(),
                reason: "generic parser found no chapter list",
            });
        }

        let host = page_url.host_str().unwrap_or("unknown").to_owned();
        let title = extract_title(&doc).unwrap_or_else(|| host.clone());
        let cover = extract_cover(&doc, &base);
        let description = extract_description(&doc);
        let (genres, tags) = extract_tags_and_genres(&doc);
        let (authors, artists) = extract_creators(&doc);
        let status = extract_status(&doc);

        let mut manga = Manga::minimal(
            page_url.clone(),
            SiteId::generic(host),
            title,
            cover,
            chapters,
        );
        manga.description = description;
        manga.genres = genres;
        manga.tags = tags;
        manga.authors = authors;
        manga.artists = artists;
        manga.status = status;
        Ok(manga)
    }

    /// Parses a chapter reading page using Strategy C structured data, upgraded Strategy A DOM
    /// extraction (`<img>`, `<picture>`, CSS `background-image`, lazy attrs), gallery thumbnail
    /// promotion, and confidence-aware page thresholds.
    ///
    /// # Errors
    ///
    /// Returns [`ScrapeError::NotRecognized`] if no readable comic chapter images are found.
    pub fn parse_chapter_html(html: &str, page_url: &Url) -> Result<Chapter, ScrapeError> {
        let doc = Html::parse_document(html);
        let base = effective_base_url(&doc, page_url);
        let analysis = analyze_html_page(PageInspectInput {
            submitted_url: page_url,
            final_url: page_url,
            status: 200,
            content_type: Some("text/html"),
            html,
            doc: &doc,
            session: SessionPresence::NoCookies,
        });
        if let Some(gate) = analysis.access_gate {
            return Err(generic_access_gate_error(gate, page_url, &analysis.signals));
        }

        if page_url.fragment() == Some("rtmaga-gallery")
            && let Some(gallery_ch) = parse_gallery_chapter(html, page_url, &base)
        {
            return Ok(gallery_ch);
        }

        if let Some(structured) = extract_structured_chapter(&doc, html, page_url, &base) {
            return Ok(structured.chapter);
        }

        let policy = if analysis.page_kind == UrlKind::ChapterPage && analysis.confidence >= 0.70 {
            HtmlMinimumPolicy::ConfidentChapterOneOrMore
        } else {
            HtmlMinimumPolicy::StandardThree
        };

        let adaptive = extract_chapter_html_adaptive(&doc, page_url, &base, policy);
        if let Some(chapter) = adaptive.chapter {
            return Ok(chapter);
        }

        let mut script_images = crate::parse::images::extract_chapter_images(&doc, page_url, &base);
        let min_needed = if policy == HtmlMinimumPolicy::ConfidentChapterOneOrMore {
            1
        } else {
            crate::parse::classify::MIN_CHAPTER_IMAGES
        };
        if script_images.len() < min_needed {
            let expanded =
                crate::parse::images::extract_script_embedded_images(&doc, page_url, &base);
            if expanded.len() > script_images.len() {
                script_images = expanded;
            }
        }
        if script_images.len() >= min_needed {
            let nav = extract_prev_next(&doc, page_url, &base);
            let manga_url = extract_manga_url_from_chapter(&doc, page_url, &base);
            let name = extract_title(&doc).unwrap_or_else(|| {
                extract_chapter_number(page_url.path()).map_or_else(
                    || "Chapter".to_owned(),
                    |n| format!("Chapter {}", format_chapter_num(n)),
                )
            });
            return Ok(Chapter {
                url: page_url.clone(),
                name,
                images: script_images,
                prev: nav.prev,
                next: nav.next,
                manga_url,
                is_partial: false,
                has_signed_urls: false,
            });
        }

        if let Some(gallery_ch) = parse_gallery_chapter(html, page_url, &base) {
            return Ok(gallery_ch);
        }

        Err(ScrapeError::NotRecognized {
            url: page_url.clone(),
            reason: "generic parser found too few chapter images",
        })
    }

    /// Attempts to extract a validated catalog/homepage listing from a generic manga site.
    ///
    /// Requires at least 4 distinct same-host card links that carry thumbnail images and titles.
    ///
    /// # Errors
    ///
    /// Returns [`ScrapeError::NotRecognized`] when too few validated catalog cards are present.
    #[expect(
        clippy::too_many_lines,
        reason = "generic heuristic catalog extractor scanning cards, categories, pagination, and filter schema"
    )]
    pub fn parse_catalog_html(
        html: &str,
        page_url: &Url,
        url_kind: UrlKind,
    ) -> Result<CatalogPage, ScrapeError> {
        let doc = Html::parse_document(html);
        let base = effective_base_url(&doc, page_url);
        let host = normalize_catalog_host(page_url.host_str().unwrap_or("unknown"));

        let mut entries = Vec::new();
        let mut seen = HashSet::new();

        for a in doc.select(&CARD_LINK_SEL) {
            if is_inside_chrome(a) {
                continue;
            }
            let Some(href) = a.value().attr("href") else {
                continue;
            };
            let Some(url) = abs_url(&base, href) else {
                continue;
            };
            if normalize_catalog_host(url.host_str().unwrap_or("")) != host {
                continue;
            }
            if url.path() == page_url.path() || url.path().trim_matches('/').is_empty() {
                continue;
            }
            if is_non_series_promo_path(url.path()) {
                continue;
            }
            // Skip obvious chapter links in favor of manga detail cards.
            if extract_chapter_number(url.path()).is_some() {
                continue;
            }
            let card = find_generic_card_ancestor(a);
            let img = a.select(&IMG_SEL).next().or_else(|| {
                let lower_path = url.path().to_ascii_lowercase();
                let is_taxonomy_path = [
                    "/genre/",
                    "/genres/",
                    "/the-loai/",
                    "/tim-truyen/",
                    "/fenlei/",
                    "/leibie/",
                    "/sort/",
                    "/label/",
                    "/theme/",
                    "/themes/",
                    "/genero/",
                    "/generos/",
                    "/categorie/",
                    "/kategori/",
                    "/tag/",
                    "/tags/",
                    "/category/",
                    "/categories/",
                    "/author/",
                    "/artist/",
                ]
                .iter()
                .any(|p| lower_path.starts_with(p));
                let card_has_image_link = card
                    .select(&CARD_LINK_SEL)
                    .any(|link| link.select(&IMG_SEL).next().is_some());
                if is_taxonomy_path || card_has_image_link {
                    None
                } else {
                    card.select(&IMG_SEL).next()
                }
            });
            let Some(img) = img else {
                continue;
            };
            let cover = image_candidates(img, &base).into_iter().next();
            if cover.is_none() {
                continue;
            }

            let title = a
                .value()
                .attr("title")
                .map(clean_text)
                .filter(|s| !s.is_empty())
                .or_else(|| {
                    img.value()
                        .attr("alt")
                        .map(clean_text)
                        .filter(|s| !s.is_empty())
                })
                .or_else(|| {
                    let t = clean_text(&a.text().collect::<Vec<_>>().join(" "));
                    if t.is_empty() { None } else { Some(t) }
                })
                .or_else(|| extract_generic_card_title(card, &base, &url));
            let Some(title) = title else {
                continue;
            };
            let key = url.as_str().trim_end_matches('/').to_owned();
            if !seen.insert(key) {
                continue;
            }
            let genres = extract_generic_card_genres(card);
            let latest_chapter = extract_generic_card_latest_chapter(card);
            let chapter_count = latest_chapter
                .as_deref()
                .and_then(extract_chapter_number)
                .filter(|n| n.is_finite() && *n >= 0.0)
                .map(|n| {
                    #[expect(
                        clippy::as_conversions,
                        clippy::cast_possible_truncation,
                        clippy::cast_sign_loss,
                        reason = "clamped finite non-negative chapter number"
                    )]
                    let floored = n.floor().min(f32::from(u16::MAX)) as u32;
                    floored
                });
            let updated_at = extract_generic_card_updated_at(card);

            entries.push(CatalogEntry {
                url,
                title,
                alt_titles: Vec::new(),
                cover,
                latest_chapter,
                status: None,
                genres,
                source_id: None,
                chapter_count,
                updated_at,
            });
            if entries.len() >= 120 {
                break;
            }
        }

        let is_filtered_or_search = is_filtered_or_search_catalog_url(page_url, url_kind);
        let min_required = if is_filtered_or_search { 1 } else { 4 };
        if entries.len() < min_required {
            return Err(ScrapeError::NotRecognized {
                url: page_url.clone(),
                reason: "generic parser found too few catalog manga entries",
            });
        }

        let site_name = host.trim_start_matches("www.").to_owned();
        let title = extract_title(&doc).unwrap_or_else(|| site_name.clone());
        let search_url_template = discover_search_template(&doc, &base);
        let categories = discover_category_links(&doc, &base, &host);
        let pagination = crate::parse::pagination::extract_universal_pagination(
            &doc,
            &base,
            page_url,
            !entries.is_empty(),
        );
        let filter_schema = crate::parse::filters::extract_generic_filter_schema(&doc, &base, None);
        Ok(CatalogPage {
            url: page_url.clone(),
            site: SiteId::generic(host),
            site_name,
            title,
            url_kind,
            query: None,
            search_url_template,
            entries,
            categories,
            pagination,
            filter_schema,
        })
    }

    /// Classifies and resolves already-fetched HTML into a [`Resolved`] result.
    ///
    /// When the page is a chapter page and a parent manga URL is found, fetches the parent page
    /// through `http` to assemble the full chapter list.
    ///
    /// # Errors
    ///
    /// Returns [`ScrapeError::NotRecognized`] when the HTML does not resemble a manga, chapter,
    /// or catalog page.
    pub async fn resolve_html(
        http: &HttpClient,
        html: &str,
        page_url: &Url,
    ) -> Result<Resolved, ScrapeError> {
        let host = page_url
            .host_str()
            .unwrap_or("unknown")
            .to_ascii_lowercase();
        let (_, _, url_kind) = classify_normalized_url(page_url, &host);

        if matches!(
            url_kind,
            UrlKind::WebsiteHome | UrlKind::CatalogPage | UrlKind::SearchPage
        ) && let Ok(catalog) = Self::parse_catalog_html(html, page_url, url_kind)
        {
            return Ok(Resolved::Catalog(Box::new(catalog)));
        }

        let kind = {
            let doc = Html::parse_document(html);
            classify_page(&doc, page_url)
        };

        match kind {
            PageKind::Chapter => {
                let chapter = Self::parse_chapter_html(html, page_url)?;
                let chapter_ref = ChapterRef::simple(
                    chapter.url.clone(),
                    chapter.name.clone(),
                    extract_chapter_number(&chapter.name)
                        .or_else(|| extract_chapter_number(chapter.url.path())),
                );

                if let Some(manga_url) = chapter.manga_url.as_ref()
                    && let Ok(parent_page) = http.fetch_html(manga_url).await
                    && let Ok(manga) =
                        Self::parse_manga_html(&parent_page.html, &parent_page.final_url)
                {
                    let matched = manga
                        .chapters
                        .iter()
                        .find(|c| c.url == chapter.url)
                        .cloned()
                        .unwrap_or(chapter_ref);
                    return Ok(Resolved::Chapter {
                        manga: Box::new(manga),
                        at: Box::new(matched),
                    });
                }

                let fallback_manga = Manga::minimal(
                    chapter.manga_url.unwrap_or_else(|| chapter.url.clone()),
                    SiteId::generic(host),
                    chapter.name.clone(),
                    None,
                    vec![chapter_ref.clone()],
                );
                Ok(Resolved::Chapter {
                    manga: Box::new(fallback_manga),
                    at: Box::new(chapter_ref),
                })
            }
            PageKind::Manga => {
                let manga = Self::parse_manga_html(html, page_url)?;
                Ok(Resolved::Manga(Box::new(manga)))
            }
            PageKind::Unknown => {
                if html.contains("wp-manga") || html.contains("wp-content/themes/madara") {
                    let ajax_chaps =
                        crate::cms::fetch_madara_chapters_ajax(http, page_url, html).await;
                    if !ajax_chaps.is_empty() {
                        let doc = Html::parse_document(html);
                        let base = effective_base_url(&doc, page_url);
                        let title = extract_title(&doc).unwrap_or_else(|| host.clone());
                        let cover = extract_cover(&doc, &base);
                        let (genres, tags) = extract_tags_and_genres(&doc);
                        let (authors, artists) = extract_creators(&doc);
                        let mut manga = Manga::minimal(
                            page_url.clone(),
                            SiteId::generic(host),
                            title,
                            cover,
                            ajax_chaps,
                        );
                        manga.description = extract_description(&doc);
                        manga.genres = genres;
                        manga.tags = tags;
                        manga.authors = authors;
                        manga.artists = artists;
                        manga.status = extract_status(&doc);
                        return Ok(Resolved::Manga(Box::new(manga)));
                    }
                }
                if let Ok(catalog) = Self::parse_catalog_html(html, page_url, UrlKind::CatalogPage)
                {
                    return Ok(Resolved::Catalog(Box::new(catalog)));
                }
                Err(ScrapeError::NotRecognized {
                    url: page_url.clone(),
                    reason: "page has neither chapter images, chapter list, nor manga catalog",
                })
            }
        }
    }
}

#[async_trait]
impl Source for GenericSource {
    fn id(&self) -> &'static str {
        "generic"
    }

    fn metadata(&self) -> AdapterMetadata {
        AdapterMetadata {
            id: "generic",
            name: "Universal Heuristic Engine",
            version: "2.0.0",
            domains: &["*"],
            auth_support: AdapterAuthSupport::OptionalUserSession,
            strategies: &[
                ExtractionStrategyKind::StructuredDataAndApi,
                ExtractionStrategyKind::NativeHtml,
                ExtractionStrategyKind::BrowserRendering,
            ],
            known_limitations: &[
                "Sites with heavy obfuscation, paid accounts, or canvas DRM may require authorized browser reading.",
            ],
        }
    }

    fn matches(&self, _url: &Url) -> bool {
        true
    }

    async fn resolve(&self, http: &HttpClient, url: &Url) -> Result<Resolved, ScrapeError> {
        let page = http.fetch_html(url).await?;
        match Self::resolve_html(http, &page.html, &page.final_url).await {
            Ok(resolved) => Ok(resolved),
            Err(err)
                if matches!(err, ScrapeError::NotRecognized { .. })
                    && crate::cms::is_root_landing_url(&page.final_url) =>
            {
                if let Some((cat, _)) = crate::cms::try_follow_landing_page_catalog(
                    http,
                    &page,
                    &page.final_url,
                    crate::cms::CmsKind::UniversalHeuristic,
                    None,
                    1,
                )
                .await
                {
                    return Ok(Resolved::Catalog(Box::new(cat)));
                }
                Err(err)
            }
            Err(err) => Err(err),
        }
    }

    async fn chapter(&self, http: &HttpClient, url: &Url) -> Result<Chapter, ScrapeError> {
        let page = http.fetch_html(url).await?;
        Self::parse_chapter_html(&page.html, &page.final_url)
    }
}

/// Inspects `<form>` elements on a catalog or homepage to synthesize a `{query}` search URL template.
#[must_use]
pub fn discover_search_template(doc: &Html, base: &Url) -> Option<String> {
    for form in doc.select(&SEARCH_FORM_SEL) {
        let method = form.value().attr("method").unwrap_or("get");
        if !method.eq_ignore_ascii_case("get") {
            continue;
        }
        let action_raw = form.value().attr("action").unwrap_or("/");
        let Some(action_url) = abs_url(base, action_raw) else {
            continue;
        };
        for input in form.select(&INPUT_NAME_SEL) {
            let input_type = input.value().attr("type").unwrap_or("text");
            if !matches!(
                input_type.to_ascii_lowercase().as_str(),
                "text" | "search" | ""
            ) {
                continue;
            }
            let Some(name) = input.value().attr("name").map(str::trim) else {
                continue;
            };
            if matches!(
                name.to_ascii_lowercase().as_str(),
                "q" | "s"
                    | "search"
                    | "keyword"
                    | "keywords"
                    | "query"
                    | "title"
                    | "k"
                    | "key"
                    | "keys"
                    | "kw"
                    | "wd"
                    | "word"
                    | "searchkey"
                    | "search_word"
                    | "search_query"
                    | "stx"
                    | "name"
                    | "term"
            ) {
                let sep = if action_url.query().is_some() {
                    "&"
                } else {
                    "?"
                };
                return Some(format!("{action_url}{sep}{name}={{query}}"));
            }
        }
    }
    None
}

fn discover_category_links(doc: &Html, base: &Url, host: &str) -> Vec<NavLink> {
    let mut out = Vec::new();
    let mut seen = HashSet::new();
    for a in doc.select(&CARD_LINK_SEL) {
        let Some(href) = a.value().attr("href") else {
            continue;
        };
        let Some(u) = abs_url(base, href) else {
            continue;
        };
        if normalize_catalog_host(u.host_str().unwrap_or("")) != host {
            continue;
        }
        let path_low = u.path().to_ascii_lowercase();
        if ![
            "/genre/",
            "/genres/",
            "/the-loai/",
            "/tim-truyen/",
            "/manga-genre/",
            "/fenlei/",
            "/leibie/",
            "/sort/",
            "/label/",
            "/theme/",
            "/themes/",
            "/genero/",
            "/generos/",
            "/categorie/",
            "/kategori/",
            "/tag/",
            "/tags/",
            "/category/",
            "/danh-muc/",
            "/latest",
            "/popular",
            "/completed",
            "/hoan-thanh",
            "/moi-cap-nhat",
        ]
        .iter()
        .any(|p| path_low.contains(p))
        {
            continue;
        }
        let label = clean_text(&a.text().collect::<String>());
        let char_len = label.chars().count();
        if !(1..=36).contains(&char_len) {
            continue;
        }
        if seen.insert(u.as_str().to_owned()) {
            out.push(NavLink {
                label,
                url: u,
                kind: UrlKind::CatalogPage,
            });
            if out.len() >= 96 {
                break;
            }
        }
    }
    out
}

fn normalize_catalog_host(host: &str) -> String {
    let lower = host.trim().to_ascii_lowercase();
    let without_www = lower.strip_prefix("www.").unwrap_or(&lower);
    without_www
        .strip_prefix("m.")
        .unwrap_or(without_www)
        .to_owned()
}

fn find_generic_card_ancestor(anchor: ElementRef<'_>) -> ElementRef<'_> {
    let mut cur = anchor;
    for _ in 0..3 {
        let Some(parent) = cur.parent().and_then(ElementRef::wrap) else {
            break;
        };
        let tag = parent.value().name();
        if matches!(tag, "main" | "body" | "section" | "ul" | "ol" | "html") {
            break;
        }
        if matches!(tag, "article" | "li") {
            return parent;
        }
        if let Some(cls) = parent.value().attr("class") {
            let low = cls.to_ascii_lowercase();
            if low.contains("card")
                || low.contains("item")
                || low.contains("manga")
                || low.contains("series")
                || low.contains("comic")
                || low.contains("entry")
            {
                return parent;
            }
        }
        cur = parent;
    }
    anchor
}

fn extract_generic_card_title(
    card: ElementRef<'_>,
    base: &Url,
    target_url: &Url,
) -> Option<String> {
    let target_key = target_url.as_str().trim_end_matches('/');
    for link in card.select(&CARD_LINK_SEL) {
        let Some(href) = link.value().attr("href") else {
            continue;
        };
        let Some(resolved) = abs_url(base, href) else {
            continue;
        };
        if resolved.as_str().trim_end_matches('/') == target_key {
            let txt = clean_text(&link.text().collect::<Vec<_>>().join(" "));
            if !txt.is_empty() && txt.chars().count() <= 160 {
                return Some(txt);
            }
            if let Some(t) = link
                .value()
                .attr("title")
                .map(clean_text)
                .filter(|s| !s.is_empty() && s.chars().count() <= 160)
            {
                return Some(t);
            }
        }
    }
    card.select(&CARD_TITLE_SEL).find_map(|el| {
        let txt = clean_text(&el.text().collect::<Vec<_>>().join(" "));
        if !txt.is_empty() && txt.chars().count() <= 160 {
            Some(txt)
        } else {
            None
        }
    })
}

fn extract_generic_card_genres(card: ElementRef<'_>) -> Vec<String> {
    let mut genres = Vec::new();
    for el in card.select(&CARD_GENRE_SEL) {
        let txt = clean_text(&el.text().collect::<Vec<_>>().join(" "));
        let char_len = txt.chars().count();
        if !(1..=36).contains(&char_len) {
            continue;
        }
        if txt.to_ascii_lowercase().starts_with("chap") {
            continue;
        }
        if !genres
            .iter()
            .any(|existing: &String| existing.eq_ignore_ascii_case(&txt))
        {
            genres.push(txt);
            if genres.len() >= 12 {
                break;
            }
        }
    }
    genres
}

fn extract_generic_card_latest_chapter(card: ElementRef<'_>) -> Option<String> {
    card.select(&CARD_CHAPTER_SEL).find_map(|el| {
        let txt = clean_text(&el.text().collect::<Vec<_>>().join(" "));
        if txt.is_empty() || txt.chars().count() > 48 {
            None
        } else {
            Some(txt)
        }
    })
}

fn extract_generic_card_updated_at(card: ElementRef<'_>) -> Option<String> {
    card.select(&CARD_TIME_SEL).find_map(|el| {
        let txt = clean_text(&el.text().collect::<Vec<_>>().join(" "));
        if txt.is_empty() || txt.chars().count() > 40 {
            None
        } else {
            Some(txt)
        }
    })
}

fn is_filtered_or_search_catalog_url(page_url: &Url, url_kind: UrlKind) -> bool {
    if url_kind == UrlKind::SearchPage {
        return true;
    }
    let path_low = page_url.path().to_ascii_lowercase();
    if [
        "/genre/",
        "/genres/",
        "/the-loai/",
        "/tim-truyen/",
        "/manga-genre/",
        "/fenlei/",
        "/leibie/",
        "/sort/",
        "/label/",
        "/theme/",
        "/themes/",
        "/genero/",
        "/generos/",
        "/categorie/",
        "/kategori/",
        "/tag/",
        "/tags/",
        "/category/",
        "/danh-muc/",
        "/search",
        "/tim-kiem",
        "/tim-truyen-nang-cao",
    ]
    .iter()
    .any(|seg| path_low.contains(seg))
    {
        return true;
    }
    page_url.query_pairs().any(|(k, v)| {
        !v.trim().is_empty()
            && matches!(
                k.to_ascii_lowercase().as_str(),
                "genre"
                    | "genre[]"
                    | "genres"
                    | "notgenres"
                    | "tag"
                    | "tags"
                    | "category"
                    | "notcategory"
                    | "s"
                    | "q"
                    | "keyword"
                    | "minchapter"
            )
    })
}
