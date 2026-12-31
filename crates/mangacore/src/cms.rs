use std::collections::{BTreeMap, HashSet};
use std::fmt;
use std::sync::LazyLock;

use regex::Regex;
use scraper::{Html, Selector};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use url::Url;

use crate::catalog::parser::{
    discover_search_template, extract_chapter_number, looks_like_gallery_page, parse_catalog_html,
};
use crate::error::ScrapeError;
use crate::http::HttpClient;
use crate::model::{CatalogEntry, CatalogPage, ChapterRef, PaginationInfo, SiteId};
use crate::parse::dom::{
    abs_url, clean_text, effective_base_url, image_candidates, is_ignored_image_url,
};
use crate::parse::filters::{
    CatalogFilterQuery, SiteFilterSchema, UnhandledFilterMask, build_filtered_catalog_url,
    extract_generic_filter_schema, filter_entries_client_side, merge_filter_schemas,
};
use crate::parse::meta::{
    detect_adult_signals_doc, extract_favicon_candidates, extract_tags_and_genres, extract_title,
};
use crate::parse::pagination::extract_universal_pagination;
use crate::profile::{CatalogApiTemplate, SiteProfile, normalize_host_key};
use crate::recognize::UrlKind;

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
static MADARA_HINT_RE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?i)wp-content/themes/madara|wp-manga").expect("static regex is valid")
});
static TAB_SUMMARY_RE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(?i)tab-summary").expect("static regex is valid"));
static WP_CONTENT_RE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(?i)wp-content").expect("static regex is valid"));
static THEMESIA_HINT_RE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?i)wp-content/themes/mangastream|wp-content/themes/mangareader|ts_reader\.run")
        .expect("static regex is valid")
});
static WPCOMICS_HINT_RE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(?i)ctl00_divcenter").expect("static regex is valid"));
static VM_DIR_HINT_RE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?i)vm\.directory =|vm\.chapters =").expect("static regex is valid")
});

pub(crate) fn warmup_cms_statics() {
    let _ = (
        &*LINK_SEL,
        &*IMG_SEL,
        &*TITLE_HINT_SEL,
        &*LATEST_CH_SEL,
        &*TIME_HINT_SEL,
        &*WP_ID_ATTR_RE,
        &*MADARA_HINT_RE,
        &*TAB_SUMMARY_RE,
        &*WP_CONTENT_RE,
        &*THEMESIA_HINT_RE,
        &*WPCOMICS_HINT_RE,
        &*VM_DIR_HINT_RE,
    );
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
#[non_exhaustive]
pub enum CmsKind {
    Madara,
    MangaThemesia,
    WpComics,
    FlatGallery,
    FoolSlide,
    #[default]
    UniversalHeuristic,
    BrowserOnly,
    #[serde(other)]
    Unknown,
}

impl CmsKind {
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
            Self::Unknown => "unknown",
        }
    }

    #[must_use]
    pub const fn mechanism_id(self) -> Option<&'static str> {
        match self {
            Self::Madara => Some("layout.card_grid.a"),
            Self::MangaThemesia => Some("layout.card_grid.b"),
            Self::WpComics => Some("layout.card_grid.c"),
            Self::FlatGallery => Some("layout.card_grid.d"),
            Self::FoolSlide | Self::UniversalHeuristic | Self::BrowserOnly | Self::Unknown => None,
        }
    }

    #[must_use]
    pub fn from_storage_str(raw: &str) -> Self {
        match raw.trim().to_ascii_lowercase().as_str() {
            "madara" | "layout.card_grid.a" => Self::Madara,
            "manga_themesia" | "layout.card_grid.b" => Self::MangaThemesia,
            "wp_comics" | "layout.card_grid.c" => Self::WpComics,
            "flat_gallery" | "layout.card_grid.d" => Self::FlatGallery,
            "fool_slide" => Self::FoolSlide,
            "universal_heuristic" => Self::UniversalHeuristic,
            "browser_only" => Self::BrowserOnly,
            _ => Self::Unknown,
        }
    }
}

