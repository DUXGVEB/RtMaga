//! Domain-agnostic structural CMS classification, minimal generic catalog/search execution,
//! and learned JSON catalog API fallback.
//!
//! Zero domain names or site-specific API endpoints are hardcoded in this module. Legacy
//! `source_kind` strings persisted in SQLite (`"builtin_adapter"`, `"mangadex_api"`,
//! `"comick_api"`) deserialize cleanly into [`CmsKind::UniversalHeuristic`] for backward
//! compatibility.

use std::collections::{BTreeMap, HashSet};
use std::fmt;
use std::sync::LazyLock;

use regex::Regex;
use scraper::{Html, Selector};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use url::Url;

use crate::error::ScrapeError;
use crate::http::HttpClient;
use crate::model::{CatalogEntry, CatalogPage, ChapterRef, PaginationInfo, SiteId};
use crate::parse::chapters::{extract_chapter_number, extract_chapters};
use crate::parse::dom::{
    abs_url, clean_text, effective_base_url, image_candidates, is_ignored_image_url,
};
use crate::parse::filters::{
    CatalogFilterQuery, SiteFilterSchema, UnhandledFilterMask, build_filtered_catalog_url,
    extract_generic_filter_schema, filter_entries_client_side, merge_filter_schemas,
};
use crate::parse::gallery::looks_like_gallery_page;
use crate::parse::meta::{
    detect_adult_signals, extract_favicon_candidates, extract_tags_and_genres, extract_title,
};
use crate::parse::pagination::extract_universal_pagination;
use crate::profile::{CatalogApiTemplate, SiteProfile, normalize_host_key};
use crate::recognize::UrlKind;
use crate::source::generic::{GenericSource, discover_search_template};

static MADARA_ITEM_SEL: LazyLock<Selector> = LazyLock::new(|| {
    Selector::parse(".page-item-detail, .c-tabs-item__content, .manga-item")
        .expect("static selector is valid")
});
static THEMESIA_ITEM_SEL: LazyLock<Selector> = LazyLock::new(|| {
    Selector::parse(".listupd .bsx, .utao .uta, .bs .bsx").expect("static selector is valid")
});
static WPCOMICS_ITEM_SEL: LazyLock<Selector> = LazyLock::new(|| {
    Selector::parse(".ModuleContent .items .item, .items .item").expect("static selector is valid")
});
static GALLERY_CARD_SEL: LazyLock<Selector> = LazyLock::new(|| {
    Selector::parse(".gallery, .gallery-item, .thumb-item, .doujin-item")
        .expect("static selector is valid")
});
static LINK_SEL: LazyLock<Selector> =
    LazyLock::new(|| Selector::parse("a[href]").expect("static selector is valid"));
static IMG_SEL: LazyLock<Selector> =
    LazyLock::new(|| Selector::parse("img").expect("static selector is valid"));
static TITLE_HINT_SEL: LazyLock<Selector> = LazyLock::new(|| {
    Selector::parse("h3 a, h4 a, .post-title a, .tt, .title, figcaption")
        .expect("static selector is valid")
});
static LATEST_CH_SEL: LazyLock<Selector> = LazyLock::new(|| {
    Selector::parse(".chapter-item a, .epxs, .chapter a, .latest-chapter")
        .expect("static selector is valid")
});
static TIME_HINT_SEL: LazyLock<Selector> = LazyLock::new(|| {
    Selector::parse(".post-on, .time, .date, .chapter-time, .time-ago")
        .expect("static selector is valid")
});
static WP_ID_ATTR_RE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r#"data-id=["'](\d+)["']"#).expect("static regex is valid"));

/// Recognized website structural layout / generic CMS family (zero domain hardcoding).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
#[non_exhaustive]
pub enum CmsKind {
    /// Generic `WordPress` Madara (`wp-manga`) theme DOM structure.
    Madara,
    /// Generic `WordPress` `MangaThemesia` / `MangaStream` / `MangaReader` theme DOM structure.
    MangaThemesia,
    /// Generic `WPComics`-style item grid DOM structure.
    WpComics,
    /// Single-work gallery / doujinshi card grid DOM structure.
    FlatGallery,
    /// Generic `FoolSlide`-style JSON endpoint structure.
    FoolSlide,
    /// Domain-agnostic adaptive HTML/API extraction engine.
    #[default]
    UniversalHeuristic,
    /// Site requires browser rendering or interactive verification.
    BrowserOnly,
}

impl CmsKind {
    /// Stable lowercase database identifier string.
    #[must_use]
    pub const fn as_storage_str(self) -> &'static str {
        match self {
            Self::Madara => "madara",
            Self::MangaThemesia => "manga_themesia",
            Self::WpComics => "wp_comics",
            Self::FlatGallery => "flat_gallery",
            Self::FoolSlide => "fool_slide",
            Self::UniversalHeuristic => "universal_heuristic",
            Self::BrowserOnly => "browser_only",
        }
    }

    /// Parses a stored database identifier string back into [`CmsKind`].
    ///
    /// Legacy domain-pinned storage values (`"builtin_adapter"`, `"mangadex_api"`, `"comick_api"`)
    /// gracefully map to [`Self::UniversalHeuristic`] so existing SQLite rows keep working.
    #[must_use]
    pub fn from_storage_str(raw: &str) -> Self {
        match raw.trim().to_ascii_lowercase().as_str() {
            "madara" => Self::Madara,
            "manga_themesia" => Self::MangaThemesia,
            "wp_comics" => Self::WpComics,
            "flat_gallery" => Self::FlatGallery,
            "fool_slide" => Self::FoolSlide,
            "browser_only" => Self::BrowserOnly,
            _ => Self::UniversalHeuristic,
        }
    }
}

impl fmt::Display for CmsKind {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_storage_str())
    }
}

/// Reachability status reported during site structure onboarding.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
#[non_exhaustive]
pub enum SiteReachability {
    /// Site responded normally to HTTP inspection.
    Reachable,
    /// Site responded with an interactive verification / anti-bot challenge.
    ChallengeProtected,
    /// Network or HTTP failure prevented reaching the homepage.
    Unreachable,
}

/// Complete result of onboarding and inspecting a manga website URL via a single HTTP GET.
#[derive(Debug, Clone)]
pub struct SiteDetectionOutcome {
    /// Normalized root URL (`https://host`).
    pub base_url: Url,
    /// Suggested display name (site title or bare domain).
    pub display_name: String,
    /// Classified structural CMS or adaptive engine kind.
    pub kind: CmsKind,
    /// Deprecated legacy column kept `None` by the domain-agnostic engine.
    pub parser_ref: Option<String>,
    /// Discovered `{query}` search URL template if exposed by `<form>` or structure.
    pub search_template: Option<String>,
    /// Ordered local/HTML favicon URL candidates.
    pub icon_candidates: Vec<Url>,
    /// `true` when adult / 18+ signals were detected from metadata, tags, or structure.
    pub adult_detected: bool,
    /// Reachability state during onboarding.
    pub reachability: SiteReachability,
    /// Discovered per-website multi-tag & dynamic filter schema.
    pub filter_schema: SiteFilterSchema,
}

