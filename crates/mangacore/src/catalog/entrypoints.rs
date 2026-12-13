// Copyright (c) 2025-2026 RtMaga (DUXGVEB). Source-available, not Open Source.
// See LICENSE and COPYRIGHT.md in the repository root for permitted uses and restrictions.

//! Catalog entry-point discovery (CAT0–CAT2): home/nav listings, `robots.txt` sitemaps &
//! crawl-delay, nested XML sitemaps, `RSS`/`Atom` feeds, and `OpenSearch` templates.

use std::collections::HashSet;
use std::sync::LazyLock;

use scraper::{Html, Selector};
use url::Url;

use crate::cms::discover_landing_catalog_candidates;
use crate::http::HttpClient;
use crate::model::CatalogEntry;
use crate::network_foundation::{RobotsDirectives, resolve_and_normalize_href, url_comparison_key};
use crate::parse::dom::clean_text;
use crate::parse::taxonomy::{discover_opensearch_link, parse_opensearch_xml};

const MAX_CHILD_SITEMAPS: usize = 8;
const MAX_SITEMAP_URLS: usize = 10_000;

static FEED_LINK_SEL: LazyLock<Selector> = LazyLock::new(|| {
    Selector::parse(
        r#"link[rel="alternate"][type*="rss" i][href], link[rel="alternate"][type*="atom" i][href], link[rel="alternate"][type*="xml" i][href]"#,
    )
    .expect("valid feed link selector")
});

/// Discovered entry points on a site origin (CAT0–CAT2).
#[derive(Debug, Clone, Default)]
pub struct CatalogEntryPoints {
    /// Listing / directory URLs discovered from home and navigation menus.
    pub listing_urls: Vec<Url>,
    /// Sitemap XML URLs discovered from `robots.txt` or default `/sitemap.xml`.
    pub sitemap_urls: Vec<Url>,
    /// RSS or Atom feed URLs discovered from HTML `<link rel="alternate">`.
    pub feed_urls: Vec<Url>,
    /// Optional `{query}` search URL template discovered via `OpenSearch` XML.
    pub opensearch_template: Option<String>,
    /// Parsed `robots.txt` directives (crawl-delay & sitemaps).
    pub robots: RobotsDirectives,
}

/// Discovers catalog entry points from home HTML, `robots.txt`, feed links, and `OpenSearch`.
pub async fn discover_catalog_entry_points(
    http: &HttpClient,
    home_url: &Url,
    home_html: &str,
) -> CatalogEntryPoints {
    let mut out = CatalogEntryPoints::default();

    let (listing_urls, feed_urls, opensearch_link) = {
        let doc = Html::parse_document(home_html);
        let listings = discover_landing_catalog_candidates(&doc, home_url);
        let feeds = discover_feed_links(&doc, home_url);
        let os_link = discover_opensearch_link(&doc, home_url);
        (listings, feeds, os_link)
    };
    out.listing_urls = listing_urls;
    out.feed_urls = feed_urls;

    let robots = http.fetch_robots_txt(home_url).await;
    for sm_url in &robots.sitemaps {
        if !out.sitemap_urls.contains(sm_url) {
            out.sitemap_urls.push(sm_url.clone());
        }
    }
    out.robots = robots;

    if out.sitemap_urls.is_empty()
        && let Ok(default_sm) = home_url.join("/sitemap.xml")
    {
        out.sitemap_urls.push(default_sm);
    }

    if let Some(os_url) = opensearch_link
        && let Ok(page) = http.fetch_html(&os_url).await
    {
        out.opensearch_template = parse_opensearch_xml(&page.html, home_url);
    }

    out
}

/// Extracts `RSS`/`Atom` `<link rel="alternate">` URLs from an HTML document.
#[must_use]
pub fn discover_feed_links(doc: &Html, base: &Url) -> Vec<Url> {
    let mut out = Vec::new();
    let mut seen = HashSet::new();
    for el in doc.select(&FEED_LINK_SEL) {
        let typ = el.value().attr("type").unwrap_or("").to_ascii_lowercase();
        if !(typ.contains("rss") || typ.contains("atom") || typ.contains("xml")) {
            continue;
        }
        if let Some(href) = el.value().attr("href")
            && let Some(u) = resolve_and_normalize_href(href, base)
            && seen.insert(url_comparison_key(&u))
        {
            out.push(u);
        }
    }
    out
}

