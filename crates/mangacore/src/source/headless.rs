//! Desktop Tier 3 ephemeral Chromium CDP backend:
//! - Aborts ads, trackers, fonts, video/audio, third-party CSS, and SSRF targets via CDP `Fetch`.
//! - Captures JSON XHR/Fetch responses via document-start JS hook for `api_template` learning.
//! - Extracts `<canvas>` / scrambled pages via 1–2 page sliding window using
//!   `canvas.toBlob('image/webp', 0.92)` (never `toDataURL`) streamed to an ephemeral
//!   token-authenticated loopback PUT sink, with clipped-screenshot fallback for tainted canvases.

use std::collections::BTreeMap;
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering};
use std::time::Duration;

use async_trait::async_trait;
use bytes::Bytes;
use chromiumoxide::browser::{Browser, BrowserConfig};
use chromiumoxide::cdp::browser_protocol::fetch::{
    ContinueRequestParams, EnableParams as FetchEnableParams, EventRequestPaused,
    FailRequestParams, RequestPattern,
};
use chromiumoxide::cdp::browser_protocol::network::{
    CookieParam, ErrorReason, Headers, SetCookiesParams, SetExtraHttpHeadersParams,
};
use chromiumoxide::cdp::browser_protocol::page::{
    AddScriptToEvaluateOnNewDocumentParams, CaptureScreenshotFormat, CaptureScreenshotParams,
    SetBypassCspParams, Viewport,
};
use futures::StreamExt;
use serde::Deserialize;
use sha2::{Digest, Sha256};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpListener;
use tokio::sync::{Mutex, Semaphore, oneshot};
use tracing::{debug, info, warn};
use url::Url;

use crate::error::ScrapeError;
use crate::extract::{discover_images_in_json, extract_chapters_from_json_value};
use crate::http::{
    CancellationToken, DEFAULT_USER_AGENT, FetchedPage, HttpClient, validate_public_http_url,
};
use crate::profile::sanitize_safe_headers;
use crate::resolver::inspect_image_bytes;
use crate::tier3::{
    CapturedXhrJson, InteractiveSessionMode, MAX_CANVAS_PAGE_BYTES, StreamedCanvasPage,
    TIER3_EXTRACT_TIMEOUT, TIER3_XHR_HOOK_JS, Tier3BrowserBackend, Tier3Mode, Tier3Output,
    Tier3PageSink, Tier3Request, should_abort_tier3_resource,
};

/// Maximum number of concurrent headless tabs rendered at once.
const MAX_CONCURRENT_TABS: usize = 2;

/// Wait time after page load and scrolling for lazy-loaded DOM nodes to settle.
const RENDER_SETTLE_DELAY: Duration = Duration::from_millis(600);

/// Monotonic counter for isolated temporary browser profile directories and sink tokens.
static PROFILE_NONCE: AtomicU64 = AtomicU64::new(1);

fn unique_temp_profile_dir(prefix: &str) -> PathBuf {
    let pid = std::process::id();
    let nonce = PROFILE_NONCE.fetch_add(1, Ordering::Relaxed);
    std::env::temp_dir().join(format!("{prefix}-{pid}-{nonce}"))
}

fn generate_session_token() -> String {
    let pid = std::process::id();
    let nonce = PROFILE_NONCE.fetch_add(1, Ordering::Relaxed);
    let now_nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default()
        .as_nanos();
    let mut hasher = Sha256::new();
    hasher.update(pid.to_le_bytes());
    hasher.update(nonce.to_le_bytes());
    hasher.update(now_nanos.to_le_bytes());
    let digest = hasher.finalize();
    let mut hex = String::with_capacity(64);
    for b in digest {
        use std::fmt::Write as _;
        let _ = write!(&mut hex, "{b:02x}");
    }
    hex
}

/// Maximum wait time for a user to finish manual site verification in a visible window.
const MANUAL_VERIFY_TIMEOUT: Duration = Duration::from_secs(120);

/// Maximum wait time for a user to finish ordinary account sign-in in a visible browser window.
const USER_LOGIN_TIMEOUT: Duration = Duration::from_secs(180);

/// Shut down the idle background headless browser after 5 minutes of inactivity.
const IDLE_SHUTDOWN_AFTER: Duration = Duration::from_secs(300);

/// Shared lazy-initialized headless Chromium CDP controller.
#[derive(Debug, Clone)]
pub struct HeadlessBrowser {
    inner: Arc<HeadlessInner>,
}

struct BrowserSlot {
    browser: Option<Browser>,
    handler_task: Option<tokio::task::JoinHandle<()>>,
    profile_dir: Option<PathBuf>,
    active_proxy_arg: Option<String>,
    last_used: tokio::time::Instant,
}

impl BrowserSlot {
    async fn close_and_cleanup(&mut self) {
        if let Some(mut browser) = self.browser.take() {
            let _ = browser.close().await;
        }
        if let Some(handle) = self.handler_task.take() {
            handle.abort();
        }
        if let Some(dir) = self.profile_dir.take() {
            let _ = tokio::fs::remove_dir_all(&dir).await;
        }
        self.active_proxy_arg = None;
    }
}

struct HeadlessInner {
    slot: Mutex<BrowserSlot>,
    interactive_guard: Mutex<()>,
    tab_permits: Arc<Semaphore>,
    reaper_running: AtomicBool,
}

impl std::fmt::Debug for HeadlessInner {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("HeadlessInner").finish_non_exhaustive()
    }
}

impl Default for HeadlessBrowser {
    fn default() -> Self {
        Self::new()
    }
}

impl HeadlessBrowser {
    /// Creates a new lazily-started [`HeadlessBrowser`] controller.
    pub fn new() -> Self {
        Self {
            inner: Arc::new(HeadlessInner {
                slot: Mutex::new(BrowserSlot {
                    browser: None,
                    handler_task: None,
                    profile_dir: None,
                    active_proxy_arg: None,
                    last_used: tokio::time::Instant::now(),
                }),
                interactive_guard: Mutex::new(()),
                tab_permits: Arc::new(Semaphore::new(MAX_CONCURRENT_TABS)),
                reaper_running: AtomicBool::new(false),
            }),
        }
    }

