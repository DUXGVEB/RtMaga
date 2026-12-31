use std::collections::{BTreeMap, HashMap, HashSet};
use std::net::IpAddr;
use std::sync::LazyLock;

use regex::Regex;
use scraper::{ElementRef, Html, Selector};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use url::Url;

use crate::model::{CatalogEntry, CatalogPage, NavLink, SiteId};
use crate::parse::dom::{
    abs_url, clean_cover_alt_title, clean_text, effective_base_url, extract_card_cover,
    is_inside_chrome,
};
use crate::parse::meta::extract_title;
use crate::pipeline::constants::{
    ENGINE_TUNE_MAX_LEVEL, ENGINE_TUNE_MAX_SAMPLES, ENGINE_TUNE_MAX_SELECTOR_LEN,
    ENGINE_TUNE_MIN_LEVEL, ENGINE_TUNE_PREVIEW_MAX_IMAGES,
};
use crate::url_manga::meta::{
    FoundChapter, extract_chapter_list, extract_chapter_number_str, extract_page_metadata,
    extract_parent_series_url, extract_series_title,
};
use crate::url_manga::{extract_layer_html, extract_layer_raw, is_junk_url, select_image_groups};

static ALL_IMG_SEL: LazyLock<Selector> =
    LazyLock::new(|| Selector::parse("img, amp-img").expect("valid img selector"));
static STYLE_EL_SEL: LazyLock<Selector> =
    LazyLock::new(|| Selector::parse("[style]").expect("valid style selector"));
static ANCHOR_SEL: LazyLock<Selector> =
    LazyLock::new(|| Selector::parse("a[href]").expect("valid anchor selector"));
static CANVAS_SEL: LazyLock<Selector> =
    LazyLock::new(|| Selector::parse("canvas").expect("valid canvas selector"));
static BG_URL_RE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r#"background(?:-image)?\s*:\s*[^;]*url\(\s*['"]?([^'")\s]+)['"]?\s*\)"#)
        .expect("valid background url regex")
});
static SAFE_CLASS_RE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"^[A-Za-z_-][A-Za-z0-9_-]{0,63}$").expect("valid class token regex")
});
static SAFE_TAG_RE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"^[a-z][a-z0-9-]{0,31}$").expect("valid tag regex"));
static DYNAMIC_CLASS_RE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?:^|[-_])(?:[0-9]{3,}|[a-f0-9]{6,}|active|hover|focus|selected|lazy(?:load(?:ed|ing)?)?|loaded|loading|cached|show|open|visible)$|^ls-is-cached$")
        .expect("valid dynamic class regex")
});

const LAZY_IMG_ATTRS: &[&str] = &[
    "data-src",
    "data-original",
    "data-lazy-src",
    "data-lazy",
    "data-url",
    "data-img",
    "data-image",
    "data-real-src",
    "data-actualsrc",
    "data-ks-lazyload",
    "data-ll-src",
    "data-page",
    "data-echo",
    "data-cdn",
    "data-src-url",
    "data-cfsrc",
    "src",
];

const JUNK_TEXT_HINTS: &[&str] = &[
    "banner", "logo", "avatar", "ads", "advert", "sponsor", "promo", "icon", "emoji", "sticker",
    "qrcode", "pixel", "spacer", "blank", "loading", "spinner", "badge", "button", "footer",
    "header", "comment",
];

const NON_CARD_PATHS: &[&str] = &[
    "/login",
    "/signin",
    "/signup",
    "/register",
    "/account",
    "/privacy",
    "/terms",
    "/about",
    "/contact",
    "/faq",
    "/help",
    "/dmca",
];

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
#[non_exhaustive]
pub enum EngineKind {
    Manga,
    Source,
    Chapter,
}

