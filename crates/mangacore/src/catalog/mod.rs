// Copyright (c) 2025-2026 RtMaga (DUXGVEB). Source-available, not Open Source.
// See LICENSE and COPYRIGHT.md in the repository root for permitted uses and restrictions.

pub mod entrypoints;
pub mod parser;

use std::collections::{BTreeMap, HashMap, HashSet};
use std::sync::LazyLock;

use regex::Regex;
use scraper::{ElementRef, Html, Selector};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use url::Url;

use crate::error::ScrapeError;
use crate::http::HttpClient;
use crate::model::CatalogEntry;
use crate::network_foundation::{resolve_and_normalize_href, url_comparison_key};
use crate::parse::dom::{
    clean_text, image_candidates, is_ignored_image_url, is_inside_chrome, url_pattern_key,
};
use crate::parse::pagination::{apply_page_to_template, extract_universal_pagination};
use crate::parse::taxonomy::TaxonomyTemplate;

pub use entrypoints::{
    CatalogEntryPoints, ParsedSitemap, discover_catalog_entry_points, discover_feed_links,
    fetch_sitemap_series_urls, parse_rss_or_atom_feed, parse_sitemap_xml,
};

static LINK_SEL: LazyLock<Selector> =
    LazyLock::new(|| Selector::parse("a[href]").expect("valid anchor selector"));
static IMG_SEL: LazyLock<Selector> =
    LazyLock::new(|| Selector::parse("img").expect("valid img selector"));
static HEADING_SEL: LazyLock<Selector> = LazyLock::new(|| {
    Selector::parse("h1, h2, h3, h4, h5, .title, .tt, .post-title, figcaption")
        .expect("valid heading selector")
});
static DECLARED_TOTAL_RE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?i)(?:total|showing|results?|series|titles?|comics?|manga)\s*[:：#]?\s*(\d{2,6})")
        .expect("valid declared total regex")
});

const WIDGET_JUNK_TOKENS: &[&str] = &[
    "sidebar",
    "widget",
    "related",
    "popular-sidebar",
    "trending-sidebar",
    "footer",
    "comment",
    "sponsor",
    "advert",
    "promo",
];

pub const SF8_COMPLETENESS_THRESHOLD: f64 = 0.80;

#[derive(Debug, Clone, Default)]
pub struct CardExtractionReport {
    pub entries: Vec<CatalogEntry>,
    pub completeness_ratio: f64,
    pub winning_group_key: String,
    pub stepped_up_parent: bool,
    pub stage_counts: BTreeMap<String, usize>,
}