    /// Renders `url` in a headless tab and returns rendered HTML (legacy compatibility wrapper).
    ///
    /// # Errors
    ///
    /// Returns [`ScrapeError`] on SSRF block, proxy error, challenge, or browser failure.
    pub async fn fetch_rendered(
        &self,
        url: &Url,
        http: &HttpClient,
    ) -> Result<FetchedPage, ScrapeError> {
        let out = self
            .extract(
                Tier3Request::new(url.clone(), Tier3Mode::XhrOrDom),
                http,
                Arc::new(crate::tier3::NullPageSink),
                CancellationToken::new(),
            )
            .await?;
        let response_bytes = out.rendered_html.len();
        Ok(FetchedPage {
            final_url: out.final_url,
            html: out.rendered_html,
            status: 200,
            content_type: Some("text/html".to_owned()),
            response_bytes,
        })
    }

    /// Opens a visible browser window so the user can manually pass a site verification challenge.
    ///
    /// # Errors
    ///
    /// Returns [`ScrapeError::Proxy`] or [`ScrapeError::Headless`].
    pub async fn open_manual_verification(
        &self,
        url: &Url,
        http: &HttpClient,
    ) -> Result<(), ScrapeError> {
        self.open_interactive_session(url, InteractiveSessionMode::ManualVerification, http)
            .await
    }

    /// Opens a visible browser window for manual verification or ordinary user account login and
    /// synchronizes authorized domain cookies into `http`.
    ///
    /// # Errors
    ///
    /// Returns [`ScrapeError::DisallowedHost`], [`ScrapeError::Proxy`], or [`ScrapeError::Headless`].
    pub async fn open_interactive_session(
        &self,
        url: &Url,
        mode: InteractiveSessionMode,
        http: &HttpClient,
    ) -> Result<(), ScrapeError> {
        validate_public_http_url(url)?;
        let proxy_args = http.chromium_proxy_args_for_url(url)?;
        let exe = find_browser_executable().ok_or_else(|| {
            ScrapeError::Headless("no compatible local browser executable found".to_owned())
        })?;
        let _auth_lock = self.inner.interactive_guard.lock().await;

        let mut builder = BrowserConfig::builder()
            .chrome_executable(exe)
            .with_head()
            .arg(format!("--user-agent={DEFAULT_USER_AGENT}"));
        let session_profile_dir = unique_temp_profile_dir("rtmaga-browser-session");
        builder = builder.user_data_dir(&session_profile_dir);
        if let Some((proxy_arg, resolver_arg)) = proxy_args {
            builder = builder.arg(proxy_arg);
            if let Some(res_arg) = resolver_arg {
                builder = builder.arg(res_arg);
            }
        }
        let config = builder
            .build()
            .map_err(|e| ScrapeError::Headless(format!("browser config error: {e}")))?;

        let (mut browser, mut handler) = Browser::launch(config).await.map_err(|e| {
            let _ = std::fs::remove_dir_all(&session_profile_dir);
            ScrapeError::Headless(format!("failed to launch visible browser: {e}"))
        })?;

        let handler_task = tokio::spawn(async move {
            while let Some(event) = handler.next().await {
                if event.is_err() {
                    break;
                }
            }
        });

        let page_res = browser
            .new_page(url.as_str())
            .await
            .map_err(|e| ScrapeError::Headless(format!("failed to open interactive tab: {e}")));
        let completed = match page_res {
            Ok(page) => poll_interactive_session(&page, url, mode, http).await,
            Err(err) => {
                let _ = browser.close().await;
                handler_task.abort();
                let _ = tokio::fs::remove_dir_all(&session_profile_dir).await;
                return Err(err);
            }
        };
        let _ = browser.close().await;
        handler_task.abort();
        let _ = tokio::fs::remove_dir_all(&session_profile_dir).await;

        if completed {
            info!(%url, ?mode, "interactive browser session completed and cookies synced");
            Ok(())
        } else {
            Err(ScrapeError::Headless(match mode {
                InteractiveSessionMode::ManualVerification => {
                    "manual verification timed out before challenge cleared".to_owned()
                }
                InteractiveSessionMode::UserAuthentication => {
                    "browser login window timed out before sign-in completed".to_owned()
                }
            }))
        }
    }

    async fn open_blank_tab(
        &self,
        proxy_args: Option<(String, Option<String>)>,
    ) -> Result<chromiumoxide::Page, ScrapeError> {
        let mut guard = self.inner.slot.lock().await;
        guard.last_used = tokio::time::Instant::now();
        let desired_proxy = proxy_args.as_ref().map(|(p, _)| p.clone());

        if guard.active_proxy_arg != desired_proxy
            && guard.browser.is_some()
            && self.inner.tab_permits.available_permits() + 1 >= MAX_CONCURRENT_TABS
        {
            debug!("proxy configuration changed; relaunching headless browser");
            guard.close_and_cleanup().await;
        }

        if let Some(browser) = guard.browser.as_ref() {
            match browser.new_page("about:blank").await {
                Ok(page) => return Ok(page),
                Err(err) => {
                    warn!(%err, "existing headless browser failed to open tab; relaunching");
                    guard.close_and_cleanup().await;
                }
            }
        }

        let (browser, handler_task, profile_dir) =
            Self::launch_headless_browser(proxy_args.as_ref()).await?;
        let page = match browser.new_page("about:blank").await {
            Ok(p) => p,
            Err(e) => {
                handler_task.abort();
                let _ = tokio::fs::remove_dir_all(&profile_dir).await;
                return Err(ScrapeError::Headless(format!("failed to open tab: {e}")));
            }
        };
        guard.browser = Some(browser);
        guard.handler_task = Some(handler_task);
        guard.profile_dir = Some(profile_dir);
        guard.active_proxy_arg = desired_proxy;
        guard.last_used = tokio::time::Instant::now();
        drop(guard);

        self.spawn_idle_reaper();
        Ok(page)
    }

