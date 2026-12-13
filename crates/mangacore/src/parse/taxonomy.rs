// Copyright (c) 2025-2026 RtMaga (DUXGVEB). Source-available, not Open Source.
// See LICENSE and COPYRIGHT.md in the repository root for permitted uses and restrictions.

//! Domain-agnostic taxonomy discovery (Part 11.4), NFKC/diacritic-stripped tag normalization,
//! `OpenSearch` template parsing, and `GET` `<form>` filter parsing & effectiveness validation
//! (Part 11.5).

use std::collections::{BTreeMap, HashMap, HashSet};
use std::sync::LazyLock;

use scraper::{Html, Selector};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use unicode_normalization::UnicodeNormalization;
use url::Url;

use crate::http::HttpClient;
use crate::model::CatalogEntry;
use crate::network_foundation::{resolve_and_normalize_href, url_comparison_key};
use crate::parse::dom::clean_text;
use crate::parse::meta::sanitize_tag_label;
use crate::signatures::embedded_signatures;

static LINK_SEL: LazyLock<Selector> =
    LazyLock::new(|| Selector::parse("a[href]").expect("valid anchor selector"));
static LD_JSON_SEL: LazyLock<Selector> = LazyLock::new(|| {
    Selector::parse(r#"script[type="application/ld+json"]"#).expect("valid ld+json selector")
});
static OPENSEARCH_LINK_SEL: LazyLock<Selector> = LazyLock::new(|| {
    Selector::parse(
        r#"link[rel="search"][type*="opensearchdescription" i][href], link[rel="search"][href]"#,
    )
    .expect("valid opensearch link selector")
});
static FORM_SEL: LazyLock<Selector> =
    LazyLock::new(|| Selector::parse("form").expect("valid form selector"));
static SELECT_SEL: LazyLock<Selector> =
    LazyLock::new(|| Selector::parse("select[name]").expect("valid select selector"));
static OPTION_SEL: LazyLock<Selector> =
    LazyLock::new(|| Selector::parse("option").expect("valid option selector"));
static INPUT_SEL: LazyLock<Selector> =
    LazyLock::new(|| Selector::parse("input[name]").expect("valid input selector"));
static LABEL_SEL: LazyLock<Selector> =
    LazyLock::new(|| Selector::parse("label").expect("valid label selector"));

/// Normalizes a tag/genre label for case- and diacritic-insensitive matching while callers keep
/// the original display label untouched (P6.2: NFKC + NFD combining-mark strip + lowercase).
#[must_use]
pub fn normalize_tag_for_matching(raw: &str) -> String {
    let nfkc: String = raw.nfkc().collect();
    let mut stripped = String::with_capacity(nfkc.len());
    let mut prev_space = true;
    for ch in nfkc.nfd() {
        // Skip Unicode combining diacritical marks (Mn category range + common combining blocks).
        if is_combining_mark(ch) {
            continue;
        }
        let mapped = match ch {
            'đ' | 'Đ' => 'd',
            other => other,
        };
        if mapped.is_whitespace() || matches!(mapped, '-' | '_' | '/') {
            if !prev_space {
                stripped.push(' ');
                prev_space = true;
            }
        } else {
            for lc in mapped.to_lowercase() {
                stripped.push(lc);
            }
            prev_space = false;
        }
    }
    stripped.trim().to_owned()
}

fn is_combining_mark(ch: char) -> bool {
    let cp = u32::from(ch);
    matches!(
        cp,
        0x0300..=0x036F | 0x1AB0..=0x1AFF | 0x1DC0..=0x1DFF | 0x20D0..=0x20FF | 0xFE20..=0xFE2F
    )
}

/// Discovered taxonomy term (genre, tag, category, demographic, theme).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TaxonomyTerm {
    /// Extracted URL slug or parameter value identifying this term.
    pub slug: String,
    /// Original sanitized human-readable display label (never stripped of diacritics).
    pub display_label: String,
    /// NFKC + diacritic-stripped lowercase key for deduplication and matching.
    pub normalized_key: String,
    /// Concrete canonical URL for this taxonomy listing page.
    pub url: Url,
}

