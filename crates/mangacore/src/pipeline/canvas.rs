use std::collections::{BTreeMap, HashMap, HashSet};
use std::path::PathBuf;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use async_trait::async_trait;
use serde::{Deserialize, Serialize};
use url::Url;

use crate::diagnostics::redact_url_for_diagnostics;
use crate::http::CancellationToken;
use crate::pipeline::constants::{
    BACKGROUND_PAUSE_MAX_MIN, BLANK_RETRY, HOOK_RELOAD_MAX, MAX_CAPTURE_SECONDS,
    MAX_PAGES_PER_CHAPTER, MAX_SLICE_HEIGHT_PX, PNG_TO_WEBP_THRESHOLD_BYTES, SCROLL_OVERLAP_RATIO,
    SETTLE_INTERVAL_MS, SETTLE_MAX_WAIT_MS, STORY_CANVAS_MIN_HEIGHT_PX,
    STORY_CANVAS_MIN_WIDTH_RATIO, WEBP_QUALITY,
};
use crate::pipeline::extractor::ExtractionLayer;
use crate::pipeline::image_filter::{ContainerScope, VisualImageCandidate};
use crate::pipeline::rule_cache::{
    CanvasMethodHint, StructuralRuleEntry, StructuralRuleKey, StructuralRuleStore,
};

pub const C1B_MINIMAL_HOOKS_JS: &str = r"(function(){
  if (window.__rtmagaC1bHooksInstalled) return;
  window.__rtmagaC1bHooksInstalled = true;
  try {
    const imgProto = typeof HTMLImageElement !== 'undefined' && HTMLImageElement.prototype;
    if (imgProto) {
      const srcDesc = Object.getOwnPropertyDescriptor(imgProto, 'src');
      if (srcDesc && typeof srcDesc.set === 'function') {
        Object.defineProperty(imgProto, 'src', {
          configurable: true,
          enumerable: srcDesc.enumerable,
          get: srcDesc.get,
          set: function(val) {
            try {
              if (!this.crossOrigin && !this.hasAttribute('crossorigin')) {
                this.crossOrigin = 'anonymous';
              }
            } catch (_) {}
            return srcDesc.set.call(this, val);
          }
        });
      }
      const origSetAttr = imgProto.setAttribute;
      if (typeof origSetAttr === 'function') {
        imgProto.setAttribute = function(name, value) {
          try {
            if (typeof name === 'string' && name.toLowerCase() === 'src' && !this.crossOrigin && !this.hasAttribute('crossorigin')) {
              this.crossOrigin = 'anonymous';
            }
          } catch (_) {}
          return origSetAttr.apply(this, arguments);
        };
      }
    }
    const OrigImage = window.Image;
    if (typeof OrigImage === 'function') {
      const WrappedImage = function(w, h) {
        const inst = arguments.length === 0 ? new OrigImage() : (arguments.length === 1 ? new OrigImage(w) : new OrigImage(w, h));
        try {
          if (!inst.crossOrigin && !inst.hasAttribute('crossorigin')) {
            inst.crossOrigin = 'anonymous';
          }
        } catch (_) {}
        return inst;
      };
      WrappedImage.prototype = OrigImage.prototype;
      try { Object.setPrototypeOf(WrappedImage, OrigImage); } catch (_) {}
      window.Image = WrappedImage;
    }
    const origCreateEl = Document.prototype.createElement;
    if (typeof origCreateEl === 'function') {
      Document.prototype.createElement = function(tagName) {
        const el = origCreateEl.apply(this, arguments);
        try {
          if (typeof tagName === 'string' && tagName.toLowerCase() === 'img' && el && !el.crossOrigin && !el.hasAttribute('crossorigin')) {
            el.crossOrigin = 'anonymous';
          }
        } catch (_) {}
        return el;
      };
    }
  } catch (_) {}
  try {
    const canvasProto = typeof HTMLCanvasElement !== 'undefined' && HTMLCanvasElement.prototype;
    if (canvasProto && typeof canvasProto.getContext === 'function') {
      const origGetContext = canvasProto.getContext;
      canvasProto.getContext = function(contextType, contextAttributes) {
        try {
          const kind = typeof contextType === 'string' ? contextType.toLowerCase() : '';
          if (kind === 'webgl' || kind === 'webgl2' || kind === 'experimental-webgl') {
            const merged = Object.assign({}, contextAttributes || {}, { preserveDrawingBuffer: true });
            return origGetContext.call(this, contextType, merged);
          }
        } catch (_) {}
        return origGetContext.apply(this, arguments);
      };
    }
  } catch (_) {}
})();";

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
#[non_exhaustive]
pub enum CanvasFailureReason {
    Tainted,
    Blank,
    Other,
}

impl CanvasFailureReason {
    #[must_use]
    pub const fn eligible_for_c1b(self) -> bool {
        matches!(self, Self::Tainted | Self::Blank)
    }

