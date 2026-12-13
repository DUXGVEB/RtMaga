//! Platform-agnostic Tier 3 ephemeral browser fallback contracts, resource blocking rules,
//! lightweight XHR/Fetch JSON interception scripts, and streaming canvas extraction types.

use std::collections::BTreeMap;
use std::sync::Arc;
use std::time::Duration;

use async_trait::async_trait;
use bytes::Bytes;
use url::Url;

use crate::error::ScrapeError;
use crate::http::{CancellationToken, DEFAULT_USER_AGENT, HttpClient, validate_public_http_url};

/// Hard chapter-level deadline for Tier 3 extraction (<= 50s total including teardown).
pub const TIER3_HARD_TIMEOUT: Duration = Duration::from_secs(50);

/// Inner JS/extraction deadline leaving a 2-second margin for deterministic teardown.
pub const TIER3_EXTRACT_TIMEOUT: Duration = Duration::from_secs(48);

/// Maximum size of a single captured XHR/Fetch JSON body (512 KiB).
pub const MAX_CAPTURED_XHR_BYTES: usize = 512 * 1024;

/// Maximum number of JSON XHR/Fetch payloads retained per Tier 3 session.
pub const MAX_CAPTURED_XHR_ENTRIES: usize = 24;

/// Maximum size of a single canvas WebP image accepted by the streaming sink (16 MiB).
pub const MAX_CANVAS_PAGE_BYTES: usize = 16 * 1024 * 1024;

/// Controls the completion criteria of an interactive visible browser session.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub enum InteractiveSessionMode {
    /// Wait for anti-bot / human verification challenge markers to clear.
    ManualVerification,
}

/// Execution mode requested from a Tier 3 ephemeral browser session.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub enum Tier3Mode {
    /// Load page, abort bloat, capture XHR/Fetch JSON payloads, and return rendered DOM.
    XhrOrDom,
    /// Load page, capture XHR/Fetch JSON payloads first, and if `<canvas>` pages dominate,
    /// run sliding-window sequential `canvas.toBlob('image/webp', 0.92)` extraction.
    CanvasStream,
}

/// Request payload passed to a platform [`Tier3BrowserBackend`].
#[derive(Debug, Clone)]
pub struct Tier3Request {
    /// Normalized, SSRF-validated target URL.
    pub url: Url,
    /// Extraction mode (`XhrOrDom` or `CanvasStream`).
    pub mode: Tier3Mode,
    /// Hard wall-clock timeout for this Tier 3 session (<= 50s).
    pub timeout: Duration,
    /// Optional `Referer` URL to attach on initial navigation.
    pub referer: Option<Url>,
    /// Safe non-secret profile headers.
    pub headers: BTreeMap<String, String>,
    /// Optional learned canvas selector hint from `SiteProfile`.
    pub canvas_selector: Option<String>,
    /// Realistic browser `User-Agent` string.
    pub user_agent: String,
    /// Whether document-start canvas hooks (`drawImage`/`getContext`/`toBlob`/`createObjectURL`)
    /// should be injected (strictly `false` for pure `IMG` pages, `true` for `CANVAS`/`MIXED`/`UNKNOWN`).
    pub hook_enabled: bool,
    /// When `true` (Alternation Round 3), uses `LOAD_NO_CACHE` without calling `clearCache()`.
    pub no_cache: bool,
    /// When `true` (Alternation Round 2+), runs slower incremental scroll for lazy canvas triggers.
    pub slow_scroll: bool,
    /// Settle delay in milliseconds after scroll (`1000` ms in Round 2+).
    pub stability_wait_ms: u64,
}

impl Tier3Request {
    /// Constructs a [`Tier3Request`] with default 50s hard timeout and realistic desktop UA.
    #[must_use]
    pub fn new(url: Url, mode: Tier3Mode) -> Self {
        let hook_enabled = matches!(mode, Tier3Mode::CanvasStream);
        Self {
            url,
            mode,
            timeout: TIER3_HARD_TIMEOUT,
            referer: None,
            headers: BTreeMap::new(),
            canvas_selector: None,
            user_agent: DEFAULT_USER_AGENT.to_owned(),
            hook_enabled,
            no_cache: false,
            slow_scroll: false,
            stability_wait_ms: 250,
        }
    }
}

