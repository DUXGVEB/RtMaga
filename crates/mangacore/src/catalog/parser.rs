use std::collections::{HashMap, HashSet};
use std::sync::LazyLock;

use dashmap::DashSet;
use regex::Regex;
use scraper::{ElementRef, Html, Selector};
use serde_json::Value;
use url::Url;

use crate::error::ScrapeError;
use crate::http::HttpClient;
use crate::model::{CatalogEntry, CatalogPage, NavLink, PaginationInfo, SiteId};
use crate::parse::dom::{
    abs_url, clean_cover_alt_title, clean_text, effective_base_url, extract_card_cover,
    is_inside_chrome, is_placeholder_card_title,
};
use crate::parse::filters::{CatalogFilterQuery, FilterTagOption, SiteFilterSchema};
use crate::parse::meta::extract_title;
use crate::recognize::UrlKind;

static CARD_LINK_SEL: LazyLock<Selector> =
    LazyLock::new(|| Selector::parse("a[href]").expect("valid static selector"));
static IMG_SEL: LazyLock<Selector> =
    LazyLock::new(|| Selector::parse("img").expect("valid static selector"));
static SEARCH_FORM_SEL: LazyLock<Selector> =
    LazyLock::new(|| Selector::parse("form").expect("valid static selector"));
static INPUT_NAME_SEL: LazyLock<Selector> =
    LazyLock::new(|| Selector::parse("input[name]").expect("valid static selector"));
static CARD_TITLE_SEL: LazyLock<Selector> = LazyLock::new(|| {
    Selector::parse(
        "h2, h3, h4, .title, .name, .post-title, .tt, .book-title, .comic-title, figcaption",
    )
    .expect("valid static selector")
});
static JSON_SCRIPT_SEL: LazyLock<Selector> = LazyLock::new(|| {
    Selector::parse("script[type='application/json'], script#__NEXT_DATA__, script#__NUXT_DATA__")
        .expect("valid static selector")
});

pub(crate) fn warmup_catalog_statics() {
    let _ = (
        &*CARD_LINK_SEL,
        &*IMG_SEL,
        &*SEARCH_FORM_SEL,
        &*INPUT_NAME_SEL,
        &*CARD_TITLE_SEL,
        &*JSON_SCRIPT_SEL,
        &*CHAPTER_NUM_RE,
        &*JP_WA_RE,
        &*GALLERY_THUMB_SEL,
    );
}
static CHAPTER_NUM_RE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?i)(?:chapter|chap|chương|chuong|ch|ep|episode|tập|tap|話|话|章|回|화|глава|capítulo|capitulo)[\s._:#-]*(\d+)(?:([.,_-])(\d+))?")
        .expect("valid static regex")
});
static JP_WA_RE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(\d+(?:\.\d+)?)\s*(?:話|话|章|回|화)").expect("valid static regex")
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
    "/forum",
    "/forums",
    "/community",
    "/post",
    "/posts",
    "/thread",
    "/threads",
    "/topic",
    "/topics",
    "/comment",
    "/comments",
    "/discussion",
    "/discussions",
    "/banner",
    "/image/banner",
];

fn is_non_series_promo_path(path: &str) -> bool {
    let lower = path.trim().to_ascii_lowercase();
    if lower.contains("/banner/") || lower.starts_with("/image/") {
        return true;
    }
    NON_SERIES_PROMO_PREFIXES
        .iter()
        .any(|prefix| lower == *prefix || lower.starts_with(&format!("{prefix}/")))
}

#[must_use]
pub fn extract_chapter_number(input: &str) -> Option<f32> {
    let norm = crate::encoding::normalize_nfkc_cow(input);
    if let Some(caps) = CHAPTER_NUM_RE.captures(&norm) {
        let whole = caps.get(1)?.as_str();
        if whole.len() >= 10 {
            return None;
        }
        if let (Some(sep), Some(frac)) = (caps.get(2), caps.get(3)) {
            let is_valid_fraction = sep.as_str() != "-" || frac.as_str().len() <= 2;
            if is_valid_fraction {
                return format!("{whole}.{}", frac.as_str()).parse::<f32>().ok();
            }
        }
        return whole.parse::<f32>().ok();
    }
    if let Some(jp_caps) = JP_WA_RE.captures(&norm) {
        let num = jp_caps.get(1)?.as_str();
        if num.len() < 10 {
            return num.parse::<f32>().ok();
        }
    }
    None
}

#[must_use]
pub fn rewrite_domain_override(target: &Url, mirror_base: &Url) -> Url {
    let mut out = target.clone();
    let _ = out.set_scheme(mirror_base.scheme());
    if let Some(host) = mirror_base.host_str() {
        let _ = out.set_host(Some(host));
    }
    let _ = out.set_port(mirror_base.port());
    out
}

static GALLERY_THUMB_SEL: LazyLock<Selector> = LazyLock::new(|| {
    Selector::parse(
        "#thumbnail-container a[href], .gallerythumb a[href], .preview_item a[href], .thumb-container a[href], .thumbs a[href], .gallery_thumbs a[href]",
    )
    .expect("valid static selector")
});

#[must_use]
pub fn looks_like_gallery_page(doc: &Html, html: &str) -> bool {
    html.contains("window._gallery")
        || html.contains("__GALLERY__")
        || doc.select(&GALLERY_THUMB_SEL).nth(3).is_some()
}

pub fn parse_catalog_html(
    html: &str,
    page_url: &Url,
    url_kind: UrlKind,
) -> Result<CatalogPage, ScrapeError> {
    let doc = Html::parse_document(html);
    parse_catalog_doc(&doc, html, page_url, url_kind)
}

