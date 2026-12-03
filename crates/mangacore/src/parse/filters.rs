//! Dynamic per-website filter schema discovery, server filter URL construction,
//! and client-side fallback filtering (3-state multi-tag, minimum chapters, update recency).

use std::collections::{BTreeMap, HashSet};
use std::sync::LazyLock;

use regex::Regex;
use scraper::{ElementRef, Html, Selector};
use serde::{Deserialize, Serialize};
use url::Url;

use crate::cms::CmsKind;
use crate::error::ScrapeError;
use crate::model::CatalogEntry;
use crate::parse::chapters::extract_chapter_number;
use crate::parse::dom::{abs_url, clean_text};

static FORM_SEL: LazyLock<Selector> =
    LazyLock::new(|| Selector::parse("form").expect("valid selector"));
static SELECT_SEL: LazyLock<Selector> =
    LazyLock::new(|| Selector::parse("select[name]").expect("valid selector"));
static OPTION_SEL: LazyLock<Selector> =
    LazyLock::new(|| Selector::parse("option").expect("valid selector"));
static CHECKBOX_SEL: LazyLock<Selector> = LazyLock::new(|| {
    Selector::parse("input[type='checkbox'][name], input[type='radio'][name]")
        .expect("valid selector")
});
static LABEL_SEL: LazyLock<Selector> =
    LazyLock::new(|| Selector::parse("label").expect("valid selector"));
static LINK_SEL: LazyLock<Selector> =
    LazyLock::new(|| Selector::parse("a[href]").expect("valid selector"));

static RELATIVE_TIME_RE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(
        r"(?i)(\d+)\s*(giây|phút|giờ|tiếng|ngày|tuần|tháng|năm|sec|second|min|minute|hour|hr|day|week|month|year)s?",
    )
    .expect("valid relative time regex")
});
static DMY_DATE_RE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"\b(\d{1,2})[/-](\d{1,2})[/-](\d{2,4})\b").expect("valid dmy regex")
});
static YMD_DATE_RE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"\b(\d{4})-(\d{2})-(\d{2})\b").expect("valid ymd regex"));

/// Single genre/tag option belonging to a specific website's filter catalog.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FilterTagOption {
    /// Upstream parameter value (numeric category ID, UUID, or slug).
    pub id: String,
    /// Human-readable display label on that website.
    pub label: String,
    /// Optional standalone category page URL for single-tag fallback.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub url: Option<String>,
}

/// Selection mode of a dynamically discovered site filter group.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
#[non_exhaustive]
pub enum FilterAxisKind {
    /// Single value dropdown/pill group (`status`, `country`, `sort`, `gender`, `year`).
    #[default]
    SingleSelect,
    /// Multi-value checkbox group.
    MultiSelect,
}

/// Option inside a [`FilterAxis`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FilterOptionItem {
    /// Parameter value sent in the URL query string.
    pub value: String,
    /// Human-readable option label.
    pub label: String,
}

/// Dynamically discovered filter group specific to a website (e.g. Status, Country, Sort, Demographic).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FilterAxis {
    /// Query parameter key (e.g. `"status"`, `"country"`, `"sort"`).
    pub key: String,
    /// Human-readable filter title.
    pub label: String,
    /// Selection cardinality.
    #[serde(default)]
    pub kind: FilterAxisKind,
    /// Choices exposed by the website.
    pub options: Vec<FilterOptionItem>,
}

/// Always-available update recency window filter.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
#[non_exhaustive]
pub enum UpdatedWithinFilter {
    /// Show manga updated at any time.
    #[default]
    Any,
    /// Updated within the last 24 hours.
    #[serde(rename = "last_24h", alias = "hours24", alias = "24h")]
    Hours24,
    /// Updated within the last 7 days.
    #[serde(rename = "last_7d", alias = "days7", alias = "7d")]
    Days7,
    /// Updated within the last 30 days.
    #[serde(rename = "last_30d", alias = "days30", alias = "30d")]
    Days30,
    /// Updated within the last 365 days.
    #[serde(rename = "last_365d", alias = "days365", alias = "365d")]
    Days365,
}

impl UpdatedWithinFilter {
    /// Maximum age in hours allowed by this filter, or `None` for [`Self::Any`].
    #[must_use]
    pub const fn max_hours(self) -> Option<u64> {
        match self {
            Self::Any => None,
            Self::Hours24 => Some(24),
            Self::Days7 => Some(24 * 7),
            Self::Days30 => Some(24 * 30),
            Self::Days365 => Some(24 * 365),
        }
    }

    /// Canonical wire/cache representation shared with the frontend.
    #[must_use]
    pub const fn as_canonical_str(self) -> &'static str {
        match self {
            Self::Any => "any",
            Self::Hours24 => "last_24h",
            Self::Days7 => "last_7d",
            Self::Days30 => "last_30d",
            Self::Days365 => "last_365d",
        }
    }
}

/// Per-website filter capabilities and discovered options persisted per saved source.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct SiteFilterSchema {
    /// Target endpoint URL for submitting multi-parameter filter queries, if discovered.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub filter_endpoint: Option<String>,
    /// Query parameter key for included (`✓`) tags.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub include_tag_param: Option<String>,
    /// Query parameter key for excluded (`✕`) tags.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub exclude_tag_param: Option<String>,
    /// `true` when multiple tags are joined with `,` in one parameter (e.g. `category=26,30`).
    pub comma_joined_tags: bool,
    /// Native server parameter for minimum chapter count (e.g. `"minchapter"`).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub min_chapters_param: Option<String>,
    /// Native server parameter for keyword search on the filter endpoint.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub keyword_param: Option<String>,
    /// Site-specific tag/genre catalog supporting 3-state (`✓` / `✕` / off) selection.
    pub tags: Vec<FilterTagOption>,
    /// Additional site-specific filter axes discovered from HTML `<form>`/`<select>` or API specs.
    pub extra_axes: Vec<FilterAxis>,
}

/// Active filter selection submitted by the user in `Sources` or `Browse`.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct CatalogFilterQuery {
    /// Optional keyword query.
    pub query: Option<String>,
    /// Tag IDs that must be included (`✓`).
    #[serde(
        alias = "include_tags",
        alias = "tags",
        alias = "genres",
        deserialize_with = "deserialize_string_vec_or_null"
    )]
    pub include_tags: Vec<String>,
    /// Tag IDs that must be excluded (`✕`).
    #[serde(
        alias = "exclude_tags",
        deserialize_with = "deserialize_string_vec_or_null"
    )]
    pub exclude_tags: Vec<String>,
    /// Minimum chapter count (`None` or `0` = any).
    #[serde(alias = "min_chapters")]
    pub min_chapters: Option<u32>,
    /// Relative update time window.
    #[serde(
        alias = "updated_within",
        deserialize_with = "deserialize_updated_within_or_null"
    )]
    pub updated_within: UpdatedWithinFilter,
    /// Dynamic extra axis values keyed by `FilterAxis::key`.
    /// Accepts both `Record<string, string>` (single-select UI) and `Record<string, string[]>`
    /// over JSON/IPC.
    #[serde(deserialize_with = "deserialize_extra_map")]
    pub extra: BTreeMap<String, Vec<String>>,
}

#[derive(Deserialize)]
#[serde(untagged)]
enum ExtraFieldValue {
    Null,
    Single(String),
    Multiple(Vec<String>),
}

fn deserialize_string_vec_or_null<'de, D>(deserializer: D) -> Result<Vec<String>, D::Error>
where
    D: serde::Deserializer<'de>,
{
    Ok(Option::<Vec<String>>::deserialize(deserializer)?.unwrap_or_default())
}

fn deserialize_updated_within_or_null<'de, D>(
    deserializer: D,
) -> Result<UpdatedWithinFilter, D::Error>
where
    D: serde::Deserializer<'de>,
{
    Ok(Option::<UpdatedWithinFilter>::deserialize(deserializer)?.unwrap_or_default())
}