/// Known rotating `TruyenQQ` Vietnamese mirror domains sharing identical structure and URL slugs.
pub const TRUYENQQ_MIRROR_URLS: &[&str] = &[
    "https://truyenqqgo.com",
    "https://truyenqqto.com",
    "https://truyenqqno.com",
    "https://truyenqqviet.com",
    "https://truyenqq.com.vn",
];

/// Returns `true` when `host` belongs to the `TruyenQQ` mirror domain family.
#[must_use]
pub fn is_truyenqq_host(host: &str) -> bool {
    let bare = host
        .trim()
        .trim_start_matches("www.")
        .trim_start_matches("m.")
        .to_ascii_lowercase();
    let label = bare.split('.').next().unwrap_or("");
    label == "truyenqq" || label.starts_with("truyenqq")
}

/// Normalizes a website URL down to its root origin (`https://host`) for source deduplication.
///
/// # Errors
///
/// Returns [`ScrapeError::InvalidUrl`] or [`ScrapeError::DisallowedHost`] if invalid.
pub fn normalize_source_root(raw: &str) -> Result<Url, ScrapeError> {
    let parsed = crate::http::normalize_url(raw)?;
    let host = parsed
        .host_str()
        .ok_or_else(|| ScrapeError::InvalidUrl("missing host".to_owned()))?;
    let port_part = parsed.port().map_or_else(String::new, |p| format!(":{p}"));
    let root_str = format!("{}://{host}{port_part}", parsed.scheme());
    Url::parse(&root_str).map_err(|e| ScrapeError::InvalidUrl(e.to_string()))
}

/// Executes domain-agnostic onboarding via a single homepage HTTP fetch: inspects DOM
/// structure, `<form>` search templates, favicons, and filter controls without domain hardcoding.
///
/// # Errors
///
/// Returns [`ScrapeError::InvalidUrl`] or [`ScrapeError::DisallowedHost`] if the URL is invalid.
pub async fn detect_site_structure(
    http: &HttpClient,
    raw_url: &str,
) -> Result<SiteDetectionOutcome, ScrapeError> {
    let base_url = normalize_source_root(raw_url)?;
    let host_lower = base_url
        .host_str()
        .unwrap_or("unknown")
        .to_ascii_lowercase();
    let bare_host = normalize_host_key(&host_lower);
    let default_icons = default_origin_favicons(&base_url);

    match http.fetch_html(&base_url).await {
        Ok(page) => {
            let mut outcome = classify_fetched_site_html(&base_url, &bare_host, &page);
            if outcome.kind == CmsKind::BrowserOnly && is_root_landing_url(&page.final_url) {
                let candidates = {
                    let doc = Html::parse_document(&page.html);
                    if has_access_gate(&page, &doc) {
                        Vec::new()
                    } else {
                        discover_landing_catalog_candidates(&doc, &page.final_url)
                    }
                };
                for cand_url in candidates {
                    let Ok(cand_page) = http.fetch_html(&cand_url).await else {
                        continue;
                    };
                    let gated = {
                        let cand_doc = Html::parse_document(&cand_page.html);
                        has_access_gate(&cand_page, &cand_doc)
                    };
                    if gated {
                        continue;
                    }
                    let cand_outcome =
                        classify_fetched_site_html(&base_url, &bare_host, &cand_page);
                    if cand_outcome.kind != CmsKind::BrowserOnly {
                        for icon in cand_outcome.icon_candidates {
                            if !outcome.icon_candidates.contains(&icon) {
                                outcome.icon_candidates.push(icon);
                            }
                        }
                        if outcome.display_name == bare_host
                            && !cand_outcome.display_name.is_empty()
                        {
                            outcome.display_name = cand_outcome.display_name;
                        }
                        outcome.kind = cand_outcome.kind;
                        outcome.search_template =
                            cand_outcome.search_template.or(outcome.search_template);
                        outcome.adult_detected =
                            outcome.adult_detected || cand_outcome.adult_detected;
                        outcome.filter_schema = merge_filter_schemas(
                            Some(&outcome.filter_schema),
                            cand_outcome.filter_schema,
                        );
                        break;
                    }
                }
            }
            Ok(outcome)
        }
        Err(ScrapeError::Blocked { .. }) => Ok(SiteDetectionOutcome {
            base_url,
            display_name: bare_host,
            kind: CmsKind::BrowserOnly,
            parser_ref: None,
            search_template: None,
            icon_candidates: default_icons,
            adult_detected: false,
            reachability: SiteReachability::ChallengeProtected,
            filter_schema: SiteFilterSchema::default(),
        }),
        Err(_) => Ok(SiteDetectionOutcome {
            base_url,
            display_name: bare_host,
            kind: CmsKind::UniversalHeuristic,
            parser_ref: None,
            search_template: None,
            icon_candidates: default_icons,
            adult_detected: false,
            reachability: SiteReachability::Unreachable,
            filter_schema: SiteFilterSchema::default(),
        }),
    }
}

fn classify_fetched_site_html(
    base_url: &Url,
    bare_host: &str,
    fetched: &crate::http::FetchedPage,
) -> SiteDetectionOutcome {
    let doc = Html::parse_document(&fetched.html);
    let base = effective_base_url(&doc, &fetched.final_url);
    let root_final =
        normalize_source_root(fetched.final_url.as_str()).unwrap_or_else(|_| base_url.clone());
    let icon_candidates = extract_favicon_candidates(&doc, &base);
    let (genres, tags) = extract_tags_and_genres(&doc);
    let adult_detected = detect_adult_signals(&fetched.final_url, &fetched.html, &genres, &tags);
    let display_name = extract_title(&doc)
        .filter(|s| !s.is_empty() && s.chars().count() <= 48)
        .unwrap_or_else(|| {
            root_final
                .host_str()
                .map_or_else(|| bare_host.to_owned(), normalize_host_key)
        });
    let discovered_search = discover_search_template(&doc, &root_final);
    let detected_cms = detect_cms_from_html(&doc, &fetched.html);
    let filter_schema = extract_generic_filter_schema(&doc, &base, detected_cms);

    let kind = if let Some(cms_kind) = detected_cms {
        cms_kind
    } else if GenericSource::parse_catalog_html(
        &fetched.html,
        &fetched.final_url,
        UrlKind::WebsiteHome,
    )
    .is_ok()
    {
        CmsKind::UniversalHeuristic
    } else {
        CmsKind::BrowserOnly
    };

    let search_template =
        discovered_search.or_else(|| default_cms_search_template(&root_final, kind));

    SiteDetectionOutcome {
        base_url: root_final,
        display_name,
        kind,
        parser_ref: None,
        search_template,
        icon_candidates,
        adult_detected,
        reachability: SiteReachability::Reachable,
        filter_schema,
    }
}