impl fmt::Display for CmsKind {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_storage_str())
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
#[non_exhaustive]
pub enum SiteReachability {
    Reachable,
    ChallengeProtected,
    Unreachable,
}

#[derive(Debug, Clone)]
pub struct SiteDetectionOutcome {
    pub base_url: Url,
    pub display_name: String,
    pub kind: CmsKind,
    pub parser_ref: Option<String>,
    pub search_template: Option<String>,
    pub icon_candidates: Vec<Url>,
    pub adult_detected: bool,
    pub reachability: SiteReachability,
    pub filter_schema: SiteFilterSchema,
    pub initial_catalog: Option<CatalogPage>,
}

pub fn normalize_source_root(raw: &str) -> Result<Url, ScrapeError> {
    let parsed = crate::http::normalize_url(raw)?;
    let host = parsed
        .host_str()
        .ok_or_else(|| ScrapeError::InvalidUrl("missing host".to_owned()))?;
    let port_part = parsed.port().map_or_else(String::new, |p| format!(":{p}"));
    let root_str = format!("{}://{host}{port_part}", parsed.scheme());
    Url::parse(&root_str).map_err(|e| ScrapeError::InvalidUrl(e.to_string()))
}

fn log_browse_timing(
    stage: &'static str,
    url: &Url,
    http_ms: u128,
    parse_ms: u128,
    html_bytes: usize,
    entries: usize,
) {
    tracing::info!(
        domain = %crate::diagnostics::log_domain(url),
        http_ms,
        parse_ms,
        html_bytes,
        entries,
        stage,
        "browse timing"
    );
}

#[expect(
    clippy::too_many_lines,
    reason = "handles root fetch, landing-page fallback, access-gate classification, and stage timing"
)]
pub async fn detect_site_structure(
    http: &HttpClient,
    raw_url: &str,
) -> Result<SiteDetectionOutcome, ScrapeError> {
    if crate::url_gate_source::gate(raw_url) == 0 {
        return Err(ScrapeError::InvalidUrl(
            crate::url_gate_source::BLOCKED_MESSAGE.to_owned(),
        ));
    }
    let base_url = normalize_source_root(raw_url)?;
    let host_lower = base_url
        .host_str()
        .unwrap_or("unknown")
        .to_ascii_lowercase();
    let bare_host = normalize_host_key(&host_lower);
    let default_icons = default_origin_favicons(&base_url);

    let http_started = std::time::Instant::now();
    match http.fetch_html(&base_url).await {
        Ok(page) => {
            let http_ms = http_started.elapsed().as_millis();
            let parse_started = std::time::Instant::now();
            let mut outcome = classify_fetched_site_html(&base_url, &bare_host, &page);
            let parse_ms = parse_started.elapsed().as_millis();
            tracing::info!(
                domain = %crate::diagnostics::log_domain(&base_url),
                http_ms,
                parse_ms,
                html_bytes = page.html.len(),
                kind = %outcome.kind,
                "detect_site_structure timing"
            );
            if outcome.kind == CmsKind::BrowserOnly
                && let Some(gate_err) = classify_catalog_access_gate(http, &base_url, &page)
                && is_login_or_paywall_scrape_error(&gate_err)
            {
                return Err(gate_err);
            }
            if outcome.kind == CmsKind::BrowserOnly && is_root_landing_url(&page.final_url) {
                let candidates = {
                    let doc = Html::parse_document(&page.html);
                    if has_access_gate(&page, &doc) {
                        Vec::new()
                    } else {
                        discover_landing_catalog_candidates(&doc, &page.final_url)
                    }
                };
                let probed_pages = fetch_landing_candidates_concurrently(http, candidates).await;
                for cand_page in probed_pages {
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
                        outcome.initial_catalog = cand_outcome.initial_catalog;
                        break;
                    }
                }
            }
            Ok(outcome)
        }
        Err(err) if is_login_or_paywall_scrape_error(&err) => Err(err),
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
            initial_catalog: None,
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
            initial_catalog: None,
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
    let adult_detected =
        detect_adult_signals_doc(&fetched.final_url, &doc, &fetched.html, &genres, &tags);
    let display_name = extract_title(&doc)
        .filter(|s| !s.is_empty() && s.chars().count() <= 48)
        .unwrap_or_else(|| {
            root_final
                .host_str()
                .map_or_else(|| bare_host.to_owned(), normalize_host_key)
        });
    let detected_cms = detect_cms_from_html(&doc, &fetched.html);

    let (kind, initial_catalog, used_cms_parser) = if let Some(cms_kind) = detected_cms {
        if let Some(cat) =
            parse_cms_catalog_doc(cms_kind, &doc, &fetched.final_url, &root_final, None, 1)
        {
            (cms_kind, Some(cat), true)
        } else {
            let fallback = crate::catalog::parser::parse_catalog_doc(
                &doc,
                &fetched.html,
                &fetched.final_url,
                UrlKind::WebsiteHome,
            )
            .ok();
            (cms_kind, fallback, false)
        }
    } else if let Ok(cat) = crate::catalog::parser::parse_catalog_doc(
        &doc,
        &fetched.html,
        &fetched.final_url,
        UrlKind::WebsiteHome,
    ) {
        (CmsKind::UniversalHeuristic, Some(cat), false)
    } else {
        (CmsKind::BrowserOnly, None, false)
    };

    let filter_schema = if let Some(ref cat) = initial_catalog {
        if detected_cms.is_some() && !used_cms_parser {
            merge_filter_schemas(
                Some(&cat.filter_schema),
                extract_generic_filter_schema(&doc, &base, detected_cms),
            )
        } else {
            cat.filter_schema.clone()
        }
    } else {
        extract_generic_filter_schema(&doc, &base, detected_cms)
    };

    let discovered_search = initial_catalog
        .as_ref()
        .and_then(|c| c.search_url_template.clone())
        .or_else(|| discover_search_template(&doc, &root_final));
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
        initial_catalog,
    }
}

