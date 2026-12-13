//! Universal comic-source identification, access-gate detection, JS-shell detection, and
//! page-type confidence scoring.

use std::sync::LazyLock;

use regex::Regex;
use scraper::{ElementRef, Html, Selector};
use serde::{Deserialize, Serialize};
use url::Url;

use crate::parse::chapters::{extract_chapter_number, extract_chapters};
use crate::parse::dom::{abs_url, clean_text, effective_base_url, is_inside_chrome};
use crate::parse::images::extract_chapter_images;
use crate::parse::meta::extract_title;
use crate::parse::nav::extract_prev_next;
use crate::recognize::{UrlKind, classify_normalized_url};

static SCRIPT_SEL: LazyLock<Selector> =
    LazyLock::new(|| Selector::parse("script").expect("valid script selector"));
static PASSWORD_INPUT_SEL: LazyLock<Selector> =
    LazyLock::new(|| Selector::parse("input[type='password']").expect("valid password selector"));
static READER_CONTAINER_SEL: LazyLock<Selector> = LazyLock::new(|| {
    Selector::parse(
        ".reading-content, #readerarea, .chapter_content, .chapter-content, #viewer, .comic-viewer, #chapter-reader, [data-reader], .page-break",
    )
    .expect("valid reader container selector")
});
static IMG_SEL: LazyLock<Selector> =
    LazyLock::new(|| Selector::parse("img, picture source").expect("valid img selector"));
static CARD_LINK_SEL: LazyLock<Selector> =
    LazyLock::new(|| Selector::parse("a[href] img").expect("valid card link img selector"));
static META_TYPE_SEL: LazyLock<Selector> = LazyLock::new(|| {
    Selector::parse("meta[property='og:type'], link[rel='canonical']").expect("valid meta selector")
});
static TEXT_COUNT_SEL: LazyLock<Selector> =
    LazyLock::new(|| Selector::parse("article, p, main").expect("valid prose selector"));
static BODY_SEL: LazyLock<Selector> =
    LazyLock::new(|| Selector::parse("body").expect("valid body selector"));
static ROOT_SHELL_SEL: LazyLock<Selector> =
    LazyLock::new(|| Selector::parse("#__next, #__nuxt, #app, #root").expect("valid shell sel"));
static CANVAS_SEL: LazyLock<Selector> =
    LazyLock::new(|| Selector::parse("canvas").expect("valid canvas selector"));

static IMG_ATTR_HINTS_RE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?i)(?:chapterImages|pageList|chapter_preloaded_images|ts_reader\.run|__NEXT_DATA__|__NUXT__)")
        .expect("valid state regex")
});

/// Specific authentication, anti-bot, payment, geo-block, or DRM gate detected on a fetched page.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
#[non_exhaustive]
pub enum AccessGateKind {
    /// Interactive Cloudflare, Turnstile, DDoS-Guard, or CAPTCHA challenge.
    Verification,
    /// Login form or authentication wall with no active session cookies.
    LoginRequired,
    /// Login redirect or auth rejection when session cookies were already present.
    SessionExpired,
    /// Coin/VIP/subscription paywall blocking access to this chapter or series.
    Paywall,
    /// Region or legal availability restriction (HTTP 451 / geo notice).
    GeoRestriction,
    /// Browser-only display protection / DRM (e.g. IMGX canvas taint, encrypted tiles).
    DrmProtected,
    /// Upstream policy/markup indicates automated extraction is disallowed.
    ExtractionNotPermitted,
}

/// Hint for default reader orientation/direction inferred from page metadata or markup.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
#[non_exhaustive]
pub enum ReadingDirectionHint {
    /// Right-to-left traditional manga pagination.
    Rtl,
    /// Left-to-right comic pagination.
    Ltr,
    /// Continuous vertical webtoon / long-strip scroll.
    Webtoon,
}

/// Explicitly indicates whether session cookies are currently recorded for the target domain.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub enum SessionPresence {
    /// One or more session cookies were previously synced/stored for this domain.
    WithCookies,
    /// No session cookies exist for this domain.
    NoCookies,
}

/// Document-level comic metadata hints extracted during detection.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct PageMetadataHints {
    /// Series title candidate extracted from headings or structured metadata.
    pub series_title: Option<String>,
    /// Chapter label/title candidate when on a chapter page.
    pub chapter_title: Option<String>,
    /// Expected number of pages reported by embedded metadata/indicators, if available.
    pub expected_page_count: Option<usize>,
    /// Inferred reading direction hint.
    pub reading_direction: Option<ReadingDirectionHint>,
    /// Canonical URL declared via `<link rel="canonical">` if valid.
    pub canonical_url: Option<Url>,
}

/// Inputs passed into universal document analysis.
#[derive(Debug, Clone, Copy)]
pub struct PageInspectInput<'a> {
    /// Originally requested normalized URL.
    pub submitted_url: &'a Url,
    /// Final URL observed after HTTP redirects.
    pub final_url: &'a Url,
    /// Upstream HTTP status code.
    pub status: u16,
    /// Optional HTTP `Content-Type` media type.
    pub content_type: Option<&'a str>,
    /// Raw HTML or API body string.
    pub html: &'a str,
    /// Parsed HTML document tree.
    pub doc: &'a Html,
    /// Whether session cookies were present for `final_url`.
    pub session: SessionPresence,
}