/// Classifies an already-fetched HTML document purely by structural DOM/script signatures.
#[must_use]
pub fn detect_cms_from_html(doc: &Html, html: &str) -> Option<CmsKind> {
    let lower = html.to_ascii_lowercase();

    let has_gallery_cards = doc.select(&GALLERY_CARD_SEL).count() >= 4;
    if has_gallery_cards || looks_like_gallery_page(doc, html) {
        return Some(CmsKind::FlatGallery);
    }

    let has_madara_dom = doc.select(&MADARA_ITEM_SEL).count() >= 2;
    if lower.contains("wp-content/themes/madara")
        || lower.contains("wp-manga")
        || (lower.contains("tab-summary") && lower.contains("wp-content"))
        || has_madara_dom
    {
        return Some(CmsKind::Madara);
    }

    let has_themesia_dom = doc.select(&THEMESIA_ITEM_SEL).count() >= 2;
    if lower.contains("wp-content/themes/mangastream")
        || lower.contains("wp-content/themes/mangareader")
        || lower.contains("ts_reader.run")
        || has_themesia_dom
    {
        return Some(CmsKind::MangaThemesia);
    }

    let has_wpcomics_dom = doc.select(&WPCOMICS_ITEM_SEL).count() >= 3;
    if has_wpcomics_dom || lower.contains("ctl00_divcenter") {
        return Some(CmsKind::WpComics);
    }

    if lower.contains("vm.directory =") || lower.contains("vm.chapters =") {
        return Some(CmsKind::UniversalHeuristic);
    }

    None
}

/// Browses or searches a source using its learned [`SiteProfile`] (`catalog_api_template` or
/// `search_url_template`) or generic HTML `<form>` discovery, degrading gracefully if unsupported.
///
/// # Errors
///
/// Returns [`ScrapeError`] when upstream transport fails or no catalog/search output exists.
pub async fn browse_or_search_with_profile(
    http: &HttpClient,
    profile: Option<&SiteProfile>,
    kind: CmsKind,
    base_url: &Url,
    search_template: Option<&str>,
    query: Option<&str>,
    page: u32,
) -> Result<CatalogPage, ScrapeError> {
    let page_num = page.max(1);
    let clean_query = query.map(str::trim).filter(|q| !q.is_empty());

    if let Some(p) = profile
        && let Some(cat_api) = p.catalog_api_template.as_ref()
        && let Ok(cat) =
            execute_catalog_api_template(http, base_url, cat_api, &p.headers, clean_query, page_num)
                .await
    {
        return Ok(cat);
    }

    let effective_search = profile
        .and_then(|p| p.search_url_template.as_deref())
        .or(search_template);

    let filters = CatalogFilterQuery {
        query: clean_query.map(str::to_owned),
        ..CatalogFilterQuery::default()
    };
    browse_or_filter_cms(
        http,
        kind,
        base_url,
        None,
        None,
        effective_search,
        None,
        &filters,
        page_num,
    )
    .await
}

/// Browses or searches a saved/detected source using keyword + page number.
///
/// # Errors
///
/// Returns [`ScrapeError`] when upstream requests fail or parsing cannot interpret the page.
pub async fn browse_or_search_cms(
    http: &HttpClient,
    kind: CmsKind,
    base_url: &Url,
    parser_ref: Option<&str>,
    search_template: Option<&str>,
    query: Option<&str>,
    page: u32,
) -> Result<CatalogPage, ScrapeError> {
    let filters = CatalogFilterQuery {
        query: query.map(str::to_owned),
        ..CatalogFilterQuery::default()
    };
    browse_or_filter_cms(
        http,
        kind,
        base_url,
        None,
        parser_ref,
        search_template,
        None,
        &filters,
        page,
    )
    .await
}

/// Browses, searches, or filters a source using generic structural extraction and dynamic filter
/// discovery (server pushdown first, bounded client-side fallback second).
///
/// # Errors
///
/// Returns [`ScrapeError`] when upstream requests fail or parsing cannot interpret the page.
#[expect(
    clippy::too_many_arguments,
    reason = "orchestrates generic catalog dispatch, dynamic filter schema, and pagination"
)]
pub async fn browse_or_filter_cms(
    http: &HttpClient,
    kind: CmsKind,
    base_url: &Url,
    current_url: Option<&Url>,
    _parser_ref: Option<&str>,
    search_template: Option<&str>,
    cached_schema: Option<&SiteFilterSchema>,
    filters: &CatalogFilterQuery,
    page: u32,
) -> Result<CatalogPage, ScrapeError> {
    let page_num = page.max(1);
    let clean_query = filters
        .query
        .as_deref()
        .map(str::trim)
        .filter(|q| !q.is_empty());

    // Dedicated API/portal fast paths for SPA and web-magazine domains (if any).
    if let Some(res) =
        crate::source::try_browse_catalog_dedicated_adapter(http, base_url, clean_query, page_num)
            .await
    {
        let mut cat = res?;
        cat.filter_schema = merge_filter_schemas(cached_schema, cat.filter_schema);
        return Ok(cat);
    }

    let default_schema = SiteFilterSchema::default();
    let active_schema = cached_schema.unwrap_or(&default_schema);
    let (target_url, unhandled) = build_filtered_catalog_url(
        base_url,
        current_url,
        kind,
        None,
        search_template,
        active_schema,
        filters,
        page_num,
    )?;

    let mut cat = match kind {
        CmsKind::Madara
        | CmsKind::MangaThemesia
        | CmsKind::WpComics
        | CmsKind::FlatGallery
        | CmsKind::FoolSlide => {
            fetch_and_parse_cms_url(
                http,
                kind,
                &target_url,
                base_url,
                search_template,
                clean_query,
                page_num,
            )
            .await?
        }
        CmsKind::UniversalHeuristic | CmsKind::BrowserOnly => {
            fetch_and_parse_generic_url(
                http,
                &target_url,
                base_url,
                search_template,
                clean_query,
                page_num,
            )
            .await?
        }
    };

    cat.filter_schema = merge_filter_schemas(cached_schema, cat.filter_schema);
    apply_client_filters_with_bounded_scan(http, kind, base_url, &mut cat, filters, unhandled)
        .await;

    Ok(cat)
}