#[expect(
    clippy::too_many_lines,
    reason = "generic heuristic catalog extractor scanning cards, categories, pagination, and filter schema"
)]
pub fn parse_catalog_doc(
    doc: &Html,
    _html: &str,
    page_url: &Url,
    url_kind: UrlKind,
) -> Result<CatalogPage, ScrapeError> {
    let base = effective_base_url(doc, page_url);
    let host = normalize_catalog_host(page_url.host_str().unwrap_or("unknown"));

    let mut cover_by_key: HashMap<String, Url> = HashMap::new();
    let mut title_by_key: HashMap<String, String> = HashMap::new();
    let mut candidates = Vec::new();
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
        if is_non_series_promo_path(url.path()) || extract_chapter_number(url.path()).is_some() {
            continue;
        }
        let key = url.as_str().trim_end_matches('/').to_owned();
        if !cover_by_key.contains_key(&key)
            && let Some(cov) = extract_card_cover(a, &base)
        {
            cover_by_key.insert(key.clone(), cov);
        }
        if let std::collections::hash_map::Entry::Vacant(slot) = title_by_key.entry(key.clone()) {
            let candidate_title = a
                .value()
                .attr("title")
                .map(clean_text)
                .filter(|s| !is_placeholder_card_title(s))
                .or_else(|| {
                    let t = clean_text(&a.text().collect::<Vec<_>>().join(" "));
                    (!is_placeholder_card_title(&t) && t.chars().count() <= 160).then_some(t)
                })
                .or_else(|| {
                    a.select(&IMG_SEL)
                        .filter_map(|img| img.value().attr("alt"))
                        .map(clean_cover_alt_title)
                        .find(|s| !is_placeholder_card_title(s))
                });
            if let Some(t) = candidate_title {
                slot.insert(t);
            }
        }
        candidates.push((a, url, key));
    }

    let mut entries = Vec::new();
    let mut seen = HashSet::new();
    let mut card_has_img_cache = HashMap::new();
    let mut card_cover_cache: HashMap<_, Option<Url>> = HashMap::new();
    let mut over_12_links_cache = HashMap::new();

    for (a, url, key) in candidates {
        if seen.contains(&key) {
            continue;
        }
        let card = find_generic_card_ancestor(a, |p| {
            *over_12_links_cache
                .entry(p.id())
                .or_insert_with(|| count_anchor_hrefs_over_12(p))
        });
        let cover = cover_by_key.get(&key).cloned().or_else(|| {
            if card.id() == a.id() {
                return None;
            }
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
            if is_taxonomy_path {
                return None;
            }
            let card_has_image_link = *card_has_img_cache.entry(card.id()).or_insert_with(|| {
                card.select(&CARD_LINK_SEL)
                    .any(|link| link.select(&IMG_SEL).next().is_some())
            });
            if card_has_image_link {
                None
            } else {
                card_cover_cache
                    .entry(card.id())
                    .or_insert_with(|| extract_card_cover(card, &base))
                    .clone()
            }
        });
        if cover.is_none() {
            continue;
        }

        let title = a
            .value()
            .attr("title")
            .map(clean_text)
            .filter(|s| !is_placeholder_card_title(s))
            .or_else(|| {
                let t = clean_text(&a.text().collect::<Vec<_>>().join(" "));
                (!is_placeholder_card_title(&t) && t.chars().count() <= 160).then_some(t)
            })
            .or_else(|| {
                extract_generic_card_title(card, &base, &url)
                    .filter(|s| !is_placeholder_card_title(s))
            })
            .or_else(|| {
                title_by_key
                    .get(&key)
                    .filter(|s| !is_placeholder_card_title(s))
                    .cloned()
            })
            .or_else(|| {
                a.select(&IMG_SEL)
                    .chain(card.select(&IMG_SEL))
                    .filter_map(|img| img.value().attr("alt"))
                    .map(clean_cover_alt_title)
                    .find(|s| !is_placeholder_card_title(s))
            });
        let Some(title) = title else {
            continue;
        };
        if !seen.insert(key) {
            continue;
        }
        let has_card_sub_els = card.id() != a.id() || a.children().any(|c| c.value().is_element());
        let (genres, latest_chapter, updated_at) = if has_card_sub_els {
            extract_generic_card_meta(card)
        } else {
            (Vec::new(), None, None)
        };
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

    if is_degenerate_catalog_entries(&entries) {
        entries.clear();
    }

    let is_filtered_or_search = is_filtered_or_search_catalog_url(page_url, url_kind);
    let min_required = if is_filtered_or_search { 1 } else { 4 };
    if entries.len() < min_required {
        let sf = crate::catalog::extract_catalog_cards_sf(doc, &base);
        let sf_filtered: Vec<CatalogEntry> = sf
            .entries
            .into_iter()
            .filter(|e| {
                e.cover.is_some()
                    && !is_placeholder_card_title(&e.title)
                    && !is_non_series_promo_path(e.url.path())
                    && extract_chapter_number(e.url.path()).is_none()
            })
            .collect();
        if sf_filtered.len() > entries.len() && !is_degenerate_catalog_entries(&sf_filtered) {
            entries = sf_filtered;
        }
    }
    if entries.len() < min_required {
        let embedded_payloads: Vec<(Url, String)> = doc
            .select(&JSON_SCRIPT_SEL)
            .filter_map(|el| {
                let raw = el.text().collect::<String>();
                let trimmed = raw.trim();
                (!trimmed.is_empty()
                    && trimmed.len() <= 2 * 1024 * 1024
                    && (trimmed.starts_with('{') || trimmed.starts_with('[')))
                .then(|| (page_url.clone(), trimmed.to_owned()))
            })
            .collect();
        if !embedded_payloads.is_empty()
            && let Ok(embedded_cat) =
                parse_catalog_from_json_payloads_doc(&embedded_payloads, page_url, doc, url_kind)
            && embedded_cat.entries.len() >= min_required
        {
            return Ok(embedded_cat);
        }
    }
    if entries.len() < min_required {
        return Err(ScrapeError::NotRecognized {
            url: page_url.clone(),
            reason: "generic parser found too few catalog manga entries",
        });
    }

    let site_name = host.trim_start_matches("www.").to_owned();
    let title = extract_title(doc).unwrap_or_else(|| site_name.clone());
    let search_url_template = discover_search_template(doc, &base);
    let categories = discover_category_links(doc, &base, &host);
    let pagination = crate::parse::pagination::extract_universal_pagination(
        doc,
        &base,
        page_url,
        !entries.is_empty(),
    );
    let filter_schema = crate::parse::filters::extract_generic_filter_schema(doc, &base, None);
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

fn is_collection_container_class(low: &str) -> bool {
    let is_singular_card = low.split_whitespace().any(|c| {
        c.ends_with("-item") || c.ends_with("_item") || c.ends_with("-card") || c.ends_with("_card")
    });
    if is_singular_card {
        return false;
    }
    low.split(|c: char| !c.is_ascii_alphanumeric()).any(|tok| {
        matches!(
            tok,
            "list"
                | "lists"
                | "grid"
                | "grids"
                | "slider"
                | "carousel"
                | "swiper"
                | "catalog"
                | "directory"
                | "ranking"
                | "feed"
                | "shelf"
                | "items"
                | "cards"
                | "container"
                | "section"
        )
    })
}

fn count_anchor_hrefs_over_12(parent: ElementRef<'_>) -> bool {
    let mut count = 0usize;
    for node in parent.descendants().skip(1) {
        if let Some(el) = node.value().as_element()
            && el.name() == "a"
            && el.attr("href").is_some()
        {
            count += 1;
            if count > 12 {
                return true;
            }
        }
    }
    false
}

fn find_generic_card_ancestor<'a>(
    anchor: ElementRef<'a>,
    mut is_over_12: impl FnMut(ElementRef<'a>) -> bool,
) -> ElementRef<'a> {
    let mut cur = anchor;
    for _ in 0..3 {
        let Some(parent) = cur.parent().and_then(ElementRef::wrap) else {
            break;
        };
        let tag = parent.value().name();
        if matches!(tag, "main" | "body" | "section" | "ul" | "ol" | "html") {
            break;
        }
        if is_over_12(parent) {
            break;
        }
        if let Some(cls) = parent.value().attr("class") {
            let low = cls.to_ascii_lowercase();
            if is_collection_container_class(&low) {
                break;
            }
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
        if matches!(tag, "article" | "li") {
            return parent;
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

fn has_any_class(el: ElementRef<'_>, names: &[&str]) -> bool {
    el.value().classes().any(|c| names.contains(&c))
}

fn ancestor_has_any_class(el: ElementRef<'_>, names: &[&str]) -> bool {
    el.ancestors()
        .take(4)
        .filter_map(ElementRef::wrap)
        .any(|anc| has_any_class(anc, names))
}

fn extract_generic_card_meta(
    card: ElementRef<'_>,
) -> (Vec<String>, Option<String>, Option<String>) {
    const GENRE_HREF_PARTS: &[&str] = &[
        "/genre/",
        "/genres/",
        "/the-loai/",
        "/tim-truyen/",
        "/manga-genre/",
        "/fenlei/",
        "/leibie/",
        "/theme/",
        "/genero/",
        "/tag/",
        "/tags/",
    ];
    const GENRE_PARENT_CLASSES: &[&str] = &["genres", "tags", "list-tags", "meta-tags"];
    const CHAPTER_CLASSES: &[&str] = &[
        "chapter",
        "latest-chapter",
        "last-chapter",
        "epxs",
        "chap",
        "latest",
        "newest",
        "ep",
        "episode",
        "chapter-title",
    ];
    const TIME_CLASSES: &[&str] = &[
        "time",
        "date",
        "post-on",
        "time-ago",
        "updated-at",
        "update",
        "updated",
        "update-time",
        "release-date",
    ];

    let mut genres: Vec<String> = Vec::new();
    let mut latest_chapter: Option<String> = None;
    let mut updated_at: Option<String> = None;

    for el in card.descendants().skip(1).filter_map(ElementRef::wrap) {
        let tag = el.value().name();

        if genres.len() < 12 {
            let is_genre = has_any_class(el, &["genre", "tag"])
                || (tag == "a"
                    && (el
                        .value()
                        .attr("href")
                        .is_some_and(|h| GENRE_HREF_PARTS.iter().any(|p| h.contains(p)))
                        || ancestor_has_any_class(el, GENRE_PARENT_CLASSES)));
            if is_genre {
                let txt = clean_text(&el.text().collect::<Vec<_>>().join(" "));
                let char_len = txt.chars().count();
                if (1..=36).contains(&char_len)
                    && !txt.to_ascii_lowercase().starts_with("chap")
                    && !genres
                        .iter()
                        .any(|existing: &String| existing.eq_ignore_ascii_case(&txt))
                {
                    genres.push(txt);
                }
            }
        }

        if latest_chapter.is_none() {
            let is_chap = has_any_class(el, CHAPTER_CLASSES)
                || (tag == "a" && ancestor_has_any_class(el, &["chapter-item"]));
            if is_chap {
                let txt = clean_text(&el.text().collect::<Vec<_>>().join(" "));
                if !txt.is_empty() && txt.chars().count() <= 48 {
                    latest_chapter = Some(txt);
                }
            }
        }

        if updated_at.is_none() && (tag == "time" || has_any_class(el, TIME_CLASSES)) {
            let txt = clean_text(&el.text().collect::<Vec<_>>().join(" "));
            if !txt.is_empty() && txt.chars().count() <= 40 {
                updated_at = Some(txt);
            }
        }
    }

    (genres, latest_chapter, updated_at)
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
                    | "genres[]"
                    | "genres_in"
                    | "genre_in"
                    | "genres_ex"
                    | "notgenres"
                    | "tag"
                    | "tag[]"
                    | "tags"
                    | "tags[]"
                    | "tags_in"
                    | "tag_in"
                    | "category"
                    | "categories[]"
                    | "notcategory"
                    | "s"
                    | "q"
                    | "keyword"
                    | "minchapter"
            )
    })
}

#[must_use]
pub(crate) fn is_degenerate_catalog_entries(entries: &[CatalogEntry]) -> bool {
    if entries.len() < 4 {
        return false;
    }
    let mut placeholder_count = 0usize;
    let mut freq: HashMap<String, usize> = HashMap::new();
    for e in entries {
        if is_placeholder_card_title(&e.title) {
            placeholder_count += 1;
        }
        let low = clean_text(&e.title).to_lowercase();
        *freq.entry(low).or_insert(0) += 1;
    }
    if placeholder_count * 2 >= entries.len() {
        return true;
    }
    let max_same = freq.into_values().max().unwrap_or(0);
    max_same * 5 >= entries.len() * 3
}

struct JsonCatalogCtx<'a> {
    base: &'a Url,
    collection_prefix: &'a str,
    cover_base: Option<&'a str>,
}

