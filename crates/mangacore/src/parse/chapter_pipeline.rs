// Copyright (c) 2025-2026 RtMaga (DUXGVEB). Source-available, not Open Source.
// See LICENSE and COPYRIGHT.md in the repository root for permitted uses and restrictions.

//! Structured Chapter Acquisition Pipeline implementing workflow Part 10 (CF1–CF14, CHP2–CHP7,
//! UP9 API candidate discovery, multi-version grouping 10.4, and incremental diff refresh 10.5).

use std::collections::{BTreeMap, HashMap, HashSet};
use std::sync::LazyLock;

use base64::Engine as _;
use base64::engine::general_purpose::STANDARD;
use regex::Regex;
use scraper::{ElementRef, Html, Selector};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use url::Url;

use crate::error::ScrapeError;
use crate::http::HttpClient;
use crate::model::{ChapterAccessState, ChapterRef};
use crate::network_foundation::{resolve_and_normalize_href, url_comparison_key};
use crate::parse::chapters::{extract_chapter_number, format_chapter_num};
use crate::parse::dates::parse_chapter_date_unix;
use crate::parse::dom::{clean_text, is_inside_chrome, url_pattern_key};

static LINK_SEL: LazyLock<Selector> =
    LazyLock::new(|| Selector::parse("a[href]").expect("valid anchor selector"));
static SHOW_MORE_SEL: LazyLock<Selector> = LazyLock::new(|| {
    Selector::parse(
        "button, a.show-more, a.load-more, .chapter-load-more, [data-load-more], .pagination, .pager, .pagination a",
    )
    .expect("valid show-more selector")
});
static SCRIPT_SEL: LazyLock<Selector> =
    LazyLock::new(|| Selector::parse("script").expect("valid script selector"));

static EXPECTED_TOTAL_RE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?i)(?:total|all|latest|chapters?|chương|話数|共|全)\s*[:：#]?\s*(\d{2,5})")
        .expect("valid expected total regex")
});

static EXTRA_LABEL_RE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?i)\b(?:prologue|epilogue|oneshot|one-shot|omake|extra|special|bonus|interlude|ngoại truyện|phụ lục|番外|特別|特別編|プロローグ|외전|특별편)\b")
        .expect("valid extra label regex")
});

static LOCKED_MARKER_RE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?i)(?:\blocked\b|\bvip\b|\bcoin\b|\bpaid\b|\bpremium\b|\bkhóa\b|有料|コイン|先読み|유료|잠금)")
        .expect("valid locked marker regex")
});

static WAIT_FREE_MARKER_RE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?i)(?:wait[\s\-]*free|待てば無料|待つと無料|기다리면\s*무료|chờ\s*miễn\s*phí)")
        .expect("valid wait-free marker regex")
});

static BASE64_CHUNK_RE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r#"atob\(\s*['"]([A-Za-z0-9+/=]{24,})['"]\s*\)"#).expect("valid atob regex")
});

static API_URL_CANDIDATE_RE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r#"['"]((?:https?://[^'"\s]+|/[a-zA-Z0-9_\-./]+)(?:chapter|chap|episode|ep|list|feed|api)[^'"\s]{0,180})['"]"#)
        .expect("valid api candidate regex")
});

/// Junk container tokens rejected during CF4 (sidebar, related, latest, footer, ads).
const JUNK_ZONE_TOKENS: &[&str] = &[
    "sidebar",
    "side-bar",
    "related",
    "recommend",
    "popular",
    "trending",
    "hot-manga",
    "latest-update",
    "latest-manga",
    "recent-manga",
    "similar",
    "you-may-like",
    "footer",
    "comment",
    "disqus",
    "advert",
    "sponsor",
    "widget",
    "ranking",
    "top-series",
];

/// Detected natural sort order of chapters on the source page (CF8).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
#[non_exhaustive]
pub enum ChapterOrderDirection {
    /// Chapters appeared oldest-to-newest on page.
    Ascending,
    /// Chapters appeared newest-to-oldest on page (normalized to ascending output).
    Descending,
    /// Too few numbered chapters to determine direction reliably.
    #[default]
    Unknown,
}

/// Quality & completeness metadata produced alongside an extracted chapter list (CF9–CF10).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct ChapterListQuality {
    /// Missing integer chapter numbers detected between min and max chapter.
    pub gaps: Vec<u32>,
    /// Expected total chapter count inferred from page metadata or latest chapter number.
    pub expected_total: Option<usize>,
    /// `true` when CF10 detects likely truncation (round multiples + load-more/pager or count < expected).
    pub truncated: bool,
    /// `true` when UI should display a non-blocking "list may be incomplete" indicator.
    pub possibly_incomplete: bool,
    /// Detected original DOM order before ascending normalization (CF8).
    pub order_detected: ChapterOrderDirection,
    /// Neutral winning layer identifier (e.g. `"chp1_html"`, `"chp5_paged_api"`).
    pub layer: String,
}

/// Individual release/scanlation variant for a chapter sharing the same chapter number (10.4).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ChapterVersionRef {
    /// Unique canonical URL for this version.
    pub url: Url,
    /// Human-readable label (group name, language, or title variant).
    pub label: String,
    /// Optional scanlation group / publisher tag.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub group: Option<String>,
    /// Optional ISO language tag (`"en"`, `"vi"`, `"ja"`, etc.).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub language: Option<String>,
    /// Optional parsed release timestamp (Unix seconds).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub published_at: Option<i64>,
}

/// Group of alternative versions sharing the same chapter key (10.4).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ChapterVersionGroup {
    /// Normalized chapter number key (e.g. `"12"` or `"12.5"`).
    pub chapter_key: String,
    /// Distinct versions available for this chapter.
    pub versions: Vec<ChapterVersionRef>,
}

