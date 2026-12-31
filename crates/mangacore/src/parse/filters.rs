use std::collections::{BTreeMap, HashSet};
use std::sync::LazyLock;

use scraper::{ElementRef, Html, Selector};
use serde::{Deserialize, Serialize};
use url::Url;

use crate::catalog::parser::extract_chapter_number;
use crate::cms::CmsKind;
use crate::error::ScrapeError;
use crate::model::CatalogEntry;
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
static JSON_SCRIPT_SEL: LazyLock<Selector> = LazyLock::new(|| {
    Selector::parse(
        "script[type='application/json'], script#__NEXT_DATA__, script#__NUXT_DATA__, script#initial-data",
    )
    .expect("valid selector")
});

pub(crate) fn warmup_filter_statics() {
    let _ = (
        &*FORM_SEL,
        &*SELECT_SEL,
        &*OPTION_SEL,
        &*CHECKBOX_SEL,
        &*LABEL_SEL,
        &*LINK_SEL,
        &*JSON_SCRIPT_SEL,
    );
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FilterTagOption {
    pub id: String,
    pub label: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub url: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
#[non_exhaustive]
pub enum FilterAxisKind {
    #[default]
    SingleSelect,
    MultiSelect,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FilterOptionItem {
    pub value: String,
    pub label: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FilterAxis {
    pub key: String,
    pub label: String,
    #[serde(default)]
    pub kind: FilterAxisKind,
    pub options: Vec<FilterOptionItem>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
#[non_exhaustive]
pub enum UpdatedWithinFilter {
    #[default]
    Any,
    #[serde(rename = "last_24h", alias = "hours24", alias = "24h")]
    Hours24,
    #[serde(rename = "last_7d", alias = "days7", alias = "7d")]
    Days7,
    #[serde(rename = "last_30d", alias = "days30", alias = "30d")]
    Days30,
    #[serde(rename = "last_365d", alias = "days365", alias = "365d")]
    Days365,
}

impl UpdatedWithinFilter {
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

#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct SiteFilterSchema {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub filter_endpoint: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub include_tag_param: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub exclude_tag_param: Option<String>,
    pub comma_joined_tags: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub min_chapters_param: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub keyword_param: Option<String>,
    pub tags: Vec<FilterTagOption>,
    pub extra_axes: Vec<FilterAxis>,
}

impl SiteFilterSchema {
    #[must_use]
    pub fn has_routable_tags(&self) -> bool {
        self.include_tag_param.is_some() || self.tags.iter().any(|t| t.url.is_some())
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct CatalogFilterQuery {
    pub query: Option<String>,
    #[serde(
        alias = "include_tags",
        alias = "tags",
        alias = "genres",
        deserialize_with = "deserialize_string_vec_or_null"
    )]
    pub include_tags: Vec<String>,
    #[serde(
        alias = "exclude_tags",
        deserialize_with = "deserialize_string_vec_or_null"
    )]
    pub exclude_tags: Vec<String>,
    #[serde(alias = "min_chapters")]
    pub min_chapters: Option<u32>,
    #[serde(
        alias = "updated_within",
        deserialize_with = "deserialize_updated_within_or_null"
    )]
    pub updated_within: UpdatedWithinFilter,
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

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
#[expect(
    clippy::struct_excessive_bools,
    reason = "internal bitmask of independent unhandled filter dimensions"
)]
pub struct UnhandledFilterMask {
    pub include_tags: bool,
    pub exclude_tags: bool,
    pub min_chapters: bool,
    pub updated_within: bool,
}

impl UnhandledFilterMask {
    #[must_use]
    pub const fn any(self) -> bool {
        self.include_tags || self.exclude_tags || self.min_chapters || self.updated_within
    }
}