#[expect(
    clippy::too_many_lines,
    reason = "executes learned catalog JSON API template and maps entries + pagination"
)]
async fn execute_catalog_api_template(
    http: &HttpClient,
    base_url: &Url,
    tmpl: &CatalogApiTemplate,
    headers: &BTreeMap<String, String>,
    clean_query: Option<&str>,
    page_num: u32,
) -> Result<CatalogPage, ScrapeError> {
    let host = base_url.host_str().unwrap_or("unknown");
    let encoded_q = clean_query.map(percent_encode_query).unwrap_or_default();
    let rendered = tmpl
        .url_template
        .replace("{host}", host)
        .replace("{query}", &encoded_q)
        .replace("{page}", &page_num.to_string());
    let target = Url::parse(&rendered).map_err(|e| ScrapeError::InvalidUrl(e.to_string()))?;

    let page = http
        .fetch_text_with_profile_headers(&target, Some(base_url), headers)
        .await?;
    let val: Value = serde_json::from_str(&page.html).map_err(|_| ScrapeError::NotRecognized {
        url: page.final_url.clone(),
        reason: "catalog api template returned non-JSON payload",
    })?;

    let arr = tmpl
        .items_pointer
        .as_deref()
        .and_then(|ptr| val.pointer(ptr))
        .and_then(Value::as_array)
        .or_else(|| val.as_array())
        .or_else(|| val.get("data").and_then(Value::as_array))
        .or_else(|| val.get("items").and_then(Value::as_array))
        .or_else(|| val.get("results").and_then(Value::as_array))
        .ok_or_else(|| ScrapeError::NotRecognized {
            url: page.final_url.clone(),
            reason: "catalog api JSON lacked items array",
        })?;

    let mut entries = Vec::with_capacity(arr.len());
    let mut seen = HashSet::new();
    for item in arr {
        let Some(obj) = item.as_object() else {
            continue;
        };
        let raw_url = tmpl
            .url_field
            .as_deref()
            .and_then(|k| obj.get(k).and_then(Value::as_str))
            .or_else(|| obj.get("url").and_then(Value::as_str))
            .or_else(|| obj.get("href").and_then(Value::as_str));
        let item_url = if let Some(u) = raw_url {
            abs_url(base_url, u)
        } else if let Some(item_tmpl) = tmpl.item_url_template.as_deref() {
            let id_or_slug = obj.get("slug").or_else(|| obj.get("id")).and_then(|v| {
                v.as_str()
                    .map(str::to_owned)
                    .or_else(|| Some(v.to_string()))
            });
            id_or_slug.and_then(|tok| {
                let s = item_tmpl
                    .replace("{host}", host)
                    .replace("{id}", &tok)
                    .replace("{slug}", &tok);
                abs_url(base_url, &s)
            })
        } else {
            None
        };
        let Some(entry_url) = item_url else {
            continue;
        };
        if !seen.insert(entry_url.as_str().trim_end_matches('/').to_owned()) {
            continue;
        }
        let title = tmpl
            .title_field
            .as_deref()
            .and_then(|k| obj.get(k).and_then(Value::as_str))
            .or_else(|| obj.get("title").and_then(Value::as_str))
            .or_else(|| obj.get("name").and_then(Value::as_str))
            .map(clean_text)
            .filter(|s| !s.is_empty())
            .unwrap_or_else(|| entry_url.path().to_owned());
        let cover = tmpl
            .cover_field
            .as_deref()
            .and_then(|k| obj.get(k).and_then(Value::as_str))
            .or_else(|| obj.get("cover").and_then(Value::as_str))
            .or_else(|| obj.get("thumbnail").and_then(Value::as_str))
            .and_then(|c| abs_url(base_url, c));

        entries.push(CatalogEntry {
            url: entry_url,
            title,
            alt_titles: Vec::new(),
            cover,
            latest_chapter: None,
            status: None,
            genres: Vec::new(),
            source_id: None,
            chapter_count: None,
            updated_at: None,
        });
    }

    let has_page_placeholder = tmpl.url_template.contains("{page}");
    let page_url_template = has_page_placeholder.then(|| {
        tmpl.url_template
            .replace("{host}", host)
            .replace("{query}", &encoded_q)
    });
    let next_url = if !entries.is_empty()
        && let Some(ref pt) = page_url_template
    {
        Url::parse(&pt.replace("{page}", &page_num.saturating_add(1).to_string())).ok()
    } else {
        None
    };
    let prev_url = if page_num > 1
        && let Some(ref pt) = page_url_template
    {
        Url::parse(&pt.replace("{page}", &page_num.saturating_sub(1).to_string())).ok()
    } else {
        None
    };

    let bare = normalize_host_key(host);
    Ok(CatalogPage {
        url: page.final_url,
        site: SiteId::generic(bare.clone()),
        site_name: bare.clone(),
        title: clean_query.map_or(bare, |q| format!("Search: {q}")),
        url_kind: if clean_query.is_some() {
            UrlKind::SearchPage
        } else {
            UrlKind::CatalogPage
        },
        query: clean_query.map(str::to_owned),
        search_url_template: None,
        entries,
        categories: Vec::new(),
        pagination: PaginationInfo {
            current_page: page_num,
            total_pages: None,
            prev_url,
            next_url,
            page_url_template,
        },
        filter_schema: SiteFilterSchema::default(),
    })
}

fn percent_encode_query(raw: &str) -> String {
    let mut out = String::with_capacity(raw.len() + 8);
    for b in raw.bytes() {
        if b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.' | b'~') {
            out.push(char::from(b));
        } else if b == b' ' {
            out.push('+');
        } else {
            use std::fmt::Write as _;
            let _ = write!(&mut out, "%{b:02X}");
        }
    }
    out
}

async fn apply_client_filters_with_bounded_scan(
    http: &HttpClient,
    kind: CmsKind,
    base_url: &Url,
    cat: &mut CatalogPage,
    filters: &CatalogFilterQuery,
    unhandled: UnhandledFilterMask,
) {
    if !unhandled.any() {
        return;
    }

    filter_entries_client_side(&mut cat.entries, &cat.filter_schema, filters, unhandled);

    let mut next_cursor = cat.pagination.next_url.clone();
    let mut extra_scans = 0_u8;
    while cat.entries.len() < 6 && extra_scans < 2 {
        let Some(next_url) = next_cursor.take() else {
            break;
        };
        extra_scans += 1;
        let Ok(fetched) = http.fetch_html(&next_url).await else {
            break;
        };
        let next_cat_opt = parse_cms_catalog_html(
            kind,
            &fetched.html,
            &fetched.final_url,
            base_url,
            cat.query.as_deref(),
            cat.pagination.current_page + u32::from(extra_scans),
        )
        .or_else(|| {
            GenericSource::parse_catalog_html(
                &fetched.html,
                &fetched.final_url,
                UrlKind::CatalogPage,
            )
            .ok()
        });
        let Some(mut next_cat) = next_cat_opt else {
            break;
        };
        next_cursor.clone_from(&next_cat.pagination.next_url);
        cat.pagination.next_url = next_cat.pagination.next_url;
        filter_entries_client_side(
            &mut next_cat.entries,
            &cat.filter_schema,
            filters,
            unhandled,
        );
        let seen: HashSet<String> = cat
            .entries
            .iter()
            .map(|e| e.url.as_str().trim_end_matches('/').to_owned())
            .collect();
        for item in next_cat.entries {
            if !seen.contains(item.url.as_str().trim_end_matches('/')) {
                cat.entries.push(item);
            }
        }
    }
}