/// Single JSON XHR/Fetch response intercepted during a Tier 3 browser session.
#[derive(Debug, Clone)]
pub struct CapturedXhrJson {
    /// Absolute request URL that produced the JSON response.
    pub url: Url,
    /// HTTP method (`"GET"` or `"POST"`).
    pub method: String,
    /// HTTP status code (`200..299`).
    pub status: u16,
    /// Safe non-secret request headers observed on the XHR/Fetch call.
    pub headers: BTreeMap<String, String>,
    /// Raw JSON text body (bounded by [`MAX_CAPTURED_XHR_BYTES`]).
    pub body: String,
}

/// Single canvas-rendered or element-cropped page streamed from Tier 3 as WebP bytes.
#[derive(Debug, Clone)]
pub struct StreamedCanvasPage {
    /// Zero-based sequential page index in reading order.
    pub page_index: usize,
    /// Best-effort total canvas page count hint when known.
    pub total_hint: Option<usize>,
    /// Encoded WebP image bytes (`canvas.toBlob('image/webp', 0.92)` or L9 element crop).
    pub webp_bytes: Bytes,
    /// Verified MIME content type (typically `"image/webp"`).
    pub mime_type: String,
    /// Capture mechanism (`CanvasWebp` or `ElementScreenshot`).
    pub capture_kind: crate::model::PageCaptureKind,
}

/// DOM image element metadata collected in L8 `WebView` with layout bounding info.
#[derive(Debug, Clone)]
pub struct Tier3DomImage {
    /// Image URL.
    pub url: Url,
    /// Natural pixel width reported by the browser.
    pub natural_width: u32,
    /// Natural pixel height reported by the browser.
    pub natural_height: u32,
    /// Ratio of rendered width to viewport width (`0.0..=1.0`).
    pub viewport_width_ratio: f32,
    /// Vertical document position (`rect.top + scrollY`) for top-to-bottom ordering.
    pub order_y: i32,
}

/// Complete outcome returned when a Tier 3 ephemeral browser session finishes and tears down.
#[derive(Debug, Clone)]
pub struct Tier3Output {
    /// Final URL after any JS or HTTP redirects (SSRF-validated).
    pub final_url: Url,
    /// Rendered HTML snapshot (may be empty if XHR JSON or canvas streaming exited early).
    pub rendered_html: String,
    /// Intercepted JSON XHR/Fetch payloads for `api_template` learning.
    pub captured_xhr: Vec<CapturedXhrJson>,
    /// Number of canvas/cropped pages streamed to [`Tier3PageSink`].
    pub canvas_pages_streamed: usize,
    /// `true` when extraction hit the hard deadline after streaming at least one page.
    pub partial: bool,
    /// Learned CSS selector matching reader `<canvas>` nodes, if detected.
    pub canvas_selector_detected: Option<String>,
    /// Public HTTP image URLs observed in `shouldInterceptRequest` network log.
    pub captured_image_urls: Vec<Url>,
    /// Filtered layout DOM images collected by L8.
    pub layout_dom_images: Vec<Tier3DomImage>,
    /// Exact `User-Agent` string used by the `WebView` session (paired with harvested cookies).
    pub harvested_user_agent: Option<String>,
    /// Interactive gate detected by `WebView` (e.g. CAPTCHA / Login / Paywall).
    pub access_gate_detected: Option<crate::detect::AccessGateKind>,
}

/// Streaming sink invoked as soon as each canvas WebP page is encoded in Tier 3 so disk cache
/// writes happen immediately and buffers are freed without holding full chapters in RAM.
#[async_trait]
pub trait Tier3PageSink: Send + Sync + std::fmt::Debug {
    /// Handles a single newly extracted canvas WebP page.
    ///
    /// # Errors
    ///
    /// Returns [`ScrapeError`] if persistence fails or the request was cancelled.
    async fn on_canvas_page(&self, page: StreamedCanvasPage) -> Result<(), ScrapeError>;
}

/// No-op [`Tier3PageSink`] used when callers do not consume streamed canvas pages.
#[derive(Debug, Default, Clone, Copy)]
pub struct NullPageSink;