pub fn parse_catalog_from_json_payloads(
    payloads: &[(Url, String)],
    page_url: &Url,
    page_html: &str,
    url_kind: UrlKind,
) -> Result<CatalogPage, ScrapeError> {
    let doc = Html::parse_document(page_html);
    parse_catalog_from_json_payloads_doc(payloads, page_url, &doc, url_kind)
}

pub(crate) fn parse_catalog_from_json_payloads_doc(
    payloads: &[(Url, String)],
    page_url: &Url,
    doc: &Html,
    url_kind: UrlKind,
) -> Result<CatalogPage, ScrapeError> {
    let base = effective_base_url(doc, page_url);
    let host = normalize_catalog_host(page_url.host_str().unwrap_or("unknown"));
    let mut best_entries: Vec<CatalogEntry> = Vec::new();
    let mut best_pagination: Option<PaginationInfo> = None;

    for (src_url, body) in payloads {
        let Ok(val) = serde_json::from_str::<Value>(body) else {
            continue;
        };
        let prefix = infer_series_prefix_from_context(doc, &base, src_url);
        let cover_base = infer_cover_base_from_context(doc, src_url);
        let ctx = JsonCatalogCtx {
            base: &base,
            collection_prefix: &prefix,
            cover_base: cover_base.as_deref(),
        };
        let mut found = Vec::new();
        collect_best_json_catalog_entries(&val, &ctx, 0, &mut found);
        if found.len() > best_entries.len() {
            best_entries = found;
            best_pagination = extract_json_root_pagination(&val, page_url, 1);
        }
    }

    let is_filtered_or_search = is_filtered_or_search_catalog_url(page_url, url_kind);
    let min_required = if is_filtered_or_search { 1 } else { 2 };
    if best_entries.len() < min_required {
        return Err(ScrapeError::NotRecognized {
            url: page_url.clone(),
            reason: "no comic catalog items found in JSON payloads",
        });
    }

    let site_name = host.trim_start_matches("www.").to_owned();
    let title = extract_title(doc).unwrap_or_else(|| site_name.clone());
    let search_url_template = discover_search_template(doc, &base);
    let categories = discover_category_links(doc, &base, &host);
    let pagination = best_pagination.unwrap_or_else(|| {
        crate::parse::pagination::extract_universal_pagination(
            doc,
            &base,
            page_url,
            !best_entries.is_empty(),
        )
    });
    let filter_schema = crate::parse::filters::extract_generic_filter_schema(doc, &base, None);
    Ok(CatalogPage {
        url: page_url.clone(),
        site: SiteId::generic(host),
        site_name,
        title,
        url_kind,
        query: None,
        search_url_template,
        entries: best_entries,
        categories,
        pagination,
        filter_schema,
    })
}