/// Learned URL template for synthesizing listing URLs from arbitrary taxonomy slugs (UP5).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TaxonomyTemplate {
    /// Template containing `{slug}` placeholder (e.g. `https://host/genre/{slug}`).
    pub template: String,
    /// Prefix before `{slug}` (used for matching links on series pages).
    pub prefix: String,
    /// Suffix after `{slug}` (e.g. `"/"` or `""`).
    pub suffix: String,
    /// Number of distinct taxonomy links supporting this induced template.
    pub sample_count: usize,
}

impl TaxonomyTemplate {
    /// Synthesizes a concrete taxonomy listing [`Url`] for `slug`.
    #[must_use]
    pub fn synthesize(&self, slug: &str) -> Option<Url> {
        let clean_slug = slug.trim().trim_matches('/');
        if clean_slug.is_empty() {
            return None;
        }
        let raw = self.template.replace("{slug}", clean_slug);
        Url::parse(&raw).ok()
    }

    /// Returns `Some(slug)` when `url` matches this learned taxonomy template shape.
    #[must_use]
    pub fn extract_slug(&self, url: &Url) -> Option<String> {
        let full = url.as_str();
        let rest = full.strip_prefix(&self.prefix)?;
        let candidate = if self.suffix.is_empty() {
            rest.trim_end_matches('/')
        } else {
            rest.strip_suffix(&self.suffix)
                .unwrap_or_else(|| rest.trim_end_matches('/'))
        };
        let trimmed = candidate.trim_matches('/');
        if trimmed.is_empty() || trimmed.contains('?') || trimmed.contains('#') {
            return None;
        }
        Some(trimmed.to_owned())
    }
}

/// Output of scanning a catalog/home/all-genres HTML document for taxonomy links and URL templates.
#[derive(Debug, Clone, Default)]
pub struct TaxonomyDiscovery {
    /// Deduplicated discovered taxonomy terms preserving original display labels.
    pub terms: Vec<TaxonomyTerm>,
    /// Learned `{slug}` URL templates ranked by supporting sample count descending.
    pub templates: Vec<TaxonomyTemplate>,
}

/// Scans navigation, footer, sidebar, and directory links to collect multilingual taxonomy links
/// and induce reusable `{slug}` [`TaxonomyTemplate`]s (Part 11.4, UP5).
#[must_use]
pub fn discover_taxonomy_links_and_template(doc: &Html, base: &Url) -> TaxonomyDiscovery {
    let seg_tokens = &embedded_signatures().keywords().taxonomy_segments;
    let host = base.host_str().unwrap_or("").to_ascii_lowercase();

    let mut terms = Vec::new();
    let mut seen_keys = HashSet::new();
    let mut template_counts: HashMap<(String, String), usize> = HashMap::new();

    for link in doc.select(&LINK_SEL) {
        let Some(href) = link.value().attr("href") else {
            continue;
        };
        let Some(url) = resolve_and_normalize_href(href, base) else {
            continue;
        };
        if !url
            .host_str()
            .is_some_and(|h| h.eq_ignore_ascii_case(&host))
        {
            continue;
        }

        let Some((prefix, slug, suffix)) = split_taxonomy_url(&url, seg_tokens) else {
            continue;
        };
        let raw_label = link.text().collect::<String>();
        let Some(display_label) = sanitize_tag_label(&raw_label) else {
            continue;
        };
        let normalized_key = normalize_tag_for_matching(&display_label);
        if normalized_key.is_empty() {
            continue;
        }

        *template_counts.entry((prefix, suffix)).or_insert(0) += 1;

        if seen_keys.insert(normalized_key.clone()) {
            terms.push(TaxonomyTerm {
                slug,
                display_label,
                normalized_key,
                url,
            });
        }
    }

    let mut templates: Vec<TaxonomyTemplate> = template_counts
        .into_iter()
        .filter(|(_, count)| *count >= 2)
        .map(|((prefix, suffix), sample_count)| TaxonomyTemplate {
            template: format!("{prefix}{{slug}}{suffix}"),
            prefix,
            suffix,
            sample_count,
        })
        .collect();
    templates.sort_by(|a, b| {
        b.sample_count
            .cmp(&a.sample_count)
            .then_with(|| a.template.cmp(&b.template))
    });

    TaxonomyDiscovery { terms, templates }
}