impl EngineKind {
    #[must_use]
    pub const fn as_storage_str(self) -> &'static str {
        match self {
            Self::Manga => "manga",
            Self::Source => "source",
            Self::Chapter => "chapter",
        }
    }

    #[must_use]
    pub fn from_storage_str(raw: &str) -> Option<Self> {
        match raw.trim().to_ascii_lowercase().as_str() {
            "manga" => Some(Self::Manga),
            "source" => Some(Self::Source),
            "chapter" => Some(Self::Chapter),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
#[non_exhaustive]
pub enum StoppedEngine {
    MangaStaticHtml,
    MangaRawRegex,
    MangaLinkedResource,
    MangaWebViewDom,
    SourceCatalogApi,
    SourceCmsHtml,
    SourceGenericHtml,
    SourceEmbeddedJson,
    SourceWebViewDom,
    ChapterStaticHtml,
    ChapterWebViewDom,
}

impl StoppedEngine {
    #[must_use]
    pub const fn from_url_manga_layer(layer: usize) -> Self {
        match layer {
            0 => Self::MangaStaticHtml,
            1 => Self::MangaRawRegex,
            2 => Self::MangaLinkedResource,
            _ => Self::MangaWebViewDom,
        }
    }

    #[must_use]
    pub const fn to_url_manga_layer(self) -> Option<usize> {
        match self {
            Self::MangaStaticHtml => Some(0),
            Self::MangaRawRegex => Some(1),
            Self::MangaLinkedResource => Some(2),
            Self::MangaWebViewDom => Some(3),
            Self::SourceCatalogApi
            | Self::SourceCmsHtml
            | Self::SourceGenericHtml
            | Self::SourceEmbeddedJson
            | Self::SourceWebViewDom
            | Self::ChapterStaticHtml
            | Self::ChapterWebViewDom => None,
        }
    }

    #[must_use]
    pub const fn engine_kind(self) -> EngineKind {
        match self {
            Self::MangaStaticHtml
            | Self::MangaRawRegex
            | Self::MangaLinkedResource
            | Self::MangaWebViewDom => EngineKind::Manga,
            Self::SourceCatalogApi
            | Self::SourceCmsHtml
            | Self::SourceGenericHtml
            | Self::SourceEmbeddedJson
            | Self::SourceWebViewDom => EngineKind::Source,
            Self::ChapterStaticHtml | Self::ChapterWebViewDom => EngineKind::Chapter,
        }
    }

    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::MangaStaticHtml => "manga_static_html",
            Self::MangaRawRegex => "manga_raw_regex",
            Self::MangaLinkedResource => "manga_linked_resource",
            Self::MangaWebViewDom => "manga_webview_dom",
            Self::SourceCatalogApi => "source_catalog_api",
            Self::SourceCmsHtml => "source_cms_html",
            Self::SourceGenericHtml => "source_generic_html",
            Self::SourceEmbeddedJson => "source_embedded_json",
            Self::SourceWebViewDom => "source_webview_dom",
            Self::ChapterStaticHtml => "chapter_static_html",
            Self::ChapterWebViewDom => "chapter_webview_dom",
        }
    }

    #[must_use]
    pub fn from_code(raw: &str, fallback: EngineKind) -> Self {
        match raw.trim().to_ascii_lowercase().as_str() {
            "manga_static_html" | "layer0" | "0" => Self::MangaStaticHtml,
            "manga_raw_regex" | "layer1" | "1" => Self::MangaRawRegex,
            "manga_linked_resource" | "layer2" | "2" => Self::MangaLinkedResource,
            "manga_webview_dom" | "layer3" | "3" => Self::MangaWebViewDom,
            "source_catalog_api" | "api" => Self::SourceCatalogApi,
            "source_cms_html" | "cms" => Self::SourceCmsHtml,
            "source_generic_html" | "generic" => Self::SourceGenericHtml,
            "source_embedded_json" | "json" => Self::SourceEmbeddedJson,
            "source_webview_dom" | "webview" => Self::SourceWebViewDom,
            "chapter_static_html" => Self::ChapterStaticHtml,
            "chapter_webview_dom" => Self::ChapterWebViewDom,
            _ => match fallback {
                EngineKind::Manga => Self::MangaStaticHtml,
                EngineKind::Source => Self::SourceGenericHtml,
                EngineKind::Chapter => Self::ChapterStaticHtml,
            },
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
#[non_exhaustive]
pub enum UrlHostPolicy {
    PublicOnly,
    AllowLoopbackForTest,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
#[non_exhaustive]
pub enum CanvasReadPolicy {
    AskUser,
    HtmlCssOnly,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
#[non_exhaustive]
pub enum RulePersistPolicy {
    SaveDomainRule,
    SessionOnly,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
#[non_exhaustive]
pub enum PreviewChangeKind {
    Added,
    Removed,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
#[non_exhaustive]
pub enum MangaTargetKind {
    StoryImages,
    Title,
    Cover,
    Tags,
    ChapterList,
    PrevChapter,
    NextChapter,
    HomeButton,
}

impl MangaTargetKind {
    #[must_use]
    pub const fn as_key(self) -> &'static str {
        match self {
            Self::StoryImages => "story_images",
            Self::Title => "title",
            Self::Cover => "cover",
            Self::Tags => "tags",
            Self::ChapterList => "chapter_list",
            Self::PrevChapter => "prev_chapter",
            Self::NextChapter => "next_chapter",
            Self::HomeButton => "home_button",
        }
    }

    #[must_use]
    pub const fn required_samples(self) -> usize {
        match self {
            Self::StoryImages => 2,
            Self::Title
            | Self::Cover
            | Self::Tags
            | Self::ChapterList
            | Self::PrevChapter
            | Self::NextChapter
            | Self::HomeButton => 1,
        }
    }

    #[must_use]
    pub fn from_key(raw: &str) -> Option<Self> {
        match raw.trim().to_ascii_lowercase().as_str() {
            "story_images" => Some(Self::StoryImages),
            "title" => Some(Self::Title),
            "cover" => Some(Self::Cover),
            "tags" => Some(Self::Tags),
            "chapter_list" => Some(Self::ChapterList),
            "prev_chapter" => Some(Self::PrevChapter),
            "next_chapter" => Some(Self::NextChapter),
            "home_button" => Some(Self::HomeButton),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
#[non_exhaustive]
pub enum SourceTargetKind {
    MangaCards,
    Title,
    Cover,
    NextPage,
    TagFilter,
    SearchBox,
}

impl SourceTargetKind {
    #[must_use]
    pub const fn as_key(self) -> &'static str {
        match self {
            Self::MangaCards => "manga_cards",
            Self::Title => "title",
            Self::Cover => "cover",
            Self::NextPage => "next_page",
            Self::TagFilter => "tag_filter",
            Self::SearchBox => "search_box",
        }
    }

    #[must_use]
    pub const fn required_samples(self) -> usize {
        match self {
            Self::MangaCards => 2,
            Self::Title | Self::Cover | Self::NextPage | Self::TagFilter | Self::SearchBox => 1,
        }
    }

    #[must_use]
    pub fn from_key(raw: &str) -> Option<Self> {
        match raw.trim().to_ascii_lowercase().as_str() {
            "manga_cards" => Some(Self::MangaCards),
            "title" => Some(Self::Title),
            "cover" => Some(Self::Cover),
            "next_page" => Some(Self::NextPage),
            "tag_filter" => Some(Self::TagFilter),
            "search_box" => Some(Self::SearchBox),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[non_exhaustive]
pub enum EngineTuneValidationError {
    #[error("selector is empty")]
    EmptySelector,
    #[error("selector exceeds max length")]
    SelectorTooLong,
    #[error("selector contains forbidden characters or directives")]
    UnsafeSelector,
    #[error("selector failed CSS parser validation")]
    InvalidCssSelector,
    #[error("url is empty or invalid")]
    InvalidUrl,
    #[error("url scheme is not http or https")]
    UnsafeUrlScheme,
    #[error("url targets a disallowed host")]
    DisallowedHost,
    #[error("target key is not supported for this engine kind")]
    UnknownTargetKey,
    #[error("too many samples submitted")]
    TooManySamples,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PickedElementSample {
    pub target_key: String,
    pub selector: String,
    #[serde(default)]
    pub general_selector: String,
    #[serde(default)]
    pub ancestor_selectors: Vec<String>,
    #[serde(default)]
    pub tag_name: String,
    #[serde(default)]
    pub href: Option<String>,
    #[serde(default)]
    pub image_url: Option<String>,
    #[serde(default)]
    pub text_preview: String,
    #[serde(default)]
    pub width: u32,
    #[serde(default)]
    pub height: u32,
    #[serde(default)]
    pub dom_path: String,
    #[serde(default)]
    pub element_id: Option<String>,
    #[serde(default)]
    pub class_tokens: Vec<String>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SavedFilterRule {
    pub filter_name: String,
    pub selectors: BTreeMap<String, String>,
    #[serde(default)]
    pub exclude_selectors: Vec<String>,
    #[serde(default)]
    pub min_image_edge: Option<u32>,
    #[serde(default)]
    pub allow_outside_main: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DomainEngineRule {
    pub version: u32,
    pub domain: String,
    pub kind: EngineKind,
    pub stopped_engine: StoppedEngine,
    pub active_level: i8,
    pub undo_level: Option<i8>,
    pub active_filter: Option<SavedFilterRule>,
    pub previous_filter: Option<SavedFilterRule>,
    pub updated_at: i64,
}

impl DomainEngineRule {
    #[must_use]
    pub fn default_for(domain: String, kind: EngineKind, stopped_engine: StoppedEngine) -> Self {
        Self {
            version: 1,
            domain,
            kind,
            stopped_engine,
            active_level: 0,
            undo_level: None,
            active_filter: None,
            previous_filter: None,
            updated_at: 0,
        }
    }

    pub fn apply_confirmed_level(&mut self, next_level: i8, now_secs: i64) {
        let clamped = clamp_engine_level(next_level);
        if clamped != self.active_level {
            self.undo_level = Some(self.active_level);
            self.active_level = clamped;
            self.updated_at = now_secs;
        }
    }

    #[must_use]
    pub fn apply_undo_level(&mut self, now_secs: i64) -> Option<i8> {
        let prev = self.undo_level.take()?;
        self.active_level = clamp_engine_level(prev);
        self.updated_at = now_secs;
        Some(self.active_level)
    }

    pub fn apply_confirmed_filter(&mut self, filter: SavedFilterRule, now_secs: i64) {
        if let Some(current) = self.active_filter.take() {
            self.previous_filter = Some(current);
        }
        self.active_filter = Some(filter);
        self.updated_at = now_secs;
    }

    #[must_use]
    pub fn restore_previous_filter(&mut self, now_secs: i64) -> bool {
        let Some(prev) = self.previous_filter.take() else {
            return false;
        };
        self.active_filter = Some(prev);
        self.updated_at = now_secs;
        true
    }

    #[must_use]
    pub fn compute_checksum(&self) -> String {
        let payload = serde_json::to_string(self).unwrap_or_default();
        let digest = Sha256::digest(payload.as_bytes());
        let mut out = String::with_capacity(64);
        for b in digest {
            use std::fmt::Write as _;
            let _ = write!(out, "{b:02x}");
        }
        out
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PreviewImageItem {
    pub url: String,
    pub label: Option<String>,
    pub change: PreviewChangeKind,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PreviewTextItem {
    pub field_key: String,
    pub before: String,
    pub after: String,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct EnginePreviewDiff {
    pub image_changes: Vec<PreviewImageItem>,
    pub visible_images: Vec<PreviewImageItem>,
    pub overflow_count: usize,
    pub added_count: usize,
    pub removed_count: usize,
    pub text_changes: Vec<PreviewTextItem>,
    pub has_changes: bool,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CanvasDetectionInfo {
    pub has_large_canvas: bool,
    pub canvas_count: usize,
    pub html_image_count: usize,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ScoredMangaCandidate {
    pub url: String,
    pub bucket: u8,
    pub edge_score: u8,
    pub order_idx: usize,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct MangaLevelPool {
    pub baseline: Vec<ScoredMangaCandidate>,
    pub expansions: Vec<ScoredMangaCandidate>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct ScoredSourceCandidate {
    pub entry: CatalogEntry,
    pub bucket: u8,
    pub trust_score: u8,
    pub order_idx: usize,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct SourceLevelPool {
    pub baseline: Vec<ScoredSourceCandidate>,
    pub expansions: Vec<ScoredSourceCandidate>,
}

#[derive(Debug, Clone)]
pub struct ScoredChapterCandidate {
    pub chapter: FoundChapter,
    pub bucket: u8,
    pub stray_score: u8,
    pub order_idx: usize,
}

#[derive(Debug, Clone, Default)]
pub struct ChapterLevelPool {
    pub baseline: Vec<ScoredChapterCandidate>,
    pub expansions: Vec<ScoredChapterCandidate>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MangaExtractionSnapshot {
    pub images: Vec<String>,
    pub title: String,
    pub cover: Option<String>,
    pub tags: Vec<String>,
    pub chapter_urls: Vec<String>,
    pub prev_chapter: Option<String>,
    pub next_chapter: Option<String>,
    pub home_url: Option<String>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SourceCardSnapshot {
    pub url: String,
    pub title: String,
    pub cover: Option<String>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SourceExtractionSnapshot {
    pub cards: Vec<SourceCardSnapshot>,
    pub title: String,
    pub cover: Option<String>,
    pub next_page: Option<String>,
    pub tag_filters: Vec<String>,
    pub search_template: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MangaFilterSearchResult {
    pub matched: bool,
    pub tried_filters: usize,
    pub winning_rule: Option<SavedFilterRule>,
    pub extracted: MangaExtractionSnapshot,
    pub diff: EnginePreviewDiff,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SourceFilterSearchResult {
    pub matched: bool,
    pub tried_filters: usize,
    pub winning_rule: Option<SavedFilterRule>,
    pub extracted: SourceExtractionSnapshot,
    pub diff: EnginePreviewDiff,
}

#[must_use]
pub const fn clamp_engine_level(level: i8) -> i8 {
    if level < ENGINE_TUNE_MIN_LEVEL {
        ENGINE_TUNE_MIN_LEVEL
    } else if level > ENGINE_TUNE_MAX_LEVEL {
        ENGINE_TUNE_MAX_LEVEL
    } else {
        level
    }
}

#[must_use]
pub fn normalize_rule_domain(raw_url_or_host: &str) -> String {
    let trimmed = raw_url_or_host.trim();
    let host = Url::parse(trimmed)
        .ok()
        .and_then(|u| u.host_str().map(str::to_ascii_lowercase))
        .unwrap_or_else(|| trimmed.to_ascii_lowercase());
    host.trim_start_matches("www.")
        .trim_end_matches('.')
        .to_owned()
}

pub fn validate_css_selector(raw: &str) -> Result<String, EngineTuneValidationError> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Err(EngineTuneValidationError::EmptySelector);
    }
    if trimmed.len() > ENGINE_TUNE_MAX_SELECTOR_LEN {
        return Err(EngineTuneValidationError::SelectorTooLong);
    }
    if trimmed.chars().any(char::is_control) {
        return Err(EngineTuneValidationError::UnsafeSelector);
    }
    let lower = trimmed.to_ascii_lowercase();
    let forbidden = [
        "<",
        "{",
        "}",
        ";",
        "\\",
        "javascript:",
        "vbscript:",
        "expression(",
        "url(",
        "@import",
        "behavior:",
        "-moz-binding",
        "/*",
        "*/",
        "//",
    ];
    if forbidden.iter().any(|tok| lower.contains(tok)) {
        return Err(EngineTuneValidationError::UnsafeSelector);
    }
    let combinator_count = trimmed
        .split(|c: char| c.is_whitespace() || matches!(c, '>' | '+' | '~' | ','))
        .filter(|s| !s.is_empty())
        .count();
    if combinator_count > 18 {
        return Err(EngineTuneValidationError::UnsafeSelector);
    }
    let mut bracket_depth: i32 = 0;
    let mut paren_depth: i32 = 0;
    for ch in trimmed.chars() {
        match ch {
            '[' => bracket_depth += 1,
            ']' => bracket_depth -= 1,
            '(' => paren_depth += 1,
            ')' => paren_depth -= 1,
            _ => {}
        }
        if bracket_depth < 0 || paren_depth < 0 {
            return Err(EngineTuneValidationError::InvalidCssSelector);
        }
    }
    if bracket_depth != 0 || paren_depth != 0 {
        return Err(EngineTuneValidationError::InvalidCssSelector);
    }
    Selector::parse(trimmed).map_err(|_| EngineTuneValidationError::InvalidCssSelector)?;
    Ok(trimmed.to_owned())
}

fn is_disallowed_ip(ip: IpAddr) -> bool {
    match ip {
        IpAddr::V4(v4) => {
            let o = v4.octets();
            v4.is_loopback()
                || v4.is_private()
                || v4.is_link_local()
                || v4.is_broadcast()
                || v4.is_unspecified()
                || v4.is_multicast()
                || (o[0] == 100 && (64..=127).contains(&o[1]))
        }
        IpAddr::V6(v6) => {
            v6.is_loopback()
                || v6.is_unspecified()
                || v6.is_multicast()
                || ((v6.segments()[0] & 0xfe00) == 0xfc00)
                || ((v6.segments()[0] & 0xffc0) == 0xfe80)
        }
    }
}

pub fn validate_safe_http_url(
    raw: &str,
    base: Option<&Url>,
    policy: UrlHostPolicy,
) -> Result<Url, EngineTuneValidationError> {
    let trimmed = raw.trim();
    if trimmed.is_empty() || trimmed.len() > 2048 || trimmed.chars().any(char::is_control) {
        return Err(EngineTuneValidationError::InvalidUrl);
    }
    let lower = trimmed.to_ascii_lowercase();
    for bad in [
        "javascript:",
        "data:",
        "file:",
        "blob:",
        "intent:",
        "about:",
        "content:",
        "tauri:",
        "vbscript:",
    ] {
        if lower.starts_with(bad) {
            return Err(EngineTuneValidationError::UnsafeUrlScheme);
        }
    }
    let parsed = match Url::parse(trimmed) {
        Ok(u) => u,
        Err(_) => match base {
            Some(b) => b
                .join(trimmed)
                .map_err(|_| EngineTuneValidationError::InvalidUrl)?,
            None => return Err(EngineTuneValidationError::InvalidUrl),
        },
    };
    if !matches!(parsed.scheme(), "http" | "https") {
        return Err(EngineTuneValidationError::UnsafeUrlScheme);
    }
    let Some(host) = parsed.host_str() else {
        return Err(EngineTuneValidationError::InvalidUrl);
    };
    let host_low = host.to_ascii_lowercase();
    if matches!(policy, UrlHostPolicy::AllowLoopbackForTest)
        && (host_low == "127.0.0.1" || host_low == "localhost" || host_low == "[::1]")
    {
        return Ok(parsed);
    }
    let is_local_tld = host_low
        .rsplit('.')
        .next()
        .is_some_and(|tld| tld == "local" || tld == "internal");
    if host_low == "localhost" || is_local_tld || !host_low.contains('.') {
        return Err(EngineTuneValidationError::DisallowedHost);
    }
    let ip_literal = host_low.trim_start_matches('[').trim_end_matches(']');
    if let Ok(ip) = ip_literal.parse::<IpAddr>()
        && is_disallowed_ip(ip)
    {
        return Err(EngineTuneValidationError::DisallowedHost);
    }
    Ok(parsed)
}

pub fn sanitize_picked_samples(
    kind: EngineKind,
    samples: &[PickedElementSample],
    base: Option<&Url>,
    policy: UrlHostPolicy,
) -> Result<Vec<PickedElementSample>, EngineTuneValidationError> {
    if samples.len() > ENGINE_TUNE_MAX_SAMPLES {
        return Err(EngineTuneValidationError::TooManySamples);
    }
    let mut out = Vec::with_capacity(samples.len());
    for raw in samples {
        let valid_target = match kind {
            EngineKind::Manga => MangaTargetKind::from_key(&raw.target_key).is_some(),
            EngineKind::Source => SourceTargetKind::from_key(&raw.target_key).is_some(),
            EngineKind::Chapter => false,
        };
        if !valid_target {
            return Err(EngineTuneValidationError::UnknownTargetKey);
        }
        let selector = validate_css_selector(&raw.selector)?;
        let general_selector = if raw.general_selector.trim().is_empty() {
            selector.clone()
        } else {
            validate_css_selector(&raw.general_selector).unwrap_or_else(|_| selector.clone())
        };
        let mut ancestors = Vec::new();
        for anc in raw.ancestor_selectors.iter().take(4) {
            if let Ok(valid) = validate_css_selector(anc) {
                ancestors.push(valid);
            }
        }
        let href = match raw.href.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
            Some(h) => Some(validate_safe_http_url(h, base, policy)?.to_string()),
            None => None,
        };
        let image_url = match raw
            .image_url
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
        {
            Some(u) => Some(validate_safe_http_url(u, base, policy)?.to_string()),
            None => None,
        };
        let tag_low = raw.tag_name.trim().to_ascii_lowercase();
        let tag_name = if SAFE_TAG_RE.is_match(&tag_low) {
            tag_low
        } else {
            String::new()
        };
        let class_tokens = raw
            .class_tokens
            .iter()
            .map(|c| c.trim())
            .filter(|c| SAFE_CLASS_RE.is_match(c))
            .take(8)
            .map(str::to_owned)
            .collect();
        let element_id = raw
            .element_id
            .as_deref()
            .map(str::trim)
            .filter(|id| SAFE_CLASS_RE.is_match(id))
            .map(str::to_owned);
        let text_preview: String = clean_text(&raw.text_preview).chars().take(240).collect();
        out.push(PickedElementSample {
            target_key: raw.target_key.trim().to_ascii_lowercase(),
            selector,
            general_selector,
            ancestor_selectors: ancestors,
            tag_name,
            href,
            image_url,
            text_preview,
            width: raw.width,
            height: raw.height,
            dom_path: raw.dom_path.chars().take(240).collect(),
            element_id,
            class_tokens,
        });
    }
    Ok(out)
}

#[must_use]
pub fn detect_canvas_reading_area(
    html: &str,
    webview_canvas_count: usize,
    html_css_images: &[String],
) -> CanvasDetectionInfo {
    let doc = Html::parse_document(html);
    let mut static_large = 0usize;
    for el in doc.select(&CANVAS_SEL) {
        if is_inside_chrome(el) {
            continue;
        }
        let w = el
            .value()
            .attr("width")
            .and_then(|s| s.trim().trim_end_matches("px").parse::<u32>().ok())
            .unwrap_or(0);
        let h = el
            .value()
            .attr("height")
            .and_then(|s| s.trim().trim_end_matches("px").parse::<u32>().ok())
            .unwrap_or(0);
        let cls = el.value().attr("class").unwrap_or("").to_ascii_lowercase();
        let id = el.value().attr("id").unwrap_or("").to_ascii_lowercase();
        let reader_hint = cls.contains("page")
            || cls.contains("reader")
            || cls.contains("chapter")
            || cls.contains("manga")
            || cls.contains("comic")
            || id.contains("page")
            || id.contains("canvas")
            || id.contains("reader");
        if (w >= 240 && h >= 200) || (w == 0 && h == 0 && reader_hint) {
            static_large += 1;
        }
    }
    let canvas_count = webview_canvas_count.max(static_large);
    let unique_html: HashSet<String> = html_css_images
        .iter()
        .map(|u| normalize_compare_key(u))
        .filter(|u| !u.is_empty())
        .collect();
    CanvasDetectionInfo {
        has_large_canvas: canvas_count > 0,
        canvas_count,
        html_image_count: unique_html.len(),
    }
}

fn normalize_compare_key(raw: &str) -> String {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return String::new();
    }
    if let Ok(mut u) = Url::parse(trimmed) {
        u.set_fragment(None);
        return u.as_str().trim_end_matches('/').to_ascii_lowercase();
    }
    trimmed.trim_end_matches('/').to_ascii_lowercase()
}

fn normalized_full_path_key(raw: &str) -> Option<String> {
    let u = Url::parse(raw.trim()).ok()?;
    let segs: Vec<&str> = u.path().split('/').filter(|s| !s.is_empty()).collect();
    if segs.len() < 2 {
        return None;
    }
    Some(format!("/{}", segs.join("/")).to_ascii_lowercase())
}

fn matches_image_url_or_full_path(
    actual_urls: &HashSet<String>,
    actual_paths: &HashSet<String>,
    expected: &str,
) -> bool {
    let norm = normalize_compare_key(expected);
    if !norm.is_empty() && actual_urls.contains(&norm) {
        return true;
    }
    normalized_full_path_key(expected).is_some_and(|p| actual_paths.contains(&p))
}

fn matches_opt_image_url(actual: Option<&str>, expected: Option<&str>) -> bool {
    let (Some(act), Some(exp)) = (actual, expected) else {
        return false;
    };
    let act_norm = normalize_compare_key(act);
    let exp_norm = normalize_compare_key(exp);
    if !act_norm.is_empty() && act_norm == exp_norm {
        return true;
    }
    match (normalized_full_path_key(act), normalized_full_path_key(exp)) {
        (Some(ap), Some(ep)) => ap == ep,
        _ => false,
    }
}

fn url_dir_key(raw: &str) -> String {
    let Ok(u) = Url::parse(raw) else {
        return String::new();
    };
    let host = u.host_str().unwrap_or("");
    let path = u.path();
    let dir = path.rsplit_once('/').map_or("", |(d, _)| d);
    format!("{host}{dir}").to_ascii_lowercase()
}

fn extract_best_img_attr(el: ElementRef<'_>, base: &Url) -> Option<String> {
    for attr in LAZY_IMG_ATTRS {
        if let Some(raw) = el.value().attr(attr) {
            let trimmed = raw.trim();
            if trimmed.is_empty()
                || trimmed.starts_with("data:image/svg")
                || trimmed.starts_with("data:image/gif")
                || trimmed.starts_with("javascript:")
            {
                continue;
            }
            if let Some(abs) = abs_url(base, trimmed) {
                return Some(abs.to_string());
            }
        }
    }
    if let Some(srcset) = el
        .value()
        .attr("data-srcset")
        .or_else(|| el.value().attr("srcset"))
        && let Some(first) = srcset
            .split(',')
            .filter_map(|part| part.split_whitespace().next())
            .next_back()
        && let Some(abs) = abs_url(base, first)
    {
        return Some(abs.to_string());
    }
    None
}

fn collect_all_html_css_images(
    html: &str,
    base_url: &Url,
    engine: StoppedEngine,
) -> Vec<(String, u8)> {
    let mut out = Vec::new();
    let mut seen = HashSet::new();
    let doc = Html::parse_document(html);

    if matches!(
        engine,
        StoppedEngine::MangaRawRegex | StoppedEngine::MangaLinkedResource
    ) {
        for u in extract_layer_raw(html, base_url) {
            let key = normalize_compare_key(&u);
            if seen.insert(key) {
                out.push((u, 12));
            }
        }
    }

    for img in doc.select(&ALL_IMG_SEL) {
        let Some(u) = extract_best_img_attr(img, base_url) else {
            continue;
        };
        let key = normalize_compare_key(&u);
        if !seen.insert(key) {
            continue;
        }
        let chrome = is_inside_chrome(img);
        let low_u = u.to_ascii_lowercase();
        let low_cls = img.value().attr("class").unwrap_or("").to_ascii_lowercase();
        let low_alt = img.value().attr("alt").unwrap_or("").to_ascii_lowercase();
        let junk = JUNK_TEXT_HINTS
            .iter()
            .any(|h| low_u.contains(h) || low_cls.contains(h) || low_alt.contains(h));
        let w = img
            .value()
            .attr("width")
            .and_then(|s| s.parse::<u32>().ok())
            .unwrap_or(0);
        let h = img
            .value()
            .attr("height")
            .and_then(|s| s.parse::<u32>().ok())
            .unwrap_or(0);
        let is_svg_path =
            Url::parse(&low_u).is_ok_and(|u| u.path().rsplit('.').next() == Some("svg"));
        if (w == 1 && h == 1) || is_svg_path {
            continue;
        }
        let tiny = (w > 0 && w < 80) || (h > 0 && h < 80);
        let base_bucket: u8 = if !chrome && !junk && !tiny {
            5
        } else if !chrome && !tiny {
            16
        } else if !chrome {
            26
        } else if !junk {
            32
        } else {
            38
        };
        out.push((u, base_bucket));
    }

    for el in doc.select(&STYLE_EL_SEL) {
        let Some(style) = el.value().attr("style") else {
            continue;
        };
        for cap in BG_URL_RE.captures_iter(style) {
            let raw = cap.get(1).map_or("", |m| m.as_str()).trim();
            let Some(abs) = abs_url(base_url, raw) else {
                continue;
            };
            let u = abs.to_string();
            let key = normalize_compare_key(&u);
            if seen.insert(key) {
                let bucket = if is_inside_chrome(el) { 35 } else { 20 };
                out.push((u, bucket));
            }
        }
    }

    out
}

#[must_use]
pub fn build_manga_level_pool(
    html: &str,
    base_url: &Url,
    stopped_engine: StoppedEngine,
    baseline_urls: &[String],
) -> MangaLevelPool {
    let mut base_seen = HashSet::new();
    let mut clean_base = Vec::new();
    for u in baseline_urls {
        let k = normalize_compare_key(u);
        if !k.is_empty() && base_seen.insert(k) {
            clean_base.push(u.clone());
        }
    }
    let mut dir_counts: HashMap<String, usize> = HashMap::new();
    for u in &clean_base {
        *dir_counts.entry(url_dir_key(u)).or_insert(0) += 1;
    }
    let dominant_dir = dir_counts
        .into_iter()
        .max_by_key(|(_, c)| *c)
        .map(|(d, _)| d)
        .unwrap_or_default();

    let total_base = clean_base.len().max(1);
    let baseline: Vec<ScoredMangaCandidate> = clean_base
        .iter()
        .enumerate()
        .map(|(idx, u)| {
            let same_dir = !dominant_dir.is_empty() && url_dir_key(u) == dominant_dir;
            let is_edge = idx == 0 || idx + 1 == total_base;
            let suspicious = is_junk_url(u, false);
            let mut edge_score: u8 = 0;
            if suspicious {
                edge_score = edge_score.saturating_add(40);
            }
            if !same_dir {
                edge_score = edge_score.saturating_add(25);
            }
            if is_edge {
                edge_score = edge_score.saturating_add(15);
            }
            ScoredMangaCandidate {
                url: u.clone(),
                bucket: 0,
                edge_score,
                order_idx: idx,
            }
        })
        .collect();

    let raw_extras = collect_all_html_css_images(html, base_url, stopped_engine);
    let mut extra_only = Vec::new();
    for (u, raw_bucket) in raw_extras {
        let k = normalize_compare_key(&u);
        if base_seen.contains(&k) {
            continue;
        }
        let same_dir = !dominant_dir.is_empty() && url_dir_key(&u) == dominant_dir;
        let adjusted = if same_dir {
            raw_bucket.saturating_sub(4).max(1)
        } else {
            raw_bucket.clamp(1, 40)
        };
        extra_only.push((u, adjusted));
    }

    let extra_len = extra_only.len();
    let expansions: Vec<ScoredMangaCandidate> = extra_only
        .into_iter()
        .enumerate()
        .map(|(idx, (u, hint_bucket))| {
            let spread_bucket = if extra_len > 1 {
                let scaled = (idx.saturating_mul(39)) / (extra_len - 1);
                u8::try_from(scaled + 1).unwrap_or(40)
            } else {
                1
            };
            let bucket =
                u16::midpoint(u16::from(hint_bucket), u16::from(spread_bucket)).clamp(1, 40);
            ScoredMangaCandidate {
                url: u,
                bucket: u8::try_from(bucket).unwrap_or(40),
                edge_score: 0,
                order_idx: clean_base.len() + idx,
            }
        })
        .collect();

    MangaLevelPool {
        baseline,
        expansions,
    }
}

#[must_use]
pub fn apply_manga_level(pool: &MangaLevelPool, level: i8) -> Vec<String> {
    let lvl = clamp_engine_level(level);
    if lvl == 0 {
        return pool.baseline.iter().map(|c| c.url.clone()).collect();
    }
    if lvl > 0 {
        let threshold = u8::try_from(lvl).unwrap_or(40);
        let mut out: Vec<String> = pool.baseline.iter().map(|c| c.url.clone()).collect();
        for item in &pool.expansions {
            if item.bucket <= threshold {
                out.push(item.url.clone());
            }
        }
        return out;
    }

    let total = pool.baseline.len();
    if total == 0 {
        return Vec::new();
    }
    let abs_lvl = usize::from(lvl.unsigned_abs());
    let drop_count = (total.saturating_mul(abs_lvl)).div_ceil(40);
    let keep_count = total.saturating_sub(drop_count);
    let mut ranked: Vec<&ScoredMangaCandidate> = pool.baseline.iter().collect();
    let mid = total / 2;
    ranked.sort_by_key(|c| {
        let dist_from_center = c.order_idx.abs_diff(mid);
        (
            std::cmp::Reverse(c.edge_score),
            std::cmp::Reverse(dist_from_center),
            c.order_idx,
        )
    });
    let dropped_indices: HashSet<usize> = ranked
        .into_iter()
        .take(total.saturating_sub(keep_count))
        .map(|c| c.order_idx)
        .collect();
    pool.baseline
        .iter()
        .filter(|c| !dropped_indices.contains(&c.order_idx))
        .map(|c| c.url.clone())
        .collect()
}

#[must_use]
pub fn split_manga_level_urls(pool: &MangaLevelPool, level: i8) -> (Vec<String>, Vec<String>) {
    let lvl = clamp_engine_level(level);
    if lvl <= 0 {
        return (apply_manga_level(pool, lvl), Vec::new());
    }
    let threshold = u8::try_from(lvl).unwrap_or(40);
    let baseline: Vec<String> = pool.baseline.iter().map(|c| c.url.clone()).collect();
    let expansions: Vec<String> = pool
        .expansions
        .iter()
        .filter(|item| item.bucket <= threshold)
        .map(|item| item.url.clone())
        .collect();
    (baseline, expansions)
}

fn collect_source_expansion_entries(
    html: &str,
    page_url: &Url,
    base_seen: &mut HashSet<String>,
) -> Vec<(CatalogEntry, u8)> {
    let doc = Html::parse_document(html);
    let base = effective_base_url(&doc, page_url);
    let page_host = normalize_rule_domain(page_url.as_str());
    let mut raw_extras: Vec<(CatalogEntry, u8)> = Vec::new();
    for a in doc.select(&ANCHOR_SEL) {
        let Some(href) = a.value().attr("href") else {
            continue;
        };
        let Some(abs) = abs_url(&base, href) else {
            continue;
        };
        if normalize_rule_domain(abs.as_str()) != page_host {
            continue;
        }
        let path_low = abs.path().to_ascii_lowercase();
        if path_low.trim_matches('/').is_empty()
            || path_low == page_url.path().to_ascii_lowercase()
            || NON_CARD_PATHS.iter().any(|p| path_low.starts_with(p))
        {
            continue;
        }
        let key = normalize_compare_key(abs.as_str());
        if !base_seen.insert(key) {
            continue;
        }
        let cover = extract_card_cover(a, &base).or_else(|| {
            a.parent()
                .and_then(ElementRef::wrap)
                .and_then(|p| extract_card_cover(p, &base))
        });
        let title = a
            .value()
            .attr("title")
            .map(clean_text)
            .filter(|s| !s.is_empty())
            .or_else(|| {
                let txt = clean_text(&a.text().collect::<Vec<_>>().join(" "));
                (!txt.is_empty() && txt.chars().count() <= 140).then_some(txt)
            })
            .or_else(|| {
                a.select(&ALL_IMG_SEL)
                    .filter_map(|img| img.value().attr("alt"))
                    .map(clean_cover_alt_title)
                    .find(|s| !s.is_empty())
            });
        let Some(title) = title else {
            continue;
        };
        let chrome = is_inside_chrome(a);
        let bucket = match (cover.is_some(), chrome) {
            (true, false) => 6,
            (false, false) => 18,
            (true, true) => 28,
            (false, true) => 36,
        };
        raw_extras.push((
            CatalogEntry {
                url: abs,
                title,
                alt_titles: Vec::new(),
                cover,
                latest_chapter: None,
                status: None,
                genres: Vec::new(),
                source_id: None,
                chapter_count: None,
                updated_at: None,
            },
            bucket,
        ));
    }
    raw_extras
}

#[must_use]
pub fn build_source_level_pool(
    html: &str,
    page_url: &Url,
    baseline_entries: &[CatalogEntry],
) -> SourceLevelPool {
    let mut base_seen = HashSet::new();
    let mut baseline = Vec::new();
    for (idx, entry) in baseline_entries.iter().enumerate() {
        let key = normalize_compare_key(entry.url.as_str());
        if !base_seen.insert(key) {
            continue;
        }
        let mut trust: u8 = 50;
        if entry.cover.is_some() {
            trust = trust.saturating_add(25);
        }
        if entry.title.chars().count() >= 4 {
            trust = trust.saturating_add(15);
        }
        if !entry.genres.is_empty() || entry.latest_chapter.is_some() {
            trust = trust.saturating_add(10);
        }
        baseline.push(ScoredSourceCandidate {
            entry: entry.clone(),
            bucket: 0,
            trust_score: trust,
            order_idx: idx,
        });
    }

    let raw_extras = collect_source_expansion_entries(html, page_url, &mut base_seen);
    let extra_len = raw_extras.len();
    let expansions = raw_extras
        .into_iter()
        .enumerate()
        .map(|(idx, (entry, hint_bucket))| {
            let spread = if extra_len > 1 {
                let s = (idx.saturating_mul(39)) / (extra_len - 1);
                u8::try_from(s + 1).unwrap_or(40)
            } else {
                1
            };
            let bucket = u16::midpoint(u16::from(hint_bucket), u16::from(spread)).clamp(1, 40);
            ScoredSourceCandidate {
                entry,
                bucket: u8::try_from(bucket).unwrap_or(40),
                trust_score: 40,
                order_idx: baseline.len() + idx,
            }
        })
        .collect();

    SourceLevelPool {
        baseline,
        expansions,
    }
}

#[must_use]
pub fn apply_source_level(pool: &SourceLevelPool, level: i8) -> Vec<CatalogEntry> {
    let lvl = clamp_engine_level(level);
    if lvl == 0 {
        return pool.baseline.iter().map(|c| c.entry.clone()).collect();
    }
    if lvl > 0 {
        let threshold = u8::try_from(lvl).unwrap_or(40);
        let mut out: Vec<CatalogEntry> = pool.baseline.iter().map(|c| c.entry.clone()).collect();
        for item in &pool.expansions {
            if item.bucket <= threshold {
                out.push(item.entry.clone());
            }
        }
        return out;
    }

    let total = pool.baseline.len();
    if total == 0 {
        return Vec::new();
    }
    let abs_lvl = usize::from(lvl.unsigned_abs());
    let drop_count = (total.saturating_mul(abs_lvl)).div_ceil(40);
    let keep_count = total.saturating_sub(drop_count);
    let mut ranked: Vec<&ScoredSourceCandidate> = pool.baseline.iter().collect();
    ranked.sort_by_key(|c| (c.trust_score, std::cmp::Reverse(c.order_idx)));
    let dropped: HashSet<usize> = ranked
        .into_iter()
        .take(total.saturating_sub(keep_count))
        .map(|c| c.order_idx)
        .collect();
    pool.baseline
        .iter()
        .filter(|c| !dropped.contains(&c.order_idx))
        .map(|c| c.entry.clone())
        .collect()
}

fn stable_class_selector(tag: &str, tokens: &[String]) -> Option<String> {
    let clean_tag = if SAFE_TAG_RE.is_match(tag) { tag } else { "" };
    let stable: Vec<&str> = tokens
        .iter()
        .map(String::as_str)
        .filter(|t| SAFE_CLASS_RE.is_match(t) && !DYNAMIC_CLASS_RE.is_match(t))
        .take(2)
        .collect();
    if stable.is_empty() {
        return None;
    }
    let mut sel = String::from(clean_tag);
    for cls in stable {
        sel.push('.');
        sel.push_str(cls);
    }
    validate_css_selector(&sel).ok()
}

fn common_class_selector(samples: &[&PickedElementSample]) -> Option<String> {
    let first = samples.first()?;
    let mut shared: Vec<String> = first
        .class_tokens
        .iter()
        .filter(|t| SAFE_CLASS_RE.is_match(t) && !DYNAMIC_CLASS_RE.is_match(t))
        .cloned()
        .collect();
    for s in samples.iter().skip(1) {
        let other: HashSet<&str> = s.class_tokens.iter().map(String::as_str).collect();
        shared.retain(|tok| other.contains(tok.as_str()));
    }
    let tag = if samples.iter().all(|s| s.tag_name == first.tag_name) {
        first.tag_name.as_str()
    } else {
        ""
    };
    stable_class_selector(tag, &shared)
}

fn common_ancestor_selector(samples: &[&PickedElementSample]) -> Option<String> {
    let first = samples.first()?;
    for anc in &first.ancestor_selectors {
        if samples
            .iter()
            .skip(1)
            .all(|s| s.ancestor_selectors.iter().any(|o| o == anc))
            && let Ok(valid) = validate_css_selector(anc)
        {
            return Some(valid);
        }
    }
    None
}

fn candidate_selectors_for_group(
    samples: &[&PickedElementSample],
    leaf_fallback: &str,
) -> Vec<String> {
    let mut out = Vec::new();
    let mut seen = HashSet::new();
    let mut push_valid = |cand: String| {
        if let Ok(v) = validate_css_selector(&cand)
            && seen.insert(v.clone())
        {
            out.push(v);
        }
    };

    if let Some(anc) = common_ancestor_selector(samples) {
        if let Some(common_cls) = common_class_selector(samples) {
            push_valid(format!("{anc} {common_cls}"));
        }
        let leaf = samples
            .first()
            .map(|s| s.tag_name.as_str())
            .filter(|t| !t.is_empty() && samples.iter().all(|s| s.tag_name == *t))
            .unwrap_or(leaf_fallback);
        push_valid(format!("{anc} {leaf}"));
    }

    if let Some(common_cls) = common_class_selector(samples) {
        push_valid(common_cls);
    }

    if let Some(first) = samples.first() {
        push_valid(first.general_selector.clone());
        if samples.len() == 1 {
            push_valid(first.selector.clone());
            for anc in &first.ancestor_selectors {
                if !first.tag_name.is_empty() {
                    push_valid(format!("{anc} {}", first.tag_name));
                }
            }
        } else {
            let joined = samples
                .iter()
                .map(|s| s.selector.as_str())
                .collect::<Vec<_>>()
                .join(", ");
            push_valid(joined);
        }
    }
    out
}

fn extract_manga_images_with_selector(
    doc: &Html,
    base_url: &Url,
    selector_str: &str,
) -> Vec<String> {
    let Ok(sel) = Selector::parse(selector_str) else {
        return Vec::new();
    };
    let mut out = Vec::new();
    let mut seen = HashSet::new();
    for el in doc.select(&sel) {
        if let Some(u) = extract_best_img_attr(el, base_url) {
            let key = normalize_compare_key(&u);
            if seen.insert(key) {
                out.push(u);
            }
            continue;
        }
        if let Some(style) = el.value().attr("style") {
            for cap in BG_URL_RE.captures_iter(style) {
                if let Some(abs) = abs_url(base_url, cap.get(1).map_or("", |m| m.as_str())) {
                    let u = abs.to_string();
                    if seen.insert(normalize_compare_key(&u)) {
                        out.push(u);
                    }
                }
            }
        }
        for img in el.select(&ALL_IMG_SEL) {
            if let Some(u) = extract_best_img_attr(img, base_url)
                && seen.insert(normalize_compare_key(&u))
            {
                out.push(u);
            }
        }
    }
    out
}

fn extract_first_href(doc: &Html, base_url: &Url, selector_str: &str) -> Option<String> {
    let sel = Selector::parse(selector_str).ok()?;
    for el in doc.select(&sel) {
        if let Some(href) = el
            .value()
            .attr("href")
            .or_else(|| el.value().attr("data-href"))
            .or_else(|| el.value().attr("data-url"))
            && let Some(abs) = abs_url(base_url, href)
        {
            return Some(abs.to_string());
        }
        for a in el.select(&ANCHOR_SEL) {
            if let Some(href) = a.value().attr("href")
                && let Some(abs) = abs_url(base_url, href)
            {
                return Some(abs.to_string());
            }
        }
    }
    None
}

fn extract_all_hrefs(doc: &Html, base_url: &Url, selector_str: &str) -> Vec<String> {
    let Ok(sel) = Selector::parse(selector_str) else {
        return Vec::new();
    };
    let mut out = Vec::new();
    let mut seen = HashSet::new();
    for el in doc.select(&sel) {
        if let Some(href) = el.value().attr("href")
            && let Some(abs) = abs_url(base_url, href)
        {
            let u = abs.to_string();
            if seen.insert(normalize_compare_key(&u)) {
                out.push(u);
            }
        }
        for a in el.select(&ANCHOR_SEL) {
            if let Some(href) = a.value().attr("href")
                && let Some(abs) = abs_url(base_url, href)
            {
                let u = abs.to_string();
                if seen.insert(normalize_compare_key(&u)) {
                    out.push(u);
                }
            }
        }
    }
    out
}

fn extract_texts(doc: &Html, selector_str: &str) -> Vec<String> {
    let Ok(sel) = Selector::parse(selector_str) else {
        return Vec::new();
    };
    let mut out = Vec::new();
    let mut seen = HashSet::new();
    for el in doc.select(&sel) {
        let t = clean_text(&el.text().collect::<Vec<_>>().join(" "));
        if !t.is_empty() && seen.insert(t.to_ascii_lowercase()) {
            out.push(t);
        }
    }
    out
}

#[must_use]
pub fn extract_baseline_manga_snapshot(
    html: &str,
    page_url: &Url,
    stopped_engine: StoppedEngine,
) -> MangaExtractionSnapshot {
    let doc = Html::parse_document(html);
    let raw_imgs = match stopped_engine {
        StoppedEngine::MangaRawRegex => extract_layer_raw(html, page_url),
        _ => extract_layer_html(html, page_url),
    };
    let images = select_image_groups(raw_imgs.clone(), None, false)
        .into_iter()
        .next()
        .unwrap_or(raw_imgs);
    let title = extract_series_title(&doc, page_url);
    let meta = extract_page_metadata(html, page_url);
    let home_url = meta
        .parent_series_url
        .clone()
        .or_else(|| extract_parent_series_url(&doc, page_url));
    let chapters = extract_chapter_list(&doc, page_url);
    let cover = meta.cover_data.into_iter().next();
    MangaExtractionSnapshot {
        images,
        title,
        cover,
        tags: meta.meta_tags,
        chapter_urls: chapters.into_iter().map(|c| c.url).collect(),
        prev_chapter: meta.prev_link,
        next_chapter: meta.next_link,
        home_url,
    }
}

#[must_use]
pub fn apply_manga_filter_rule(
    html: &str,
    page_url: &Url,
    stopped_engine: StoppedEngine,
    rule: &SavedFilterRule,
    baseline: &MangaExtractionSnapshot,
) -> MangaExtractionSnapshot {
    let doc = Html::parse_document(html);
    let base = effective_base_url(&doc, page_url);
    let mut snap = baseline.clone();

    if let Some(sel) = rule.selectors.get(MangaTargetKind::StoryImages.as_key()) {
        let found = extract_manga_images_with_selector(&doc, &base, sel);
        if !found.is_empty() {
            snap.images = found;
        }
    } else if matches!(stopped_engine, StoppedEngine::MangaRawRegex) && snap.images.is_empty() {
        snap.images = extract_layer_raw(html, &base);
    }

    if let Some(sel) = rule.selectors.get(MangaTargetKind::Title.as_key())
        && let Some(t) = extract_texts(&doc, sel).into_iter().next()
    {
        snap.title = t;
    }
    if let Some(sel) = rule.selectors.get(MangaTargetKind::Cover.as_key())
        && let Some(u) = extract_manga_images_with_selector(&doc, &base, sel)
            .into_iter()
            .next()
    {
        snap.cover = Some(u);
    }
    if let Some(sel) = rule.selectors.get(MangaTargetKind::Tags.as_key()) {
        let tags = extract_texts(&doc, sel);
        if !tags.is_empty() {
            snap.tags = tags;
        }
    }
    if let Some(sel) = rule.selectors.get(MangaTargetKind::ChapterList.as_key()) {
        let chs = extract_all_hrefs(&doc, &base, sel);
        if !chs.is_empty() {
            snap.chapter_urls = chs;
        }
    }
    if let Some(sel) = rule.selectors.get(MangaTargetKind::PrevChapter.as_key())
        && let Some(u) = extract_first_href(&doc, &base, sel)
    {
        snap.prev_chapter = Some(u);
    }
    if let Some(sel) = rule.selectors.get(MangaTargetKind::NextChapter.as_key())
        && let Some(u) = extract_first_href(&doc, &base, sel)
    {
        snap.next_chapter = Some(u);
    }
    if let Some(sel) = rule.selectors.get(MangaTargetKind::HomeButton.as_key())
        && let Some(u) = extract_first_href(&doc, &base, sel)
    {
        snap.home_url = Some(u);
    }
    snap
}

fn matches_opt_url(actual: Option<&str>, expected: Option<&str>) -> bool {
    let Some(exp) = expected else {
        return false;
    };
    actual.map(normalize_compare_key).as_deref() == Some(normalize_compare_key(exp).as_str())
}

fn manga_snapshot_matches_samples(
    snap: &MangaExtractionSnapshot,
    samples: &[PickedElementSample],
) -> bool {
    let img_set: HashSet<String> = snap
        .images
        .iter()
        .map(|u| normalize_compare_key(u))
        .collect();
    let img_paths: HashSet<String> = snap
        .images
        .iter()
        .filter_map(|u| normalized_full_path_key(u))
        .collect();
    let ch_set: HashSet<String> = snap
        .chapter_urls
        .iter()
        .map(|u| normalize_compare_key(u))
        .collect();
    let tag_set: HashSet<String> = snap
        .tags
        .iter()
        .map(|t| t.trim().to_ascii_lowercase())
        .collect();

    for sample in samples {
        let Some(kind) = MangaTargetKind::from_key(&sample.target_key) else {
            return false;
        };
        let matched = match kind {
            MangaTargetKind::StoryImages => sample
                .image_url
                .as_deref()
                .is_some_and(|u| matches_image_url_or_full_path(&img_set, &img_paths, u)),
            MangaTargetKind::Title => {
                let exp = sample.text_preview.trim().to_ascii_lowercase();
                !exp.is_empty() && snap.title.to_ascii_lowercase().contains(&exp)
            }
            MangaTargetKind::Cover => {
                matches_opt_image_url(snap.cover.as_deref(), sample.image_url.as_deref())
            }
            MangaTargetKind::Tags => {
                let exp = sample.text_preview.trim().to_ascii_lowercase();
                !exp.is_empty() && tag_set.iter().any(|t| t.contains(&exp))
            }
            MangaTargetKind::ChapterList => sample.href.as_deref().map_or_else(
                || !snap.chapter_urls.is_empty(),
                |h| ch_set.contains(&normalize_compare_key(h)),
            ),
            MangaTargetKind::PrevChapter => {
                matches_opt_url(snap.prev_chapter.as_deref(), sample.href.as_deref())
            }
            MangaTargetKind::NextChapter => {
                matches_opt_url(snap.next_chapter.as_deref(), sample.href.as_deref())
            }
            MangaTargetKind::HomeButton => {
                matches_opt_url(snap.home_url.as_deref(), sample.href.as_deref())
            }
        };
        if !matched {
            return false;
        }
    }
    true
}

fn build_filter_candidates(
    samples: &[PickedElementSample],
    default_leaf: &str,
) -> Vec<SavedFilterRule> {
    if samples.is_empty() {
        return vec![SavedFilterRule {
            filter_name: "engine_baseline".to_owned(),
            selectors: BTreeMap::new(),
            exclude_selectors: Vec::new(),
            min_image_edge: None,
            allow_outside_main: false,
        }];
    }
    let mut grouped: BTreeMap<String, Vec<&PickedElementSample>> = BTreeMap::new();
    for s in samples {
        grouped.entry(s.target_key.clone()).or_default().push(s);
    }
    let mut per_key_cands: BTreeMap<String, Vec<String>> = BTreeMap::new();
    let mut max_depth = 1usize;
    for (key, group) in &grouped {
        let leaf = if key == "story_images" || key == "cover" {
            "img"
        } else if key == "search_box" {
            "input"
        } else if key == "manga_cards" || key == "chapter_list" || key == "next_page" {
            "a[href]"
        } else {
            default_leaf
        };
        let cands = candidate_selectors_for_group(group, leaf);
        max_depth = max_depth.max(cands.len());
        per_key_cands.insert(key.clone(), cands);
    }

    let mut rules = Vec::new();
    for round in 0..max_depth.min(8) {
        let mut selectors = BTreeMap::new();
        for (key, cands) in &per_key_cands {
            if let Some(chosen) = cands.get(round).or_else(|| cands.last()) {
                selectors.insert(key.clone(), chosen.clone());
            }
        }
        rules.push(SavedFilterRule {
            filter_name: format!("candidate_filter_{}", round + 1),
            selectors,
            exclude_selectors: Vec::new(),
            min_image_edge: None,
            allow_outside_main: round >= 2,
        });
    }
    rules
}

#[must_use]
pub fn search_manga_filter(
    html: &str,
    page_url: &Url,
    stopped_engine: StoppedEngine,
    samples: &[PickedElementSample],
    baseline: &MangaExtractionSnapshot,
) -> MangaFilterSearchResult {
    let candidates = build_filter_candidates(samples, "*");
    let mut tried = 0usize;
    for rule in candidates {
        tried += 1;
        let extracted = apply_manga_filter_rule(html, page_url, stopped_engine, &rule, baseline);
        if samples.is_empty() || manga_snapshot_matches_samples(&extracted, samples) {
            let diff = compute_manga_preview_diff(baseline, &extracted);
            return MangaFilterSearchResult {
                matched: true,
                tried_filters: tried,
                winning_rule: Some(rule),
                extracted,
                diff,
            };
        }
    }
    MangaFilterSearchResult {
        matched: false,
        tried_filters: tried,
        winning_rule: None,
        extracted: baseline.clone(),
        diff: EnginePreviewDiff::default(),
    }
}

fn extract_source_cards_with_selector(
    doc: &Html,
    base: &Url,
    card_sel_str: &str,
    title_sel_str: Option<&str>,
    cover_sel_str: Option<&str>,
) -> Vec<SourceCardSnapshot> {
    let Ok(card_sel) = Selector::parse(card_sel_str) else {
        return Vec::new();
    };
    let title_sel = title_sel_str.and_then(|s| Selector::parse(s).ok());
    let cover_sel = cover_sel_str.and_then(|s| Selector::parse(s).ok());
    let mut cards = Vec::new();
    let mut seen = HashSet::new();
    for el in doc.select(&card_sel) {
        let href = el
            .value()
            .attr("href")
            .and_then(|h| abs_url(base, h))
            .or_else(|| {
                el.select(&ANCHOR_SEL)
                    .filter_map(|a| a.value().attr("href"))
                    .find_map(|h| abs_url(base, h))
            });
        let Some(url) = href else {
            continue;
        };
        let url_str = url.to_string();
        if !seen.insert(normalize_compare_key(&url_str)) {
            continue;
        }
        let title = title_sel
            .as_ref()
            .and_then(|sel| {
                el.select(sel)
                    .map(|n| clean_text(&n.text().collect::<Vec<_>>().join(" ")))
                    .find(|t| !t.is_empty())
            })
            .or_else(|| {
                el.value()
                    .attr("title")
                    .map(clean_text)
                    .filter(|s| !s.is_empty())
            })
            .or_else(|| {
                let txt = clean_text(&el.text().collect::<Vec<_>>().join(" "));
                (!txt.is_empty()).then_some(txt)
            })
            .unwrap_or_default();
        let cover = cover_sel
            .as_ref()
            .and_then(|sel| el.select(sel).find_map(|n| extract_best_img_attr(n, base)))
            .or_else(|| extract_card_cover(el, base).map(|u| u.to_string()));
        cards.push(SourceCardSnapshot {
            url: url_str,
            title,
            cover,
        });
    }
    cards
}

#[must_use]
pub fn snapshot_from_catalog_page(page: &CatalogPage) -> SourceExtractionSnapshot {
    SourceExtractionSnapshot {
        cards: page
            .entries
            .iter()
            .map(|e| SourceCardSnapshot {
                url: e.url.to_string(),
                title: e.title.clone(),
                cover: e.cover.as_ref().map(Url::to_string),
            })
            .collect(),
        title: page.title.clone(),
        cover: page
            .entries
            .first()
            .and_then(|e| e.cover.as_ref().map(Url::to_string)),
        next_page: page.pagination.next_url.as_ref().map(Url::to_string),
        tag_filters: page.categories.iter().map(|c| c.label.clone()).collect(),
        search_template: page.search_url_template.clone(),
    }
}

#[must_use]
pub fn apply_source_filter_rule(
    html: &str,
    page_url: &Url,
    rule: &SavedFilterRule,
    baseline: &SourceExtractionSnapshot,
) -> SourceExtractionSnapshot {
    let doc = Html::parse_document(html);
    let base = effective_base_url(&doc, page_url);
    let mut snap = baseline.clone();
    let title_sel = rule
        .selectors
        .get(SourceTargetKind::Title.as_key())
        .map(String::as_str);
    let cover_sel = rule
        .selectors
        .get(SourceTargetKind::Cover.as_key())
        .map(String::as_str);

    if let Some(card_sel) = rule.selectors.get(SourceTargetKind::MangaCards.as_key()) {
        let found = extract_source_cards_with_selector(&doc, &base, card_sel, title_sel, cover_sel);
        if !found.is_empty() {
            snap.cards = found;
        }
    }
    if let Some(sel) = title_sel
        && let Some(t) = extract_texts(&doc, sel).into_iter().next()
    {
        if snap.cards.is_empty() {
            snap.title = t;
        } else if let Some(first) = snap.cards.first()
            && !first.title.is_empty()
        {
            snap.title = first.title.clone();
        } else {
            snap.title = t;
        }
    }
    if let Some(sel) = cover_sel
        && let Some(c) = extract_manga_images_with_selector(&doc, &base, sel)
            .into_iter()
            .next()
    {
        snap.cover = Some(c);
    }
    if let Some(sel) = rule.selectors.get(SourceTargetKind::NextPage.as_key())
        && let Some(u) = extract_first_href(&doc, &base, sel)
    {
        snap.next_page = Some(u);
    }
    if let Some(sel) = rule.selectors.get(SourceTargetKind::TagFilter.as_key()) {
        let tags = extract_texts(&doc, sel);
        if !tags.is_empty() {
            snap.tag_filters = tags;
        }
    }
    if let Some(sel) = rule.selectors.get(SourceTargetKind::SearchBox.as_key())
        && let Ok(parsed_sel) = Selector::parse(sel)
        && let Some(input) = doc.select(&parsed_sel).next()
    {
        let name = input.value().attr("name").unwrap_or("q");
        let action = input
            .ancestors()
            .filter_map(ElementRef::wrap)
            .find(|e| e.value().name() == "form")
            .and_then(|f| f.value().attr("action"))
            .and_then(|a| abs_url(&base, a))
            .unwrap_or_else(|| page_url.clone());
        let sep = if action.as_str().contains('?') {
            "&"
        } else {
            "?"
        };
        snap.search_template = Some(format!("{action}{sep}{name}={{query}}"));
    }
    snap
}

fn source_snapshot_matches_samples(
    snap: &SourceExtractionSnapshot,
    samples: &[PickedElementSample],
) -> bool {
    let card_urls: HashSet<String> = snap
        .cards
        .iter()
        .map(|c| normalize_compare_key(&c.url))
        .collect();
    let card_covers: HashSet<String> = snap
        .cards
        .iter()
        .filter_map(|c| c.cover.as_deref().map(normalize_compare_key))
        .collect();
    let card_cover_paths: HashSet<String> = snap
        .cards
        .iter()
        .filter_map(|c| c.cover.as_deref().and_then(normalized_full_path_key))
        .collect();
    let tag_set: HashSet<String> = snap
        .tag_filters
        .iter()
        .map(|t| t.trim().to_ascii_lowercase())
        .collect();

    for sample in samples {
        let Some(kind) = SourceTargetKind::from_key(&sample.target_key) else {
            return false;
        };
        match kind {
            SourceTargetKind::MangaCards => {
                let url_hit = sample
                    .href
                    .as_deref()
                    .is_some_and(|h| card_urls.contains(&normalize_compare_key(h)));
                let cover_hit = sample.image_url.as_deref().is_some_and(|u| {
                    matches_image_url_or_full_path(&card_covers, &card_cover_paths, u)
                });
                if !url_hit && !cover_hit {
                    return false;
                }
            }
            SourceTargetKind::Title => {
                let expected = sample.text_preview.trim().to_ascii_lowercase();
                if expected.is_empty() {
                    return false;
                }
                let hit = snap.title.to_ascii_lowercase().contains(&expected)
                    || snap
                        .cards
                        .iter()
                        .any(|c| c.title.to_ascii_lowercase().contains(&expected));
                if !hit {
                    return false;
                }
            }
            SourceTargetKind::Cover => {
                let Some(ref expected) = sample.image_url else {
                    return false;
                };
                let hit = matches_opt_image_url(snap.cover.as_deref(), Some(expected.as_str()))
                    || matches_image_url_or_full_path(&card_covers, &card_cover_paths, expected);
                if !hit {
                    return false;
                }
            }
            SourceTargetKind::NextPage => {
                let Some(ref expected) = sample.href else {
                    return false;
                };
                if snap
                    .next_page
                    .as_deref()
                    .map(normalize_compare_key)
                    .as_deref()
                    != Some(normalize_compare_key(expected).as_str())
                {
                    return false;
                }
            }
            SourceTargetKind::TagFilter => {
                let expected = sample.text_preview.trim().to_ascii_lowercase();
                if expected.is_empty() || !tag_set.iter().any(|t| t.contains(&expected)) {
                    return false;
                }
            }
            SourceTargetKind::SearchBox => {
                if snap.search_template.as_deref().unwrap_or("").is_empty() {
                    return false;
                }
            }
        }
    }
    true
}

#[must_use]
pub fn search_source_filter(
    html: &str,
    page_url: &Url,
    samples: &[PickedElementSample],
    baseline: &SourceExtractionSnapshot,
) -> SourceFilterSearchResult {
    let candidates = build_filter_candidates(samples, "*");
    let mut tried = 0usize;
    for rule in candidates {
        tried += 1;
        let extracted = apply_source_filter_rule(html, page_url, &rule, baseline);
        if samples.is_empty() || source_snapshot_matches_samples(&extracted, samples) {
            let diff = compute_source_preview_diff(baseline, &extracted);
            return SourceFilterSearchResult {
                matched: true,
                tried_filters: tried,
                winning_rule: Some(rule),
                extracted,
                diff,
            };
        }
    }
    SourceFilterSearchResult {
        matched: false,
        tried_filters: tried,
        winning_rule: None,
        extracted: baseline.clone(),
        diff: EnginePreviewDiff::default(),
    }
}

fn finalize_preview_diff(
    image_changes: Vec<PreviewImageItem>,
    text_changes: Vec<PreviewTextItem>,
) -> EnginePreviewDiff {
    let added_count = image_changes
        .iter()
        .filter(|i| i.change == PreviewChangeKind::Added)
        .count();
    let removed_count = image_changes
        .iter()
        .filter(|i| i.change == PreviewChangeKind::Removed)
        .count();
    let visible_images: Vec<PreviewImageItem> = image_changes
        .iter()
        .take(ENGINE_TUNE_PREVIEW_MAX_IMAGES)
        .cloned()
        .collect();
    let overflow_count = image_changes
        .len()
        .saturating_sub(ENGINE_TUNE_PREVIEW_MAX_IMAGES);
    let has_changes = !image_changes.is_empty() || !text_changes.is_empty();
    EnginePreviewDiff {
        image_changes,
        visible_images,
        overflow_count,
        added_count,
        removed_count,
        text_changes,
        has_changes,
    }
}

#[must_use]
pub fn compute_image_list_preview_diff(before: &[String], after: &[String]) -> EnginePreviewDiff {
    let before_keys: HashSet<String> = before.iter().map(|u| normalize_compare_key(u)).collect();
    let after_keys: HashSet<String> = after.iter().map(|u| normalize_compare_key(u)).collect();
    let mut changes = Vec::new();
    for u in after {
        if !before_keys.contains(&normalize_compare_key(u)) {
            changes.push(PreviewImageItem {
                url: u.clone(),
                label: None,
                change: PreviewChangeKind::Added,
            });
        }
    }
    for u in before {
        if !after_keys.contains(&normalize_compare_key(u)) {
            changes.push(PreviewImageItem {
                url: u.clone(),
                label: None,
                change: PreviewChangeKind::Removed,
            });
        }
    }
    finalize_preview_diff(changes, Vec::new())
}

#[must_use]
pub fn compute_manga_preview_diff(
    before: &MangaExtractionSnapshot,
    after: &MangaExtractionSnapshot,
) -> EnginePreviewDiff {
    let mut base = compute_image_list_preview_diff(&before.images, &after.images);
    let mut text_changes = Vec::new();
    let mut push_diff = |field: &str, b: String, a: String| {
        if b.trim() != a.trim() {
            text_changes.push(PreviewTextItem {
                field_key: field.to_owned(),
                before: b,
                after: a,
            });
        }
    };
    push_diff("title", before.title.clone(), after.title.clone());
    push_diff(
        "cover",
        before.cover.clone().unwrap_or_default(),
        after.cover.clone().unwrap_or_default(),
    );
    push_diff("tags", before.tags.join(", "), after.tags.join(", "));
    if before.chapter_urls.len() != after.chapter_urls.len() {
        push_diff(
            "chapter_list",
            before.chapter_urls.len().to_string(),
            after.chapter_urls.len().to_string(),
        );
    }
    push_diff(
        "prev_chapter",
        before.prev_chapter.clone().unwrap_or_default(),
        after.prev_chapter.clone().unwrap_or_default(),
    );
    push_diff(
        "next_chapter",
        before.next_chapter.clone().unwrap_or_default(),
        after.next_chapter.clone().unwrap_or_default(),
    );
    push_diff(
        "home_button",
        before.home_url.clone().unwrap_or_default(),
        after.home_url.clone().unwrap_or_default(),
    );
    base.has_changes = base.has_changes || !text_changes.is_empty();
    base.text_changes = text_changes;
    base
}

#[must_use]
pub fn compute_source_preview_diff(
    before: &SourceExtractionSnapshot,
    after: &SourceExtractionSnapshot,
) -> EnginePreviewDiff {
    let before_keys: HashSet<String> = before
        .cards
        .iter()
        .map(|c| normalize_compare_key(&c.url))
        .collect();
    let after_keys: HashSet<String> = after
        .cards
        .iter()
        .map(|c| normalize_compare_key(&c.url))
        .collect();
    let mut image_changes = Vec::new();
    for card in &after.cards {
        if !before_keys.contains(&normalize_compare_key(&card.url)) {
            image_changes.push(PreviewImageItem {
                url: card.cover.clone().unwrap_or_default(),
                label: Some(card.title.clone()),
                change: PreviewChangeKind::Added,
            });
        }
    }
    for card in &before.cards {
        if !after_keys.contains(&normalize_compare_key(&card.url)) {
            image_changes.push(PreviewImageItem {
                url: card.cover.clone().unwrap_or_default(),
                label: Some(card.title.clone()),
                change: PreviewChangeKind::Removed,
            });
        }
    }
    let mut text_changes = Vec::new();
    let mut push_diff = |field: &str, b: String, a: String| {
        if b.trim() != a.trim() {
            text_changes.push(PreviewTextItem {
                field_key: field.to_owned(),
                before: b,
                after: a,
            });
        }
    };
    push_diff("title", before.title.clone(), after.title.clone());
    push_diff(
        "next_page",
        before.next_page.clone().unwrap_or_default(),
        after.next_page.clone().unwrap_or_default(),
    );
    push_diff(
        "tag_filter",
        before.tag_filters.join(", "),
        after.tag_filters.join(", "),
    );
    push_diff(
        "search_box",
        before.search_template.clone().unwrap_or_default(),
        after.search_template.clone().unwrap_or_default(),
    );
    finalize_preview_diff(image_changes, text_changes)
}

#[must_use]
pub fn is_same_domain_url(a: &Url, b: &Url) -> bool {
    let ha = normalize_rule_domain(a.as_str());
    let hb = normalize_rule_domain(b.as_str());
    !ha.is_empty() && ha == hb
}

#[must_use]
pub fn is_login_or_paid_chapter_link(url: &Url, text: &str) -> bool {
    const PATH_BLOCK: &[&str] = &[
        "/login",
        "/signin",
        "/sign-in",
        "/signup",
        "/sign-up",
        "/register",
        "/auth",
        "/oauth",
        "/logout",
        "/vip",
        "/premium",
        "/subscribe",
        "/subscription",
        "/checkout",
        "/payment",
        "/paywall",
        "/billing",
        "/buy",
        "/purchase",
        "/recharge",
        "/topup",
        "/coin",
        "/dang-nhap",
        "/dang-ky",
        "/nap-xu",
        "/nap-tien",
    ];
    const TEXT_BLOCK: &[&str] = &[
        "đăng nhập",
        "dang nhap",
        "đăng ký",
        "dang ky",
        "trả phí",
        "tra phi",
        "mua chap",
        "mở khóa",
        "mo khoa",
        "nạp xu",
        "nạp tiền",
        "login",
        "log in",
        "sign in",
        "sign up",
        "register",
        "subscribe",
        "premium",
        "vip",
        "paywall",
        "unlock",
        "purchase",
        "buy coin",
        "課金",
        "購入",
        "有料",
        "ログイン",
        "결제",
        "구매",
        "로그인",
        "充值",
        "付费",
        "登录",
    ];
    let path_low = url.path().to_ascii_lowercase();
    let query_low = url.query().unwrap_or("").to_ascii_lowercase();
    let txt_low = text.to_lowercase();
    if PATH_BLOCK
        .iter()
        .any(|p| path_low.contains(p) || query_low.contains(p.trim_start_matches('/')))
    {
        return true;
    }
    TEXT_BLOCK.iter().any(|k| txt_low.contains(k))
}

#[must_use]
pub fn is_side_story_chapter_text(text: &str) -> bool {
    const SPECIALS: &[&str] = &[
        "ngoại truyện",
        "ngoai truyen",
        "extra",
        "special",
        "bonus",
        "omake",
        "side story",
        "prologue",
        "epilogue",
        "oneshot",
        "one-shot",
        "interlude",
        "番外",
        "特別",
        "外伝",
        "외전",
        "특별",
    ];
    let low = text.to_lowercase();
    SPECIALS.iter().any(|k| low.contains(k))
}

#[must_use]
pub fn build_chapter_expand_click_js(max_clicks: usize) -> String {
    let cap = max_clicks.clamp(1, 10);
    format!(
        r##"(async()=>{{const w=t=>new Promise(r=>setTimeout(r,t));const rx=/(?:^(?:chapters?(?:\s*\(?\s*\d+\s*\)?)?|episodes?(?:\s*\(?\s*\d+\s*\)?)?|chapter\s+list|list\s+chapters?|all\s+chapters?|all\s+episodes?|show\s+all|show\s+more|load\s+more|view\s+all|view\s+more|see\s+all|see\s+more|more\s+chapters?|more\s+episodes?|danh\s+sách\s+(?:chương|chap)|chương(?:\s*\(?\s*\d+\s*\)?)?|xem\s+thêm|xem\s+tất\s+cả|tất\s+cả\s+chương|hiện\s+thêm|tải\s+thêm|話一覧|エピソード|もっと見る|もっと読む|続きを見る|すべて見る|全て見る|すべて表示|全て表示|全話|エピソード一覧|목록|더보기|전체보기|展开|查看全部|แสดงเพิ่มเติม|ตอนทั้งหมด)$|(?:show\s+more|load\s+more|chapter\s+list|list\s+chapters?|more\s+(?:chapters?|episodes?)|all\s+(?:chapters?|episodes?)|view\s+all|see\s+all|xem\s+thêm|xem\s+tất\s+cả|tải\s+thêm|tất\s+cả\s+chương|danh\s+sách\s+(?:chương|chap)|もっと見る|もっと読む|話をもっと見る|続きを見る|すべて見る|全て見る|すべて表示|全て表示|全\s*\d+\s*話|エピソード一覧|더보기|전체보기|展开更多|查看全部))/i;const skipBad=/(?:cover|poster|gallery|artwork|image|photo|comment|review|reply|recommend|related|similar|genre|tag|synopsis|summary|description|about|info|detail|staff|author|artist|character|news|forum|discussion|follow|bookmark|share|report|rating|vote|login|log.?in|signin|sign.?in|signup|sign.?up|register|đăng.?nhập|dang.?nhap|đăng.?ký|dang.?ky|vip|premium|subscribe|subscription|unlock|buy|purchase|coin|pay|checkout|cart|wallet|nạp|trả.?phí|tra.?phi|mua|mở.?khóa|課金|購入|有料|ログイン|登録|결제|구매|로그인|충전|充值|付费|登录|注册)/i;const chRx=/(?:chapter|chap|ch\.?\s*\d|episode|ep\.?\s*\d|stories\/|viewer\/|第\s*\d|話|话|화|chương|chuong|ngoại\s*truyện|extra|special|omake|ตอน)/i;const countCh=()=>{{let c=0;for(const a of document.querySelectorAll('a[href],[data-href],[data-url],[data-chapter-url],[data-chapter-href],option[value]')){{const h=a.getAttribute('href')||a.getAttribute('data-href')||a.getAttribute('data-url')||a.getAttribute('data-chapter-url')||a.getAttribute('data-chapter-href')||a.getAttribute('value')||'';const t=(a.textContent||'').trim();if(chRx.test(h)||chRx.test(t))c++}}return c}};const capSize=()=>{{try{{if(!Array.isArray(window.__rtmagaCapJson))return 0;let n=0;for(const it of window.__rtmagaCapJson)n+=String((it&&it.body)||'').length;return n}}catch(_){{return 0}}}};const countState=()=>document.querySelectorAll('a[href],[data-href],[data-url],[data-chapter-url],[data-chapter-href],option[value]').length+countCh()*25+capSize();const scrollLists=()=>{{try{{const docH=Math.max(document.documentElement?document.documentElement.scrollHeight:0,document.body?document.body.scrollHeight:0);window.scrollTo(0,Math.min(docH,Math.max(900,(window.scrollY||0)+900)))}}catch(_){{}}for(const box of document.querySelectorAll('div,section,ul,ol,main')){{try{{if(box.scrollHeight>box.clientHeight+120&&/auto|scroll|overlay/.test(getComputedStyle(box).overflowY)&&box.querySelectorAll('a[href],[data-href],[data-chapter-url],li,button').length>=2){{box.scrollTop=box.scrollHeight;box.dispatchEvent(new Event('scroll'))}}}}catch(_){{}}}}}};const clickedEls=new WeakSet();let clicked=0;const maxClicks={cap};const started=Date.now();for(let round=0;round<maxClicks&&clicked<maxClicks&&Date.now()-started<6500;round++){{const beforeState=countState();scrollLists();await w(260);let did=false;for(const el of document.querySelectorAll('button,[role="tab"],[role="button"],a[href="#"],a[href^="javascript"],a[data-action],a[href]')){{if(clickedEls.has(el))continue;const h=(el.getAttribute('href')||'').trim();if(h&&!/^(#|javascript:)/i.test(h)){{try{{if(new URL(h,location.href).host!==location.host)continue}}catch(_){{continue}}}}const cls=String(el.className||'')+' '+(el.id||'');if(el.getAttribute('aria-selected')==='true'||el.getAttribute('aria-current')==='page'||el.getAttribute('aria-pressed')==='true')continue;const t=((el.innerText||el.textContent||'')+' '+(el.getAttribute('aria-label')||'')).replace(/\s+/g,' ').trim();if(!t||t.length>56||skipBad.test(t)||skipBad.test(cls)||skipBad.test(h)||!rx.test(t))continue;const r=el.getBoundingClientRect();if(r.width<=0||r.height<=0)continue;try{{clickedEls.add(el);el.scrollIntoView({{block:'center',behavior:'instant'}});el.click();clicked++;did=true;for(let k=0;k<3;k++){{await w(300);if(countState()>beforeState)break}}break}}catch(_){{}}}}if(countState()<=beforeState&&!did)break}}return String(clicked)}})()"##
    )
}

fn is_stray_chapter_ancestor(el: ElementRef<'_>) -> bool {
    const STRAY_HINTS: &[&str] = &[
        "sidebar",
        "recommend",
        "related",
        "latest",
        "recent",
        "new-update",
        "moi-cap-nhat",
        "truyen-moi",
        "lien-quan",
        "goi-y",
        "truyen-khac",
        "hot-list",
        "popular",
        "ranking",
        "more-comic",
        "other-manga",
        "similar",
        "suggest",
        "widget",
        "banner",
        "promo",
        "footer",
        "header",
        "navbar",
        "comment",
    ];
    let mut cur = Some(el);
    while let Some(node) = cur {
        let tag = node.value().name();
        if matches!(tag, "aside" | "footer" | "header" | "nav") {
            return true;
        }
        let cls = node
            .value()
            .attr("class")
            .unwrap_or("")
            .to_ascii_lowercase();
        let id = node.value().attr("id").unwrap_or("").to_ascii_lowercase();
        if STRAY_HINTS
            .iter()
            .any(|h| cls.contains(h) || id.contains(h))
        {
            return true;
        }
        cur = node.parent().and_then(ElementRef::wrap);
    }
    false
}

fn series_slug_tokens(series_url: &Url) -> Vec<String> {
    series_url
        .path()
        .split('/')
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_ascii_lowercase)
        .filter(|s| {
            !matches!(
                s.as_str(),
                "manga"
                    | "comic"
                    | "comics"
                    | "truyen"
                    | "truyen-tranh"
                    | "series"
                    | "title"
                    | "titles"
                    | "read"
                    | "book"
                    | "books"
                    | "work"
                    | "works"
                    | "webtoon"
                    | "webtoons"
                    | "novel"
                    | "novels"
                    | "viewer"
                    | "stories"
                    | "episode"
                    | "episodes"
                    | "chapter"
                    | "chapters"
                    | "en"
                    | "vi"
                    | "ja"
                    | "ko"
                    | "zh"
            )
        })
        .collect()
}

fn is_sibling_series_link(candidate: &Url, series_url: &Url) -> bool {
    const SERIES_PREFIXES: &[&str] = &[
        "works",
        "work",
        "manga",
        "comic",
        "comics",
        "series",
        "title",
        "titles",
        "truyen",
        "truyen-tranh",
        "book",
        "books",
        "webtoon",
        "webtoons",
        "novel",
        "novels",
    ];
    let cand_segs: Vec<&str> = candidate
        .path()
        .split('/')
        .filter(|s| !s.is_empty())
        .collect();
    if cand_segs.is_empty() {
        return true;
    }
    let has_chapter_query = candidate.query().is_some_and(|q| {
        let low = q.to_ascii_lowercase();
        low.contains("chap")
            || low.contains("episode")
            || low.contains("ep=")
            || low.contains("story")
            || low.contains("viewer")
    });
    if has_chapter_query {
        return false;
    }
    let first = cand_segs[0].to_ascii_lowercase();
    if matches!(
        first.as_str(),
        "magazines"
            | "magazine"
            | "authors"
            | "author"
            | "artists"
            | "artist"
            | "users"
            | "user"
            | "tags"
            | "tag"
            | "genres"
            | "genre"
            | "categories"
            | "category"
            | "rankings"
            | "ranking"
    ) {
        return true;
    }
    let series_segs: Vec<&str> = series_url
        .path()
        .split('/')
        .filter(|s| !s.is_empty())
        .collect();
    if series_segs.len() >= 2 {
        let s_first = series_segs[0].to_ascii_lowercase();
        if first == s_first
            && SERIES_PREFIXES.contains(&s_first.as_str())
            && let Some(c_raw) = cand_segs.get(1)
        {
            let s_id = series_segs[1].to_ascii_lowercase();
            let c_id = c_raw.to_ascii_lowercase();
            let same_series = if s_id.chars().all(|ch| ch.is_ascii_digit())
                && c_id.chars().all(|ch| ch.is_ascii_digit())
            {
                c_id == s_id
            } else {
                c_id == s_id || c_id.contains(&s_id) || s_id.contains(&c_id)
            };
            if !same_series {
                return true;
            }
        }
    }
    false
}

fn has_explicit_chapter_hint(url: &Url, label: &str) -> bool {
    const HINTS: &[&str] = &[
        "chapter",
        "chap",
        "ch.",
        "ch-",
        "ch_",
        "episode",
        "ep.",
        "ep-",
        "ep_",
        "viewer/",
        "stories/",
        "story/",
        "read/",
        "chương",
        "chuong",
        "tập",
        "tap",
        "第",
        "話",
        "话",
        "화",
        "ตอน",
    ];
    let path_low = url.path().to_ascii_lowercase();
    let label_low = label.to_lowercase();
    HINTS
        .iter()
        .any(|h| path_low.contains(h) || label_low.contains(h))
        || is_side_story_chapter_text(label)
        || is_side_story_chapter_text(url.path())
}

fn chapter_matches_series_slug(chapter_url: &Url, series_tokens: &[String]) -> bool {
    if series_tokens.is_empty() {
        return true;
    }
    let ch_path = chapter_url.path().to_ascii_lowercase();
    series_tokens
        .iter()
        .any(|tok| tok.len() >= 3 && ch_path.contains(tok))
}

fn collect_sidebar_chapter_urls(doc: &Html, base: &Url) -> HashSet<String> {
    let mut out = HashSet::new();
    for a in doc.select(&ANCHOR_SEL) {
        if !is_stray_chapter_ancestor(a) {
            continue;
        }
        if let Some(href) = a.value().attr("href")
            && let Some(abs) = abs_url(base, href)
        {
            out.insert(normalize_compare_key(abs.as_str()));
        }
    }
    out
}

fn collect_relaxed_dom_chapters(
    doc: &Html,
    base: &Url,
    series_url: &Url,
    series_tokens: &[String],
) -> Vec<(FoundChapter, u8)> {
    let Ok(sel) = Selector::parse(
        "a[href], [data-href], [data-hreflink], [data-url], [data-chapter-url], [data-chapter-href], option[value]",
    ) else {
        return Vec::new();
    };
    let series_key = normalize_compare_key(series_url.as_str());
    let mut out = Vec::new();
    let mut seen = HashSet::new();
    for el in doc.select(&sel) {
        let v = el.value();
        let raw_opt = if v.name() == "option" {
            v.attr("value").map(str::trim).filter(|s| {
                s.starts_with('/') || s.starts_with("http://") || s.starts_with("https://")
            })
        } else {
            v.attr("href")
                .or_else(|| v.attr("data-chapter-href"))
                .or_else(|| v.attr("data-chapter-url"))
                .or_else(|| v.attr("data-hreflink"))
                .or_else(|| v.attr("data-href"))
                .or_else(|| v.attr("data-url"))
                .map(str::trim)
                .filter(|s| !s.is_empty() && !s.starts_with('#'))
        };
        let Some(raw_href) = raw_opt else {
            continue;
        };
        let Some(abs) = abs_url(base, raw_href) else {
            continue;
        };
        if !is_same_domain_url(&abs, series_url) || is_sibling_series_link(&abs, series_url) {
            continue;
        }
        let key = normalize_compare_key(abs.as_str());
        if key == series_key || !seen.insert(key) {
            continue;
        }
        let text = clean_text(&el.text().collect::<Vec<_>>().join(" "));
        let title_attr = v.attr("title").map(clean_text).unwrap_or_default();
        let label = if text.is_empty() { title_attr } else { text };
        if is_login_or_paid_chapter_link(&abs, &label) {
            continue;
        }
        let num = extract_chapter_number_str(&label)
            .or_else(|| extract_chapter_number_str(abs.path()))
            .or_else(|| abs.query().and_then(extract_chapter_number_str));
        let is_special =
            is_side_story_chapter_text(&label) || is_side_story_chapter_text(abs.path());
        if num.is_none() && !is_special {
            continue;
        }
        if is_stray_chapter_ancestor(el) {
            continue;
        }
        let same_slug = chapter_matches_series_slug(&abs, series_tokens);
        if !same_slug && !has_explicit_chapter_hint(&abs, &label) {
            continue;
        }
        let bucket = if same_slug && is_special {
            3
        } else if same_slug {
            6
        } else {
            24
        };
        let display_name = if label.is_empty() {
            num.map_or_else(|| "Extra".to_owned(), |n| format!("Chapter {n}"))
        } else {
            label
        };
        out.push((
            FoundChapter {
                url: abs.to_string(),
                display_name,
                chapter_num: num,
            },
            bucket,
        ));
    }
    out
}

#[must_use]
pub fn build_chapter_level_pool(
    html: &str,
    series_url: &Url,
    baseline_chapters: &[FoundChapter],
    extra_page_chapters: &[FoundChapter],
) -> ChapterLevelPool {
    let doc = Html::parse_document(html);
    let base = effective_base_url(&doc, series_url);
    let sidebar_urls = collect_sidebar_chapter_urls(&doc, &base);
    let series_tokens = series_slug_tokens(series_url);

    let mut base_seen = HashSet::new();
    let mut baseline = Vec::new();
    for ch in baseline_chapters {
        let key = normalize_compare_key(&ch.url);
        if key.is_empty() || !base_seen.insert(key.clone()) {
            continue;
        }
        let mut stray_score: u8 = 0;
        if sidebar_urls.contains(&key) {
            stray_score = stray_score.saturating_add(60);
        }
        if let Ok(parsed) = Url::parse(&ch.url)
            && !chapter_matches_series_slug(&parsed, &series_tokens)
        {
            stray_score = stray_score.saturating_add(30);
        }
        if ch.chapter_num.is_none() && !is_side_story_chapter_text(&ch.display_name) {
            stray_score = stray_score.saturating_add(15);
        }
        let order_idx = baseline.len();
        baseline.push(ScoredChapterCandidate {
            chapter: ch.clone(),
            bucket: 0,
            stray_score,
            order_idx,
        });
    }

    let mut raw_extras: Vec<(FoundChapter, u8)> = Vec::new();
    let mut exp_seen = base_seen;
    for ch in extra_page_chapters {
        let Ok(parsed) = Url::parse(&ch.url) else {
            continue;
        };
        if !is_same_domain_url(&parsed, series_url)
            || is_login_or_paid_chapter_link(&parsed, &ch.display_name)
        {
            continue;
        }
        let key = normalize_compare_key(&ch.url);
        if key.is_empty() || !exp_seen.insert(key) {
            continue;
        }
        raw_extras.push((ch.clone(), 1));
    }
    for (ch, hint_bucket) in collect_relaxed_dom_chapters(&doc, &base, series_url, &series_tokens) {
        let key = normalize_compare_key(&ch.url);
        if key.is_empty() || !exp_seen.insert(key) {
            continue;
        }
        raw_extras.push((ch, hint_bucket));
    }

    let extra_len = raw_extras.len();
    let expansions = raw_extras
        .into_iter()
        .enumerate()
        .map(|(idx, (chapter, hint_bucket))| {
            let (lo, hi): (usize, usize) = match hint_bucket {
                1 => (1, 12),
                3 => (2, 14),
                6 => (4, 22),
                _ => (20, 40),
            };
            let bucket = if extra_len > 1 {
                let span = hi.saturating_sub(lo);
                let scaled = (idx.saturating_mul(span)) / (extra_len - 1);
                u8::try_from(lo + scaled).unwrap_or(40)
            } else {
                u8::try_from(lo).unwrap_or(1)
            };
            ScoredChapterCandidate {
                chapter,
                bucket: bucket.clamp(1, 40),
                stray_score: 0,
                order_idx: baseline.len() + idx,
            }
        })
        .collect();

    ChapterLevelPool {
        baseline,
        expansions,
    }
}

fn detect_baseline_order_direction(baseline: &[ScoredChapterCandidate]) -> Option<bool> {
    let nums: Vec<f64> = baseline
        .iter()
        .filter_map(|c| c.chapter.chapter_num)
        .collect();
    if nums.len() < 2 {
        return None;
    }
    let first = *nums.first()?;
    let last = *nums.last()?;
    if (last - first).abs() < f64::EPSILON {
        return None;
    }
    Some(last > first)
}

#[must_use]
pub fn apply_chapter_level(pool: &ChapterLevelPool, level: i8) -> Vec<FoundChapter> {
    let lvl = clamp_engine_level(level);
    if lvl == 0 {
        return pool.baseline.iter().map(|c| c.chapter.clone()).collect();
    }
    if lvl > 0 {
        let threshold = u8::try_from(lvl).unwrap_or(40);
        let mut out: Vec<FoundChapter> = pool.baseline.iter().map(|c| c.chapter.clone()).collect();
        let mut seen: HashSet<String> = out.iter().map(|c| normalize_compare_key(&c.url)).collect();
        let mut added: Vec<FoundChapter> = Vec::new();
        for item in &pool.expansions {
            if item.bucket <= threshold && seen.insert(normalize_compare_key(&item.chapter.url)) {
                added.push(item.chapter.clone());
            }
        }
        if let Some(ascending) = detect_baseline_order_direction(&pool.baseline) {
            for ch in added {
                if let Some(num) = ch.chapter_num {
                    let pos = out
                        .iter()
                        .position(|existing| {
                            existing
                                .chapter_num
                                .is_some_and(|en| if ascending { en > num } else { en < num })
                        })
                        .unwrap_or(out.len());
                    out.insert(pos, ch);
                } else {
                    out.push(ch);
                }
            }
        } else {
            out.extend(added);
        }
        return out;
    }

    let total = pool.baseline.len();
    if total == 0 {
        return Vec::new();
    }
    let abs_lvl = usize::from(lvl.unsigned_abs());
    let drop_count = (total.saturating_mul(abs_lvl)).div_ceil(40);
    let keep_count = total.saturating_sub(drop_count).max(1);
    let mut ranked: Vec<&ScoredChapterCandidate> = pool.baseline.iter().collect();
    ranked.sort_by_key(|c| {
        (
            std::cmp::Reverse(c.stray_score),
            std::cmp::Reverse(c.order_idx),
        )
    });
    let dropped: HashSet<usize> = ranked
        .into_iter()
        .take(total.saturating_sub(keep_count))
        .map(|c| c.order_idx)
        .collect();
    pool.baseline
        .iter()
        .filter(|c| !dropped.contains(&c.order_idx))
        .map(|c| c.chapter.clone())
        .collect()
}

fn format_chapter_num_compact(n: f64) -> String {
    if (n.fract()).abs() < 1e-6 {
        format!("{n:.0}")
    } else {
        let s = format!("{n:.2}");
        s.trim_end_matches('0').trim_end_matches('.').to_owned()
    }
}

fn summarize_chapter_changes(chapters: &[&FoundChapter], sign: char) -> String {
    if chapters.is_empty() {
        return String::new();
    }
    let mut parts: Vec<String> = Vec::new();
    let mut idx = 0usize;
    while idx < chapters.len() && parts.len() < 4 {
        let ch = chapters[idx];
        if let Some(n0) = ch.chapter_num
            && (n0.fract()).abs() < 1e-6
        {
            let mut end_idx = idx;
            let mut prev_n = n0;
            while end_idx + 1 < chapters.len() {
                if let Some(next_n) = chapters[end_idx + 1].chapter_num
                    && (next_n.fract()).abs() < 1e-6
                    && ((next_n - prev_n - 1.0).abs() < 1e-6
                        || (prev_n - next_n - 1.0).abs() < 1e-6)
                {
                    prev_n = next_n;
                    end_idx += 1;
                } else {
                    break;
                }
            }
            if end_idx >= idx + 2 {
                let lo = n0.min(prev_n);
                let hi = n0.max(prev_n);
                parts.push(format!(
                    "Chap {}–{}",
                    format_chapter_num_compact(lo),
                    format_chapter_num_compact(hi)
                ));
                idx = end_idx + 1;
                continue;
            }
            parts.push(format!("Chap {}", format_chapter_num_compact(n0)));
            idx += 1;
            continue;
        }
        if let Some(n0) = ch.chapter_num {
            parts.push(format!("Chap {}", format_chapter_num_compact(n0)));
        } else {
            let trimmed = ch.display_name.trim();
            if !trimmed.is_empty() {
                parts.push(trimmed.chars().take(28).collect());
            }
        }
        idx += 1;
    }
    if idx < chapters.len() {
        parts.push("…".to_owned());
    }
    format!("{sign}{}: {}", chapters.len(), parts.join(", "))
}

#[must_use]
pub fn compute_chapter_list_preview_diff(
    before: &[FoundChapter],
    after: &[FoundChapter],
) -> EnginePreviewDiff {
    let before_keys: HashSet<String> = before
        .iter()
        .map(|c| normalize_compare_key(&c.url))
        .collect();
    let after_keys: HashSet<String> = after
        .iter()
        .map(|c| normalize_compare_key(&c.url))
        .collect();
    let added: Vec<&FoundChapter> = after
        .iter()
        .filter(|c| !before_keys.contains(&normalize_compare_key(&c.url)))
        .collect();
    let removed: Vec<&FoundChapter> = before
        .iter()
        .filter(|c| !after_keys.contains(&normalize_compare_key(&c.url)))
        .collect();
    let mut text_changes = Vec::new();
    if !added.is_empty() {
        text_changes.push(PreviewTextItem {
            field_key: "added".to_owned(),
            before: String::new(),
            after: summarize_chapter_changes(&added, '+'),
        });
    }
    if !removed.is_empty() {
        text_changes.push(PreviewTextItem {
            field_key: "removed".to_owned(),
            before: summarize_chapter_changes(&removed, '-'),
            after: String::new(),
        });
    }
    EnginePreviewDiff {
        image_changes: Vec::new(),
        visible_images: Vec::new(),
        overflow_count: 0,
        added_count: added.len(),
        removed_count: removed.len(),
        has_changes: !added.is_empty() || !removed.is_empty(),
        text_changes,
    }
}

#[must_use]
pub fn catalog_page_from_snapshot(
    html: &str,
    page_url: &Url,
    snap: &SourceExtractionSnapshot,
    fallback: &CatalogPage,
) -> CatalogPage {
    let doc = Html::parse_document(html);
    let host = normalize_rule_domain(page_url.as_str());
    let entries: Vec<CatalogEntry> = snap
        .cards
        .iter()
        .filter_map(|c| {
            let u = Url::parse(&c.url).ok()?;
            let cover = c.cover.as_deref().and_then(|cv| Url::parse(cv).ok());
            Some(CatalogEntry {
                url: u,
                title: if c.title.is_empty() {
                    fallback.title.clone()
                } else {
                    c.title.clone()
                },
                alt_titles: Vec::new(),
                cover,
                latest_chapter: None,
                status: None,
                genres: Vec::new(),
                source_id: None,
                chapter_count: None,
                updated_at: None,
            })
        })
        .collect();
    let mut pagination = fallback.pagination.clone();
    if let Some(next_raw) = snap.next_page.as_deref()
        && let Ok(next_u) = Url::parse(next_raw)
    {
        pagination.next_url = Some(next_u);
    }
    let categories = if snap.tag_filters.is_empty() {
        fallback.categories.clone()
    } else {
        snap.tag_filters
            .iter()
            .enumerate()
            .map(|(i, label)| NavLink {
                label: label.clone(),
                url: fallback
                    .categories
                    .get(i)
                    .map_or_else(|| page_url.clone(), |c| c.url.clone()),
                kind: fallback
                    .categories
                    .get(i)
                    .map_or(fallback.url_kind, |c| c.kind),
            })
            .collect()
    };
    CatalogPage {
        url: page_url.clone(),
        site: SiteId::generic(host),
        site_name: fallback.site_name.clone(),
        title: if snap.title.is_empty() {
            extract_title(&doc).unwrap_or_else(|| fallback.title.clone())
        } else {
            snap.title.clone()
        },
        url_kind: fallback.url_kind,
        query: fallback.query.clone(),
        entries,
        categories,
        pagination,
        search_url_template: snap
            .search_template
            .clone()
            .or_else(|| fallback.search_url_template.clone()),
        filter_schema: fallback.filter_schema.clone(),
    }
}