/// Result of inspecting a fetched page to determine page kind, confidence, JS dependency, and gates.
#[derive(Debug, Clone)]
pub struct PageAnalysis {
    /// Best classified semantic page type.
    pub page_kind: UrlKind,
    /// Detection confidence score (`0.0..=1.0`).
    pub confidence: f32,
    /// Human-readable evidence strings listing inspected signals.
    pub signals: Vec<String>,
    /// `true` when page requires JS execution/hydration to render comic content.
    pub js_shell_detected: bool,
    /// `true` when page renders pages onto `<canvas>`, `blob:` URIs, or tile-scrambled viewers.
    pub canvas_or_scramble_detected: bool,
    /// Detected authentication, verification, paywall, geo, or DRM gate, if any.
    pub access_gate: Option<AccessGateKind>,
    /// `true` when the payload appears to be binary/protobuf or non-JSON API data.
    pub non_json_api_payload: bool,
    /// Extracted comic metadata hints.
    pub metadata: PageMetadataHints,
}

/// Analyzes URL patterns, redirects, metadata, DOM structure, scripts, and access gates to
/// classify any fetched page and attach confidence + diagnostic signals.
#[must_use]
#[expect(
    clippy::too_many_lines,
    reason = "combines access-gate, canvas/scramble, JS-shell, and comic-structure classifiers"
)]
pub fn analyze_html_page(ctx: PageInspectInput<'_>) -> PageAnalysis {
    let mut signals = Vec::new();
    let lower_html = ctx.html.to_ascii_lowercase();
    let base = effective_base_url(ctx.doc, ctx.final_url);

    let host = ctx
        .final_url
        .host_str()
        .unwrap_or("unknown")
        .to_ascii_lowercase();
    let (_, _, url_kind) = classify_normalized_url(ctx.final_url, &host);

    let redirected = ctx.submitted_url.path() != ctx.final_url.path()
        || ctx.submitted_url.host_str() != ctx.final_url.host_str();
    if redirected {
        signals.push(format!("redirected_to={}", ctx.final_url.path()));
    }

    if is_binary_or_non_json_content_type(ctx.content_type, ctx.html) {
        signals.push(format!(
            "unsupported_content_type={}",
            ctx.content_type.unwrap_or("unknown")
        ));
        return PageAnalysis {
            page_kind: UrlKind::ApiEndpoint,
            confidence: 0.75,
            signals,
            js_shell_detected: false,
            canvas_or_scramble_detected: false,
            access_gate: None,
            non_json_api_payload: true,
            metadata: PageMetadataHints::default(),
        };
    }

    let imgs = extract_chapter_images(ctx.doc, ctx.final_url, &base);
    // Keep script-embedded URLs useful for chapter classification, but do not let them hide
    // a login/paywall page: only real visible DOM images count as proof of readable access.
    let visible_dom_img_count = ctx
        .doc
        .select(&IMG_SEL)
        .filter(|el| !is_hidden_or_chrome_subtree(*el))
        .count();
    let chapters = extract_chapters(ctx.doc, &base);
    let nav = extract_prev_next(ctx.doc, ctx.final_url, &base);
    let reader_box = if ctx.doc.select(&READER_CONTAINER_SEL).next().is_some() {
        ReaderBoxPresence::Present
    } else {
        ReaderBoxPresence::Absent
    };
    let state_script = if has_embedded_reader_state(ctx.doc, &lower_html) {
        EmbeddedStatePresence::Present
    } else {
        EmbeddedStatePresence::Absent
    };
    let js_shell = detect_js_shell(ctx.doc, &lower_html, imgs.len(), chapters.len());
    let canvas_or_scramble = detect_canvas_or_scramble(ctx.doc, &lower_html, imgs.len());
    let catalog_cards = ctx.doc.select(&CARD_LINK_SEL).count();

    let access_gate = detect_access_gate(
        ctx,
        &lower_html,
        visible_dom_img_count,
        chapters.len(),
        state_script,
        &mut signals,
    );

    if let Some(gate) = access_gate {
        let gate_kind = match gate {
            AccessGateKind::LoginRequired | AccessGateKind::SessionExpired => UrlKind::LoginPage,
            AccessGateKind::Verification => UrlKind::VerificationPage,
            AccessGateKind::Paywall => UrlKind::PaywallPage,
            _ => UrlKind::BlockedOrRestricted,
        };
        return PageAnalysis {
            page_kind: gate_kind,
            confidence: 0.9,
            signals,
            js_shell_detected: js_shell,
            canvas_or_scramble_detected: canvas_or_scramble,
            access_gate: Some(gate),
            non_json_api_payload: false,
            metadata: extract_metadata_hints(ctx.doc, &base, &lower_html, 0),
        };
    }

    let sigs = ComicSignalsInput {
        final_url: ctx.final_url,
        url_kind,
        img_count: imgs.len(),
        chapter_count: chapters.len(),
        has_chapter_nav: nav.prev.is_some() || nav.next.is_some(),
        has_reader_box: reader_box == ReaderBoxPresence::Present,
        has_state_script: state_script == EmbeddedStatePresence::Present,
        js_shell,
        catalog_cards,
        doc: ctx.doc,
        lower_html: &lower_html,
    };
    let (page_kind, confidence) = classify_comic_page_kind(&sigs, &mut signals);

    if js_shell {
        signals.push("js_spa_shell_detected".to_owned());
    }
    if canvas_or_scramble {
        signals.push("canvas_or_scramble_viewer_detected".to_owned());
    }

    let chapter_img_count = if page_kind == UrlKind::ChapterPage {
        imgs.len()
    } else {
        0
    };

    PageAnalysis {
        page_kind,
        confidence,
        signals,
        js_shell_detected: js_shell,
        canvas_or_scramble_detected: canvas_or_scramble,
        access_gate: None,
        non_json_api_payload: false,
        metadata: extract_metadata_hints(ctx.doc, &base, &lower_html, chapter_img_count),
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ReaderBoxPresence {
    Present,
    Absent,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum EmbeddedStatePresence {
    Present,
    Absent,
}

#[expect(
    clippy::struct_excessive_bools,
    reason = "internal helper bundles precomputed page classification flags"
)]
struct ComicSignalsInput<'a> {
    final_url: &'a Url,
    url_kind: UrlKind,
    img_count: usize,
    chapter_count: usize,
    has_chapter_nav: bool,
    has_reader_box: bool,
    has_state_script: bool,
    js_shell: bool,
    catalog_cards: usize,
    doc: &'a Html,
    lower_html: &'a str,
}

