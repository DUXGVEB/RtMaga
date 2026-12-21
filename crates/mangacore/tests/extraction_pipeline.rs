#![expect(
    clippy::too_many_lines,
    reason = "integration test fixtures for 5-layer extraction pipeline"
)]

mod support;

use std::collections::HashMap;
use std::io::Cursor;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

use async_trait::async_trait;
use image::{ImageFormat, RgbImage};
use mangacore::CancellationToken;
use mangacore::pipeline::{
    CandidateSourceKind, CanvasProbeSummary, ContainerScope, ExtractionLayer,
    InMemoryStructuralRuleStore, NoopPipelineWebView, PipelineError, PipelineOutcome,
    PipelineWebViewBackend, RenderedPageSnapshot, RetryTiming, VisualImageCandidate,
    has_early_canvas_hint, run_chapter_image_pipeline,
};
use url::Url;

use support::{MockResponse, MockServer};

fn make_valid_png(w: u32, h: u32, seed: u8) -> Vec<u8> {
    let img = RgbImage::from_fn(w, h, |x, y| {
        image::Rgb([
            u8::try_from((x + u32::from(seed)) % 255).unwrap_or(0),
            u8::try_from((y + u32::from(seed)) % 255).unwrap_or(0),
            180,
        ])
    });
    let mut buf = Cursor::new(Vec::new());
    img.write_to(&mut buf, ImageFormat::Png).expect("png");
    buf.into_inner()
}

#[derive(Debug)]
struct MockLayer4WebView {
    snapshot: RenderedPageSnapshot,
    calls: AtomicUsize,
}

#[async_trait]
impl PipelineWebViewBackend for MockLayer4WebView {
    fn is_available(&self) -> bool {
        true
    }

    async fn render_and_collect(
        &self,
        _url: &Url,
        _user_agent: &str,
        _referer: &Url,
        _cookies: Option<&str>,
        _cancel: &CancellationToken,
    ) -> Result<RenderedPageSnapshot, String> {
        self.calls.fetch_add(1, Ordering::Relaxed);
        Ok(self.snapshot.clone())
    }
}

