// Copyright (c) 2025-2026 RtMaga (DUXGVEB). Source-available, not Open Source.
// See LICENSE and COPYRIGHT.md in the repository root for permitted uses and restrictions.

//! Canvas and mixed-rendering orchestration (Part 7A: adapter priority `A1 -> A3 -> A2 -> A4 -> IMG9`,
//! `A5` mixed vertical-slot resolution, 3-round alternation with 60s cap, CVF1–CVF6 canvas frame
//! screening, `PROTECTED_CONTENT` hard-stop boundary, and recipe/failure-report integration).

use std::collections::HashSet;
use std::future::Future;
use std::time::Duration;

use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use url::Url;

use crate::detect::RenderKind;
use crate::diagnostics::{
    AlternationRoundTrace, FailureAttemptTrace, FailureReport, ReasonCode, mask_url_secrets,
};
use crate::network_foundation::registrable_domain;
use crate::pipeline_filter::is_nearly_solid_color_image;
use crate::profile::AdaptiveLayer;
use crate::recipe::{
    PIPELINE_VERSION, Recipe, RecipeProbe, RecipeRenderKind, RecipeRules, RecipeStore,
    RecipeUrlKind, derive_url_path_template, normalize_host_scope,
};
use crate::resolver::inspect_image_bytes;

/// Hard wall-clock budget for the full 3-round MIXED/UNKNOWN alternation (Part 7A.3).
pub const ALTERNATION_TOTAL_TIMEOUT: Duration = Duration::from_secs(60);

/// Default per-session Tier 3 timeout for normal chapters (IMG8).
pub const IMG8_SESSION_TIMEOUT: Duration = Duration::from_secs(25);

/// Extended per-session Tier 3 timeout when a JS challenge is present (IMG8).
pub const IMG8_CHALLENGE_TIMEOUT: Duration = Duration::from_secs(40);

/// Maximum execution time per individual canvas adapter (Part 7A.5).
pub const CANVAS_ADAPTER_TIMEOUT: Duration = Duration::from_secs(20);

/// Maximum wait time to read a single canvas page (Part 7A.5).
pub const CANVAS_PAGE_TIMEOUT: Duration = Duration::from_secs(5);

/// Maximum concurrent canvas reads kept in flight on mobile (Part 7A.5).
pub const MAX_CONCURRENT_CANVAS_READS: usize = 2;

/// Minimum stability settle delay in Alternation Round 2 slow-scroll (Part 7A.3).
pub const ROUND2_STABILITY_WAIT_MS: u64 = 1_000;

/// Minimum vertical overlap fraction (`>= 80%`) for A5 mixed-page resolution to replace an
/// underlying `<img>` placeholder with the overlapping `<canvas>`.
pub const A5_VERTICAL_OVERLAP_THRESHOLD: f32 = 0.80;

/// Canvas & mixed extraction adapter identifiers (Part 7A.2).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
#[non_exhaustive]
pub enum CanvasAdapterId {
    /// A1: Direct `canvas.toBlob` (with `toDataURL` fallback) & band slicing.
    A1DirectRead,
    /// A2: Clean-room `drawImage` rectangle replay compositor (`compose.rs`).
    A2DrawReplay,
    /// A3: Rust CORS proxy header injection for tainted cross-origin canvases.
    A3CorsProxy,
    /// A4: `URL.createObjectURL` / `createImageBitmap` / image fetch blob capture.
    A4BlobCapture,
    /// A5: Mixed `<img>` + `<canvas>` vertical-slot resolution.
    A5MixedResolve,
    /// IMG9: Element-cropped screenshot fallback (strictly forbidden on `PROTECTED_CONTENT`).
    Img9Screenshot,
}

impl CanvasAdapterId {
    /// Stable lowercase identifier recorded in backend-only [`Recipe`] and [`FailureReport`].
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::A1DirectRead => "a1_direct_read",
            Self::A2DrawReplay => "a2_draw_replay",
            Self::A3CorsProxy => "a3_cors_proxy",
            Self::A4BlobCapture => "a4_blob_capture",
            Self::A5MixedResolve => "a5_mixed_resolve",
            Self::Img9Screenshot => "img9_screenshot",
        }
    }
}