    async fn launch_headless_browser(
        proxy_args: Option<&(String, Option<String>)>,
    ) -> Result<(Browser, tokio::task::JoinHandle<()>, PathBuf), ScrapeError> {
        let exe = find_browser_executable().ok_or_else(|| {
            ScrapeError::Headless("no compatible local browser executable found".to_owned())
        })?;
        debug!(
            ?exe,
            proxied = proxy_args.is_some(),
            "launching headless browser"
        );

        let profile_dir = unique_temp_profile_dir("rtmaga-headless");
        let mut builder = BrowserConfig::builder()
            .chrome_executable(exe)
            .user_data_dir(&profile_dir)
            .arg(format!("--user-agent={DEFAULT_USER_AGENT}"))
            .arg("--disable-gpu")
            .arg("--no-first-run")
            .arg("--window-size=1080,1920");
        if let Some((proxy_arg, resolver_arg)) = proxy_args {
            builder = builder
                .arg(proxy_arg.as_str())
                .arg("--proxy-bypass-list=127.0.0.1;localhost");
            if let Some(res_arg) = resolver_arg {
                builder = builder.arg(res_arg.as_str());
            }
        }
        let config = builder
            .build()
            .map_err(|e| ScrapeError::Headless(format!("browser config error: {e}")))?;

        let (browser, mut handler) = Browser::launch(config).await.map_err(|e| {
            let _ = std::fs::remove_dir_all(&profile_dir);
            ScrapeError::Headless(format!("failed to launch browser: {e}"))
        })?;

        let handler_task = tokio::spawn(async move {
            while let Some(event) = handler.next().await {
                if let Err(err) = event {
                    warn!(%err, "headless browser event loop ended");
                    break;
                }
            }
        });

        Ok((browser, handler_task, profile_dir))
    }

    fn spawn_idle_reaper(&self) {
        if self
            .inner
            .reaper_running
            .compare_exchange(false, true, Ordering::AcqRel, Ordering::Acquire)
            .is_err()
        {
            return;
        }
        let inner = Arc::clone(&self.inner);
        tokio::spawn(async move {
            loop {
                tokio::time::sleep(Duration::from_secs(60)).await;
                let mut guard = inner.slot.lock().await;
                if guard.browser.is_none() {
                    break;
                }
                let idle = guard.last_used.elapsed() >= IDLE_SHUTDOWN_AFTER;
                let no_active_tabs = inner.tab_permits.available_permits() == MAX_CONCURRENT_TABS;
                if idle && no_active_tabs {
                    debug!("shutting down idle headless browser");
                    guard.close_and_cleanup().await;
                    break;
                }
            }
            inner.reaper_running.store(false, Ordering::Release);
        });
    }
}

#[async_trait]
impl Tier3BrowserBackend for HeadlessBrowser {
    fn is_available(&self) -> bool {
        find_browser_executable().is_some()
    }

    async fn extract(
        &self,
        req: Tier3Request,
        http: &HttpClient,
        sink: Arc<dyn Tier3PageSink>,
        cancel: CancellationToken,
    ) -> Result<Tier3Output, ScrapeError> {
        if cancel.is_cancelled() {
            return Err(ScrapeError::Cancelled);
        }
        validate_public_http_url(&req.url)?;
        let proxy_args = http.chromium_proxy_args_for_url(&req.url)?;
        let desired_proxy = proxy_args.as_ref().map(|(p, _)| p.clone());
        let needs_exclusive_switch = {
            let guard = self.inner.slot.lock().await;
            guard.browser.is_some() && guard.active_proxy_arg != desired_proxy
        };
        let _permit = if needs_exclusive_switch {
            let total = u32::try_from(MAX_CONCURRENT_TABS).unwrap_or(2);
            let Ok(all_permits) = Arc::clone(&self.inner.tab_permits)
                .acquire_many_owned(total)
                .await
            else {
                return Err(ScrapeError::Headless("tab semaphore closed".to_owned()));
            };
            if cancel.is_cancelled() {
                return Err(ScrapeError::Cancelled);
            }
            {
                let mut guard = self.inner.slot.lock().await;
                if guard.browser.is_some() && guard.active_proxy_arg != desired_proxy {
                    debug!(
                        "proxy configuration changed; draining active tabs and relaunching headless browser"
                    );
                    guard.close_and_cleanup().await;
                }
            }
            let Some(mut remaining) = Some(all_permits) else {
                return Err(ScrapeError::Headless("tab semaphore closed".to_owned()));
            };
            remaining
                .split(1)
                .ok_or_else(|| ScrapeError::Headless("tab semaphore split failed".to_owned()))?
        } else {
            let Ok(p) = Arc::clone(&self.inner.tab_permits).acquire_owned().await else {
                return Err(ScrapeError::Headless("tab semaphore closed".to_owned()));
            };
            p
        };
        if cancel.is_cancelled() {
            return Err(ScrapeError::Cancelled);
        }

        let page = self.open_blank_tab(proxy_args).await?;
        let budget = req.timeout.min(TIER3_EXTRACT_TIMEOUT);
        let extract_fut = execute_cdp_session(&page, &req, http, sink, cancel.clone());

        let result = tokio::select! {
            biased;
            () = cancel.cancelled() => Err(ScrapeError::Cancelled),
            timed = tokio::time::timeout(budget, extract_fut) => {
                match timed {
                    Ok(res) => res,
                    Err(_) => Err(ScrapeError::Timeout {
                        url: req.url.clone(),
                        timeout_secs: budget.as_secs(),
                    }),
                }
            }
        };

        let _ = page.close().await;
        result
    }

    async fn open_interactive(
        &self,
        url: &Url,
        mode: InteractiveSessionMode,
        http: &HttpClient,
    ) -> Result<(), ScrapeError> {
        self.open_interactive_session(url, mode, http).await
    }

    async fn shutdown(&self) {
        let mut guard = self.inner.slot.lock().await;
        guard.close_and_cleanup().await;
    }
}