fn deserialize_extra_map<'de, D>(deserializer: D) -> Result<BTreeMap<String, Vec<String>>, D::Error>
where
    D: serde::Deserializer<'de>,
{
    let Some(raw) = Option::<BTreeMap<String, ExtraFieldValue>>::deserialize(deserializer)? else {
        return Ok(BTreeMap::new());
    };
    let mut out = BTreeMap::new();
    for (k, v) in raw {
        let key = k.trim().to_owned();
        if key.is_empty() {
            continue;
        }
        let vals: Vec<String> = match v {
            ExtraFieldValue::Null => Vec::new(),
            ExtraFieldValue::Single(s) => {
                let trimmed = s.trim();
                if trimmed.is_empty() {
                    Vec::new()
                } else {
                    vec![trimmed.to_owned()]
                }
            }
            ExtraFieldValue::Multiple(list) => list
                .into_iter()
                .map(|s| s.trim().to_owned())
                .filter(|s| !s.is_empty())
                .collect(),
        };
        if !vals.is_empty() {
            out.insert(key, vals);
        }
    }
    Ok(out)
}

fn dedup_trimmed_tags(tags: &[String]) -> Vec<String> {
    let mut seen = HashSet::new();
    let mut out = Vec::with_capacity(tags.len());
    for raw in tags {
        let trimmed = raw.trim();
        if trimmed.is_empty() {
            continue;
        }
        if seen.insert(trimmed.to_ascii_lowercase()) {
            out.push(trimmed.to_owned());
        }
    }
    out
}

impl CatalogFilterQuery {
    /// Returns a normalized copy with trimmed/deduplicated tags, `None` for blank queries or
    /// `Some(0)` minimum chapters, and cleaned non-empty `extra` values.
    #[must_use]
    pub fn normalized(&self) -> Self {
        let query = self
            .query
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(str::to_owned);
        let include_tags = dedup_trimmed_tags(&self.include_tags);
        let exclude_tags = dedup_trimmed_tags(&self.exclude_tags);
        let min_chapters = self.min_chapters.filter(|&n| n > 0);
        let mut extra = BTreeMap::new();
        for (k, vals) in &self.extra {
            let clean_key = k.trim();
            if clean_key.is_empty() {
                continue;
            }
            let clean_vals = dedup_trimmed_tags(vals);
            if !clean_vals.is_empty() {
                extra.insert(clean_key.to_owned(), clean_vals);
            }
        }
        Self {
            query,
            include_tags,
            exclude_tags,
            min_chapters,
            updated_within: self.updated_within,
            extra,
        }
    }

    /// Returns a canonical, order-independent cache signature so filtered and unfiltered queries
    /// never collide and equivalent tag orderings share the same cache entry.
    #[must_use]
    pub fn canonical_cache_key(&self) -> String {
        let norm = self.normalized();
        let mut inc: Vec<String> = norm
            .include_tags
            .iter()
            .map(|t| t.to_ascii_lowercase())
            .collect();
        inc.sort();
        let mut exc: Vec<String> = norm
            .exclude_tags
            .iter()
            .map(|t| t.to_ascii_lowercase())
            .collect();
        exc.sort();
        let mut extra_canon: BTreeMap<String, Vec<String>> = BTreeMap::new();
        for (k, mut vals) in norm.extra {
            vals.sort();
            extra_canon.insert(k, vals);
        }
        serde_json::json!({
            "q": norm.query,
            "inc": inc,
            "exc": exc,
            "minCh": norm.min_chapters,
            "upd": norm.updated_within.as_canonical_str(),
            "extra": extra_canon,
        })
        .to_string()
    }

    /// Returns `true` when no filter or search criterion is active.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        let norm = self.normalized();
        norm.query.is_none()
            && norm.include_tags.is_empty()
            && norm.exclude_tags.is_empty()
            && norm.min_chapters.is_none()
            && norm.updated_within == UpdatedWithinFilter::Any
            && norm.extra.is_empty()
    }
}

/// Tracks which active filter criteria could not be pushed down to the upstream server URL
/// and therefore must be enforced client-side on the returned catalog entries.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
#[expect(
    clippy::struct_excessive_bools,
    reason = "internal bitmask of independent unhandled filter dimensions"
)]
pub struct UnhandledFilterMask {
    /// Client must verify `include_tags` against entry genres when available.
    pub include_tags: bool,
    /// Client must filter out `exclude_tags` against entry genres.
    pub exclude_tags: bool,
    /// Client must enforce `min_chapters`.
    pub min_chapters: bool,
    /// Client must enforce `updated_within`.
    pub updated_within: bool,
}

impl UnhandledFilterMask {
    /// Returns `true` if at least one filter criterion requires client-side post-filtering.
    #[must_use]
    pub const fn any(self) -> bool {
        self.include_tags || self.exclude_tags || self.min_chapters || self.updated_within
    }
}

/// Parses raw HTML and extracts a website's dynamic [`SiteFilterSchema`] (using dedicated adapter
/// extractors when `page_url` matches a known host, falling back to generic HTML discovery).
#[must_use]
pub fn extract_filter_schema_from_html(
    html: &str,
    page_url: &Url,
    cms_kind: Option<CmsKind>,
) -> SiteFilterSchema {
    let doc = Html::parse_document(html);
    let base = crate::parse::dom::effective_base_url(&doc, page_url);
    let host = base.host_str().unwrap_or("").to_ascii_lowercase();
    if crate::source::moetruyen::is_moetruyen_host(&host) {
        return crate::source::moetruyen::moetruyen_filter_schema(&base, Some(&doc));
    }
    if crate::source::truyenqq::is_truyenqq_host(&host) {
        let desktop = crate::source::truyenqq::canonical_desktop_url(&base);
        let origin = format!(
            "{}://{}",
            desktop.scheme(),
            desktop.host_str().unwrap_or("truyenqq.com.vn")
        );
        return crate::source::truyenqq::truyenqq_filter_schema(&origin, Some(&doc), Some(&base));
    }
    let detected = cms_kind.or_else(|| crate::cms::detect_cms_from_html(&doc, html));
    extract_generic_filter_schema(&doc, &base, detected)
}