#[tokio::test]
async fn layers_1_2_3_and_retry_memory_work_in_priority_order() {
    let p1 = Arc::new(make_valid_png(400, 600, 1));
    let p2 = Arc::new(make_valid_png(400, 600, 2));
    let p3 = Arc::new(make_valid_png(400, 600, 3));
    let p1_h = Arc::clone(&p1);
    let p2_h = Arc::clone(&p2);
    let p3_h = Arc::clone(&p3);
    let flaky_hits = Arc::new(AtomicUsize::new(0));
    let flaky_h = Arc::clone(&flaky_hits);

    let server = MockServer::start(move |req| match req.path.as_str() {
        "/img/1.png" => MockResponse {
            status: 200,
            headers: vec![("Content-Type".to_owned(), "image/png".to_owned())],
            body: (*p1_h).clone(),
        },
        "/img/2.png" => MockResponse {
            status: 200,
            headers: vec![("Content-Type".to_owned(), "image/png".to_owned())],
            body: (*p2_h).clone(),
        },
        "/img/3.png" => MockResponse {
            status: 200,
            headers: vec![("Content-Type".to_owned(), "image/png".to_owned())],
            body: (*p3_h).clone(),
        },
        "/img/corrupt.png" => MockResponse {
            status: 200,
            headers: vec![("Content-Type".to_owned(), "image/png".to_owned())],
            body: b"not-an-image".to_vec(),
        },
        "/l1/chapter-1" => MockResponse {
            status: 200,
            headers: vec![("Content-Type".to_owned(), "text/html".to_owned())],
            body: r#"<html><body><main>
                <img class="banner" src="/img/1.png" width="728" height="90">
                <img data-src="/img/1.png" width="400" height="600">
                <img src="/img/2.png" width="400" height="600">
                <img srcset="/img/3.png 2x" width="400" height="600">
            </main></body></html>"#
                .as_bytes()
                .to_vec(),
        },
        "/l2/chapter-2" => MockResponse {
            status: 200,
            headers: vec![("Content-Type".to_owned(), "text/html".to_owned())],
            body: r#"<html><body>
                <script type="application/json">{"pages":["/img/1.png","/img/2.png","/img/3.png"]}</script>
            </body></html>"#
                .as_bytes()
                .to_vec(),
        },
        "/l3/chapter-3" => MockResponse {
            status: 200,
            headers: vec![("Content-Type".to_owned(), "text/html".to_owned())],
            body: r#"<html><body><div data-chapter-api="/api/chapter-pages/3"></div></body></html>"#
                .as_bytes()
                .to_vec(),
        },
        "/api/chapter-pages/3" => MockResponse {
            status: 200,
            headers: vec![("Content-Type".to_owned(), "application/json".to_owned())],
            body: r#"{"images":["/img/1.png","/img/2.png","/img/3.png"]}"#
                .as_bytes()
                .to_vec(),
        },
        "/retry/chapter-4" => {
            let hit = flaky_h.fetch_add(1, Ordering::Relaxed);
            if hit == 0 {
                MockResponse {
                    status: 200,
                    headers: vec![("Content-Type".to_owned(), "text/html".to_owned())],
                    body: r#"<html><body><img src="/img/corrupt.png"><img src="/img/corrupt.png"></body></html>"#
                        .as_bytes()
                        .to_vec(),
                }
            } else {
                MockResponse {
                    status: 200,
                    headers: vec![("Content-Type".to_owned(), "text/html".to_owned())],
                    body: r#"<html><body><img src="/img/1.png"><img src="/img/2.png"></body></html>"#
                        .as_bytes()
                        .to_vec(),
                }
            }
        }
        "/cover-only/chapter-5" => MockResponse {
            status: 200,
            headers: vec![("Content-Type".to_owned(), "text/html".to_owned())],
            body: r#"<html><head><meta property="og:image" content="/img/1.png"></head>
                <body><img class="cover" src="/img/1.png" width="400" height="600"></body></html>"#
                .as_bytes()
                .to_vec(),
        },
        "/login/chapter-6" => MockResponse {
            status: 200,
            headers: vec![("Content-Type".to_owned(), "text/html".to_owned())],
            body: b"<html><body><form><input type=\"password\"></form></body></html>".to_vec(),
        },
        _ => MockResponse {
            status: 404,
            headers: vec![],
            body: vec![],
        },
    })
    .await;

    let client = reqwest::Client::new();
    let noop_wv = NoopPipelineWebView;
    let rules = InMemoryStructuralRuleStore::new();
    let cancel = CancellationToken::new();
    let root = std::env::temp_dir().join("rtmaga_phase4_pipeline_test");
    let _ = std::fs::remove_dir_all(&root);

    let d1 = root.join("l1");
    std::fs::create_dir_all(&d1).expect("mkdir");
    let res1 = run_chapter_image_pipeline(
        &client,
        &noop_wv,
        Some(&rules),
        server.url("/l1/chapter-1").as_str(),
        &d1,
        None,
        RetryTiming::ImmediateForTest,
        &cancel,
    )
    .await
    .expect("layer 1");
    match res1 {
        PipelineOutcome::Extracted { layer, pages, .. } => {
            assert_eq!(layer, ExtractionLayer::StaticHtml, "must win on layer 1");
            assert_eq!(pages.len(), 3, "must keep 3 valid pages");
        }
        other => panic!("unexpected layer 1 outcome: {other:?}"),
    }

    let d2 = root.join("l2");
    std::fs::create_dir_all(&d2).expect("mkdir");
    let res2 = run_chapter_image_pipeline(
        &client,
        &noop_wv,
        Some(&rules),
        server.url("/l2/chapter-2").as_str(),
        &d2,
        None,
        RetryTiming::ImmediateForTest,
        &cancel,
    )
    .await
    .expect("layer 2");
    assert!(
        matches!(
            res2,
            PipelineOutcome::Extracted {
                layer: ExtractionLayer::EmbeddedData,
                ..
            }
        ),
        "must win on layer 2"
    );

    let d3 = root.join("l3");
    std::fs::create_dir_all(&d3).expect("mkdir");
    let res3 = run_chapter_image_pipeline(
        &client,
        &noop_wv,
        Some(&rules),
        server.url("/l3/chapter-3").as_str(),
        &d3,
        None,
        RetryTiming::ImmediateForTest,
        &cancel,
    )
    .await
    .expect("layer 3");
    assert!(
        matches!(
            res3,
            PipelineOutcome::Extracted {
                layer: ExtractionLayer::HiddenApi,
                ..
            }
        ),
        "must win on layer 3"
    );

    let d4 = root.join("retry");
    std::fs::create_dir_all(&d4).expect("mkdir");
    let res4 = run_chapter_image_pipeline(
        &client,
        &noop_wv,
        Some(&rules),
        server.url("/retry/chapter-4").as_str(),
        &d4,
        None,
        RetryTiming::ImmediateForTest,
        &cancel,
    )
    .await
    .expect("retry recovery");
    assert!(
        matches!(res4, PipelineOutcome::Extracted { rounds_used: 2, .. }),
        "must recover on round 2"
    );

    let d5 = root.join("cover");
    std::fs::create_dir_all(&d5).expect("mkdir");
    let res5 = run_chapter_image_pipeline(
        &client,
        &noop_wv,
        Some(&rules),
        server.url("/cover-only/chapter-5").as_str(),
        &d5,
        None,
        RetryTiming::ImmediateForTest,
        &cancel,
    )
    .await
    .expect("layer 5 fallback");
    assert!(
        matches!(
            res5,
            PipelineOutcome::WebViewOnly {
                label: "WebView, no offline",
                ..
            }
        ),
        "cover-only without webview must fall back to layer 5"
    );

    let d6 = root.join("login");
    std::fs::create_dir_all(&d6).expect("mkdir");
    let res6 = run_chapter_image_pipeline(
        &client,
        &noop_wv,
        Some(&rules),
        server.url("/login/chapter-6").as_str(),
        &d6,
        None,
        RetryTiming::ImmediateForTest,
        &cancel,
    )
    .await;
    assert!(
        matches!(res6, Err(PipelineError::LoginRequired)),
        "login wall must error immediately"
    );

    let _ = std::fs::remove_dir_all(&root);
}