#[derive(Debug, Deserialize)]
struct RawJsXhrEntry {
    url: String,
    method: String,
    status: u16,
    #[serde(default)]
    headers: BTreeMap<String, String>,
    body: String,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct CanvasProbeResult {
    count: usize,
    selector: Option<String>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct CanvasStepOutcome {
    status: String,
    #[serde(default)]
    clip_x: f64,
    #[serde(default)]
    clip_y: f64,
    #[serde(default)]
    clip_w: f64,
    #[serde(default)]
    clip_h: f64,
}

struct CdpSessionCleanupGuard {
    blocker_task: Option<tokio::task::JoinHandle<()>>,
    sink_shutdown_tx: Option<oneshot::Sender<()>>,
    sink_task: Option<tokio::task::JoinHandle<()>>,
}

impl CdpSessionCleanupGuard {
    async fn finish(mut self) {
        if let Some(h) = self.blocker_task.take() {
            h.abort();
        }
        if let Some(tx) = self.sink_shutdown_tx.take() {
            let _ = tx.send(());
        }
        if let Some(task) = self.sink_task.take() {
            let _ = tokio::time::timeout(Duration::from_secs(1), task).await;
        }
    }
}

impl Drop for CdpSessionCleanupGuard {
    fn drop(&mut self) {
        if let Some(h) = self.blocker_task.take() {
            h.abort();
        }
        if let Some(tx) = self.sink_shutdown_tx.take() {
            let _ = tx.send(());
        }
        if let Some(task) = self.sink_task.take() {
            task.abort();
        }
    }
}

async fn apply_request_headers_and_cookies(
    page: &chromiumoxide::Page,
    req: &Tier3Request,
    http: &HttpClient,
) {
    let mut header_map = serde_json::Map::new();
    for (k, v) in sanitize_safe_headers(&req.headers) {
        header_map.insert(k, serde_json::Value::String(v));
    }
    if let Some(ref referer) = req.referer {
        header_map
            .entry("Referer".to_owned())
            .or_insert_with(|| serde_json::Value::String(referer.as_str().to_owned()));
    }
    if !header_map.is_empty() {
        let _ = page
            .execute(SetExtraHttpHeadersParams::new(Headers::new(
                serde_json::Value::Object(header_map),
            )))
            .await;
    }

    if let Some(cookie_hdr) = http.cookie_header_for(&req.url) {
        let mut cookies = Vec::new();
        for part in cookie_hdr.split(';') {
            if let Some((name, val)) = part.trim().split_once('=') {
                let n = name.trim();
                if n.is_empty() {
                    continue;
                }
                if let Ok(param) = CookieParam::builder()
                    .name(n)
                    .value(val.trim())
                    .url(req.url.as_str())
                    .build()
                {
                    cookies.push(param);
                }
            }
        }
        if !cookies.is_empty() {
            let _ = page.execute(SetCookiesParams::new(cookies)).await;
        }
    }
}

fn has_chapter_images_xhr(captured: &[CapturedXhrJson], page_url: &Url) -> bool {
    captured.iter().any(|item| {
        serde_json::from_str::<serde_json::Value>(&item.body)
            .ok()
            .and_then(|val| discover_images_in_json(&val, page_url, &item.url, None, None))
            .is_some()
    })
}

fn has_manga_chapters_xhr(captured: &[CapturedXhrJson], page_url: &Url) -> bool {
    captured.iter().any(|item| {
        serde_json::from_str::<serde_json::Value>(&item.body)
            .ok()
            .and_then(|val| extract_chapters_from_json_value(&val, page_url, None))
            .is_some()
    })
}

#[expect(
    clippy::too_many_lines,
    reason = "orchestrates CDP fetch blocker, XHR capture, canvas streaming, and teardown"
)]
async fn execute_cdp_session(
    page: &chromiumoxide::Page,
    req: &Tier3Request,
    http: &HttpClient,
    sink: Arc<dyn Tier3PageSink>,
    cancel: CancellationToken,
) -> Result<Tier3Output, ScrapeError> {
    let page_origin = req
        .url
        .host_str()
        .map(|h| format!("{}://{}", req.url.scheme(), h.to_ascii_lowercase()))
        .unwrap_or_default();

    // Start ephemeral authenticated loopback PUT sink for zero-base64 WebP canvas streaming.
    let (sink_port, sink_token, streamed_counter, sink_shutdown_tx, sink_task) =
        spawn_loopback_webp_sink(Arc::clone(&sink), cancel.clone()).await?;
    let sink_prefix = format!("http://127.0.0.1:{sink_port}/sink/");
    let mut cleanup = CdpSessionCleanupGuard {
        blocker_task: None,
        sink_shutdown_tx: Some(sink_shutdown_tx),
        sink_task: Some(sink_task),
    };

    // Inject learned headers, Referer, and authorized HttpClient cookies before navigating.
    apply_request_headers_and_cookies(page, req, http).await;

    // Inject lightweight fetch/XHR JSON hook BEFORE navigating so early API calls are captured.
    let _ = page
        .execute(AddScriptToEvaluateOnNewDocumentParams::new(
            TIER3_XHR_HOOK_JS,
        ))
        .await;
    let _ = page.execute(SetBypassCspParams::new(true)).await;

    // Enable CDP Fetch interception to abort ads, fonts, video, third-party CSS, and SSRF targets.
    cleanup.blocker_task =
        Some(spawn_cdp_resource_blocker(page, page_origin, sink_prefix.clone()).await);

    let nav_res = page.goto(req.url.as_str()).await;
    if let Err(err) = nav_res {
        cleanup.finish().await;
        return Err(ScrapeError::Headless(format!("navigation failed: {err}")));
    }

    wait_for_dynamic_dom(page).await;

    let final_url = page
        .url()
        .await
        .ok()
        .flatten()
        .and_then(|s| Url::parse(&s).ok())
        .unwrap_or_else(|| req.url.clone());
    validate_public_http_url(&final_url)?;

    copy_page_cookies(page, &final_url, http).await;

    // Harvest captured JSON XHR/Fetch payloads early so API-driven SPAs can exit without scrolling/canvas work.
    let mut captured_xhr = collect_js_xhr_log(page).await;

    // Check if reader canvases dominate the page.
    let canvas_probe = probe_reader_canvases(page, req.canvas_selector.as_deref()).await;
    let mut canvas_pages_streamed = 0_usize;
    let mut partial = false;
    let mut canvas_selector_detected = canvas_probe.selector.clone();

    if canvas_probe.count >= 1 && !has_chapter_images_xhr(&captured_xhr, &final_url) {
        let (streamed, hit_deadline) = run_sliding_window_canvas_extraction(
            page,
            canvas_probe.count,
            canvas_probe.selector.as_deref(),
            &sink_prefix,
            &sink_token,
            Arc::clone(&sink),
            &streamed_counter,
            &cancel,
        )
        .await?;
        canvas_pages_streamed = streamed;
        partial = hit_deadline;
        if canvas_pages_streamed > 0 {
            let final_xhr = collect_js_xhr_log(page).await;
            if final_xhr.len() > captured_xhr.len() {
                captured_xhr = final_xhr;
            }
            let nav_html = page.content().await.unwrap_or_default();
            cleanup.finish().await;
            return Ok(Tier3Output {
                final_url,
                rendered_html: nav_html,
                captured_xhr,
                canvas_pages_streamed,
                partial,
                canvas_selector_detected,
            });
        }
    }

    // Standard SPA / lazy-DOM scroll and rendered HTML snapshot.
    if !(has_chapter_images_xhr(&captured_xhr, &final_url)
        || has_manga_chapters_xhr(&captured_xhr, &final_url))
    {
        scroll_for_lazy_dom(page).await;
        tokio::time::sleep(RENDER_SETTLE_DELAY).await;
        let post_scroll_xhr = collect_js_xhr_log(page).await;
        if post_scroll_xhr.len() > captured_xhr.len() {
            captured_xhr = post_scroll_xhr;
        }
        // Re-check canvases that mounted lazily during scrolling.
        if canvas_pages_streamed == 0 {
            let post_probe = probe_reader_canvases(page, req.canvas_selector.as_deref()).await;
            if post_probe.count >= 1 && !has_chapter_images_xhr(&captured_xhr, &final_url) {
                canvas_selector_detected.clone_from(&post_probe.selector);
                let (streamed, hit_deadline) = run_sliding_window_canvas_extraction(
                    page,
                    post_probe.count,
                    post_probe.selector.as_deref(),
                    &sink_prefix,
                    &sink_token,
                    Arc::clone(&sink),
                    &streamed_counter,
                    &cancel,
                )
                .await?;
                canvas_pages_streamed = streamed;
                partial = hit_deadline;
            }
        }
    }

    copy_page_cookies(page, &final_url, http).await;
    let html = page
        .content()
        .await
        .map_err(|e| ScrapeError::Headless(format!("failed to read rendered HTML: {e}")))?;

    cleanup.finish().await;

    if looks_like_rendered_challenge(&html) && canvas_pages_streamed == 0 {
        let host = final_url.host_str().unwrap_or("unknown").to_owned();
        return Err(ScrapeError::Blocked {
            host,
            url: final_url,
        });
    }

    Ok(Tier3Output {
        final_url,
        rendered_html: html,
        captured_xhr,
        canvas_pages_streamed,
        partial,
        canvas_selector_detected,
    })
}