/// Dynamically extracts a website's filter schema (tags, `<form>` endpoints, `<select>` dropdowns,
/// checkbox groups, and category navigation links) directly from its HTML DOM.
#[must_use]
#[expect(
    clippy::too_many_lines,
    reason = "inspects HTML forms, selects, checkboxes, and category links in one pass"
)]
pub fn extract_generic_filter_schema(
    doc: &Html,
    base: &Url,
    cms_kind: Option<CmsKind>,
) -> SiteFilterSchema {
    let mut schema = SiteFilterSchema::default();
    let host = base.host_str().unwrap_or("").to_ascii_lowercase();

    // 1. Inspect `<form>` controls for native multi-tag checkboxes and `<select>` filter axes.
    for form in doc.select(&FORM_SEL) {
        let method = form.value().attr("method").unwrap_or("get");
        if !method.eq_ignore_ascii_case("get") {
            continue;
        }
        let selects: Vec<ElementRef<'_>> = form.select(&SELECT_SEL).collect();
        let checkboxes: Vec<ElementRef<'_>> = form.select(&CHECKBOX_SEL).collect();
        if selects.is_empty() && checkboxes.len() < 3 {
            continue;
        }

        if schema.filter_endpoint.is_none()
            && let Some(action_url) = abs_url(base, form.value().attr("action").unwrap_or("/"))
        {
            schema.filter_endpoint = Some(action_url.into());
        }

        extract_checkbox_tags_from_form(form, &checkboxes, &mut schema);
    }

    // 2. Collect `<select name="...">` axes across the document.
    for axis in extract_select_axes(doc) {
        let key_low = axis.key.to_ascii_lowercase();
        if key_low.contains("minchap") || key_low == "min_chapters" {
            schema.min_chapters_param = Some(axis.key);
            continue;
        }
        if !schema
            .extra_axes
            .iter()
            .any(|a| a.key.eq_ignore_ascii_case(&axis.key))
        {
            schema.extra_axes.push(axis);
        }
    }

    // 3. Apply CMS-family defaults when known (`Madara` / `MangaThemesia` / `WpComics`).
    match cms_kind {
        Some(CmsKind::Madara) => {
            if schema.filter_endpoint.is_none() {
                schema.filter_endpoint = Some(format!(
                    "{}://{}/?s=&post_type=wp-manga",
                    base.scheme(),
                    host
                ));
            }
            if schema.include_tag_param.is_none() {
                schema.include_tag_param = Some("genre[]".to_owned());
            }
            if schema.keyword_param.is_none() {
                schema.keyword_param = Some("s".to_owned());
            }
            ensure_default_madara_axes(&mut schema.extra_axes);
        }
        Some(CmsKind::MangaThemesia) => {
            if schema.filter_endpoint.is_none()
                && let Ok(u) = base.join("/manga/")
            {
                schema.filter_endpoint = Some(u.into());
            }
            if schema.include_tag_param.is_none() {
                schema.include_tag_param = Some("genre[]".to_owned());
            }
        }
        Some(CmsKind::WpComics) => {
            if schema.filter_endpoint.is_none()
                && let Ok(u) = base.join("/tim-truyen-nang-cao")
            {
                schema.filter_endpoint = Some(u.into());
            }
            if schema.include_tag_param.is_none() {
                schema.include_tag_param = Some("genres".to_owned());
                schema.comma_joined_tags = true;
            }
            if schema.exclude_tag_param.is_none() {
                schema.exclude_tag_param = Some("notgenres".to_owned());
            }
            if schema.min_chapters_param.is_none() {
                schema.min_chapters_param = Some("minchapter".to_owned());
            }
        }
        _ => {}
    }

    // 4. Harvest category/genre/tag links from the page so tags are always populated even without `<form>`.
    let mut seen_labels: HashSet<String> = schema
        .tags
        .iter()
        .map(|t| t.label.to_ascii_lowercase())
        .collect();
    for a in doc.select(&LINK_SEL) {
        let Some(href) = a.value().attr("href") else {
            continue;
        };
        let Some(u) = abs_url(base, href) else {
            continue;
        };
        if u.host_str().unwrap_or("").to_ascii_lowercase() != host {
            continue;
        }
        let path_low = u.path().to_ascii_lowercase();
        if ![
            "/genre/",
            "/genres/",
            "/the-loai/",
            "/manga-genre/",
            "/tag/",
            "/tags/",
            "/category/",
            "/danh-muc/",
        ]
        .iter()
        .any(|p| path_low.contains(p))
        {
            continue;
        }
        let label = clean_text(&a.text().collect::<String>());
        if label.len() < 2 || label.len() > 40 {
            continue;
        }
        let lower_label = label.to_ascii_lowercase();
        if !seen_labels.insert(lower_label.clone()) {
            if let Some(existing) = schema
                .tags
                .iter_mut()
                .find(|t| t.label.eq_ignore_ascii_case(&label) && t.url.is_none())
            {
                existing.url = Some(u.into());
            }
            continue;
        }
        let slug = u
            .path_segments()
            .and_then(|mut segs| segs.rfind(|s| !s.is_empty()))
            .unwrap_or(&label)
            .trim_end_matches(".html")
            .trim_end_matches(".htm")
            .to_owned();
        schema.tags.push(FilterTagOption {
            id: slug,
            label,
            url: Some(u.into()),
        });
        if schema.tags.len() >= 120 {
            break;
        }
    }

    schema
}

/// Merges a newly observed [`SiteFilterSchema`] into an existing cached schema without losing
/// previously discovered tags or dynamic filter axes.
#[must_use]
pub fn merge_filter_schemas(
    existing: Option<&SiteFilterSchema>,
    mut fresh: SiteFilterSchema,
) -> SiteFilterSchema {
    let Some(prev) = existing else {
        return fresh;
    };

    if fresh.filter_endpoint.is_none() {
        fresh.filter_endpoint.clone_from(&prev.filter_endpoint);
    }
    if fresh.include_tag_param.is_none() {
        fresh.include_tag_param.clone_from(&prev.include_tag_param);
    }
    if fresh.exclude_tag_param.is_none() {
        fresh.exclude_tag_param.clone_from(&prev.exclude_tag_param);
    }
    if !fresh.comma_joined_tags && prev.comma_joined_tags {
        fresh.comma_joined_tags = true;
    }
    if fresh.min_chapters_param.is_none() {
        fresh
            .min_chapters_param
            .clone_from(&prev.min_chapters_param);
    }
    if fresh.keyword_param.is_none() {
        fresh.keyword_param.clone_from(&prev.keyword_param);
    }

    let mut seen_tag_ids: HashSet<String> = fresh
        .tags
        .iter()
        .map(|t| t.id.to_ascii_lowercase())
        .collect();
    for old_tag in &prev.tags {
        if seen_tag_ids.insert(old_tag.id.to_ascii_lowercase()) {
            fresh.tags.push(old_tag.clone());
        }
    }

    for old_axis in &prev.extra_axes {
        if let Some(target) = fresh
            .extra_axes
            .iter_mut()
            .find(|a| a.key.eq_ignore_ascii_case(&old_axis.key))
        {
            for opt in &old_axis.options {
                if !target.options.iter().any(|o| o.value == opt.value) {
                    target.options.push(opt.clone());
                }
            }
        } else {
            fresh.extra_axes.push(old_axis.clone());
        }
    }

    fresh
}