#[must_use]
pub fn detect_cms_from_html(doc: &Html, html: &str) -> Option<CmsKind> {
    let sigs = crate::signatures::embedded_signatures();
    if looks_like_gallery_page(doc, html)
        || sigs
            .card_selector_for_cms(CmsKind::FlatGallery)
            .is_some_and(|sel| doc.select(sel).nth(3).is_some())
    {
        return Some(CmsKind::FlatGallery);
    }

    if MADARA_HINT_RE.is_match(html)
        || (TAB_SUMMARY_RE.is_match(html) && WP_CONTENT_RE.is_match(html))
        || sigs
            .card_selector_for_cms(CmsKind::Madara)
            .is_some_and(|sel| doc.select(sel).nth(1).is_some())
    {
        return Some(CmsKind::Madara);
    }

    if THEMESIA_HINT_RE.is_match(html)
        || sigs
            .card_selector_for_cms(CmsKind::MangaThemesia)
            .is_some_and(|sel| doc.select(sel).nth(1).is_some())
    {
        return Some(CmsKind::MangaThemesia);
    }

    if WPCOMICS_HINT_RE.is_match(html)
        || sigs
            .card_selector_for_cms(CmsKind::WpComics)
            .is_some_and(|sel| doc.select(sel).nth(2).is_some())
    {
        return Some(CmsKind::WpComics);
    }

    if VM_DIR_HINT_RE.is_match(html) {
        return Some(CmsKind::UniversalHeuristic);
    }

    None
}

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
                filters,
                page_num,
            )
            .await?
        }
        CmsKind::UniversalHeuristic | CmsKind::BrowserOnly | CmsKind::Unknown => {
            fetch_and_parse_generic_url(
                http,
                &target_url,
                base_url,
                search_template,
                filters,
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
        let Ok(Ok(fetched)) = tokio::time::timeout(
            std::time::Duration::from_secs(4),
            http.fetch_html(&next_url),
        )
        .await
        else {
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
            parse_catalog_html(&fetched.html, &fetched.final_url, UrlKind::CatalogPage).ok()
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

#[expect(
    clippy::too_many_lines,
    reason = "orchestrates single-parse CMS/generic catalog extraction with landing-page and REST fallbacks"
)]
async fn fetch_and_parse_cms_url(
    http: &HttpClient,
    kind: CmsKind,
    target_url: &Url,
    base_url: &Url,
    search_template: Option<&str>,
    filters: &CatalogFilterQuery,
    page_num: u32,
) -> Result<CatalogPage, ScrapeError> {
    let clean_query = filters
        .query
        .as_deref()
        .map(str::trim)
        .filter(|q| !q.is_empty());
    let http_started = std::time::Instant::now();
    let fetched = http.fetch_html(target_url).await?;
    let http_ms = http_started.elapsed().as_millis();
    let parse_started = std::time::Instant::now();
    let parse_res = {
        let doc = Html::parse_document(&fetched.html);
        let cms_hit = parse_cms_catalog_doc(
            kind,
            &doc,
            &fetched.final_url,
            base_url,
            clean_query,
            page_num,
        )
        .or_else(|| {
            detect_cms_from_html(&doc, &fetched.html)
                .filter(|&detected| detected != kind)
                .and_then(|detected| {
                    parse_cms_catalog_doc(
                        detected,
                        &doc,
                        &fetched.final_url,
                        base_url,
                        clean_query,
                        page_num,
                    )
                })
        });
        if let Some(cat) = cms_hit {
            log_browse_timing(
                "browse_cms",
                &fetched.final_url,
                http_ms,
                parse_started.elapsed().as_millis(),
                fetched.html.len(),
                cat.entries.len(),
            );
            return Ok(cat);
        }
        crate::catalog::parser::parse_catalog_doc(
            &doc,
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
        })
    };
    if let Ok(ref cat) = parse_res {
        log_browse_timing(
            "browse_cms",
            &fetched.final_url,
            http_ms,
            parse_started.elapsed().as_millis(),
            fetched.html.len(),
            cat.entries.len(),
        );
    }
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
        if let Some(gate_err) = classify_catalog_access_gate(http, target_url, &fetched) {
            return Err(gate_err);
        }
        if let Some(api_cat) = crate::catalog::parser::try_rest_manga_v5_catalog_fallback(
            http,
            base_url,
            clean_query,
            (!filters.is_empty()).then_some(filters),
            page_num,
        )
        .await
        {
            return Ok(api_cat);
        }
        return Err(err);
    }
    parse_res
}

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
        let _ = (&doc, &base);
        let chaps: Vec<crate::model::ChapterRef> = Vec::new();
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
        let _ = (&doc, &base);
        let chaps: Vec<crate::model::ChapterRef> = Vec::new();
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
    filters: &CatalogFilterQuery,
    page_num: u32,
) -> Result<CatalogPage, ScrapeError> {
    let clean_query = filters
        .query
        .as_deref()
        .map(str::trim)
        .filter(|q| !q.is_empty());
    let http_started = std::time::Instant::now();
    let fetched = http.fetch_html(target).await?;
    let http_ms = http_started.elapsed().as_millis();
    let parse_started = std::time::Instant::now();
    let kind = if clean_query.is_some() {
        UrlKind::SearchPage
    } else if page_num == 1 && fetched.final_url.path() == "/" {
        UrlKind::WebsiteHome
    } else {
        UrlKind::CatalogPage
    };
    let parsed_doc_result = {
        let doc = Html::parse_document(&fetched.html);
        let detected_cms = detect_cms_from_html(&doc, &fetched.html);
        if let Some(detected) = detected_cms
            && let Some(cat) = parse_cms_catalog_doc(
                detected,
                &doc,
                &fetched.final_url,
                base_url,
                clean_query,
                page_num,
            )
        {
            log_browse_timing(
                "browse_generic",
                &fetched.final_url,
                http_ms,
                parse_started.elapsed().as_millis(),
                fetched.html.len(),
                cat.entries.len(),
            );
            return Ok(cat);
        }
        crate::catalog::parser::parse_catalog_doc(&doc, &fetched.html, &fetched.final_url, kind)
    };
    if let Ok(ref cat) = parsed_doc_result {
        log_browse_timing(
            "browse_generic",
            &fetched.final_url,
            http_ms,
            parse_started.elapsed().as_millis(),
            fetched.html.len(),
            cat.entries.len(),
        );
    }
    let mut cat = match parsed_doc_result {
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
            if let Some(gate_err) = classify_catalog_access_gate(http, target, &fetched) {
                return Err(gate_err);
            }
            if let Some(api_cat) = crate::catalog::parser::try_rest_manga_v5_catalog_fallback(
                http,
                base_url,
                clean_query,
                (!filters.is_empty()).then_some(filters),
                page_num,
            )
            .await
            {
                return Ok(api_cat);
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
    parse_cms_catalog_doc(kind, &doc, page_url, base_root, clean_query, page_num)
}

pub(crate) fn parse_cms_catalog_doc(
    kind: CmsKind,
    doc: &Html,
    page_url: &Url,
    base_root: &Url,
    clean_query: Option<&str>,
    page_num: u32,
) -> Option<CatalogPage> {
    let base = effective_base_url(doc, page_url);
    let entries = extract_cms_cards(kind, doc, &base)?;
    if entries.is_empty() && clean_query.is_none() {
        return None;
    }

    let host = base_root
        .host_str()
        .unwrap_or("unknown")
        .to_ascii_lowercase();
    let site_name = normalize_host_key(&host);
    let title = extract_title(doc).unwrap_or_else(|| site_name.clone());
    let mut pagination = extract_universal_pagination(doc, &base, page_url, !entries.is_empty());
    if pagination.current_page <= 1 && page_num > 1 {
        pagination.current_page = page_num;
    }
    let filter_schema = extract_generic_filter_schema(doc, &base, Some(kind));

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
        search_url_template: discover_search_template(doc, base_root)
            .or_else(|| default_cms_search_template(base_root, kind)),
        entries,
        categories: Vec::new(),
        pagination,
        filter_schema,
    })
}