/// Splits a taxonomy URL (path-based, nested path, or query-based) into `(prefix, slug, suffix)`.
fn split_taxonomy_url(url: &Url, seg_tokens: &[String]) -> Option<(String, String, String)> {
    // 1. Query-parameter taxonomy like `/list?genre=action` or `/browse?tag=fantasy`
    let mut query_pairs: Vec<(String, String)> = url
        .query_pairs()
        .map(|(k, v)| (k.into_owned(), v.into_owned()))
        .collect();
    if query_pairs.len() == 1 {
        let (key, val) = query_pairs.remove(0);
        let key_norm = normalize_tag_for_matching(&key);
        let key_match = seg_tokens
            .iter()
            .any(|t| normalize_tag_for_matching(t) == key_norm);
        if key_match && !val.trim().is_empty() {
            let full = url.as_str();
            let marker = format!("{key}=");
            if let Some(pos) = full.find(&marker) {
                let prefix = full[..pos + marker.len()].to_owned();
                return Some((prefix, val, String::new()));
            }
        }
    }

    // 2. Path-based or nested taxonomy like `/genre/action/`, `/category/comics/action/`, `/the-loai/hanh-dong`
    let raw_path = url.path();
    let had_trailing_slash = raw_path.ends_with('/') && raw_path.len() > 1;
    let segments: Vec<&str> = raw_path.split('/').filter(|s| !s.is_empty()).collect();
    if segments.len() < 2 {
        return None;
    }

    // Find the first taxonomy introducer segment that has at least one slug segment after it.
    let mut matched_idx = None;
    for (i, seg) in segments.iter().enumerate() {
        if i + 1 >= segments.len() {
            break;
        }
        let decoded = percent_decode_lossy(seg);
        let seg_norm = normalize_tag_for_matching(&decoded);
        if seg_tokens
            .iter()
            .any(|t| normalize_tag_for_matching(t) == seg_norm)
        {
            matched_idx = Some(i);
            break;
        }
    }
    let idx = matched_idx?;

    // For nested paths like `/category/comics/action`, keep all segments up to the parent of the leaf slug
    // as the template prefix so `/category/comics/{slug}` synthesizes accurately.
    let prefix_segs = &segments[..segments.len() - 1];
    if idx >= prefix_segs.len() {
        return None;
    }
    let slug = segments[segments.len() - 1];
    if slug.is_empty() || slug.eq_ignore_ascii_case("all") || slug.eq_ignore_ascii_case("page") {
        return None;
    }

    let origin = url.origin().ascii_serialization();
    let prefix = format!("{origin}/{}/", prefix_segs.join("/"));
    let suffix = if had_trailing_slash {
        "/".to_owned()
    } else {
        String::new()
    };
    Some((prefix, slug.to_owned(), suffix))
}

fn percent_decode_lossy(input: &str) -> String {
    let bytes = input.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%'
            && i + 2 < bytes.len()
            && let (Some(hi), Some(lo)) = (hex_nibble(bytes[i + 1]), hex_nibble(bytes[i + 2]))
        {
            out.push((hi << 4) | lo);
            i += 3;
            continue;
        }
        out.push(bytes[i]);
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

const fn hex_nibble(b: u8) -> Option<u8> {
    match b {
        b'0'..=b'9' => Some(b - b'0'),
        b'a'..=b'f' => Some(b - b'a' + 10),
        b'A'..=b'F' => Some(b - b'A' + 10),
        _ => None,
    }
}

/// Series tags extracted via learned taxonomy templates, `JSON-LD`, and embedded signatures fallback.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct SeriesTagsResult {
    /// Deduplicated display labels preserving original diacritics and casing.
    pub tags: Vec<String>,
    /// Matching NFKC/diacritic-stripped keys aligned 1-to-1 with `tags`.
    pub normalized_keys: Vec<String>,
}