fn extract_checkbox_tags_from_form(
    form: ElementRef<'_>,
    checkboxes: &[ElementRef<'_>],
    schema: &mut SiteFilterSchema,
) {
    let mut labels_by_for: BTreeMap<String, String> = BTreeMap::new();
    for lbl in form.select(&LABEL_SEL) {
        if let Some(for_id) = lbl.value().attr("for") {
            let txt = clean_text(&lbl.text().collect::<String>());
            if !txt.is_empty() {
                labels_by_for.insert(for_id.to_owned(), txt);
            }
        }
    }

    let mut seen_ids: HashSet<String> = schema.tags.iter().map(|t| t.id.clone()).collect();
    for cb in checkboxes {
        let Some(name) = cb.value().attr("name").map(str::trim) else {
            continue;
        };
        let Some(val) = cb.value().attr("value").map(str::trim) else {
            continue;
        };
        if name.is_empty() || val.is_empty() {
            continue;
        }
        let name_low = name.to_ascii_lowercase();
        let label = cb
            .value()
            .attr("id")
            .and_then(|id| labels_by_for.get(id).cloned())
            .or_else(|| {
                cb.parent()
                    .and_then(ElementRef::wrap)
                    .filter(|p| p.value().name() == "label")
                    .map(|p| clean_text(&p.text().collect::<String>()))
            })
            .unwrap_or_else(|| val.to_owned());
        if label.is_empty() || label.len() > 42 {
            continue;
        }

        if name_low.contains("genre") || name_low.contains("tag") || name_low.contains("cat") {
            if name_low.contains("not") || name_low.contains("excl") {
                if schema.exclude_tag_param.is_none() {
                    schema.exclude_tag_param = Some(name.to_owned());
                }
            } else if schema.include_tag_param.is_none() {
                schema.include_tag_param = Some(name.to_owned());
            }
            if seen_ids.insert(val.to_owned()) {
                schema.tags.push(FilterTagOption {
                    id: val.to_owned(),
                    label,
                    url: None,
                });
            }
        }
    }
}

pub(crate) fn extract_select_axes(doc: &Html) -> Vec<FilterAxis> {
    let mut labels_by_for: BTreeMap<String, String> = BTreeMap::new();
    for lbl in doc.select(&LABEL_SEL) {
        if let Some(for_id) = lbl.value().attr("for") {
            let txt = clean_text(&lbl.text().collect::<String>());
            if !txt.is_empty() {
                labels_by_for.insert(for_id.to_owned(), txt);
            }
        }
    }

    let mut axes = Vec::new();
    for sel_el in doc.select(&SELECT_SEL) {
        let Some(name) = sel_el.value().attr("name").map(str::trim) else {
            continue;
        };
        if name.is_empty()
            || matches!(
                name.to_ascii_lowercase().as_str(),
                "page" | "paged" | "limit" | "per_page"
            )
        {
            continue;
        }

        let mut options = Vec::new();
        let mut seen_vals = HashSet::new();
        for opt in sel_el.select(&OPTION_SEL) {
            let val = opt.value().attr("value").unwrap_or("").trim().to_owned();
            let label = clean_text(&opt.text().collect::<String>());
            if label.is_empty() || label.len() > 48 {
                continue;
            }
            if seen_vals.insert(val.clone()) {
                options.push(FilterOptionItem { value: val, label });
            }
            if options.len() >= 40 {
                break;
            }
        }
        if options.len() < 2 {
            continue;
        }

        let label = sel_el
            .value()
            .attr("id")
            .and_then(|id| labels_by_for.get(id).cloned())
            .or_else(|| sel_el.value().attr("aria-label").map(clean_text))
            .filter(|s| !s.is_empty())
            .unwrap_or_else(|| humanize_axis_key(name));
        let kind = if sel_el.value().attr("multiple").is_some() || name.ends_with("[]") {
            FilterAxisKind::MultiSelect
        } else {
            FilterAxisKind::SingleSelect
        };

        axes.push(FilterAxis {
            key: name.to_owned(),
            label,
            kind,
            options,
        });
    }
    axes
}

fn ensure_default_madara_axes(axes: &mut Vec<FilterAxis>) {
    if !axes.iter().any(|a| a.key.contains("status")) {
        axes.push(FilterAxis {
            key: "status[]".to_owned(),
            label: "Status".to_owned(),
            kind: FilterAxisKind::MultiSelect,
            options: vec![
                FilterOptionItem {
                    value: String::new(),
                    label: "All".to_owned(),
                },
                FilterOptionItem {
                    value: "on-going".to_owned(),
                    label: "Ongoing".to_owned(),
                },
                FilterOptionItem {
                    value: "end".to_owned(),
                    label: "Completed".to_owned(),
                },
                FilterOptionItem {
                    value: "on-hold".to_owned(),
                    label: "On Hold".to_owned(),
                },
            ],
        });
    }
    if !axes
        .iter()
        .any(|a| a.key.contains("order") || a.key.contains("sort"))
    {
        axes.push(FilterAxis {
            key: "m_orderby".to_owned(),
            label: "Order By".to_owned(),
            kind: FilterAxisKind::SingleSelect,
            options: vec![
                FilterOptionItem {
                    value: "latest".to_owned(),
                    label: "Latest".to_owned(),
                },
                FilterOptionItem {
                    value: "views".to_owned(),
                    label: "Most Views".to_owned(),
                },
                FilterOptionItem {
                    value: "rating".to_owned(),
                    label: "Rating".to_owned(),
                },
                FilterOptionItem {
                    value: "new-manga".to_owned(),
                    label: "New".to_owned(),
                },
            ],
        });
    }
}

fn humanize_axis_key(raw: &str) -> String {
    let bare = raw.trim_end_matches("[]").trim_matches('_');
    match bare.to_ascii_lowercase().as_str() {
        "status" | "tinh-trang" => "Status".to_owned(),
        "sort" | "order" | "orderby" | "m_orderby" | "sap-xep" => "Sort".to_owned(),
        "country" | "quoc-gia" | "type" => "Type / Country".to_owned(),
        "gender" | "doi-tuong" => "Target".to_owned(),
        "year" | "nam" | "release" => "Year".to_owned(),
        other => {
            let mut chars = other.replace(['_', '-'], " ").chars().collect::<Vec<_>>();
            if let Some(first) = chars.first_mut() {
                *first = first.to_ascii_uppercase();
            }
            chars.into_iter().collect()
        }
    }
}

/// Builds the upstream catalog/filter request URL for `filters` and `page`, returning both the
/// target [`Url`] and an [`UnhandledFilterMask`] indicating any criteria that must be filtered
/// client-side after fetching.
///
/// # Errors
///
/// Returns [`ScrapeError::InvalidUrl`] if URL construction fails.
#[expect(
    clippy::too_many_arguments,
    clippy::too_many_lines,
    reason = "maps multi-tag, min-chapter, recency, dynamic axes, and pagination across CMS families"
)]
pub fn build_filtered_catalog_url(
    base_url: &Url,
    current_url: Option<&Url>,
    kind: CmsKind,
    parser_ref: Option<&str>,
    search_template: Option<&str>,
    schema: &SiteFilterSchema,
    filters: &CatalogFilterQuery,
    page: u32,
) -> Result<(Url, UnhandledFilterMask), ScrapeError> {
    let page_num = page.max(1);
    let normalized = filters.normalized();
    let filters = &normalized;
    let clean_q = filters.query.as_deref();

    // Delegate to dedicated first-party adapter filter routing when applicable.
    if let Some(res) = crate::source::try_build_builtin_filtered_url(
        base_url,
        current_url,
        parser_ref,
        clean_q,
        filters,
        page_num,
    ) {
        return res;
    }

    if parser_ref == Some("moetruyen")
        || base_url
            .host_str()
            .is_some_and(|h| crate::source::moetruyen::is_moetruyen_host(&h.to_ascii_lowercase()))
    {
        return crate::source::moetruyen::build_moetruyen_filtered_url(
            base_url,
            current_url,
            schema,
            clean_q,
            filters,
            page_num,
        );
    }

    let mut unhandled = UnhandledFilterMask {
        include_tags: !filters.include_tags.is_empty(),
        exclude_tags: !filters.exclude_tags.is_empty(),
        min_chapters: filters.min_chapters.unwrap_or(0) > 0,
        updated_within: filters.updated_within != UpdatedWithinFilter::Any,
    };

    // Single-tag or multi-tag direct URL shortcut when the site has no `include_tag_param` form endpoint
    if schema.include_tag_param.is_none()
        && !filters.include_tags.is_empty()
        && clean_q.is_none()
        && let Some(tag_opt) = find_schema_tag(schema, &filters.include_tags[0])
        && let Some(tag_url_str) = tag_opt.url.as_deref()
        && let Ok(mut tag_url) = Url::parse(tag_url_str)
    {
        if filters.include_tags.len() == 1 {
            unhandled.include_tags = false;
        }
        if page_num > 1 {
            append_generic_page(&mut tag_url, kind, page_num);
        }
        return Ok((tag_url, unhandled));
    }

    // Keyword-only search when no tag/extra form parameters are active
    if let Some(q) = clean_q
        && filters.include_tags.is_empty()
        && filters.exclude_tags.is_empty()
        && filters.extra.is_empty()
        && schema.keyword_param.is_none()
        && let Some(tmpl) = search_template.filter(|t| t.contains("{query}"))
    {
        let encoded: String = url::form_urlencoded::byte_serialize(q.as_bytes()).collect();
        let mut u = Url::parse(&tmpl.replace("{query}", &encoded))
            .map_err(|e| ScrapeError::InvalidUrl(e.to_string()))?;
        if page_num > 1 {
            append_generic_page(&mut u, kind, page_num);
        }
        return Ok((u, unhandled));
    }

    let mut target = if !filters.is_empty()
        && let Some(ep) = schema.filter_endpoint.as_deref()
        && let Ok(u) = Url::parse(ep)
    {
        u
    } else if let Some(cur) = current_url {
        if filters.is_empty() && is_filtered_or_tag_url(cur, schema) {
            base_url.clone()
        } else {
            cur.clone()
        }
    } else {
        base_url.clone()
    };

    // Strip stale pagination path segment on Madara/Themesia URLs before rebuilding page target.
    if matches!(kind, CmsKind::Madara | CmsKind::MangaThemesia) {
        strip_wp_page_segment(&mut target);
    }

    // Strip stale filter/pagination query params while preserving static endpoint params
    // (such as Madara's `post_type=wp-manga` and empty `s=` when no keyword is provided).
    if !filters.is_empty() {
        let kw_to_replace = clean_q.map(|_| schema.keyword_param.as_deref().unwrap_or("s"));
        strip_managed_query_params(&mut target, schema, filters, kw_to_replace);
        let mut pairs = target.query_pairs_mut();
        if let Some(q) = clean_q {
            let kw = schema.keyword_param.as_deref().unwrap_or("s");
            pairs.append_pair(kw, q);
        }
        if !filters.include_tags.is_empty()
            && let Some(param) = schema.include_tag_param.as_deref()
        {
            if schema.comma_joined_tags {
                pairs.append_pair(param, &filters.include_tags.join(","));
            } else {
                for t in &filters.include_tags {
                    pairs.append_pair(param, t);
                }
            }
            unhandled.include_tags = false;
        }
        if !filters.exclude_tags.is_empty()
            && let Some(param) = schema.exclude_tag_param.as_deref()
        {
            if schema.comma_joined_tags {
                pairs.append_pair(param, &filters.exclude_tags.join(","));
            } else {
                for t in &filters.exclude_tags {
                    pairs.append_pair(param, t);
                }
            }
            unhandled.exclude_tags = false;
        }
        if let Some(min_ch) = filters.min_chapters.filter(|&n| n > 0)
            && let Some(param) = schema.min_chapters_param.as_deref()
        {
            pairs.append_pair(param, &min_ch.to_string());
            unhandled.min_chapters = false;
        }
        for (k, vals) in &filters.extra {
            for v in vals {
                if !v.trim().is_empty() {
                    pairs.append_pair(k, v.trim());
                }
            }
        }
    }

    if page_num > 1 {
        append_generic_page(&mut target, kind, page_num);
    }

    Ok((target, unhandled))
}