/// Parsed single XML sitemap document (either `<sitemapindex>` child pointers or `<urlset>` URLs).
#[derive(Debug, Clone, Default)]
pub struct ParsedSitemap {
    /// Child sitemap URLs when the document is a `<sitemapindex>`.
    pub child_sitemaps: Vec<Url>,
    /// Concrete page URLs extracted from `<urlset><url><loc>`.
    pub urls: Vec<Url>,
}

/// Parses a sitemap XML or sitemap-index XML document using `quick-xml`.
#[must_use]
pub fn parse_sitemap_xml(xml: &str, base: &Url) -> ParsedSitemap {
    let mut out = ParsedSitemap::default();
    let mut reader = quick_xml::Reader::from_str(xml);
    reader.config_mut().trim_text(true);
    let mut buf = Vec::new();
    let mut in_sitemap = false;
    let mut in_url = false;
    let mut in_loc = false;
    let mut seen = HashSet::new();

    loop {
        match reader.read_event_into(&mut buf) {
            Ok(quick_xml::events::Event::Start(e)) => {
                let name = String::from_utf8_lossy(e.name().as_ref()).to_ascii_lowercase();
                if name.ends_with("sitemap") && !name.ends_with("sitemapindex") {
                    in_sitemap = true;
                } else if name.ends_with("url") && !name.ends_with("urlset") {
                    in_url = true;
                } else if name.ends_with("loc") {
                    in_loc = true;
                }
            }
            Ok(quick_xml::events::Event::Text(t)) if in_loc => {
                if let Ok(text) = t.decode()
                    && let Some(u) = resolve_and_normalize_href(text.trim(), base)
                    && seen.insert(url_comparison_key(&u))
                {
                    if in_sitemap {
                        out.child_sitemaps.push(u);
                    } else if in_url || out.child_sitemaps.is_empty() {
                        out.urls.push(u);
                        if out.urls.len() >= MAX_SITEMAP_URLS {
                            break;
                        }
                    }
                }
            }
            Ok(quick_xml::events::Event::End(e)) => {
                let name = String::from_utf8_lossy(e.name().as_ref()).to_ascii_lowercase();
                if name.ends_with("loc") {
                    in_loc = false;
                } else if name.ends_with("sitemap") && !name.ends_with("sitemapindex") {
                    in_sitemap = false;
                } else if name.ends_with("url") && !name.ends_with("urlset") {
                    in_url = false;
                }
            }
            Ok(quick_xml::events::Event::Eof) | Err(_) => break,
            _ => {}
        }
        buf.clear();
    }
    out
}

/// Fetches a sitemap URL and expands up to one nested `<sitemapindex>` level (bounded by
/// `MAX_CHILD_SITEMAPS` and `MAX_SITEMAP_URLS` to protect mobile RAM).
pub async fn fetch_sitemap_series_urls(
    http: &HttpClient,
    sitemap_url: &Url,
    base: &Url,
) -> Vec<Url> {
    let Ok(root_page) = http.fetch_html(sitemap_url).await else {
        return Vec::new();
    };
    let parsed = parse_sitemap_xml(&root_page.html, base);
    let mut all_urls = Vec::new();
    let mut seen = HashSet::new();

    for u in parsed.urls {
        if looks_like_series_sitemap_url(&u) && seen.insert(url_comparison_key(&u)) {
            all_urls.push(u);
        }
    }

    for child in parsed.child_sitemaps.into_iter().take(MAX_CHILD_SITEMAPS) {
        if all_urls.len() >= MAX_SITEMAP_URLS {
            break;
        }
        let Ok(child_page) = http.fetch_html(&child).await else {
            continue;
        };
        let child_parsed = parse_sitemap_xml(&child_page.html, base);
        for u in child_parsed.urls {
            if looks_like_series_sitemap_url(&u) && seen.insert(url_comparison_key(&u)) {
                all_urls.push(u);
                if all_urls.len() >= MAX_SITEMAP_URLS {
                    break;
                }
            }
        }
    }

    all_urls
}