fn infer_collection_prefix_from_api_url(api_url: &Url) -> String {
    let segments: Vec<&str> = api_url
        .path_segments()
        .map(|s| s.filter(|p| !p.is_empty()).collect())
        .unwrap_or_default();
    for seg in segments {
        let low = seg.to_ascii_lowercase();
        if matches!(
            low.as_str(),
            "manga"
                | "mangas"
                | "comic"
                | "comics"
                | "series"
                | "title"
                | "titles"
                | "truyen"
                | "truyen-tranh"
                | "webtoon"
                | "webtoons"
                | "book"
                | "books"
        ) {
            return format!("/{low}");
        }
    }
    "/manga".to_owned()
}

fn infer_series_prefix_from_context(doc: &Html, base: &Url, api_url: &Url) -> String {
    let host = normalize_catalog_host(base.host_str().unwrap_or(""));
    let mut title_hits = 0usize;
    let mut manga_hits = 0usize;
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
        let path = u.path();
        if path.starts_with("/title/") {
            title_hits += 1;
        } else if path.starts_with("/manga/") {
            manga_hits += 1;
        }
    }
    if title_hits > 0 && title_hits >= manga_hits {
        return "/title".to_owned();
    }
    if manga_hits > 0 {
        return "/manga".to_owned();
    }
    infer_collection_prefix_from_api_url(api_url)
}

fn infer_cover_base_from_context(doc: &Html, api_url: &Url) -> Option<String> {
    for img in doc.select(&IMG_SEL) {
        for attr in ["src", "data-src"] {
            if let Some(raw) = img.value().attr(attr)
                && let Ok(u) = Url::parse(raw.trim())
                && let Some(pos) = u.as_str().find("/covers/")
            {
                return Some(u.as_str()[..pos + "/covers".len()].to_owned());
            }
        }
    }
    let api_host = api_url.host_str()?;
    let lower = api_host.to_ascii_lowercase();
    if let Some(rest) = lower.strip_prefix("api.")
        && rest.contains('.')
    {
        return Some(format!("{}://uploads.{rest}/covers", api_url.scheme()));
    }
    None
}