fn find_schema_tag<'a>(schema: &'a SiteFilterSchema, raw: &str) -> Option<&'a FilterTagOption> {
    let want = raw.trim();
    if want.is_empty() {
        return None;
    }
    if let Some(exact) = schema
        .tags
        .iter()
        .find(|t| t.id.eq_ignore_ascii_case(want) || t.label.eq_ignore_ascii_case(want))
    {
        return Some(exact);
    }
    let want_norm = normalize_tag_token(want);
    if want_norm.is_empty() {
        return None;
    }
    schema.tags.iter().find(|t| {
        normalize_tag_token(&t.id) == want_norm || normalize_tag_token(&t.label) == want_norm
    })
}

fn is_filtered_or_tag_url(url: &Url, schema: &SiteFilterSchema) -> bool {
    let path_low = url.path().to_ascii_lowercase();
    if [
        "/genre/",
        "/genres/",
        "/the-loai/",
        "/manga-genre/",
        "/tag/",
        "/tags/",
        "/category/",
        "/danh-muc/",
        "/tim-kiem",
        "/tim-truyen-nang-cao",
        "/search",
    ]
    .iter()
    .any(|seg| path_low.contains(seg))
    {
        return true;
    }
    let managed: Vec<&str> = [
        schema.include_tag_param.as_deref(),
        schema.exclude_tag_param.as_deref(),
        schema.min_chapters_param.as_deref(),
        schema.keyword_param.as_deref(),
    ]
    .into_iter()
    .flatten()
    .collect();
    url.query_pairs().any(|(k, v)| {
        let kl = k.to_ascii_lowercase();
        let has_val = !v.trim().is_empty();
        has_val
            && (managed.iter().any(|m| m.eq_ignore_ascii_case(&k))
                || matches!(
                    kl.as_str(),
                    "genre[]"
                        | "genre"
                        | "genres"
                        | "notgenres"
                        | "tag"
                        | "tags"
                        | "category"
                        | "notcategory"
                        | "includedtags[]"
                        | "excludedtags[]"
                        | "minchapter"
                        | "s"
                        | "q"
                ))
    })
}

fn strip_wp_page_segment(url: &mut Url) {
    let path = url.path().to_owned();
    if let Some(idx) = path.to_ascii_lowercase().find("/page/") {
        let prefix = path[..idx].trim_end_matches('/');
        if prefix.is_empty() {
            url.set_path("/");
        } else {
            url.set_path(&format!("{prefix}/"));
        }
    }
}

fn strip_managed_query_params(
    url: &mut Url,
    schema: &SiteFilterSchema,
    filters: &CatalogFilterQuery,
    keyword_override: Option<&str>,
) {
    if url.query().is_none() {
        return;
    }
    let kept: Vec<(String, String)> = url
        .query_pairs()
        .filter(|(k, _)| {
            let matches_inc = schema
                .include_tag_param
                .as_deref()
                .is_some_and(|p| p.eq_ignore_ascii_case(k));
            let matches_exc = schema
                .exclude_tag_param
                .as_deref()
                .is_some_and(|p| p.eq_ignore_ascii_case(k));
            let matches_min = schema
                .min_chapters_param
                .as_deref()
                .is_some_and(|p| p.eq_ignore_ascii_case(k));
            let matches_kw = keyword_override.is_some_and(|kw| kw.eq_ignore_ascii_case(k));
            let matches_page = k.eq_ignore_ascii_case("page") || k.eq_ignore_ascii_case("paged");
            let matches_extra = filters.extra.keys().any(|ek| ek.eq_ignore_ascii_case(k))
                || schema
                    .extra_axes
                    .iter()
                    .any(|ax| ax.key.eq_ignore_ascii_case(k));
            !(matches_inc
                || matches_exc
                || matches_min
                || matches_kw
                || matches_page
                || matches_extra)
        })
        .map(|(k, v)| (k.into_owned(), v.into_owned()))
        .collect();
    if kept.is_empty() {
        url.set_query(None);
    } else {
        let mut qp = url.query_pairs_mut();
        qp.clear();
        for (k, v) in &kept {
            qp.append_pair(k, v);
        }
    }
}

fn append_generic_page(url: &mut Url, kind: CmsKind, page_num: u32) {
    if page_num <= 1 {
        return;
    }
    if matches!(kind, CmsKind::Madara | CmsKind::MangaThemesia) {
        let base_path = url.path().trim_end_matches('/');
        if !base_path.contains("/page/") {
            url.set_path(&format!("{base_path}/page/{page_num}/"));
            return;
        }
    }
    let kept: Vec<(String, String)> = url
        .query_pairs()
        .filter(|(k, _)| !k.eq_ignore_ascii_case("page"))
        .map(|(k, v)| (k.into_owned(), v.into_owned()))
        .collect();
    let mut qp = url.query_pairs_mut();
    qp.clear();
    for (k, v) in &kept {
        qp.append_pair(k, v);
    }
    qp.append_pair("page", &page_num.to_string());
}

/// Applies client-side fallback filters (`include_tags`, `exclude_tags`, `min_chapters`,
/// `updated_within`) onto `entries` for criteria not natively supported by the upstream website.
pub fn filter_entries_client_side(
    entries: &mut Vec<CatalogEntry>,
    schema: &SiteFilterSchema,
    filters: &CatalogFilterQuery,
    unhandled: UnhandledFilterMask,
) {
    if !unhandled.any() {
        return;
    }

    let inc_groups: Vec<Vec<String>> = if unhandled.include_tags {
        resolve_tag_candidate_groups(schema, &filters.include_tags)
    } else {
        Vec::new()
    };
    let exc_groups: Vec<Vec<String>> = if unhandled.exclude_tags {
        resolve_tag_candidate_groups(schema, &filters.exclude_tags)
    } else {
        Vec::new()
    };
    let min_ch = filters.min_chapters.unwrap_or(0);
    let max_age_hours = filters.updated_within.max_hours();

    entries.retain(|entry| {
        if !inc_groups.is_empty() {
            if entry.genres.is_empty() {
                return false;
            }
            let entry_genres: Vec<String> = entry
                .genres
                .iter()
                .map(|g| normalize_tag_token(g))
                .filter(|g| !g.is_empty())
                .collect();
            let all_present = inc_groups.iter().all(|cands| {
                cands
                    .iter()
                    .any(|req| entry_genres.iter().any(|eg| tag_tokens_match(eg, req)))
            });
            if !all_present {
                return false;
            }
        }

        if !exc_groups.is_empty() && !entry.genres.is_empty() {
            let entry_genres: Vec<String> = entry
                .genres
                .iter()
                .map(|g| normalize_tag_token(g))
                .filter(|g| !g.is_empty())
                .collect();
            let any_excluded = exc_groups.iter().any(|cands| {
                cands
                    .iter()
                    .any(|exc| entry_genres.iter().any(|eg| tag_tokens_match(eg, exc)))
            });
            if any_excluded {
                return false;
            }
        }

        if unhandled.min_chapters && min_ch > 0 {
            let count = entry.chapter_count.or_else(|| {
                entry
                    .latest_chapter
                    .as_deref()
                    .and_then(extract_chapter_number)
                    .and_then(|n| {
                        if n >= 0.0 {
                            #[expect(
                                clippy::as_conversions,
                                clippy::cast_possible_truncation,
                                clippy::cast_sign_loss,
                                reason = "chapter number is non-negative and clamped to u32 range"
                            )]
                            Some(n.floor().min(f32::from(u16::MAX)) as u32)
                        } else {
                            None
                        }
                    })
            });
            if let Some(c) = count
                && c < min_ch
            {
                return false;
            }
            if count.is_none() {
                return false;
            }
        }

        if unhandled.updated_within
            && let Some(limit_hours) = max_age_hours
        {
            match entry
                .updated_at
                .as_deref()
                .and_then(estimate_age_hours_from_label)
            {
                Some(hours) if hours <= limit_hours => {}
                _ => return false,
            }
        }

        true
    });
}