#[must_use]
pub fn extract_filter_schema_from_html(
    html: &str,
    page_url: &Url,
    cms_kind: Option<CmsKind>,
) -> SiteFilterSchema {
    let doc = Html::parse_document(html);
    let base = crate::parse::dom::effective_base_url(&doc, page_url);
    let detected = cms_kind.or_else(|| crate::cms::detect_cms_from_html(&doc, html));
    extract_generic_filter_schema(&doc, &base, detected)
}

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

    let standalone_checkboxes: Vec<ElementRef<'_>> = doc.select(&CHECKBOX_SEL).collect();
    if !standalone_checkboxes.is_empty() {
        extract_checkbox_tags_from_doc(doc, &standalone_checkboxes, &mut schema);
    }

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
            let has_advanced_filter = doc.select(&LINK_SEL).any(|a| {
                a.value()
                    .attr("href")
                    .is_some_and(|h| h.to_ascii_lowercase().contains("tim-truyen-nang-cao"))
            }) || doc.select(&FORM_SEL).any(|f| {
                f.value()
                    .attr("action")
                    .is_some_and(|a| a.to_ascii_lowercase().contains("tim-truyen-nang-cao"))
            });
            if has_advanced_filter {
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
        }
        _ => {}
    }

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
        if let Some((param_key, param_val)) = extract_query_tag_pair(&u) {
            let label = extract_anchor_tag_label(a);
            let char_len = label.chars().count();
            if (1..=48).contains(&char_len) {
                if schema.include_tag_param.is_none() {
                    schema.include_tag_param = Some(param_key);
                }
                if schema.filter_endpoint.is_none() {
                    let mut endpoint = u.clone();
                    endpoint.set_query(None);
                    endpoint.set_fragment(None);
                    schema.filter_endpoint = Some(endpoint.into());
                }
                let lower_label = label.to_lowercase();
                if seen_labels.insert(lower_label) {
                    schema.tags.push(FilterTagOption {
                        id: param_val,
                        label,
                        url: Some(u.into()),
                    });
                    if schema.tags.len() >= 120 {
                        break;
                    }
                }
            }
            continue;
        }
        if ![
            "/genre/",
            "/genres/",
            "/the-loai/",
            "/tim-truyen/",
            "/manga-genre/",
            "/tag/",
            "/tags/",
            "/category/",
            "/danh-muc/",
            "/fenlei/",
            "/leibie/",
            "/theme/",
            "/themes/",
            "/booklist/",
            "/series-type/",
            "/demographic/",
            "/collection/",
            "/genero/",
            "/generos/",
            "/categorie/",
            "/kategori/",
            "/keyword/",
            "/label/",
            "/zhanr/",
            "/tegi/",
        ]
        .iter()
        .any(|p| path_low.contains(p))
        {
            continue;
        }
        let label = extract_anchor_tag_label(a);
        let char_len = label.chars().count();
        if !(1..=48).contains(&char_len) {
            continue;
        }
        let lower_label = label.to_lowercase();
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

    extract_embedded_json_filter_schema(doc, base, &mut schema);

    schema
}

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

fn extract_query_tag_pair(u: &Url) -> Option<(String, String)> {
    let pairs: Vec<(String, String)> = u
        .query_pairs()
        .map(|(k, v)| (k.into_owned(), v.trim().to_owned()))
        .filter(|(_, v)| !v.is_empty())
        .collect();
    if pairs.is_empty() || pairs.len() > 3 {
        return None;
    }
    for (key, val) in pairs {
        let key_low = key.to_ascii_lowercase();
        let is_tag_key = matches!(
            key_low.as_str(),
            "genre"
                | "genre[]"
                | "genres"
                | "genres[]"
                | "genres_in"
                | "genre_in"
                | "include_genres"
                | "include_genres[]"
                | "included_genres"
                | "included_genres[]"
                | "tag"
                | "tag[]"
                | "tags"
                | "tags[]"
                | "tags_in"
                | "tag_in"
                | "include_tags"
                | "include_tags[]"
                | "category"
                | "category[]"
                | "categories"
                | "categories[]"
                | "the-loai"
                | "includedtags[]"
                | "included_tags[]"
        );
        if is_tag_key && val.chars().count() <= 64 {
            return Some((key, val));
        }
    }
    None
}

fn extract_anchor_tag_label(a: ElementRef<'_>) -> String {
    let parts: Vec<String> = a
        .text()
        .map(clean_text)
        .filter(|part| !part.is_empty())
        .collect();
    let keep = if parts.len() >= 2
        && parts
            .last()
            .is_some_and(|last| is_trailing_tag_count_token(last))
    {
        &parts[..parts.len() - 1]
    } else {
        &parts[..]
    };
    crate::encoding::normalize_nfc_display(&clean_text(&keep.join(" ")))
}