#[tokio::test]
async fn layer4_in_page_blobs_and_early_canvas_hint_route_correctly() {
    let p1 = make_valid_png(450, 700, 11);
    let p2 = make_valid_png(450, 700, 22);
    let server = MockServer::start(move |req| match req.path.as_str() {
        "/js/chapter-1" => MockResponse {
            status: 200,
            headers: vec![("Content-Type".to_owned(), "text/html".to_owned())],
            body: b"<html><body><div id=\"app\"></div></body></html>".to_vec(),
        },
        "/canvas/chapter-2" => MockResponse {
            status: 200,
            headers: vec![("Content-Type".to_owned(), "text/html".to_owned())],
            body: b"<html><body><canvas id=\"c1\"></canvas><script>ctx.drawImage(i,0,0)</script></body></html>".to_vec(),
        },
        _ => MockResponse {
            status: 404,
            headers: vec![],
            body: vec![],
        },
    })
    .await;

    assert!(
        has_early_canvas_hint("<script>const ctx = c.getContext('2d');</script>"),
        "must detect getContext hint"
    );

    let mut img_a = VisualImageCandidate::from_url(
        "https://cdn.example/one-time/2.png".to_owned(),
        0,
        CandidateSourceKind::Img,
    );
    img_a.top = Some(900.0);
    img_a.left = Some(0.0);
    img_a.width = Some(450);
    img_a.height = Some(700);
    img_a.scope = ContainerScope::MainContent;

    let mut img_b = VisualImageCandidate::from_url(
        "https://cdn.example/one-time/1.png".to_owned(),
        1,
        CandidateSourceKind::Img,
    );
    img_b.top = Some(50.0);
    img_b.left = Some(0.0);
    img_b.width = Some(450);
    img_b.height = Some(700);
    img_b.scope = ContainerScope::MainContent;

    let mut blobs = HashMap::new();
    blobs.insert(img_a.url.clone(), p2);
    blobs.insert(img_b.url.clone(), p1);

    let mock_wv = MockLayer4WebView {
        snapshot: RenderedPageSnapshot {
            final_url: server.url("/js/chapter-1").to_string(),
            html: "<html><body><main></main></body></html>".to_owned(),
            dom_skeleton: "main:1".to_owned(),
            cookies_header: None,
            images: vec![img_a, img_b],
            in_page_blobs: blobs,
            canvas_probe: CanvasProbeSummary::default(),
        },
        calls: AtomicUsize::new(0),
    };

    let client = reqwest::Client::new();
    let cancel = CancellationToken::new();
    let root = std::env::temp_dir().join("rtmaga_phase4_layer4_test");
    let _ = std::fs::remove_dir_all(&root);
    let d1 = root.join("js");
    std::fs::create_dir_all(&d1).expect("mkdir");

    let out1 = run_chapter_image_pipeline(
        &client,
        &mock_wv,
        None,
        server.url("/js/chapter-1").as_str(),
        &d1,
        None,
        RetryTiming::ImmediateForTest,
        &cancel,
    )
    .await
    .expect("layer 4");
    assert!(
        matches!(
            out1,
            PipelineOutcome::Extracted {
                layer: ExtractionLayer::OffscreenWebView,
                ref pages,
                ..
            } if pages.len() == 2
        ),
        "layer 4 must succeed using in-page blobs"
    );

    let canvas_wv = MockLayer4WebView {
        snapshot: RenderedPageSnapshot {
            final_url: server.url("/canvas/chapter-2").to_string(),
            html: "<html><body><canvas></canvas></body></html>".to_owned(),
            dom_skeleton: "canvas:1".to_owned(),
            cookies_header: None,
            images: Vec::new(),
            in_page_blobs: HashMap::new(),
            canvas_probe: CanvasProbeSummary {
                story_canvas_count: 3,
                story_img_count: 0,
                cross_origin_iframe: false,
            },
        },
        calls: AtomicUsize::new(0),
    };
    let d2 = root.join("canvas");
    std::fs::create_dir_all(&d2).expect("mkdir");
    let out2 = run_chapter_image_pipeline(
        &client,
        &canvas_wv,
        None,
        server.url("/canvas/chapter-2").as_str(),
        &d2,
        None,
        RetryTiming::ImmediateForTest,
        &cancel,
    )
    .await
    .expect("canvas route");
    assert!(
        matches!(out2, PipelineOutcome::CanvasModeRequired { .. }),
        "early canvas hint must trigger layer 4 canvas mode"
    );
    let _ = std::fs::remove_dir_all(&root);
}