fn resolve_tag_candidate_groups(schema: &SiteFilterSchema, ids: &[String]) -> Vec<Vec<String>> {
    ids.iter()
        .filter_map(|id| {
            let mut cands = Vec::new();
            if let Some(opt) = find_schema_tag(schema, id) {
                let lbl = normalize_tag_token(&opt.label);
                if !lbl.is_empty() {
                    cands.push(lbl);
                }
                let slug = normalize_tag_token(&opt.id);
                if !slug.is_empty()
                    && !is_opaque_tag_id(&opt.id)
                    && !cands.iter().any(|c| c == &slug)
                {
                    cands.push(slug);
                }
            } else {
                let fallback = normalize_tag_token(id);
                if !fallback.is_empty() {
                    cands.push(fallback);
                }
            }
            if cands.is_empty() { None } else { Some(cands) }
        })
        .collect()
}

fn is_opaque_tag_id(raw: &str) -> bool {
    let trimmed = raw.trim();
    trimmed.bytes().all(|b| b.is_ascii_digit()) || crate::source::mangadex::is_uuid(trimmed)
}

fn tag_tokens_match(entry_norm: &str, req_norm: &str) -> bool {
    if entry_norm.is_empty() || req_norm.is_empty() {
        return false;
    }
    if entry_norm == req_norm {
        return true;
    }
    let entry_compact = entry_norm.replace(' ', "");
    let req_compact = req_norm.replace(' ', "");
    if entry_compact == req_compact {
        return true;
    }
    // Whole-word sequence match (requires >=3 chars so short tokens like "man" never match "romance").
    let (shorter, longer) = if req_norm.len() <= entry_norm.len() {
        (req_norm, entry_norm)
    } else {
        (entry_norm, req_norm)
    };
    if shorter.chars().count() < 3 {
        return false;
    }
    has_word_boundary_match(longer, shorter)
}

fn has_word_boundary_match(haystack: &str, needle: &str) -> bool {
    let mut start = 0;
    while let Some(rel) = haystack[start..].find(needle) {
        let idx = start + rel;
        let end = idx + needle.len();
        let left_ok = idx == 0 || haystack.as_bytes().get(idx - 1) == Some(&b' ');
        let right_ok = end == haystack.len() || haystack.as_bytes().get(end) == Some(&b' ');
        if left_ok && right_ok {
            return true;
        }
        start = idx + 1;
        while start < haystack.len() && !haystack.is_char_boundary(start) {
            start += 1;
        }
    }
    false
}

/// Normalizes a genre/tag label or slug for diacritic- and punctuation-insensitive comparison.
pub(crate) fn normalize_tag_token(raw: &str) -> String {
    let mut out = String::with_capacity(raw.len());
    let mut prev_space = true;
    for ch in raw.chars() {
        for lower in ch.to_lowercase() {
            let folded = fold_latin_diacritic(lower);
            if folded.is_alphanumeric() {
                out.push(folded);
                prev_space = false;
            } else if !prev_space {
                out.push(' ');
                prev_space = true;
            }
        }
    }
    out.trim().to_owned()
}

const fn fold_latin_diacritic(ch: char) -> char {
    match ch {
        'à' | 'á' | 'ả' | 'ã' | 'ạ' | 'ă' | 'ằ' | 'ắ' | 'ẳ' | 'ẵ' | 'ặ' | 'â' | 'ầ' | 'ấ' | 'ẩ'
        | 'ẫ' | 'ậ' | 'ä' | 'å' => 'a',
        'è' | 'é' | 'ẻ' | 'ẽ' | 'ẹ' | 'ê' | 'ề' | 'ế' | 'ể' | 'ễ' | 'ệ' | 'ë' => {
            'e'
        }
        'ì' | 'í' | 'ỉ' | 'ĩ' | 'ị' | 'î' | 'ï' => 'i',
        'ò' | 'ó' | 'ỏ' | 'õ' | 'ọ' | 'ô' | 'ồ' | 'ố' | 'ổ' | 'ỗ' | 'ộ' | 'ơ' | 'ờ' | 'ớ' | 'ở'
        | 'ỡ' | 'ợ' | 'ö' | 'ø' => 'o',
        'ù' | 'ú' | 'ủ' | 'ũ' | 'ụ' | 'ư' | 'ừ' | 'ứ' | 'ử' | 'ữ' | 'ự' | 'û' | 'ü' => {
            'u'
        }
        'ỳ' | 'ý' | 'ỷ' | 'ỹ' | 'ỵ' | 'ÿ' => 'y',
        'đ' => 'd',
        'ñ' => 'n',
        'ç' => 'c',
        other => other,
    }
}

/// Estimates age in hours from common Vietnamese, English, or `DD/MM/YYYY` / `YYYY-MM-DD` update strings.
#[must_use]
pub fn estimate_age_hours_from_label(raw: &str) -> Option<u64> {
    let lower = raw.trim().to_lowercase();
    if lower.is_empty() {
        return None;
    }
    if lower.contains("vừa xong")
        || lower.contains("just now")
        || lower.contains("hôm nay")
        || lower.contains("today")
    {
        return Some(1);
    }
    if lower.contains("hôm qua") || lower.contains("yesterday") {
        return Some(24);
    }
    if let Some(caps) = RELATIVE_TIME_RE.captures(&lower) {
        let num = caps.get(1)?.as_str().parse::<u64>().ok()?;
        let unit = caps.get(2)?.as_str();
        let hours = match unit {
            "giây" | "sec" | "second" | "phút" | "min" | "minute" => 0,
            "giờ" | "tiếng" | "hour" | "hr" => num,
            "ngày" | "day" => num.saturating_mul(24),
            "tuần" | "week" => num.saturating_mul(24 * 7),
            "tháng" | "month" => num.saturating_mul(24 * 30),
            "năm" | "year" => num.saturating_mul(24 * 365),
            _ => return None,
        };
        return Some(hours);
    }

    let now_days = unix_days_now();
    if let Some(caps) = DMY_DATE_RE.captures(&lower) {
        let d = caps.get(1)?.as_str().parse::<u32>().ok()?;
        let m = caps.get(2)?.as_str().parse::<u32>().ok()?;
        let mut y = caps.get(3)?.as_str().parse::<i32>().ok()?;
        if y < 100 {
            y += 2000;
        }
        let target_days = civil_to_days(y, m, d)?;
        return Some(now_days.saturating_sub(target_days).saturating_mul(24));
    }
    if let Some(caps) = YMD_DATE_RE.captures(&lower) {
        let y = caps.get(1)?.as_str().parse::<i32>().ok()?;
        let m = caps.get(2)?.as_str().parse::<u32>().ok()?;
        let d = caps.get(3)?.as_str().parse::<u32>().ok()?;
        let target_days = civil_to_days(y, m, d)?;
        return Some(now_days.saturating_sub(target_days).saturating_mul(24));
    }

    None
}