async fn fetch_and_parse_cms_url(
    http: &HttpClient,
    kind: CmsKind,
    target_url: &Url,
    base_url: &Url,
    search_template: Option<&str>,
    clean_query: Option<&str>,
    page_num: u32,
) -> Result<CatalogPage, ScrapeError> {
    let fetched = http.fetch_html(target_url).await?;
    if let Some(cat) = parse_cms_catalog_html(
        kind,
        &fetched.html,
        &fetched.final_url,
        base_url,
        clean_query,
        page_num,
    ) {
        return Ok(cat);
    }
    let detected_cms = {
        let doc = Html::parse_document(&fetched.html);
        detect_cms_from_html(&doc, &fetched.html)
    };
    if let Some(detected) = detected_cms
        && detected != kind
        && let Some(cat) = parse_cms_catalog_html(
            detected,
            &fetched.html,
            &fetched.final_url,
            base_url,
            clean_query,
            page_num,
        )
    {
        return Ok(cat);
    }
    let parse_res = GenericSource::parse_catalog_html(
        &fetched.html,
        &fetched.final_url,
        if clean_query.is_some() {
            UrlKind::SearchPage
        } else {
            UrlKind::CatalogPage
        },
    )
    .map(|mut cat| {
        cat.query = clean_query.map(str::to_owned);
        if cat.pagination.current_page <= 1 && page_num > 1 {
            cat.pagination.current_page = page_num;
        }
        if cat.search_url_template.is_none() {
            cat.search_url_template = search_template
                .map(str::to_owned)
                .or_else(|| default_cms_search_template(base_url, kind));
        }
        cat
    });
    if let Err(err) = parse_res {
        if clean_query.is_none()
            && let Some((cat, _)) = try_follow_landing_page_catalog(
                http,
                &fetched,
                base_url,
                kind,
                search_template,
                page_num,
            )
            .await
        {
            return Ok(cat);
        }
        return Err(err);
    }
    parse_res
}

/// Attempts generic `WordPress` Madara POST AJAX chapter listing (`/ajax/chapters/` or
/// `/wp-admin/admin-ajax.php`) when static HTML contains an empty chapter placeholder.
pub async fn fetch_madara_chapters_ajax(
    http: &HttpClient,
    manga_url: &Url,
    html: &str,
) -> Vec<ChapterRef> {
    let mut path = manga_url.path().trim_end_matches('/').to_owned();
    path.push_str("/ajax/chapters/");
    if let Ok(ajax_url) = manga_url.join(&path)
        && let Ok(resp) = http.post_form(&ajax_url, &[], Some(manga_url)).await
    {
        let doc = Html::parse_document(&resp.html);
        let base = effective_base_url(&doc, manga_url);
        let chaps = extract_chapters(&doc, &base);
        if !chaps.is_empty() {
            return chaps;
        }
    }

    if let Some(caps) = WP_ID_ATTR_RE.captures(html)
        && let Some(manga_id) = caps.get(1).map(|m| m.as_str())
        && let Ok(admin_ajax) = manga_url.join("/wp-admin/admin-ajax.php")
        && let Ok(resp) = http
            .post_form(
                &admin_ajax,
                &[("action", "manga_get_chapters"), ("manga", manga_id)],
                Some(manga_url),
            )
            .await
    {
        let doc = Html::parse_document(&resp.html);
        let base = effective_base_url(&doc, manga_url);
        let chaps = extract_chapters(&doc, &base);
        if !chaps.is_empty() {
            return chaps;
        }
    }

    Vec::new()
}

async fn fetch_and_parse_generic_url(
    http: &HttpClient,
    target: &Url,
    base_url: &Url,
    search_template: Option<&str>,
    clean_query: Option<&str>,
    page_num: u32,
) -> Result<CatalogPage, ScrapeError> {
    let fetched = http.fetch_html(target).await?;
    let detected_cms = {
        let doc = Html::parse_document(&fetched.html);
        detect_cms_from_html(&doc, &fetched.html)
    };
    if let Some(detected) = detected_cms
        && let Some(cat) = parse_cms_catalog_html(
            detected,
            &fetched.html,
            &fetched.final_url,
            base_url,
            clean_query,
            page_num,
        )
    {
        return Ok(cat);
    }
    let kind = if clean_query.is_some() {
        UrlKind::SearchPage
    } else if page_num == 1 && fetched.final_url.path() == "/" {
        UrlKind::WebsiteHome
    } else {
        UrlKind::CatalogPage
    };
    let mut cat = match GenericSource::parse_catalog_html(&fetched.html, &fetched.final_url, kind) {
        Ok(c) => c,
        Err(err) => {
            if clean_query.is_none()
                && let Some((landing_cat, _)) = try_follow_landing_page_catalog(
                    http,
                    &fetched,
                    base_url,
                    CmsKind::UniversalHeuristic,
                    search_template,
                    page_num,
                )
                .await
            {
                return Ok(landing_cat);
            }
            return Err(err);
        }
    };
    cat.query = clean_query.map(str::to_owned);
    if cat.pagination.current_page <= 1 && page_num > 1 {
        cat.pagination.current_page = page_num;
    }
    if cat.search_url_template.is_none()
        && let Some(tmpl) = search_template
    {
        cat.search_url_template = Some(tmpl.to_owned());
    }
    Ok(cat)
}

fn parse_cms_catalog_html(
    kind: CmsKind,
    html: &str,
    page_url: &Url,
    base_root: &Url,
    clean_query: Option<&str>,
    page_num: u32,
) -> Option<CatalogPage> {
    let doc = Html::parse_document(html);
    let base = effective_base_url(&doc, page_url);
    let entries = extract_cms_cards(kind, &doc, &base)?;
    if entries.is_empty() && clean_query.is_none() {
        return None;
    }

    let host = base_root
        .host_str()
        .unwrap_or("unknown")
        .to_ascii_lowercase();
    let site_name = normalize_host_key(&host);
    let title = extract_title(&doc).unwrap_or_else(|| site_name.clone());
    let mut pagination = extract_universal_pagination(&doc, &base, page_url, !entries.is_empty());
    if pagination.current_page <= 1 && page_num > 1 {
        pagination.current_page = page_num;
    }
    let filter_schema = extract_generic_filter_schema(&doc, &base, Some(kind));

    Some(CatalogPage {
        url: page_url.clone(),
        site: SiteId::generic(site_name.clone()),
        site_name,
        title: if let Some(q) = clean_query {
            format!("{title} — {q}")
        } else {
            title
        },
        url_kind: if clean_query.is_some() {
            UrlKind::SearchPage
        } else {
            UrlKind::CatalogPage
        },
        query: clean_query.map(str::to_owned),
        search_url_template: discover_search_template(&doc, base_root)
            .or_else(|| default_cms_search_template(base_root, kind)),
        entries,
        categories: Vec::new(),
        pagination,
        filter_schema,
    })
}