fn is_binary_or_non_json_content_type(content_type: Option<&str>, body: &str) -> bool {
    if let Some(ct) = content_type {
        let lower = ct.to_ascii_lowercase();
        if lower.contains("protobuf")
            || lower.contains("grpc")
            || lower.contains("msgpack")
            || lower == "application/octet-stream"
        {
            return true;
        }
        if lower.contains("json") && !body.trim_start().starts_with(['{', '[']) {
            return true;
        }
    }
    false
}

fn has_embedded_reader_state(doc: &Html, lower_html: &str) -> bool {
    if IMG_ATTR_HINTS_RE.is_match(lower_html) {
        return true;
    }
    doc.select(&SCRIPT_SEL).any(|s| {
        s.value()
            .attr("id")
            .is_some_and(|id| id == "__NEXT_DATA__" || id == "__NUXT_DATA__")
            || s.value()
                .attr("type")
                .is_some_and(|t| t == "application/ld+json")
    })
}

fn is_hidden_or_modal_element(el: ElementRef<'_>) -> bool {
    let val = el.value();
    if matches!(
        val.name(),
        "script" | "style" | "noscript" | "template" | "svg" | "head"
    ) {
        return true;
    }
    if val.attr("hidden").is_some()
        || val
            .attr("aria-hidden")
            .is_some_and(|v| v.eq_ignore_ascii_case("true"))
    {
        return true;
    }
    if let Some(style) = val.attr("style") {
        let compact: String = style
            .chars()
            .filter(|c| !c.is_ascii_whitespace())
            .flat_map(char::to_lowercase)
            .collect();
        if compact.contains("display:none") || compact.contains("visibility:hidden") {
            return true;
        }
    }
    let mut ident = String::new();
    if let Some(id) = val.attr("id") {
        ident.push_str(id);
        ident.push(' ');
    }
    if let Some(cls) = val.attr("class") {
        ident.push_str(cls);
    }
    if !ident.is_empty() {
        let low = ident.to_ascii_lowercase();
        let modal_or_hidden_tokens = [
            "modal",
            "popup",
            "popover",
            "tooltip",
            "dropdown",
            "drawer",
            "offcanvas",
            "dialog",
            "d-none",
            "hidden",
            "sr-only",
        ];
        if modal_or_hidden_tokens.iter().any(|tok| {
            low.split(|c: char| !c.is_ascii_alphanumeric() && c != '-' && c != '_')
                .any(|part| {
                    part == *tok
                        || part.contains("modal")
                        || part.contains("popup")
                        || part.contains("tooltip")
                })
        }) {
            return true;
        }
    }
    false
}

fn is_hidden_or_chrome_subtree(el: ElementRef<'_>) -> bool {
    if is_inside_chrome(el) || is_hidden_or_modal_element(el) {
        return true;
    }
    el.ancestors()
        .filter_map(ElementRef::wrap)
        .any(is_hidden_or_modal_element)
}

fn collect_visible_main_text_rec(el: ElementRef<'_>, out: &mut String) {
    if is_inside_chrome(el) || is_hidden_or_modal_element(el) {
        return;
    }
    for child in el.children() {
        match child.value() {
            scraper::node::Node::Text(t) => {
                let s = t.text.trim();
                if !s.is_empty() {
                    if !out.is_empty() {
                        out.push(' ');
                    }
                    out.push_str(s);
                }
            }
            scraper::node::Node::Element(_) => {
                if let Some(child_el) = ElementRef::wrap(child) {
                    collect_visible_main_text_rec(child_el, out);
                }
            }
            _ => {}
        }
    }
}