/// Full output from the CF1–CF14 chapter extraction pipeline.
#[derive(Debug, Clone)]
pub struct ChapterPipelineOutput {
    /// Ordered, deduplicated, series-scoped chapter list (ascending).
    pub chapters: Vec<ChapterRef>,
    /// Alternative scanlation/language versions for chapters with > 1 variant (10.4).
    pub version_groups: Vec<ChapterVersionGroup>,
    /// Completeness, gap, and truncation quality assessment.
    pub quality: ChapterListQuality,
    /// Stage-by-stage candidate counts for Metric 12.7 instrumentation.
    pub stage_counts: BTreeMap<String, usize>,
}

/// Pagination style supported by CHP5 [`PagedApiTemplate`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
#[non_exhaustive]
pub enum ChapterApiPaginationMode {
    /// 1-based or 0-based page index substituted for `{page}`.
    Page {
        /// Starting page number (usually 1).
        start: u32,
    },
    /// Item offset substituted for `{offset}` (and optional `{limit}`).
    Offset {
        /// Page size added to offset each step.
        step: usize,
    },
    /// Opaque next-page cursor substituted for `{cursor}` extracted via `next_cursor_pointer`.
    Cursor,
}

/// Replayable paginated JSON chapter API template (CHP5).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PagedApiTemplate {
    /// URL template supporting `{page}`, `{offset}`, `{limit}`, or `{cursor}`.
    pub url_template: String,
    /// Pagination iteration mode.
    pub mode: ChapterApiPaginationMode,
    /// RFC 6901 JSON Pointer to the chapter array (e.g. `"/data/chapters"`).
    pub items_pointer: String,
    /// Optional JSON Pointer to next cursor token (required for `Cursor` mode).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub next_cursor_pointer: Option<String>,
    /// Optional JSON Pointer to declared total chapter count.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub total_pointer: Option<String>,
    /// Field name holding chapter URL (if absolute/relative).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub url_field: Option<String>,
    /// Field name holding chapter ID/slug used with `item_url_template`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub id_field: Option<String>,
    /// URL template for building chapter URLs from `{id}` when `url_field` is absent.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub item_url_template: Option<String>,
    /// Field name holding chapter title/name.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub title_field: Option<String>,
    /// Optional field name holding numeric chapter number.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub number_field: Option<String>,
    /// Optional field name holding release date string.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub date_field: Option<String>,
    /// Optional field name holding boolean locked flag.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub locked_field: Option<String>,
    /// Optional field name holding scanlation group / version label.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub group_field: Option<String>,
}

/// Raw link candidate passed through CF1–CF14.
#[derive(Debug, Clone)]
struct RawChapterCandidate {
    dom_idx: usize,
    url: Url,
    name: String,
    number: Option<f32>,
    is_extra: bool,
    access: ChapterAccessState,
    date_label: Option<String>,
    group_label: Option<String>,
    in_junk_zone: bool,
    pattern_key: String,
}

/// Executes stages CF1–CF14 over an HTML series document and returns structured chapters,
/// multi-version groups, completeness diagnostics, and per-stage Metric 12.7 counts.
#[must_use]
pub fn run_chapter_pipeline_html(
    doc: &Html,
    series_url: &Url,
    base: &Url,
    now_unix: i64,
) -> ChapterPipelineOutput {
    let mut stage_counts = BTreeMap::new();
    let page_host = base.host_str().unwrap_or("").to_ascii_lowercase();
    let series_cmp_key = url_comparison_key(series_url);

    // CF1 + CF4 + CF6 + CF12 + CF13: Collect same-host anchors, reject junk zones, extract metadata.
    let mut cf1_all = Vec::new();
    for (dom_idx, link) in doc.select(&LINK_SEL).enumerate() {
        let Some(href) = link.value().attr("href") else {
            continue;
        };
        let Some(url) = resolve_and_normalize_href(href, base) else {
            continue;
        };
        if !url
            .host_str()
            .is_some_and(|h| h.eq_ignore_ascii_case(&page_host))
        {
            continue;
        }
        if url_comparison_key(&url) == series_cmp_key {
            continue;
        }

        let in_junk = is_inside_chrome(link) || is_inside_junk_zone(link);
        let text = clean_text(&link.text().collect::<String>());
        let number = extract_chapter_number(&text)
            .or_else(|| extract_chapter_number(url.path()))
            .or_else(|| url.query().and_then(extract_chapter_number));
        let is_extra = number.is_none()
            && (EXTRA_LABEL_RE.is_match(&text) || EXTRA_LABEL_RE.is_match(url.path()));

        if number.is_none() && !is_extra {
            continue;
        }

        let row_text = nearest_row_text(link, &text);
        let access = detect_chapter_access(link, &row_text);
        let date_label = extract_row_date_label(link, &row_text, &text);
        let group_label = extract_row_group_label(link);
        let name = if text.is_empty() {
            number.map_or_else(
                || url.path().to_owned(),
                |n| format!("Chapter {}", format_chapter_num(n)),
            )
        } else {
            text
        };

        cf1_all.push(RawChapterCandidate {
            dom_idx,
            pattern_key: url_pattern_key(&url),
            url,
            name,
            number,
            is_extra,
            access,
            date_label,
            group_label,
            in_junk_zone: in_junk,
        });
    }
    stage_counts.insert("cf1_raw".to_owned(), cf1_all.len());

    // CF4: Drop candidates inside sidebar / related / latest / footer / ads.
    let cf4_clean: Vec<RawChapterCandidate> =
        cf1_all.into_iter().filter(|c| !c.in_junk_zone).collect();
    stage_counts.insert("cf4_non_junk".to_owned(), cf4_clean.len());

    // CF2/CF3 + CF5: Group by URL pattern and enforce series belonging (prevent cross-series bleed!).
    let cf5_series = filter_series_belonging_cf5(cf4_clean, series_url);
    stage_counts.insert("cf5_series_scoped".to_owned(), cf5_series.len());

    // CF8: Detect original DOM order before normalizing ascending.
    let order_detected = detect_order_direction(&cf5_series);

    // CF7: Deduplicate by comparison key & group distinct versions sharing the same chapter number.
    let (mut chapters, version_groups) = deduplicate_and_group_versions_cf7(cf5_series, now_unix);
    stage_counts.insert("cf7_deduped".to_owned(), chapters.len());

    // Normalize ascending order while keeping relative DOM order for unnumbered extras.
    normalize_chapter_order_cf8(&mut chapters, order_detected);

    // CF9 + CF10: Gap analysis and truncation / completeness assessment.
    let expected_total = infer_expected_total(doc, &chapters);
    let has_expand_control = detect_show_more_or_pager(doc);
    let quality = assess_chapter_quality(
        &chapters,
        expected_total,
        has_expand_control,
        order_detected,
        "chp1_html",
    );

    ChapterPipelineOutput {
        chapters,
        version_groups,
        quality,
        stage_counts,
    }
}