fn extract_cms_cards(kind: CmsKind, doc: &Html, base: &Url) -> Option<Vec<CatalogEntry>> {
    let item_sel = crate::signatures::embedded_signatures().card_selector_for_cms(kind)?;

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

fn is_login_or_paywall_scrape_error(err: &ScrapeError) -> bool {
    matches!(
        err,
        ScrapeError::Classified(detail)
            if matches!(
                detail.code,
                crate::diagnostics::SourceErrorCode::LoginRequired
                    | crate::diagnostics::SourceErrorCode::SessionExpired
                    | crate::diagnostics::SourceErrorCode::PaywallOrSubscriptionRequired
            )
    ) || matches!(
        err,
        ScrapeError::AccessRestricted {
            status: 401 | 402,
            ..
        } | ScrapeError::HttpStatus {
            status: 401 | 402,
            ..
        }
    )
}

fn classify_catalog_access_gate(
    http: &HttpClient,
    initial_url: &Url,
    fetched: &crate::http::FetchedPage,
) -> Option<ScrapeError> {
    let host = fetched.final_url.host_str().unwrap_or("unknown").to_owned();
    match crate::auth_session::detect_login_requirement(
        Some(fetched.status),
        None,
        initial_url,
        &fetched.final_url,
        &fetched.html,
        crate::auth_session::ContentPresence::Missing,
    ) {
        crate::auth_session::LoginDetectionResult::LoginRequired { url, .. } => {
            let code = if http.has_active_login_session_for(&fetched.final_url) {
                crate::diagnostics::SourceErrorCode::SessionExpired
            } else {
                crate::diagnostics::SourceErrorCode::LoginRequired
            };
            Some(ScrapeError::classified(
                crate::error::ClassifiedFailureDetail {
                    code,
                    url,
                    host: Some(host),
                    status: Some(fetched.status),
                    stage: "catalog_access_gate".to_owned(),
                    detail: "login required to access source catalog".to_owned(),
                    evidence: vec!["login_gate_detected".to_owned()],
                },
            ))
        }
        crate::auth_session::LoginDetectionResult::PaidContent { url } => Some(
            ScrapeError::classified(crate::error::ClassifiedFailureDetail {
                code: crate::diagnostics::SourceErrorCode::PaywallOrSubscriptionRequired,
                url,
                host: Some(host),
                status: Some(fetched.status),
                stage: "catalog_access_gate".to_owned(),
                detail: "paid subscription required to access source content".to_owned(),
                evidence: vec!["paywall_detected".to_owned()],
            }),
        ),
        crate::auth_session::LoginDetectionResult::CaptchaChallenge { .. } => {
            Some(ScrapeError::Blocked {
                host,
                url: fetched.final_url.clone(),
            })
        }
        crate::auth_session::LoginDetectionResult::None => None,
    }
}

fn has_access_gate(fetched: &crate::http::FetchedPage, _doc: &Html) -> bool {
    matches!(fetched.status, 401 | 403 | 429 | 451)
        || crate::auth_session::is_login_page_url(&fetched.final_url)
}

async fn fetch_landing_candidates_concurrently(
    http: &HttpClient,
    candidates: Vec<Url>,
) -> Vec<crate::http::FetchedPage> {
    let mut probe_set = tokio::task::JoinSet::new();
    for (idx, cand_url) in candidates.into_iter().enumerate() {
        let http_c = http.clone();
        probe_set.spawn(async move {
            let page_opt = tokio::time::timeout(
                std::time::Duration::from_secs(4),
                http_c.fetch_html(&cand_url),
            )
            .await
            .ok()
            .and_then(Result::ok);
            (idx, page_opt)
        });
    }
    let mut probed_pages: Vec<(usize, crate::http::FetchedPage)> = Vec::new();
    while let Some(joined) = probe_set.join_next().await {
        if let Ok((idx, Some(p))) = joined {
            probed_pages.push((idx, p));
        }
    }
    probed_pages.sort_by_key(|(idx, _)| *idx);
    probed_pages.into_iter().map(|(_, p)| p).collect()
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
    let mut candidates = {
        let doc = Html::parse_document(&fetched.html);
        if has_access_gate(fetched, &doc) {
            return None;
        }
        discover_landing_catalog_candidates(&doc, &fetched.final_url)
    };
    if page_num > 1 {
        for cand_url in &mut candidates {
            crate::parse::filters::append_generic_page(cand_url, kind_hint, page_num);
        }
    }
    for cand_page in fetch_landing_candidates_concurrently(http, candidates).await {
        let parsed_cand = {
            let cand_doc = Html::parse_document(&cand_page.html);
            if has_access_gate(&cand_page, &cand_doc) {
                None
            } else {
                let detected = detect_cms_from_html(&cand_doc, &cand_page.html);
                let cms_cat = detected.and_then(|cms_kind| {
                    parse_cms_catalog_doc(
                        cms_kind,
                        &cand_doc,
                        &cand_page.final_url,
                        base_url,
                        None,
                        page_num,
                    )
                });
                let parsed = cms_cat.or_else(|| {
                    crate::catalog::parser::parse_catalog_doc(
                        &cand_doc,
                        &cand_page.html,
                        &cand_page.final_url,
                        UrlKind::CatalogPage,
                    )
                    .ok()
                });
                parsed.map(|cat| (cat, detected))
            }
        };
        if let Some((mut cat, detected)) = parsed_cand {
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