fn collect_best_json_catalog_entries(
    val: &Value,
    ctx: &JsonCatalogCtx<'_>,
    depth: u8,
    best: &mut Vec<CatalogEntry>,
) {
    if depth > 6 {
        return;
    }
    match val {
        Value::Array(items) => {
            if !items.is_empty() {
                let candidate = extract_entries_from_json_array(items, ctx);
                if candidate.len() > best.len() {
                    *best = candidate;
                }
            }
            for item in items.iter().take(16) {
                if item.is_object() || item.is_array() {
                    collect_best_json_catalog_entries(item, ctx, depth + 1, best);
                }
            }
        }
        Value::Object(map) => {
            for v in map.values() {
                if v.is_object() || v.is_array() {
                    collect_best_json_catalog_entries(v, ctx, depth + 1, best);
                }
            }
        }
        _ => {}
    }
}

fn extract_entries_from_json_array(items: &[Value], ctx: &JsonCatalogCtx<'_>) -> Vec<CatalogEntry> {
    let mut out = Vec::new();
    let mut seen = HashSet::new();
    for item in items {
        let Some(obj) = item.as_object() else {
            continue;
        };
        let attrs = obj.get("attributes").and_then(Value::as_object);
        let Some(title) = extract_json_title(obj, attrs) else {
            continue;
        };
        let is_rest_v5 = attrs.is_some()
            && obj.get("type").and_then(Value::as_str) == Some("manga")
            && obj.get("relationships").and_then(Value::as_array).is_some();
        let item_id = extract_json_scalar_str(obj, &["id", "manga_id", "comic_id"]);
        let cover = extract_json_cover(obj, ctx.base)
            .or_else(|| attrs.and_then(|a| extract_json_cover(a, ctx.base)))
            .or_else(|| {
                item_id.as_deref().and_then(|id| {
                    extract_json_relationship_cover(obj, id, ctx.cover_base, ctx.base)
                })
            });
        let effective_prefix = if is_rest_v5 && ctx.collection_prefix == "/manga" {
            "/title"
        } else {
            ctx.collection_prefix
        };
        let url = extract_json_item_url(obj, ctx.base, effective_prefix)
            .or_else(|| attrs.and_then(|a| extract_json_item_url(a, ctx.base, effective_prefix)));
        let (Some(entry_url), Some(entry_cover)) = (url, cover) else {
            continue;
        };
        if is_non_series_promo_path(entry_url.path()) {
            continue;
        }
        let key = entry_url.as_str().trim_end_matches('/').to_owned();
        if !seen.insert(key) {
            continue;
        }
        let latest_chapter = extract_json_scalar_str(
            obj,
            &[
                "newest_chapter_number",
                "latest_chapter",
                "last_chapter",
                "latestChapter",
                "chapter_name",
            ],
        )
        .or_else(|| {
            attrs.and_then(|a| {
                extract_json_scalar_str(a, &["lastChapter", "latestChapter", "last_chapter"])
            })
        });
        let genres = extract_json_genres(obj, attrs);
        let alt_titles = attrs.map(extract_json_alt_titles).unwrap_or_default();
        let status = extract_json_str(obj, &["status", "state"])
            .or_else(|| attrs.and_then(|a| extract_json_str(a, &["status", "state"])));
        let updated_at = extract_json_str(
            obj,
            &["updated_at", "updatedAt", "newest_chapter_created_at"],
        )
        .or_else(|| attrs.and_then(|a| extract_json_str(a, &["updatedAt", "updated_at"])));
        out.push(CatalogEntry {
            url: entry_url,
            title: clean_text(&title),
            alt_titles,
            cover: Some(entry_cover),
            latest_chapter,
            status,
            genres,
            source_id: item_id,
            chapter_count: None,
            updated_at,
        });
        if out.len() >= 120 {
            break;
        }
    }
    out
}

fn extract_json_localized_str(val: &Value) -> Option<String> {
    match val {
        Value::String(s) => {
            let clean = clean_text(s);
            (!is_placeholder_card_title(&clean)).then_some(clean)
        }
        Value::Object(map) => {
            for lang in ["en", "ja-ro", "vi"] {
                if let Some(s) = map.get(lang).and_then(Value::as_str) {
                    let clean = clean_text(s);
                    if !is_placeholder_card_title(&clean) {
                        return Some(clean);
                    }
                }
            }
            map.values().filter_map(Value::as_str).find_map(|s| {
                let clean = clean_text(s);
                (!is_placeholder_card_title(&clean)).then_some(clean)
            })
        }
        _ => None,
    }
}

fn extract_json_title(
    obj: &serde_json::Map<String, Value>,
    attrs: Option<&serde_json::Map<String, Value>>,
) -> Option<String> {
    const KEYS: &[&str] = &["title", "name", "manga_name", "comic_name"];
    for key in KEYS {
        if let Some(t) = obj.get(*key).and_then(extract_json_localized_str) {
            return Some(t);
        }
    }
    if let Some(a) = attrs {
        for key in KEYS {
            if let Some(t) = a.get(*key).and_then(extract_json_localized_str) {
                return Some(t);
            }
        }
    }
    None
}

fn extract_json_alt_titles(attrs: &serde_json::Map<String, Value>) -> Vec<String> {
    let mut out = Vec::new();
    let Some(arr) = attrs.get("altTitles").and_then(Value::as_array) else {
        return out;
    };
    for entry in arr {
        if let Some(t) = extract_json_localized_str(entry)
            && !out
                .iter()
                .any(|existing: &String| existing.eq_ignore_ascii_case(&t))
        {
            out.push(t);
            if out.len() >= 8 {
                break;
            }
        }
    }
    out
}

