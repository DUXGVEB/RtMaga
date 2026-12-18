//! Android Tier 3 ephemeral offscreen `WebView` adapter implementing [`mangacore::Tier3BrowserBackend`].
//!
//! Invokes `com.rtmaga.reader.OffscreenWebViewPlugin` strictly on Android (`target_os = "android"`),
//! polling session events on a blocking thread, ingesting staged binary WebP canvas files straight
//! into [`mangacore::Tier3PageSink`], syncing cookies into [`mangacore::HttpClient`], and deleting
//! staging temp directories unconditionally on exit.

mod imp {
    use std::collections::BTreeMap;
    use std::path::PathBuf;
    use std::sync::Arc;
    use std::sync::atomic::{AtomicU64, Ordering};
    use std::time::Duration;

    use async_trait::async_trait;
    use bytes::Bytes;
    use mangacore::{
        CancellationToken, CapturedXhrJson, HttpClient, InteractiveSessionMode, ScrapeError,
        StreamedCanvasPage, TIER3_EXTRACT_TIMEOUT, Tier3BrowserBackend, Tier3Mode, Tier3Output,
        Tier3PageSink, Tier3Request, inspect_image_bytes, sanitize_safe_headers,
    };
    use serde::Deserialize;
    use tauri::plugin::{Builder as PluginBuilder, PluginHandle, TauriPlugin};
    use tauri::{AppHandle, Manager, Runtime};
    use tokio::sync::Mutex;
    use url::Url;

    static SESSION_NONCE: AtomicU64 = AtomicU64::new(1);

    struct OffscreenWebViewState<R: Runtime>(PluginHandle<R>);

    /// Registers `OffscreenWebViewPlugin` with the Tauri Android runtime.
    pub(crate) fn init_plugin<R: Runtime>() -> TauriPlugin<R> {
        PluginBuilder::new("offscreen_webview")
            .setup(|app, api| {
                let handle =
                    api.register_android_plugin("com.rtmaga.reader", "OffscreenWebViewPlugin")?;
                app.manage(OffscreenWebViewState(handle));
                Ok(())
            })
            .build()
    }

    #[derive(Debug, Deserialize)]
    #[serde(rename_all = "camelCase")]
    struct StartReply {
        accepted: bool,
    }

    #[derive(Debug, Deserialize)]
    #[serde(rename_all = "camelCase")]
    struct PollReply {
        #[serde(default)]
        events: Vec<serde_json::Value>,
        #[serde(default)]
        done: bool,
    }

    #[derive(Debug, Deserialize)]
    #[serde(rename_all = "camelCase")]
    struct InteractiveReply {
        #[serde(default)]
        completed: bool,
        #[serde(default)]
        cancelled: bool,
        #[serde(default)]
        final_url: String,
        #[serde(default)]
        cookies_header: String,
    }

    /// Rust implementation of [`Tier3BrowserBackend`] backed by Android `OffscreenWebViewPlugin`.
    #[derive(Debug)]
    pub(crate) struct AndroidWebViewBackend {
        app: AppHandle,
        staging_root: PathBuf,
        /// Mirrors Kotlin mutex=1 guarantee at the async Rust layer.
        session_mutex: Mutex<()>,
    }

    struct AndroidSessionGuard {
        app: AppHandle,
        session_id: String,
        staging_dir: PathBuf,
        active: bool,
    }

    impl AndroidSessionGuard {
        fn disarm(&mut self) {
            self.active = false;
        }
    }

    impl Drop for AndroidSessionGuard {
        fn drop(&mut self) {
            if !self.active {
                return;
            }
            let app = self.app.clone();
            let sid = self.session_id.clone();
            let dir = self.staging_dir.clone();
            tokio::task::spawn_blocking(move || {
                if let Some(state) = app.try_state::<OffscreenWebViewState<tauri::Wry>>() {
                    let _: Result<serde_json::Value, _> = state.0.run_mobile_plugin(
                        "cancelExtract",
                        serde_json::json!({ "sessionId": sid }),
                    );
                }
                let _ = std::fs::remove_dir_all(&dir);
            });
        }
    }

    impl AndroidWebViewBackend {
        /// Creates an [`AndroidWebViewBackend`] staging temporary files under `staging_root`.
        pub(crate) fn new(app: AppHandle, staging_root: PathBuf) -> Self {
            Self {
                app,
                staging_root,
                session_mutex: Mutex::new(()),
            }
        }