fn is_trailing_tag_count_token(raw: &str) -> bool {
    let trimmed = raw
        .trim()
        .trim_start_matches(['(', '['])
        .trim_end_matches([')', ']']);
    if trimmed.is_empty() {
        return false;
    }
    let core = trimmed
        .strip_suffix(['k', 'K', 'm', 'M', '+'])
        .unwrap_or(trimmed);
    !core.is_empty()
        && core.chars().any(|c| c.is_ascii_digit())
        && core
            .chars()
            .all(|c| c.is_ascii_digit() || matches!(c, ',' | '.'))
}

fn extract_embedded_json_filter_schema(doc: &Html, base: &Url, schema: &mut SiteFilterSchema) {
    for script in doc.select(&JSON_SCRIPT_SEL) {
        let raw = script.text().collect::<String>();
        let trimmed = raw.trim();
        if trimmed.is_empty()
            || trimmed.len() > 1_500_000
            || (!trimmed.starts_with('{') && !trimmed.starts_with('['))
        {
            continue;
        }
        if let Ok(val) = serde_json::from_str::<serde_json::Value>(trimmed) {
            walk_json_filter_schema(&val, base, 0, schema);
        }
    }
}

fn walk_json_filter_schema(
    val: &serde_json::Value,
    base: &Url,
    depth: usize,
    schema: &mut SiteFilterSchema,
) {
    if depth > 6 {
        return;
    }
    let Some(map) = val.as_object() else {
        return;
    };
    for (key, child) in map {
        let key_low = key.to_ascii_lowercase();
        if matches!(
            key_low.as_str(),
            "genres" | "tags" | "categories" | "themes"
        ) {
            if let Some(arr) = child.as_array() {
                append_json_taxonomy_tags(arr, base, schema);
            } else if child.is_object() {
                walk_json_filter_schema(child, base, depth + 1, schema);
            }
            continue;
        }
        if matches!(
            key_low.as_str(),
            "statuses" | "types" | "demographics" | "formats" | "sorts" | "orders"
        ) {
            if let Some(arr) = child.as_array() {
                append_json_filter_axis(&key_low, arr, schema);
            }
            continue;
        }
        if child.is_object()
            && !matches!(
                key_low.as_str(),
                "queries" | "items" | "manga" | "mangas" | "comics" | "data"
            )
        {
            walk_json_filter_schema(child, base, depth + 1, schema);
        }
    }
}

fn json_scalar_string(v: &serde_json::Value) -> Option<String> {
    match v {
        serde_json::Value::String(s) => {
            let trimmed = s.trim();
            (!trimmed.is_empty()).then(|| trimmed.to_owned())
        }
        serde_json::Value::Number(n) => Some(n.to_string()),
        _ => None,
    }
}

fn append_json_taxonomy_tags(arr: &[serde_json::Value], base: &Url, schema: &mut SiteFilterSchema) {
    if arr.len() < 3 {
        return;
    }
    let mut parsed = Vec::new();
    for item in arr {
        let Some(obj) = item.as_object() else {
            continue;
        };
        if obj.contains_key("synopsis")
            || obj.contains_key("poster")
            || obj.contains_key("chapters")
            || obj.contains_key("latestChapter")
        {
            return;
        }
        let Some(label) = ["label", "name", "title"]
            .iter()
            .find_map(|k| obj.get(*k).and_then(serde_json::Value::as_str))
            .map(clean_text)
            .filter(|s| !s.is_empty() && s.chars().count() <= 48)
        else {
            continue;
        };
        let Some(id) = ["id", "slug", "value"]
            .iter()
            .find_map(|k| obj.get(*k).and_then(json_scalar_string))
            .filter(|s| s.chars().count() <= 64)
        else {
            continue;
        };
        let url = ["url", "href"]
            .iter()
            .find_map(|k| obj.get(*k).and_then(serde_json::Value::as_str))
            .and_then(|raw| abs_url(base, raw))
            .map(String::from);
        parsed.push(FilterTagOption { id, label, url });
    }
    if parsed.len() < 3 {
        return;
    }
    let mut seen_ids: HashSet<String> = schema
        .tags
        .iter()
        .map(|t| t.id.to_ascii_lowercase())
        .collect();
    let mut seen_labels: HashSet<String> = schema
        .tags
        .iter()
        .map(|t| t.label.to_ascii_lowercase())
        .collect();
    for tag in parsed {
        let id_low = tag.id.to_ascii_lowercase();
        let lbl_low = tag.label.to_ascii_lowercase();
        if seen_ids.insert(id_low) && seen_labels.insert(lbl_low) {
            schema.tags.push(tag);
            if schema.tags.len() >= 120 {
                break;
            }
        }
    }
}