#[derive(Debug)]
struct MockCanvasBackend {
    doc_start_supported: bool,
    c1_result: mangacore::pipeline::CanvasPassResult,
    c1b_result: mangacore::pipeline::CanvasPassResult,
    c1b_calls: AtomicUsize,
}

#[async_trait]
impl mangacore::pipeline::CanvasExtractionBackend for MockCanvasBackend {
    fn supports_document_start_script(&self) -> bool {
        self.doc_start_supported
    }

    async fn execute_c1_pass(
        &self,
        req: &mangacore::pipeline::CanvasPassRequest,
        _cancel: &CancellationToken,
    ) -> Result<mangacore::pipeline::CanvasPassResult, String> {
        if req.mode == mangacore::pipeline::CanvasPassMode::C1bMinimalHookReload {
            self.c1b_calls.fetch_add(1, Ordering::Relaxed);
            Ok(self.c1b_result.clone())
        } else {
            Ok(self.c1_result.clone())
        }
    }
}

#[tokio::test]
async fn c1_then_c1b_recovers_only_tainted_and_blank_without_regressions() {
    use mangacore::pipeline::{
        C1PipelineOutcome, CanvasCaptureMethod, CanvasFailureReason, CanvasPassResult,
        CapturedCanvasSlice, FailedCanvasItem, run_c1_and_c1b_stages,
    };
    let chapter_url = Url::parse("https://reader.example/series/ch-1").expect("url");
    let staging = std::env::temp_dir().join("rtmaga_phase5_c1_test");
    let cancel = CancellationToken::new();

    let c1_ok_page = CapturedCanvasSlice {
        canvas_index: 0,
        slice_index: 0,
        absolute_top: 100.0,
        file_path: staging.join("c1_0.png"),
        width: 800,
        height: 1200,
        byte_len: 50_000,
        method: CanvasCaptureMethod::C1,
        content_hash: "h0".to_owned(),
        element_key: "cv_0".to_owned(),
    };
    let c1b_recovered_page = CapturedCanvasSlice {
        canvas_index: 1,
        slice_index: 0,
        absolute_top: 1400.0,
        file_path: staging.join("c1b_1.png"),
        width: 800,
        height: 1200,
        byte_len: 52_000,
        method: CanvasCaptureMethod::C1,
        content_hash: "h1".to_owned(),
        element_key: "cv_1".to_owned(),
    };
    let c1b_dup_page = CapturedCanvasSlice {
        canvas_index: 0,
        slice_index: 0,
        absolute_top: 100.0,
        file_path: staging.join("c1b_0_dup.png"),
        width: 800,
        height: 1200,
        byte_len: 50_000,
        method: CanvasCaptureMethod::C1,
        content_hash: "h0".to_owned(),
        element_key: "cv_0".to_owned(),
    };

    let backend = MockCanvasBackend {
        doc_start_supported: true,
        c1_result: CanvasPassResult {
            pages: vec![c1_ok_page],
            failures: vec![
                FailedCanvasItem {
                    canvas_index: 1,
                    reason: CanvasFailureReason::Tainted,
                    detail: "security_error".to_owned(),
                },
                FailedCanvasItem {
                    canvas_index: 2,
                    reason: CanvasFailureReason::Other,
                    detail: "offscreen_canvas".to_owned(),
                },
            ],
            cross_origin_iframe: false,
            cap_exceeded: false,
        },
        c1b_result: CanvasPassResult {
            pages: vec![c1b_dup_page, c1b_recovered_page],
            failures: Vec::new(),
            cross_origin_iframe: false,
            cap_exceeded: false,
        },
        c1b_calls: AtomicUsize::new(0),
    };

    let mut progress_log = Vec::new();
    let outcome = run_c1_and_c1b_stages(
        &backend,
        &chapter_url,
        "TestUA",
        &staging,
        &cancel,
        |saved, _| progress_log.push(saved),
    )
    .await
    .expect("c1+c1b run");

    assert_eq!(backend.c1b_calls.load(Ordering::Relaxed), 1);
    assert_eq!(
        progress_log,
        vec![1, 2],
        "progress must be strictly monotonic"
    );
    match outcome {
        C1PipelineOutcome::NeedsC2 {
            saved_pages,
            remaining_failures,
            used_c1b,
            cap_exceeded,
        } => {
            assert!(used_c1b);
            assert!(!cap_exceeded);
            assert_eq!(
                saved_pages.len(),
                2,
                "must not duplicate canvas 0 on reload"
            );
            assert_eq!(saved_pages[0].method, CanvasCaptureMethod::C1);
            assert_eq!(saved_pages[1].method, CanvasCaptureMethod::C1b);
            assert_eq!(remaining_failures.len(), 1);
            assert_eq!(remaining_failures[0].canvas_index, 2);
            assert_eq!(remaining_failures[0].reason, CanvasFailureReason::Other);
        }
        other => panic!("unexpected c1+c1b outcome: {other:?}"),
    }

    let skip_backend = MockCanvasBackend {
        doc_start_supported: true,
        c1_result: CanvasPassResult {
            pages: Vec::new(),
            failures: vec![FailedCanvasItem {
                canvas_index: 0,
                reason: CanvasFailureReason::Other,
                detail: "worker_canvas".to_owned(),
            }],
            cross_origin_iframe: false,
            cap_exceeded: false,
        },
        c1b_result: CanvasPassResult::default(),
        c1b_calls: AtomicUsize::new(0),
    };
    let skip_outcome = run_c1_and_c1b_stages(
        &skip_backend,
        &chapter_url,
        "TestUA",
        &staging,
        &cancel,
        |_, _| {},
    )
    .await
    .expect("skip c1b");
    assert_eq!(skip_backend.c1b_calls.load(Ordering::Relaxed), 0);
    assert!(matches!(
        skip_outcome,
        C1PipelineOutcome::NeedsC2 {
            used_c1b: false,
            ..
        }
    ));

    let cross_origin_backend = MockCanvasBackend {
        doc_start_supported: true,
        c1_result: CanvasPassResult {
            pages: Vec::new(),
            failures: Vec::new(),
            cross_origin_iframe: true,
            cap_exceeded: false,
        },
        c1b_result: CanvasPassResult::default(),
        c1b_calls: AtomicUsize::new(0),
    };
    let cross_out = run_c1_and_c1b_stages(
        &cross_origin_backend,
        &chapter_url,
        "TestUA",
        &staging,
        &cancel,
        |_, _| {},
    )
    .await
    .expect("cross origin");
    assert!(matches!(
        cross_out,
        C1PipelineOutcome::DirectWebViewFallback { .. }
    ));
}