/// Extracts series tags using Part 11.4 priority:
/// 1. Links matching learned [`TaxonomyTemplate`]s
/// 2. `JSON-LD` `genre` and `keywords` properties
/// 3. Links matching embedded `signatures.v1.json` taxonomy segments & selectors
#[must_use]
pub fn extract_series_tags_v2(
    doc: &Html,
    base: &Url,
    learned_templates: &[TaxonomyTemplate],
) -> SeriesTagsResult {
    let mut out = SeriesTagsResult::default();
    let mut seen = HashSet::new();
    let mut push_tag = |raw: &str| {
        if let Some(display) = sanitize_tag_label(raw) {
            let key = normalize_tag_for_matching(&display);
            if !key.is_empty() && seen.insert(key.clone()) {
                out.tags.push(display);
                out.normalized_keys.push(key);
            }
        }
    };

    // 1. Links matching learned taxonomy URL templates (exact structural match).
    if !learned_templates.is_empty() {
        for link in doc.select(&LINK_SEL) {
            if let Some(href) = link.value().attr("href")
                && let Some(url) = resolve_and_normalize_href(href, base)
                && learned_templates
                    .iter()
                    .any(|tpl| tpl.extract_slug(&url).is_some())
            {
                let txt = link.text().collect::<String>();
                push_tag(&txt);
            }
        }
    }

    // 2. JSON-LD `genre` and `keywords` properties.
    for script in doc.select(&LD_JSON_SEL) {
        let raw = script.text().collect::<String>();
        if let Ok(val) = serde_json::from_str::<Value>(raw.trim()) {
            collect_json_ld_tags(&val, &mut push_tag);
        }
    }

    // 3. Fallback: embedded signatures.v1.json taxonomy path tokens & selectors.
    let seg_tokens = &embedded_signatures().keywords().taxonomy_segments;
    for link in doc.select(&LINK_SEL) {
        if let Some(href) = link.value().attr("href")
            && let Some(url) = resolve_and_normalize_href(href, base)
            && split_taxonomy_url(&url, seg_tokens).is_some()
        {
            let txt = link.text().collect::<String>();
            push_tag(&txt);
        }
    }
    let sigs = embedded_signatures();
    for el in doc
        .select(sigs.genre_selector())
        .chain(doc.select(sigs.tag_selector()))
    {
        let txt = el.text().collect::<String>();
        push_tag(&txt);
    }

    out
}

fn collect_json_ld_tags<F: FnMut(&str)>(val: &Value, push: &mut F) {
    match val {
        Value::Array(items) => {
            for item in items {
                collect_json_ld_tags(item, push);
            }
        }
        Value::Object(map) => {
            if let Some(genre) = map.get("genre") {
                emit_json_ld_tag_field(genre, push);
            }
            if let Some(keywords) = map.get("keywords") {
                emit_json_ld_tag_field(keywords, push);
            }
            if let Some(graph) = map.get("@graph") {
                collect_json_ld_tags(graph, push);
            }
        }
        _ => {}
    }
}

fn emit_json_ld_tag_field<F: FnMut(&str)>(val: &Value, push: &mut F) {
    match val {
        Value::String(s) => {
            for part in s.split([',', ';', '、']) {
                let t = part.trim();
                if !t.is_empty() {
                    push(t);
                }
            }
        }
        Value::Array(arr) => {
            for item in arr {
                if let Some(s) = item.as_str() {
                    push(s);
                }
            }
        }
        _ => {}
    }
}