fn extract_json_relationship_cover(
    obj: &serde_json::Map<String, Value>,
    item_id: &str,
    cover_base: Option<&str>,
    base: &Url,
) -> Option<Url> {
    let rels = obj.get("relationships")?.as_array()?;
    let file_name = rels.iter().find_map(|rel| {
        let is_cover = rel.get("type").and_then(Value::as_str) == Some("cover_art");
        is_cover.then(|| {
            rel.pointer("/attributes/fileName")
                .and_then(Value::as_str)
                .map(str::trim)
                .filter(|s| !s.is_empty())
        })?
    })?;
    let base_prefix = cover_base.map_or_else(
        || {
            format!(
                "{}://{}/covers",
                base.scheme(),
                base.host_str().unwrap_or("")
            )
        },
        |b| b.trim_end_matches('/').to_owned(),
    );
    Url::parse(&format!("{base_prefix}/{item_id}/{file_name}")).ok()
}

fn extract_json_root_pagination(
    val: &Value,
    page_url: &Url,
    page_num: u32,
) -> Option<PaginationInfo> {
    let obj = val.as_object()?;
    let total = obj.get("total").and_then(Value::as_u64)?;
    let limit = obj.get("limit").and_then(Value::as_u64)?.max(1);
    let offset = obj.get("offset").and_then(Value::as_u64).unwrap_or(0);
    let current = u32::try_from(offset / limit)
        .ok()
        .map_or(page_num.max(1), |p| p.saturating_add(1));
    let capped_total = total.min(10_000);
    let total_pages = u32::try_from(capped_total.div_ceil(limit))
        .ok()
        .map(|p| p.max(1));
    let make_page_url = |p: u32| -> Option<Url> {
        let mut u = page_url.clone();
        let pairs: Vec<(String, String)> = u
            .query_pairs()
            .filter(|(k, _)| !k.eq_ignore_ascii_case("page"))
            .map(|(k, v)| (k.into_owned(), v.into_owned()))
            .collect();
        {
            let mut qp = u.query_pairs_mut();
            qp.clear();
            for (k, v) in pairs {
                qp.append_pair(&k, &v);
            }
            if p > 1 {
                qp.append_pair("page", &p.to_string());
            }
        }
        Some(u)
    };
    let next_url = total_pages
        .filter(|&tot| current < tot)
        .and_then(|_| make_page_url(current.saturating_add(1)));
    let prev_url = (current > 1)
        .then(|| make_page_url(current.saturating_sub(1)))
        .flatten();
    Some(PaginationInfo {
        current_page: current,
        total_pages,
        prev_url,
        next_url,
        page_url_template: None,
    })
}

fn extract_json_str(obj: &serde_json::Map<String, Value>, keys: &[&str]) -> Option<String> {
    keys.iter().find_map(|k| {
        obj.get(*k)
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(str::to_owned)
    })
}

fn extract_json_scalar_str(obj: &serde_json::Map<String, Value>, keys: &[&str]) -> Option<String> {
    keys.iter().find_map(|k| match obj.get(*k) {
        Some(Value::String(s)) if !s.trim().is_empty() => Some(s.trim().to_owned()),
        Some(Value::Number(n)) => Some(n.to_string()),
        _ => None,
    })
}

fn extract_json_cover(obj: &serde_json::Map<String, Value>, base: &Url) -> Option<Url> {
    for key in [
        "cover_url",
        "coverUrl",
        "cover_mobile_url",
        "cover",
        "thumbnail",
        "thumbnail_url",
        "poster",
        "poster_url",
        "image",
        "image_url",
        "cover_image",
    ] {
        match obj.get(key) {
            Some(Value::String(raw)) => {
                if let Some(u) = abs_url(base, raw.trim()) {
                    return Some(u);
                }
            }
            Some(Value::Object(nested)) => {
                if let Some(raw) = extract_json_str(
                    nested,
                    &["medium", "large", "small", "url", "src", "original"],
                ) && let Some(u) = abs_url(base, &raw)
                {
                    return Some(u);
                }
            }
            _ => {}
        }
    }
    None
}

fn extract_json_item_url(
    obj: &serde_json::Map<String, Value>,
    base: &Url,
    collection_prefix: &str,
) -> Option<Url> {
    if let Some(raw) = extract_json_str(obj, &["url", "href", "link", "permalink", "path"])
        && let Some(u) = abs_url(base, &raw)
    {
        return Some(u);
    }
    if let Some(slug) = extract_json_str(obj, &["slug", "hash_id", "hid"]) {
        return abs_url(base, &format!("{collection_prefix}/{slug}"));
    }
    if let Some(id) = extract_json_scalar_str(obj, &["id", "manga_id", "comic_id"]) {
        return abs_url(base, &format!("{collection_prefix}/{id}"));
    }
    None
}

fn extract_json_genres(
    obj: &serde_json::Map<String, Value>,
    attrs: Option<&serde_json::Map<String, Value>>,
) -> Vec<String> {
    let mut genres = Vec::new();
    let maps: [Option<&serde_json::Map<String, Value>>; 2] = [Some(obj), attrs];
    for map in maps.into_iter().flatten() {
        for key in ["genres", "tags", "categories"] {
            let Some(arr) = map.get(key).and_then(Value::as_array) else {
                continue;
            };
            for item in arr {
                let label = match item {
                    Value::String(s) => Some(clean_text(s)),
                    Value::Object(m) => extract_json_str(m, &["name", "title", "label", "slug"])
                        .map(|s| clean_text(&s))
                        .or_else(|| {
                            item.pointer("/attributes/name")
                                .and_then(extract_json_localized_str)
                        }),
                    _ => None,
                };
                if let Some(lbl) = label
                    && !lbl.is_empty()
                    && !genres.iter().any(|g: &String| g.eq_ignore_ascii_case(&lbl))
                {
                    genres.push(lbl);
                    if genres.len() >= 12 {
                        return genres;
                    }
                }
            }
        }
    }
    genres
}