async fn spawn_cdp_resource_blocker(
    page: &chromiumoxide::Page,
    page_origin: String,
    allowed_sink_prefix: String,
) -> tokio::task::JoinHandle<()> {
    // Subscribe BEFORE `Fetch.enable` so the initial navigation `EventRequestPaused` is never missed.
    let Ok(mut stream) = page.event_listener::<EventRequestPaused>().await else {
        return tokio::spawn(async {});
    };

    let pattern = RequestPattern {
        url_pattern: Some("*".to_owned()),
        ..Default::default()
    };
    let enable = FetchEnableParams::builder().pattern(pattern).build();
    let _ = page.execute(enable).await;

    let page_clone = page.clone();
    tokio::spawn(async move {
        while let Some(ev) = stream.next().await {
            let url_str = ev.request.url.as_str();
            let req_id = ev.request_id.clone();
            if url_str.starts_with(&allowed_sink_prefix) {
                let _ = page_clone.execute(ContinueRequestParams::new(req_id)).await;
                continue;
            }
            let rtype = ev.resource_type.as_ref();
            if should_abort_tier3_resource(url_str, rtype, &page_origin) {
                let _ = page_clone
                    .execute(FailRequestParams::new(req_id, ErrorReason::BlockedByClient))
                    .await;
            } else {
                let _ = page_clone.execute(ContinueRequestParams::new(req_id)).await;
            }
        }
    })
}

async fn spawn_loopback_webp_sink(
    sink: Arc<dyn Tier3PageSink>,
    cancel: CancellationToken,
) -> Result<
    (
        u16,
        String,
        Arc<AtomicUsize>,
        oneshot::Sender<()>,
        tokio::task::JoinHandle<()>,
    ),
    ScrapeError,
> {
    let listener = TcpListener::bind("127.0.0.1:0")
        .await
        .map_err(|e| ScrapeError::Headless(format!("failed to bind loopback sink: {e}")))?;
    let port = listener
        .local_addr()
        .map_err(|e| ScrapeError::Headless(format!("loopback sink addr error: {e}")))?
        .port();
    let token = generate_session_token();
    let expected_token = token.clone();
    let count = Arc::new(AtomicUsize::new(0));
    let count_ref = Arc::clone(&count);
    let (shutdown_tx, mut shutdown_rx) = oneshot::channel::<()>();

    let task = tokio::spawn(async move {
        loop {
            let accepted = tokio::select! {
                biased;
                _ = &mut shutdown_rx => break,
                () = cancel.cancelled() => break,
                res = listener.accept() => res,
            };
            let Ok((mut stream, _)) = accepted else {
                break;
            };
            let tok = expected_token.clone();
            let sink_clone = Arc::clone(&sink);
            let counter = Arc::clone(&count_ref);
            tokio::spawn(async move {
                let status_line =
                    handle_sink_connection(&mut stream, &tok, &sink_clone, &counter).await;
                let resp = format!(
                    "HTTP/1.1 {status_line}\r\nAccess-Control-Allow-Origin: *\r\nAccess-Control-Allow-Methods: PUT, OPTIONS\r\nAccess-Control-Allow-Headers: X-RtMaga-Token, Content-Type\r\nAccess-Control-Allow-Private-Network: true\r\nContent-Length: 0\r\nConnection: close\r\n\r\n"
                );
                let _ = stream.write_all(resp.as_bytes()).await;
            });
        }
    });

    Ok((port, token, count, shutdown_tx, task))
}