#[must_use]
#[expect(
    clippy::too_many_lines,
    reason = "executes SF1-SF9 candidate grouping, SF8 parent retry, and scoring in one pass"
)]
pub fn extract_catalog_cards_sf(doc: &Html, base: &Url) -> CardExtractionReport {
    let mut stage_counts = BTreeMap::new();
    let host = base.host_str().unwrap_or("").to_ascii_lowercase();

    let mut groups: HashMap<String, Vec<ElementRef<'_>>> = HashMap::new();
    let mut seen_node_ids = HashSet::new();

    for link in doc.select(&LINK_SEL) {
        let Some(href) = link.value().attr("href") else {
            continue;
        };
        let Some(u) = resolve_and_normalize_href(href, base) else {
            continue;
        };
        if !u.host_str().is_some_and(|h| h.eq_ignore_ascii_case(&host)) {
            continue;
        }
        if is_inside_chrome(link) {
            continue;
        }

        let mut cur = link.parent().and_then(ElementRef::wrap);
        for _ in 0..3 {
            let Some(container) = cur else {
                break;
            };
            let tag = container.value().name();
            if matches!(
                tag,
                "body" | "html" | "main" | "section" | "ul" | "ol" | "table"
            ) {
                break;
            }
            let zone_prefix = if is_inside_widget_or_sidebar(container) {
                "widget:"
            } else {
                "main:"
            };
            let group_key = structural_group_key(container, zone_prefix);
            let node_key = (group_key.clone(), container.id());
            if seen_node_ids.insert(node_key) {
                groups.entry(group_key).or_default().push(container);
            }
            cur = container.parent().and_then(ElementRef::wrap);
        }
    }
    stage_counts.insert("sf1_groups".to_owned(), groups.len());

    let mut best: Option<(f64, String, Vec<CatalogEntry>, f64, bool)> = None;

    for (group_key, nodes) in groups {
        if nodes.len() < 2 {
            continue;
        }
        let in_widget = group_key.starts_with("widget:");
        let (mut entries, mut completeness) = extract_entries_from_nodes(&nodes, base, &host);
        let mut stepped_up = false;

        if completeness < SF8_COMPLETENESS_THRESHOLD {
            let mut parent_nodes = Vec::new();
            let mut seen_parents = HashSet::new();
            for &node in &nodes {
                if let Some(p) = node.parent().and_then(ElementRef::wrap) {
                    let ptag = p.value().name();
                    if !matches!(ptag, "body" | "html" | "main" | "ul" | "ol")
                        && seen_parents.insert(p.id())
                    {
                        parent_nodes.push(p);
                    }
                }
            }
            if parent_nodes.len() >= 2 {
                let (p_entries, p_comp) = extract_entries_from_nodes(&parent_nodes, base, &host);
                if p_entries.len() >= 2 && p_comp > completeness {
                    entries = p_entries;
                    completeness = p_comp;
                    stepped_up = true;
                }
            }
        }

        if entries.is_empty() {
            continue;
        }

        let count_f = f64::from(u32::try_from(entries.len()).unwrap_or(u32::MAX));
        let cover_count = entries.iter().filter(|e| e.cover.is_some()).count();
        let cover_ratio = f64::from(u32::try_from(cover_count).unwrap_or(0)) / count_f.max(1.0);
        let widget_penalty = if in_widget { 0.25 } else { 1.0 };
        let score = (count_f.ln_1p() * 10.0)
            * (0.35 + completeness * 0.45 + cover_ratio * 0.20)
            * widget_penalty;

        let is_better = best.as_ref().is_none_or(|b| score > b.0);
        if is_better {
            best = Some((score, group_key, entries, completeness, stepped_up));
        }
    }

    if let Some((_, winning_group_key, entries, completeness_ratio, stepped_up_parent)) = best {
        stage_counts.insert("sf9_final_cards".to_owned(), entries.len());
        CardExtractionReport {
            entries,
            completeness_ratio,
            winning_group_key,
            stepped_up_parent,
            stage_counts,
        }
    } else {
        CardExtractionReport {
            stage_counts,
            ..CardExtractionReport::default()
        }
    }
}

fn structural_group_key(el: ElementRef<'_>, zone_prefix: &str) -> String {
    let tag = el.value().name();
    let cls = el
        .value()
        .attr("class")
        .unwrap_or("")
        .split_whitespace()
        .take(2)
        .collect::<Vec<_>>()
        .join(".");
    let parent_sig = el
        .parent()
        .and_then(ElementRef::wrap)
        .map_or("root", |p| p.value().name());
    format!("{zone_prefix}{parent_sig}>{tag}.{cls}")
}

fn is_inside_widget_or_sidebar(el: ElementRef<'_>) -> bool {
    let mut cur = Some(el);
    while let Some(node) = cur {
        let tag = node.value().name();
        if matches!(tag, "aside" | "footer" | "nav" | "header") {
            return true;
        }
        let cls = node.value().attr("class").unwrap_or("");
        let id = node.value().attr("id").unwrap_or("");
        if !cls.is_empty() || !id.is_empty() {
            let cls_low = cls.to_ascii_lowercase();
            let id_low = id.to_ascii_lowercase();
            if WIDGET_JUNK_TOKENS
                .iter()
                .any(|tok| cls_low.contains(tok) || id_low.contains(tok))
            {
                return true;
            }
        }
        cur = node.parent().and_then(ElementRef::wrap);
    }
    false
}