fn parse_rest_v5_tag_schema(val: &Value) -> SiteFilterSchema {
    let mut tags = Vec::new();
    let mut seen = HashSet::new();
    if let Some(items) = val.get("data").and_then(Value::as_array) {
        for item in items {
            let Some(id) = item.get("id").and_then(Value::as_str).map(str::trim) else {
                continue;
            };
            let Some(label) = item
                .pointer("/attributes/name")
                .and_then(extract_json_localized_str)
            else {
                continue;
            };
            if !id.is_empty() && seen.insert(id.to_owned()) {
                tags.push(FilterTagOption {
                    id: id.to_owned(),
                    label,
                    url: None,
                });
            }
        }
    }
    tags.sort_by_key(|a| a.label.to_lowercase());
    SiteFilterSchema {
        include_tag_param: (!tags.is_empty()).then(|| "includedTags[]".to_owned()),
        exclude_tag_param: (!tags.is_empty()).then(|| "excludedTags[]".to_owned()),
        tags,
        ..SiteFilterSchema::default()
    }
}

fn build_rest_v5_catalog_url(
    api_base: &Url,
    query: Option<&str>,
    filters: Option<&CatalogFilterQuery>,
    page: u32,
) -> Option<Url> {
    const LIMIT: u32 = 36;
    let offset = page.saturating_sub(1).saturating_mul(LIMIT);
    let mut api_url = Url::parse(&format!(
        "{}/manga",
        api_base.as_str().trim_end_matches('/')
    ))
    .ok()?;
    {
        let mut qp = api_url.query_pairs_mut();
        qp.append_pair("limit", &LIMIT.to_string());
        qp.append_pair("offset", &offset.to_string());
        qp.append_pair("includes[]", "cover_art");
        qp.append_pair("order[latestUploadedChapter]", "desc");
        if let Some(q) = query.map(str::trim).filter(|s| !s.is_empty()) {
            qp.append_pair("title", q);
        }
        if let Some(f) = filters {
            for tag_id in &f.include_tags {
                let clean = tag_id.trim();
                if !clean.is_empty() {
                    qp.append_pair("includedTags[]", clean);
                }
            }
            for tag_id in &f.exclude_tags {
                let clean = tag_id.trim();
                if !clean.is_empty() {
                    qp.append_pair("excludedTags[]", clean);
                }
            }
        }
    }
    Some(api_url)
}

pub async fn fetch_rest_manga_v5_catalog_from_api(
    http: &HttpClient,
    api_base: &Url,
    site_base: &Url,
    cover_base_override: Option<&str>,
    query: Option<&str>,
    filters: Option<&CatalogFilterQuery>,
    page_num: u32,
) -> Option<CatalogPage> {
    let page = page_num.max(1);
    let api_url = build_rest_v5_catalog_url(api_base, query, filters, page)?;
    let tag_url_opt = Url::parse(&format!(
        "{}/manga/tag",
        api_base.as_str().trim_end_matches('/')
    ))
    .ok();
    let main_fut = http.fetch_text_with_headers(
        &api_url,
        &[("Accept", "application/json")],
        "catalog_api_v5",
    );
    let tag_fut = async {
        let tag_url = tag_url_opt?;
        tokio::time::timeout(
            std::time::Duration::from_secs(2),
            http.fetch_text_with_headers(
                &tag_url,
                &[("Accept", "application/json")],
                "catalog_api_v5_tags",
            ),
        )
        .await
        .ok()?
        .ok()
    };
    let (main_res, tag_res) = tokio::join!(main_fut, tag_fut);
    let resp = main_res.ok()?;
    let val: Value = serde_json::from_str(&resp.html).ok()?;
    let items = val.get("data").and_then(Value::as_array)?;
    let has_v5_items = items.iter().any(|it| {
        it.get("type").and_then(Value::as_str) == Some("manga") && it.get("attributes").is_some()
    });
    if !has_v5_items {
        return None;
    }
    let derived_cover_base = cover_base_override
        .map(|s| s.trim_end_matches('/').to_owned())
        .or_else(|| {
            let host = normalize_catalog_host(site_base.host_str().unwrap_or(""));
            (!host.is_empty()).then(|| format!("{}://uploads.{host}/covers", site_base.scheme()))
        });
    let ctx = JsonCatalogCtx {
        base: site_base,
        collection_prefix: "/title",
        cover_base: derived_cover_base.as_deref(),
    };
    let entries = extract_entries_from_json_array(items, &ctx);
    if entries.is_empty() {
        return None;
    }
    let host = normalize_catalog_host(site_base.host_str().unwrap_or("unknown"));
    let site_name = host.trim_start_matches("www.").to_owned();
    let url_kind = if query.is_some_and(|q| !q.trim().is_empty()) {
        UrlKind::SearchPage
    } else {
        UrlKind::CatalogPage
    };
    let pagination =
        extract_json_root_pagination(&val, site_base, page).unwrap_or(PaginationInfo {
            current_page: page,
            ..PaginationInfo::default()
        });
    let mut filter_schema = SiteFilterSchema::default();
    if let Some(tag_resp) = tag_res
        && let Ok(tag_val) = serde_json::from_str::<Value>(&tag_resp.html)
    {
        filter_schema = parse_rest_v5_tag_schema(&tag_val);
    }
    Some(CatalogPage {
        url: site_base.clone(),
        site: SiteId::generic(host),
        site_name: site_name.clone(),
        title: site_name,
        url_kind,
        query: query
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(str::to_owned),
        search_url_template: Some(format!(
            "{}://{}/titles?q={{query}}",
            site_base.scheme(),
            site_base.host_str().unwrap_or("")
        )),
        entries,
        categories: Vec::new(),
        pagination,
        filter_schema,
    })
}

static REST_V5_NEGATIVE_HOSTS: LazyLock<DashSet<String>> = LazyLock::new(DashSet::new);