/// Ordered canvas adapter chain executed once `RenderKind::Canvas` is confirmed (Part 7A.3).
pub const CANVAS_ADAPTER_PRIORITY: &[CanvasAdapterId] = &[
    CanvasAdapterId::A1DirectRead,
    CanvasAdapterId::A3CorsProxy,
    CanvasAdapterId::A2DrawReplay,
    CanvasAdapterId::A4BlobCapture,
    CanvasAdapterId::Img9Screenshot,
];

/// Media slot in a mixed reader page used by A5 vertical overlap resolution.
#[derive(Debug, Clone, PartialEq)]
pub struct VerticalMediaSlot {
    /// Stable slot identifier (URL for `<img>`, canvas ID for `<canvas>`).
    pub id: String,
    /// `true` for `<canvas>`, `false` for `<img>`.
    pub is_canvas: bool,
    /// Top Y offset in document pixels.
    pub top: f32,
    /// Rendered height in document pixels.
    pub height: f32,
    /// `true` when this slot is known to be blank / empty placeholder.
    pub is_blank: bool,
}

/// A5 (Part 7A.2): Resolves mixed `<img>` and `<canvas>` readers by ordering all slots vertically
/// and dropping any `<img>` placeholder whose vertical span overlaps a non-blank `<canvas>` by
/// at least [`A5_VERTICAL_OVERLAP_THRESHOLD`] (80%).
#[must_use]
pub fn resolve_mixed_vertical_slots_a5(
    img_slots: &[VerticalMediaSlot],
    canvas_slots: &[VerticalMediaSlot],
) -> Vec<VerticalMediaSlot> {
    let mut kept: Vec<VerticalMediaSlot> = Vec::new();

    for img in img_slots {
        if img.height <= 0.0 || img.is_blank {
            continue;
        }
        let replaced_by_canvas = canvas_slots.iter().any(|cv| {
            !cv.is_blank
                && vertical_overlap_ratio(img.top, img.height, cv.top, cv.height)
                    >= A5_VERTICAL_OVERLAP_THRESHOLD
        });
        if !replaced_by_canvas {
            kept.push(img.clone());
        }
    }

    for cv in canvas_slots {
        if cv.height > 0.0 && !cv.is_blank {
            kept.push(cv.clone());
        }
    }

    kept.sort_by(|a, b| a.top.total_cmp(&b.top));
    kept
}

fn vertical_overlap_ratio(a_top: f32, a_h: f32, b_top: f32, b_h: f32) -> f32 {
    if a_h <= 0.0 || b_h <= 0.0 {
        return 0.0;
    }
    let a_bot = a_top + a_h;
    let b_bot = b_top + b_h;
    let overlap = (a_bot.min(b_bot) - a_top.max(b_top)).max(0.0);
    overlap / a_h.min(b_h)
}

/// Raw captured canvas frame handed to CVF1–CVF6 validation.
#[derive(Debug, Clone)]
pub struct CanvasFrameSample {
    /// Zero-based page index.
    pub index: usize,
    /// Encoded PNG/WebP/JPEG bytes (empty when read failed due to taint/protection).
    pub bytes: Vec<u8>,
    /// `true` when Kotlin 2-second frame-hash check saw continuous animation/video changes (CVF2).
    pub animated_changed_after_2s: bool,
    /// `true` when DRM/EME or encrypted canvas (`SecurityError` after A3 + no A2 sources) occurred (CVF6).
    pub protected_content: bool,
}

/// Reason why CVF screening rejected a canvas frame or stopped extraction outright.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub enum CvfRejectionReason {
    /// CVF1: Undecodable image, dimensions `< 200px`, or extreme aspect ratio.
    InvalidOrTiny,
    /// CVF2: Continuously animated/video canvas rejected.
    AnimatedCanvas,
    /// CVF3: Duplicate identical frame hash (e.g. paginated viewer hit last page).
    DuplicateFrame,
    /// CVF4: Blank / nearly solid-color canvas.
    BlankFrame,
    /// CVF5: Frame exceeds 16 MP per-read safety cap.
    ExceedsMegapixelCap,
    /// CVF6: Protected / DRM / unreadable encrypted canvas (hard stop — NEVER run IMG9!).
    ProtectedContent,
}

/// Output of CVF1–CVF6 canvas frame screening.
#[derive(Debug, Clone)]
pub struct CvfScreenResult {
    /// Validated page frames that passed CVF1–CVF6.
    pub accepted: Vec<CanvasFrameSample>,
    /// Rejected `(page_index, reason)` pairs.
    pub rejected: Vec<(usize, CvfRejectionReason)>,
    /// `true` if CVF6 triggered a hard `PROTECTED_CONTENT` stop (forbids IMG9 fallback!).
    pub hard_stop_protected: bool,
}

