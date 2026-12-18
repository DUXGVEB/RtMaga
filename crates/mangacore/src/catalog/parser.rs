use std::collections::HashSet;
use std::sync::LazyLock;

use regex::Regex;
use scraper::{ElementRef, Html, Selector};
use url::Url;

use crate::error::ScrapeError;
use crate::model::{CatalogEntry, CatalogPage, NavLink, SiteId};
use crate::parse::dom::{
    abs_url, clean_text, effective_base_url, image_candidates, is_inside_chrome,
};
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
];

fn is_non_series_promo_path(path: &str) -> bool {
    let lower = path.trim().to_ascii_lowercase();
    NON_SERIES_PROMO_PREFIXES
        .iter()
        .any(|prefix| lower == *prefix || lower.starts_with(&format!("{prefix}/")))
}

#[must_use]
pub fn extract_chapter_number(input: &str) -> Option<f32> {
    let norm = crate::encoding::normalize_nfkc_for_matching(input);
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

#[must_use]
pub fn looks_like_gallery_page(doc: &Html, html: &str) -> bool {
    let thumb_sel = Selector::parse(
        "#thumbnail-container a[href], .gallerythumb a[href], .preview_item a[href], .thumb-container a[href], .thumbs a[href], .gallery_thumbs a[href]",
    )
    .expect("valid static selector");
    doc.select(&thumb_sel).count() >= 4
        || html.contains("window._gallery")
        || html.contains("__GALLERY__")
}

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