pub async fn try_rest_manga_v5_catalog_fallback(
    http: &HttpClient,
    base_url: &Url,
    query: Option<&str>,
    filters: Option<&CatalogFilterQuery>,
    page_num: u32,
) -> Option<CatalogPage> {
    let raw_host = base_url.host_str()?;
    let root_host = normalize_catalog_host(raw_host);
    if root_host.is_empty()
        || !root_host.contains('.')
        || root_host.starts_with("api.")
        || root_host.parse::<std::net::IpAddr>().is_ok()
        || REST_V5_NEGATIVE_HOSTS.contains(&root_host)
    {
        return None;
    }
    let api_base = Url::parse(&format!("{}://api.{root_host}", base_url.scheme())).ok()?;
    let site_root = Url::parse(&format!("{}://{root_host}/", base_url.scheme())).ok()?;
    match tokio::time::timeout(
        std::time::Duration::from_millis(1800),
        fetch_rest_manga_v5_catalog_from_api(
            http, &api_base, &site_root, None, query, filters, page_num,
        ),
    )
    .await
    {
        Ok(Some(cat)) => Some(cat),
        Ok(None) => {
            if REST_V5_NEGATIVE_HOSTS.len() < 256 {
                REST_V5_NEGATIVE_HOSTS.insert(root_host);
            }
            None
        }
        Err(_) => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn placeholder_cover_image_alt_is_rejected_and_real_sibling_title_wins() {
        let html = r#"
            <html><body><main>
              <div class="manga-card">
                <a href="/title/111"><img alt="Cover image" src="https://uploads.reader.example/covers/111/a.jpg" /></a>
                <a href="/title/111" class="title">Alpha Quest</a>
              </div>
              <div class="manga-card">
                <a href="/title/222"><img alt="Cover image" src="https://uploads.reader.example/covers/222/b.jpg" /></a>
                <a href="/title/222" class="title">Beta Horizon</a>
              </div>
              <div class="manga-card">
                <a href="/title/333"><img alt="Cover image" src="https://uploads.reader.example/covers/333/c.jpg" /></a>
                <a href="/title/333" class="title">Gamma Chronicle</a>
              </div>
              <div class="manga-card">
                <a href="/title/444"><img alt="Cover image" src="https://uploads.reader.example/covers/444/d.jpg" /></a>
                <a href="/title/444" class="title">Delta Legend</a>
              </div>
            </main></body></html>
        "#;
        let base = Url::parse("https://reader.example/").expect("valid url");
        let cat = parse_catalog_html(html, &base, UrlKind::CatalogPage).expect("parsed catalog");
        let titles: Vec<&str> = cat.entries.iter().map(|e| e.title.as_str()).collect();
        assert_eq!(
            titles,
            vec![
                "Alpha Quest",
                "Beta Horizon",
                "Gamma Chronicle",
                "Delta Legend"
            ]
        );
    }

    #[test]
    fn degenerate_identical_title_dom_catalog_is_rejected() {
        use std::fmt::Write;
        let mut cards = String::new();
        for i in 1..=8 {
            let _ = write!(
                cards,
                r#"<div class="card"><a href="/title/{i}"><img alt="Cover image" src="https://uploads.reader.example/covers/{i}/x.jpg" /></a></div>"#
            );
        }
        let html = format!("<html><body><main>{cards}</main></body></html>");
        let base = Url::parse("https://reader.example/").expect("valid url");
        assert!(parse_catalog_html(&html, &base, UrlKind::CatalogPage).is_err());
    }

    #[test]
    fn parse_catalog_from_json_payloads_parses_json_api_rest_v5_entries_and_pagination() {
        let json = r#"{
            "result": "ok",
            "limit": 36,
            "offset": 0,
            "total": 120,
            "data": [
                {
                    "id": "uuid-1",
                    "type": "manga",
                    "attributes": {
                        "title": { "en": "Starlight Runner" },
                        "altTitles": [{ "vi": "Nguoi Chay Anh Sao" }],
                        "status": "ongoing",
                        "tags": [{ "attributes": { "name": { "en": "Adventure" } } }],
                        "updatedAt": "2026-12-30T10:00:00Z"
                    },
                    "relationships": [
                        { "id": "cov-1", "type": "cover_art", "attributes": { "fileName": "star.jpg" } }
                    ]
                },
                {
                    "id": "uuid-2",
                    "type": "manga",
                    "attributes": {
                        "title": { "ja-ro": "Kaze no Tabi" },
                        "status": "completed",
                        "tags": [{ "attributes": { "name": { "en": "Drama" } } }]
                    },
                    "relationships": [
                        { "id": "cov-2", "type": "cover_art", "attributes": { "fileName": "wind.png" } }
                    ]
                }
            ]
        }"#;
        let api_url = Url::parse("https://api.reader.example/manga?limit=36&includes[]=cover_art")
            .expect("valid api url");
        let page_url = Url::parse("https://reader.example/").expect("valid page url");
        let cat = parse_catalog_from_json_payloads(
            &[(api_url, json.to_owned())],
            &page_url,
            "<html><head><title>Reader</title></head><body></body></html>",
            UrlKind::CatalogPage,
        )
        .expect("parsed json:api catalog");
        assert_eq!(cat.entries.len(), 2);
        assert_eq!(cat.entries[0].title, "Starlight Runner");
        assert_eq!(
            cat.entries[0].url.as_str(),
            "https://reader.example/title/uuid-1"
        );
        assert_eq!(
            cat.entries[0].cover.as_ref().map(Url::as_str),
            Some("https://uploads.reader.example/covers/uuid-1/star.jpg")
        );
        assert_eq!(cat.entries[0].genres, vec!["Adventure".to_owned()]);
        assert_eq!(cat.entries[1].title, "Kaze no Tabi");
        assert_eq!(cat.pagination.current_page, 1);
        assert_eq!(cat.pagination.total_pages, Some(4));
        assert!(cat.pagination.next_url.is_some());
    }
}