/// Runs CVF1–CVF6 validation on captured canvas frames (Part 7A.6, R5, 7A.7).
#[must_use]
pub fn screen_canvas_frames_cvf(frames: Vec<CanvasFrameSample>) -> CvfScreenResult {
    let mut accepted = Vec::new();
    let mut rejected = Vec::new();
    let mut seen_hashes: HashSet<[u8; 32]> = HashSet::new();

    for frame in frames {
        // CVF6: Protected/DRM/encrypted canvas hard stop — NEVER fall back to IMG9!
        if frame.protected_content {
            rejected.push((frame.index, CvfRejectionReason::ProtectedContent));
            return CvfScreenResult {
                accepted: Vec::new(),
                rejected,
                hard_stop_protected: true,
            };
        }
        // CVF2: Reject continuously animated canvases.
        if frame.animated_changed_after_2s {
            rejected.push((frame.index, CvfRejectionReason::AnimatedCanvas));
            continue;
        }
        // CVF1: Magic/dimension/aspect check.
        let Ok(info) = inspect_image_bytes(&frame.bytes) else {
            rejected.push((frame.index, CvfRejectionReason::InvalidOrTiny));
            continue;
        };
        if info.width < 200 || info.height < 200 {
            rejected.push((frame.index, CvfRejectionReason::InvalidOrTiny));
            continue;
        }
        let ratio = f64::from(info.width) / f64::from(info.height);
        if !(0.05..=20.0).contains(&ratio) {
            rejected.push((frame.index, CvfRejectionReason::InvalidOrTiny));
            continue;
        }
        // CVF5: 16 MP cap per band read.
        if u64::from(info.width).saturating_mul(u64::from(info.height)) > 16_000_000 {
            rejected.push((frame.index, CvfRejectionReason::ExceedsMegapixelCap));
            continue;
        }
        // CVF4: Blank / solid color rejection.
        if is_nearly_solid_color_image(&frame.bytes) {
            rejected.push((frame.index, CvfRejectionReason::BlankFrame));
            continue;
        }
        // CVF3: Duplicate frame hash rejection (also signals paginated viewer end!).
        let mut hasher = Sha256::new();
        hasher.update(&frame.bytes);
        let digest = hasher.finalize();
        let mut h = [0_u8; 32];
        h.copy_from_slice(&digest);
        if !seen_hashes.insert(h) {
            rejected.push((frame.index, CvfRejectionReason::DuplicateFrame));
            continue;
        }

        accepted.push(frame);
    }

    CvfScreenResult {
        accepted,
        rejected,
        hard_stop_protected: false,
    }
}

/// Execution parameters prepared for each round of the 3-round alternation (Part 7A.3).
#[derive(Debug, Clone, PartialEq, Eq)]
#[expect(
    clippy::struct_excessive_bools,
    reason = "maps 1-to-1 to the 4 independent Part 7A.3 round execution flags"
)]
pub struct AlternationRoundPlan {
    /// 1-based round number (`1`, `2`, or `3`).
    pub round: u8,
    /// Whether Round 2 slow scroll is enabled.
    pub slow_scroll: bool,
    /// Stability wait duration in milliseconds (`0` in R1, `1000` in R2/R3).
    pub stability_wait_ms: u64,
    /// Whether Round 3 uses `LOAD_NO_CACHE` (NEVER calls `clearCache()`).
    pub no_cache: bool,
    /// Whether Round 3 switches to an alternate browser `User-Agent`.
    pub use_alternate_ua: bool,
    /// Whether document-start canvas hooks are injected/reinjected.
    pub hook_enabled: bool,
    /// Ordered adapters allowed in this round.
    pub adapters: Vec<CanvasAdapterId>,
}

/// Outcome returned by the caller-provided round runner closure.
#[derive(Debug, Clone)]
pub struct AlternationRoundOutcome {
    /// Winning adapter when frames were successfully acquired.
    pub winning_adapter: Option<CanvasAdapterId>,
    /// Observed render kind after the round.
    pub observed_render_kind: RenderKind,
    /// Captured frames for CVF1–CVF6 validation (empty if IMG path or failed).
    pub frames: Vec<CanvasFrameSample>,
    /// `true` when protected/DRM content was detected (triggers immediate CVF6 hard stop).
    pub protected_content: bool,
    /// Short neutral diagnostic label for the round.
    pub summary: String,
    /// Number of valid IMG pages acquired on the IMG branch of a mixed/unknown round.
    pub img_pages_found: usize,
}