async fn handle_sink_connection(
    stream: &mut tokio::net::TcpStream,
    expected_token: &str,
    sink: &Arc<dyn Tier3PageSink>,
    counter: &Arc<AtomicUsize>,
) -> &'static str {
    let mut header_buf = Vec::with_capacity(1024);
    let mut chunk = [0_u8; 1024];
    let header_end = loop {
        let Ok(n) = stream.read(&mut chunk).await else {
            return "400 Bad Request";
        };
        if n == 0 {
            return "400 Bad Request";
        }
        header_buf.extend_from_slice(&chunk[..n]);
        if let Some(pos) = header_buf.windows(4).position(|w| w == b"\r\n\r\n") {
            break pos;
        }
        if header_buf.len() > 8192 {
            return "431 Request Header Fields Too Large";
        }
    };

    let header_str = String::from_utf8_lossy(&header_buf[..header_end]);
    let mut lines = header_str.lines();
    let Some(req_line) = lines.next() else {
        return "400 Bad Request";
    };
    let mut parts = req_line.split_whitespace();
    let method = parts.next().unwrap_or("");
    let path = parts.next().unwrap_or("");
    if method.eq_ignore_ascii_case("OPTIONS") {
        return "204 No Content";
    }
    if !method.eq_ignore_ascii_case("PUT") {
        return "405 Method Not Allowed";
    }

    let mut content_length: usize = 0;
    let mut auth_ok = false;
    for line in lines {
        if let Some((k, v)) = line.split_once(':') {
            let key = k.trim();
            let val = v.trim();
            if key.eq_ignore_ascii_case("content-length") {
                content_length = val.parse::<usize>().unwrap_or(0);
            } else if key.eq_ignore_ascii_case("x-rtmaga-token") {
                auth_ok = constant_time_eq(val.as_bytes(), expected_token.as_bytes());
            }
        }
    }
    if !auth_ok {
        return "403 Forbidden";
    }
    if content_length == 0 || content_length > MAX_CANVAS_PAGE_BYTES {
        return "413 Payload Too Large";
    }

    // Parse `/sink/<page_idx>/<total_hint>`
    let segs: Vec<&str> = path.trim_start_matches('/').split('/').collect();
    if segs.len() < 2 || segs[0] != "sink" {
        return "404 Not Found";
    }
    let Ok(page_index) = segs[1].parse::<usize>() else {
        return "400 Bad Request";
    };
    let total_hint = segs
        .get(2)
        .and_then(|s| s.parse::<usize>().ok())
        .filter(|n| *n > 0);

    let mut body = Vec::with_capacity(content_length);
    let already_read = &header_buf[(header_end + 4)..];
    body.extend_from_slice(already_read);
    while body.len() < content_length {
        let remaining = content_length - body.len();
        let to_read = remaining.min(64 * 1024);
        let mut buf = vec![0_u8; to_read];
        let Ok(n) = stream.read(&mut buf).await else {
            return "400 Bad Request";
        };
        if n == 0 {
            return "400 Bad Request";
        }
        body.extend_from_slice(&buf[..n]);
    }
    body.truncate(content_length);

    let Ok(info) = inspect_image_bytes(&body) else {
        return "415 Unsupported Media Type";
    };
    let page = StreamedCanvasPage {
        page_index,
        total_hint,
        webp_bytes: Bytes::from(body),
        mime_type: info.format.mime_type().to_owned(),
    };
    if sink.on_canvas_page(page).await.is_ok() {
        counter.fetch_add(1, Ordering::AcqRel);
        "200 OK"
    } else {
        "500 Internal Server Error"
    }
}

fn constant_time_eq(a: &[u8], b: &[u8]) -> bool {
    if a.len() != b.len() {
        return false;
    }
    let mut diff = 0_u8;
    for (&x, &y) in a.iter().zip(b.iter()) {
        diff |= x ^ y;
    }
    diff == 0
}

async fn collect_js_xhr_log(page: &chromiumoxide::Page) -> Vec<CapturedXhrJson> {
    let Ok(eval) = page
        .evaluate("(() => JSON.stringify(window.__rtmagaXhrLog || []))()")
        .await
    else {
        return Vec::new();
    };
    let Ok(raw_json) = eval.into_value::<String>() else {
        return Vec::new();
    };
    let Ok(entries) = serde_json::from_str::<Vec<RawJsXhrEntry>>(&raw_json) else {
        return Vec::new();
    };
    entries
        .into_iter()
        .filter_map(|e| {
            let url = Url::parse(&e.url).ok()?;
            validate_public_http_url(&url).ok()?;
            Some(CapturedXhrJson {
                url,
                method: e.method,
                status: e.status,
                headers: sanitize_safe_headers(&e.headers),
                body: e.body,
            })
        })
        .collect()
}

async fn probe_reader_canvases(
    page: &chromiumoxide::Page,
    hint_selector: Option<&str>,
) -> CanvasProbeResult {
    let hint_json =
        serde_json::to_string(&hint_selector.unwrap_or("")).unwrap_or_else(|_| "\"\"".to_owned());
    let script = format!(
        r"(() => {{
          const hint = {hint_json};
          const pick = (sel) => Array.from(document.querySelectorAll(sel)).filter((c) => {{
            const r = c.getBoundingClientRect();
            const w = Math.max(c.width || 0, r.width || 0);
            const h = Math.max(c.height || 0, r.height || 0);
            return w >= 200 && h >= 200;
          }});
          let list = hint ? pick(hint) : [];
          let usedSel = hint && list.length > 0 ? hint : null;
          if (list.length === 0) {{
            list = pick('canvas');
            if (list.length > 0) usedSel = 'canvas';
          }}
          return JSON.stringify({{ count: list.length, selector: usedSel }});
        }})()"
    );
    let Ok(eval) = page.evaluate(script).await else {
        return CanvasProbeResult {
            count: 0,
            selector: None,
        };
    };
    eval.into_value::<String>()
        .ok()
        .and_then(|s| serde_json::from_str::<CanvasProbeResult>(&s).ok())
        .unwrap_or(CanvasProbeResult {
            count: 0,
            selector: None,
        })
}