fn unix_days_now() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs()
        / 86_400
}

/// Howard Hinnant's civil-from-epoch day formula (`1970-01-01` = day 0).
fn civil_to_days(year: i32, month: u32, day: u32) -> Option<u64> {
    if !(1..=12).contains(&month) || !(1..=31).contains(&day) || year < 1970 {
        return None;
    }
    let y = i64::from(year) - i64::from(month <= 2);
    let era = y.div_euclid(400);
    let yoe = y - era * 400;
    let m = i64::from(month);
    let doy = (153 * (m + if m > 2 { -3 } else { 9 }) + 2) / 5 + i64::from(day) - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    let days = era * 146_097 + doe - 719_468;
    u64::try_from(days.max(0)).ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample_entry(title: &str, genres: Vec<&str>) -> CatalogEntry {
        CatalogEntry {
            title: title.to_string(),
            alt_titles: Vec::new(),
            url: Url::parse(&format!("https://example.com/manga/{title}")).unwrap(),
            cover: None,
            latest_chapter: None,
            chapter_count: None,
            updated_at: None,
            status: None,
            genres: genres.into_iter().map(String::from).collect(),
            source_id: None,
        }
    }

    fn sample_schema() -> SiteFilterSchema {
        SiteFilterSchema {
            tags: vec![
                FilterTagOption {
                    id: "action".to_string(),
                    label: "Action".to_string(),
                    url: Some("https://example.com/genre/action".to_string()),
                },
                FilterTagOption {
                    id: "comedy".to_string(),
                    label: "Comedy".to_string(),
                    url: Some("https://example.com/genre/comedy".to_string()),
                },
            ],
            ..SiteFilterSchema::default()
        }
    }

    #[test]
    fn client_side_include_tags_rejects_entries_with_empty_genres() {
        let schema = sample_schema();
        let filters = CatalogFilterQuery {
            include_tags: vec!["action".to_string()],
            ..CatalogFilterQuery::default()
        };
        let unhandled = UnhandledFilterMask {
            include_tags: true,
            ..UnhandledFilterMask::default()
        };
        let mut entries = vec![
            sample_entry("no-genres", vec![]),
            sample_entry("has-action", vec!["Action", "Fantasy"]),
            sample_entry("only-drama", vec!["Drama"]),
        ];
        filter_entries_client_side(&mut entries, &schema, &filters, unhandled);
        let titles: Vec<&str> = entries.iter().map(|e| e.title.as_str()).collect();
        assert_eq!(titles, vec!["has-action"]);
    }

    #[test]
    fn build_filtered_url_routes_single_and_multi_tag_without_param() {
        let schema = sample_schema();
        let base = Url::parse("https://example.com/").unwrap();

        let single = CatalogFilterQuery {
            include_tags: vec!["action".to_string()],
            ..CatalogFilterQuery::default()
        };
        let (u1, mask1) = build_filtered_catalog_url(
            &base,
            None,
            CmsKind::default(),
            None,
            None,
            &schema,
            &single,
            1,
        )
        .unwrap();
        assert_eq!(u1.as_str(), "https://example.com/genre/action");
        assert!(!mask1.include_tags);

        let multi = CatalogFilterQuery {
            include_tags: vec!["action".to_string(), "comedy".to_string()],
            ..CatalogFilterQuery::default()
        };
        let (u2, mask2) = build_filtered_catalog_url(
            &base,
            None,
            CmsKind::default(),
            None,
            None,
            &schema,
            &multi,
            1,
        )
        .unwrap();
        assert_eq!(u2.as_str(), "https://example.com/genre/action");
        assert!(mask2.include_tags);
    }

    #[test]
    fn catalog_filter_query_deserializes_frontend_extra_strings_and_updated_within() {
        let frontend_json = r#"{
            "query": "  dragon  ",
            "includeTags": ["26", "30", "26"],
            "excludeTags": ["44"],
            "minChapters": 50,
            "updatedWithin": "last_7d",
            "extra": {
                "status": "0",
                "order": "createdAt",
                "emptyAxis": ""
            }
        }"#;
        let parsed: CatalogFilterQuery =
            serde_json::from_str(frontend_json).expect("frontend JSON must deserialize cleanly");
        assert_eq!(parsed.query.as_deref(), Some("  dragon  "));
        assert_eq!(parsed.include_tags, vec!["26", "30", "26"]);
        assert_eq!(parsed.exclude_tags, vec!["44"]);
        assert_eq!(parsed.min_chapters, Some(50));
        assert_eq!(parsed.updated_within, UpdatedWithinFilter::Days7);
        assert_eq!(
            parsed.extra.get("status").map(Vec::as_slice),
            Some(&["0".to_owned()][..])
        );
        assert_eq!(
            parsed.extra.get("order").map(Vec::as_slice),
            Some(&["createdAt".to_owned()][..])
        );
        assert!(!parsed.extra.contains_key("emptyAxis"));

        // Also accepts legacy/snake_case and array-valued extra maps.
        let legacy_json = r#"{
            "include_tags": ["action"],
            "updated_within": "hours24",
            "extra": { "status[]": ["ongoing", "completed"] }
        }"#;
        let legacy: CatalogFilterQuery =
            serde_json::from_str(legacy_json).expect("legacy JSON must still deserialize");
        assert_eq!(legacy.include_tags, vec!["action"]);
        assert_eq!(legacy.updated_within, UpdatedWithinFilter::Hours24);
        assert_eq!(
            legacy.extra.get("status[]").map(Vec::as_slice),
            Some(&["ongoing".to_owned(), "completed".to_owned()][..])
        );
    }

    #[test]
    fn canonical_cache_key_isolates_filters_and_coalesces_tag_order() {
        let empty_a = CatalogFilterQuery::default();
        let empty_b = CatalogFilterQuery {
            query: Some("   ".to_owned()),
            min_chapters: Some(0),
            ..CatalogFilterQuery::default()
        };
        assert_eq!(empty_a.canonical_cache_key(), empty_b.canonical_cache_key());

        let inc_ab = CatalogFilterQuery {
            include_tags: vec!["action".to_owned(), "comedy".to_owned()],
            ..CatalogFilterQuery::default()
        };
        let inc_ba = CatalogFilterQuery {
            include_tags: vec!["Comedy".to_owned(), "action".to_owned()],
            ..CatalogFilterQuery::default()
        };
        assert_eq!(inc_ab.canonical_cache_key(), inc_ba.canonical_cache_key());
        assert_ne!(empty_a.canonical_cache_key(), inc_ab.canonical_cache_key());

        let only_exc_action = CatalogFilterQuery {
            exclude_tags: vec!["action".to_owned()],
            ..CatalogFilterQuery::default()
        };
        let only_inc_action = CatalogFilterQuery {
            include_tags: vec!["action".to_owned()],
            ..CatalogFilterQuery::default()
        };
        assert_ne!(
            only_exc_action.canonical_cache_key(),
            only_inc_action.canonical_cache_key()
        );
    }

    #[test]
    fn build_filtered_url_clears_stale_params_and_resets_filtered_url_on_deselect() {
        let base = Url::parse("https://madara.example/").expect("valid url");
        let schema = SiteFilterSchema {
            filter_endpoint: Some("https://madara.example/?s=&post_type=wp-manga".to_owned()),
            include_tag_param: Some("genre[]".to_owned()),
            keyword_param: Some("s".to_owned()),
            ..SiteFilterSchema::default()
        };
        let filtered_cur =
            Url::parse("https://madara.example/genre/action/page/3/?genre[]=action&page=3")
                .expect("valid url");

        // Applying keyword + tag on Madara must not duplicate `s=`.
        let q = CatalogFilterQuery {
            query: Some("hero".to_owned()),
            include_tags: vec!["comedy".to_owned()],
            ..CatalogFilterQuery::default()
        };
        let (built, mask) = build_filtered_catalog_url(
            &base,
            Some(&filtered_cur),
            CmsKind::Madara,
            None,
            None,
            &schema,
            &q,
            1,
        )
        .expect("build url");
        assert!(!mask.include_tags);
        let s_vals: Vec<String> = built
            .query_pairs()
            .filter(|(k, _)| k == "s")
            .map(|(_, v)| v.into_owned())
            .collect();
        assert_eq!(s_vals, vec!["hero"]);
        assert!(built.as_str().contains("genre%5B%5D=comedy"));

        // Deselecting all tags resets filtered current_url back to unfiltered base_url.
        let (reset_url, reset_mask) = build_filtered_catalog_url(
            &base,
            Some(&filtered_cur),
            CmsKind::Madara,
            None,
            None,
            &schema,
            &CatalogFilterQuery::default(),
            1,
        )
        .expect("reset url");
        assert_eq!(reset_url.as_str(), "https://madara.example/");
        assert!(!reset_mask.any());
    }

    #[test]
    fn client_side_tag_matching_handles_vietnamese_diacritics_and_avoids_false_substrings() {
        let schema = SiteFilterSchema {
            tags: vec![
                FilterTagOption {
                    id: "ngon-tinh".to_owned(),
                    label: "Ngôn Tình".to_owned(),
                    url: None,
                },
                FilterTagOption {
                    id: "man".to_owned(),
                    label: "Man".to_owned(),
                    url: None,
                },
            ],
            ..SiteFilterSchema::default()
        };
        let filters = CatalogFilterQuery {
            include_tags: vec!["ngon-tinh".to_owned()],
            exclude_tags: vec!["man".to_owned()],
            ..CatalogFilterQuery::default()
        };
        let unhandled = UnhandledFilterMask {
            include_tags: true,
            exclude_tags: true,
            ..UnhandledFilterMask::default()
        };
        let mut entries = vec![
            sample_entry("romance-ngon-tinh", vec!["Ngôn Tình", "Romance"]),
            sample_entry("unaccented-match", vec!["Ngon Tinh", "Comedy"]),
            sample_entry("excluded-man", vec!["Ngôn Tình", "Man"]),
        ];
        filter_entries_client_side(&mut entries, &schema, &filters, unhandled);
        let titles: Vec<&str> = entries.iter().map(|e| e.title.as_str()).collect();
        assert_eq!(
            titles,
            vec!["romance-ngon-tinh", "unaccented-match"],
            "excluding 'man' must not falsely exclude 'Romance', while diacritics must match"
        );
    }

    #[test]
    fn mangadex_and_truyenqq_adapters_route_and_deselect_tags() {
        // 1. MangaDex: resolves tag labels to UUIDs, pushes updatedAtSince, respects order=createdAt
        let md_base = Url::parse("https://mangadex.org").expect("valid url");
        let md_schema = crate::source::mangadex::mangadex_filter_schema();
        assert_eq!(md_schema.extra_axes[0].options[0].value, "");
        let mut md_extra = BTreeMap::new();
        md_extra.insert("order".to_owned(), vec!["createdAt".to_owned()]);
        let md_filters = CatalogFilterQuery {
            include_tags: vec!["Action".to_owned(), "Isekai".to_owned()],
            exclude_tags: vec!["Horror".to_owned()],
            updated_within: UpdatedWithinFilter::Days7,
            extra: md_extra,
            ..CatalogFilterQuery::default()
        };
        let (md_url, md_mask) = build_filtered_catalog_url(
            &md_base,
            None,
            CmsKind::BuiltInAdapter,
            Some("mangadex"),
            None,
            &md_schema,
            &md_filters,
            1,
        )
        .expect("mangadex filtered url");
        assert!(!md_mask.include_tags && !md_mask.exclude_tags && !md_mask.updated_within);
        assert!(
            md_url
                .as_str()
                .contains("includedTags%5B%5D=391b0423-d847-456f-aff0-8b0cfc03066b")
        );
        assert!(
            md_url
                .as_str()
                .contains("includedTags%5B%5D=ace04997-f6bd-436e-b261-779182193d3d")
        );
        assert!(md_url.as_str().contains("order=createdAt"));
        assert!(md_url.as_str().contains("updatedAtSince="));

        // 2. TruyenQQ: status="0" (Ongoing) stays active, deselection resets filtered URL
        let tqq_base = Url::parse("https://truyenqq.com.vn").expect("valid url");
        let tqq_schema =
            crate::source::truyenqq::truyenqq_filter_schema("https://truyenqq.com.vn", None, None);
        let mut tqq_extra = BTreeMap::new();
        tqq_extra.insert("status".to_owned(), vec!["0".to_owned()]);
        let tqq_ongoing = CatalogFilterQuery {
            include_tags: vec!["action".to_owned()],
            extra: tqq_extra,
            ..CatalogFilterQuery::default()
        };
        let (tqq_url, _) = build_filtered_catalog_url(
            &tqq_base,
            None,
            CmsKind::BuiltInAdapter,
            Some("truyenqq"),
            None,
            &tqq_schema,
            &tqq_ongoing,
            1,
        )
        .expect("truyenqq filtered url");
        assert!(tqq_url.as_str().contains("category=26"));
        assert!(tqq_url.as_str().contains("status=0"));

        let (tqq_reset, _) = build_filtered_catalog_url(
            &tqq_base,
            Some(&tqq_url),
            CmsKind::BuiltInAdapter,
            Some("truyenqq"),
            None,
            &tqq_schema,
            &CatalogFilterQuery::default(),
            1,
        )
        .expect("truyenqq reset url");
        assert_eq!(
            tqq_reset.as_str(),
            "https://truyenqq.com.vn/truyen-moi-cap-nhat.html"
        );
    }

    #[test]
    fn moetruyen_and_generic_adapters_route_tags_and_extract_card_genres() {
        // 3. MoeTruyen: routes single tag to /genres/<slug> and resets cleanly to /manga
        let moe_base = Url::parse("https://moetruyen.net").expect("valid url");
        let moe_schema = crate::source::moetruyen::moetruyen_filter_schema(&moe_base, None);
        let moe_tag = CatalogFilterQuery {
            include_tags: vec!["action".to_owned()],
            ..CatalogFilterQuery::default()
        };
        let (moe_url, moe_mask) = build_filtered_catalog_url(
            &moe_base,
            None,
            CmsKind::BuiltInAdapter,
            Some("moetruyen"),
            None,
            &moe_schema,
            &moe_tag,
            1,
        )
        .expect("moetruyen tag url");
        assert_eq!(moe_url.as_str(), "https://moetruyen.net/genres/action");
        assert!(!moe_mask.include_tags);

        let (moe_reset, _) = build_filtered_catalog_url(
            &moe_base,
            Some(&moe_url),
            CmsKind::BuiltInAdapter,
            Some("moetruyen"),
            None,
            &moe_schema,
            &CatalogFilterQuery::default(),
            1,
        )
        .expect("moetruyen reset url");
        assert_eq!(moe_reset.as_str(), "https://moetruyen.net/manga");

        // 4. GenericSource: extracts card genres and accepts 1-3 entries on filtered tag pages
        let filtered_html = r#"<html><body>
          <div class="manga-card">
            <a href="/manga/alpha" title="Alpha"><img src="/covers/a.jpg" /></a>
            <div class="genres"><a href="/genre/action">Action</a><a href="/genre/mecha">Mecha</a></div>
            <span class="latest-chapter">Chapter 42</span>
          </div>
        </body></html>"#;
        let generic_tag_url = Url::parse("https://demo.example/genre/action").expect("valid url");
        let parsed = crate::source::generic::GenericSource::parse_catalog_html(
            filtered_html,
            &generic_tag_url,
            crate::recognize::UrlKind::CatalogPage,
        )
        .expect("filtered page with 1 card must parse");
        assert_eq!(parsed.entries.len(), 1);
        assert_eq!(parsed.entries[0].genres, vec!["Action", "Mecha"]);
        assert_eq!(parsed.entries[0].chapter_count, Some(42));
    }
}