fn extract_visible_main_text_lower(doc: &Html) -> String {
    let mut buf = String::new();
    if let Some(body) = doc.select(&BODY_SEL).next() {
        collect_visible_main_text_rec(body, &mut buf);
    } else {
        for child in doc.root_element().children() {
            if let Some(child_el) = ElementRef::wrap(child) {
                collect_visible_main_text_rec(child_el, &mut buf);
            }
        }
    }
    clean_text(&buf).to_lowercase()
}

fn detect_js_shell(doc: &Html, lower_html: &str, img_count: usize, chapter_count: usize) -> bool {
    if img_count >= 1 || chapter_count >= 2 {
        return false;
    }
    let has_root = doc.select(&ROOT_SHELL_SEL).next().is_some();
    let has_reader_box = doc.select(&READER_CONTAINER_SEL).next().is_some();
    let visible_img_tags = doc.select(&IMG_SEL).count();
    let script_count = doc.select(&SCRIPT_SEL).count();
    let body_text_len: usize = doc
        .select(&TEXT_COUNT_SEL)
        .filter(|el| !is_hidden_or_chrome_subtree(*el))
        .map(|el| clean_text(&el.text().collect::<String>()).chars().count())
        .sum();

    if has_reader_box && img_count == 0 && script_count >= 1 {
        return true;
    }
    if (has_root
        || lower_html.contains("__next_data__")
        || lower_html.contains("__nuxt_data__")
        || lower_html.contains("data-reactroot")
        || lower_html.contains("episode-json"))
        && visible_img_tags < 3
        && body_text_len < 600
        && script_count >= 1
    {
        return true;
    }
    body_text_len < 160 && script_count >= 2 && visible_img_tags == 0
}

fn detect_access_gate(
    ctx: PageInspectInput<'_>,
    lower_html: &str,
    img_count: usize,
    chapter_count: usize,
    state_script: EmbeddedStatePresence,
    signals: &mut Vec<String>,
) -> Option<AccessGateKind> {
    if looks_like_verification_gate(lower_html, img_count, chapter_count) {
        signals.push("verification_challenge_markers".to_owned());
        return Some(AccessGateKind::Verification);
    }
    if looks_like_drm(lower_html) && img_count == 0 {
        signals.push("eme_widevine_drm_markers".to_owned());
        return Some(AccessGateKind::DrmProtected);
    }
    let visible_main_lower = extract_visible_main_text_lower(ctx.doc);
    if looks_like_paywall(&visible_main_lower, img_count, chapter_count, state_script) {
        signals.push("paywall_or_vip_markers".to_owned());
        return Some(AccessGateKind::Paywall);
    }
    if looks_like_geo_block(&visible_main_lower, img_count, chapter_count) {
        signals.push("geo_restriction_markers".to_owned());
        return Some(AccessGateKind::GeoRestriction);
    }
    if looks_like_login_gate(
        ctx,
        &visible_main_lower,
        img_count,
        chapter_count,
        state_script,
    ) {
        signals.push("login_redirect_or_password_form".to_owned());
        return Some(if ctx.session == SessionPresence::WithCookies {
            AccessGateKind::SessionExpired
        } else {
            AccessGateKind::LoginRequired
        });
    }
    None
}

fn looks_like_verification_gate(lower_html: &str, img_count: usize, chapter_count: usize) -> bool {
    if img_count >= 2 || chapter_count >= 2 {
        return false;
    }
    lower_html.contains("cf-browser-verification")
        || lower_html.contains("cf_chl_opt")
        || lower_html.contains("just a moment...")
        || lower_html.contains("verify you are human")
        || lower_html.contains("ddos-guard")
        || lower_html.contains("cf-turnstile")
        || (lower_html.contains("g-recaptcha") && lower_html.contains("challenge"))
}

/// Classification of how a chapter reader renders its pages (Part 7A.1).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
#[non_exhaustive]
pub enum RenderKind {
    /// Standard `<img>` reader (`>= 80%` image area share; canvas hook stays OFF).
    Img,
    /// `<canvas>` / `OffscreenCanvas` / `WebGL` reader (`>= 80%` canvas area share).
    Canvas,
    /// Both `<img>` and `<canvas>` contribute `>= 20%` of visible page area.
    Mixed,
    /// Rendering mechanism could not be determined statically (triggers 3-round alternation).
    #[default]
    Unknown,
}

impl RenderKind {
    /// Stable lowercase identifier for backend recipes and failure reports.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Img => "img",
            Self::Canvas => "canvas",
            Self::Mixed => "mixed",
            Self::Unknown => "unknown",
        }
    }

    /// Returns `true` when document-start canvas hooks should be injected (`false` for pure `Img`).
    #[must_use]
    pub const fn should_enable_canvas_hook(self) -> bool {
        !matches!(self, Self::Img)
    }
}