/// Sliding-window sequential canvas extraction (1–2 pages per batch), using
/// `canvas.toBlob('image/webp', 0.92)` streamed to the authenticated loopback PUT sink
/// (never `canvas.toDataURL`), with clipped CDP screenshot fallback for tainted canvases.
#[expect(
    clippy::too_many_arguments,
    reason = "coordinates per-page sliding window, loopback WebP sink, tainted fallback, and deadline"
)]
async fn run_sliding_window_canvas_extraction(
    page: &chromiumoxide::Page,
    total_canvases: usize,
    selector: Option<&str>,
    sink_prefix: &str,
    sink_token: &str,
    sink: Arc<dyn Tier3PageSink>,
    streamed_counter: &Arc<AtomicUsize>,
    cancel: &CancellationToken,
) -> Result<(usize, bool), ScrapeError> {
    let sel = selector.unwrap_or("canvas");
    let sel_json = serde_json::to_string(sel).unwrap_or_else(|_| "\"canvas\"".to_owned());
    let sink_prefix_json = serde_json::to_string(sink_prefix).unwrap_or_else(|_| "\"\"".to_owned());
    let token_json = serde_json::to_string(sink_token).unwrap_or_else(|_| "\"\"".to_owned());
    let deadline = tokio::time::Instant::now() + Duration::from_secs(44);
    let max_pages = total_canvases.min(250);
    let mut partial = false;

    for idx in 0..max_pages {
        if cancel.is_cancelled() {
            return Err(ScrapeError::Cancelled);
        }
        if tokio::time::Instant::now() >= deadline {
            partial = true;
            break;
        }
        let emitted_idx = streamed_counter.load(Ordering::Acquire);

        // Scroll single target canvas into view, wait up to 2.5s for paint, encode via toBlob('image/webp', 0.92),
        // PUT raw Blob straight to loopback sink using contiguous emitted_idx, and free Blob immediately.
        let step_js = format!(
            r"(async () => {{
              const canvases = Array.from(document.querySelectorAll({sel_json})).filter((c) => {{
                const r = c.getBoundingClientRect();
                return Math.max(c.width || 0, r.width || 0) >= 200 && Math.max(c.height || 0, r.height || 0) >= 200;
              }});
              const c = canvases[{idx}];
              if (!c) return JSON.stringify({{ status: 'missing' }});
              c.scrollIntoView({{ block: 'center', behavior: 'instant' }});
              for (let tries = 0; tries < 20; tries++) {{
                await new Promise((r) => setTimeout(r, 120));
                if ((c.width || 0) >= 200 && (c.height || 0) >= 200) break;
              }}
              try {{
                let blob = await new Promise((resolve, reject) => {{
                  try {{
                    c.toBlob((b) => resolve(b), 'image/webp', 0.92);
                  }} catch (err) {{
                    reject(err);
                  }}
                }});
                if (!blob || blob.size < 64) {{
                  const rect = c.getBoundingClientRect();
                  return JSON.stringify({{ status: 'tainted', clipX: rect.left + window.scrollX, clipY: rect.top + window.scrollY, clipW: rect.width, clipH: rect.height }});
                }}
                const resp = await fetch({sink_prefix_json} + '{emitted_idx}/{max_pages}', {{
                  method: 'PUT',
                  headers: {{ 'X-RtMaga-Token': {token_json}, 'Content-Type': 'image/webp' }},
                  body: blob
                }});
                blob = null;
                return JSON.stringify({{ status: resp.ok ? 'ok' : 'sink_err' }});
              }} catch (err) {{
                const rect = c.getBoundingClientRect();
                return JSON.stringify({{ status: 'tainted', clipX: rect.left + window.scrollX, clipY: rect.top + window.scrollY, clipW: rect.width, clipH: rect.height }});
              }}
            }})()"
        );

        let Ok(eval) = page.evaluate(step_js).await else {
            continue;
        };
        let Ok(raw) = eval.into_value::<String>() else {
            continue;
        };
        let Ok(outcome) = serde_json::from_str::<CanvasStepOutcome>(&raw) else {
            continue;
        };

        if outcome.status == "tainted" && outcome.clip_w >= 100.0 && outcome.clip_h >= 100.0 {
            let shot_params = CaptureScreenshotParams::builder()
                .format(CaptureScreenshotFormat::Webp)
                .quality(92)
                .clip(Viewport {
                    x: outcome.clip_x.max(0.0),
                    y: outcome.clip_y.max(0.0),
                    width: outcome.clip_w.min(4096.0),
                    height: outcome.clip_h.min(8192.0),
                    scale: 1.0,
                })
                .build();
            if let Ok(bytes) = page.screenshot(shot_params).await
                && let Ok(info) = inspect_image_bytes(&bytes)
            {
                let streamed_page = StreamedCanvasPage {
                    page_index: emitted_idx,
                    total_hint: Some(max_pages),
                    webp_bytes: Bytes::from(bytes),
                    mime_type: info.format.mime_type().to_owned(),
                };
                if sink.on_canvas_page(streamed_page).await.is_ok() {
                    streamed_counter.fetch_add(1, Ordering::AcqRel);
                }
            }
        }
    }

    Ok((streamed_counter.load(Ordering::Acquire), partial))
}

async fn scroll_for_lazy_dom(page: &chromiumoxide::Page) {
    let scroll_script = r"
        (async () => {
            const step = Math.max(window.innerHeight || 800, 600);
            const maxScroll = 240000;
            const maxSteps = 140;
            const readHeight = () => Math.max(
                document.body ? document.body.scrollHeight : 0,
                document.documentElement ? document.documentElement.scrollHeight : 0
            );
            let y = 0;
            let steps = 0;
            let stableAtBottom = 0;
            while (steps < maxSteps) {
                const limit = Math.min(readHeight(), maxScroll);
                window.scrollTo(0, y);
                window.dispatchEvent(new Event('scroll'));
                await new Promise(r => setTimeout(r, 55));
                steps += 1;
                const afterLimit = Math.min(readHeight(), maxScroll);
                if (y >= afterLimit) {
                    stableAtBottom += 1;
                    if (stableAtBottom >= 2) break;
                    await new Promise(r => setTimeout(r, 120));
                } else {
                    stableAtBottom = 0;
                    y = Math.min(y + step, afterLimit);
                }
            }
            window.scrollTo(0, 0);
        })()
    ";
    let _ = page.evaluate(scroll_script).await;
}