/// Discovers an `OpenSearch` description XML link (`<link rel="search" ...>`) in an HTML page.
#[must_use]
pub fn discover_opensearch_link(doc: &Html, base: &Url) -> Option<Url> {
    for el in doc.select(&OPENSEARCH_LINK_SEL) {
        let typ = el.value().attr("type").unwrap_or("").to_ascii_lowercase();
        let href = el.value().attr("href")?;
        if (typ.contains("opensearch") || href.to_ascii_lowercase().contains("opensearch"))
            && let Some(url) = resolve_and_normalize_href(href, base)
        {
            return Some(url);
        }
    }
    None
}

/// Parses an `OpenSearch` XML descriptor and extracts a normalized `{query}` search URL template
/// from `<Url type="text/html" template="...{searchTerms}..."/>`.
#[must_use]
pub fn parse_opensearch_xml(xml: &str, base: &Url) -> Option<String> {
    let mut reader = quick_xml::Reader::from_str(xml);
    reader.config_mut().trim_text(true);
    let mut buf = Vec::new();
    let mut fallback: Option<String> = None;

    loop {
        match reader.read_event_into(&mut buf) {
            Ok(quick_xml::events::Event::Empty(e) | quick_xml::events::Event::Start(e)) => {
                let name = String::from_utf8_lossy(e.name().as_ref()).to_ascii_lowercase();
                if name.ends_with("url") {
                    let mut url_type = String::new();
                    let mut template = None;
                    for attr in e.attributes().flatten() {
                        if attr.key.as_ref().eq_ignore_ascii_case(b"type")
                            && let Ok(v) = attr.unescape_value()
                        {
                            url_type = v.to_ascii_lowercase();
                        } else if attr.key.as_ref().eq_ignore_ascii_case(b"template")
                            && let Ok(v) = attr.unescape_value()
                        {
                            template = Some(v.into_owned());
                        }
                    }
                    if let Some(raw_tpl) = template
                        && raw_tpl.contains("{searchTerms}")
                    {
                        let resolved = resolve_template_against_base(&raw_tpl, base);
                        if url_type.is_empty() || url_type.contains("text/html") {
                            return Some(resolved.replace("{searchTerms}", "{query}"));
                        }
                        if fallback.is_none() {
                            fallback = Some(resolved.replace("{searchTerms}", "{query}"));
                        }
                    }
                }
            }
            Ok(quick_xml::events::Event::Eof) | Err(_) => break,
            _ => {}
        }
        buf.clear();
    }
    fallback
}

fn resolve_template_against_base(raw_tpl: &str, base: &Url) -> String {
    let sentinel = "__RTMAGA_SEARCH_TERMS__";
    let with_sentinel = raw_tpl.replace("{searchTerms}", sentinel);
    resolve_and_normalize_href(&with_sentinel, base).map_or_else(
        || raw_tpl.to_owned(),
        |u| u.as_str().replace(sentinel, "{searchTerms}"),
    )
}

/// Kind of control parsed from a `GET` catalog filter `<form>`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
#[non_exhaustive]
pub enum FormControlKind {
    /// `<select>` single choice dropdown.
    Select,
    /// `<select multiple>` or multi-value checkbox group.
    MultiCheckbox,
    /// `<input type="radio">` single-choice group.
    Radio,
    /// `<input type="text|search">` keyword search box.
    SearchInput,
}

/// Single option on a `GET` filter form control.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FormControlOption {
    /// Wire query value.
    pub value: String,
    /// Human-readable label.
    pub label: String,
}

/// Single parsed control belonging to a `GET` filter `<form>`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FormFilterControl {
    /// Query parameter name (e.g. `status`, `genre[]`, `q`).
    pub name: String,
    /// Human-readable display label.
    pub label: String,
    /// Control interaction kind.
    pub kind: FormControlKind,
    /// Available choices (empty for free-text search inputs).
    pub options: Vec<FormControlOption>,
}

/// Parsed `GET` `<form>` catalog filter specification (Part 11.5).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FormFilterSpec {
    /// Resolved target URL (defaults to current page URL when `action` is omitted or empty!).
    pub action_url: Url,
    /// Optional keyword search parameter name discovered inside this form.
    pub search_param: Option<String>,
    /// All filter controls discovered inside this form.
    pub controls: Vec<FormFilterControl>,
}