/// Checks whether an element resides inside a sidebar, related-series, latest-updates, footer,
/// comments, or advertisement subtree (CF4).
fn is_inside_junk_zone(el: ElementRef<'_>) -> bool {
    let mut cur = Some(el);
    while let Some(node) = cur {
        let tag = node.value().name();
        if matches!(tag, "aside" | "footer" | "ins" | "nav") {
            return true;
        }
        if let Some(role) = node.value().attr("role")
            && (role.eq_ignore_ascii_case("complementary")
                || role.eq_ignore_ascii_case("navigation")
                || role.eq_ignore_ascii_case("contentinfo"))
        {
            return true;
        }
        let cls = node.value().attr("class").unwrap_or("");
        let id = node.value().attr("id").unwrap_or("");
        if !cls.is_empty() || !id.is_empty() {
            let cls_low = cls.to_ascii_lowercase();
            let id_low = id.to_ascii_lowercase();
            if JUNK_ZONE_TOKENS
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

/// CF5: Keeps only chapters belonging to `series_url`, preventing cross-series chapter bleed.
fn filter_series_belonging_cf5(
    candidates: Vec<RawChapterCandidate>,
    series_url: &Url,
) -> Vec<RawChapterCandidate> {
    if candidates.is_empty() {
        return Vec::new();
    }

    let series_slug = extract_series_slug(series_url);

    // First prefer candidates whose URL path contains the series slug (if series URL has a slug).
    if let Some(ref slug) = series_slug {
        let slug_matched: Vec<RawChapterCandidate> = candidates
            .iter()
            .filter(|c| path_contains_slug(c.url.path(), slug))
            .cloned()
            .collect();
        if !slug_matched.is_empty() {
            return slug_matched;
        }
    }

    // Otherwise select the dominant URL pattern bucket (handles ID-only chapter paths like `/read/5001`).
    let mut buckets: BTreeMap<String, Vec<RawChapterCandidate>> = BTreeMap::new();
    for c in candidates {
        buckets.entry(c.pattern_key.clone()).or_default().push(c);
    }
    let dominant = buckets
        .into_values()
        .max_by_key(Vec::len)
        .unwrap_or_default();

    // If multiple distinct slugs appear inside dominant bucket, retain only the dominant slug prefix.
    let mut prefix_counts: HashMap<String, usize> = HashMap::new();
    for c in &dominant {
        if let Some(prefix) = two_segment_prefix(&c.url) {
            *prefix_counts.entry(prefix).or_insert(0) += 1;
        }
    }
    if prefix_counts.len() > 1
        && let Some((best_prefix, best_count)) = prefix_counts.into_iter().max_by_key(|(_, n)| *n)
        && best_count * 2 >= dominant.len()
    {
        return dominant
            .into_iter()
            .filter(|c| {
                two_segment_prefix(&c.url).as_deref() == Some(best_prefix.as_str()) || c.is_extra
            })
            .collect();
    }

    dominant
}

/// CF5 active probe helper for ID-only chapter URLs (e.g. `/read/9001` where series slug is absent):
/// fetches one sample chapter page and checks whether it links back to `series_url`.
pub async fn verify_id_only_belongs_to_series(
    http: &HttpClient,
    sample_chapter_url: &Url,
    series_url: &Url,
) -> bool {
    let Ok(page) = http.fetch_html(sample_chapter_url).await else {
        return false;
    };
    let doc = Html::parse_document(&page.html);
    let target_key = url_comparison_key(series_url);
    let target_slug = extract_series_slug(series_url);
    for a in doc.select(&LINK_SEL) {
        let Some(href) = a.value().attr("href") else {
            continue;
        };
        let Some(resolved) = resolve_and_normalize_href(href, &page.final_url) else {
            continue;
        };
        if url_comparison_key(&resolved) == target_key {
            return true;
        }
        if let Some(ref slug) = target_slug
            && path_contains_slug(resolved.path(), slug)
        {
            return true;
        }
    }
    false
}

/// CF8: Infers whether raw chapter numbers appeared ascending or descending in DOM order.
#[must_use]
fn detect_order_direction(candidates: &[RawChapterCandidate]) -> ChapterOrderDirection {
    let nums: Vec<f32> = candidates.iter().filter_map(|c| c.number).collect();
    if nums.len() < 2 {
        return ChapterOrderDirection::Unknown;
    }
    let mut asc = 0_usize;
    let mut desc = 0_usize;
    for pair in nums.windows(2) {
        if pair[1] > pair[0] {
            asc += 1;
        } else if pair[1] < pair[0] {
            desc += 1;
        }
    }
    match desc.cmp(&asc) {
        std::cmp::Ordering::Greater => ChapterOrderDirection::Descending,
        std::cmp::Ordering::Less => ChapterOrderDirection::Ascending,
        std::cmp::Ordering::Equal => ChapterOrderDirection::Unknown,
    }
}

fn deduplicate_and_group_versions_cf7(
    candidates: Vec<RawChapterCandidate>,
    now_unix: i64,
) -> (Vec<ChapterRef>, Vec<ChapterVersionGroup>) {
    let mut seen_urls = HashSet::new();
    let mut unique: Vec<RawChapterCandidate> = Vec::new();
    for c in candidates {
        let key = url_comparison_key(&c.url);
        if seen_urls.insert(key) {
            unique.push(c);
        }
    }

    // Group identical chapter numbers to identify alternative scanlation/language versions (10.4).
    let mut by_num: BTreeMap<String, Vec<RawChapterCandidate>> = BTreeMap::new();
    let mut unnumbered: Vec<RawChapterCandidate> = Vec::new();
    for c in unique {
        if let Some(num) = c.number {
            by_num.entry(format_chapter_num(num)).or_default().push(c);
        } else {
            unnumbered.push(c);
        }
    }

    let mut chapters = Vec::new();
    let mut version_groups = Vec::new();

    for (key, group) in by_num {
        if group.len() > 1 {
            let versions: Vec<ChapterVersionRef> = group
                .iter()
                .map(|c| ChapterVersionRef {
                    url: c.url.clone(),
                    label: c.group_label.clone().unwrap_or_else(|| c.name.clone()),
                    group: c.group_label.clone(),
                    language: None,
                    published_at: c
                        .date_label
                        .as_deref()
                        .and_then(|d| parse_chapter_date_unix(d, now_unix)),
                })
                .collect();
            version_groups.push(ChapterVersionGroup {
                chapter_key: key,
                versions,
            });
        }
        // Keep primary version (prefer free over locked, then earliest DOM order).
        if let Some(primary) = group
            .into_iter()
            .min_by_key(|c| (c.access != ChapterAccessState::Free, c.dom_idx))
        {
            chapters.push(candidate_to_chapter_ref(primary, now_unix));
        }
    }

    for extra in unnumbered {
        chapters.push(candidate_to_chapter_ref(extra, now_unix));
    }

    (chapters, version_groups)
}

fn candidate_to_chapter_ref(c: RawChapterCandidate, _now_unix: i64) -> ChapterRef {
    let mut ch = ChapterRef::simple(c.url, c.name, c.number);
    ch.access_state = c.access;
    ch.scanlation_group = c.group_label;
    ch.published_at = c.date_label;
    ch
}

fn normalize_chapter_order_cf8(chapters: &mut [ChapterRef], original_order: ChapterOrderDirection) {
    if original_order == ChapterOrderDirection::Descending {
        chapters.reverse();
    }
    chapters.sort_by(|a, b| match (a.number, b.number) {
        (Some(na), Some(nb)) => na.total_cmp(&nb),
        (Some(_), None) => std::cmp::Ordering::Less,
        (None, Some(_)) => std::cmp::Ordering::Greater,
        (None, None) => std::cmp::Ordering::Equal,
    });
}

/// Computes CF9 gap list (< 5% gap tolerance) and CF10 truncation indicators.
#[must_use]
#[expect(
    clippy::fn_params_excessive_bools,
    reason = "single has_expand_control signal from CF10 DOM inspection"
)]
pub fn assess_chapter_quality(
    chapters: &[ChapterRef],
    expected_total: Option<usize>,
    has_expand_control: bool,
    order_detected: ChapterOrderDirection,
    layer: &str,
) -> ChapterListQuality {
    let mut ints: Vec<u32> = chapters
        .iter()
        .filter_map(|c| c.number)
        .filter(|n| *n >= 1.0 && n.fract().abs() < 0.001)
        .filter_map(|n| {
            #[expect(
                clippy::as_conversions,
                clippy::cast_possible_truncation,
                clippy::cast_sign_loss,
                reason = "n is non-negative integer chapter number bounded below 100_000"
            )]
            let v = if n < 100_000.0 { Some(n as u32) } else { None };
            v
        })
        .collect();
    ints.sort_unstable();
    ints.dedup();

    let mut gaps = Vec::new();
    if let (Some(&min_c), Some(&max_c)) = (ints.first(), ints.last())
        && max_c > min_c
        && max_c - min_c <= 5_000
    {
        let present: HashSet<u32> = ints.iter().copied().collect();
        for n in min_c..=max_c {
            if !present.contains(&n) {
                gaps.push(n);
            }
        }
    }

    let span_u32 = ints
        .last()
        .and_then(|max| ints.first().map(|min| max.saturating_sub(*min) + 1))
        .unwrap_or(0);
    let span = usize::try_from(span_u32).unwrap_or(usize::MAX);
    let large_gap = span >= 10 && gaps.len().saturating_mul(100) >= span.saturating_mul(5);

    let count = chapters.len();
    let is_round_multiple = matches!(count, 10 | 20 | 25 | 30 | 50 | 100);
    let below_expected = expected_total
        .is_some_and(|exp| exp > count && count.saturating_mul(100) < exp.saturating_mul(95));
    let truncated = below_expected || (has_expand_control && (is_round_multiple || count >= 5));
    let possibly_incomplete = truncated || large_gap;

    ChapterListQuality {
        gaps,
        expected_total,
        truncated,
        possibly_incomplete,
        order_detected,
        layer: layer.to_owned(),
    }
}

