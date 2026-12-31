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
        #[serde(default)]
        user_agent: String,
    }

    #[derive(Debug)]
    pub(crate) struct AndroidWebViewBackend {
        app: AppHandle,
        staging_root: PathBuf,
        data_dir: PathBuf,
        db: crate::repo::Database,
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
        pub(crate) fn new(
            app: AppHandle,
            staging_root: PathBuf,
            data_dir: PathBuf,
            db: crate::repo::Database,
        ) -> Self {
            Self {
                app,
                staging_root,
                data_dir,
                db,
                session_mutex: Mutex::new(()),
            }
        }

        async fn persist_clearance_for_host(
            &self,
            http: &HttpClient,
            host: &str,
            user_agent: &str,
            cookies_header: &str,
            ttl_secs: u64,
        ) {
            let clean_cookies = cookies_header.trim();
            if host.trim().is_empty() || clean_cookies.is_empty() {
                return;
            }
            let effective_ua = if user_agent.trim().is_empty() {
                mangacore::http::DEFAULT_USER_AGENT
            } else {
                user_agent.trim()
            };
            let ttl = Duration::from_secs(ttl_secs.clamp(60, 86_400));
            http.set_clearance(host, effective_ua, clean_cookies, ttl);
            let _ = self
                .db
                .upsert_host_clearance_cookie(
                    host,
                    effective_ua,
                    clean_cookies,
                    i64::try_from(ttl.as_secs()).unwrap_or(86_400),
                )
                .await;
            let offline_root = self.data_dir.join("offline");
            let _ = std::fs::create_dir_all(&offline_root);
            mangacore::url_manga::failure::set_host_clearance(
                &offline_root,
                host,
                effective_ua,
                ttl.as_secs(),
            );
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
                u64::try_from(req.timeout.min(TIER3_EXTRACT_TIMEOUT).as_millis()).unwrap_or(13_000);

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
            let mut harvested_user_agent: Option<String> = None;
            let mut harvested_cookies: Option<String> = None;
            let mut terminal_err: Option<ScrapeError> = None;

            let deadline = tokio::time::Instant::now() + req.timeout.min(Duration::from_secs(14));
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
                            serde_json::json!({ "sessionId": sid_poll, "waitMs": 100 }),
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
                            if let Some(ua) = ev
                                .get("userAgent")
                                .and_then(serde_json::Value::as_str)
                                .map(str::trim)
                                .filter(|s| !s.is_empty())
                            {
                                harvested_user_agent = Some(ua.to_owned());
                            }
                            if let Some(cookies) = ev
                                .get("cookiesHeader")
                                .and_then(serde_json::Value::as_str)
                                .filter(|s| !s.trim().is_empty())
                            {
                                harvested_cookies = Some(cookies.trim().to_owned());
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

            if let Some(ref cookies) = harvested_cookies
                && !mangacore::http::looks_like_challenge_html(&rendered_html)
            {
                let ua_for_save = harvested_user_agent.as_deref().unwrap_or_default();
                if let Some(host) = final_url.host_str() {
                    self.persist_clearance_for_host(http, host, ua_for_save, cookies, 86_400)
                        .await;
                }
                if let Some(req_host) = req.url.host_str()
                    && final_url.host_str() != Some(req_host)
                {
                    self.persist_clearance_for_host(http, req_host, ua_for_save, cookies, 86_400)
                        .await;
                }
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
                harvested_user_agent,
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
                "userAgent": "",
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

            let effective_ua = reply.user_agent.trim();
            if !reply.cookies_header.trim().is_empty() {
                if let Some(host) = url.host_str() {
                    self.persist_clearance_for_host(
                        http,
                        host,
                        effective_ua,
                        &reply.cookies_header,
                        86_400,
                    )
                    .await;
                }
                if let Some(ref fu) = target_final
                    && let Some(fhost) = fu.host_str()
                    && fu.host_str() != url.host_str()
                {
                    self.persist_clearance_for_host(
                        http,
                        fhost,
                        effective_ua,
                        &reply.cookies_header,
                        86_400,
                    )
                    .await;
                }
            } else if reply.completed {
                let offline_root = self.data_dir.join("offline");
                let _ = std::fs::create_dir_all(&offline_root);
                if let Some(host) = url.host_str() {
                    mangacore::url_manga::failure::set_host_clearance(
                        &offline_root,
                        host,
                        effective_ua,
                        86_400,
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
        closed: std::sync::Arc<std::sync::atomic::AtomicBool>,
    }

    fn spawn_web_close(app: AppHandle, session_id: String) {
        drop(tokio::task::spawn_blocking(move || {
            if let Some(state) = app.try_state::<OffscreenWebViewState<tauri::Wry>>() {
                let _: Result<SimpleOkReply, _> = state
                    .0
                    .run_mobile_plugin("webClose", serde_json::json!({ "sessionId": session_id }));
            }
        }));
    }

    impl Drop for AndroidUrlMangaTab {
        fn drop(&mut self) {
            if !self.closed.swap(true, Ordering::AcqRel) {
                spawn_web_close(self.app.clone(), self.session_id.clone());
            }
        }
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
            self.open_with_mode(url, user_agent, WebOpenMode::Full, cancel)
                .await
        }

        async fn open_lightweight(
            &self,
            url: &str,
            user_agent: &str,
            cancel: &CancellationToken,
        ) -> Result<Box<dyn mangacore::url_manga::WebViewTab>, String> {
            self.open_with_mode(url, user_agent, WebOpenMode::Lightweight, cancel)
                .await
        }
    }

    #[derive(Clone, Copy, PartialEq, Eq)]
    enum WebOpenMode {
        Full,
        Lightweight,
    }

    impl AndroidUrlMangaWebView {
        async fn open_with_mode(
            &self,
            url: &str,
            user_agent: &str,
            mode: WebOpenMode,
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
            let lightweight = mode == WebOpenMode::Lightweight;
            let mut open_task = tokio::task::spawn_blocking(move || {
                let state = app.state::<OffscreenWebViewState<tauri::Wry>>();
                state.0.run_mobile_plugin::<SimpleOkReply>(
                    "webOpen",
                    serde_json::json!({
                        "sessionId": sid,
                        "url": url_s,
                        "userAgent": ua_s,
                        "lightweight": lightweight
                    }),
                )
            });

            let reply = tokio::select! {
                biased;
                () = cancel.cancelled() => {
                    spawn_web_close(self.app.clone(), session_id.clone());
                    let cleanup_app = self.app.clone();
                    let cleanup_sid = session_id;
                    tokio::spawn(async move {
                        let _ = open_task.await;
                        spawn_web_close(cleanup_app, cleanup_sid);
                    });
                    return Err("cancelled".to_owned());
                }
                res = &mut open_task => res.map_err(|e| e.to_string())?.map_err(|e| e.to_string())?,
            };

            if !reply.ok {
                spawn_web_close(self.app.clone(), session_id);
                return Err("webOpen failed".to_owned());
            }
            Ok(Box::new(AndroidUrlMangaTab {
                app: self.app.clone(),
                session_id,
                closed: std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false)),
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
            let is_async = js.trim_start().starts_with("(async");
            let script = if is_async {
                format!("return await ({js});")
            } else {
                js.to_owned()
            };
            let eval_task = tokio::task::spawn_blocking(move || {
                let state = app.state::<OffscreenWebViewState<tauri::Wry>>();
                state.0.run_mobile_plugin::<SimpleEvalReply>(
                    "webEval",
                    serde_json::json!({ "sessionId": sid, "script": script, "isAsync": is_async }),
                )
            });
            let reply = tokio::select! {
                biased;
                () = cancel.cancelled() => return Err("cancelled".to_owned()),
                res = eval_task => res.map_err(|e| e.to_string())?.map_err(|e| e.to_string())?,
            };
            Ok(reply.value)
        }

        async fn eval_async(&self, js: &str, cancel: &CancellationToken) -> Result<(), String> {
            if cancel.is_cancelled() {
                return Err("cancelled".to_owned());
            }
            let app = self.app.clone();
            let sid = self.session_id.clone();
            let script = format!("return await ({js});");
            let eval_task = tokio::task::spawn_blocking(move || {
                let state = app.state::<OffscreenWebViewState<tauri::Wry>>();
                state.0.run_mobile_plugin::<SimpleEvalReply>(
                    "webEval",
                    serde_json::json!({ "sessionId": sid, "script": script, "isAsync": true }),
                )
            });
            let _ = tokio::select! {
                biased;
                () = cancel.cancelled() => return Err("cancelled".to_owned()),
                res = eval_task => res.map_err(|e| e.to_string())?.map_err(|e| e.to_string())?,
            };
            Ok(())
        }

        async fn html(&self, cancel: &CancellationToken) -> Result<String, String> {
            self.eval_str("document.documentElement.outerHTML", cancel)
                .await
        }

        async fn close(&self) {
            if self.closed.swap(true, Ordering::AcqRel) {
                return;
            }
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
    #[derive(Debug, Clone, Default, serde::Serialize, serde::Deserialize)]
    #[serde(rename_all = "camelCase", default)]
    pub(crate) struct ChallengeSessionReply {
        pub verified: bool,
        pub cancelled: bool,
        pub timed_out: bool,
        pub host: String,
        pub user_agent: String,
        pub final_url: String,
        #[serde(skip_serializing)]
        pub cookies_header: String,
        pub expires_in_secs: u64,
        pub webview_error: Option<String>,
    }

    #[derive(Debug, Clone, Default, serde::Serialize, serde::Deserialize)]
    #[serde(rename_all = "camelCase", default)]
    pub(crate) struct ReaderWebViewReply {
        pub action: String,
        pub final_url: String,
        pub final_title: String,
        pub bookmarked: bool,
        pub scroll_ratio: f64,
        pub migrated_origin_host: Option<String>,
        pub error: Option<String>,
    }

    #[derive(Debug, Clone, Default, serde::Deserialize)]
    #[serde(rename_all = "camelCase", default)]
    pub(crate) struct ReaderWebViewLabels {
        pub close: String,
        pub bookmark: String,
        pub bookmarked: String,
        pub try_normal: String,
        pub translate: String,
        pub translating: String,
        pub translate_on: String,
        pub no_text: String,
    }

    #[derive(Clone, Default, serde::Deserialize)]
    #[serde(rename_all = "camelCase", default)]
    pub(crate) struct CapturedHostCookie {
        pub host: String,
        pub name: String,
        pub value: String,
        pub include_subdomains: bool,
    }

    impl std::fmt::Debug for CapturedHostCookie {
        fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
            f.debug_struct("CapturedHostCookie")
                .field("host", &self.host)
                .field("name", &self.name)
                .field("include_subdomains", &self.include_subdomains)
                .finish_non_exhaustive()
        }
    }

    #[derive(Clone, Default, serde::Deserialize)]
    #[serde(rename_all = "camelCase", default)]
    pub(crate) struct LoginSessionReply {
        pub status: String,
        pub host: String,
        pub final_url: String,
        pub user_agent: String,
        pub cookies: Vec<CapturedHostCookie>,
        pub auth_token: Option<String>,
        pub still_on_login_page: bool,
        pub error_detail: Option<String>,
    }

    impl std::fmt::Debug for LoginSessionReply {
        fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
            f.debug_struct("LoginSessionReply")
                .field("status", &self.status)
                .field("host", &self.host)
                .field("cookie_count", &self.cookies.len())
                .field("has_auth_token", &self.auth_token.is_some())
                .field("still_on_login_page", &self.still_on_login_page)
                .field("error_detail", &self.error_detail)
                .finish_non_exhaustive()
        }
    }

    #[derive(Debug, Clone, Default, serde::Deserialize)]
    #[serde(rename_all = "camelCase", default)]
    pub(crate) struct LoginWebViewLabels {
        pub close: String,
        pub done: String,
        pub https_only_notice: String,
        pub google_blocked_notice: String,
        pub offline_notice: String,
    }

    pub(crate) async fn open_login_session(
        app: AppHandle,
        url: String,
        labels: LoginWebViewLabels,
    ) -> Result<LoginSessionReply, String> {
        tokio::task::spawn_blocking(move || {
            let state = app
                .try_state::<OffscreenWebViewState<tauri::Wry>>()
                .ok_or_else(|| {
                    "WEBVIEW_UNAVAILABLE: offscreen_webview plugin missing".to_owned()
                })?;
            state
                .0
                .run_mobile_plugin::<LoginSessionReply>(
                    "openLoginSession",
                    serde_json::json!({
                        "url": url,
                        "closeLabel": labels.close,
                        "doneLabel": labels.done,
                        "httpsOnlyNotice": labels.https_only_notice,
                        "googleBlockedNotice": labels.google_blocked_notice,
                        "offlineNotice": labels.offline_notice,
                    }),
                )
                .map_err(|e| e.to_string())
        })
        .await
        .map_err(|e| e.to_string())?
    }

    pub(crate) async fn clear_web_login_data(
        app: AppHandle,
        domain: Option<String>,
    ) -> Result<(), String> {
        let clear_all = domain.is_none();
        tokio::task::spawn_blocking(move || {
            let Some(state) = app.try_state::<OffscreenWebViewState<tauri::Wry>>() else {
                return Ok(());
            };
            let _: SimpleOkReply = state
                .0
                .run_mobile_plugin(
                    "clearWebLoginData",
                    serde_json::json!({
                        "domain": domain.unwrap_or_default(),
                        "clearAll": clear_all,
                    }),
                )
                .map_err(|e| e.to_string())?;
            Ok(())
        })
        .await
        .map_err(|e| e.to_string())?
    }

    pub(crate) async fn open_challenge_session(
        app: AppHandle,
        url: String,
        user_agent: String,
        cancel_label: String,
        done_label: String,
    ) -> Result<ChallengeSessionReply, String> {
        tokio::task::spawn_blocking(move || {
            let state = app
                .try_state::<OffscreenWebViewState<tauri::Wry>>()
                .ok_or_else(|| {
                    "WEBVIEW_UNAVAILABLE: offscreen_webview plugin missing".to_owned()
                })?;
            state
                .0
                .run_mobile_plugin::<ChallengeSessionReply>(
                    "openChallengeSession",
                    serde_json::json!({
                        "url": url,
                        "userAgent": user_agent,
                        "cancelLabel": cancel_label,
                        "doneLabel": done_label,
                    }),
                )
                .map_err(|e| e.to_string())
        })
        .await
        .map_err(|e| e.to_string())?
    }

    #[derive(Debug, Clone)]
    pub(crate) struct AndroidPipelineWebView {
        app: AppHandle,
    }

    impl AndroidPipelineWebView {
        pub(crate) fn new(app: AppHandle) -> Self {
            Self { app }
        }
    }

    #[derive(Debug, Deserialize)]
    #[serde(rename_all = "camelCase")]
    struct Layer4CollectReply {
        #[serde(default)]
        json: String,
        #[serde(default)]
        file_path: Option<String>,
    }

    fn count_layer4_story_canvases(parsed: &serde_json::Value) -> usize {
        let viewport_width = parsed
            .get("viewportWidth")
            .and_then(serde_json::Value::as_f64)
            .unwrap_or(1080.0);
        let min_canvas_w =
            viewport_width * mangacore::pipeline::constants::STORY_CANVAS_MIN_WIDTH_RATIO;
        let min_canvas_h = f64::from(mangacore::pipeline::constants::STORY_CANVAS_MIN_HEIGHT_PX);
        let mut story_canvas_count = 0usize;
        if let Some(arr) = parsed.get("canvases").and_then(serde_json::Value::as_array) {
            for c in arr {
                let visible = c
                    .get("visible")
                    .and_then(serde_json::Value::as_bool)
                    .unwrap_or(false);
                let fixed = c
                    .get("fixed")
                    .and_then(serde_json::Value::as_bool)
                    .unwrap_or(false);
                let in_main = c
                    .get("inMain")
                    .and_then(serde_json::Value::as_bool)
                    .unwrap_or(true);
                let w = c
                    .get("width")
                    .and_then(serde_json::Value::as_f64)
                    .unwrap_or(0.0);
                let h = c
                    .get("height")
                    .and_then(serde_json::Value::as_f64)
                    .unwrap_or(0.0);
                if visible
                    && (!fixed || (w >= viewport_width * 0.45 && h >= min_canvas_h * 2.0))
                    && in_main
                    && w >= min_canvas_w
                    && h >= min_canvas_h
                {
                    story_canvas_count += 1;
                }
            }
        }
        story_canvas_count
    }

    fn parse_layer4_images(
        parsed: &serde_json::Value,
    ) -> (Vec<mangacore::pipeline::VisualImageCandidate>, usize) {
        use mangacore::pipeline::{CandidateSourceKind, ContainerScope, VisualImageCandidate};
        let mut images = Vec::new();
        let mut story_img_count = 0usize;
        if let Some(arr) = parsed.get("items").and_then(serde_json::Value::as_array) {
            for (dom_index, item) in arr.iter().enumerate() {
                let Some(u) = item.get("url").and_then(serde_json::Value::as_str) else {
                    continue;
                };
                let kind = match item
                    .get("kind")
                    .and_then(serde_json::Value::as_str)
                    .unwrap_or("img")
                {
                    "picture" => CandidateSourceKind::Picture,
                    "background_image" => CandidateSourceKind::BackgroundImage,
                    "srcset" => CandidateSourceKind::Srcset,
                    "noscript" => CandidateSourceKind::Noscript,
                    _ => CandidateSourceKind::Img,
                };
                let mut cand = VisualImageCandidate::from_url(u.to_owned(), dom_index, kind);
                cand.top = item.get("top").and_then(serde_json::Value::as_f64);
                cand.left = item.get("left").and_then(serde_json::Value::as_f64);
                cand.width = item
                    .get("width")
                    .and_then(serde_json::Value::as_u64)
                    .and_then(|v| u32::try_from(v).ok());
                cand.height = item
                    .get("height")
                    .and_then(serde_json::Value::as_u64)
                    .and_then(|v| u32::try_from(v).ok());
                let in_main = item
                    .get("inMain")
                    .and_then(serde_json::Value::as_bool)
                    .unwrap_or(true);
                cand.scope = if in_main {
                    ContainerScope::MainContent
                } else {
                    ContainerScope::OutsideMain
                };
                item.get("alt")
                    .and_then(serde_json::Value::as_str)
                    .unwrap_or("")
                    .clone_into(&mut cand.alt);
                item.get("className")
                    .and_then(serde_json::Value::as_str)
                    .unwrap_or("")
                    .clone_into(&mut cand.class_name);
                item.get("elementId")
                    .and_then(serde_json::Value::as_str)
                    .unwrap_or("")
                    .clone_into(&mut cand.element_id);
                if in_main && cand.width.unwrap_or(0) >= 240 && cand.height.unwrap_or(0) >= 200 {
                    story_img_count += 1;
                }
                images.push(cand);
            }
        }
        (images, story_img_count)
    }

    fn parse_layer4_snapshot(
        json_text: &str,
        fallback_url: &str,
    ) -> Result<mangacore::pipeline::RenderedPageSnapshot, String> {
        use base64::Engine as _;
        use mangacore::pipeline::{CanvasProbeSummary, RenderedPageSnapshot};
        let parsed: serde_json::Value =
            serde_json::from_str(json_text).map_err(|e| format!("layer4 json parse: {e}"))?;
        let final_url = parsed
            .get("finalUrl")
            .and_then(serde_json::Value::as_str)
            .unwrap_or(fallback_url)
            .to_owned();
        let html = parsed
            .get("html")
            .and_then(serde_json::Value::as_str)
            .unwrap_or("")
            .to_owned();
        let cross_origin_iframe = parsed
            .get("crossOriginIframe")
            .and_then(serde_json::Value::as_bool)
            .unwrap_or(false);
        let story_canvas_count = count_layer4_story_canvases(&parsed);
        let (images, story_img_count) = parse_layer4_images(&parsed);
        let cookies_header = parsed
            .get("cookies")
            .and_then(serde_json::Value::as_str)
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(str::to_owned);
        let mut in_page_blobs = std::collections::HashMap::new();
        if let Some(blob_map) = parsed
            .get("inPageBlobs")
            .and_then(serde_json::Value::as_object)
        {
            for (blob_url, b64_val) in blob_map {
                if let Some(b64) = b64_val.as_str()
                    && let Ok(raw_bytes) = base64::engine::general_purpose::STANDARD.decode(b64)
                {
                    in_page_blobs.insert(blob_url.clone(), raw_bytes);
                }
            }
        }
        Ok(RenderedPageSnapshot {
            final_url,
            html,
            dom_skeleton: String::new(),
            cookies_header,
            images,
            in_page_blobs,
            canvas_probe: CanvasProbeSummary {
                story_canvas_count,
                story_img_count,
                cross_origin_iframe,
            },
        })
    }

    #[async_trait]
    impl mangacore::pipeline::PipelineWebViewBackend for AndroidPipelineWebView {
        fn is_available(&self) -> bool {
            self.app
                .try_state::<OffscreenWebViewState<tauri::Wry>>()
                .is_some()
        }

        async fn render_and_collect(
            &self,
            url: &Url,
            user_agent: &str,
            _referer: &Url,
            _cookies: Option<&str>,
            cancel: &CancellationToken,
        ) -> Result<mangacore::pipeline::RenderedPageSnapshot, String> {
            use mangacore::pipeline::{
                LAYER4_COLLECT_IMAGES_JS, constants::SCROLL_NO_GROWTH_CHECKS,
            };
            if cancel.is_cancelled() {
                return Err("cancelled".to_owned());
            }
            let app = self.app.clone();
            let payload = serde_json::json!({
                "url": url.as_str(),
                "userAgent": user_agent,
                "script": LAYER4_COLLECT_IMAGES_JS,
                "noGrowthChecks": SCROLL_NO_GROWTH_CHECKS,
            });
            let mut task = tokio::task::spawn_blocking(move || {
                let state = app
                    .try_state::<OffscreenWebViewState<tauri::Wry>>()
                    .ok_or_else(|| "offscreen_webview plugin missing".to_owned())?;
                state
                    .0
                    .run_mobile_plugin::<Layer4CollectReply>("runLayer4Collect", payload)
                    .map_err(|e| e.to_string())
            });
            let reply = tokio::select! {
                biased;
                () = cancel.cancelled() => {
                    cancel_canvas_job(&self.app, std::path::Path::new(""));
                    return Err("cancelled".to_owned());
                }
                res = &mut task => res.map_err(|e| format!("layer4 task failed: {e}"))??,
            };
            let raw_json = if let Some(path_str) = reply
                .file_path
                .as_deref()
                .map(str::trim)
                .filter(|s| !s.is_empty())
            {
                let path = std::path::PathBuf::from(path_str);
                tokio::task::spawn_blocking(move || {
                    let text = std::fs::read_to_string(&path);
                    let _ = std::fs::remove_file(&path);
                    text
                })
                .await
                .map_err(|e| format!("layer4 file read worker failed: {e}"))?
                .map_err(|e| format!("layer4 file read failed: {e}"))?
            } else {
                reply.json
            };
            parse_layer4_snapshot(&raw_json, url.as_str())
        }
    }

    #[derive(Debug, Deserialize)]
    #[serde(rename_all = "camelCase")]
    struct DocStartSupportReply {
        #[serde(default)]
        supported: bool,
    }

    #[derive(Debug, Deserialize)]
    #[serde(rename_all = "camelCase")]
    struct ForegroundStateReply {
        #[serde(default = "default_true")]
        foreground: bool,
    }

    fn default_true() -> bool {
        true
    }

    #[derive(Debug, Deserialize)]
    #[serde(rename_all = "camelCase")]
    struct NativeCanvasC2Reply {
        #[serde(default)]
        cross_origin_iframe: bool,
        #[serde(default)]
        cap_exceeded: bool,
        #[serde(default)]
        background_status: Option<String>,
        #[serde(default)]
        pages: Vec<NativeCanvasPageItem>,
        #[serde(default)]
        failed_indices: Vec<usize>,
    }

    #[derive(Debug, Deserialize)]
    #[serde(rename_all = "camelCase")]
    struct NativeCanvasPageItem {
        canvas_index: usize,
        slice_index: usize,
        absolute_top: f64,
        file_path: String,
        width: u32,
        height: u32,
        byte_len: usize,
        method: String,
        #[serde(default)]
        content_hash: String,
        #[serde(default)]
        element_key: String,
    }

    #[derive(Debug, Deserialize)]
    #[serde(rename_all = "camelCase")]
    struct NativeCanvasFailureItem {
        canvas_index: usize,
        reason: String,
        #[serde(default)]
        detail: String,
    }

    #[derive(Debug, Deserialize)]
    #[serde(rename_all = "camelCase")]
    struct NativeCanvasC1Reply {
        #[serde(default)]
        cross_origin_iframe: bool,
        #[serde(default)]
        cap_exceeded: bool,
        #[serde(default)]
        pages: Vec<NativeCanvasPageItem>,
        #[serde(default)]
        failures: Vec<NativeCanvasFailureItem>,
    }

    #[derive(Debug, Clone)]
    pub(crate) struct AndroidCanvasBackend {
        app: AppHandle,
    }

    impl AndroidCanvasBackend {
        pub(crate) fn new(app: AppHandle) -> Self {
            Self { app }
        }
    }

    #[async_trait]
    impl mangacore::pipeline::CanvasExtractionBackend for AndroidCanvasBackend {
        fn supports_document_start_script(&self) -> bool {
            let Some(state) = self.app.try_state::<OffscreenWebViewState<tauri::Wry>>() else {
                return false;
            };
            state
                .0
                .run_mobile_plugin::<DocStartSupportReply>(
                    "supportsDocumentStartScript",
                    serde_json::json!({}),
                )
                .is_ok_and(|r| r.supported)
        }

        fn is_app_in_foreground(&self) -> bool {
            let Some(state) = self.app.try_state::<OffscreenWebViewState<tauri::Wry>>() else {
                return true;
            };
            state
                .0
                .run_mobile_plugin::<ForegroundStateReply>(
                    "isAppInForeground",
                    serde_json::json!({}),
                )
                .is_ok_and(|r| r.foreground)
        }

        async fn execute_c1_pass(
            &self,
            req: &mangacore::pipeline::CanvasPassRequest,
            cancel: &CancellationToken,
        ) -> Result<mangacore::pipeline::CanvasPassResult, String> {
            use mangacore::pipeline::{
                CanvasCaptureMethod, CanvasFailureReason, CanvasPassMode, CanvasPassResult,
                CapturedCanvasSlice, FailedCanvasItem,
            };
            if cancel.is_cancelled() {
                return Err("cancelled".to_owned());
            }
            let app = self.app.clone();
            let mode_str = match req.mode {
                CanvasPassMode::C1bMinimalHookReload => "c1b",
                _ => "c1",
            };
            let target_json = req
                .target_indices
                .as_ref()
                .and_then(|v| serde_json::to_string(v).ok());
            let payload = serde_json::json!({
                "url": req.chapter_url.as_str(),
                "userAgent": req.user_agent,
                "mode": mode_str,
                "targetIndicesJson": target_json,
                "stagingDir": req.staging_dir.to_string_lossy(),
                "settleIntervalMs": req.settle_interval_ms,
                "settleMaxWaitMs": req.settle_max_wait_ms,
                "blankRetry": req.blank_retry,
                "maxPages": req.max_pages,
                "maxCaptureSeconds": req.max_capture_secs,
            });
            let reply = tokio::task::spawn_blocking(move || {
                let state = app
                    .try_state::<OffscreenWebViewState<tauri::Wry>>()
                    .ok_or_else(|| "offscreen_webview plugin missing".to_owned())?;
                state
                    .0
                    .run_mobile_plugin::<NativeCanvasC1Reply>("runCanvasC1Pass", payload)
                    .map_err(|e| e.to_string())
            })
            .await
            .map_err(|e| e.to_string())??;

            let pages = reply
                .pages
                .into_iter()
                .map(|p| CapturedCanvasSlice {
                    canvas_index: p.canvas_index,
                    slice_index: p.slice_index,
                    absolute_top: p.absolute_top,
                    file_path: PathBuf::from(p.file_path),
                    width: p.width,
                    height: p.height,
                    byte_len: p.byte_len,
                    method: if p.method.eq_ignore_ascii_case("c1b") {
                        CanvasCaptureMethod::C1b
                    } else {
                        CanvasCaptureMethod::C1
                    },
                    content_hash: p.content_hash,
                    element_key: p.element_key,
                })
                .collect();
            let failures = reply
                .failures
                .into_iter()
                .map(|f| FailedCanvasItem {
                    canvas_index: f.canvas_index,
                    reason: CanvasFailureReason::from_code(&f.reason),
                    detail: f.detail,
                })
                .collect();
            Ok(CanvasPassResult {
                pages,
                failures,
                cross_origin_iframe: reply.cross_origin_iframe,
                cap_exceeded: reply.cap_exceeded,
            })
        }

        async fn execute_c2_pass(
            &self,
            req: &mangacore::pipeline::C2PassRequest,
            cancel: &CancellationToken,
        ) -> Result<mangacore::pipeline::C2PassResult, String> {
            use mangacore::pipeline::{
                C2BackgroundStatus, C2PassResult, CanvasCaptureMethod, CapturedCanvasSlice,
            };
            if cancel.is_cancelled() {
                return Err("cancelled".to_owned());
            }
            let app = self.app.clone();
            let target_json = req
                .target_indices
                .as_ref()
                .and_then(|v| serde_json::to_string(v).ok());
            let payload = serde_json::json!({
                "url": req.chapter_url.as_str(),
                "userAgent": req.user_agent,
                "targetIndicesJson": target_json,
                "stagingDir": req.staging_dir.to_string_lossy(),
                "settleIntervalMs": req.settle_interval_ms,
                "settleMaxWaitMs": req.settle_max_wait_ms,
                "blankRetry": req.blank_retry,
                "overlapRatio": req.overlap_ratio,
                "maxSliceHeightPx": req.max_slice_height_px,
                "maxPages": req.max_pages,
                "maxCaptureSeconds": req.max_capture_secs,
                "backgroundPauseMaxMin": req.background_pause_max_min,
            });
            let reply = tokio::task::spawn_blocking(move || {
                let state = app
                    .try_state::<OffscreenWebViewState<tauri::Wry>>()
                    .ok_or_else(|| "offscreen_webview plugin missing".to_owned())?;
                state
                    .0
                    .run_mobile_plugin::<NativeCanvasC2Reply>("runCanvasC2Pass", payload)
                    .map_err(|e| e.to_string())
            })
            .await
            .map_err(|e| e.to_string())??;

            let pages = reply
                .pages
                .into_iter()
                .map(|p| CapturedCanvasSlice {
                    canvas_index: p.canvas_index,
                    slice_index: p.slice_index,
                    absolute_top: p.absolute_top,
                    file_path: PathBuf::from(p.file_path),
                    width: p.width,
                    height: p.height,
                    byte_len: p.byte_len,
                    method: CanvasCaptureMethod::C2,
                    content_hash: p.content_hash,
                    element_key: p.element_key,
                })
                .collect();
            let background_status = match reply.background_status.as_deref() {
                Some("waiting_for_app") => Some(C2BackgroundStatus::WaitingForApp),
                Some("interrupted_timeout") => Some(C2BackgroundStatus::InterruptedTimeout),
                Some("active") => Some(C2BackgroundStatus::Active),
                _ => None,
            };
            Ok(C2PassResult {
                pages,
                failed_indices: reply.failed_indices,
                cross_origin_iframe: reply.cross_origin_iframe,
                cap_exceeded: reply.cap_exceeded,
                background_status,
            })
        }
    }

    pub(crate) fn cancel_canvas_job(app: &AppHandle, staging_dir: &std::path::Path) {
        let app_c = app.clone();
        let dir_s = staging_dir.to_string_lossy().into_owned();
        let _ = std::thread::spawn(move || {
            if let Some(state) = app_c.try_state::<OffscreenWebViewState<tauri::Wry>>() {
                let _: Result<SimpleOkReply, _> = state.0.run_mobile_plugin(
                    "cancelCanvasJob",
                    serde_json::json!({ "stagingDir": dir_s }),
                );
            }
        });
    }

    #[derive(Debug, Clone)]
    pub(crate) struct ReaderWebViewRequest {
        pub url: String,
        pub user_agent: String,
        pub manga_id: i64,
        pub bookmarked: bool,
        pub display_title: String,
        pub labels: ReaderWebViewLabels,
    }

    pub(crate) async fn open_reader_webview(
        app: AppHandle,
        req: ReaderWebViewRequest,
    ) -> Result<ReaderWebViewReply, String> {
        tokio::task::spawn_blocking(move || {
            let state = app
                .try_state::<OffscreenWebViewState<tauri::Wry>>()
                .ok_or_else(|| {
                    "WEBVIEW_UNAVAILABLE: offscreen_webview plugin missing".to_owned()
                })?;
            state
                .0
                .run_mobile_plugin::<ReaderWebViewReply>(
                    "openReaderWebView",
                    serde_json::json!({
                        "url": req.url,
                        "userAgent": req.user_agent,
                        "mangaId": req.manga_id,
                        "bookmarked": req.bookmarked,
                        "displayTitle": req.display_title,
                        "closeLabel": req.labels.close,
                        "bookmarkLabel": req.labels.bookmark,
                        "bookmarkedLabel": req.labels.bookmarked,
                        "tryNormalLabel": req.labels.try_normal,
                        "translateLabel": req.labels.translate,
                        "translatingLabel": req.labels.translating,
                        "translateOnLabel": req.labels.translate_on,
                        "noTextLabel": req.labels.no_text,
                    }),
                )
                .map_err(|e| e.to_string())
        })
        .await
        .map_err(|e| e.to_string())?
    }

    #[derive(Debug, Clone)]
    pub(crate) struct ReaderWebViewOverlayUpdate {
        pub session_id: String,
        pub seq: u64,
        pub render_json: Option<String>,
        pub status_text: String,
        pub error_text: Option<String>,
    }

    pub(crate) async fn update_reader_webview_overlay(
        app: AppHandle,
        update: ReaderWebViewOverlayUpdate,
    ) -> Result<(), String> {
        tokio::task::spawn_blocking(move || {
            let state = app
                .try_state::<OffscreenWebViewState<tauri::Wry>>()
                .ok_or_else(|| {
                    "WEBVIEW_UNAVAILABLE: offscreen_webview plugin missing".to_owned()
                })?;
            let _: SimpleOkReply = state
                .0
                .run_mobile_plugin(
                    "updateReaderWebViewOverlay",
                    serde_json::json!({
                        "sessionId": update.session_id,
                        "seq": update.seq,
                        "renderJson": update.render_json,
                        "statusText": update.status_text,
                        "errorText": update.error_text,
                    }),
                )
                .map_err(|e| e.to_string())?;
            Ok(())
        })
        .await
        .map_err(|e| e.to_string())?
    }

    #[derive(Debug, Clone, Copy, PartialEq, Eq)]
    pub(crate) enum ReaderWebViewResumeMode {
        Keep,
        Retranslate,
    }

    pub(crate) async fn resume_reader_webview(
        app: AppHandle,
        session_id: String,
        mode: ReaderWebViewResumeMode,
    ) -> Result<(), String> {
        let retranslate_now = mode == ReaderWebViewResumeMode::Retranslate;
        tokio::task::spawn_blocking(move || {
            let state = app
                .try_state::<OffscreenWebViewState<tauri::Wry>>()
                .ok_or_else(|| {
                    "WEBVIEW_UNAVAILABLE: offscreen_webview plugin missing".to_owned()
                })?;
            let _: SimpleOkReply = state
                .0
                .run_mobile_plugin(
                    "resumeReaderWebView",
                    serde_json::json!({
                        "sessionId": session_id,
                        "retranslateNow": retranslate_now,
                    }),
                )
                .map_err(|e| e.to_string())?;
            Ok(())
        })
        .await
        .map_err(|e| e.to_string())?
    }
    #[derive(Debug, Clone, serde::Serialize)]
    #[serde(rename_all = "camelCase")]
    pub(crate) struct TargetPickerRequest {
        pub url: String,
        pub user_agent: String,
        pub target_key: String,
        pub target_label: String,
        pub required_count: u32,
        pub browse_label: String,
        pub select_label: String,
        pub confirm_title: String,
        pub confirm_ok_label: String,
        pub confirm_cancel_label: String,
        pub done_label: String,
        pub cancel_label: String,
    }

    #[derive(Debug, Clone, Default, Deserialize)]
    #[serde(rename_all = "camelCase")]
    pub(crate) struct TargetPickerReply {
        #[serde(default)]
        pub cancelled: bool,
        #[serde(default)]
        pub samples: Vec<mangacore::engine_tune::PickedElementSample>,
        #[serde(default)]
        pub final_url: String,
        #[serde(default)]
        pub captcha_detected: bool,
        #[serde(default)]
        pub webview_crashed: bool,
        #[serde(default)]
        pub error: Option<String>,
    }

    pub(crate) async fn open_target_picker_session(
        app: AppHandle,
        req: TargetPickerRequest,
    ) -> Result<TargetPickerReply, String> {
        tokio::task::spawn_blocking(move || {
            let state = app
                .try_state::<OffscreenWebViewState<tauri::Wry>>()
                .ok_or_else(|| {
                    "WEBVIEW_UNAVAILABLE: offscreen_webview plugin missing".to_owned()
                })?;
            state
                .0
                .run_mobile_plugin::<TargetPickerReply>("openTargetPickerSession", req)
                .map_err(|e| e.to_string())
        })
        .await
        .map_err(|e| e.to_string())?
    }

    pub(crate) async fn abort_engine_tune_webview(app: AppHandle) -> Result<(), String> {
        tokio::task::spawn_blocking(move || {
            let Some(state) = app.try_state::<OffscreenWebViewState<tauri::Wry>>() else {
                return Ok(());
            };
            let _: SimpleOkReply = state
                .0
                .run_mobile_plugin("abortEngineTuneWebView", serde_json::json!({}))
                .map_err(|e| e.to_string())?;
            Ok(())
        })
        .await
        .map_err(|e| e.to_string())?
    }
}

pub(crate) use imp::{
    AndroidCanvasBackend, AndroidPipelineWebView, AndroidUrlMangaWebView, AndroidWebViewBackend,
    ChallengeSessionReply, LoginSessionReply, LoginWebViewLabels, ReaderWebViewLabels,
    ReaderWebViewOverlayUpdate, ReaderWebViewRequest, ReaderWebViewResumeMode, TargetPickerRequest,
    abort_engine_tune_webview, cancel_canvas_job, clear_web_login_data, init_plugin,
    open_challenge_session, open_login_session, open_reader_webview, open_target_picker_session,
    resume_reader_webview, update_reader_webview_overlay,
};