/// Classifies [`RenderKind`] from visible main-column pixel areas using the 80% / 20% thresholds
/// specified in workflow Part 7A.1.
#[must_use]
pub fn classify_render_kind_from_areas(img_area_px: u64, canvas_area_px: u64) -> RenderKind {
    let total = img_area_px.saturating_add(canvas_area_px);
    if total == 0 {
        return RenderKind::Unknown;
    }
    if img_area_px.saturating_mul(100) >= total.saturating_mul(80) {
        RenderKind::Img
    } else if canvas_area_px.saturating_mul(100) >= total.saturating_mul(80) {
        RenderKind::Canvas
    } else if img_area_px.saturating_mul(100) >= total.saturating_mul(20)
        && canvas_area_px.saturating_mul(100) >= total.saturating_mul(20)
    {
        RenderKind::Mixed
    } else {
        RenderKind::Unknown
    }
}

/// Statically estimates [`RenderKind`] from raw HTML markup and script signals before running
/// `WebView`, determining whether document-start canvas hooks need to be enabled (7A.1, 7A.4).
#[must_use]
pub fn detect_render_kind_static(doc: &Html, html: &str) -> RenderKind {
    let lower = html.to_ascii_lowercase();
    let img_count = doc
        .select(&IMG_SEL)
        .filter(|el| !is_hidden_or_chrome_subtree(*el))
        .count();
    let canvas_count = doc
        .select(&CANVAS_SEL)
        .filter(|el| !is_hidden_or_chrome_subtree(*el))
        .count();
    let has_canvas_js = lower.contains("offscreencanvas")
        || lower.contains("createimagebitmap")
        || lower.contains("src=\"blob:")
        || lower.contains("src='blob:")
        || ((lower.contains("getcontext('2d')")
            || lower.contains("getcontext(\"2d\")")
            || lower.contains("getcontext('webgl")
            || lower.contains("getcontext(\"webgl"))
            && (lower.contains("drawimage") || lower.contains("teximage2d")));

    if canvas_count >= 1 && img_count >= 2 {
        RenderKind::Mixed
    } else if canvas_count >= 1 || (has_canvas_js && img_count < 3) {
        RenderKind::Canvas
    } else if img_count >= 3 && !has_canvas_js {
        RenderKind::Img
    } else {
        RenderKind::Unknown
    }
}

fn detect_canvas_or_scramble(doc: &Html, lower_html: &str, img_count: usize) -> bool {
    if img_count >= 3 {
        return false;
    }
    let has_reader_canvas = doc.select(&CANVAS_SEL).any(|el| {
        if is_hidden_or_chrome_subtree(el) {
            return false;
        }
        let declared_w = el.value().attr("width").and_then(|v| v.parse::<u32>().ok());
        let declared_h = el
            .value()
            .attr("height")
            .and_then(|v| v.parse::<u32>().ok());
        if declared_w.is_some_and(|w| w < 200) || declared_h.is_some_and(|h| h < 200) {
            return false;
        }
        true
    });
    if has_reader_canvas {
        return true;
    }
    let has_blob_img = lower_html.contains("src=\"blob:") || lower_html.contains("src='blob:");
    let has_canvas_draw_script = (lower_html.contains("getcontext('2d')")
        || lower_html.contains("getcontext(\"2d\")")
        || lower_html.contains("createimagebitmap"))
        && lower_html.contains("drawimage");
    has_blob_img || has_canvas_draw_script
}

fn looks_like_drm(lower_html: &str) -> bool {
    lower_html.contains("widevine")
        || lower_html.contains("encrypted media extensions")
        || lower_html.contains("requestmediakeysystemaccess")
        || lower_html.contains("drm protected")
}

fn looks_like_paywall(
    visible_main_lower: &str,
    img_count: usize,
    chapter_count: usize,
    state_script: EmbeddedStatePresence,
) -> bool {
    let explicit_chapter_gate_markers = [
        "chapter is locked",
        "this chapter requires a subscription",
        "unlock this chapter",
        "purchase this chapter",
        "mở khóa chương",
        "mua chương",
        "nạp xu để đọc",
        "dành riêng cho thành viên vip",
        "vip only chapter",
        "subscribe to read",
        "购买章节",
        "購買章節",
        "付费章节",
        "付費章節",
        "开通vip",
        "開通vip",
        "充值阅读",
        "유료 회차",
        "결제 후 이용",
        "코인으로 구매",
        "소장권",
        "대여권",
        "ポイントで購入",
        "コインで購入",
        "有料エピソード",
        "チケットで読む",
        "購入して読む",
    ];
    if explicit_chapter_gate_markers
        .iter()
        .any(|marker| visible_main_lower.contains(marker))
    {
        return true;
    }

    if img_count > 0 || chapter_count >= 2 || state_script == EmbeddedStatePresence::Present {
        return false;
    }
    let weaker_markers = ["定期購読", "待てば無料"];
    weaker_markers
        .iter()
        .any(|marker| visible_main_lower.contains(marker))
}