#[derive(Debug)]
struct MockFullCanvasBackend {
    foreground: bool,
    c1_result: mangacore::pipeline::CanvasPassResult,
    c1b_result: mangacore::pipeline::CanvasPassResult,
    c2_result: mangacore::pipeline::C2PassResult,
    c1_calls: AtomicUsize,
    c2_calls: AtomicUsize,
}

#[async_trait]
impl mangacore::pipeline::CanvasExtractionBackend for MockFullCanvasBackend {
    fn supports_document_start_script(&self) -> bool {
        true
    }

    fn is_app_in_foreground(&self) -> bool {
        self.foreground
    }

    async fn execute_c1_pass(
        &self,
        req: &mangacore::pipeline::CanvasPassRequest,
        _cancel: &CancellationToken,
    ) -> Result<mangacore::pipeline::CanvasPassResult, String> {
        self.c1_calls.fetch_add(1, Ordering::Relaxed);
        if req.mode == mangacore::pipeline::CanvasPassMode::C1bMinimalHookReload {
            Ok(self.c1b_result.clone())
        } else {
            Ok(self.c1_result.clone())
        }
    }

    async fn execute_c2_pass(
        &self,
        _req: &mangacore::pipeline::C2PassRequest,
        _cancel: &CancellationToken,
    ) -> Result<mangacore::pipeline::C2PassResult, String> {
        self.c2_calls.fetch_add(1, Ordering::Relaxed);
        Ok(self.c2_result.clone())
    }
}