        async fn send_cancel(&self, session_id: String) {
            let app = self.app.clone();
            let _ = tokio::task::spawn_blocking(move || {
                if let Some(state) = app.try_state::<OffscreenWebViewState<tauri::Wry>>() {
                    let _: Result<serde_json::Value, _> = state.0.run_mobile_plugin(
                        "cancelExtract",
                        serde_json::json!({ "sessionId": session_id }),
                    );
                }
            })
            .await;
        }
    }

    #[async_trait]
    impl Tier3BrowserBackend for AndroidWebViewBackend {
        fn is_available(&self) -> bool {
            self.app
                .try_state::<OffscreenWebViewState<tauri::Wry>>()
                .is_some()
        }

        #[expect(
            clippy::too_many_lines,
            reason = "drives Android plugin RPC lifecycle, binary WebP file ingestion, and cleanup"
        )]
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
            mangacore::http::validate_public_http_url(&req.url)?;

            let _guard = tokio::select! {
                biased;
                () = cancel.cancelled() => return Err(ScrapeError::Cancelled),
                g = self.session_mutex.lock() => g,
            };

            let proxy_url = http
                .chromium_proxy_args_for_url(&req.url)?
                .map(|(arg, _)| arg.trim_start_matches("--proxy-server=").to_owned());

            let nonce = SESSION_NONCE.fetch_add(1, Ordering::Relaxed);
            let session_id = format!("t3-{nonce}");
            let staging_dir = self.staging_root.join(&session_id);
            let _ = tokio::fs::create_dir_all(&staging_dir).await;

            let mode_str = match req.mode {
                Tier3Mode::CanvasStream => "canvas_stream",
                _ => "xhr_or_dom",
            };
            let timeout_ms =
                u64::try_from(req.timeout.min(TIER3_EXTRACT_TIMEOUT).as_millis()).unwrap_or(48_000);

            let start_payload = serde_json::json!({
                "sessionId": session_id,
                "url": req.url.as_str(),
                "mode": mode_str,
                "userAgent": req.user_agent,
                "referer": req.referer.as_ref().map(Url::as_str),
                "cookies": http.cookie_header_for(&req.url),
                "proxyUrl": proxy_url,
                "canvasSelector": req.canvas_selector,
                "timeoutMs": timeout_ms,
                "stagingDir": staging_dir.to_string_lossy(),
                "hookEnabled": req.hook_enabled,
                "noCache": req.no_cache,
                "slowScroll": req.slow_scroll,
                "stabilityWaitMs": req.stability_wait_ms,
            });

            let app_for_start = self.app.clone();
            let start_res = tokio::task::spawn_blocking(move || {
                let state = app_for_start
                    .try_state::<OffscreenWebViewState<tauri::Wry>>()
                    .ok_or_else(|| {
                        ScrapeError::Headless(
                            "Android OffscreenWebViewPlugin not registered".to_owned(),
                        )
                    })?;
                state
                    .0
                    .run_mobile_plugin::<StartReply>("startExtract", start_payload)
                    .map_err(|e| {
                        let msg = e.to_string();
                        if msg.contains("proxy_fail_closed") {
                            ScrapeError::Proxy(msg)
                        } else {
                            ScrapeError::Headless(format!("startExtract failed: {msg}"))
                        }
                    })
            })
            .await
            .map_err(|e| ScrapeError::Headless(format!("startExtract task failed: {e}")))??;

            if !start_res.accepted {
                let _ = tokio::fs::remove_dir_all(&staging_dir).await;
                return Err(ScrapeError::Headless(
                    "Android offscreen WebView rejected extraction".to_owned(),
                ));
            }

            let mut session_guard = AndroidSessionGuard {
                app: self.app.clone(),
                session_id: session_id.clone(),
                staging_dir: staging_dir.clone(),
                active: true,
            };

            let mut captured_xhr: Vec<CapturedXhrJson> = Vec::new();
            let mut canvas_pages_streamed = 0_usize;
            let mut rendered_html = String::new();
            let mut final_url = req.url.clone();
            let mut partial = false;
            let mut canvas_selector_detected: Option<String> = None;
            let mut terminal_err: Option<ScrapeError> = None;

            let deadline = tokio::time::Instant::now() + req.timeout.min(Duration::from_secs(50));
            loop {
                if cancel.is_cancelled() {
                    self.send_cancel(session_id.clone()).await;
                    terminal_err = Some(ScrapeError::Cancelled);
                    break;
                }
                if tokio::time::Instant::now() >= deadline {
                    self.send_cancel(session_id.clone()).await;
                    if canvas_pages_streamed > 0 {
                        partial = true;
                    } else {
                        terminal_err = Some(ScrapeError::Timeout {
                            url: req.url.clone(),
                            timeout_secs: req.timeout.as_secs(),
                        });
                    }
                    break;
                }

                let app_poll = self.app.clone();
                let sid_poll = session_id.clone();
                let poll_res = tokio::task::spawn_blocking(move || {
                    let state = app_poll.try_state::<OffscreenWebViewState<tauri::Wry>>()?;
                    state
                        .0
                        .run_mobile_plugin::<PollReply>(
                            "pollExtractEvents",
                            serde_json::json!({ "sessionId": sid_poll, "waitMs": 300 }),
                        )
                        .ok()
                })
                .await
                .ok()
                .flatten();

                let Some(reply) = poll_res else {
                    break;
                };

                for ev in reply.events {
                    let kind = ev
                        .get("kind")
                        .and_then(serde_json::Value::as_str)
                        .unwrap_or("");
                    match kind {
                        "xhr_json" => {
                            if let (Some(u_str), Some(body)) = (
                                ev.get("url").and_then(serde_json::Value::as_str),
                                ev.get("bodyText").and_then(serde_json::Value::as_str),
                            ) && let Ok(parsed) = Url::parse(u_str)
                                && mangacore::http::validate_public_http_url(&parsed).is_ok()
                            {
                                let headers_raw = ev
                                    .get("headersJson")
                                    .and_then(serde_json::Value::as_str)
                                    .and_then(|s| {
                                        serde_json::from_str::<BTreeMap<String, String>>(s).ok()
                                    })
                                    .unwrap_or_default();
                                captured_xhr.push(CapturedXhrJson {
                                    url: parsed,
                                    method: ev
                                        .get("method")
                                        .and_then(serde_json::Value::as_str)
                                        .unwrap_or("GET")
                                        .to_owned(),
                                    status: ev
                                        .get("status")
                                        .and_then(serde_json::Value::as_u64)
                                        .and_then(|n| u16::try_from(n).ok())
                                        .unwrap_or(200),
                                    headers: sanitize_safe_headers(&headers_raw),
                                    body: body.to_owned(),
                                });
                            }
                        }
                        "canvas_page" => {
                            if let (Some(idx), Some(path_str)) = (
                                ev.get("pageIndex")
                                    .and_then(serde_json::Value::as_u64)
                                    .and_then(|n| usize::try_from(n).ok()),
                                ev.get("stagedPath").and_then(serde_json::Value::as_str),
                            ) && let Ok(bytes) = tokio::fs::read(path_str).await
                            {
                                let _ = tokio::fs::remove_file(path_str).await;
                                if let Ok(info) = inspect_image_bytes(&bytes) {
                                    let total_hint = ev
                                        .get("totalHint")
                                        .and_then(serde_json::Value::as_u64)
                                        .and_then(|n| usize::try_from(n).ok())
                                        .filter(|n| *n > 0);
                                    let capture_kind = match ev
                                        .get("captureKind")
                                        .and_then(serde_json::Value::as_str)
                                    {
                                        Some("element_screenshot") => {
                                            mangacore::PageCaptureKind::ElementScreenshot
                                        }
                                        _ => mangacore::PageCaptureKind::CanvasWebp,
                                    };
                                    let page = StreamedCanvasPage {
                                        page_index: idx,
                                        total_hint,
                                        webp_bytes: Bytes::from(bytes),
                                        mime_type: info.format.mime_type().to_owned(),
                                        capture_kind,
                                    };
                                    if sink.on_canvas_page(page).await.is_ok() {
                                        canvas_pages_streamed += 1;
                                    }
                                }
                            }
                        }
                        "completed" => {
                            if let Some(f_str) =
                                ev.get("finalUrl").and_then(serde_json::Value::as_str)
                                && let Ok(parsed) = Url::parse(f_str)
                                && mangacore::http::validate_public_http_url(&parsed).is_ok()
                            {
                                final_url = parsed;
                            }
                            if let Some(cookies) = ev
                                .get("cookiesHeader")
                                .and_then(serde_json::Value::as_str)
                                .filter(|s| !s.trim().is_empty())
                            {
                                for part in cookies.split(';') {
                                    let trimmed = part.trim();
                                    if !trimmed.is_empty() {
                                        http.add_cookie(trimmed, &final_url);
                                    }
                                }
                            }
                            if let Some(sel) = ev
                                .get("canvasSelector")
                                .and_then(serde_json::Value::as_str)
                                .filter(|s| !s.is_empty())
                            {
                                canvas_selector_detected = Some(sel.to_owned());
                            }
                            if let Some(html_path) =
                                ev.get("htmlPath").and_then(serde_json::Value::as_str)
                                && let Ok(html_text) = tokio::fs::read_to_string(html_path).await
                            {
                                rendered_html = html_text;
                                let _ = tokio::fs::remove_file(html_path).await;
                            }
                            partial = ev
                                .get("partial")
                                .and_then(serde_json::Value::as_bool)
                                .unwrap_or(false);
                        }
                        "error" => {
                            let code = ev
                                .get("code")
                                .and_then(serde_json::Value::as_str)
                                .unwrap_or("error");
                            let detail = ev
                                .get("detail")
                                .and_then(serde_json::Value::as_str)
                                .unwrap_or("Android WebView extraction failed");
                            terminal_err = Some(match code {
                                "cancelled" => ScrapeError::Cancelled,
                                "timeout" => ScrapeError::Timeout {
                                    url: req.url.clone(),
                                    timeout_secs: req.timeout.as_secs(),
                                },
                                "proxy_fail_closed" => ScrapeError::Proxy(detail.to_owned()),
                                _ => ScrapeError::Headless(detail.to_owned()),
                            });
                        }
                        _ => {}
                    }
                }

                if reply.done {
                    break;
                }
            }

            session_guard.disarm();
            let _ = tokio::fs::remove_dir_all(&staging_dir).await;

            if let Some(err) = terminal_err
                && canvas_pages_streamed == 0
                && captured_xhr.is_empty()
            {
                return Err(err);
            }

            Ok(Tier3Output {
                final_url,
                rendered_html,
                captured_xhr,
                canvas_pages_streamed,
                partial,
                canvas_selector_detected,
                captured_image_urls: Vec::new(),
                layout_dom_images: Vec::new(),
                harvested_user_agent: None,
            })
        }

        async fn open_interactive(
            &self,
            url: &Url,
            mode: InteractiveSessionMode,
            http: &HttpClient,
        ) -> Result<(), ScrapeError> {
            mangacore::http::validate_public_http_url(url)?;

            let proxy_url = http
                .chromium_proxy_args_for_url(url)?
                .map(|(arg, _)| arg.trim_start_matches("--proxy-server=").to_owned());

            let _ = mode;
            let payload = serde_json::json!({
                "url": url.as_str(),
                "userAgent": mangacore::http::DEFAULT_USER_AGENT,
                "cookies": http.cookie_header_for(url),
                "proxyUrl": proxy_url,
            });

            let app = self.app.clone();
            let reply = tokio::task::spawn_blocking(move || {
                let state = app
                    .try_state::<OffscreenWebViewState<tauri::Wry>>()
                    .ok_or_else(|| {
                        ScrapeError::Headless(
                            "Android OffscreenWebViewPlugin unavailable".to_owned(),
                        )
                    })?;
                state
                    .0
                    .run_mobile_plugin::<InteractiveReply>("openInteractiveSession", payload)
                    .map_err(|e| {
                        let msg = e.to_string();
                        if msg.contains("proxy_fail_closed") {
                            ScrapeError::Proxy(msg)
                        } else {
                            ScrapeError::Headless(format!("openInteractiveSession failed: {msg}"))
                        }
                    })
            })
            .await
            .map_err(|e| {
                ScrapeError::Headless(format!("interactive session task failed: {e}"))
            })??;

            if reply.cancelled && !reply.completed {
                return Err(ScrapeError::Cancelled);
            }

            let target_final = Url::parse(&reply.final_url)
                .ok()
                .filter(|u| mangacore::http::validate_public_http_url(u).is_ok());

            if !reply.cookies_header.trim().is_empty() {
                let clearance_ttl = Duration::from_mins(20);
                if let Some(host) = url.host_str() {
                    http.set_clearance(
                        host,
                        mangacore::http::DEFAULT_USER_AGENT,
                        &reply.cookies_header,
                        clearance_ttl,
                    );
                }
                if let Some(ref fu) = target_final
                    && let Some(fhost) = fu.host_str()
                    && fu.host_str() != url.host_str()
                {
                    http.set_clearance(
                        fhost,
                        mangacore::http::DEFAULT_USER_AGENT,
                        &reply.cookies_header,
                        clearance_ttl,
                    );
                }
            }

            if reply.completed {
                Ok(())
            } else {
                Err(ScrapeError::Cancelled)
            }
        }

        async fn shutdown(&self) {
            self.send_cancel(String::new()).await;
        }
    }

    #[derive(Debug, Deserialize)]
    #[serde(rename_all = "camelCase")]
    struct SimpleOkReply {
        #[serde(default)]
        ok: bool,
    }

    #[derive(Debug, Deserialize)]
    #[serde(rename_all = "camelCase")]
    struct SimpleEvalReply {
        #[serde(default)]
        value: String,
    }

    pub(crate) struct AndroidUrlMangaWebView {
        app: AppHandle,
    }

    impl AndroidUrlMangaWebView {
        pub(crate) fn new(app: AppHandle) -> Self {
            Self { app }
        }
    }

    struct AndroidUrlMangaTab {
        app: AppHandle,
        session_id: String,
    }

    #[async_trait]
    impl mangacore::url_manga::WebViewBridge for AndroidUrlMangaWebView {
        fn available(&self) -> bool {
            self.app
                .try_state::<OffscreenWebViewState<tauri::Wry>>()
                .is_some()
        }

        async fn open(
            &self,
            url: &str,
            user_agent: &str,
            cancel: &CancellationToken,
        ) -> Result<Box<dyn mangacore::url_manga::WebViewTab>, String> {
            if cancel.is_cancelled() {
                return Err("cancelled".to_owned());
            }
            let session_id = format!("um-{}", SESSION_NONCE.fetch_add(1, Ordering::Relaxed));
            let app = self.app.clone();
            let sid = session_id.clone();
            let url_s = url.to_owned();
            let ua_s = user_agent.to_owned();
            let reply: SimpleOkReply = tokio::task::spawn_blocking(move || {
                let state = app.state::<OffscreenWebViewState<tauri::Wry>>();
                state.0.run_mobile_plugin(
                    "webOpen",
                    serde_json::json!({ "sessionId": sid, "url": url_s, "userAgent": ua_s }),
                )
            })
            .await
            .map_err(|e| e.to_string())?
            .map_err(|e| e.to_string())?;

            if !reply.ok {
                return Err("webOpen failed".to_owned());
            }
            Ok(Box::new(AndroidUrlMangaTab {
                app: self.app.clone(),
                session_id,
            }))
        }
    }

    #[async_trait]
    impl mangacore::url_manga::WebViewTab for AndroidUrlMangaTab {
        async fn eval_str(&self, js: &str, cancel: &CancellationToken) -> Result<String, String> {
            if cancel.is_cancelled() {
                return Err("cancelled".to_owned());
            }
            let app = self.app.clone();
            let sid = self.session_id.clone();
            let script = js.to_owned();
            let reply: SimpleEvalReply = tokio::task::spawn_blocking(move || {
                let state = app.state::<OffscreenWebViewState<tauri::Wry>>();
                state.0.run_mobile_plugin(
                    "webEval",
                    serde_json::json!({ "sessionId": sid, "script": script, "isAsync": false }),
                )
            })
            .await
            .map_err(|e| e.to_string())?
            .map_err(|e| e.to_string())?;
            Ok(reply.value)
        }

        async fn eval_async(&self, js: &str, cancel: &CancellationToken) -> Result<(), String> {
            if cancel.is_cancelled() {
                return Err("cancelled".to_owned());
            }
            let app = self.app.clone();
            let sid = self.session_id.clone();
            let script = format!("return await ({js});");
            let _: SimpleEvalReply = tokio::task::spawn_blocking(move || {
                let state = app.state::<OffscreenWebViewState<tauri::Wry>>();
                state.0.run_mobile_plugin(
                    "webEval",
                    serde_json::json!({ "sessionId": sid, "script": script, "isAsync": true }),
                )
            })
            .await
            .map_err(|e| e.to_string())?
            .map_err(|e| e.to_string())?;
            Ok(())
        }

        async fn html(&self, cancel: &CancellationToken) -> Result<String, String> {
            self.eval_str("document.documentElement.outerHTML", cancel)
                .await
        }

        async fn close(&self) {
            let app = self.app.clone();
            let sid = self.session_id.clone();
            let _ = tokio::task::spawn_blocking(move || {
                if let Some(state) = app.try_state::<OffscreenWebViewState<tauri::Wry>>() {
                    let _: Result<SimpleOkReply, _> = state
                        .0
                        .run_mobile_plugin("webClose", serde_json::json!({ "sessionId": sid }));
                }
            })
            .await;
        }
    }
}

pub(crate) use imp::{AndroidUrlMangaWebView, AndroidWebViewBackend, init_plugin};