fn looks_like_geo_block(visible_main_lower: &str, img_count: usize, chapter_count: usize) -> bool {
    if img_count > 0 || chapter_count > 0 {
        return false;
    }
    [
        "not available in your country",
        "not available in your region",
        "unavailable in your location",
        "content is geo-blocked",
        "giới hạn tại quốc gia của bạn",
        "không khả dụng tại khu vực",
        "当前地区暂不支持",
        "您所在的地区无法访问",
        "地區限制",
        "해당 지역에서는 이용할 수 없",
        "해외에서는 이용",
        "お住まいの地域では",
        "この地域では視聴できません",
        "日本国内からのみ",
    ]
    .iter()
    .any(|m| visible_main_lower.contains(m))
}

fn looks_like_login_gate(
    ctx: PageInspectInput<'_>,
    visible_main_lower: &str,
    img_count: usize,
    chapter_count: usize,
    state_script: EmbeddedStatePresence,
) -> bool {
    if img_count > 0 || chapter_count >= 2 || state_script == EmbeddedStatePresence::Present {
        return false;
    }
    let submitted_lower = ctx.submitted_url.path().to_ascii_lowercase();
    let final_lower = ctx.final_url.path().to_ascii_lowercase();
    if !is_login_path(&submitted_lower) && is_login_path(&final_lower) {
        return true;
    }
    let has_visible_pw_input = ctx
        .doc
        .select(&PASSWORD_INPUT_SEL)
        .any(|el| !is_hidden_or_chrome_subtree(el));
    let mentions_login_gate = visible_main_lower.contains("please log in")
        || visible_main_lower.contains("sign in to continue")
        || visible_main_lower.contains("login to read")
        || visible_main_lower.contains("đăng nhập để đọc")
        || visible_main_lower.contains("vui lòng đăng nhập")
        || visible_main_lower.contains("请先登录")
        || visible_main_lower.contains("请登录")
        || visible_main_lower.contains("請先登入")
        || visible_main_lower.contains("請登入")
        || visible_main_lower.contains("登录后阅读")
        || visible_main_lower.contains("登入後閱讀")
        || visible_main_lower.contains("로그인 후 이용")
        || visible_main_lower.contains("로그인이 필요")
        || visible_main_lower.contains("로그인해 주세요")
        || visible_main_lower.contains("ログインしてください")
        || visible_main_lower.contains("ログインして読む")
        || visible_main_lower.contains("会員登録が必要");
    (mentions_login_gate || is_login_path(&final_lower)) && has_visible_pw_input
        || (mentions_login_gate && visible_main_lower.chars().count() < 4_000)
}

fn is_login_path(path_lower: &str) -> bool {
    path_lower.contains("/login")
        || path_lower.contains("/signin")
        || path_lower.contains("/sign-in")
        || path_lower.contains("/dang-nhap")
        || path_lower.contains("/account/login")
        || path_lower.contains("/auth/login")
}

fn classify_non_reader_card_grid(
    s: &ComicSignalsInput<'_>,
    signals: &mut Vec<String>,
) -> Option<(UrlKind, f32)> {
    if s.has_reader_box || s.has_chapter_nav {
        return None;
    }
    if matches!(
        s.url_kind,
        UrlKind::WebsiteHome | UrlKind::CatalogPage | UrlKind::SearchPage
    ) && s.catalog_cards >= 2
    {
        signals.push(format!("catalog_cards={}", s.catalog_cards));
        return Some((s.url_kind, 0.85));
    }
    if s.url_kind != UrlKind::ChapterPage && s.chapter_count >= 2 && s.catalog_cards >= s.img_count
    {
        signals.push(format!("chapter_links={}", s.chapter_count));
        let conf = if s.chapter_count >= 3 { 0.92 } else { 0.78 };
        return Some((UrlKind::MangaDetail, conf));
    }
    if s.url_kind != UrlKind::ChapterPage
        && s.chapter_count == 0
        && s.catalog_cards >= 4
        && s.catalog_cards >= s.img_count
    {
        signals.push(format!("catalog_cards={}", s.catalog_cards));
        let kind = if s.final_url.path() == "/" {
            UrlKind::WebsiteHome
        } else {
            UrlKind::CatalogPage
        };
        return Some((kind, 0.84));
    }
    None
}