fn append_json_filter_axis(key: &str, arr: &[serde_json::Value], schema: &mut SiteFilterSchema) {
    if arr.len() < 2
        || schema
            .extra_axes
            .iter()
            .any(|a| a.key.eq_ignore_ascii_case(key))
    {
        return;
    }
    let mut options = vec![FilterOptionItem {
        value: String::new(),
        label: "Any".to_owned(),
    }];
    let mut seen = HashSet::from([String::new()]);
    for item in arr {
        let pair = if let Some(obj) = item.as_object() {
            let val = ["id", "value", "slug"]
                .iter()
                .find_map(|k| obj.get(*k).and_then(json_scalar_string));
            let lbl = ["label", "name", "title"]
                .iter()
                .find_map(|k| obj.get(*k).and_then(serde_json::Value::as_str))
                .map(clean_text);
            val.zip(lbl)
        } else if let Some(tuple) = item.as_array()
            && tuple.len() >= 2
        {
            let val = tuple.first().and_then(json_scalar_string);
            let lbl = tuple
                .get(1)
                .and_then(serde_json::Value::as_str)
                .map(clean_text);
            val.zip(lbl)
        } else {
            None
        };
        if let Some((value, label)) = pair
            && !value.is_empty()
            && !label.is_empty()
            && label.chars().count() <= 48
            && seen.insert(value.clone())
        {
            options.push(FilterOptionItem { value, label });
            if options.len() >= 40 {
                break;
            }
        }
    }
    if options.len() >= 3 {
        let kind = if matches!(key, "sorts" | "orders") {
            FilterAxisKind::SingleSelect
        } else {
            FilterAxisKind::MultiSelect
        };
        schema.extra_axes.push(FilterAxis {
            key: key.to_owned(),
            label: humanize_axis_key(key),
            kind,
            options,
        });
    }
}