#[async_trait]
impl Tier3PageSink for NullPageSink {
    async fn on_canvas_page(&self, _page: StreamedCanvasPage) -> Result<(), ScrapeError> {
        Ok(())
    }
}

/// Platform-specific Tier 3 browser runtime (PC CDP via `chromiumoxide`, or Android Offscreen
/// `WebView` via `OffscreenWebViewPlugin.kt`).
#[async_trait]
pub trait Tier3BrowserBackend: Send + Sync + std::fmt::Debug {
    /// Returns `true` if a Tier 3 browser runtime is available on this platform.
    fn is_available(&self) -> bool;

    /// Executes an ephemeral Tier 3 extraction session with strict resource blocking, XHR JSON
    /// capture, optional sliding-window canvas streaming, and deterministic teardown.
    ///
    /// # Errors
    ///
    /// Returns [`ScrapeError`] on SSRF block, proxy failure, challenge gate, timeout, or crash.
    async fn extract(
        &self,
        req: Tier3Request,
        http: &HttpClient,
        sink: Arc<dyn Tier3PageSink>,
        cancel: CancellationToken,
    ) -> Result<Tier3Output, ScrapeError>;

    /// Opens an interactive visible browser window for user verification or account sign-in.
    ///
    /// # Errors
    ///
    /// Returns [`ScrapeError::Headless`] if interactive browser runtime is unavailable.
    async fn open_interactive(
        &self,
        url: &Url,
        mode: InteractiveSessionMode,
        http: &HttpClient,
    ) -> Result<(), ScrapeError>;

    /// Gracefully closes any pooled background browser process and cleans temp dirs on app exit.
    async fn shutdown(&self) {}
}

/// Fallback [`Tier3BrowserBackend`] used when no local browser engine is wired (e.g. unit tests).
#[derive(Debug, Default, Clone, Copy)]
pub struct NoopTier3Backend;

#[async_trait]
impl Tier3BrowserBackend for NoopTier3Backend {
    fn is_available(&self) -> bool {
        false
    }

    async fn extract(
        &self,
        _req: Tier3Request,
        _http: &HttpClient,
        _sink: Arc<dyn Tier3PageSink>,
        _cancel: CancellationToken,
    ) -> Result<Tier3Output, ScrapeError> {
        Err(ScrapeError::Headless(
            "ephemeral browser engine unavailable on this platform".to_owned(),
        ))
    }

    async fn open_interactive(
        &self,
        _url: &Url,
        _mode: InteractiveSessionMode,
        _http: &HttpClient,
    ) -> Result<(), ScrapeError> {
        Err(ScrapeError::Headless(
            "interactive browser runtime unavailable on this platform".to_owned(),
        ))
    }
}

/// Exact/suffix ad, analytics, tracker, and widget domains aborted during Tier 3 sessions.
const BLOCKED_DOMAINS: &[&str] = &[
    "doubleclick.net",
    "googlesyndication.com",
    "google-analytics.com",
    "googletagmanager.com",
    "taboola.com",
    "outbrain.com",
    "facebook.net",
    "connect.facebook.com",
    "disqus.com",
    "hotjar.com",
    "mixpanel.com",
    "sentry.io",
    "mc.yandex.ru",
    "histats.com",
    "mgid.com",
];

/// Label-boundary ad subdomain prefixes aborted during Tier 3 sessions (never substring-matched
/// against words like `uploads.*`, `reads.*`, or `downloads.*`).
const BLOCKED_LABEL_PREFIXES: &[&str] = &[
    "ads.",
    "adservice.",
    "adserver.",
    "popads.",
    "popcash.",
    "exoclick.",
    "juicyads.",
    "trafficjunky.",
    "propellerads.",
    "adsterra.",
    "profitablegate",
];

fn host_matches_blocked_ad(host_lower: &str) -> bool {
    if BLOCKED_DOMAINS
        .iter()
        .any(|dom| host_lower == *dom || host_lower.ends_with(&format!(".{dom}")))
    {
        return true;
    }
    BLOCKED_LABEL_PREFIXES
        .iter()
        .any(|prefix| host_lower.starts_with(prefix) || host_lower.contains(&format!(".{prefix}")))
}