/// Final outcome of [`run_canvas_or_mixed_orchestration`].
#[derive(Debug, Clone)]
#[non_exhaustive]
pub enum OrchestrationResult {
    /// Extraction succeeded; recipe has been persisted when a `RecipeStore` was supplied.
    Success {
        /// Final detected render kind.
        render_kind: RenderKind,
        /// Winning adapter or `"img_pipeline"` when IMG branch succeeded.
        winning_adapter: Option<CanvasAdapterId>,
        /// Validated canvas frames (empty if IMG branch won).
        frames: Vec<CanvasFrameSample>,
        /// Number of valid IMG pages when IMG branch won.
        img_pages_found: usize,
        /// Round traces executed before succeeding.
        rounds: Vec<AlternationRoundTrace>,
    },
    /// Extraction stopped cleanly (either `PROTECTED_CONTENT`, 3 failed rounds, or 60s timeout)
    /// and produced a ready-to-store R11 [`FailureReport`].
    Failed {
        /// Normalized R11 failure reason code.
        reason_code: ReasonCode,
        /// Populated R11 failure report containing masked URL and all round traces.
        report: FailureReport,
    },
}

/// Runs Part 7A.3 canvas fast-path or 3-round MIXED/UNKNOWN alternation with a strict 60-second
/// wall-clock cap (using injectable `elapsed_fn` so unit tests can verify timing deterministically),
/// CVF1–CVF6 validation, `PROTECTED_CONTENT` hard stop, and backend-only [`RecipeStore`] save.
#[expect(
    clippy::too_many_lines,
    reason = "executes Part 7A.3 canvas fast-path and 3-round alternation with virtual clock, CVF6 stop, recipe save, and R11 failure report"
)]
pub async fn run_canvas_or_mixed_orchestration<F, Fut, C>(
    chapter_url: &Url,
    initial_render_kind: RenderKind,
    recipe_store: Option<&dyn RecipeStore>,
    app_version: &str,
    elapsed_fn: C,
    mut run_round: F,
) -> OrchestrationResult
where
    F: FnMut(AlternationRoundPlan) -> Fut,
    Fut: Future<Output = AlternationRoundOutcome>,
    C: Fn() -> Duration,
{
    let plans: Vec<AlternationRoundPlan> = match initial_render_kind {
        RenderKind::Canvas => vec![AlternationRoundPlan {
            round: 1,
            slow_scroll: false,
            stability_wait_ms: 250,
            no_cache: false,
            use_alternate_ua: false,
            hook_enabled: true,
            adapters: CANVAS_ADAPTER_PRIORITY.to_vec(),
        }],
        RenderKind::Img => vec![AlternationRoundPlan {
            round: 1,
            slow_scroll: false,
            stability_wait_ms: 0,
            no_cache: false,
            use_alternate_ua: false,
            hook_enabled: false,
            adapters: Vec::new(),
        }],
        RenderKind::Mixed => vec![
            AlternationRoundPlan {
                round: 1,
                slow_scroll: false,
                stability_wait_ms: 250,
                no_cache: false,
                use_alternate_ua: false,
                hook_enabled: true,
                adapters: vec![
                    CanvasAdapterId::A5MixedResolve,
                    CanvasAdapterId::A1DirectRead,
                    CanvasAdapterId::A3CorsProxy,
                    CanvasAdapterId::A2DrawReplay,
                    CanvasAdapterId::A4BlobCapture,
                    CanvasAdapterId::Img9Screenshot,
                ],
            },
            AlternationRoundPlan {
                round: 2,
                slow_scroll: true,
                stability_wait_ms: ROUND2_STABILITY_WAIT_MS,
                no_cache: false,
                use_alternate_ua: false,
                hook_enabled: true,
                adapters: CANVAS_ADAPTER_PRIORITY.to_vec(),
            },
            AlternationRoundPlan {
                round: 3,
                slow_scroll: true,
                stability_wait_ms: ROUND2_STABILITY_WAIT_MS,
                no_cache: true,
                use_alternate_ua: true,
                hook_enabled: true,
                adapters: CANVAS_ADAPTER_PRIORITY.to_vec(),
            },
        ],
        RenderKind::Unknown => vec![
            AlternationRoundPlan {
                round: 1,
                slow_scroll: false,
                stability_wait_ms: 250,
                no_cache: false,
                use_alternate_ua: false,
                hook_enabled: true,
                adapters: CANVAS_ADAPTER_PRIORITY.to_vec(),
            },
            AlternationRoundPlan {
                round: 2,
                slow_scroll: true,
                stability_wait_ms: ROUND2_STABILITY_WAIT_MS,
                no_cache: false,
                use_alternate_ua: false,
                hook_enabled: true,
                adapters: CANVAS_ADAPTER_PRIORITY.to_vec(),
            },
            AlternationRoundPlan {
                round: 3,
                slow_scroll: true,
                stability_wait_ms: ROUND2_STABILITY_WAIT_MS,
                no_cache: true,
                use_alternate_ua: true,
                hook_enabled: true,
                adapters: CANVAS_ADAPTER_PRIORITY.to_vec(),
            },
        ],
    };

    let mut round_traces: Vec<AlternationRoundTrace> = Vec::new();
    let mut attempt_traces: Vec<FailureAttemptTrace> = Vec::new();
    let mut timed_out = false;
    let mut last_render_kind = initial_render_kind;

    for plan in plans {
        if elapsed_fn() >= ALTERNATION_TOTAL_TIMEOUT {
            timed_out = true;
            break;
        }
        let round_start = elapsed_fn();
        let outcome = run_round(plan.clone()).await;
        let round_dur_ms =
            u64::try_from(elapsed_fn().saturating_sub(round_start).as_millis()).unwrap_or(0);
        last_render_kind = outcome.observed_render_kind;

        // CVF6 hard stop: PROTECTED_CONTENT never retries and NEVER runs IMG9!
        if outcome.protected_content {
            round_traces.push(AlternationRoundTrace {
                round: plan.round,
                render_kind: outcome.observed_render_kind.as_str().to_owned(),
                outcome: "protected_content".to_owned(),
                duration_ms: round_dur_ms,
            });
            attempt_traces.push(FailureAttemptTrace {
                layer_or_adapter: outcome
                    .winning_adapter
                    .map_or_else(|| "canvas_probe".to_owned(), |a| a.as_str().to_owned()),
                outcome: "protected_content".to_owned(),
                duration_ms: round_dur_ms,
            });
            return OrchestrationResult::Failed {
                reason_code: ReasonCode::ProtectedContent,
                report: build_canvas_failure_report(
                    chapter_url,
                    last_render_kind,
                    ReasonCode::ProtectedContent,
                    attempt_traces,
                    round_traces,
                    app_version,
                ),
            };
        }

        // IMG branch succeeded cleanly in mixed/unknown/img round.
        if outcome.img_pages_found > 0 && outcome.frames.is_empty() {
            round_traces.push(AlternationRoundTrace {
                round: plan.round,
                render_kind: outcome.observed_render_kind.as_str().to_owned(),
                outcome: format!("img_ok:{}", outcome.img_pages_found),
                duration_ms: round_dur_ms,
            });
            save_winning_render_recipe(
                recipe_store,
                chapter_url,
                outcome.observed_render_kind,
                None,
            )
            .await;
            return OrchestrationResult::Success {
                render_kind: outcome.observed_render_kind,
                winning_adapter: None,
                frames: Vec::new(),
                img_pages_found: outcome.img_pages_found,
                rounds: round_traces,
            };
        }

        // Screen captured canvas frames through CVF1–CVF6.
        let cvf = screen_canvas_frames_cvf(outcome.frames);
        if cvf.hard_stop_protected {
            round_traces.push(AlternationRoundTrace {
                round: plan.round,
                render_kind: outcome.observed_render_kind.as_str().to_owned(),
                outcome: "protected_content".to_owned(),
                duration_ms: round_dur_ms,
            });
            return OrchestrationResult::Failed {
                reason_code: ReasonCode::ProtectedContent,
                report: build_canvas_failure_report(
                    chapter_url,
                    last_render_kind,
                    ReasonCode::ProtectedContent,
                    attempt_traces,
                    round_traces,
                    app_version,
                ),
            };
        }

        if !cvf.accepted.is_empty() {
            let win = outcome
                .winning_adapter
                .or(Some(CanvasAdapterId::A1DirectRead));
            round_traces.push(AlternationRoundTrace {
                round: plan.round,
                render_kind: outcome.observed_render_kind.as_str().to_owned(),
                outcome: format!(
                    "canvas_ok:{}:{}",
                    win.map_or("canvas", CanvasAdapterId::as_str),
                    cvf.accepted.len()
                ),
                duration_ms: round_dur_ms,
            });
            save_winning_render_recipe(
                recipe_store,
                chapter_url,
                outcome.observed_render_kind,
                win,
            )
            .await;
            return OrchestrationResult::Success {
                render_kind: outcome.observed_render_kind,
                winning_adapter: win,
                frames: cvf.accepted,
                img_pages_found: outcome.img_pages_found,
                rounds: round_traces,
            };
        }

        round_traces.push(AlternationRoundTrace {
            round: plan.round,
            render_kind: outcome.observed_render_kind.as_str().to_owned(),
            outcome: if outcome.summary.is_empty() {
                "cvf_rejected".to_owned()
            } else {
                outcome.summary.clone()
            },
            duration_ms: round_dur_ms,
        });
        attempt_traces.push(FailureAttemptTrace {
            layer_or_adapter: format!("round_{}", plan.round),
            outcome: if outcome.summary.is_empty() {
                "no_valid_frames".to_owned()
            } else {
                outcome.summary
            },
            duration_ms: round_dur_ms,
        });

        if elapsed_fn() >= ALTERNATION_TOTAL_TIMEOUT {
            timed_out = true;
            break;
        }
    }

    let reason = if timed_out {
        ReasonCode::Timeout
    } else if last_render_kind == RenderKind::Unknown {
        ReasonCode::RenderUnknown
    } else {
        ReasonCode::CanvasUnreadable
    };

    OrchestrationResult::Failed {
        reason_code: reason,
        report: build_canvas_failure_report(
            chapter_url,
            last_render_kind,
            reason,
            attempt_traces,
            round_traces,
            app_version,
        ),
    }
}