    #[must_use]
    pub const fn as_code(self) -> &'static str {
        match self {
            Self::Tainted => "tainted",
            Self::Blank => "blank",
            Self::Other => "other",
        }
    }

    #[must_use]
    pub fn from_code(raw: &str) -> Self {
        match raw.trim().to_ascii_lowercase().as_str() {
            "tainted" | "security_error" => Self::Tainted,
            "blank" | "empty" => Self::Blank,
            _ => Self::Other,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
#[non_exhaustive]
pub enum CanvasCaptureMethod {
    C1,
    C1b,
    C2,
}

impl CanvasCaptureMethod {
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::C1 => "C1",
            Self::C1b => "C1b",
            Self::C2 => "C2",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub enum CanvasPassMode {
    C1Normal,
    C1bMinimalHookReload,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub enum CanvasEncodingChoice {
    Png,
    Webp { quality_percent: u8 },
}

#[must_use]
pub fn choose_canvas_encoding(png_byte_len: usize) -> CanvasEncodingChoice {
    if png_byte_len > PNG_TO_WEBP_THRESHOLD_BYTES {
        let q = (WEBP_QUALITY * 100.0).round();
        let quality_percent = if q >= 95.0 { 95 } else { 90 };
        CanvasEncodingChoice::Webp { quality_percent }
    } else {
        CanvasEncodingChoice::Png
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CanvasSliceRect {
    pub slice_index: usize,
    pub y_offset: u32,
    pub width: u32,
    pub height: u32,
}

#[must_use]
pub fn compute_vertical_slices(width: u32, height: u32) -> Vec<CanvasSliceRect> {
    if width == 0 || height == 0 {
        return Vec::new();
    }
    if height <= MAX_SLICE_HEIGHT_PX {
        return vec![CanvasSliceRect {
            slice_index: 0,
            y_offset: 0,
            width,
            height,
        }];
    }
    let mut slices = Vec::new();
    let mut y = 0u32;
    let mut idx = 0usize;
    while y < height {
        let remaining = height.saturating_sub(y);
        let h = remaining.min(MAX_SLICE_HEIGHT_PX);
        slices.push(CanvasSliceRect {
            slice_index: idx,
            y_offset: y,
            width,
            height: h,
        });
        y = y.saturating_add(h);
        idx += 1;
    }
    slices
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub enum CanvasPositionKind {
    NormalFlow,
    Fixed,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub enum CanvasFrameOrigin {
    TopDocument,
    SameOriginIframe,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub enum IframeBoundaryStatus {
    SameOriginOnly,
    HasCrossOrigin,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub enum DocumentStartSupport {
    Supported,
    Unsupported,
}

#[derive(Debug, Clone, PartialEq)]
pub struct CanvasElementProbe {
    pub canvas_index: usize,
    pub element_key: String,
    pub width: u32,
    pub height: u32,
    pub top: f64,
    pub left: f64,
    pub visible: bool,
    pub position: CanvasPositionKind,
    pub container_scope: ContainerScope,
    pub in_current_chapter: bool,
    pub frame_origin: CanvasFrameOrigin,
}

impl CanvasElementProbe {
    #[must_use]
    pub fn is_story_canvas(&self, viewport_width: u32) -> bool {
        if !self.visible
            || self.container_scope == ContainerScope::OutsideMain
            || !self.in_current_chapter
        {
            return false;
        }
        let min_width = f64::from(viewport_width.max(1)) * STORY_CANVAS_MIN_WIDTH_RATIO;
        let width_ok = f64::from(self.width) >= min_width;
        let height_ok = self.height >= STORY_CANVAS_MIN_HEIGHT_PX;
        if self.position == CanvasPositionKind::Fixed
            && (!width_ok
                || !height_ok
                || f64::from(self.width) < f64::from(viewport_width.max(1)) * 0.45
                || self.height < STORY_CANVAS_MIN_HEIGHT_PX.saturating_mul(2))
        {
            return false;
        }
        width_ok && height_ok
    }
}

#[derive(Debug, Clone, PartialEq)]
#[non_exhaustive]
pub enum MixedPageItem {
    StaticImage(VisualImageCandidate),
    StoryCanvas(CanvasElementProbe),
}

impl MixedPageItem {
    #[must_use]
    pub fn visual_top(&self) -> f64 {
        match self {
            Self::StaticImage(img) => img.top.unwrap_or(f64::MAX),
            Self::StoryCanvas(c) => c.top,
        }
    }

    #[must_use]
    pub fn visual_left(&self) -> f64 {
        match self {
            Self::StaticImage(img) => img.left.unwrap_or(f64::MAX),
            Self::StoryCanvas(c) => c.left,
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct CanvasDetectionResult {
    pub story_canvases: Vec<CanvasElementProbe>,
    pub story_images: Vec<VisualImageCandidate>,
    pub mixed_order: Vec<MixedPageItem>,
    pub is_canvas_mode: bool,
    pub cross_origin_iframe: bool,
}

#[must_use]
pub fn classify_canvas_page(
    canvases: Vec<CanvasElementProbe>,
    images: Vec<VisualImageCandidate>,
    viewport_width: u32,
    iframe_boundary: IframeBoundaryStatus,
) -> CanvasDetectionResult {
    let cross_origin_iframe = iframe_boundary == IframeBoundaryStatus::HasCrossOrigin;
    let mut story_canvases: Vec<CanvasElementProbe> = canvases
        .into_iter()
        .filter(|c| c.is_story_canvas(viewport_width))
        .collect();
    story_canvases.sort_by(|a, b| {
        a.top
            .total_cmp(&b.top)
            .then_with(|| a.left.total_cmp(&b.left))
            .then_with(|| a.canvas_index.cmp(&b.canvas_index))
    });

    let story_images: Vec<VisualImageCandidate> = images
        .into_iter()
        .filter(|img| {
            img.scope != ContainerScope::OutsideMain
                && img.width.unwrap_or(0) >= STORY_CANVAS_MIN_HEIGHT_PX
                && img.height.unwrap_or(0) >= STORY_CANVAS_MIN_HEIGHT_PX
        })
        .collect();

    let is_canvas_mode = !story_canvases.is_empty() && story_images.len() < story_canvases.len();

    let mut mixed_order = Vec::with_capacity(story_canvases.len() + story_images.len());
    for img in &story_images {
        mixed_order.push(MixedPageItem::StaticImage(img.clone()));
    }
    for c in &story_canvases {
        mixed_order.push(MixedPageItem::StoryCanvas(c.clone()));
    }
    mixed_order.sort_by(|a, b| {
        a.visual_top()
            .total_cmp(&b.visual_top())
            .then_with(|| a.visual_left().total_cmp(&b.visual_left()))
    });

    CanvasDetectionResult {
        story_canvases,
        story_images,
        mixed_order,
        is_canvas_mode,
        cross_origin_iframe,
    }
}

#[derive(Debug, Default)]
pub struct ReusedCanvasDeduplicator {
    last_hash_by_element: HashMap<String, String>,
}

impl ReusedCanvasDeduplicator {
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    pub fn should_accept_frame(&mut self, element_key: &str, frame_hash: &str) -> bool {
        if frame_hash.is_empty() {
            return false;
        }
        if let Some(prev) = self.last_hash_by_element.get(element_key)
            && prev == frame_hash
        {
            return false;
        }
        self.last_hash_by_element
            .insert(element_key.to_owned(), frame_hash.to_owned());
        true
    }
}

#[derive(Debug, Clone)]
pub struct ActiveCaptureClock {
    active_elapsed: Duration,
    running_since: Option<Instant>,
    max_duration: Duration,
}

impl ActiveCaptureClock {
    #[must_use]
    pub fn start() -> Self {
        Self::with_limit(Duration::from_secs(MAX_CAPTURE_SECONDS))
    }

    #[must_use]
    pub fn with_limit(max_duration: Duration) -> Self {
        Self {
            active_elapsed: Duration::ZERO,
            running_since: Some(Instant::now()),
            max_duration,
        }
    }

    pub fn pause(&mut self) {
        if let Some(started) = self.running_since.take() {
            self.active_elapsed = self.active_elapsed.saturating_add(started.elapsed());
        }
    }

    pub fn resume(&mut self) {
        if self.running_since.is_none() {
            self.running_since = Some(Instant::now());
        }
    }

    pub fn add_active_duration_for_test(&mut self, delta: Duration) {
        self.active_elapsed = self.active_elapsed.saturating_add(delta);
    }

    #[must_use]
    pub fn active_elapsed(&self) -> Duration {
        match self.running_since {
            Some(started) => self.active_elapsed.saturating_add(started.elapsed()),
            None => self.active_elapsed,
        }
    }

    #[must_use]
    pub fn is_exceeded(&self) -> bool {
        self.active_elapsed() >= self.max_duration
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct CapturedCanvasSlice {
    pub canvas_index: usize,
    pub slice_index: usize,
    pub absolute_top: f64,
    pub file_path: PathBuf,
    pub width: u32,
    pub height: u32,
    pub byte_len: usize,
    pub method: CanvasCaptureMethod,
    pub content_hash: String,
    pub element_key: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FailedCanvasItem {
    pub canvas_index: usize,
    pub reason: CanvasFailureReason,
    pub detail: String,
}

#[derive(Debug, Clone)]
pub struct CanvasPassRequest {
    pub chapter_url: Url,
    pub user_agent: String,
    pub mode: CanvasPassMode,
    pub target_indices: Option<Vec<usize>>,
    pub staging_dir: PathBuf,
    pub settle_interval_ms: u64,
    pub settle_max_wait_ms: u64,
    pub blank_retry: usize,
    pub max_pages: usize,
    pub max_capture_secs: u64,
}

impl CanvasPassRequest {
    #[must_use]
    pub fn new(
        chapter_url: Url,
        user_agent: String,
        mode: CanvasPassMode,
        target_indices: Option<Vec<usize>>,
        staging_dir: PathBuf,
    ) -> Self {
        Self {
            chapter_url,
            user_agent,
            mode,
            target_indices,
            staging_dir,
            settle_interval_ms: SETTLE_INTERVAL_MS,
            settle_max_wait_ms: SETTLE_MAX_WAIT_MS,
            blank_retry: BLANK_RETRY,
            max_pages: MAX_PAGES_PER_CHAPTER,
            max_capture_secs: MAX_CAPTURE_SECONDS,
        }
    }
}

#[derive(Debug, Clone, Default)]
pub struct CanvasPassResult {
    pub pages: Vec<CapturedCanvasSlice>,
    pub failures: Vec<FailedCanvasItem>,
    pub cross_origin_iframe: bool,
    pub cap_exceeded: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub enum C1bEligibilityDecision {
    RunReloadForIndices(Vec<usize>),
    SkipToC2 { reason: &'static str },
}

#[must_use]
pub fn decide_c1b_eligibility(
    chapter_url: &Url,
    failures: &[FailedCanvasItem],
    reloads_used: usize,
    document_start_support: DocumentStartSupport,
) -> C1bEligibilityDecision {
    if reloads_used >= HOOK_RELOAD_MAX {
        return C1bEligibilityDecision::SkipToC2 {
            reason: "hook_reload_limit_reached",
        };
    }
    let is_debug_loopback = cfg!(all(debug_assertions, target_os = "android"))
        && chapter_url.scheme().eq_ignore_ascii_case("http")
        && matches!(chapter_url.host_str(), Some("127.0.0.1" | "localhost"));
    if !chapter_url.scheme().eq_ignore_ascii_case("https") && !is_debug_loopback {
        return C1bEligibilityDecision::SkipToC2 {
            reason: "non_https_origin",
        };
    }
    if document_start_support != DocumentStartSupport::Supported {
        return C1bEligibilityDecision::SkipToC2 {
            reason: "document_start_script_unsupported",
        };
    }
    let mut eligible: Vec<usize> = failures
        .iter()
        .filter(|f| f.reason.eligible_for_c1b())
        .map(|f| f.canvas_index)
        .collect();
    eligible.sort_unstable();
    eligible.dedup();
    if eligible.is_empty() {
        return C1bEligibilityDecision::SkipToC2 {
            reason: "no_tainted_or_blank_failures",
        };
    }
    C1bEligibilityDecision::RunReloadForIndices(eligible)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct C2StitchBand {
    pub band_index: usize,
    pub scroll_offset_y: u32,
    pub src_crop_y: u32,
    pub dest_y: u32,
    pub copy_height: u32,
}

#[must_use]
pub fn compute_c2_stitch_bands(canvas_height: u32, viewport_height: u32) -> Vec<C2StitchBand> {
    if canvas_height == 0 || viewport_height == 0 {
        return Vec::new();
    }
    if canvas_height <= viewport_height {
        return vec![C2StitchBand {
            band_index: 0,
            scroll_offset_y: 0,
            src_crop_y: 0,
            dest_y: 0,
            copy_height: canvas_height,
        }];
    }
    let overlap = if SCROLL_OVERLAP_RATIO <= 0.0 {
        0
    } else {
        (viewport_height / 10).max(1).min(viewport_height / 2)
    };
    let step = viewport_height.saturating_sub(overlap).max(1);
    let max_bands = usize::try_from(canvas_height / step)
        .unwrap_or(usize::MAX)
        .saturating_add(8);
    let mut bands = Vec::new();
    let mut covered_y = 0u32;
    let mut band_index = 0usize;

    while covered_y < canvas_height {
        let scroll_y = if covered_y == 0 {
            0
        } else {
            let ideal = covered_y.saturating_sub(overlap);
            ideal.min(canvas_height.saturating_sub(viewport_height))
        };
        let band_end = scroll_y.saturating_add(viewport_height).min(canvas_height);
        let src_crop_y = covered_y.saturating_sub(scroll_y);
        let copy_height = band_end.saturating_sub(covered_y);
        if copy_height == 0 {
            break;
        }
        bands.push(C2StitchBand {
            band_index,
            scroll_offset_y: scroll_y,
            src_crop_y,
            dest_y: covered_y,
            copy_height,
        });
        covered_y = band_end;
        band_index += 1;
        if covered_y >= canvas_height || band_index > max_bands {
            break;
        }
    }
    bands
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ViewportCropRect {
    pub x: u32,
    pub y: u32,
    pub width: u32,
    pub height: u32,
}

#[must_use]
pub fn compute_viewport_intersection(
    canvas_left: i32,
    canvas_top: i32,
    canvas_width: u32,
    canvas_height: u32,
    viewport_width: u32,
    viewport_height: u32,
) -> Option<ViewportCropRect> {
    if canvas_width == 0 || canvas_height == 0 || viewport_width == 0 || viewport_height == 0 {
        return None;
    }
    let x0 = i64::from(canvas_left).max(0);
    let y0 = i64::from(canvas_top).max(0);
    let x1 = (i64::from(canvas_left) + i64::from(canvas_width)).min(i64::from(viewport_width));
    let y1 = (i64::from(canvas_top) + i64::from(canvas_height)).min(i64::from(viewport_height));
    if x1 <= x0 || y1 <= y0 {
        return None;
    }
    Some(ViewportCropRect {
        x: u32::try_from(x0).ok()?,
        y: u32::try_from(y0).ok()?,
        width: u32::try_from(x1 - x0).ok()?,
        height: u32::try_from(y1 - y0).ok()?,
    })
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub enum C2BackgroundStatus {
    Active,
    WaitingForApp,
    InterruptedTimeout,
}

#[derive(Debug, Clone)]
pub struct C2PassRequest {
    pub chapter_url: Url,
    pub user_agent: String,
    pub target_indices: Option<Vec<usize>>,
    pub staging_dir: PathBuf,
    pub settle_interval_ms: u64,
    pub settle_max_wait_ms: u64,
    pub blank_retry: usize,
    pub overlap_ratio: f64,
    pub max_slice_height_px: u32,
    pub max_pages: usize,
    pub max_capture_secs: u64,
    pub background_pause_max_min: u64,
}

impl C2PassRequest {
    #[must_use]
    pub fn new(
        chapter_url: Url,
        user_agent: String,
        target_indices: Option<Vec<usize>>,
        staging_dir: PathBuf,
    ) -> Self {
        Self {
            chapter_url,
            user_agent,
            target_indices,
            staging_dir,
            settle_interval_ms: SETTLE_INTERVAL_MS,
            settle_max_wait_ms: SETTLE_MAX_WAIT_MS,
            blank_retry: BLANK_RETRY,
            overlap_ratio: SCROLL_OVERLAP_RATIO,
            max_slice_height_px: MAX_SLICE_HEIGHT_PX,
            max_pages: MAX_PAGES_PER_CHAPTER,
            max_capture_secs: MAX_CAPTURE_SECONDS,
            background_pause_max_min: BACKGROUND_PAUSE_MAX_MIN,
        }
    }
}

#[derive(Debug, Clone, Default)]
pub struct C2PassResult {
    pub pages: Vec<CapturedCanvasSlice>,
    pub failed_indices: Vec<usize>,
    pub cross_origin_iframe: bool,
    pub cap_exceeded: bool,
    pub background_status: Option<C2BackgroundStatus>,
}

#[async_trait]
pub trait CanvasExtractionBackend: Send + Sync + std::fmt::Debug {
    fn supports_document_start_script(&self) -> bool;

    fn is_app_in_foreground(&self) -> bool {
        true
    }

    async fn execute_c1_pass(
        &self,
        req: &CanvasPassRequest,
        cancel: &CancellationToken,
    ) -> Result<CanvasPassResult, String>;

    async fn execute_c2_pass(
        &self,
        _req: &C2PassRequest,
        _cancel: &CancellationToken,
    ) -> Result<C2PassResult, String> {
        Err("c2_capture_unavailable".to_owned())
    }
}

#[derive(Debug, Clone, PartialEq)]
#[non_exhaustive]
pub enum CanvasChapterOutcome {
    Captured {
        pages: Vec<CapturedCanvasSlice>,
        winning_hint: CanvasMethodHint,
    },
    InterruptedBackgroundTimeout {
        saved_pages: usize,
    },
    FallbackToC3 {
        reason: String,
    },
}

fn determine_winning_canvas_hint(pages: &[CapturedCanvasSlice]) -> CanvasMethodHint {
    if pages.iter().any(|p| p.method == CanvasCaptureMethod::C2) {
        CanvasMethodHint::C2
    } else if pages.iter().any(|p| p.method == CanvasCaptureMethod::C1b) {
        CanvasMethodHint::C1b
    } else {
        CanvasMethodHint::C1
    }
}

fn log_captured_canvas_pages(chapter_url: &Url, pages: &[CapturedCanvasSlice]) {
    for (idx, p) in pages.iter().enumerate() {
        tracing::info!(
            target_url = %redact_url_for_diagnostics(chapter_url.as_str()),
            page_seq = idx + 1,
            width = p.width,
            height = p.height,
            method = p.method.label(),
            bytes = p.byte_len,
            "captured canvas page"
        );
    }
}

async fn persist_canvas_hint(
    rule_store: Option<&dyn StructuralRuleStore>,
    structural_key: Option<&StructuralRuleKey>,
    winning_hint: CanvasMethodHint,
) {
    if let (Some(store), Some(key)) = (rule_store, structural_key) {
        let now = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_or(0, |d| i64::try_from(d.as_secs()).unwrap_or(0));
        store
            .upsert(StructuralRuleEntry {
                structural_key: key.as_str().to_owned(),
                winning_layer: ExtractionLayer::OffscreenWebView.number(),
                canvas_method_hint: Some(winning_hint),
                hit_count: 1,
                updated_at: now,
            })
            .await;
    }
}

#[expect(
    clippy::too_many_arguments,
    clippy::too_many_lines,
    reason = "coordinates cached canvas hint lookup, invalidation fallback, C1/C1b/C2 per-canvas mixing, and C3 chapter policy"
)]
pub async fn run_canvas_chapter_policy<F>(
    backend: &dyn CanvasExtractionBackend,
    rule_store: Option<&dyn StructuralRuleStore>,
    structural_key: Option<&StructuralRuleKey>,
    chapter_url: &Url,
    user_agent: &str,
    staging_dir: &std::path::Path,
    cancel: &CancellationToken,
    mut on_progress: F,
) -> Result<CanvasChapterOutcome, String>
where
    F: FnMut(usize, Option<usize>, Option<&str>),
{
    if cancel.is_cancelled() {
        return Err("cancelled".to_owned());
    }

    let cached_hint = match (rule_store, structural_key) {
        (Some(store), Some(key)) => store.get(key).await.and_then(|e| e.canvas_method_hint),
        _ => None,
    };

    if let Some(hint @ (CanvasMethodHint::C1b | CanvasMethodHint::C2)) = cached_hint {
        let hinted_outcome = try_hinted_canvas_method(
            backend,
            hint,
            chapter_url,
            user_agent,
            staging_dir,
            cancel,
            &mut on_progress,
        )
        .await?;
        match hinted_outcome {
            Some(CanvasChapterOutcome::Captured {
                pages,
                winning_hint,
            }) => {
                log_captured_canvas_pages(chapter_url, &pages);
                persist_canvas_hint(rule_store, structural_key, winning_hint).await;
                return Ok(CanvasChapterOutcome::Captured {
                    pages,
                    winning_hint,
                });
            }
            Some(CanvasChapterOutcome::InterruptedBackgroundTimeout { saved_pages }) => {
                return Ok(CanvasChapterOutcome::InterruptedBackgroundTimeout { saved_pages });
            }
            Some(CanvasChapterOutcome::FallbackToC3 { .. }) | None => {
                if let (Some(store), Some(key)) = (rule_store, structural_key) {
                    tracing::info!(
                        target_url = %redact_url_for_diagnostics(chapter_url.as_str()),
                        hint = hint.as_storage_str(),
                        "cached canvas method hint failed, invalidating rule and restarting from C1"
                    );
                    store.invalidate(key).await;
                }
            }
        }
    }

    let c1_outcome = run_c1_and_c1b_stages(
        backend,
        chapter_url,
        user_agent,
        staging_dir,
        cancel,
        |saved, total| on_progress(saved, total, None),
    )
    .await?;

    match c1_outcome {
        C1PipelineOutcome::DirectWebViewFallback { reason } => {
            Ok(CanvasChapterOutcome::FallbackToC3 { reason })
        }
        C1PipelineOutcome::Complete { pages, .. } => {
            if pages.is_empty() {
                return Ok(CanvasChapterOutcome::FallbackToC3 {
                    reason: "no_canvas_pages_captured".to_owned(),
                });
            }
            let winning_hint = determine_winning_canvas_hint(&pages);
            log_captured_canvas_pages(chapter_url, &pages);
            persist_canvas_hint(rule_store, structural_key, winning_hint).await;
            Ok(CanvasChapterOutcome::Captured {
                pages,
                winning_hint,
            })
        }
        C1PipelineOutcome::NeedsC2 {
            saved_pages,
            remaining_failures,
            cap_exceeded,
            ..
        } => {
            if cap_exceeded {
                return Ok(CanvasChapterOutcome::FallbackToC3 {
                    reason: "capture_cap_exceeded".to_owned(),
                });
            }
            if !backend.is_app_in_foreground() {
                on_progress(saved_pages.len(), None, Some("waiting for app"));
            }
            let target_indices: Vec<usize> =
                remaining_failures.iter().map(|f| f.canvas_index).collect();
            let c2_request = C2PassRequest::new(
                chapter_url.clone(),
                user_agent.to_owned(),
                Some(target_indices.clone()),
                staging_dir.to_path_buf(),
            );
            let c2_output = match backend.execute_c2_pass(&c2_request, cancel).await {
                Ok(out) => out,
                Err(err) => {
                    return Ok(CanvasChapterOutcome::FallbackToC3 {
                        reason: format!("c2_failed:{err}"),
                    });
                }
            };
            if c2_output.background_status == Some(C2BackgroundStatus::InterruptedTimeout) {
                return Ok(CanvasChapterOutcome::InterruptedBackgroundTimeout {
                    saved_pages: saved_pages.len(),
                });
            }
            if c2_output.cross_origin_iframe || c2_output.cap_exceeded {
                return Ok(CanvasChapterOutcome::FallbackToC3 {
                    reason: if c2_output.cross_origin_iframe {
                        "cross_origin_canvas_iframe".to_owned()
                    } else {
                        "capture_cap_exceeded".to_owned()
                    },
                });
            }

            let mut merged: BTreeMap<(usize, usize), CapturedCanvasSlice> = saved_pages
                .into_iter()
                .map(|p| ((p.canvas_index, p.slice_index), p))
                .collect();
            let mut captured_by_c2: HashSet<usize> = HashSet::new();
            for mut p in c2_output.pages {
                if merged.len() >= MAX_PAGES_PER_CHAPTER {
                    break;
                }
                p.method = CanvasCaptureMethod::C2;
                captured_by_c2.insert(p.canvas_index);
                merged.insert((p.canvas_index, p.slice_index), p);
                on_progress(merged.len(), None, None);
            }

            let missing_any = !c2_output.failed_indices.is_empty()
                || target_indices
                    .iter()
                    .any(|idx| !captured_by_c2.contains(idx));
            if missing_any || merged.is_empty() {
                tracing::warn!(
                    target_url = %redact_url_for_diagnostics(chapter_url.as_str()),
                    failed_c2 = c2_output.failed_indices.len(),
                    "one or more canvases failed C1, C1b, and C2; falling back entire chapter to C3"
                );
                return Ok(CanvasChapterOutcome::FallbackToC3 {
                    reason: "canvas_failed_all_methods".to_owned(),
                });
            }

            let final_pages = sort_slices_visually(merged.into_values().collect());
            let winning_hint = determine_winning_canvas_hint(&final_pages);
            log_captured_canvas_pages(chapter_url, &final_pages);
            persist_canvas_hint(rule_store, structural_key, winning_hint).await;
            Ok(CanvasChapterOutcome::Captured {
                pages: final_pages,
                winning_hint,
            })
        }
    }
}

async fn try_hinted_canvas_method<F>(
    backend: &dyn CanvasExtractionBackend,
    hint: CanvasMethodHint,
    chapter_url: &Url,
    user_agent: &str,
    staging_dir: &std::path::Path,
    cancel: &CancellationToken,
    on_progress: &mut F,
) -> Result<Option<CanvasChapterOutcome>, String>
where
    F: FnMut(usize, Option<usize>, Option<&str>),
{
    match hint {
        CanvasMethodHint::C1b => {
            let is_debug_loopback = cfg!(all(debug_assertions, target_os = "android"))
                && chapter_url.scheme().eq_ignore_ascii_case("http")
                && matches!(chapter_url.host_str(), Some("127.0.0.1" | "localhost"));
            if (!chapter_url.scheme().eq_ignore_ascii_case("https") && !is_debug_loopback)
                || !backend.supports_document_start_script()
            {
                return Ok(None);
            }
            let req = CanvasPassRequest::new(
                chapter_url.clone(),
                user_agent.to_owned(),
                CanvasPassMode::C1bMinimalHookReload,
                None,
                staging_dir.to_path_buf(),
            );
            let Ok(out) = backend.execute_c1_pass(&req, cancel).await else {
                return Ok(None);
            };
            if out.cross_origin_iframe
                || out.cap_exceeded
                || !out.failures.is_empty()
                || out.pages.is_empty()
            {
                return Ok(None);
            }
            let mut pages = Vec::with_capacity(out.pages.len());
            for mut p in out.pages {
                p.method = CanvasCaptureMethod::C1b;
                pages.push(p);
                on_progress(pages.len(), None, None);
            }
            Ok(Some(CanvasChapterOutcome::Captured {
                pages: sort_slices_visually(pages),
                winning_hint: CanvasMethodHint::C1b,
            }))
        }
        CanvasMethodHint::C2 => {
            if !backend.is_app_in_foreground() {
                on_progress(0, None, Some("waiting for app"));
            }
            let req = C2PassRequest::new(
                chapter_url.clone(),
                user_agent.to_owned(),
                None,
                staging_dir.to_path_buf(),
            );
            let Ok(out) = backend.execute_c2_pass(&req, cancel).await else {
                return Ok(None);
            };
            if out.background_status == Some(C2BackgroundStatus::InterruptedTimeout) {
                return Ok(Some(CanvasChapterOutcome::InterruptedBackgroundTimeout {
                    saved_pages: 0,
                }));
            }
            if out.cross_origin_iframe
                || out.cap_exceeded
                || !out.failed_indices.is_empty()
                || out.pages.is_empty()
            {
                return Ok(None);
            }
            let mut pages = Vec::with_capacity(out.pages.len());
            for mut p in out.pages {
                p.method = CanvasCaptureMethod::C2;
                pages.push(p);
                on_progress(pages.len(), None, None);
            }
            Ok(Some(CanvasChapterOutcome::Captured {
                pages: sort_slices_visually(pages),
                winning_hint: CanvasMethodHint::C2,
            }))
        }
        _ => Ok(None),
    }
}

#[derive(Debug, Clone, PartialEq)]
#[non_exhaustive]
pub enum C1PipelineOutcome {
    Complete {
        pages: Vec<CapturedCanvasSlice>,
        used_c1b: bool,
    },
    NeedsC2 {
        saved_pages: Vec<CapturedCanvasSlice>,
        remaining_failures: Vec<FailedCanvasItem>,
        used_c1b: bool,
        cap_exceeded: bool,
    },
    DirectWebViewFallback {
        reason: String,
    },
}

#[expect(
    clippy::too_many_lines,
    reason = "orchestrates C1 capture, C1b eligibility + bounded reload, monotonic progress, and deduplication"
)]
pub async fn run_c1_and_c1b_stages<F>(
    backend: &dyn CanvasExtractionBackend,
    chapter_url: &Url,
    user_agent: &str,
    staging_dir: &std::path::Path,
    cancel: &CancellationToken,
    mut on_progress: F,
) -> Result<C1PipelineOutcome, String>
where
    F: FnMut(usize, Option<usize>),
{
    if cancel.is_cancelled() {
        return Err("cancelled".to_owned());
    }

    let initial_request = CanvasPassRequest::new(
        chapter_url.clone(),
        user_agent.to_owned(),
        CanvasPassMode::C1Normal,
        None,
        staging_dir.to_path_buf(),
    );
    let initial_output = backend.execute_c1_pass(&initial_request, cancel).await?;
    if initial_output.cross_origin_iframe {
        tracing::warn!(
            target_url = %redact_url_for_diagnostics(chapter_url.as_str()),
            "cross-origin iframe encountered during C1 capture, switching directly to C3"
        );
        return Ok(C1PipelineOutcome::DirectWebViewFallback {
            reason: "cross_origin_canvas_iframe".to_owned(),
        });
    }

    let mut dedup = ReusedCanvasDeduplicator::new();
    let mut saved_by_key: BTreeMap<(usize, usize), CapturedCanvasSlice> = BTreeMap::new();
    let mut saved_canvas_indices: HashSet<usize> = HashSet::new();
    let mut high_water_saved = 0usize;

    for page in initial_output.pages {
        if saved_by_key.len() >= MAX_PAGES_PER_CHAPTER {
            break;
        }
        let dedup_key = format!("{}#{}", page.element_key, page.slice_index);
        if !page.content_hash.is_empty()
            && !dedup.should_accept_frame(&dedup_key, &page.content_hash)
        {
            continue;
        }
        saved_canvas_indices.insert(page.canvas_index);
        saved_by_key.insert((page.canvas_index, page.slice_index), page);
        high_water_saved = high_water_saved.max(saved_by_key.len());
        on_progress(high_water_saved, None);
    }

    if initial_output.cap_exceeded {
        tracing::warn!(
            target_url = %redact_url_for_diagnostics(chapter_url.as_str()),
            pages_saved = saved_by_key.len(),
            "canvas capture hit page or active-time cap during C1"
        );
        return Ok(C1PipelineOutcome::NeedsC2 {
            saved_pages: sort_slices_visually(saved_by_key.into_values().collect()),
            remaining_failures: initial_output.failures,
            used_c1b: false,
            cap_exceeded: true,
        });
    }

    let mut remaining_failures: Vec<FailedCanvasItem> = initial_output
        .failures
        .into_iter()
        .filter(|f| !saved_canvas_indices.contains(&f.canvas_index))
        .collect();

    if remaining_failures.is_empty() {
        return Ok(C1PipelineOutcome::Complete {
            pages: sort_slices_visually(saved_by_key.into_values().collect()),
            used_c1b: false,
        });
    }

    let mut used_c1b = false;
    let doc_start_support = if backend.supports_document_start_script() {
        DocumentStartSupport::Supported
    } else {
        DocumentStartSupport::Unsupported
    };
    match decide_c1b_eligibility(chapter_url, &remaining_failures, 0, doc_start_support) {
        C1bEligibilityDecision::SkipToC2 { reason } => {
            tracing::info!(
                target_url = %redact_url_for_diagnostics(chapter_url.as_str()),
                skip_reason = reason,
                failed_count = remaining_failures.len(),
                "skipping C1b minimal hook reload and proceeding to C2"
            );
        }
        C1bEligibilityDecision::RunReloadForIndices(target_indices) => {
            if cancel.is_cancelled() {
                return Err("cancelled".to_owned());
            }
            used_c1b = true;
            let reload_request = CanvasPassRequest::new(
                chapter_url.clone(),
                user_agent.to_owned(),
                CanvasPassMode::C1bMinimalHookReload,
                Some(target_indices.clone()),
                staging_dir.to_path_buf(),
            );
            let reload_output = backend.execute_c1_pass(&reload_request, cancel).await?;
            if reload_output.cross_origin_iframe {
                return Ok(C1PipelineOutcome::DirectWebViewFallback {
                    reason: "cross_origin_canvas_iframe".to_owned(),
                });
            }

            let target_set: HashSet<usize> = target_indices.iter().copied().collect();
            for mut page in reload_output.pages {
                if saved_by_key.len() >= MAX_PAGES_PER_CHAPTER {
                    break;
                }
                if !target_set.contains(&page.canvas_index)
                    || saved_canvas_indices.contains(&page.canvas_index)
                {
                    continue;
                }
                page.method = CanvasCaptureMethod::C1b;
                saved_canvas_indices.insert(page.canvas_index);
                saved_by_key.insert((page.canvas_index, page.slice_index), page);
                high_water_saved = high_water_saved.max(saved_by_key.len());
                on_progress(high_water_saved, None);
            }

            let mut failure_map: BTreeMap<usize, FailedCanvasItem> = remaining_failures
                .into_iter()
                .filter(|f| !saved_canvas_indices.contains(&f.canvas_index))
                .map(|f| (f.canvas_index, f))
                .collect();
            for f in reload_output.failures {
                if !saved_canvas_indices.contains(&f.canvas_index) {
                    failure_map.insert(f.canvas_index, f);
                }
            }
            remaining_failures = failure_map.into_values().collect();

            if reload_output.cap_exceeded {
                return Ok(C1PipelineOutcome::NeedsC2 {
                    saved_pages: sort_slices_visually(saved_by_key.into_values().collect()),
                    remaining_failures,
                    used_c1b: true,
                    cap_exceeded: true,
                });
            }
        }
    }

    let sorted_pages = sort_slices_visually(saved_by_key.into_values().collect());
    if remaining_failures.is_empty() {
        Ok(C1PipelineOutcome::Complete {
            pages: sorted_pages,
            used_c1b,
        })
    } else {
        Ok(C1PipelineOutcome::NeedsC2 {
            saved_pages: sorted_pages,
            remaining_failures,
            used_c1b,
            cap_exceeded: false,
        })
    }
}

fn sort_slices_visually(mut slices: Vec<CapturedCanvasSlice>) -> Vec<CapturedCanvasSlice> {
    slices.sort_by(|a, b| {
        a.absolute_top
            .total_cmp(&b.absolute_top)
            .then_with(|| a.canvas_index.cmp(&b.canvas_index))
            .then_with(|| a.slice_index.cmp(&b.slice_index))
    });
    slices
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn c1b_hook_script_never_hooks_forbidden_canvas_read_or_draw_apis() {
        for forbidden in ["drawImage", "getImageData", "toDataURL", "toBlob"] {
            assert!(
                !C1B_MINIMAL_HOOKS_JS.contains(forbidden),
                "C1b hook script must never reference forbidden API {forbidden}"
            );
        }
        assert!(
            C1B_MINIMAL_HOOKS_JS.contains("crossOrigin")
                && C1B_MINIMAL_HOOKS_JS.contains("preserveDrawingBuffer"),
            "C1b script must install only crossOrigin and WebGL preserveDrawingBuffer hooks"
        );
    }

    #[test]
    fn c1b_eligibility_skips_other_reason_and_unsupported_webview() {
        let https_url = Url::parse("https://reader.example/ch/1").expect("url");
        let plaintext_url = Url::parse("http://reader.example/ch/1").expect("url");
        let only_other = vec![FailedCanvasItem {
            canvas_index: 0,
            reason: CanvasFailureReason::Other,
            detail: "offscreen_canvas".to_owned(),
        }];
        assert!(matches!(
            decide_c1b_eligibility(&https_url, &only_other, 0, DocumentStartSupport::Supported),
            C1bEligibilityDecision::SkipToC2 {
                reason: "no_tainted_or_blank_failures"
            }
        ));

        let mixed = vec![
            FailedCanvasItem {
                canvas_index: 1,
                reason: CanvasFailureReason::Tainted,
                detail: "SecurityError".to_owned(),
            },
            FailedCanvasItem {
                canvas_index: 2,
                reason: CanvasFailureReason::Other,
                detail: "virtualized".to_owned(),
            },
            FailedCanvasItem {
                canvas_index: 3,
                reason: CanvasFailureReason::Blank,
                detail: "transparent".to_owned(),
            },
        ];
        assert_eq!(
            decide_c1b_eligibility(&https_url, &mixed, 0, DocumentStartSupport::Supported),
            C1bEligibilityDecision::RunReloadForIndices(vec![1, 3])
        );
        assert!(matches!(
            decide_c1b_eligibility(&https_url, &mixed, 0, DocumentStartSupport::Unsupported),
            C1bEligibilityDecision::SkipToC2 {
                reason: "document_start_script_unsupported"
            }
        ));
        assert!(matches!(
            decide_c1b_eligibility(&https_url, &mixed, 1, DocumentStartSupport::Supported),
            C1bEligibilityDecision::SkipToC2 {
                reason: "hook_reload_limit_reached"
            }
        ));
        assert!(matches!(
            decide_c1b_eligibility(&plaintext_url, &mixed, 0, DocumentStartSupport::Supported),
            C1bEligibilityDecision::SkipToC2 {
                reason: "non_https_origin"
            }
        ));
    }

    #[test]
    fn vertical_slicing_encoding_and_reused_canvas_dedup_follow_rules() {
        let slices = compute_vertical_slices(800, 9000);
        assert_eq!(slices.len(), 3);
        assert_eq!(slices[0].height, MAX_SLICE_HEIGHT_PX);
        assert_eq!(slices[1].height, MAX_SLICE_HEIGHT_PX);
        assert_eq!(slices[2].height, 9000 - 2 * MAX_SLICE_HEIGHT_PX);

        assert_eq!(
            choose_canvas_encoding(5 * 1024 * 1024),
            CanvasEncodingChoice::Png
        );
        assert_eq!(
            choose_canvas_encoding(5 * 1024 * 1024 + 1),
            CanvasEncodingChoice::Webp {
                quality_percent: 95
            }
        );

        let mut dedup = ReusedCanvasDeduplicator::new();
        assert!(dedup.should_accept_frame("cv#0", "hash-a"));
        assert!(!dedup.should_accept_frame("cv#0", "hash-a"));
        assert!(dedup.should_accept_frame("cv#0", "hash-b"));
        assert!(dedup.should_accept_frame("cv#1", "hash-b"));
    }

    #[test]
    fn active_capture_clock_excludes_paused_time() {
        let mut clock = ActiveCaptureClock::with_limit(Duration::from_secs(10));
        clock.pause();
        clock.add_active_duration_for_test(Duration::from_secs(4));
        assert!(!clock.is_exceeded());
        clock.add_active_duration_for_test(Duration::from_secs(6));
        assert!(clock.is_exceeded());
    }

    #[test]
    fn mixed_canvas_and_img_classification_sorts_visually() {
        let c1 = CanvasElementProbe {
            canvas_index: 0,
            element_key: "c0".to_owned(),
            width: 600,
            height: 900,
            top: 1200.0,
            left: 0.0,
            visible: true,
            position: CanvasPositionKind::NormalFlow,
            container_scope: ContainerScope::MainContent,
            in_current_chapter: true,
            frame_origin: CanvasFrameOrigin::TopDocument,
        };
        let c2 = CanvasElementProbe {
            canvas_index: 1,
            element_key: "c1".to_owned(),
            width: 600,
            height: 900,
            top: 2400.0,
            left: 0.0,
            visible: true,
            position: CanvasPositionKind::NormalFlow,
            container_scope: ContainerScope::MainContent,
            in_current_chapter: true,
            frame_origin: CanvasFrameOrigin::SameOriginIframe,
        };
        let mut img = VisualImageCandidate::from_url(
            "https://cdn.example/p0.png".to_owned(),
            0,
            crate::pipeline::image_filter::CandidateSourceKind::Img,
        );
        img.top = Some(100.0);
        img.left = Some(0.0);
        img.width = Some(600);
        img.height = Some(900);
        img.scope = ContainerScope::MainContent;

        let res = classify_canvas_page(
            vec![c1, c2],
            vec![img],
            1080,
            IframeBoundaryStatus::SameOriginOnly,
        );
        assert!(res.is_canvas_mode, "2 story canvases > 1 story img");
        assert_eq!(res.mixed_order.len(), 3);
        assert!(matches!(res.mixed_order[0], MixedPageItem::StaticImage(_)));
        assert!(matches!(res.mixed_order[1], MixedPageItem::StoryCanvas(_)));
        assert!(matches!(res.mixed_order[2], MixedPageItem::StoryCanvas(_)));
    }

    #[test]
    fn c2_overlap_bands_and_viewport_intersection_cover_canvas_by_coordinates() {
        let bands = compute_c2_stitch_bands(2500, 1000);
        assert!(
            bands.len() >= 3,
            "tall canvas requires multiple overlapped bands"
        );
        assert_eq!(bands[0].scroll_offset_y, 0);
        assert_eq!(bands[0].dest_y, 0);
        assert_eq!(bands[0].copy_height, 1000);
        assert_eq!(bands[1].scroll_offset_y, 900);
        assert_eq!(bands[1].src_crop_y, 100);
        assert_eq!(bands[1].dest_y, 1000);
        let total_copied: u32 = bands.iter().map(|b| b.copy_height).sum();
        assert_eq!(
            total_copied, 2500,
            "stitch bands must cover exact canvas height"
        );
        let last = bands.last().expect("last band");
        assert_eq!(last.dest_y + last.copy_height, 2500);

        let crop = compute_viewport_intersection(-40, 120, 800, 1000, 1080, 900).expect("crop");
        assert_eq!(
            crop,
            ViewportCropRect {
                x: 0,
                y: 120,
                width: 760,
                height: 780,
            }
        );
        assert!(compute_viewport_intersection(1200, 0, 400, 400, 1080, 900).is_none());
    }
}