/// File extensions for fonts and media/video streams aborted during Tier 3 sessions.
const BLOCKED_EXTENSIONS: &[&str] = &[
    ".woff", ".woff2", ".ttf", ".otf", ".eot", ".mp4", ".webm", ".m3u8", ".mp3", ".ogg", ".wav",
    ".avi", ".mov", ".ts",
];

/// Decides whether a subresource request inside Tier 3 should be aborted (ads, fonts, video,
/// third-party CSS, beacons, or non-public SSRF targets).
///
/// `resource_type` follows CDP resource type labels (`"Font"`, `"Media"`, `"Stylesheet"`, etc.)
/// or empty string when unknown (e.g. Android `shouldInterceptRequest`).
#[must_use]
pub fn should_abort_tier3_resource(raw_url: &str, resource_type: &str, page_origin: &str) -> bool {
    let trimmed = raw_url.trim();
    if trimmed.is_empty() {
        return true;
    }
    if trimmed.starts_with("data:") || trimmed.starts_with("blob:") || trimmed == "about:blank" {
        return false;
    }
    let Ok(parsed) = Url::parse(trimmed) else {
        return true;
    };
    if validate_public_http_url(&parsed).is_err() {
        return true;
    }

    let rtype = resource_type.to_ascii_lowercase();
    if matches!(
        rtype.as_str(),
        "font" | "media" | "manifest" | "ping" | "cspviolationreport" | "texttrack"
    ) {
        return true;
    }

    let host_lower = parsed.host_str().unwrap_or("").to_ascii_lowercase();
    if host_matches_blocked_ad(&host_lower) {
        return true;
    }

    let path_lower = parsed.path().to_ascii_lowercase();
    if BLOCKED_EXTENSIONS
        .iter()
        .any(|ext| path_lower.ends_with(ext))
    {
        return true;
    }

    let is_css = rtype == "stylesheet"
        || std::path::Path::new(&path_lower)
            .extension()
            .is_some_and(|ext| ext.eq_ignore_ascii_case("css"));
    if is_css {
        let origin = format!("{}://{host_lower}", parsed.scheme());
        if !page_origin.is_empty() && !origin.eq_ignore_ascii_case(page_origin) {
            return true;
        }
    }

    false
}