async fn save_winning_render_recipe(
    store: Option<&dyn RecipeStore>,
    chapter_url: &Url,
    render_kind: RenderKind,
    adapter: Option<CanvasAdapterId>,
) {
    let Some(store) = store else {
        return;
    };
    let raw_host = chapter_url.host_str().unwrap_or("");
    let domain = registrable_domain(raw_host);
    let host_scope = normalize_host_scope(raw_host);
    let url_template = derive_url_path_template(chapter_url);
    let recipe_render = match render_kind {
        RenderKind::Img => RecipeRenderKind::Img,
        RenderKind::Canvas => RecipeRenderKind::Canvas,
        RenderKind::Mixed => RecipeRenderKind::Mixed,
        RenderKind::Unknown => RecipeRenderKind::Unknown,
    };
    let now = crate::profile::current_profile_ts();
    let id = Recipe::compute_id(
        &domain,
        &host_scope,
        RecipeUrlKind::ChapterReader,
        &url_template,
    );
    let recipe = Recipe {
        id,
        domain,
        host_scope,
        url_kind: RecipeUrlKind::ChapterReader,
        url_template,
        winning_layer: AdaptiveLayer::L8HiddenWebView,
        render_kind: recipe_render,
        adapter_id: adapter.map(|a| a.as_str().to_owned()),
        rules: RecipeRules::default(),
        probes: vec![RecipeProbe {
            css_selector: Some(if render_kind == RenderKind::Img {
                "img".to_owned()
            } else {
                "canvas".to_owned()
            }),
            json_pointer: None,
            min_matches: 1,
        }],
        confidence: 1.0,
        sample_count: 1,
        created_at: now,
        last_verified_at: now,
        consecutive_failures: 0,
        inherited: false,
        pipeline_version: PIPELINE_VERSION,
    };
    let _ = store.upsert(&recipe).await;
}

fn build_canvas_failure_report(
    url: &Url,
    render_kind: RenderKind,
    reason_code: ReasonCode,
    attempts: Vec<FailureAttemptTrace>,
    alternation_rounds: Vec<AlternationRoundTrace>,
    app_version: &str,
) -> FailureReport {
    FailureReport {
        id: format!("fr-canvas-{}", crate::profile::current_profile_ts()),
        timestamp: crate::profile::current_profile_ts(),
        url_masked: mask_url_secrets(url.as_str(), &[]),
        url_kind: "chapter_reader".to_owned(),
        render_kind: render_kind.as_str().to_owned(),
        attempts,
        alternation_rounds,
        reason_code,
        pipeline_version: PIPELINE_VERSION,
        app_version: app_version.to_owned(),
    }
}