fn looks_like_series_sitemap_url(url: &Url) -> bool {
    let path = url.path().to_ascii_lowercase();
    if path == "/" || path.is_empty() {
        return false;
    }
    if path.contains("/chapter-")
        || path.contains("/chap-")
        || path.contains("/ch-")
        || path.contains("/tag/")
        || path.contains("/genre/")
        || path.contains("/author/")
        || path.contains("/page/")
    {
        return false;
    }
    let has_asset_ext = std::path::Path::new(&path).extension().is_some_and(|ext| {
        ext.eq_ignore_ascii_case("xml")
            || ext.eq_ignore_ascii_case("jpg")
            || ext.eq_ignore_ascii_case("png")
    });
    if has_asset_ext {
        return false;
    }
    path.split('/').filter(|s| !s.is_empty()).count() >= 2
}

/// Parses an `RSS 2.0` or `Atom` XML feed into [`CatalogEntry`] items using `quick-xml`.
#[must_use]
pub fn parse_rss_or_atom_feed(xml: &str, base: &Url) -> Vec<CatalogEntry> {
    let mut entries = Vec::new();
    let mut seen = HashSet::new();
    let mut reader = quick_xml::Reader::from_str(xml);
    reader.config_mut().trim_text(true);
    let mut buf = Vec::new();

    let mut in_item = false;
    let mut current_tag = String::new();
    let mut title = String::new();
    let mut link: Option<Url> = None;
    let mut updated: Option<String> = None;

    let flush_item = |title: &mut String,
                      link: &mut Option<Url>,
                      updated: &mut Option<String>,
                      seen: &mut HashSet<String>,
                      entries: &mut Vec<CatalogEntry>| {
        if let Some(url) = link.take() {
            let clean_t = clean_text(title);
            if !clean_t.is_empty() && seen.insert(url_comparison_key(&url)) {
                entries.push(CatalogEntry {
                    url,
                    title: clean_t,
                    alt_titles: Vec::new(),
                    cover: None,
                    latest_chapter: None,
                    status: None,
                    genres: Vec::new(),
                    source_id: None,
                    chapter_count: None,
                    updated_at: updated.take(),
                });
            }
        }
        title.clear();
        *updated = None;
    };

    loop {
        match reader.read_event_into(&mut buf) {
            Ok(quick_xml::events::Event::Start(e)) => {
                let name = String::from_utf8_lossy(e.name().as_ref()).to_ascii_lowercase();
                if name.ends_with("item") || name.ends_with("entry") {
                    in_item = true;
                    title.clear();
                    link = None;
                    updated = None;
                } else if in_item {
                    if name.ends_with("link") {
                        for attr in e.attributes().flatten() {
                            if attr.key.as_ref().eq_ignore_ascii_case(b"href")
                                && let Ok(v) = attr.unescape_value()
                                && let Some(u) = resolve_and_normalize_href(v.trim(), base)
                            {
                                link = Some(u);
                            }
                        }
                    }
                    current_tag = name;
                }
            }
            Ok(quick_xml::events::Event::Empty(e)) if in_item => {
                let name = String::from_utf8_lossy(e.name().as_ref()).to_ascii_lowercase();
                if name.ends_with("link") {
                    for attr in e.attributes().flatten() {
                        if attr.key.as_ref().eq_ignore_ascii_case(b"href")
                            && let Ok(v) = attr.unescape_value()
                            && let Some(u) = resolve_and_normalize_href(v.trim(), base)
                        {
                            link = Some(u);
                        }
                    }
                }
            }
            Ok(quick_xml::events::Event::Text(t)) if in_item => {
                if let Ok(text) = t.decode() {
                    let s = text.trim();
                    if current_tag.ends_with("title") {
                        title.push_str(s);
                    } else if current_tag.ends_with("link") && link.is_none() {
                        link = resolve_and_normalize_href(s, base);
                    } else if current_tag.ends_with("pubdate")
                        || current_tag.ends_with("updated")
                        || current_tag.ends_with("published")
                    {
                        updated = Some(s.to_owned());
                    }
                }
            }
            Ok(quick_xml::events::Event::End(e)) => {
                let name = String::from_utf8_lossy(e.name().as_ref()).to_ascii_lowercase();
                if name.ends_with("item") || name.ends_with("entry") {
                    flush_item(&mut title, &mut link, &mut updated, &mut seen, &mut entries);
                    in_item = false;
                }
                current_tag.clear();
            }
            Ok(quick_xml::events::Event::Eof) | Err(_) => break,
            _ => {}
        }
        buf.clear();
    }

    entries
}