fn extract_entries_from_nodes(
    nodes: &[ElementRef<'_>],
    base: &Url,
    host: &str,
) -> (Vec<CatalogEntry>, f64) {
    let mut raw_entries: Vec<(CatalogEntry, String, bool)> = Vec::new();
    let mut seen_keys = HashSet::new();
    let mut shape_counts: HashMap<String, usize> = HashMap::new();

    for &card in nodes {
        let Some(link) = card.select(&LINK_SEL).next() else {
            continue;
        };
        let Some(href) = link.value().attr("href") else {
            continue;
        };
        let Some(url) = resolve_and_normalize_href(href, base) else {
            continue;
        };
        if !url.host_str().is_some_and(|h| h.eq_ignore_ascii_case(host)) {
            continue;
        }
        let cmp_key = url_comparison_key(&url);
        if !seen_keys.insert(cmp_key) {
            continue;
        }

        let title = card
            .select(&HEADING_SEL)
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
                let t = clean_text(&link.text().collect::<String>());
                if t.is_empty() { None } else { Some(t) }
            });

        let cover = card
            .select(&IMG_SEL)
            .next()
            .and_then(|img| image_candidates(img, base).into_iter().next())
            .filter(|u| !is_ignored_image_url(u));

        let has_all_three = title.is_some() && cover.is_some();
        let Some(title_str) = title else {
            continue;
        };

        let shape = url_pattern_key(&url);
        *shape_counts.entry(shape.clone()).or_insert(0) += 1;

        raw_entries.push((
            CatalogEntry {
                url,
                title: title_str,
                alt_titles: Vec::new(),
                cover,
                latest_chapter: None,
                status: None,
                genres: Vec::new(),
                source_id: None,
                chapter_count: None,
                updated_at: None,
            },
            shape,
            has_all_three,
        ));
    }

    if raw_entries.is_empty() {
        return (Vec::new(), 0.0);
    }

    let dominant_shape = shape_counts
        .into_iter()
        .max_by_key(|(_, c)| *c)
        .map(|(k, _)| k)
        .unwrap_or_default();

    let total = raw_entries.len();
    let complete_and_coherent = raw_entries
        .iter()
        .filter(|(_, shape, has_all)| *has_all && *shape == dominant_shape)
        .count();
    let completeness = f64::from(u32::try_from(complete_and_coherent).unwrap_or(0))
        / f64::from(u32::try_from(total).unwrap_or(1));

    let entries = raw_entries.into_iter().map(|(e, _, _)| e).collect();
    (entries, completeness)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
#[non_exhaustive]
pub enum PaginationStopReason {
    EndOfPages,
    HighOverlapLoop,
    LowYieldExhausted,
    MaxPagesReached,
    FetchError,
}

#[derive(Debug, Clone)]
pub struct CatalogWalkResult {
    pub entries: Vec<CatalogEntry>,
    pub pages_fetched: usize,
    pub avg_completeness: f64,
    pub stop_reason: PaginationStopReason,
}