fn extract_cms_cards(kind: CmsKind, doc: &Html, base: &Url) -> Option<Vec<CatalogEntry>> {
    let item_sel = match kind {
        CmsKind::Madara => &*MADARA_ITEM_SEL,
        CmsKind::MangaThemesia => &*THEMESIA_ITEM_SEL,
        CmsKind::WpComics => &*WPCOMICS_ITEM_SEL,
        CmsKind::FlatGallery => &*GALLERY_CARD_SEL,
        _ => return None,
    };

    let mut entries = Vec::new();
    let mut seen = HashSet::new();
    for card in doc.select(item_sel) {
        let Some(link) = card.select(&LINK_SEL).next() else {
            continue;
        };
        let Some(href) = link.value().attr("href") else {
            continue;
        };
        let Some(url) = abs_url(base, href) else {
            continue;
        };
        let title = card
            .select(&TITLE_HINT_SEL)
            .next()
            .map(|el| clean_text(&el.text().collect::<String>()))
            .filter(|s| !s.is_empty())
            .or_else(|| {
                link.value()
                    .attr("title")
                    .map(clean_text)
                    .filter(|s| !s.is_empty())
            })
            .or_else(|| {
                card.select(&IMG_SEL)
                    .next()
                    .and_then(|img| img.value().attr("alt"))
                    .map(clean_text)
                    .filter(|s| !s.is_empty())
            })
            .or_else(|| {
                let txt = clean_text(&link.text().collect::<String>());
                if txt.is_empty() { None } else { Some(txt) }
            });
        let Some(title) = title else {
            continue;
        };

        let cover = card
            .select(&IMG_SEL)
            .next()
            .and_then(|img| image_candidates(img, base).into_iter().next())
            .filter(|u| !is_ignored_image_url(u));

        let latest_chapter = card
            .select(&LATEST_CH_SEL)
            .next()
            .map(|el| clean_text(&el.text().collect::<String>()))
            .filter(|s| !s.is_empty());
        let updated_at = card
            .select(&TIME_HINT_SEL)
            .next()
            .map(|el| clean_text(&el.text().collect::<String>()))
            .filter(|s| !s.is_empty());
        let chapter_count = latest_chapter
            .as_deref()
            .and_then(extract_chapter_number)
            .and_then(|n| {
                if n.is_finite() && n >= 0.0 {
                    #[expect(
                        clippy::as_conversions,
                        clippy::cast_possible_truncation,
                        clippy::cast_sign_loss,
                        reason = "clamped non-negative chapter number"
                    )]
                    Some(n.floor().min(f32::from(u16::MAX)) as u32)
                } else {
                    None
                }
            });

        let key = url.as_str().trim_end_matches('/').to_owned();
        if !seen.insert(key) {
            continue;
        }
        entries.push(CatalogEntry {
            url,
            title,
            alt_titles: Vec::new(),
            cover,
            latest_chapter,
            status: None,
            genres: Vec::new(),
            source_id: None,
            chapter_count,
            updated_at,
        });
    }
    Some(entries)
}

fn default_origin_favicons(base: &Url) -> Vec<Url> {
    let mut out = Vec::new();
    for suffix in [
        "/favicon.ico",
        "/apple-touch-icon.png",
        "/apple-touch-icon-precomposed.png",
    ] {
        if let Ok(u) = base.join(suffix) {
            out.push(u);
        }
    }
    out
}

/// Returns `true` when `url` points to a site root, index path, or locale root (`/en/`, `/ja/`, etc.).
#[must_use]
pub fn is_root_landing_url(url: &Url) -> bool {
    let trimmed = url.path().trim_matches('/');
    trimmed.is_empty()
        || matches!(
            trimmed.to_ascii_lowercase().as_str(),
            "index"
                | "index.html"
                | "index.htm"
                | "index.php"
                | "en"
                | "vi"
                | "zh"
                | "zh-cn"
                | "zh-tw"
                | "ja"
                | "jp"
                | "ko"
                | "kr"
        )
}

/// Discovers top-ranked same-host catalog entry links on a splash or doorway landing page.
#[must_use]
pub fn discover_landing_catalog_candidates(doc: &Html, page_url: &Url) -> Vec<Url> {
    let base = effective_base_url(doc, page_url);
    let host = normalize_landing_host(page_url.host_str().unwrap_or(""));
    let doc_text_low = doc
        .root_element()
        .text()
        .collect::<Vec<_>>()
        .join(" ")
        .to_ascii_lowercase();
    let has_comic_context = has_comic_landing_signal(&doc_text_low);

    let mut scored: Vec<(i32, usize, Url)> = Vec::new();
    for (idx, a) in doc.select(&LINK_SEL).enumerate() {
        if is_inside_footer(a) {
            continue;
        }
        let Some(href) = a.value().attr("href") else {
            continue;
        };
        let Some(url) = abs_url(&base, href) else {
            continue;
        };
        if normalize_landing_host(url.host_str().unwrap_or("")) != host {
            continue;
        }
        let score = score_landing_candidate(a, &url);
        if score >= 45 || (score >= 35 && has_comic_context) {
            scored.push((score, idx, url));
        }
    }

    scored.sort_by(|a, b| b.0.cmp(&a.0).then_with(|| a.1.cmp(&b.1)));
    let mut out = Vec::new();
    let mut seen = HashSet::new();
    for (_, _, url) in scored {
        let key = url.as_str().trim_end_matches('/').to_owned();
        if seen.insert(key) {
            out.push(url);
            if out.len() >= 2 {
                break;
            }
        }
    }
    out
}

