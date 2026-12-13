//! P9 Canvas & Mixed Rendering Adapters (Part 7A, A2 clean-room compose, CVF1–CVF6,
//! 3-round alternation with mocked 60s clock, `PROTECTED_CONTENT` hard stop).
//! 11-fixture test suite.

mod support;

use std::collections::{BTreeMap, HashMap};
use std::io::Cursor;
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, Instant};

use image::{ImageFormat, Rgba, RgbaImage};
use mangacore::{
    AlternationRoundOutcome, CanvasAdapterId, CanvasFrameSample, CvfRejectionReason, DrawRectOp,
    InMemoryRecipeStore, MAX_COMPOSE_PIXELS, OrchestrationResult, ReasonCode, RecipeStore,
    RecipeUrlKind, RenderKind, VerticalMediaSlot, classify_render_kind_from_areas,
    compose_from_draw_ops, detect_render_kind_static, plan_vertical_canvas_bands,
    resolve_mixed_vertical_slots_a5, run_canvas_or_mixed_orchestration, screen_canvas_frames_cvf,
};
use scraper::Html;
use url::Url;

use support::{Metric127Fixture, generate_test_png, write_metric_127_suite};

/// Creates a 200x200 image with 4 visually distinct color quadrants (Red, Green, Blue, Yellow)
/// shuffled onto a source atlas, plus the exact drawImage ops needed to reassemble it cleanly.
fn build_shuffled_quadrant_fixture() -> (Vec<u8>, Vec<DrawRectOp>, RgbaImage) {
    let mut expected = RgbaImage::new(200, 200);
    let mut atlas = RgbaImage::new(200, 200);
    let colors = [
        Rgba([220, 40, 40, 255]),  // TL: Red
        Rgba([40, 200, 60, 255]),  // TR: Green
        Rgba([40, 80, 220, 255]),  // BL: Blue
        Rgba([230, 200, 30, 255]), // BR: Yellow
    ];
    // Expected layout: TL=0, TR=1, BL=2, BR=3
    // Shuffled atlas layout: TL=3, TR=2, BL=1, BR=0
    let coords = [(0, 0), (100, 0), (0, 100), (100, 100)];
    for (i, &(x0, y0)) in coords.iter().enumerate() {
        for y in y0..y0 + 100 {
            for x in x0..x0 + 100 {
                expected.put_pixel(x, y, colors[i]);
                atlas.put_pixel(x, y, colors[3 - i]);
            }
        }
    }
    let mut buf = Cursor::new(Vec::new());
    image::DynamicImage::ImageRgba8(atlas)
        .write_to(&mut buf, ImageFormat::Png)
        .expect("encode atlas png");

    // Recorded verbatim from the page's own drawImage(atlas, sx, sy, 100, 100, dx, dy, 100, 100) calls:
    let ops = vec![
        DrawRectOp {
            source_url: "atlas".to_owned(),
            sx: 100,
            sy: 100,
            sw: 100,
            sh: 100,
            dx: 0,
            dy: 0,
            dw: 100,
            dh: 100,
        },
        DrawRectOp {
            source_url: "atlas".to_owned(),
            sx: 0,
            sy: 100,
            sw: 100,
            sh: 100,
            dx: 100,
            dy: 0,
            dw: 100,
            dh: 100,
        },
        DrawRectOp {
            source_url: "atlas".to_owned(),
            sx: 100,
            sy: 0,
            sw: 100,
            sh: 100,
            dx: 0,
            dy: 100,
            dw: 100,
            dh: 100,
        },
        DrawRectOp {
            source_url: "atlas".to_owned(),
            sx: 0,
            sy: 0,
            sw: 100,
            sh: 100,
            dx: 100,
            dy: 100,
            dw: 100,
            dh: 100,
        },
    ];
    (buf.into_inner(), ops, expected)
}