/// CF14: Merges chapter lists from multiple pipeline layers, keeping unique comparison keys and
/// retaining richer access/date/group metadata.
#[must_use]
pub fn merge_chapter_layers_cf14(
    primary: Vec<ChapterRef>,
    secondary: Vec<ChapterRef>,
) -> Vec<ChapterRef> {
    let mut by_key: HashMap<String, ChapterRef> = HashMap::new();
    let mut order: Vec<String> = Vec::new();

    for ch in primary.into_iter().chain(secondary) {
        let key = url_comparison_key(&ch.url);
        if let Some(existing) = by_key.get_mut(&key) {
            if existing.number.is_none() {
                existing.number = ch.number;
            }
            if existing.published_at.is_none() {
                existing.published_at = ch.published_at;
            }
            if existing.scanlation_group.is_none() {
                existing.scanlation_group = ch.scanlation_group;
            }
            if existing.access_state == ChapterAccessState::Free
                && ch.access_state != ChapterAccessState::Free
            {
                existing.access_state = ch.access_state;
            }
        } else {
            order.push(key.clone());
            by_key.insert(key, ch);
        }
    }

    let mut merged: Vec<ChapterRef> = order
        .into_iter()
        .filter_map(|k| by_key.remove(&k))
        .collect();
    merged.sort_by(|a, b| match (a.number, b.number) {
        (Some(na), Some(nb)) => na.total_cmp(&nb),
        (Some(_), None) => std::cmp::Ordering::Less,
        (None, Some(_)) => std::cmp::Ordering::Greater,
        (None, None) => std::cmp::Ordering::Equal,
    });
    merged
}