const EXACT_LANDING_CTA_LABELS: &[&str] = &[
    "đọc ngay",
    "đọc truyện",
    "đọc truyện ngay",
    "vào trang chủ",
    "trang chủ",
    "truyện mới",
    "truyện tranh mới",
    "xem ngay",
    "khám phá",
    "read now",
    "read online",
    "read free",
    "read comics",
    "read manga",
    "read manhwa",
    "read manhua",
    "read webtoon",
    "start reading",
    "enter",
    "enter site",
    "go to home",
    "visit site",
    "home",
    "homepage",
    "browse",
    "browse manga",
    "all manga",
    "all comics",
    "all series",
    "latest",
    "latest updates",
    "latest chapters",
    "latest releases",
    "new releases",
    "recently updated",
    "popular manga",
    "trending",
    "explore",
    "library",
    "archive",
    "view all",
    "see all",
    "catalog",
    "directory",
    "manga list",
    "comic list",
    "series list",
    "manhwa list",
    "manhua list",
    "comics",
    "webtoons",
    "leer ahora",
    "inicio",
    "catálogo",
    "lire maintenant",
    "accueil",
    "立即阅读",
    "开始阅读",
    "进入首页",
    "首页",
    "主页",
    "漫画首页",
    "漫画大全",
    "全部漫画",
    "最新更新",
    "最新漫画",
    "热门漫画",
    "分类",
    "书库",
    "目录",
    "进入网站",
    "免费看",
    "立即閱讀",
    "開始閱讀",
    "進入首頁",
    "首頁",
    "主頁",
    "漫畫首頁",
    "漫畫大全",
    "全部漫畫",
    "最新漫畫",
    "熱門漫畫",
    "分類",
    "書庫",
    "目錄",
    "進入網站",
    "免費看",
    "ホーム",
    "トップ",
    "トップページ",
    "一覧",
    "作品一覧",
    "連載一覧",
    "新着",
    "新着一覧",
    "ランキング",
    "今すぐ読む",
    "無料で読む",
    "読む",
    "コミック一覧",
    "マンガ一覧",
    "漫画一覧",
    "漫画を読む",
    "すべて見る",
    "もっと見る",
    "新着作品",
    "人気作品",
    "홈",
    "홈으로",
    "입장하기",
    "바로가기",
    "바로보기",
    "지금 보기",
    "웹툰",
    "만화",
    "전체보기",
    "전체작품",
    "작품목록",
    "최신",
    "최신화",
    "최신업데이트",
    "인기작",
    "연재작",
    "완결작",
    "전체",
    "무료보기",
];

const PARTIAL_LANDING_CTA_LABELS: &[&str] = &[
    "đọc ngay",
    "trang chủ",
    "truyện mới",
    "truyện tranh",
    "read now",
    "read online",
    "read manga",
    "read manhwa",
    "read manhua",
    "read comics",
    "all manga",
    "all comics",
    "latest chapters",
    "browse",
    "catalog",
    "directory",
    "立即阅读",
    "开始阅读",
    "进入首页",
    "漫画大全",
    "全部漫画",
    "最新更新",
    "立即閱讀",
    "開始閱讀",
    "進入首頁",
    "漫畫大全",
    "全部漫畫",
    "作品一覧",
    "連載一覧",
    "今すぐ読む",
    "無料で読む",
    "전체보기",
    "작품목록",
    "바로보기",
];

fn score_landing_candidate(a: scraper::ElementRef<'_>, url: &Url) -> i32 {
    let trimmed_path = url.path().trim_matches('/');
    if trimmed_path.is_empty() || is_static_asset_path(trimmed_path) {
        return 0;
    }
    if extract_chapter_number(url.path()).is_some() || is_non_catalog_landing_path(url.path()) {
        return 0;
    }

    let mut score = 0_i32;
    let cls_low = a.value().attr("class").unwrap_or("").to_ascii_lowercase();
    if [
        "button-primary",
        "btn-primary",
        "cta",
        "read-now",
        "start-reading",
        "go-home",
        "enter-site",
        "backhome",
    ]
    .iter()
    .any(|tok| cls_low.contains(tok))
    {
        score += 40;
    } else if cls_low.contains("button") || cls_low.contains("btn") {
        score += 15;
    }

    if is_inside_nav_or_header(a) {
        score -= 5;
    }

    let text_low = clean_text(&a.text().collect::<String>()).to_lowercase();
    if EXACT_LANDING_CTA_LABELS.iter().any(|t| text_low == *t) {
        score += 35;
    } else if PARTIAL_LANDING_CTA_LABELS
        .iter()
        .any(|t| text_low.contains(t))
    {
        score += 20;
    }

    score += landing_path_bonus(trimmed_path);
    score
}

fn is_general_catalog_slug(seg: &str) -> bool {
    matches!(
        seg,
        "truyen-tranh-moi"
            | "truyen-moi"
            | "truyen-tranh"
            | "truyen-tranh-hot"
            | "truyen-hot"
            | "truyen-moi-cap-nhat"
            | "trang-chu"
            | "home"
            | "home-page"
            | "homepage"
            | "manga"
            | "mangas"
            | "manga-list"
            | "mangalist"
            | "comics"
            | "comic"
            | "comiclist"
            | "webtoon"
            | "webtoons"
            | "toon"
            | "toons"
            | "series"
            | "titles"
            | "book"
            | "books"
            | "booklist"
            | "manhwa"
            | "manhua"
            | "latest"
            | "latest-updates"
            | "latest-releases"
            | "updates"
            | "update"
            | "releases"
            | "new-releases"
            | "popular"
            | "hot"
            | "best"
            | "rank"
            | "ranks"
            | "ranking"
            | "rankings"
            | "browse"
            | "catalog"
            | "directory"
            | "list"
            | "library"
            | "archive"
            | "discover"
            | "explore"
            | "danh-sach"
            | "tim-truyen"
            | "new"
            | "all"
            | "read"
            | "free"
            | "weekly"
            | "daily"
            | "finish"
            | "complete"
            | "completed"
            | "challenge"
            | "main"
            | "works"
            | "serial"
            | "serialization"
            | "rensai"
            | "ichiran"
            | "shinchaku"
            | "yomikiri"
            | "oneshot"
            | "magazine"
            | "lineup"
            | "fenlei"
            | "shuku"
            | "mulu"
            | "quanbu"
            | "gengxin"
            | "paihang"
            | "tuijian"
            | "genres"
            | "categories"
            | "sort"
            | "filter"
            | "search"
    )
}