async fn poll_interactive_session(
    page: &chromiumoxide::Page,
    initial_url: &Url,
    mode: InteractiveSessionMode,
    http: &HttpClient,
) -> bool {
    match mode {
        InteractiveSessionMode::ManualVerification => {
            let deadline = tokio::time::Instant::now() + MANUAL_VERIFY_TIMEOUT;
            while tokio::time::Instant::now() < deadline {
                tokio::time::sleep(Duration::from_secs(2)).await;
                let Ok(html) = page.content().await else {
                    continue;
                };
                if !looks_like_rendered_challenge(&html) {
                    let sync_url = page
                        .url()
                        .await
                        .ok()
                        .flatten()
                        .and_then(|s| Url::parse(&s).ok())
                        .filter(|u| validate_public_http_url(u).is_ok())
                        .unwrap_or_else(|| initial_url.clone());
                    copy_page_cookies(page, &sync_url, http).await;
                    return true;
                }
            }
            false
        }
        InteractiveSessionMode::UserAuthentication => {
            poll_user_login(page, initial_url, http).await
        }
    }
}

async fn poll_user_login(page: &chromiumoxide::Page, initial_url: &Url, http: &HttpClient) -> bool {
    let deadline = tokio::time::Instant::now() + USER_LOGIN_TIMEOUT;
    let mut baseline_cookies: Option<usize> = None;
    let mut saw_login_stage = is_login_like_url(initial_url);
    let mut last_observed: Vec<(String, String, String, String)> = Vec::new();
    let mut sync_url = initial_url.clone();

    while tokio::time::Instant::now() < deadline {
        tokio::time::sleep(Duration::from_secs(2)).await;
        let Ok(cookies) = page.get_cookies().await else {
            if let Some(base) = baseline_cookies
                && last_observed.len() > base
            {
                apply_captured_cookies(&last_observed, &sync_url, http);
                return true;
            }
            break;
        };
        let base = *baseline_cookies.get_or_insert(cookies.len());
        last_observed = cookies
            .iter()
            .map(|c| {
                (
                    c.name.clone(),
                    c.value.clone(),
                    c.domain.clone(),
                    c.path.clone(),
                )
            })
            .collect();
        if let Some(u) = page
            .url()
            .await
            .ok()
            .flatten()
            .and_then(|s| Url::parse(&s).ok())
            .filter(|u| validate_public_http_url(u).is_ok())
        {
            sync_url = u;
        }
        if is_login_like_url(&sync_url) {
            saw_login_stage = true;
        }
        let Ok(html) = page.content().await else {
            if last_observed.len() > base {
                apply_captured_cookies(&last_observed, &sync_url, http);
                return true;
            }
            break;
        };
        let lower = html.to_ascii_lowercase();
        let has_pw = lower.contains("type=\"password\"") || lower.contains("type='password'");
        if has_pw {
            saw_login_stage = true;
        }
        let off_login =
            !has_pw && !is_login_like_url(&sync_url) && !looks_like_rendered_challenge(&html);
        if off_login && (saw_login_stage || last_observed.len() > base) {
            tokio::time::sleep(Duration::from_millis(1_200)).await;
            copy_page_cookies(page, &sync_url, http).await;
            return true;
        }
    }
    false
}

fn is_login_like_url(url: &Url) -> bool {
    let lower = url.path().to_ascii_lowercase();
    lower.contains("/login")
        || lower.contains("/signin")
        || lower.contains("/sign-in")
        || lower.contains("/dang-nhap")
        || lower.contains("/auth")
}

async fn wait_for_dynamic_dom(page: &chromiumoxide::Page) {
    let ready_expr = r#"
        (() => {
            if (document.readyState !== 'complete') return false;
            if (Array.isArray(window.__rtmagaXhrLog) && window.__rtmagaXhrLog.some((e) =>
                e && typeof e.body === 'string' &&
                (/\.(webp|jpe?g|png|gif|avif)/i.test(e.body) || /"chapters"\s*:|"pages"\s*:/i.test(e.body))
            )) return true;
            if (document.getElementById('__NEXT_DATA__')) return true;
            if (document.querySelectorAll('canvas').length >= 1) return true;
            if (document.querySelectorAll('img').length >= 3) return true;
            return false;
        })()
    "#;
    for attempt in 0..12 {
        if let Ok(eval) = page.evaluate(ready_expr).await
            && eval.into_value::<bool>().ok() == Some(true)
        {
            break;
        }
        if attempt < 11 {
            tokio::time::sleep(Duration::from_millis(250)).await;
        }
    }
}

async fn copy_page_cookies(page: &chromiumoxide::Page, url: &Url, http: &HttpClient) {
    if let Ok(cookies) = page.get_cookies().await {
        let captured: Vec<(String, String, String, String)> = cookies
            .into_iter()
            .map(|c| (c.name, c.value, c.domain, c.path))
            .collect();
        apply_captured_cookies(&captured, url, http);
    }
}

fn apply_captured_cookies(
    cookies: &[(String, String, String, String)],
    url: &Url,
    http: &HttpClient,
) {
    for (name, value, domain, path) in cookies {
        let clean_path = if path.is_empty() { "/" } else { path.as_str() };
        let header = if domain.trim().is_empty() {
            format!("{name}={value}; Path={clean_path}")
        } else {
            let clean_domain = domain.trim().trim_start_matches('.');
            format!("{name}={value}; Domain={clean_domain}; Path={clean_path}")
        };
        http.add_cookie(&header, url);
    }
}

fn looks_like_rendered_challenge(html: &str) -> bool {
    let lower = html.to_ascii_lowercase();
    lower.contains("cf-browser-verification")
        || lower.contains("cf_chl_opt")
        || lower.contains("just a moment...")
        || lower.contains("verify you are human")
}

/// Locates a locally installed Chromium-based browser executable on the host system.
pub fn find_browser_executable() -> Option<PathBuf> {
    let candidates = [
        r"C:\Program Files (x86)\Microsoft\Edge\Application\msedge.exe",
        r"C:\Program Files\Microsoft\Edge\Application\msedge.exe",
        r"C:\Program Files\Google\Chrome\Application\chrome.exe",
        r"C:\Program Files (x86)\Google\Chrome\Application\chrome.exe",
        "/usr/bin/google-chrome",
        "/usr/bin/chromium",
        "/usr/bin/microsoft-edge",
    ];
    candidates.iter().map(PathBuf::from).find(|p| p.is_file())
}