/// CHP5: Fetches all pages from a paginated JSON chapter API (`Page`, `Offset`, or `Cursor` mode)
/// with bounded max-page cap and duplicate/empty termination guards.
///
/// # Errors
///
/// Returns [`ScrapeError`] on network or JSON decode failure on the initial page.
#[expect(
    clippy::too_many_lines,
    reason = "handles Page, Offset, and Cursor JSON API pagination with loop and overlap guards"
)]
pub async fn fetch_paged_chapter_api(
    http: &HttpClient,
    template: &PagedApiTemplate,
    base_url: &Url,
    max_pages: usize,
) -> Result<ChapterPipelineOutput, ScrapeError> {
    let mut all_chapters: Vec<ChapterRef> = Vec::new();
    let mut seen_keys: HashSet<String> = HashSet::new();
    let mut expected_total: Option<usize> = None;
    let mut cursor = String::new();
    let mut page_num: u32 = match template.mode {
        ChapterApiPaginationMode::Page { start } => start,
        _ => 1,
    };
    let mut offset: usize = 0;

    for iter in 0..max_pages.clamp(1, 50) {
        let rendered = match template.mode {
            ChapterApiPaginationMode::Page { .. } => template
                .url_template
                .replace("{page}", &page_num.to_string()),
            ChapterApiPaginationMode::Offset { step } => template
                .url_template
                .replace("{offset}", &offset.to_string())
                .replace("{limit}", &step.to_string()),
            ChapterApiPaginationMode::Cursor => template.url_template.replace("{cursor}", &cursor),
        };
        let req_url = Url::parse(&rendered)
            .or_else(|_| base_url.join(&rendered))
            .map_err(|e| ScrapeError::InvalidUrl(e.to_string()))?;

        let fetched = match http.fetch_html(&req_url).await {
            Ok(p) => p,
            Err(err) if iter == 0 => return Err(err),
            Err(_) => break,
        };
        let val: Value = match serde_json::from_str(&fetched.html) {
            Ok(v) => v,
            Err(_) if iter == 0 => {
                return Err(ScrapeError::NotRecognized {
                    url: req_url,
                    reason: "paged chapter API returned non-JSON body",
                });
            }
            Err(_) => break,
        };

        if expected_total.is_none()
            && let Some(ref ptr) = template.total_pointer
            && let Some(tot) = val.pointer(ptr).and_then(Value::as_u64)
        {
            expected_total = usize::try_from(tot).ok();
        }

        let items = val
            .pointer(&template.items_pointer)
            .and_then(Value::as_array)
            .or_else(|| val.as_array());
        let Some(arr) = items else {
            break;
        };
        if arr.is_empty() {
            break;
        }

        let mut added_this_page = 0_usize;
        for item in arr {
            if let Some(ch) = parse_json_chapter_item(item, template, base_url) {
                let key = url_comparison_key(&ch.url);
                if seen_keys.insert(key) {
                    all_chapters.push(ch);
                    added_this_page += 1;
                }
            }
        }
        if added_this_page == 0 {
            break;
        }

        match template.mode {
            ChapterApiPaginationMode::Page { .. } => {
                page_num = page_num.saturating_add(1);
            }
            ChapterApiPaginationMode::Offset { step } => {
                offset = offset.saturating_add(step.max(arr.len()));
                if let Some(tot) = expected_total
                    && all_chapters.len() >= tot
                {
                    break;
                }
            }
            ChapterApiPaginationMode::Cursor => {
                let next = template
                    .next_cursor_pointer
                    .as_deref()
                    .and_then(|ptr| val.pointer(ptr))
                    .and_then(|v| {
                        v.as_str()
                            .map(str::to_owned)
                            .or_else(|| v.as_i64().map(|n| n.to_string()))
                    })
                    .filter(|s| !s.is_empty() && s != &cursor);
                if let Some(next_cur) = next {
                    cursor = next_cur;
                } else {
                    break;
                }
            }
        }
    }

    let order_detected = if all_chapters.len() >= 2
        && all_chapters.first().and_then(|c| c.number) > all_chapters.last().and_then(|c| c.number)
    {
        ChapterOrderDirection::Descending
    } else {
        ChapterOrderDirection::Ascending
    };
    normalize_chapter_order_cf8(&mut all_chapters, order_detected);
    let quality = assess_chapter_quality(
        &all_chapters,
        expected_total,
        false,
        order_detected,
        "chp5_paged_api",
    );
    let mut stage_counts = BTreeMap::new();
    stage_counts.insert("chp5_api_items".to_owned(), all_chapters.len());

    Ok(ChapterPipelineOutput {
        chapters: all_chapters,
        version_groups: Vec::new(),
        quality,
        stage_counts,
    })
}