#[expect(
    clippy::too_many_lines,
    reason = "classifies comic page kind across multilingual DOM/URL signals"
)]
fn classify_comic_page_kind(
    s: &ComicSignalsInput<'_>,
    signals: &mut Vec<String>,
) -> (UrlKind, f32) {
    if let Some(hit) = classify_non_reader_card_grid(s, signals) {
        return hit;
    }

    if s.img_count >= 3 {
        signals.push(format!("dom_or_script_images={}", s.img_count));
        let conf = if s.has_chapter_nav || s.has_reader_box || s.url_kind == UrlKind::ChapterPage {
            0.95
        } else {
            0.84
        };
        return (UrlKind::ChapterPage, conf);
    }

    if s.img_count >= 1
        && (s.url_kind == UrlKind::ChapterPage || s.has_reader_box || s.has_chapter_nav)
        && s.chapter_count == 0
    {
        signals.push(format!("chapter_context_images={}", s.img_count));
        return (UrlKind::ChapterPage, 0.78);
    }

    if s.chapter_count > 0 {
        signals.push(format!("chapter_links={}", s.chapter_count));
        let conf = if s.chapter_count >= 3 { 0.92 } else { 0.75 };
        return (UrlKind::MangaDetail, conf);
    }

    if s.url_kind == UrlKind::ChapterPage && (s.has_reader_box || s.has_state_script || s.js_shell)
    {
        signals.push("chapter_url_with_dynamic_or_empty_reader".to_owned());
        return (UrlKind::ChapterPage, 0.72);
    }

    if s.catalog_cards >= 4
        || (matches!(
            s.url_kind,
            UrlKind::WebsiteHome | UrlKind::CatalogPage | UrlKind::SearchPage
        ) && s.catalog_cards >= 2)
    {
        signals.push(format!("catalog_cards={}", s.catalog_cards));
        return (s.url_kind, 0.85);
    }

    let has_comic_terms = s.lower_html.contains("manga")
        || s.lower_html.contains("manhwa")
        || s.lower_html.contains("manhua")
        || s.lower_html.contains("webtoon")
        || s.lower_html.contains("comic")
        || s.lower_html.contains("comics")
        || s.lower_html.contains("graphic novel")
        || s.lower_html.contains("episode")
        || s.lower_html.contains("truyện")
        || s.lower_html.contains("truyện tranh")
        || s.lower_html.contains("chương")
        || s.lower_html.contains("chap ")
        || s.lower_html.contains("漫画")
        || s.lower_html.contains("漫畫")
        || s.lower_html.contains("国漫")
        || s.lower_html.contains("國漫")
        || s.lower_html.contains("韩漫")
        || s.lower_html.contains("韓漫")
        || s.lower_html.contains("日漫")
        || s.lower_html.contains("条漫")
        || s.lower_html.contains("條漫")
        || s.lower_html.contains("连载")
        || s.lower_html.contains("マンガ")
        || s.lower_html.contains("コミック")
        || s.lower_html.contains("連載")
        || s.lower_html.contains("単行本")
        || s.lower_html.contains("만화")
        || s.lower_html.contains("웹툰")
        || s.lower_html.contains("코믹")
        || s.lower_html.contains("연재")
        || s.lower_html.contains("무료만화");

    let has_spa_markers = s.js_shell
        || s.lower_html.contains("__next_data__")
        || s.lower_html.contains("__nuxt_data__")
        || s.lower_html.contains("episode-json")
        || s.doc.select(&ROOT_SHELL_SEL).next().is_some();

    let prose_len: usize = s
        .doc
        .select(&TEXT_COUNT_SEL)
        .filter(|el| !is_inside_chrome(*el))
        .map(|el| clean_text(&el.text().collect::<String>()).chars().count())
        .sum();
    let path_lower = s.final_url.path().to_ascii_lowercase();
    let non_comic_path = [
        "/blog/",
        "/news/",
        "/article/",
        "/product/",
        "/shop/",
        "/privacy",
        "/terms",
    ]
    .iter()
    .any(|p| path_lower.contains(p));

    if !has_comic_terms
        && !s.has_state_script
        && !s.has_reader_box
        && !has_spa_markers
        && (non_comic_path || prose_len >= 120)
    {
        signals.push(format!("unrelated_prose_len={prose_len}"));
        return (UrlKind::NotAComicPage, 0.86);
    }

    if s.js_shell {
        return (s.url_kind, 0.45);
    }

    signals.push("insufficient_comic_structure".to_owned());
    (UrlKind::UnsupportedUrl, 0.2)
}

fn extract_metadata_hints(
    doc: &Html,
    base: &Url,
    lower_html: &str,
    img_count: usize,
) -> PageMetadataHints {
    let title = extract_title(doc);
    let canonical_url = doc.select(&META_TYPE_SEL).find_map(|el| {
        if el.value().name() == "link" {
            el.value().attr("href").and_then(|h| abs_url(base, h))
        } else {
            None
        }
    });

    let reading_direction = if lower_html.contains("webtoon")
        || lower_html.contains("long-strip")
        || lower_html.contains("manhwa")
    {
        Some(ReadingDirectionHint::Webtoon)
    } else if lower_html.contains("dir=\"rtl\"") || lower_html.contains("manga") {
        Some(ReadingDirectionHint::Rtl)
    } else {
        Some(ReadingDirectionHint::Ltr)
    };

    let chapter_title = title
        .as_ref()
        .filter(|t| extract_chapter_number(t).is_some())
        .cloned();
    let series_title = if chapter_title.is_some() { None } else { title };

    PageMetadataHints {
        series_title,
        chapter_title,
        expected_page_count: (img_count > 0).then_some(img_count),
        reading_direction,
        canonical_url,
    }
}