fn extract_checkbox_tags_from_doc(
    doc: &Html,
    checkboxes: &[ElementRef<'_>],
    schema: &mut SiteFilterSchema,
) {
    let mut labels_by_for: BTreeMap<String, String> = BTreeMap::new();
    if checkboxes.iter().any(|cb| cb.value().attr("id").is_some()) {
        for lbl in doc.select(&LABEL_SEL) {
            if let Some(for_id) = lbl.value().attr("for") {
                let txt = clean_text(&lbl.text().collect::<String>());
                if !txt.is_empty() {
                    labels_by_for.insert(for_id.to_owned(), txt);
                }
            }
        }
    }
    append_checkbox_tags(checkboxes, &labels_by_for, schema);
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
    append_checkbox_tags(checkboxes, &labels_by_for, schema);
}

fn append_checkbox_tags(
    checkboxes: &[ElementRef<'_>],
    labels_by_for: &BTreeMap<String, String>,
    schema: &mut SiteFilterSchema,
) {
    let mut seen_ids: HashSet<String> = schema
        .tags
        .iter()
        .map(|t| t.id.to_ascii_lowercase())
        .collect();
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
        if label.is_empty() || label.chars().count() > 42 {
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
            if seen_ids.insert(val.to_ascii_lowercase()) {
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
    let selects: Vec<ElementRef<'_>> = doc.select(&SELECT_SEL).collect();
    if selects.is_empty() {
        return Vec::new();
    }
    let mut labels_by_for: BTreeMap<String, String> = BTreeMap::new();
    if selects.iter().any(|s| s.value().attr("id").is_some()) {
        for lbl in doc.select(&LABEL_SEL) {
            if let Some(for_id) = lbl.value().attr("for") {
                let txt = clean_text(&lbl.text().collect::<String>());
                if !txt.is_empty() {
                    labels_by_for.insert(for_id.to_owned(), txt);
                }
            }
        }
    }

    let mut axes = Vec::new();
    for sel_el in selects {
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
            if label.is_empty() || label.chars().count() > 48 {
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
    for default_axis in
        crate::signatures::embedded_signatures().default_filter_axes("filter.default_axes.a")
    {
        let is_status = default_axis.key.contains("status");
        let is_order = default_axis.key.contains("order") || default_axis.key.contains("sort");
        let already_present = if is_status {
            axes.iter().any(|a| a.key.contains("status"))
        } else if is_order {
            axes.iter()
                .any(|a| a.key.contains("order") || a.key.contains("sort"))
        } else {
            axes.iter().any(|a| a.key == default_axis.key)
        };
        if !already_present {
            axes.push(default_axis);
        }
    }
}

fn humanize_axis_key(raw: &str) -> String {
    let bare = raw.trim_end_matches("[]").trim_matches('_');
    match bare.to_ascii_lowercase().as_str() {
        "status" | "tinh-trang" | "state" | "end" | "finish" | "complete" => "Status".to_owned(),
        "sort" | "order" | "orderby" | "m_orderby" | "sap-xep" | "sortby" | "order_by" => {
            "Sort".to_owned()
        }
        "country" | "quoc-gia" | "type" => "Type / Country".to_owned(),
        "gender" | "doi-tuong" | "demographic" | "audience" => "Target".to_owned(),
        "year" | "nam" | "release" => "Year".to_owned(),
        "area" | "region" => "Region".to_owned(),
        "lang" | "language" => "Language".to_owned(),
        "cate" | "category" => "Category".to_owned(),
        other => {
            let mut chars = other.replace(['_', '-'], " ").chars().collect::<Vec<_>>();
            if let Some(first) = chars.first_mut() {
                *first = first.to_ascii_uppercase();
            }
            chars.into_iter().collect()
        }
    }
}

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
    let _ = parser_ref;

    let mut unhandled = UnhandledFilterMask {
        include_tags: !filters.include_tags.is_empty(),
        exclude_tags: !filters.exclude_tags.is_empty(),
        min_chapters: filters.min_chapters.unwrap_or(0) > 0,
        updated_within: filters.updated_within != UpdatedWithinFilter::Any,
    };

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
        if !filters.extra.is_empty()
            || (filters.min_chapters.unwrap_or(0) > 0 && schema.min_chapters_param.is_some())
        {
            strip_managed_query_params(&mut tag_url, schema, filters, None);
            let mut pairs = tag_url.query_pairs_mut();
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
            append_generic_page(&mut tag_url, kind, page_num);
        }
        return Ok((tag_url, unhandled));
    }

    if let Some(q) = clean_q
        && filters.include_tags.is_empty()
        && filters.exclude_tags.is_empty()
        && filters.min_chapters.is_none_or(|n| n == 0)
        && filters.extra.is_empty()
        && let Some(tmpl) = search_template.filter(|t| t.contains("{query}"))
    {
        let encoded: String = url::form_urlencoded::byte_serialize(q.as_bytes()).collect();
        let has_page_slot = tmpl.contains("{page}");
        let raw = if has_page_slot {
            tmpl.replace("{query}", &encoded)
                .replace("{page}", &page_num.to_string())
        } else {
            tmpl.replace("{query}", &encoded)
        };
        let mut u = Url::parse(&raw).map_err(|e| ScrapeError::InvalidUrl(e.to_string()))?;
        if page_num > 1 && !has_page_slot {
            append_generic_page(&mut u, kind, page_num);
        }
        return Ok((u, unhandled));
    }

    let derived_tag_endpoint = (!filters.include_tags.is_empty()).then(|| {
        find_schema_tag(schema, &filters.include_tags[0])
            .and_then(|t| t.url.as_deref())
            .and_then(|raw| Url::parse(raw).ok())
            .filter(|u| u.query().is_some())
            .map(|mut u| {
                u.set_query(None);
                u.set_fragment(None);
                u
            })
    });

    let mut target = if !filters.is_empty()
        && let Some(ep) = schema.filter_endpoint.as_deref()
        && let Ok(u) = Url::parse(ep)
    {
        if u.path() == "/"
            && let Some(Some(tag_ep)) = derived_tag_endpoint
            && tag_ep.path() != "/"
        {
            tag_ep
        } else {
            u
        }
    } else if let Some(Some(tag_ep)) = derived_tag_endpoint {
        tag_ep
    } else if let Some(cur) = current_url {
        if filters.is_empty() && is_filtered_or_tag_url(cur, schema) {
            base_url.clone()
        } else {
            cur.clone()
        }
    } else {
        base_url.clone()
    };

    if matches!(kind, CmsKind::Madara | CmsKind::MangaThemesia) {
        strip_wp_page_segment(&mut target);
    }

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
        "/tim-truyen/",
        "/leibie/",
        "/theme/",
        "/themes/",
        "/booklist/",
        "/series-type/",
        "/demographic/",
        "/collection/",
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

pub(crate) fn append_generic_page(url: &mut Url, kind: CmsKind, page_num: u32) {
    if page_num <= 1 {
        return;
    }
    if let Some(tmpl) = crate::parse::pagination::template_from_numbered_url(url)
        && let Ok(replaced) = Url::parse(&tmpl.replace("{page}", &page_num.to_string()))
    {
        *url = replaced;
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

fn is_rfc4122_uuid(raw: &str) -> bool {
    let b = raw.as_bytes();
    if b.len() != 36 {
        return false;
    }
    b.iter().enumerate().all(|(i, c)| match i {
        8 | 13 | 18 | 23 => *c == b'-',
        _ => c.is_ascii_hexdigit(),
    })
}

fn is_opaque_tag_id(raw: &str) -> bool {
    let trimmed = raw.trim();
    trimmed.bytes().all(|b| b.is_ascii_digit()) || is_rfc4122_uuid(trimmed)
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

#[must_use]
pub fn estimate_age_hours_from_label(_raw: &str) -> Option<u64> {
    None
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
    fn generic_filter_routing_handles_tags_and_card_genres_without_domain_rules() {
        let base = Url::parse("https://demo.example").expect("valid url");
        let schema = SiteFilterSchema {
            tags: vec![FilterTagOption {
                id: "action".to_owned(),
                label: "Action".to_owned(),
                url: Some("https://demo.example/genre/action".to_owned()),
            }],
            ..SiteFilterSchema::default()
        };
        let query = CatalogFilterQuery {
            include_tags: vec!["action".to_owned()],
            ..CatalogFilterQuery::default()
        };
        let (tag_url, mask) = build_filtered_catalog_url(
            &base,
            None,
            CmsKind::UniversalHeuristic,
            None,
            None,
            &schema,
            &query,
            1,
        )
        .expect("generic single tag url");
        assert_eq!(
            tag_url.as_str(),
            "https://demo.example/genre/action",
            "single tag without form param should route directly to discovered tag link"
        );
        assert!(
            !mask.include_tags,
            "single tag route must be marked handled server-side"
        );

        let filtered_html = r#"<html><body>
          <div class="manga-card">
            <a href="/manga/alpha" title="Alpha"><img src="/covers/a.jpg" /></a>
            <div class="genres"><a href="/genre/action">Action</a><a href="/genre/mecha">Mecha</a></div>
            <span class="latest-chapter">Chapter 42</span>
          </div>
        </body></html>"#;
        let generic_tag_url = Url::parse("https://demo.example/genre/action").expect("valid url");
        let parsed = crate::catalog::parser::parse_catalog_html(
            filtered_html,
            &generic_tag_url,
            crate::recognize::UrlKind::CatalogPage,
        )
        .expect("filtered page with 1 card must parse");
        assert_eq!(
            parsed.entries.len(),
            1,
            "filtered catalog page should accept a single card"
        );
        assert_eq!(
            parsed.entries[0].genres,
            vec!["Action", "Mecha"],
            "generic card genres must be extracted"
        );
        assert_eq!(
            parsed.entries[0].chapter_count,
            Some(42),
            "generic card latest chapter count must be parsed"
        );
    }

    #[test]
    fn search_template_handles_page_slot_and_keyword_param_precedence() {
        let base = Url::parse("https://demo.invalid/").expect("url");
        let schema = SiteFilterSchema {
            keyword_param: Some("s".to_owned()),
            ..SiteFilterSchema::default()
        };
        let query = CatalogFilterQuery {
            query: Some("hero".to_owned()),
            ..CatalogFilterQuery::default()
        };

        let (paged_url, _) = build_filtered_catalog_url(
            &base,
            None,
            CmsKind::UniversalHeuristic,
            None,
            Some("https://demo.invalid/search/page-{page}.html?q={query}"),
            &schema,
            &query,
            3,
        )
        .expect("paged template");
        assert_eq!(
            paged_url.as_str(),
            "https://demo.invalid/search/page-3.html?q=hero"
        );

        let mut trang_url = Url::parse("https://demo.invalid/search?q=hero&trang=1").expect("url");
        append_generic_page(&mut trang_url, CmsKind::UniversalHeuristic, 2);
        assert_eq!(
            trang_url.as_str(),
            "https://demo.invalid/search?q=hero&trang=2"
        );
    }
}