fn parse_json_chapter_item(
    item: &Value,
    template: &PagedApiTemplate,
    base_url: &Url,
) -> Option<ChapterRef> {
    let url = if let Some(ref uf) = template.url_field
        && let Some(raw) = item.get(uf).and_then(Value::as_str)
    {
        resolve_and_normalize_href(raw, base_url)?
    } else if let (Some(id_f), Some(item_tmpl)) = (&template.id_field, &template.item_url_template)
        && let Some(id_val) = item.get(id_f)
    {
        let id_str = id_val
            .as_str()
            .map(str::to_owned)
            .or_else(|| id_val.as_i64().map(|n| n.to_string()))?;
        let rendered = item_tmpl.replace("{id}", &id_str);
        resolve_and_normalize_href(&rendered, base_url)?
    } else {
        return None;
    };

    let title = template
        .title_field
        .as_deref()
        .and_then(|f| item.get(f))
        .and_then(Value::as_str)
        .map(clean_text)
        .filter(|s| !s.is_empty());

    let number = template
        .number_field
        .as_deref()
        .and_then(|f| item.get(f))
        .and_then(|v| {
            #[expect(
                clippy::as_conversions,
                clippy::cast_possible_truncation,
                reason = "chapter numbers fit comfortably in f32 precision"
            )]
            let f = v.as_f64().map(|n| n as f32);
            f.or_else(|| v.as_str().and_then(|s| s.parse::<f32>().ok()))
        })
        .or_else(|| title.as_deref().and_then(extract_chapter_number))
        .or_else(|| extract_chapter_number(url.path()));

    let name = title.unwrap_or_else(|| {
        number.map_or_else(
            || url.path().to_owned(),
            |n| format!("Chapter {}", format_chapter_num(n)),
        )
    });
    let mut ch = ChapterRef::simple(url, name, number);
    if let Some(ref df) = template.date_field
        && let Some(d) = item.get(df).and_then(Value::as_str)
    {
        ch.published_at = Some(d.to_owned());
    }
    if let Some(ref gf) = template.group_field
        && let Some(g) = item.get(gf).and_then(Value::as_str)
    {
        ch.scanlation_group = Some(g.to_owned());
    }
    if let Some(ref lf) = template.locked_field
        && item.get(lf).and_then(Value::as_bool) == Some(true)
    {
        ch.access_state = ChapterAccessState::Locked;
    }
    Some(ch)
}

/// Decodes base64-obfuscated chapter JSON payloads embedded in `<script>` blocks (IMG5-style CHP4).
#[must_use]
pub fn decode_encoded_chapter_list(doc: &Html, base_url: &Url) -> Vec<ChapterRef> {
    let mut out = Vec::new();
    let mut seen = HashSet::new();

    for script in doc.select(&SCRIPT_SEL) {
        let code = script.text().collect::<String>();
        for caps in BASE64_CHUNK_RE.captures_iter(&code) {
            let Some(b64) = caps.get(1).map(|m| m.as_str()) else {
                continue;
            };
            let Ok(bytes) = STANDARD.decode(b64) else {
                continue;
            };
            let Ok(decoded_str) = String::from_utf8(bytes) else {
                continue;
            };
            let Ok(val) = serde_json::from_str::<Value>(&decoded_str) else {
                continue;
            };
            let arr = val
                .as_array()
                .or_else(|| val.get("chapters").and_then(Value::as_array))
                .or_else(|| val.get("items").and_then(Value::as_array));
            let Some(items) = arr else {
                continue;
            };
            for item in items {
                let raw_url = item
                    .get("url")
                    .or_else(|| item.get("href"))
                    .or_else(|| item.get("link"))
                    .and_then(Value::as_str);
                let Some(url) = raw_url.and_then(|u| resolve_and_normalize_href(u, base_url))
                else {
                    continue;
                };
                if !seen.insert(url_comparison_key(&url)) {
                    continue;
                }
                let title = item
                    .get("title")
                    .or_else(|| item.get("name"))
                    .and_then(Value::as_str)
                    .map(clean_text)
                    .unwrap_or_default();
                let num = item
                    .get("number")
                    .and_then(Value::as_f64)
                    .map(|n| {
                        #[expect(
                            clippy::as_conversions,
                            clippy::cast_possible_truncation,
                            reason = "chapter numbers fit in f32"
                        )]
                        let v = n as f32;
                        v
                    })
                    .or_else(|| extract_chapter_number(&title))
                    .or_else(|| extract_chapter_number(url.path()));
                let name = if title.is_empty() {
                    num.map_or_else(
                        || url.path().to_owned(),
                        |n| format!("Chapter {}", format_chapter_num(n)),
                    )
                } else {
                    title
                };
                out.push(ChapterRef::simple(url, name, num));
            }
        }
    }
    normalize_chapter_order_cf8(&mut out, ChapterOrderDirection::Unknown);
    out
}

/// UP9: Discovers up to 5 candidate chapter JSON API endpoints from embedded HTML/JS scripts.
#[must_use]
pub fn discover_chapter_api_candidates_up9(html: &str, base_url: &Url) -> Vec<Url> {
    let mut out = Vec::new();
    let mut seen = HashSet::new();
    for caps in API_URL_CANDIDATE_RE.captures_iter(html) {
        let Some(raw) = caps.get(1).map(|m| m.as_str()) else {
            continue;
        };
        let Some(u) = resolve_and_normalize_href(raw, base_url) else {
            continue;
        };
        if u.host_str() != base_url.host_str() {
            continue;
        }
        if seen.insert(url_comparison_key(&u)) {
            out.push(u);
            if out.len() >= 5 {
                break;
            }
        }
    }
    out
}