#[expect(
    clippy::too_many_lines,
    reason = "executes cohesive UP8 HTML pagination walk with template induction, overlap loop guard, and low-yield guard"
)]
pub async fn walk_html_catalog_up8(
    http: &HttpClient,
    first_page_url: &Url,
    max_pages: usize,
) -> Result<CatalogWalkResult, ScrapeError> {
    let first = http.fetch_html(first_page_url).await?;
    let (
        mut all_entries,
        mut seen_keys,
        mut prev_page_keys,
        mut comp_sum,
        mut next_url,
        template,
        total_pages,
    ) = {
        let doc = Html::parse_document(&first.html);
        let sf = extract_catalog_cards_sf(&doc, &first.final_url);
        let pag = extract_universal_pagination(
            &doc,
            &first.final_url,
            &first.final_url,
            !sf.entries.is_empty(),
        );
        let mut seen = HashSet::new();
        let mut page_keys = HashSet::new();
        for e in &sf.entries {
            let k = url_comparison_key(&e.url);
            seen.insert(k.clone());
            page_keys.insert(k);
        }
        (
            sf.entries,
            seen,
            page_keys,
            sf.completeness_ratio,
            pag.next_url,
            pag.page_url_template,
            pag.total_pages,
        )
    };

    let mut pages_fetched = 1_usize;
    let mut current_page = 1_u32;
    let mut low_yield_streak = 0_u32;
    let mut stop_reason = PaginationStopReason::EndOfPages;
    let cap = max_pages.clamp(1, 100);

    while pages_fetched < cap {
        let target_url = if let Some(u) = next_url.take() {
            u
        } else if let Some(ref tpl) = template {
            let next_num = current_page.saturating_add(1);
            if total_pages.is_some_and(|tot| next_num > tot) {
                stop_reason = PaginationStopReason::EndOfPages;
                break;
            }
            let Some(u) = apply_page_to_template(tpl, next_num) else {
                stop_reason = PaginationStopReason::EndOfPages;
                break;
            };
            u
        } else {
            stop_reason = PaginationStopReason::EndOfPages;
            break;
        };

        let Ok(page) = http.fetch_html(&target_url).await else {
            stop_reason = PaginationStopReason::FetchError;
            break;
        };
        pages_fetched += 1;
        current_page = current_page.saturating_add(1);

        let (sf, discovered_next) = {
            let doc = Html::parse_document(&page.html);
            let sf = extract_catalog_cards_sf(&doc, &page.final_url);
            let pag = extract_universal_pagination(
                &doc,
                &page.final_url,
                &page.final_url,
                !sf.entries.is_empty(),
            );
            (sf, pag.next_url)
        };
        comp_sum += sf.completeness_ratio;

        if sf.entries.is_empty() {
            stop_reason = PaginationStopReason::EndOfPages;
            break;
        }

        let cur_keys: HashSet<String> = sf
            .entries
            .iter()
            .map(|e| url_comparison_key(&e.url))
            .collect();
        let overlap_count = cur_keys.intersection(&prev_page_keys).count();
        let overlap_ratio = f64::from(u32::try_from(overlap_count).unwrap_or(0))
            / f64::from(u32::try_from(cur_keys.len().max(1)).unwrap_or(1));

        if overlap_ratio > 0.90 {
            stop_reason = PaginationStopReason::HighOverlapLoop;
            break;
        }

        let mut added = 0_usize;
        for entry in sf.entries {
            let key = url_comparison_key(&entry.url);
            if seen_keys.insert(key) {
                all_entries.push(entry);
                added += 1;
            }
        }
        prev_page_keys = cur_keys;

        if added < 2 {
            low_yield_streak += 1;
            if low_yield_streak >= 3 {
                stop_reason = PaginationStopReason::LowYieldExhausted;
                break;
            }
        } else {
            low_yield_streak = 0;
        }

        if let Some(nxt) = discovered_next
            && url_comparison_key(&nxt) != url_comparison_key(&page.final_url)
        {
            next_url = Some(nxt);
        }

        if pages_fetched >= cap {
            stop_reason = PaginationStopReason::MaxPagesReached;
        }
    }

    let avg_completeness = comp_sum / f64::from(u32::try_from(pages_fetched).unwrap_or(1));
    Ok(CatalogWalkResult {
        entries: all_entries,
        pages_fetched,
        avg_completeness,
        stop_reason,
    })
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
#[non_exhaustive]
pub enum CatalogApiMode {
    Offset { limit: usize },
    Cursor { next_cursor_pointer: String },
}

#[derive(Debug, Clone)]
pub struct CatalogApiWalkConfig {
    pub url_template: String,
    pub mode: CatalogApiMode,
    pub items_pointer: String,
    pub url_field: String,
    pub title_field: String,
    pub cover_field: Option<String>,
}

#[expect(
    clippy::too_many_lines,
    reason = "executes cohesive UP8 JSON API pagination walk across Offset and Cursor modes with overlap and loop guards"
)]
pub async fn walk_json_catalog_api_up8(
    http: &HttpClient,
    cfg: &CatalogApiWalkConfig,
    base: &Url,
    max_pages: usize,
) -> Result<CatalogWalkResult, ScrapeError> {
    let mut entries = Vec::new();
    let mut seen = HashSet::new();
    let mut prev_keys = HashSet::new();
    let mut offset = 0_usize;
    let mut cursor = String::new();
    let mut pages_fetched = 0_usize;
    let mut low_yield = 0_u32;
    let mut stop_reason = PaginationStopReason::EndOfPages;

    for iter in 0..max_pages.clamp(1, 100) {
        let rendered = match &cfg.mode {
            CatalogApiMode::Offset { limit } => cfg
                .url_template
                .replace("{offset}", &offset.to_string())
                .replace("{limit}", &limit.to_string()),
            CatalogApiMode::Cursor { .. } => cfg.url_template.replace("{cursor}", &cursor),
        };
        let req_url = Url::parse(&rendered)
            .or_else(|_| base.join(&rendered))
            .map_err(|e| ScrapeError::InvalidUrl(e.to_string()))?;

        let page = match http.fetch_html(&req_url).await {
            Ok(p) => p,
            Err(err) if iter == 0 => return Err(err),
            Err(_) => {
                stop_reason = PaginationStopReason::FetchError;
                break;
            }
        };
        pages_fetched += 1;

        let val: Value = match serde_json::from_str(&page.html) {
            Ok(v) => v,
            Err(_) if iter == 0 => {
                return Err(ScrapeError::NotRecognized {
                    url: req_url,
                    reason: "catalog API returned non-JSON body",
                });
            }
            Err(_) => {
                stop_reason = PaginationStopReason::FetchError;
                break;
            }
        };

        let Some(items) = val.pointer(&cfg.items_pointer).and_then(Value::as_array) else {
            break;
        };
        if items.is_empty() {
            break;
        }

        let mut page_keys = HashSet::new();
        let mut added = 0_usize;
        for item in items {
            let Some(raw_url) = item.get(&cfg.url_field).and_then(Value::as_str) else {
                continue;
            };
            let Some(url) = resolve_and_normalize_href(raw_url, base) else {
                continue;
            };
            let title = item
                .get(&cfg.title_field)
                .and_then(Value::as_str)
                .map(clean_text)
                .filter(|s| !s.is_empty())
                .unwrap_or_else(|| url.path().to_owned());
            let cover = cfg
                .cover_field
                .as_deref()
                .and_then(|f| item.get(f).and_then(Value::as_str))
                .and_then(|c| resolve_and_normalize_href(c, base));
            let key = url_comparison_key(&url);
            page_keys.insert(key.clone());
            if seen.insert(key) {
                entries.push(CatalogEntry {
                    url,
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
                added += 1;
            }
        }

        if iter > 0 {
            let overlap = page_keys.intersection(&prev_keys).count();
            let ratio = f64::from(u32::try_from(overlap).unwrap_or(0))
                / f64::from(u32::try_from(page_keys.len().max(1)).unwrap_or(1));
            if ratio > 0.90 {
                stop_reason = PaginationStopReason::HighOverlapLoop;
                break;
            }
        }
        prev_keys = page_keys;

        if added < 2 {
            low_yield += 1;
            if low_yield >= 3 {
                stop_reason = PaginationStopReason::LowYieldExhausted;
                break;
            }
        } else {
            low_yield = 0;
        }

        match &cfg.mode {
            CatalogApiMode::Offset { limit } => {
                offset = offset.saturating_add(*limit);
            }
            CatalogApiMode::Cursor {
                next_cursor_pointer,
            } => {
                let next_c = val
                    .pointer(next_cursor_pointer)
                    .and_then(Value::as_str)
                    .map(str::trim)
                    .filter(|s| !s.is_empty());
                if let Some(nc) = next_c {
                    if nc == cursor {
                        stop_reason = PaginationStopReason::HighOverlapLoop;
                        break;
                    }
                    cursor = nc.to_owned();
                } else {
                    stop_reason = PaginationStopReason::EndOfPages;
                    break;
                }
            }
        }
    }

    Ok(CatalogWalkResult {
        entries,
        pages_fetched,
        avg_completeness: 1.0,
        stop_reason,
    })
}

#[derive(Debug, Clone, Default)]
pub struct CatalogCoverageReport {
    pub unique_series: usize,
    pub sitemap_series: usize,
    pub declared_total: Option<usize>,
    pub coverage_ratio: f64,
    pub suspected_incomplete: bool,
    pub sources_used: Vec<String>,
}

#[must_use]
pub fn union_catalog_coverage(
    listing_entries: &[CatalogEntry],
    taxonomy_entries: &[CatalogEntry],
    feed_entries: &[CatalogEntry],
    sitemap_urls: &[Url],
    declared_total: Option<usize>,
) -> (Vec<CatalogEntry>, CatalogCoverageReport) {
    let mut by_key: HashMap<String, CatalogEntry> = HashMap::new();
    let mut order = Vec::new();
    let mut sources_used = Vec::new();

    let mut insert_entry = |entry: &CatalogEntry| {
        let key = url_comparison_key(&entry.url);
        if let Some(existing) = by_key.get_mut(&key) {
            if existing.cover.is_none() && entry.cover.is_some() {
                existing.cover.clone_from(&entry.cover);
            }
            for g in &entry.genres {
                if !existing.genres.contains(g) {
                    existing.genres.push(g.clone());
                }
            }
        } else {
            order.push(key.clone());
            by_key.insert(key, entry.clone());
        }
    };

    if !listing_entries.is_empty() {
        sources_used.push("listing".to_owned());
        for e in listing_entries {
            insert_entry(e);
        }
    }
    if !taxonomy_entries.is_empty() {
        sources_used.push("taxonomy".to_owned());
        for e in taxonomy_entries {
            insert_entry(e);
        }
    }
    if !feed_entries.is_empty() {
        sources_used.push("feed".to_owned());
        for e in feed_entries {
            insert_entry(e);
        }
    }
    if !sitemap_urls.is_empty() {
        sources_used.push("sitemap".to_owned());
        for u in sitemap_urls {
            let key = url_comparison_key(u);
            if let std::collections::hash_map::Entry::Vacant(slot) = by_key.entry(key.clone()) {
                let fallback_title = u
                    .path_segments()
                    .and_then(|mut it| it.rfind(|s| !s.is_empty()))
                    .unwrap_or("series")
                    .replace(['-', '_'], " ");
                order.push(key);
                slot.insert(CatalogEntry {
                    url: u.clone(),
                    title: fallback_title,
                    alt_titles: Vec::new(),
                    cover: None,
                    latest_chapter: None,
                    status: None,
                    genres: Vec::new(),
                    source_id: None,
                    chapter_count: None,
                    updated_at: None,
                });
            }
        }
    }

    let merged: Vec<CatalogEntry> = order
        .into_iter()
        .filter_map(|k| by_key.remove(&k))
        .collect();
    let unique_series = merged.len();
    let expected = declared_total
        .unwrap_or(0)
        .max(sitemap_urls.len())
        .max(unique_series);
    let coverage_ratio = if expected == 0 {
        1.0
    } else {
        (f64::from(u32::try_from(unique_series).unwrap_or(u32::MAX))
            / f64::from(u32::try_from(expected).unwrap_or(1)))
        .min(1.0)
    };
    let suspected_incomplete = expected > 0 && coverage_ratio < 0.95;

    let report = CatalogCoverageReport {
        unique_series,
        sitemap_series: sitemap_urls.len(),
        declared_total,
        coverage_ratio,
        suspected_incomplete,
        sources_used,
    };

    (merged, report)
}

#[must_use]
pub fn infer_declared_catalog_total(doc: &Html) -> Option<usize> {
    let sample: String = doc
        .root_element()
        .text()
        .take(150)
        .collect::<Vec<_>>()
        .join(" ");
    DECLARED_TOTAL_RE
        .captures(&sample)
        .and_then(|c| c.get(1))
        .and_then(|m| m.as_str().parse::<usize>().ok())
        .filter(|&n| (5..=1_000_000).contains(&n))
}

#[derive(Debug, Clone, Default)]
pub struct CatalogMap {
    pub domain: String,
    pub listing_urls: Vec<String>,
    pub pagination_template: Option<String>,
    pub taxonomy_templates: Vec<TaxonomyTemplate>,
    pub search_template: Option<String>,
    pub card_group_hint: Option<String>,
    pub effective_filter_params: Vec<String>,
    pub updated_at: i64,
}

#[derive(Serialize, Deserialize)]
struct CatalogMapWire {
    domain: String,
    listing_urls: Vec<String>,
    pagination_template: Option<String>,
    taxonomy_templates: Vec<TaxonomyTemplate>,
    search_template: Option<String>,
    card_group_hint: Option<String>,
    effective_filter_params: Vec<String>,
    updated_at: i64,
}

impl CatalogMap {
    pub fn to_storage_bytes(&self) -> Result<Vec<u8>, String> {
        let wire = CatalogMapWire {
            domain: self.domain.clone(),
            listing_urls: self.listing_urls.clone(),
            pagination_template: self.pagination_template.clone(),
            taxonomy_templates: self.taxonomy_templates.clone(),
            search_template: self.search_template.clone(),
            card_group_hint: self.card_group_hint.clone(),
            effective_filter_params: self.effective_filter_params.clone(),
            updated_at: self.updated_at,
        };
        serde_json::to_vec(&wire).map_err(|e| e.to_string())
    }

    pub fn from_storage_bytes(bytes: &[u8]) -> Result<Self, String> {
        let wire: CatalogMapWire = serde_json::from_slice(bytes).map_err(|e| e.to_string())?;
        Ok(Self {
            domain: wire.domain,
            listing_urls: wire.listing_urls,
            pagination_template: wire.pagination_template,
            taxonomy_templates: wire.taxonomy_templates,
            search_template: wire.search_template,
            card_group_hint: wire.card_group_hint,
            effective_filter_params: wire.effective_filter_params,
            updated_at: wire.updated_at,
        })
    }
}
