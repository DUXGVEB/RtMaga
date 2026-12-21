use std::collections::BTreeMap;
use std::sync::Arc;
use std::time::Duration;

use async_trait::async_trait;
use bytes::Bytes;
use url::Url;

use crate::error::ScrapeError;
use crate::http::{CancellationToken, DEFAULT_USER_AGENT, HttpClient, validate_public_http_url};

pub const TIER3_HARD_TIMEOUT: Duration = Duration::from_secs(50);

pub const TIER3_EXTRACT_TIMEOUT: Duration = Duration::from_secs(48);

pub const MAX_CAPTURED_XHR_BYTES: usize = 512 * 1024;

pub const MAX_CAPTURED_XHR_ENTRIES: usize = 24;

pub const MAX_CANVAS_PAGE_BYTES: usize = 16 * 1024 * 1024;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub enum InteractiveSessionMode {
    ManualVerification,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub enum Tier3Mode {
    XhrOrDom,
    CanvasStream,
}

#[derive(Debug, Clone)]
pub struct Tier3Request {
    pub url: Url,
    pub mode: Tier3Mode,
    pub timeout: Duration,
    pub referer: Option<Url>,
    pub headers: BTreeMap<String, String>,
    pub canvas_selector: Option<String>,
    pub user_agent: String,
    pub hook_enabled: bool,
    pub no_cache: bool,
    pub slow_scroll: bool,
    pub stability_wait_ms: u64,
}

impl Tier3Request {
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

#[derive(Debug, Clone)]
pub struct CapturedXhrJson {
    pub url: Url,
    pub method: String,
    pub status: u16,
    pub headers: BTreeMap<String, String>,
    pub body: String,
}

#[derive(Debug, Clone)]
pub struct StreamedCanvasPage {
    pub page_index: usize,
    pub total_hint: Option<usize>,
    pub webp_bytes: Bytes,
    pub mime_type: String,
    pub capture_kind: crate::model::PageCaptureKind,
}

#[derive(Debug, Clone)]
pub struct Tier3DomImage {
    pub url: Url,
    pub natural_width: u32,
    pub natural_height: u32,
    pub viewport_width_ratio: f32,
    pub order_y: i32,
}

#[derive(Debug, Clone)]
pub struct Tier3Output {
    pub final_url: Url,
    pub rendered_html: String,
    pub captured_xhr: Vec<CapturedXhrJson>,
    pub canvas_pages_streamed: usize,
    pub partial: bool,
    pub canvas_selector_detected: Option<String>,
    pub captured_image_urls: Vec<Url>,
    pub layout_dom_images: Vec<Tier3DomImage>,
    pub harvested_user_agent: Option<String>,
}

#[async_trait]
pub trait Tier3PageSink: Send + Sync + std::fmt::Debug {
    async fn on_canvas_page(&self, page: StreamedCanvasPage) -> Result<(), ScrapeError>;
}

#[derive(Debug, Default, Clone, Copy)]
pub struct NullPageSink;

#[async_trait]
impl Tier3PageSink for NullPageSink {
    async fn on_canvas_page(&self, _page: StreamedCanvasPage) -> Result<(), ScrapeError> {
        Ok(())
    }
}

#[async_trait]
pub trait Tier3BrowserBackend: Send + Sync + std::fmt::Debug {
    fn is_available(&self) -> bool;

    async fn extract(
        &self,
        req: Tier3Request,
        http: &HttpClient,
        sink: Arc<dyn Tier3PageSink>,
        cancel: CancellationToken,
    ) -> Result<Tier3Output, ScrapeError>;

    async fn open_interactive(
        &self,
        url: &Url,
        mode: InteractiveSessionMode,
        http: &HttpClient,
    ) -> Result<(), ScrapeError>;

    async fn shutdown(&self) {}
}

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

const BLOCKED_EXTENSIONS: &[&str] = &[
    ".woff", ".woff2", ".ttf", ".otf", ".eot", ".mp4", ".webm", ".m3u8", ".mp3", ".ogg", ".wav",
    ".avi", ".mov", ".ts",
];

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