impl FormFilterSpec {
    /// Builds a `GET` request URL applying `selections` (key -> list of values, supporting
    /// multi-value parameters like `genre[]=action&genre[]=comedy`).
    #[must_use]
    pub fn build_url(&self, selections: &BTreeMap<String, Vec<String>>) -> Url {
        let mut out = self.action_url.clone();
        out.set_query(None);
        {
            let mut pairs = out.query_pairs_mut();
            for (k, vals) in selections {
                for v in vals {
                    if !v.is_empty() {
                        pairs.append_pair(k, v);
                    }
                }
            }
        }
        out
    }
}

/// Discovers all `GET` filter/search `<form>` elements in `doc` (handling omitted `method` and
/// omitted/empty `action`, `<select>`, `<input type="checkbox">`, `<input type="radio">`, and
/// search inputs).
#[must_use]
#[expect(
    clippy::too_many_lines,
    reason = "parses GET form action, label bindings, selects, radios, checkboxes, and search inputs in one cohesive pass"
)]
pub fn discover_get_filter_forms(doc: &Html, page_url: &Url) -> Vec<FormFilterSpec> {
    let search_names = &embedded_signatures().keywords().search_param_names;
    let mut forms_out = Vec::new();

    for form in doc.select(&FORM_SEL) {
        let method = form.value().attr("method").unwrap_or("get").trim();
        if !method.is_empty() && !method.eq_ignore_ascii_case("get") {
            continue;
        }
        let action_attr = form.value().attr("action").unwrap_or("").trim();
        let action_url = if action_attr.is_empty() || action_attr == "#" {
            let mut clean = page_url.clone();
            clean.set_fragment(None);
            clean
        } else if let Some(u) = resolve_and_normalize_href(action_attr, page_url) {
            u
        } else {
            continue;
        };

        let mut labels_by_for: HashMap<String, String> = HashMap::new();
        for lbl in form.select(&LABEL_SEL) {
            if let Some(target) = lbl.value().attr("for") {
                let txt = clean_text(&lbl.text().collect::<String>());
                if !txt.is_empty() {
                    labels_by_for.insert(target.to_owned(), txt);
                }
            }
        }

        let mut controls = Vec::new();
        let mut search_param = None;

        // 1. <select> controls
        for sel in form.select(&SELECT_SEL) {
            let Some(name) = sel
                .value()
                .attr("name")
                .map(str::trim)
                .filter(|s| !s.is_empty())
            else {
                continue;
            };
            let mut options = Vec::new();
            let mut seen_vals = HashSet::new();
            for opt in sel.select(&OPTION_SEL) {
                let val = opt.value().attr("value").unwrap_or("").trim().to_owned();
                let lbl = clean_text(&opt.text().collect::<String>());
                if !lbl.is_empty() && seen_vals.insert(val.clone()) {
                    options.push(FormControlOption {
                        value: val,
                        label: lbl,
                    });
                }
            }
            if options.is_empty() {
                continue;
            }
            let label = sel
                .value()
                .attr("id")
                .and_then(|id| labels_by_for.get(id).cloned())
                .or_else(|| sel.value().attr("aria-label").map(clean_text))
                .filter(|s| !s.is_empty())
                .unwrap_or_else(|| name.trim_end_matches("[]").to_owned());
            let kind = if sel.value().attr("multiple").is_some() || name.ends_with("[]") {
                FormControlKind::MultiCheckbox
            } else {
                FormControlKind::Select
            };
            controls.push(FormFilterControl {
                name: name.to_owned(),
                label,
                kind,
                options,
            });
        }

        // 2. <input> controls: checkbox, radio, and search/text inputs
        let mut grouped_checks: BTreeMap<String, (FormControlKind, Vec<FormControlOption>)> =
            BTreeMap::new();
        for inp in form.select(&INPUT_SEL) {
            let Some(name) = inp
                .value()
                .attr("name")
                .map(str::trim)
                .filter(|s| !s.is_empty())
            else {
                continue;
            };
            let input_type = inp
                .value()
                .attr("type")
                .unwrap_or("text")
                .trim()
                .to_ascii_lowercase();
            match input_type.as_str() {
                "checkbox" | "radio" => {
                    let val = inp.value().attr("value").unwrap_or("1").trim().to_owned();
                    let lbl = inp
                        .value()
                        .attr("id")
                        .and_then(|id| labels_by_for.get(id).cloned())
                        .or_else(|| inp.value().attr("aria-label").map(clean_text))
                        .filter(|s| !s.is_empty())
                        .unwrap_or_else(|| val.clone());
                    let kind = if input_type == "checkbox" {
                        FormControlKind::MultiCheckbox
                    } else {
                        FormControlKind::Radio
                    };
                    let entry = grouped_checks
                        .entry(name.to_owned())
                        .or_insert_with(|| (kind, Vec::new()));
                    if !entry.1.iter().any(|o| o.value == val) {
                        entry.1.push(FormControlOption {
                            value: val,
                            label: lbl,
                        });
                    }
                }
                "text" | "search" => {
                    let norm_name = name.to_ascii_lowercase();
                    if search_names
                        .iter()
                        .any(|k| k.eq_ignore_ascii_case(&norm_name))
                    {
                        if search_param.is_none() {
                            search_param = Some(name.to_owned());
                        }
                        controls.push(FormFilterControl {
                            name: name.to_owned(),
                            label: inp
                                .value()
                                .attr("placeholder")
                                .map(clean_text)
                                .filter(|s| !s.is_empty())
                                .unwrap_or_else(|| "Search".to_owned()),
                            kind: FormControlKind::SearchInput,
                            options: Vec::new(),
                        });
                    }
                }
                _ => {}
            }
        }

        for (name, (kind, options)) in grouped_checks {
            if !options.is_empty() {
                let label = name.trim_end_matches("[]").to_owned();
                controls.push(FormFilterControl {
                    name,
                    label,
                    kind,
                    options,
                });
            }
        }

        if !controls.is_empty() || search_param.is_some() {
            forms_out.push(FormFilterSpec {
                action_url,
                search_param,
                controls,
            });
        }
    }

    forms_out
}