/// Checks if a DOM element belongs to a high-signal comic reader container.
#[must_use]
pub fn is_inside_reader_container(el: ElementRef<'_>) -> bool {
    for anc in el.ancestors().filter_map(ElementRef::wrap) {
        let mut buf = String::new();
        if let Some(id) = anc.value().attr("id") {
            buf.push_str(id);
            buf.push(' ');
        }
        if let Some(cls) = anc.value().attr("class") {
            buf.push_str(cls);
        }
        let lower = buf.to_ascii_lowercase();
        if lower.contains("reading-content")
            || lower.contains("readerarea")
            || lower.contains("chapter_content")
            || lower.contains("chapter-content")
            || lower.contains("page-break")
            || lower.contains("comic-viewer")
        {
            return true;
        }
    }
    false
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn paywall_ignores_header_footer_scripts_and_hidden_modals() {
        let html = r#"
            <html><body>
              <header><nav><a href="/vip">Dành riêng cho thành viên VIP - Subscribe to read</a></nav></header>
              <div class="vip-modal" style="display: none">Unlock this chapter</div>
              <script>const msg = "vip only chapter";</script>
              <main><div class="reading-content"></div></main>
            </body></html>
        "#;
        let doc = Html::parse_document(html);
        let url = Url::parse("https://example.com/manga/demo/chapter-1").unwrap();
        let analysis = analyze_html_page(PageInspectInput {
            submitted_url: &url,
            final_url: &url,
            status: 200,
            content_type: Some("text/html"),
            html,
            doc: &doc,
            session: SessionPresence::NoCookies,
        });
        assert_ne!(
            analysis.access_gate,
            Some(AccessGateKind::Paywall),
            "chrome/script/modal VIP text must not trigger paywall"
        );
    }

    #[test]
    fn script_embedded_pages_and_preview_images_do_not_mask_explicit_paywall() {
        let html = r#"
            <html><body>
              <main>
                <p>This chapter requires a subscription to read.</p>
                <img src="https://cdn.example.com/preview/001.jpg" />
              </main>
              <script>
                window.pagePayload = [
                  "https://cdn.example.com/chapter/001.jpg",
                  "https://cdn.example.com/chapter/002.jpg",
                  "https://cdn.example.com/chapter/003.jpg"
                ];
              </script>
            </body></html>
        "#;
        let doc = Html::parse_document(html);
        let url = Url::parse("https://example.com/manga/demo/chapter-1").unwrap();
        let analysis = analyze_html_page(PageInspectInput {
            submitted_url: &url,
            final_url: &url,
            status: 200,
            content_type: Some("text/html"),
            html,
            doc: &doc,
            session: SessionPresence::NoCookies,
        });
        assert_eq!(analysis.access_gate, Some(AccessGateKind::Paywall));
    }

    #[test]
    fn login_gate_ignores_hidden_modal_password_input() {
        let html = r#"
            <html><body>
              <header>
                <div class="login-modal" hidden>
                  <p>Please log in</p>
                  <input type="password" name="pw" />
                </div>
              </header>
              <main><div id="app"></div><script src="/app.js"></script></main>
            </body></html>
        "#;
        let doc = Html::parse_document(html);
        let url = Url::parse("https://example.com/manga/demo/chapter-1").unwrap();
        let analysis = analyze_html_page(PageInspectInput {
            submitted_url: &url,
            final_url: &url,
            status: 200,
            content_type: Some("text/html"),
            html,
            doc: &doc,
            session: SessionPresence::NoCookies,
        });
        assert_ne!(
            analysis.access_gate,
            Some(AccessGateKind::LoginRequired),
            "hidden modal password input must not trigger login gate"
        );
    }

    #[test]
    fn js_shell_does_not_flag_oneshot_with_static_images_or_ssr_prose() {
        let oneshot_html = r#"
            <html><body>
              <div id="app">
                <div class="reading-content">
                  <img src="https://cdn.example.com/p1.jpg" />
                </div>
              </div>
              <script src="/app.js"></script>
            </body></html>
        "#;
        let oneshot_doc = Html::parse_document(oneshot_html);
        assert!(
            !detect_js_shell(&oneshot_doc, &oneshot_html.to_lowercase(), 1, 0),
            "oneshot chapter with statically extracted image must not trigger headless fallback"
        );

        let prose = "a".repeat(700);
        let ssr_html = format!(
            r#"<html><body><div id="__next"><main><p>{prose}</p></main></div><script id="__NEXT_DATA__">{{}}</script></body></html>"#
        );
        let ssr_doc = Html::parse_document(&ssr_html);
        assert!(
            !detect_js_shell(&ssr_doc, &ssr_html.to_lowercase(), 0, 0),
            "SSR page with substantial visible prose must not be treated as empty JS shell"
        );
    }

    #[test]
    fn canvas_detector_ignores_tiny_or_chrome_canvases_while_catching_reader_canvas() {
        let chrome_html = r#"<html><body><header><canvas width="800" height="400"></canvas></header><main><canvas width="48" height="48"></canvas></main></body></html>"#;
        let chrome_doc = Html::parse_document(chrome_html);
        assert!(
            !detect_canvas_or_scramble(&chrome_doc, &chrome_html.to_lowercase(), 0),
            "header/chrome or tiny icon canvases must not misroute page into CanvasStream"
        );

        let reader_html = r#"<html><body><main><canvas class="page" width="800" height="1200"></canvas></main></body></html>"#;
        let reader_doc = Html::parse_document(reader_html);
        assert!(
            detect_canvas_or_scramble(&reader_doc, &reader_html.to_lowercase(), 0),
            "large visible reader canvas must trigger canvas_or_scramble_detected"
        );
    }
}