/// Lightweight document-start JavaScript hook that wraps `window.fetch` and `XMLHttpRequest`
/// to capture non-secret JSON API payloads (`<= 512 KiB`, max 24 entries) into
/// `window.__rtmagaXhrLog` without interfering with page execution.
pub const TIER3_XHR_HOOK_JS: &str = r"
(() => {
  if (window.__rtmagaXhrHookInstalled) return;
  window.__rtmagaXhrHookInstalled = true;
  window.__rtmagaXhrLog = [];
  const MAX_ENTRIES = 24;
  const MAX_BYTES = 524288;
  const stripAuth = (headers) => {
    const out = {};
    if (!headers) return out;
    const deny = /^(cookie|set-cookie|authorization|proxy-authorization|x-api-key|x-auth-token)$/i;
    for (const [k, v] of Object.entries(headers)) {
      if (!k || !v || deny.test(k) || /token|secret|session|password/i.test(k)) continue;
      out[String(k)] = String(v).slice(0, 512);
    }
    return out;
  };
  const record = (url, method, status, headers, text) => {
    try {
      if (window.__rtmagaXhrLog.length >= MAX_ENTRIES) return;
      if (!text || text.length > MAX_BYTES) return;
      const trimmed = text.trimStart();
      if (!trimmed.startsWith('{') && !trimmed.startsWith('[')) return;
      const absUrl = new URL(String(url), window.location.href).href;
      window.__rtmagaXhrLog.push({
        url: absUrl,
        method: String(method || 'GET').toUpperCase(),
        status: Number(status) || 200,
        headers: stripAuth(headers),
        body: trimmed
      });
    } catch (_) {}
  };

  const origFetch = window.fetch;
  if (typeof origFetch === 'function') {
    window.fetch = function(input, init) {
      const reqUrl = typeof input === 'string' ? input : (input && input.url) || '';
      const method = (init && init.method) || (input && input.method) || 'GET';
      const reqHeaders = {};
      try {
        if (init && init.headers) {
          if (init.headers instanceof Headers) {
            init.headers.forEach((v, k) => { reqHeaders[k] = v; });
          } else if (Array.isArray(init.headers)) {
            for (const pair of init.headers) {
              if (pair && pair.length >= 2) reqHeaders[pair[0]] = pair[1];
            }
          } else if (typeof init.headers === 'object') {
            Object.assign(reqHeaders, init.headers);
          }
        }
      } catch (_) {}
      return origFetch.apply(this, arguments).then((resp) => {
        try {
          const ct = (resp.headers && resp.headers.get('content-type')) || '';
          if (resp.ok && (ct.toLowerCase().includes('json') || ct === '')) {
            resp.clone().text().then((txt) => record(resp.url || reqUrl, method, resp.status, reqHeaders, txt)).catch(() => {});
          }
        } catch (_) {}
        return resp;
      });
    };
  }

  const origOpen = XMLHttpRequest.prototype.open;
  const origSetHeader = XMLHttpRequest.prototype.setRequestHeader;
  const origSend = XMLHttpRequest.prototype.send;
  XMLHttpRequest.prototype.open = function(method, url) {
    this.__rtMethod = method;
    this.__rtUrl = url;
    this.__rtHeaders = {};
    return origOpen.apply(this, arguments);
  };
  XMLHttpRequest.prototype.setRequestHeader = function(k, v) {
    if (this.__rtHeaders) this.__rtHeaders[k] = v;
    return origSetHeader.apply(this, arguments);
  };
  XMLHttpRequest.prototype.send = function() {
    this.addEventListener('load', () => {
      try {
        if (this.status >= 200 && this.status < 300) {
          const ct = (this.getResponseHeader('content-type') || '').toLowerCase();
          if (ct.includes('json') || ct === '') {
            if (this.responseType === '' || this.responseType === 'text') {
              record(this.responseURL || this.__rtUrl, this.__rtMethod, this.status, this.__rtHeaders, this.responseText);
            } else if (this.responseType === 'json' && this.response != null) {
              record(this.responseURL || this.__rtUrl, this.__rtMethod, this.status, this.__rtHeaders, JSON.stringify(this.response));
            }
          }
        }
      } catch (_) {}
    });
    return origSend.apply(this, arguments);
  };
})();
";

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn resource_blocker_aborts_bloat_and_ssrf_while_keeping_same_origin_assets() {
        let origin = "https://reader.example.org";
        assert!(
            should_abort_tier3_resource("https://cdn.doubleclick.net/ad.js", "Script", origin),
            "known ad hosts must be aborted"
        );
        assert!(
            should_abort_tier3_resource("https://reader.example.org/font.woff2", "Font", origin),
            "web fonts must be aborted"
        );
        assert!(
            should_abort_tier3_resource("https://cdn.example.org/promo.mp4", "Media", origin),
            "video streams must be aborted"
        );
        assert!(
            should_abort_tier3_resource(
                "https://other-cdn.example.net/theme.css",
                "Stylesheet",
                origin
            ),
            "third-party CSS must be aborted"
        );
        assert!(
            !should_abort_tier3_resource(
                "https://reader.example.org/app.css",
                "Stylesheet",
                origin
            ),
            "same-origin CSS must stay allowed for reader/canvas layout bounds"
        );
        assert!(
            !should_abort_tier3_resource("https://api.example.org/v1/pages", "XHR", origin),
            "public XHR API calls must stay allowed"
        );
        assert!(
            should_abort_tier3_resource("http://127.0.0.1:8080/internal", "XHR", origin),
            "loopback SSRF URLs must always be aborted"
        );
        assert!(
            !should_abort_tier3_resource("https://uploads.example.org/ch/01.webp", "Image", origin),
            "legitimate uploads.* CDN hosts must not match ads. block rule"
        );
        assert!(
            !should_abort_tier3_resource("https://reads.example.org/api/pages", "XHR", origin),
            "legitimate reads.* hosts must not match ads. block rule"
        );
        assert!(
            should_abort_tier3_resource("https://ads.example.org/banner.js", "Script", origin),
            "ads.* label-boundary subdomain must still be aborted"
        );
        assert!(
            should_abort_tier3_resource("https://cdn.ads.example.org/pixel.js", "Script", origin),
            "nested .ads.* subdomain must still be aborted"
        );
    }
}