/// CHP7: Extracts chapter links for `series_url` from a sitemap XML or RSS/Atom feed document.
#[must_use]
pub fn extract_chapters_from_sitemap_or_feed(
    xml: &str,
    series_url: &Url,
    base_url: &Url,
) -> Vec<ChapterRef> {
    let slug = extract_series_slug(series_url);
    let mut out = Vec::new();
    let mut seen = HashSet::new();
    let mut reader = quick_xml::Reader::from_str(xml);
    reader.config_mut().trim_text(true);

    let mut in_link_tag = false;
    let mut buf = Vec::new();
    loop {
        match reader.read_event_into(&mut buf) {
            Ok(quick_xml::events::Event::Start(e)) => {
                let name = String::from_utf8_lossy(e.name().as_ref()).to_ascii_lowercase();
                if name.ends_with("loc") || name.ends_with("link") {
                    in_link_tag = true;
                    // Atom `<link href="..."/>`
                    for attr in e.attributes().flatten() {
                        if attr.key.as_ref().eq_ignore_ascii_case(b"href")
                            && let Ok(val) = attr.unescape_value()
                        {
                            maybe_push_feed_chapter(
                                &val,
                                series_url,
                                base_url,
                                slug.as_deref(),
                                &mut seen,
                                &mut out,
                            );
                        }
                    }
                }
            }
            Ok(quick_xml::events::Event::Empty(e)) => {
                let name = String::from_utf8_lossy(e.name().as_ref()).to_ascii_lowercase();
                if name.ends_with("link") {
                    for attr in e.attributes().flatten() {
                        if attr.key.as_ref().eq_ignore_ascii_case(b"href")
                            && let Ok(val) = attr.unescape_value()
                        {
                            maybe_push_feed_chapter(
                                &val,
                                series_url,
                                base_url,
                                slug.as_deref(),
                                &mut seen,
                                &mut out,
                            );
                        }
                    }
                }
            }
            Ok(quick_xml::events::Event::Text(t)) if in_link_tag => {
                if let Ok(text) = t.decode() {
                    maybe_push_feed_chapter(
                        &text,
                        series_url,
                        base_url,
                        slug.as_deref(),
                        &mut seen,
                        &mut out,
                    );
                }
            }
            Ok(quick_xml::events::Event::End(_)) => {
                in_link_tag = false;
            }
            Ok(quick_xml::events::Event::Eof) | Err(_) => break,
            _ => {}
        }
        buf.clear();
    }

    normalize_chapter_order_cf8(&mut out, ChapterOrderDirection::Unknown);
    out
}

fn maybe_push_feed_chapter(
    raw: &str,
    series_url: &Url,
    base_url: &Url,
    slug: Option<&str>,
    seen: &mut HashSet<String>,
    out: &mut Vec<ChapterRef>,
) {
    let Some(u) = resolve_and_normalize_href(raw, base_url) else {
        return;
    };
    if url_comparison_key(&u) == url_comparison_key(series_url) {
        return;
    }
    if let Some(s) = slug
        && !path_contains_slug(u.path(), s)
    {
        return;
    }
    let Some(num) = extract_chapter_number(u.path()) else {
        return;
    };
    if seen.insert(url_comparison_key(&u)) {
        out.push(ChapterRef::simple(
            u,
            format!("Chapter {}", format_chapter_num(num)),
            Some(num),
        ));
    }
}

/// Result of incremental chapter refresh diffing (workflow 10.5).
#[derive(Debug, Clone, Default)]
pub struct IncrementalChapterDiff {
    /// Newly released chapters not present in `existing`.
    pub added: Vec<ChapterRef>,
    /// Existing chapters whose URL changed but matched a fresh chapter by identical chapter number.
    pub moved: Vec<(Url, ChapterRef)>,
    /// Existing chapters that disappeared from the refreshed window without a number match.
    pub vanished_urls: Vec<Url>,
}

/// Computes an incremental first-page chapter diff (workflow 10.5):
/// - Matches fresh page-1 chapters against `existing` by comparison key.
/// - Re-matches renamed URLs sharing the same chapter number as `moved` instead of losing read state.
/// - Flags disappeared URLs inside the refreshed window as `vanished_urls`.
#[must_use]
pub fn diff_incremental_chapter_refresh(
    existing: &[ChapterRef],
    fresh_first_page: &[ChapterRef],
) -> IncrementalChapterDiff {
    let existing_by_url: HashMap<String, &ChapterRef> = existing
        .iter()
        .map(|c| (url_comparison_key(&c.url), c))
        .collect();
    let existing_by_num: HashMap<String, &ChapterRef> = existing
        .iter()
        .filter_map(|c| c.number.map(|n| (format_chapter_num(n), c)))
        .collect();

    let fresh_keys: HashSet<String> = fresh_first_page
        .iter()
        .map(|c| url_comparison_key(&c.url))
        .collect();

    let mut diff = IncrementalChapterDiff::default();
    let mut matched_old_keys: HashSet<String> = HashSet::new();

    for fresh in fresh_first_page {
        let key = url_comparison_key(&fresh.url);
        if existing_by_url.contains_key(&key) {
            matched_old_keys.insert(key);
            continue;
        }
        if let Some(num) = fresh.number {
            let num_key = format_chapter_num(num);
            if let Some(old) = existing_by_num.get(&num_key) {
                let old_key = url_comparison_key(&old.url);
                if !fresh_keys.contains(&old_key) {
                    matched_old_keys.insert(old_key);
                    diff.moved.push((old.url.clone(), fresh.clone()));
                    continue;
                }
            }
        }
        diff.added.push(fresh.clone());
    }

    // Check only existing chapters within the number window covered by `fresh_first_page`
    // so paging only page 1 never falsely marks older chapters on page 2+ as vanished!
    let min_fresh_num = fresh_first_page
        .iter()
        .filter_map(|c| c.number)
        .reduce(f32::min);
    if let Some(min_num) = min_fresh_num {
        for old in existing {
            let old_key = url_comparison_key(&old.url);
            if old.number.is_some_and(|n| n >= min_num) && !matched_old_keys.contains(&old_key) {
                diff.vanished_urls.push(old.url.clone());
            }
        }
    }

    diff
}

fn nearest_row_text<'a>(link: ElementRef<'_>, link_text: &'a str) -> std::borrow::Cow<'a, str> {
    if let Some(parent) = link.parent().and_then(ElementRef::wrap) {
        let tag = parent.value().name();
        if matches!(tag, "li" | "tr" | "div" | "article" | "p")
            && parent.children().nth(1).is_some()
        {
            let t = clean_text(&parent.text().collect::<String>());
            if t.len() <= 240 {
                return std::borrow::Cow::Owned(t);
            }
        }
    }
    std::borrow::Cow::Borrowed(link_text)
}