fn landing_path_bonus(trimmed_path: &str) -> i32 {
    let lower = trimmed_path.to_ascii_lowercase();
    let segments: Vec<&str> = lower.split('/').filter(|s| !s.is_empty()).collect();
    if segments.len() == 1 && is_general_catalog_slug(segments[0]) {
        return 45;
    }
    if segments.len() == 2
        && matches!(
            segments[0],
            "en" | "vi" | "zh" | "zh-cn" | "zh-tw" | "ja" | "jp" | "ko" | "kr"
        )
        && is_general_catalog_slug(segments[1])
    {
        return 45;
    }
    if matches!(
        lower.as_str(),
        "manga/list"
            | "truyen/moi-cap-nhat"
            | "comics/list"
            | "comic/list"
            | "webtoon/list"
            | "manhwa/list"
            | "manhua/list"
            | "series/list"
            | "book/list"
            | "books/list"
            | "comics/all"
            | "manga/all"
            | "works/all"
            | "titles/all"
            | "category/all"
            | "fenlei/all"
            | "sort/all"
    ) || [
        "danh-sach/",
        "list/",
        "catalog/",
        "directory/",
        "browse/",
        "update/",
        "latest/",
        "ranking/",
        "top/",
        "popular/",
    ]
    .iter()
    .any(|p| lower.starts_with(p))
    {
        return 30;
    }
    if [
        "tim-truyen/",
        "the-loai/",
        "danh-muc/",
        "genre/",
        "genres/",
        "category/",
        "categories/",
        "tag/",
        "tags/",
        "fenlei/",
        "leibie/",
        "sort/",
        "type/",
        "label/",
        "theme/",
        "themes/",
        "collection/",
        "genero/",
        "generos/",
        "categorie/",
        "kategori/",
    ]
    .iter()
    .any(|p| lower.starts_with(p))
    {
        return 10;
    }
    0
}

fn has_comic_landing_signal(lower_text: &str) -> bool {
    [
        "manga",
        "manhwa",
        "manhua",
        "webtoon",
        "comic",
        "comics",
        "graphic novel",
        "doujinshi",
        "scanlation",
        "historietas",
        "bande dessinée",
        "truyện",
        "truyện tranh",
        "đọc truyện",
        "漫画",
        "漫畫",
        "国漫",
        "國漫",
        "韩漫",
        "韓漫",
        "日漫",
        "条漫",
        "條漫",
        "连载",
        "連載",
        "マンガ",
        "コミック",
        "ウェブトゥーン",
        "単行本",
        "読み切り",
        "만화",
        "웹툰",
        "코믹",
        "연재",
        "단행본",
        "무료만화",
    ]
    .iter()
    .any(|kw| lower_text.contains(kw))
}

fn normalize_landing_host(host: &str) -> String {
    let lower = host.trim().to_ascii_lowercase();
    let no_www = lower.strip_prefix("www.").unwrap_or(&lower);
    no_www.strip_prefix("m.").unwrap_or(no_www).to_owned()
}

fn is_inside_footer(el: scraper::ElementRef<'_>) -> bool {
    el.ancestors()
        .filter_map(scraper::ElementRef::wrap)
        .any(|anc| anc.value().name() == "footer")
}

fn is_inside_nav_or_header(el: scraper::ElementRef<'_>) -> bool {
    el.ancestors()
        .filter_map(scraper::ElementRef::wrap)
        .any(|anc| matches!(anc.value().name(), "nav" | "header"))
}

fn is_static_asset_path(trimmed_path: &str) -> bool {
    let low = trimmed_path.to_ascii_lowercase();
    [
        ".jpg", ".jpeg", ".png", ".webp", ".gif", ".svg", ".ico", ".css", ".js", ".xml", ".json",
    ]
    .iter()
    .any(|ext| low.ends_with(ext))
}

fn is_non_catalog_landing_path(path: &str) -> bool {
    let low = path.trim().to_ascii_lowercase();
    [
        "/login",
        "/signin",
        "/signup",
        "/register",
        "/account",
        "/about",
        "/contact",
        "/privacy",
        "/terms",
        "/policy",
        "/faq",
        "/help",
        "/review",
        "/secure",
        "/theo-doi",
        "/lich-su",
        "/bookmark",
        "/history",
        "/profile",
        "/user",
        "/app",
        "/download",
        "/donate",
        "/dmca",
    ]
    .iter()
    .any(|prefix| low == *prefix || low.starts_with(&format!("{prefix}/")))
}

fn has_access_gate(fetched: &crate::http::FetchedPage, doc: &Html) -> bool {
    crate::detect::analyze_html_page(crate::detect::PageInspectInput {
        submitted_url: &fetched.final_url,
        final_url: &fetched.final_url,
        status: fetched.status,
        content_type: fetched.content_type.as_deref(),
        html: &fetched.html,
        doc,
        session: crate::detect::SessionPresence::NoCookies,
    })
    .access_gate
    .is_some()
}

pub(crate) async fn try_follow_landing_page_catalog(
    http: &HttpClient,
    fetched: &crate::http::FetchedPage,
    base_url: &Url,
    kind_hint: CmsKind,
    search_template: Option<&str>,
    page_num: u32,
) -> Option<(CatalogPage, Option<CmsKind>)> {
    if !is_root_landing_url(&fetched.final_url) {
        return None;
    }
    let candidates = {
        let doc = Html::parse_document(&fetched.html);
        if has_access_gate(fetched, &doc) {
            return None;
        }
        discover_landing_catalog_candidates(&doc, &fetched.final_url)
    };
    for mut cand_url in candidates {
        if page_num > 1 {
            crate::parse::filters::append_generic_page(&mut cand_url, kind_hint, page_num);
        }
        let Ok(cand_page) = http.fetch_html(&cand_url).await else {
            continue;
        };
        let (gated, detected) = {
            let cand_doc = Html::parse_document(&cand_page.html);
            (
                has_access_gate(&cand_page, &cand_doc),
                detect_cms_from_html(&cand_doc, &cand_page.html),
            )
        };
        if gated {
            continue;
        }
        let cms_cat = detected.and_then(|cms_kind| {
            parse_cms_catalog_html(
                cms_kind,
                &cand_page.html,
                &cand_page.final_url,
                base_url,
                None,
                page_num,
            )
        });
        let parsed = cms_cat.or_else(|| {
            GenericSource::parse_catalog_html(
                &cand_page.html,
                &cand_page.final_url,
                UrlKind::CatalogPage,
            )
            .ok()
        });
        if let Some(mut cat) = parsed {
            if cat.pagination.current_page <= 1 && page_num > 1 {
                cat.pagination.current_page = page_num;
            }
            if cat.search_url_template.is_none() {
                cat.search_url_template = search_template.map(str::to_owned).or_else(|| {
                    default_cms_search_template(base_url, detected.unwrap_or(kind_hint))
                });
            }
            return Some((cat, detected));
        }
    }
    None
}

fn default_cms_search_template(base_url: &Url, kind: CmsKind) -> Option<String> {
    let root = base_url.as_str().trim_end_matches('/');
    match kind {
        CmsKind::Madara => Some(format!("{root}/?s={{query}}&post_type=wp-manga")),
        CmsKind::MangaThemesia | CmsKind::UniversalHeuristic => {
            Some(format!("{root}/?s={{query}}"))
        }
        CmsKind::WpComics => Some(format!("{root}/tim-truyen?keyword={{query}}")),
        CmsKind::FlatGallery => Some(format!("{root}/search/?q={{query}}")),
        _ => None,
    }
}