#[tokio::test]
async fn c2_policy_mixes_methods_caches_hint_invalidates_stale_hint_and_falls_back_to_c3() {
    use mangacore::pipeline::{
        C2BackgroundStatus, C2PassResult, CanvasCaptureMethod, CanvasChapterOutcome,
        CanvasFailureReason, CanvasMethodHint, CanvasPassResult, CapturedCanvasSlice,
        FailedCanvasItem, StructuralRuleKey, StructuralRuleStore, run_canvas_chapter_policy,
    };

    let url = Url::parse("https://reader.example/series/ch-10").expect("url");
    let key =
        StructuralRuleKey::from_url_and_structure(&url, "canvas:3", "canvas_v1").expect("key");
    let rules = InMemoryStructuralRuleStore::new();
    let staging = std::env::temp_dir().join("rtmaga_phase6_c2_test");
    let cancel = CancellationToken::new();

    let slice = |idx: usize, top: f64, method: CanvasCaptureMethod| CapturedCanvasSlice {
        canvas_index: idx,
        slice_index: 0,
        absolute_top: top,
        file_path: staging.join(format!("p_{idx}.png")),
        width: 800,
        height: 1200,
        byte_len: 40_000,
        method,
        content_hash: format!("h{idx}"),
        element_key: format!("cv_{idx}"),
    };

    let mixed_backend = MockFullCanvasBackend {
        foreground: true,
        c1_result: CanvasPassResult {
            pages: vec![slice(0, 100.0, CanvasCaptureMethod::C1)],
            failures: vec![
                FailedCanvasItem {
                    canvas_index: 1,
                    reason: CanvasFailureReason::Tainted,
                    detail: "tainted".to_owned(),
                },
                FailedCanvasItem {
                    canvas_index: 2,
                    reason: CanvasFailureReason::Other,
                    detail: "worker".to_owned(),
                },
            ],
            cross_origin_iframe: false,
            cap_exceeded: false,
        },
        c1b_result: CanvasPassResult {
            pages: vec![slice(1, 1400.0, CanvasCaptureMethod::C1b)],
            failures: Vec::new(),
            cross_origin_iframe: false,
            cap_exceeded: false,
        },
        c2_result: C2PassResult {
            pages: vec![slice(2, 2700.0, CanvasCaptureMethod::C2)],
            failed_indices: Vec::new(),
            cross_origin_iframe: false,
            cap_exceeded: false,
            background_status: Some(C2BackgroundStatus::Active),
        },
        c1_calls: AtomicUsize::new(0),
        c2_calls: AtomicUsize::new(0),
    };

    let out = run_canvas_chapter_policy(
        &mixed_backend,
        Some(&rules),
        Some(&key),
        &url,
        "TestUA",
        &staging,
        &cancel,
        |_, _, _| {},
    )
    .await
    .expect("mixed policy");

    match out {
        CanvasChapterOutcome::Captured {
            pages,
            winning_hint,
        } => {
            assert_eq!(pages.len(), 3);
            assert_eq!(pages[0].method, CanvasCaptureMethod::C1);
            assert_eq!(pages[1].method, CanvasCaptureMethod::C1b);
            assert_eq!(pages[2].method, CanvasCaptureMethod::C2);
            assert_eq!(winning_hint, CanvasMethodHint::C2);
        }
        other => panic!("unexpected mixed outcome: {other:?}"),
    }
    assert_eq!(
        rules.get(&key).await.and_then(|e| e.canvas_method_hint),
        Some(CanvasMethodHint::C2),
        "must persist winning C2 hint"
    );

    let stale_hint_backend = MockFullCanvasBackend {
        foreground: true,
        c1_result: CanvasPassResult {
            pages: vec![slice(0, 100.0, CanvasCaptureMethod::C1)],
            failures: Vec::new(),
            cross_origin_iframe: false,
            cap_exceeded: false,
        },
        c1b_result: CanvasPassResult::default(),
        c2_result: C2PassResult {
            pages: Vec::new(),
            failed_indices: vec![0],
            cross_origin_iframe: false,
            cap_exceeded: false,
            background_status: Some(C2BackgroundStatus::Active),
        },
        c1_calls: AtomicUsize::new(0),
        c2_calls: AtomicUsize::new(0),
    };
    let recovered = run_canvas_chapter_policy(
        &stale_hint_backend,
        Some(&rules),
        Some(&key),
        &url,
        "TestUA",
        &staging,
        &cancel,
        |_, _, _| {},
    )
    .await
    .expect("stale hint recovery");
    assert_eq!(stale_hint_backend.c2_calls.load(Ordering::Relaxed), 1);
    assert_eq!(stale_hint_backend.c1_calls.load(Ordering::Relaxed), 1);
    assert!(matches!(
        recovered,
        CanvasChapterOutcome::Captured {
            winning_hint: CanvasMethodHint::C1,
            ..
        }
    ));
    assert_eq!(
        rules.get(&key).await.and_then(|e| e.canvas_method_hint),
        Some(CanvasMethodHint::C1)
    );

    let fail_one_rules = InMemoryStructuralRuleStore::new();
    let fail_one_backend = MockFullCanvasBackend {
        foreground: true,
        c1_result: CanvasPassResult {
            pages: vec![slice(0, 100.0, CanvasCaptureMethod::C1)],
            failures: vec![FailedCanvasItem {
                canvas_index: 1,
                reason: CanvasFailureReason::Other,
                detail: "drm".to_owned(),
            }],
            cross_origin_iframe: false,
            cap_exceeded: false,
        },
        c1b_result: CanvasPassResult::default(),
        c2_result: C2PassResult {
            pages: Vec::new(),
            failed_indices: vec![1],
            cross_origin_iframe: false,
            cap_exceeded: false,
            background_status: Some(C2BackgroundStatus::Active),
        },
        c1_calls: AtomicUsize::new(0),
        c2_calls: AtomicUsize::new(0),
    };
    let c3_out = run_canvas_chapter_policy(
        &fail_one_backend,
        Some(&fail_one_rules),
        Some(&key),
        &url,
        "TestUA",
        &staging,
        &cancel,
        |_, _, _| {},
    )
    .await
    .expect("c3 fallback");
    assert!(matches!(c3_out, CanvasChapterOutcome::FallbackToC3 { .. }));
    assert!(
        fail_one_rules.get(&key).await.is_none(),
        "C3 fallback must never write to structural rule cache"
    );

    let bg_timeout_backend = MockFullCanvasBackend {
        foreground: false,
        c1_result: CanvasPassResult {
            pages: Vec::new(),
            failures: vec![FailedCanvasItem {
                canvas_index: 0,
                reason: CanvasFailureReason::Other,
                detail: "needs_c2".to_owned(),
            }],
            cross_origin_iframe: false,
            cap_exceeded: false,
        },
        c1b_result: CanvasPassResult::default(),
        c2_result: C2PassResult {
            pages: Vec::new(),
            failed_indices: vec![0],
            cross_origin_iframe: false,
            cap_exceeded: false,
            background_status: Some(C2BackgroundStatus::InterruptedTimeout),
        },
        c1_calls: AtomicUsize::new(0),
        c2_calls: AtomicUsize::new(0),
    };
    let mut saw_waiting_label = false;
    let bg_out = run_canvas_chapter_policy(
        &bg_timeout_backend,
        None,
        None,
        &url,
        "TestUA",
        &staging,
        &cancel,
        |_, _, status| {
            if status == Some("waiting for app") {
                saw_waiting_label = true;
            }
        },
    )
    .await
    .expect("bg timeout");
    assert!(saw_waiting_label);
    assert!(matches!(
        bg_out,
        CanvasChapterOutcome::InterruptedBackgroundTimeout { .. }
    ));
}