/// Validates which filter controls in `form` actually change the returned catalog card set
/// (Part 11.5): controls whose non-empty option produces the exact same `url_comparison_key` set
/// as `unfiltered_cards` are silently ignored by the server and hidden from the returned list.
pub async fn validate_effective_filter_controls<F>(
    http: &HttpClient,
    form: &FormFilterSpec,
    unfiltered_cards: &[CatalogEntry],
    extract_cards: F,
) -> Vec<FormFilterControl>
where
    F: Fn(&Html, &Url) -> Vec<CatalogEntry>,
{
    let base_set: HashSet<String> = unfiltered_cards
        .iter()
        .map(|c| url_comparison_key(&c.url))
        .collect();
    let mut kept = Vec::new();

    for ctrl in &form.controls {
        if ctrl.kind == FormControlKind::SearchInput {
            kept.push(ctrl.clone());
            continue;
        }
        let Some(test_opt) = ctrl.options.iter().find(|o| !o.value.trim().is_empty()) else {
            continue;
        };
        let mut selections = BTreeMap::new();
        selections.insert(ctrl.name.clone(), vec![test_opt.value.clone()]);
        let probe_url = form.build_url(&selections);
        let Ok(page) = http.fetch_html(&probe_url).await else {
            continue;
        };
        let doc = Html::parse_document(&page.html);
        let filtered_cards = extract_cards(&doc, &page.final_url);
        let filtered_set: HashSet<String> = filtered_cards
            .iter()
            .map(|c| url_comparison_key(&c.url))
            .collect();

        if filtered_set != base_set {
            kept.push(ctrl.clone());
        }
    }

    kept
}