fn detect_chapter_access(link: ElementRef<'_>, row_text: &str) -> ChapterAccessState {
    if link.value().attr("data-locked") == Some("true") {
        return ChapterAccessState::Locked;
    }
    let cls = link.value().attr("class").unwrap_or("");
    let parent_cls = link
        .parent()
        .and_then(ElementRef::wrap)
        .and_then(|p| p.value().attr("class"))
        .unwrap_or("");
    if cls.is_empty() && parent_cls.is_empty() {
        if WAIT_FREE_MARKER_RE.is_match(row_text) {
            return ChapterAccessState::WaitFree;
        }
        if LOCKED_MARKER_RE.is_match(row_text) {
            return ChapterAccessState::Locked;
        }
        return ChapterAccessState::Free;
    }
    let combined = format!("{row_text} {cls} {parent_cls}");
    if WAIT_FREE_MARKER_RE.is_match(&combined) {
        ChapterAccessState::WaitFree
    } else if LOCKED_MARKER_RE.is_match(&combined) {
        ChapterAccessState::Locked
    } else {
        ChapterAccessState::Free
    }
}

fn extract_row_date_label(link: ElementRef<'_>, row_text: &str, link_text: &str) -> Option<String> {
    if let Some(parent) = link.parent().and_then(ElementRef::wrap)
        && parent.children().nth(1).is_some()
    {
        for child in parent.children().filter_map(ElementRef::wrap) {
            let tag = child.value().name();
            let cls = child.value().attr("class").unwrap_or("");
            if tag == "time"
                || (!cls.is_empty() && {
                    let cls_low = cls.to_ascii_lowercase();
                    cls_low.contains("date")
                        || cls_low.contains("time")
                        || cls_low.contains("updated")
                })
            {
                if let Some(dt) = child.value().attr("datetime")
                    && !dt.trim().is_empty()
                {
                    return Some(dt.trim().to_owned());
                }
                let txt = clean_text(&child.text().collect::<String>());
                if !txt.is_empty() {
                    return Some(txt);
                }
            }
        }
    }
    if row_text.len() > link_text.len()
        && crate::parse::dates::estimate_age_hours_from_label(row_text).is_some()
    {
        return Some(row_text.to_owned());
    }
    None
}

fn extract_row_group_label(link: ElementRef<'_>) -> Option<String> {
    if let Some(g) = link
        .value()
        .attr("data-group")
        .or_else(|| link.value().attr("data-scanlator"))
        && !g.trim().is_empty()
    {
        return Some(g.trim().to_owned());
    }
    if let Some(parent) = link.parent().and_then(ElementRef::wrap)
        && parent.children().nth(1).is_some()
    {
        for child in parent.children().filter_map(ElementRef::wrap) {
            let cls = child.value().attr("class").unwrap_or("");
            if !cls.is_empty() {
                let cls_low = cls.to_ascii_lowercase();
                if cls_low.contains("group")
                    || cls_low.contains("scanlat")
                    || cls_low.contains("team")
                {
                    let txt = clean_text(&child.text().collect::<String>());
                    if !txt.is_empty() && txt.len() <= 64 {
                        return Some(txt);
                    }
                }
            }
        }
    }
    None
}

fn infer_expected_total(doc: &Html, chapters: &[ChapterRef]) -> Option<usize> {
    let mut best = chapters
        .iter()
        .filter_map(|c| c.number)
        .filter(|n| *n >= 1.0 && *n < 50_000.0)
        .map(|n| {
            #[expect(
                clippy::as_conversions,
                clippy::cast_possible_truncation,
                clippy::cast_sign_loss,
                reason = "bounded positive chapter number"
            )]
            let v = n.floor() as usize;
            v
        })
        .max();

    let body_text = doc
        .root_element()
        .text()
        .take(200)
        .collect::<Vec<_>>()
        .join(" ");
    for caps in EXPECTED_TOTAL_RE.captures_iter(&body_text) {
        if let Some(n) = caps.get(1).and_then(|m| m.as_str().parse::<usize>().ok())
            && (2..=20_000).contains(&n)
        {
            best = Some(best.map_or(n, |cur| cur.max(n)));
        }
    }
    best
}

fn detect_show_more_or_pager(doc: &Html) -> bool {
    for el in doc.select(&SHOW_MORE_SEL) {
        let text = clean_text(&el.text().collect::<String>()).to_ascii_lowercase();
        let cls = el.value().attr("class").unwrap_or("").to_ascii_lowercase();
        if text.contains("show more")
            || text.contains("load more")
            || text.contains("view all")
            || text.contains("xem thêm")
            || text.contains("もっと見る")
            || text.contains("加载更多")
            || cls.contains("load-more")
            || cls.contains("show-more")
            || cls.contains("pagination")
            || cls.contains("pager")
        {
            return true;
        }
    }
    false
}

fn extract_series_slug(series_url: &Url) -> Option<String> {
    let segs: Vec<String> = series_url
        .path_segments()
        .map(|it| {
            it.filter(|s| !s.is_empty())
                .map(str::to_ascii_lowercase)
                .collect()
        })
        .unwrap_or_default();
    segs.into_iter().rev().find(|s| {
        s.len() >= 3
            && !matches!(
                s.as_str(),
                "manga"
                    | "comic"
                    | "series"
                    | "title"
                    | "titles"
                    | "read"
                    | "book"
                    | "novel"
                    | "webtoon"
            )
    })
}

fn path_contains_slug(path: &str, slug: &str) -> bool {
    let lower = path.to_ascii_lowercase();
    lower
        .split(['/', '?', '&', '='])
        .any(|seg| seg == slug || seg.starts_with(&format!("{slug}-")))
}

fn two_segment_prefix(url: &Url) -> Option<String> {
    let segs: Vec<&str> = url
        .path_segments()
        .map(|it| it.filter(|s| !s.is_empty()).collect())
        .unwrap_or_default();
    if segs.len() >= 2 {
        Some(format!(
            "/{}/{}/",
            segs[0].to_ascii_lowercase(),
            segs[1].to_ascii_lowercase()
        ))
    } else {
        None
    }
}