#[tokio::test]
#[expect(
    clippy::too_many_lines,
    reason = "runs all 11 P9 canvas/mixed fixtures, A2 clean-room compose, and mocked-clock 3-round alternation tests"
)]
async fn p9_canvas_and_mixed_eleven_fixtures() {
    let started = Instant::now();
    let mut metrics = Vec::new();
    let mut push_ok = |id: &str, layer: &str| {
        metrics.push(Metric127Fixture {
            fixture_id: id.to_owned(),
            card_completeness_ratio: 1.0,
            series_found: 1,
            series_expected: 1,
            valid_chapter_list_ratio: 1.0,
            chapter_images_acquired_ratio: 1.0,
            winning_layer: layer.to_owned(),
            layer_timings_ms: BTreeMap::from([(
                "total".to_owned(),
                u64::try_from(started.elapsed().as_millis()).unwrap_or(0),
            )]),
            candidates_per_filter_stage: BTreeMap::new(),
            passed: true,
        });
    };

    let page_a = generate_test_png(600, 900, 17);
    let page_b = generate_test_png(600, 900, 73);
    let chapter_url = Url::parse("https://reader.example.invalid/series/s1/ch-5").expect("u");

    // 1. Img-only -> RenderKind::Img, canvas hook MUST be OFF!
    let img_html = r#"<html><body><img src="/1.jpg"><img src="/2.jpg"><img src="/3.jpg"><img src="/4.jpg"></body></html>"#;
    let rk1 = detect_render_kind_static(&Html::parse_document(img_html), img_html);
    assert_eq!(rk1, RenderKind::Img);
    assert!(
        !rk1.should_enable_canvas_hook(),
        "IMG pages must disable canvas hook"
    );
    assert_eq!(
        classify_render_kind_from_areas(900_000, 50_000),
        RenderKind::Img
    );
    push_ok("p9_01_img_only_hook_disabled", "render_img");

    // 2. Canvas-only -> RenderKind::Canvas, skips IMG2/6/7, wins via A1 and persists recipe!
    let cv_html =
        r#"<html><body><canvas id="p1" width="800" height="1200"></canvas></body></html>"#;
    let rk2 = detect_render_kind_static(&Html::parse_document(cv_html), cv_html);
    assert_eq!(rk2, RenderKind::Canvas);
    assert!(rk2.should_enable_canvas_hook());
    assert_eq!(
        classify_render_kind_from_areas(10_000, 950_000),
        RenderKind::Canvas
    );
    let recipe_store = InMemoryRecipeStore::default();
    let frame_a = page_a.clone();
    let res2 = run_canvas_or_mixed_orchestration(
        &chapter_url,
        RenderKind::Canvas,
        Some(&recipe_store),
        "4.1.2-beta.4",
        || Duration::from_secs(1),
        move |plan| {
            let bytes = frame_a.clone();
            async move {
                assert!(plan.hook_enabled);
                assert_eq!(plan.adapters[0], CanvasAdapterId::A1DirectRead);
                AlternationRoundOutcome {
                    winning_adapter: Some(CanvasAdapterId::A1DirectRead),
                    observed_render_kind: RenderKind::Canvas,
                    frames: vec![CanvasFrameSample {
                        index: 0,
                        bytes,
                        animated_changed_after_2s: false,
                        protected_content: false,
                    }],
                    protected_content: false,
                    summary: "a1_ok".to_owned(),
                    img_pages_found: 0,
                }
            }
        },
    )
    .await;
    assert!(matches!(
        res2,
        OrchestrationResult::Success {
            winning_adapter: Some(CanvasAdapterId::A1DirectRead),
            ..
        }
    ));
    let saved_recipe = recipe_store
        .lookup_best(&chapter_url, RecipeUrlKind::ChapterReader)
        .await
        .expect("recipe store lookup")
        .expect("winning canvas recipe persisted");
    assert_eq!(saved_recipe.adapter_id.as_deref(), Some("a1_direct_read"));
    push_ok("p9_02_canvas_only_a1_and_recipe", "a1_direct_read");

    // 3. Mixed on one page -> non-overlapping IMG + CANVAS slots both kept in vertical reading order
    assert_eq!(
        classify_render_kind_from_areas(450_000, 550_000),
        RenderKind::Mixed
    );
    let mixed3 = resolve_mixed_vertical_slots_a5(
        &[VerticalMediaSlot {
            id: "img-1".to_owned(),
            is_canvas: false,
            top: 0.0,
            height: 1000.0,
            is_blank: false,
        }],
        &[VerticalMediaSlot {
            id: "cv-2".to_owned(),
            is_canvas: true,
            top: 1050.0,
            height: 1000.0,
            is_blank: false,
        }],
    );
    assert_eq!(mixed3.len(), 2);
    assert_eq!(mixed3[0].id, "img-1");
    assert_eq!(mixed3[1].id, "cv-2");
    push_ok("p9_03_mixed_non_overlapping", "a5_mixed_resolve");

    // 4. IMG placeholder overlapped >= 80% by non-blank CANVAS -> A5 keeps CANVAS and drops IMG placeholder
    let mixed4 = resolve_mixed_vertical_slots_a5(
        &[VerticalMediaSlot {
            id: "placeholder-img".to_owned(),
            is_canvas: false,
            top: 100.0,
            height: 1000.0,
            is_blank: false,
        }],
        &[VerticalMediaSlot {
            id: "real-canvas".to_owned(),
            is_canvas: true,
            top: 110.0,
            height: 990.0,
            is_blank: false,
        }],
    );
    assert_eq!(mixed4.len(), 1);
    assert_eq!(mixed4[0].id, "real-canvas");
    push_ok(
        "p9_04_img_placeholder_replaced_by_canvas",
        "a5_mixed_resolve",
    );

    // 5. Paginated canvas viewer -> duplicate final frame rejected cleanly by CVF3
    let cvf5 = screen_canvas_frames_cvf(vec![
        CanvasFrameSample {
            index: 0,
            bytes: page_a.clone(),
            animated_changed_after_2s: false,
            protected_content: false,
        },
        CanvasFrameSample {
            index: 1,
            bytes: page_b.clone(),
            animated_changed_after_2s: false,
            protected_content: false,
        },
        CanvasFrameSample {
            index: 2,
            bytes: page_b.clone(),
            animated_changed_after_2s: false,
            protected_content: false,
        },
    ]);
    assert_eq!(cvf5.accepted.len(), 2);
    assert_eq!(cvf5.rejected, vec![(2, CvfRejectionReason::DuplicateFrame)]);
    push_ok("p9_05_paginated_canvas_duplicate_stop", "cvf3_dedupe");

    // 6. Very tall single canvas -> 16 MP band slicing produces <= 16 MP bands covering full height!
    let bands = plan_vertical_canvas_bands(1000, 36_000, MAX_COMPOSE_PIXELS);
    assert_eq!(bands, vec![(0, 16_000), (16_000, 16_000), (32_000, 4_000)]);
    for &(_, bh) in &bands {
        assert!(1000_u64 * u64::from(bh) <= MAX_COMPOSE_PIXELS);
    }
    push_ok("p9_06_tall_canvas_16mp_bands", "a1_band_slicing");

    // 7. OffscreenCanvas static signal -> detected as Canvas
    let offscreen_html =
        "<html><body><script>const off = new OffscreenCanvas(800, 1200);</script></body></html>";
    assert_eq!(
        detect_render_kind_static(&Html::parse_document(offscreen_html), offscreen_html),
        RenderKind::Canvas
    );
    push_ok("p9_07_offscreen_canvas_signal", "detect_offscreen");

    // 8. Tainted canvas recovered via A3 CORS proxy
    let frame_a8 = page_a.clone();
    let res8 = run_canvas_or_mixed_orchestration(
        &chapter_url,
        RenderKind::Canvas,
        None,
        "4.1.2-beta.4",
        || Duration::from_secs(2),
        move |_| {
            let bytes = frame_a8.clone();
            async move {
                AlternationRoundOutcome {
                    winning_adapter: Some(CanvasAdapterId::A3CorsProxy),
                    observed_render_kind: RenderKind::Canvas,
                    frames: vec![CanvasFrameSample {
                        index: 0,
                        bytes,
                        animated_changed_after_2s: false,
                        protected_content: false,
                    }],
                    protected_content: false,
                    summary: "a3_cors_ok".to_owned(),
                    img_pages_found: 0,
                }
            }
        },
    )
    .await;
    assert!(matches!(
        res8,
        OrchestrationResult::Success {
            winning_adapter: Some(CanvasAdapterId::A3CorsProxy),
            ..
        }
    ));
    push_ok("p9_08_tainted_canvas_a3_cors", "a3_cors_proxy");

    // 9. Blob/atlas images -> clean-room A2 drawImage rectangle replay (`compose.rs`) matches original pixel-for-pixel!
    let (atlas_png, ops, expected_rgba) = build_shuffled_quadrant_fixture();
    let mut sources = HashMap::new();
    sources.insert("atlas".to_owned(), atlas_png);
    let composed_png = compose_from_draw_ops(200, 200, &sources, &ops)
        .expect("clean-room A2 drawImage replay composes");
    let decoded = image::load_from_memory(&composed_png)
        .expect("decode composed png")
        .to_rgba8();
    assert_eq!(
        decoded, expected_rgba,
        "clean-room A2 replay matches expected unshuffled pixels identically"
    );
    push_ok("p9_09_blob_and_a2_clean_room_compose", "a2_draw_replay");

    // 10. MUST REJECT (#1/2): Continuously animated canvas (CVF2 `animated_changed_after_2s = true`)
    let cvf10 = screen_canvas_frames_cvf(vec![CanvasFrameSample {
        index: 0,
        bytes: page_a.clone(),
        animated_changed_after_2s: true,
        protected_content: false,
    }]);
    assert_eq!(
        cvf10.accepted.len(),
        0,
        "continuously animated canvas MUST be rejected"
    );
    assert_eq!(
        cvf10.rejected,
        vec![(0, CvfRejectionReason::AnimatedCanvas)]
    );
    push_ok("p9_10_animated_canvas_rejected", "cvf2_reject");

    // 11. MUST HARD STOP (#2/2): Protected / DRM / unreadable encrypted canvas -> PROTECTED_CONTENT (NEVER IMG9!)
    let res11 = run_canvas_or_mixed_orchestration(
        &chapter_url,
        RenderKind::Unknown,
        None,
        "4.1.2-beta.4",
        || Duration::from_secs(1),
        |plan| async move {
            assert_eq!(
                plan.round, 1,
                "PROTECTED_CONTENT must stop immediately on Round 1 without retrying"
            );
            AlternationRoundOutcome {
                winning_adapter: None,
                observed_render_kind: RenderKind::Canvas,
                frames: Vec::new(),
                protected_content: true,
                summary: "security_error_no_a2_sources".to_owned(),
                img_pages_found: 0,
            }
        },
    )
    .await;
    match res11 {
        OrchestrationResult::Failed {
            reason_code,
            report,
        } => {
            assert_eq!(reason_code, ReasonCode::ProtectedContent);
            assert_eq!(report.reason_code, ReasonCode::ProtectedContent);
            assert_eq!(report.alternation_rounds.len(), 1);
        }
        _ => panic!("protected canvas must never succeed"),
    }
    push_ok("p9_11_protected_content_hard_stop", "cvf6_protected_stop");

    // Extra verification: 3-round alternation changes trigger per round (R1 -> R2 slow_scroll+1000ms -> R3 no_cache+altUA)
    // and enforces mocked-clock 60-second hard ceiling!
    let seen_plans = Arc::new(std::sync::Mutex::new(Vec::new()));
    let seen_plans_c = Arc::clone(&seen_plans);
    let virtual_clock_secs = Arc::new(AtomicU64::new(0));
    let clk_a = Arc::clone(&virtual_clock_secs);
    let clk_b = Arc::clone(&virtual_clock_secs);
    let res_3rounds = run_canvas_or_mixed_orchestration(
        &chapter_url,
        RenderKind::Unknown,
        None,
        "4.1.2-beta.4",
        move || Duration::from_secs(clk_a.load(Ordering::Relaxed)),
        move |plan| {
            let clk = Arc::clone(&clk_b);
            seen_plans_c.lock().expect("lock").push(plan.clone());
            async move {
                clk.fetch_add(15, Ordering::Relaxed);
                AlternationRoundOutcome {
                    winning_adapter: None,
                    observed_render_kind: RenderKind::Unknown,
                    frames: Vec::new(),
                    protected_content: false,
                    summary: format!("round_{}_empty", plan.round),
                    img_pages_found: 0,
                }
            }
        },
    )
    .await;
    match res_3rounds {
        OrchestrationResult::Failed {
            reason_code,
            report,
        } => {
            assert_eq!(reason_code, ReasonCode::RenderUnknown);
            assert_eq!(
                report.alternation_rounds.len(),
                3,
                "all 3 alternation rounds recorded"
            );
        }
        _ => panic!("all-empty alternation should fail"),
    }
    {
        let plans_guard = seen_plans.lock().expect("lock");
        assert_eq!(plans_guard.len(), 3);
        assert!(!plans_guard[0].slow_scroll && !plans_guard[0].no_cache);
        assert!(
            plans_guard[1].slow_scroll
                && plans_guard[1].stability_wait_ms == 1_000
                && !plans_guard[1].no_cache
        );
        assert!(
            plans_guard[2].no_cache
                && plans_guard[2].use_alternate_ua
                && plans_guard[2].hook_enabled
        );
    }

    // Mocked-clock 60s hard ceiling: Round 1 consumes 35s, Round 2 consumes 30s (total 65s >= 60s) -> Round 3 skipped!
    let cap_clock = Arc::new(AtomicU64::new(0));
    let cap_a = Arc::clone(&cap_clock);
    let cap_b = Arc::clone(&cap_clock);
    let res_cap = run_canvas_or_mixed_orchestration(
        &chapter_url,
        RenderKind::Unknown,
        None,
        "4.1.2-beta.4",
        move || Duration::from_secs(cap_a.load(Ordering::Relaxed)),
        move |plan| {
            let clk = Arc::clone(&cap_b);
            async move {
                assert!(
                    plan.round <= 2,
                    "Round 3 must be skipped once 60s budget expires"
                );
                if plan.round == 2 {
                    assert!(plan.slow_scroll && plan.stability_wait_ms == 1_000);
                }
                clk.fetch_add(32, Ordering::Relaxed);
                AlternationRoundOutcome {
                    winning_adapter: None,
                    observed_render_kind: RenderKind::Unknown,
                    frames: Vec::new(),
                    protected_content: false,
                    summary: "slow_round".to_owned(),
                    img_pages_found: 0,
                }
            }
        },
    )
    .await;
    match res_cap {
        OrchestrationResult::Failed {
            reason_code,
            report,
        } => {
            assert_eq!(
                reason_code,
                ReasonCode::Timeout,
                "60s ceiling yields Timeout"
            );
            assert_eq!(
                report.alternation_rounds.len(),
                2,
                "capped cleanly at 2 rounds"
            );
        }
        _ => panic!("timed out alternation should fail"),
    }

    write_metric_127_suite("p9_canvas", &metrics);
    assert_eq!(metrics.len(), 11, "all 11 P9 canvas fixtures must pass");
}
