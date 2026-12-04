//! Tier 1 (`Lite`) compact on-device OCR, speech-bubble detection, and offline NMT backend.
//!
//! - **Android**: delegates to `AiRuntimePlugin` (`ONNX Runtime` XNNPACK/NNAPI + `ML Kit Translate`).
//! - **Windows/Desktop**: uses statically linked `ort` (`DirectML` EP with automatic CPU fallback)
//!   for `PP-OCRv6_tiny` `DBNet` detection + per-line CTC recognition + speech-bubble clustering +
//!   offline `OPUS-MT` ONNX neural machine translation (with automatic English pivot chains such as
//!   `ja -> en -> vi`), plus a pure-Rust speech-bubble contour fallback for Bubble Auto-Zoom.

use std::collections::VecDeque;
#[cfg(not(target_os = "android"))]
use std::collections::{HashMap, HashSet};
use std::path::Path;
#[cfg(not(target_os = "android"))]
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
#[cfg(not(target_os = "android"))]
use std::sync::{Arc, Mutex as StdMutex};
use std::time::Duration;

use image::RgbImage;
use tauri::AppHandle;
#[cfg(not(target_os = "android"))]
use tauri::Manager;
use tokio::sync::watch;

use crate::error::AppError;
use crate::services::ai::engine::{BackendPageResult, InferenceRequest};
#[cfg(target_os = "android")]
use crate::services::ai::llama_tier2::write_temp_inference_jpeg;
use crate::services::ai::manifest::{TIER1_OCR_DET, TIER1_OCR_DICT, TIER1_OCR_REC, total_bytes};
#[cfg(not(target_os = "android"))]
use crate::services::ai::nmt_opus::{
    OpusMtSession, build_opus_pack_view, detect_script_language, is_opus_pack_installed,
    resolve_opus_pack_chain,
};
#[cfg(not(target_os = "android"))]
use crate::services::ai::preprocess::normalized_to_pixel;
use crate::services::ai::preprocess::pixel_to_normalized;
#[cfg(target_os = "android")]
use crate::services::ai::preprocess::validate_normalized_bbox;
use crate::services::ai::{AiNmtPackView, TranslatedRegionView};

/// `DBNet` binary probability threshold for text region masks.
#[cfg(any(not(target_os = "android"), test))]
const DBNET_PROB_THRESHOLD: f32 = 0.30;

/// `DBNet` unclip expansion ratio applied around tight text connected components.
#[cfg(any(not(target_os = "android"), test))]
const DBNET_UNCLIP_PAD_RATIO: f64 = 0.16;

/// Maximum input side for `DBNet` `PP-OCRv6_tiny_det` (rounded to multiple of 32).
#[cfg(not(target_os = "android"))]
const DBNET_MAX_SIDE: u32 = 768;

/// Fixed input height for `PP-OCRv6_tiny_rec`.
#[cfg(not(target_os = "android"))]
const REC_TARGET_HEIGHT: u32 = 48;

/// Maximum input width for `PP-OCRv6_tiny_rec` text line crops.
#[cfg(not(target_os = "android"))]
const REC_MAX_WIDTH: u32 = 384;

/// Maximum grid side for the pure-Rust luminance speech-bubble detector fallback.
const FALLBACK_GRID_MAX: u32 = 384;

/// Luminance threshold (`0..=255`) classifying bright speech-bubble interiors.
const BUBBLE_BRIGHT_LUMA: u8 = 224;

/// Luminance threshold (`0..=255`) classifying dark ink strokes inside bubbles.
const BUBBLE_INK_LUMA: u8 = 115;

#[cfg(not(target_os = "android"))]
struct OrtTier1Runtime {
    env: ort::environment::Environment,
    det_session: ort::session::Session,
    rec_session: Option<ort::session::Session>,
    rec_init_error: Option<String>,
    dict: Vec<String>,
    nmt_sessions: HashMap<String, OpusMtSession>,
}

#[cfg(not(target_os = "android"))]
impl std::fmt::Debug for OrtTier1Runtime {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("OrtTier1Runtime")
            .field("has_rec_session", &self.rec_session.is_some())
            .field("dict_len", &self.dict.len())
            .field("loaded_nmt_packs", &self.nmt_sessions.len())
            .finish_non_exhaustive()
    }
}

/// Manages Tier 1 (`Lite`) OCR, speech-bubble detection, offline NMT, and immediate hard-unload.
#[derive(Debug)]
pub(crate) struct Tier1OnnxBackend {
    loaded: AtomicBool,
    #[cfg(not(target_os = "android"))]
    runtime: Arc<StdMutex<Option<OrtTier1Runtime>>>,
}

impl Tier1OnnxBackend {
    /// Creates an idle Tier 1 backend with zero sessions loaded in RAM.
    pub(crate) fn new() -> Self {
        Self {
            loaded: AtomicBool::new(false),
            #[cfg(not(target_os = "android"))]
            runtime: Arc::new(StdMutex::new(None)),
        }
    }

    /// Returns `true` when native ONNX Runtime sessions are currently loaded in memory.
    pub(crate) fn is_loaded(&self) -> bool {
        self.loaded.load(Ordering::Relaxed)
    }

    /// Computes actual on-disk bytes of Tier 1 model files (or bundled budget estimate on Android).
    pub(crate) fn installed_bytes(storage_root: &Path, app: Option<&AppHandle>) -> u64 {
        #[cfg(target_os = "android")]
        {
            let _ = (storage_root, app);
            total_bytes(&[TIER1_OCR_DET, TIER1_OCR_REC, TIER1_OCR_DICT])
        }

        #[cfg(not(target_os = "android"))]
        {
            let Some(dir) = locate_tier1_model_dir(storage_root, app) else {
                return 0;
            };
            let mut sum = 0_u64;
            for name in ["det.onnx", "rec.onnx", "inference.yml"] {
                if let Ok(meta) = std::fs::metadata(dir.join(name)) {
                    sum = sum.saturating_add(meta.len());
                }
            }
            if sum == 0 {
                total_bytes(&[TIER1_OCR_DET, TIER1_OCR_REC, TIER1_OCR_DICT])
            } else {
                sum
            }
        }
    }

    /// Runs Tier 1 bubble detection (`DetectOnly`) or OCR + offline translation on `req.page`.
    ///
    /// # Errors
    ///
    /// Returns [`AppError`] only on fatal I/O or unrecoverable platform bridge failures.
    pub(crate) async fn infer_page(
        &self,
        req: &InferenceRequest<'_>,
        cancel_rx: watch::Receiver<u64>,
        expected_gen: u64,
    ) -> Result<Option<BackendPageResult>, AppError> {
        if *cancel_rx.borrow() != expected_gen {
            return Ok(None);
        }

        #[cfg(target_os = "android")]
        {
            self.infer_android(req, cancel_rx, expected_gen).await
        }

        #[cfg(not(target_os = "android"))]
        {
            self.infer_desktop(req, cancel_rx, expected_gen).await
        }
    }

    /// Runs `PP-OCRv6_tiny` detection + recognition only (without NMT translation) and returns
    /// raw OCR boxes suitable for Tier 2 caching and spatial clustering.
    ///
    /// Returns `Ok(None)` when cancelled before completion.
    ///
    /// # Errors
    ///
    /// Returns [`AppError`] on fatal I/O or unrecoverable platform bridge failures.
    #[expect(
        clippy::too_many_lines,
        reason = "handles Android JNI bridge, desktop ONNX inference, and cancellation guards"
    )]
    pub(crate) async fn extract_ocr_boxes(
        &self,
        req: &InferenceRequest<'_>,
        cancel_rx: watch::Receiver<u64>,
        expected_gen: u64,
    ) -> Result<Option<(u32, u32, Vec<crate::services::ai::clustering::RawOcrBox>)>, AppError> {
        if *cancel_rx.borrow() != expected_gen {
            return Ok(None);
        }

        #[cfg(target_os = "android")]
        {
            if let Some(handle) = req.app {
                let tmp_file = write_temp_inference_jpeg(req.temp_dir, req.page).await?;
                self.loaded.store(true, Ordering::Relaxed);
                let h = handle.clone();
                let img_path = tmp_file.path().to_path_buf();
                let focus_y = req.focus_y;

                let lines = tokio::task::spawn_blocking(move || {
                    crate::android_env::recognize_tier1_ocr_only(&h, &img_path, Some(focus_y))
                })
                .await
                .map_err(|e| AppError::Internal {
                    message: format!("Android Tier 1 OCR worker failed: {e}"),
                })??;

                if *cancel_rx.borrow() != expected_gen {
                    return Ok(None);
                }

                let boxes = lines
                    .into_iter()
                    .filter_map(|l| {
                        let bbox = validate_normalized_bbox(l.bbox)?;
                        let text = l.text.trim().to_owned();
                        if text.is_empty() {
                            return None;
                        }
                        Some(crate::services::ai::clustering::RawOcrBox {
                            bbox,
                            text,
                            confidence: if l.confidence > 0.0 {
                                l.confidence.clamp(0.0, 1.0)
                            } else {
                                0.88
                            },
                        })
                    })
                    .collect();
                drop(tmp_file);
                return Ok(Some((
                    req.page.original_width,
                    req.page.original_height,
                    boxes,
                )));
            }
        }

        #[cfg(not(target_os = "android"))]
        {
            let Some(model_dir) = locate_tier1_model_dir(req.storage_root, req.app) else {
                return Err(AppError::NotFound {
                    message: "OCR model files (ai-lite/det.onnx) are not installed".to_owned(),
                });
            };
            let rt_arc = Arc::clone(&self.runtime);
            let rgb = req.page.rgb.clone();
            let focus_y = req.focus_y;
            let raw_boxes = tokio::task::spawn_blocking(move || {
                desktop_extract_ocr_boxes(&rt_arc, &model_dir, &rgb, focus_y)
            })
            .await
            .map_err(|e| AppError::Internal {
                message: format!("Tier 1 OCR worker failed: {e}"),
            })??;
            if *cancel_rx.borrow() != expected_gen {
                return Ok(None);
            }
            self.loaded.store(true, Ordering::Relaxed);
            Ok(Some((
                req.page.original_width,
                req.page.original_height,
                raw_boxes,
            )))
        }

        #[cfg(target_os = "android")]
        {
            let Some(res) = self.infer_page(req, cancel_rx, expected_gen).await? else {
                return Ok(None);
            };
            let boxes = res
                .regions
                .into_iter()
                .filter_map(|r| {
                    let text = r.source_text.unwrap_or(r.text);
                    if text.trim().is_empty() {
                        None
                    } else {
                        Some(crate::services::ai::clustering::RawOcrBox {
                            bbox: r.bbox,
                            text,
                            confidence: r.confidence,
                        })
                    }
                })
                .collect();
            Ok(Some((
                req.page.original_width,
                req.page.original_height,
                boxes,
            )))
        }
    }

    #[cfg(target_os = "android")]
    async fn infer_android(
        &self,
        req: &InferenceRequest<'_>,
        cancel_rx: watch::Receiver<u64>,
        expected_gen: u64,
    ) -> Result<Option<BackendPageResult>, AppError> {
        let detect_only = req.mode.is_detect_only();
        if let Some(handle) = req.app {
            let tmp_file = write_temp_inference_jpeg(req.temp_dir, req.page).await?;
            self.loaded.store(true, Ordering::Relaxed);
            let h = handle.clone();
            let img_path = tmp_file.path().to_path_buf();
            let focus_y = req.focus_y;

            let detected = tokio::task::spawn_blocking(move || {
                crate::android_env::detect_tier1_bubble_groups(&h, &img_path, focus_y)
            })
            .await
            .map_err(|e| AppError::Internal {
                message: format!("Android Tier 1 detector worker failed: {e}"),
            })??;

            if *cancel_rx.borrow() != expected_gen {
                drop(tmp_file);
                return Ok(None);
            }

            let valid_groups: Vec<crate::android_env::AndroidBubbleGroup> = detected
                .groups
                .into_iter()
                .filter_map(|mut g| {
                    g.bbox = validate_normalized_bbox(g.bbox)?;
                    Some(g)
                })
                .collect();

            if detect_only && valid_groups.is_empty() {
                drop(tmp_file);
                let rgb = req.page.rgb.clone();
                let boxes =
                    tokio::task::spawn_blocking(move || detect_speech_bubbles_fallback(&rgb))
                        .await
                        .map_err(|e| AppError::Internal {
                            message: format!("bubble detector task failed: {e}"),
                        })?;
                return Ok(Some(BackendPageResult {
                    regions: fallback_boxes_to_regions(boxes),
                    missing_nmt_packs: Vec::new(),
                    error: None,
                }));
            }

            if valid_groups.is_empty() || detect_only {
                drop(tmp_file);
                let regions = valid_groups
                    .into_iter()
                    .enumerate()
                    .map(|(idx, g)| TranslatedRegionView {
                        id: u32::try_from(idx.saturating_add(1)).unwrap_or(u32::MAX),
                        text: String::new(),
                        source_text: None,
                        bbox: g.bbox,
                        rect: crate::services::ai::NormalizedRect {
                            x: f32::from(g.bbox[0]) / 1000.0,
                            y: f32::from(g.bbox[1]) / 1000.0,
                            w: f32::from(g.bbox[2].saturating_sub(g.bbox[0])) / 1000.0,
                            h: f32::from(g.bbox[3].saturating_sub(g.bbox[1])) / 1000.0,
                        },
                        role: crate::services::ai::BubbleRole::Dialogue,
                        confidence: 0.88,
                    })
                    .collect();
                return Ok(Some(BackendPageResult {
                    regions,
                    missing_nmt_packs: Vec::new(),
                    error: detected.error.filter(|s| !s.trim().is_empty()),
                }));
            }

            let mut regions: Vec<TranslatedRegionView> = valid_groups
                .iter()
                .enumerate()
                .map(|(idx, g)| TranslatedRegionView {
                    id: u32::try_from(idx.saturating_add(1)).unwrap_or(u32::MAX),
                    text: String::new(),
                    source_text: None,
                    bbox: g.bbox,
                    rect: crate::services::ai::NormalizedRect {
                        x: f32::from(g.bbox[0]) / 1000.0,
                        y: f32::from(g.bbox[1]) / 1000.0,
                        w: f32::from(g.bbox[2].saturating_sub(g.bbox[0])) / 1000.0,
                        h: f32::from(g.bbox[3].saturating_sub(g.bbox[1])) / 1000.0,
                    },
                    role: crate::services::ai::BubbleRole::Dialogue,
                    confidence: 0.88,
                })
                .collect();

            if let Some(cb) = &req.on_partial {
                cb(regions.clone());
            }

            let mut first_error: Option<String> = detected.error.filter(|s| !s.trim().is_empty());
            let mut cursor = 0_usize;
            for chunk in valid_groups.chunks(2) {
                if *cancel_rx.borrow() != expected_gen {
                    drop(tmp_file);
                    return Ok(None);
                }
                let h_chunk = handle.clone();
                let img_chunk = tmp_file.path().to_path_buf();
                let lang_chunk = req.target_lang.to_owned();
                let chunk_vec = chunk.to_vec();
                let reply = tokio::task::spawn_blocking(move || {
                    crate::android_env::translate_tier1_bubble_chunk(
                        &h_chunk,
                        &img_chunk,
                        &lang_chunk,
                        &chunk_vec,
                    )
                })
                .await
                .map_err(|e| AppError::Internal {
                    message: format!("Android Tier 1 chunk worker failed: {e}"),
                })??;

                if *cancel_rx.borrow() != expected_gen {
                    drop(tmp_file);
                    return Ok(None);
                }

                if let Some(err) = reply.error.filter(|s| !s.trim().is_empty())
                    && first_error.is_none()
                {
                    first_error = Some(err);
                }

                for (offset, item) in reply.regions.into_iter().enumerate() {
                    if let Some(slot) = regions.get_mut(cursor + offset) {
                        slot.text = item.text;
                        slot.source_text = item.source_text.filter(|s| !s.is_empty());
                    }
                }

                if !reply.missing_languages.is_empty() {
                    drop(tmp_file);
                    let missing_nmt_packs: Vec<AiNmtPackView> = reply
                        .missing_languages
                        .into_iter()
                        .map(|code| {
                            crate::services::ai::engine::android_mlkit_pack_view(&code, false, None)
                        })
                        .collect();
                    return Ok(Some(BackendPageResult {
                        regions,
                        missing_nmt_packs,
                        error: first_error,
                    }));
                }

                if let Some(cb) = &req.on_partial {
                    cb(regions.clone());
                }

                cursor = cursor.saturating_add(chunk.len());
                if cursor < valid_groups.len() {
                    tokio::time::sleep(Duration::from_millis(28)).await;
                }
            }

            drop(tmp_file);
            return Ok(Some(BackendPageResult {
                regions,
                missing_nmt_packs: Vec::new(),
                error: first_error,
            }));
        }

        let rgb = req.page.rgb.clone();
        let boxes = tokio::task::spawn_blocking(move || detect_speech_bubbles_fallback(&rgb))
            .await
            .map_err(|e| AppError::Internal {
                message: format!("bubble detector task failed: {e}"),
            })?;
        Ok(Some(BackendPageResult {
            regions: fallback_boxes_to_regions(boxes),
            missing_nmt_packs: Vec::new(),
            error: None,
        }))
    }

    #[cfg(not(target_os = "android"))]
    async fn infer_desktop(
        &self,
        req: &InferenceRequest<'_>,
        cancel_rx: watch::Receiver<u64>,
        expected_gen: u64,
    ) -> Result<Option<BackendPageResult>, AppError> {
        let detect_only = req.mode.is_detect_only();
        let mut init_error: Option<String> = None;

        if let Some(model_dir) = locate_tier1_model_dir(req.storage_root, req.app) {
            let rt_arc = Arc::clone(&self.runtime);
            let rgb_det = req.page.rgb.clone();
            let focus_y = req.focus_y;
            let det_out = tokio::task::spawn_blocking(move || {
                desktop_detect_bubble_groups(&rt_arc, &model_dir, &rgb_det, focus_y)
            })
            .await
            .map_err(|e| AppError::Internal {
                message: format!("Tier 1 detection worker failed: {e}"),
            })?;

            if *cancel_rx.borrow() != expected_gen {
                return Ok(None);
            }

            match det_out {
                Ok(groups) if !groups.is_empty() => {
                    self.loaded.store(true, Ordering::Relaxed);
                    return self
                        .stream_desktop_bubble_groups(req, groups, &cancel_rx, expected_gen)
                        .await;
                }
                Ok(_) => {
                    self.loaded.store(true, Ordering::Relaxed);
                    if !detect_only {
                        return Ok(Some(BackendPageResult {
                            regions: Vec::new(),
                            missing_nmt_packs: Vec::new(),
                            error: None,
                        }));
                    }
                }
                Err(err) => {
                    init_error = Some(err.to_string());
                }
            }
        } else if !detect_only {
            init_error = Some(
                "Built-in Lite OCR models (ai-lite/det.onnx) were not found in application resources"
                    .to_owned(),
            );
        }

        if *cancel_rx.borrow() != expected_gen {
            return Ok(None);
        }

        // In DetectOnly mode, fall back cleanly to pure-Rust luminance speech-bubble detection.
        let rgb = req.page.rgb.clone();
        let boxes = tokio::task::spawn_blocking(move || detect_speech_bubbles_fallback(&rgb))
            .await
            .map_err(|e| AppError::Internal {
                message: format!("bubble detector task failed: {e}"),
            })?;
        if *cancel_rx.borrow() != expected_gen {
            return Ok(None);
        }

        Ok(Some(BackendPageResult {
            regions: fallback_boxes_to_regions(boxes),
            missing_nmt_packs: Vec::new(),
            error: if detect_only { None } else { init_error },
        }))
    }

    #[cfg(not(target_os = "android"))]
    async fn stream_desktop_bubble_groups(
        &self,
        req: &InferenceRequest<'_>,
        groups: Vec<BubbleGroupEntry>,
        cancel_rx: &watch::Receiver<u64>,
        expected_gen: u64,
    ) -> Result<Option<BackendPageResult>, AppError> {
        let mut regions: Vec<TranslatedRegionView> = groups
            .iter()
            .enumerate()
            .map(|(idx, (bbox, _))| TranslatedRegionView {
                text: String::new(),
                source_text: None,
                bbox: *bbox,
                confidence: 0.88,
                id: u32::try_from(idx.saturating_add(1)).unwrap_or(u32::MAX),
                rect: crate::services::ai::clustering::bbox_u16_to_normalized_rect(*bbox),
                role: crate::services::ai::BubbleRole::default(),
            })
            .collect();

        if req.mode.is_detect_only() {
            return Ok(Some(BackendPageResult {
                regions,
                missing_nmt_packs: Vec::new(),
                error: None,
            }));
        }

        if let Some(cb) = &req.on_partial {
            cb(regions.clone());
        }

        let mut first_error: Option<String> = None;
        let total_groups = groups.len();
        for (idx, (_bbox, member_lines)) in groups.into_iter().enumerate() {
            if *cancel_rx.borrow() != expected_gen {
                return Ok(None);
            }
            let rt_step = Arc::clone(&self.runtime);
            let rgb_step = req.page.rgb.clone();
            let storage_step = req.storage_root.to_path_buf();
            let lang_step = req.target_lang.to_owned();
            let step = tokio::task::spawn_blocking(move || {
                desktop_translate_single_bubble(
                    &rt_step,
                    &rgb_step,
                    &storage_step,
                    &lang_step,
                    &member_lines,
                )
            })
            .await
            .map_err(|e| AppError::Internal {
                message: format!("Tier 1 bubble worker failed: {e}"),
            })?;

            if *cancel_rx.borrow() != expected_gen {
                return Ok(None);
            }

            if let Some(slot) = regions.get_mut(idx) {
                slot.text = step.translated;
                slot.source_text = step.source_text;
                slot.confidence = step.confidence;
            }
            if first_error.is_none() && step.error.is_some() {
                first_error = step.error;
            }
            if !step.missing_packs.is_empty() {
                return Ok(Some(BackendPageResult {
                    regions,
                    missing_nmt_packs: step.missing_packs,
                    error: first_error,
                }));
            }

            if let Some(cb) = &req.on_partial {
                cb(regions.clone());
            }
            if idx + 1 < total_groups {
                tokio::time::sleep(Duration::from_millis(16)).await;
            }
        }

        Ok(Some(BackendPageResult {
            regions,
            missing_nmt_packs: Vec::new(),
            error: first_error,
        }))
    }

    /// Signals cancellation of active Tier 1 work.
    pub(crate) fn cancel_active(&self, app: Option<&AppHandle>) {
        #[cfg(target_os = "android")]
        if let Some(handle) = app {
            crate::android_env::cancel_active_ai_jobs(handle);
        }
        #[cfg(not(target_os = "android"))]
        let _ = (self, app);
    }

    /// Hard-unloads all Tier 1 native ONNX Runtime sessions, NMT models, and dictionaries.
    pub(crate) async fn hard_unload(&self, app: Option<&AppHandle>) {
        #[cfg(not(target_os = "android"))]
        {
            let _ = app;
            let rt_arc = Arc::clone(&self.runtime);
            let _ = tokio::task::spawn_blocking(move || {
                if let Ok(mut guard) = rt_arc.lock() {
                    *guard = None;
                }
            })
            .await;
        }
        #[cfg(target_os = "android")]
        if let Some(handle) = app {
            let _ = crate::android_env::hard_unload_all_ai(handle);
        }
        self.loaded.store(false, Ordering::Relaxed);
    }
}

/// Grouped speech bubble bounding box paired with its member `DBNet` text-line boxes.
#[cfg(any(not(target_os = "android"), test))]
type BubbleGroupEntry = ([u16; 4], Vec<[u16; 4]>);

/// Sorts speech-bubble items by vertical distance from the reader's current viewport center
/// (`focus_y` in `0..=1000`), breaking ties in traditional top-to-bottom / right-to-left order.
#[cfg(any(not(target_os = "android"), test))]
pub(crate) fn sort_by_focus_y<T>(items: &mut [T], bbox_of: impl Fn(&T) -> [u16; 4], focus_y: u16) {
    items.sort_by(|a, b| {
        let ba = bbox_of(a);
        let bb = bbox_of(b);
        let cy_a = u32::midpoint(u32::from(ba[1]), u32::from(ba[3]));
        let cy_b = u32::midpoint(u32::from(bb[1]), u32::from(bb[3]));
        let dist_a = cy_a.abs_diff(u32::from(focus_y));
        let dist_b = cy_b.abs_diff(u32::from(focus_y));
        dist_a
            .cmp(&dist_b)
            .then_with(|| ba[1].cmp(&bb[1]))
            .then_with(|| bb[0].cmp(&ba[0]))
    });
}

#[cfg(any(not(target_os = "android"), test))]
pub(crate) fn group_line_boxes_into_bubble_groups(
    boxes: &[[u16; 4]],
    focus_y: u16,
) -> Vec<BubbleGroupEntry> {
    if boxes.is_empty() {
        return Vec::new();
    }
    let mut groups: Vec<Vec<[u16; 4]>> = boxes.iter().map(|&b| vec![b]).collect();
    let mut group_boxes: Vec<[u16; 4]> = boxes.to_vec();

    let mut changed = true;
    while changed {
        changed = false;
        let mut i = 0_usize;
        while i < groups.len() {
            let mut j = i + 1;
            while j < groups.len() {
                if boxes_belong_to_same_bubble(group_boxes[i], group_boxes[j]) {
                    let other_lines = groups.remove(j);
                    let other_box = group_boxes.remove(j);
                    groups[i].extend(other_lines);
                    group_boxes[i][0] = group_boxes[i][0].min(other_box[0]);
                    group_boxes[i][1] = group_boxes[i][1].min(other_box[1]);
                    group_boxes[i][2] = group_boxes[i][2].max(other_box[2]);
                    group_boxes[i][3] = group_boxes[i][3].max(other_box[3]);
                    changed = true;
                } else {
                    j += 1;
                }
            }
            i += 1;
        }
    }

    let mut combined: Vec<BubbleGroupEntry> = group_boxes.into_iter().zip(groups).collect();
    sort_by_focus_y(&mut combined, |entry| entry.0, focus_y);
    combined.truncate(28);
    combined
}

#[cfg(not(target_os = "android"))]
struct DesktopBubbleStep {
    translated: String,
    source_text: Option<String>,
    confidence: f32,
    missing_packs: Vec<AiNmtPackView>,
    error: Option<String>,
}

#[cfg(not(target_os = "android"))]
fn desktop_extract_ocr_boxes(
    runtime: &StdMutex<Option<OrtTier1Runtime>>,
    model_dir: &Path,
    rgb: &RgbImage,
    focus_y: u16,
) -> Result<Vec<crate::services::ai::clustering::RawOcrBox>, AppError> {
    let mut guard = runtime.lock().map_err(|_| AppError::Internal {
        message: "Tier 1 ONNX runtime mutex poisoned".to_owned(),
    })?;
    if guard.is_none() {
        *guard = Some(try_init_ort_runtime(model_dir)?);
    }
    let Some(rt) = guard.as_mut() else {
        return Ok(Vec::new());
    };
    if rt.rec_session.is_none() {
        return Err(AppError::Internal {
            message: rt.rec_init_error.clone().unwrap_or_else(|| {
                "OCR recognition model (ai-lite/rec.onnx) failed to load".to_owned()
            }),
        });
    }
    if rt.dict.len() <= 2 {
        return Err(AppError::Internal {
            message: "OCR character dictionary (ai-lite/inference.yml) is missing or empty"
                .to_owned(),
        });
    }
    let line_boxes = run_ort_dbnet_det(&mut rt.det_session, rgb)?;
    let groups = group_line_boxes_into_bubble_groups(&line_boxes, focus_y);
    let mut out = Vec::with_capacity(groups.len());
    for (bbox, member_lines) in groups {
        let (joined, confidence) = recognize_ordered_bubble_lines(rt, rgb, &member_lines);
        if !joined.trim().is_empty() {
            out.push(crate::services::ai::clustering::RawOcrBox {
                bbox,
                text: joined,
                confidence,
            });
        }
    }
    Ok(out)
}

#[cfg(not(target_os = "android"))]
fn desktop_detect_bubble_groups(
    runtime: &StdMutex<Option<OrtTier1Runtime>>,
    model_dir: &Path,
    rgb: &RgbImage,
    focus_y: u16,
) -> Result<Vec<BubbleGroupEntry>, AppError> {
    let mut guard = runtime.lock().map_err(|_| AppError::Internal {
        message: "Tier 1 ONNX runtime mutex poisoned".to_owned(),
    })?;
    if guard.is_none() {
        *guard = Some(try_init_ort_runtime(model_dir)?);
    }
    let Some(rt) = guard.as_mut() else {
        return Ok(Vec::new());
    };
    let line_boxes = run_ort_dbnet_det(&mut rt.det_session, rgb)?;
    Ok(group_line_boxes_into_bubble_groups(&line_boxes, focus_y))
}

#[cfg(not(target_os = "android"))]
fn desktop_translate_single_bubble(
    runtime: &StdMutex<Option<OrtTier1Runtime>>,
    rgb: &RgbImage,
    storage_root: &Path,
    target_lang: &str,
    member_lines: &[[u16; 4]],
) -> DesktopBubbleStep {
    let Ok(mut guard) = runtime.lock() else {
        return DesktopBubbleStep {
            translated: String::new(),
            source_text: None,
            confidence: 0.0,
            missing_packs: Vec::new(),
            error: Some("Tier 1 ONNX runtime mutex poisoned".to_owned()),
        };
    };
    let Some(rt) = guard.as_mut() else {
        return DesktopBubbleStep {
            translated: String::new(),
            source_text: None,
            confidence: 0.0,
            missing_packs: Vec::new(),
            error: None,
        };
    };

    let (joined, confidence) = recognize_ordered_bubble_lines(rt, rgb, member_lines);
    if joined.is_empty() {
        return DesktopBubbleStep {
            translated: String::new(),
            source_text: None,
            confidence: 0.0,
            missing_packs: Vec::new(),
            error: None,
        };
    }

    translate_bubble_text_with_opus(rt, storage_root, target_lang, joined, confidence)
}

#[cfg(not(target_os = "android"))]
fn recognize_ordered_bubble_lines(
    rt: &mut OrtTier1Runtime,
    rgb: &RgbImage,
    member_lines: &[[u16; 4]],
) -> (String, f32) {
    let mut ordered_lines: Vec<[u16; 4]> = member_lines.to_vec();
    let vertical_count = ordered_lines
        .iter()
        .filter(|b| {
            u32::from(b[3].saturating_sub(b[1])) * 10 > u32::from(b[2].saturating_sub(b[0])) * 13
        })
        .count();
    if vertical_count * 2 > ordered_lines.len() {
        ordered_lines.sort_by(|a, b| b[0].cmp(&a[0]).then_with(|| a[1].cmp(&b[1])));
    } else {
        ordered_lines.sort_by(|a, b| (a[1] / 18).cmp(&(b[1] / 18)).then_with(|| a[0].cmp(&b[0])));
    }

    let mut joined = String::new();
    let mut conf_sum = 0.0_f32;
    let mut rec_count = 0_u32;
    for line_bbox in ordered_lines {
        let (rec_text, conf) = if let Some(ref mut rec_sess) = rt.rec_session {
            run_ort_ctc_rec_adaptive(rec_sess, rgb, line_bbox, &rt.dict)
                .unwrap_or_else(|_| (String::new(), 0.0))
        } else {
            (String::new(), 0.0)
        };
        let cleaned = rec_text.trim();
        if cleaned.is_empty() {
            continue;
        }
        if !joined.is_empty() && needs_space_between(&joined, cleaned) {
            joined.push(' ');
        }
        joined.push_str(cleaned);
        conf_sum += conf;
        rec_count = rec_count.saturating_add(1);
    }

    let confidence = (conf_sum / u32_to_f32(rec_count.max(1))).clamp(0.0, 1.0);
    (joined, confidence)
}

#[cfg(not(target_os = "android"))]
fn translate_bubble_text_with_opus(
    rt: &mut OrtTier1Runtime,
    storage_root: &Path,
    target_lang: &str,
    joined: String,
    confidence: f32,
) -> DesktopBubbleStep {
    let src_lang = detect_script_language(&joined);
    let chain = match resolve_opus_pack_chain(src_lang, target_lang) {
        Ok(c) => c,
        Err(msg) => {
            return DesktopBubbleStep {
                translated: String::new(),
                source_text: Some(joined),
                confidence,
                missing_packs: Vec::new(),
                error: Some(msg),
            };
        }
    };

    let mut missing_seen: HashSet<String> = HashSet::new();
    let mut missing_views: Vec<AiNmtPackView> = Vec::new();
    for &pack_id in &chain {
        if !is_opus_pack_installed(storage_root, pack_id)
            && missing_seen.insert(pack_id.to_owned())
            && let Some(view) = build_opus_pack_view(storage_root, pack_id, None)
        {
            missing_views.push(view);
        }
    }
    if !missing_views.is_empty() {
        return DesktopBubbleStep {
            translated: String::new(),
            source_text: Some(joined),
            confidence,
            missing_packs: missing_views,
            error: None,
        };
    }

    if chain.is_empty() {
        return DesktopBubbleStep {
            translated: joined.clone(),
            source_text: Some(joined),
            confidence,
            missing_packs: Vec::new(),
            error: None,
        };
    }

    let mut cur = joined.clone();
    for pack_id in chain {
        if !rt.nmt_sessions.contains_key(pack_id) {
            match OpusMtSession::load(&rt.env, storage_root, pack_id) {
                Ok(sess) => {
                    rt.nmt_sessions.insert(pack_id.to_owned(), sess);
                }
                Err(err) => {
                    return DesktopBubbleStep {
                        translated: String::new(),
                        source_text: Some(joined),
                        confidence,
                        missing_packs: Vec::new(),
                        error: Some(err.to_string()),
                    };
                }
            }
        }
        if let Some(sess) = rt.nmt_sessions.get_mut(pack_id) {
            match sess.translate(&cur) {
                Ok(next_txt) => cur = next_txt,
                Err(err) => {
                    return DesktopBubbleStep {
                        translated: String::new(),
                        source_text: Some(joined),
                        confidence,
                        missing_packs: Vec::new(),
                        error: Some(err.to_string()),
                    };
                }
            }
        }
    }

    DesktopBubbleStep {
        translated: cur,
        source_text: Some(joined),
        confidence,
        missing_packs: Vec::new(),
        error: None,
    }
}

#[cfg(test)]
#[derive(Debug, Clone)]
pub(crate) struct RecognizedLine {
    pub bbox: [u16; 4],
    pub text: String,
    pub confidence: f32,
}

#[cfg(test)]
#[derive(Debug, Clone)]
pub(crate) struct BubbleCluster {
    pub bbox: [u16; 4],
    pub text: String,
    #[expect(dead_code, reason = "verified in bubble clustering unit tests")]
    pub confidence: f32,
}

/// Groups individually recognized text lines into coherent speech-bubble clusters in reading order
/// so NMT translates full sentences instead of isolated fragments.
#[cfg(test)]
pub(crate) fn group_recognized_lines_into_bubbles(lines: &[RecognizedLine]) -> Vec<BubbleCluster> {
    if lines.is_empty() {
        return Vec::new();
    }

    let mut groups: Vec<Vec<usize>> = (0..lines.len()).map(|i| vec![i]).collect();
    let mut group_boxes: Vec<[u16; 4]> = lines.iter().map(|l| l.bbox).collect();

    let mut changed = true;
    while changed {
        changed = false;
        let mut i = 0_usize;
        while i < groups.len() {
            let mut j = i + 1;
            while j < groups.len() {
                if boxes_belong_to_same_bubble(group_boxes[i], group_boxes[j]) {
                    let other_members = groups.remove(j);
                    let other_box = group_boxes.remove(j);
                    groups[i].extend(other_members);
                    group_boxes[i][0] = group_boxes[i][0].min(other_box[0]);
                    group_boxes[i][1] = group_boxes[i][1].min(other_box[1]);
                    group_boxes[i][2] = group_boxes[i][2].max(other_box[2]);
                    group_boxes[i][3] = group_boxes[i][3].max(other_box[3]);
                    changed = true;
                } else {
                    j += 1;
                }
            }
            i += 1;
        }
    }

    let mut bubbles: Vec<BubbleCluster> = Vec::with_capacity(groups.len());
    for (mut members, bbox) in groups.into_iter().zip(group_boxes) {
        let vertical_count = members
            .iter()
            .filter(|&&idx| {
                let b = lines[idx].bbox;
                u32::from(b[3].saturating_sub(b[1])) * 10
                    > u32::from(b[2].saturating_sub(b[0])) * 13
            })
            .count();
        let is_vertical_cluster = vertical_count * 2 > members.len();

        if is_vertical_cluster {
            // Traditional manga vertical columns read right-to-left, top-to-bottom.
            members.sort_by(|&a, &b| {
                let ba = lines[a].bbox;
                let bb = lines[b].bbox;
                bb[0].cmp(&ba[0]).then_with(|| ba[1].cmp(&bb[1]))
            });
        } else {
            // Horizontal speech bubble lines read top-to-bottom, left-to-right.
            members.sort_by(|&a, &b| {
                let ba = lines[a].bbox;
                let bb = lines[b].bbox;
                let row_a = ba[1] / 18;
                let row_b = bb[1] / 18;
                row_a.cmp(&row_b).then_with(|| ba[0].cmp(&bb[0]))
            });
        }

        let mut joined = String::new();
        let mut conf_sum = 0.0_f32;
        for &idx in &members {
            let seg = lines[idx].text.trim();
            if seg.is_empty() {
                continue;
            }
            if !joined.is_empty() && needs_space_between(&joined, seg) {
                joined.push(' ');
            }
            joined.push_str(seg);
            conf_sum += lines[idx].confidence;
        }
        let denom = u32_to_f32(u32::try_from(members.len().max(1)).unwrap_or(1));
        bubbles.push(BubbleCluster {
            bbox,
            text: joined,
            confidence: (conf_sum / denom).clamp(0.0, 1.0),
        });
    }

    bubbles.sort_by(|a, b| {
        let band_a = a.bbox[1] / 120;
        let band_b = b.bbox[1] / 120;
        band_a.cmp(&band_b).then_with(|| b.bbox[0].cmp(&a.bbox[0]))
    });
    bubbles.truncate(28);
    bubbles
}

#[cfg(any(not(target_os = "android"), test))]
fn boxes_belong_to_same_bubble(a: [u16; 4], b: [u16; 4]) -> bool {
    let union_w = a[2].max(b[2]).saturating_sub(a[0].min(b[0]));
    let union_h = a[3].max(b[3]).saturating_sub(a[1].min(b[1]));
    if union_w > 460 || union_h > 460 {
        return false;
    }

    let gap_x = a[0].saturating_sub(b[2]).max(b[0].saturating_sub(a[2]));
    let gap_y = a[1].saturating_sub(b[3]).max(b[1].saturating_sub(a[3]));
    let h_overlap = a[2].min(b[2]).saturating_sub(a[0].max(b[0]));
    let v_overlap = a[3].min(b[3]).saturating_sub(a[1].max(b[1]));

    (gap_x <= 24 && v_overlap > 0) || (gap_y <= 22 && h_overlap > 0)
}

#[cfg(any(not(target_os = "android"), test))]
fn needs_space_between(left: &str, right: &str) -> bool {
    let Some(last) = left.chars().last() else {
        return false;
    };
    let Some(first) = right.chars().next() else {
        return false;
    };
    !(is_cjk_or_kana(last) && is_cjk_or_kana(first))
}

#[cfg(any(not(target_os = "android"), test))]
fn is_cjk_or_kana(ch: char) -> bool {
    let c = u32::from(ch);
    (0x3000..=0x30FF).contains(&c)
        || (0x31F0..=0x31FF).contains(&c)
        || (0x4E00..=0x9FFF).contains(&c)
        || (0x3400..=0x4DBF).contains(&c)
        || (0xFF00..=0xFFEF).contains(&c)
}

fn fallback_boxes_to_regions(boxes: Vec<[u16; 4]>) -> Vec<TranslatedRegionView> {
    boxes
        .into_iter()
        .enumerate()
        .map(|(idx, bbox)| TranslatedRegionView {
            text: String::new(),
            source_text: None,
            bbox,
            confidence: 0.78,
            id: u32::try_from(idx.saturating_add(1)).unwrap_or(u32::MAX),
            rect: crate::services::ai::clustering::bbox_u16_to_normalized_rect(bbox),
            role: crate::services::ai::BubbleRole::default(),
        })
        .collect()
}

/// Parses `PaddleOCR` `inference.yml` (`PostProcess.character_dict`) into a 1-indexed CTC token
/// table with index `0` reserved for the CTC blank token and a trailing space character.
#[cfg(any(not(target_os = "android"), test))]
pub(crate) fn parse_paddle_dict_yaml(yaml_text: &str) -> Vec<String> {
    let mut dict = Vec::with_capacity(7000);
    // Index 0 is always the CTC blank symbol in PaddleOCR.
    dict.push(String::new());

    let mut in_char_dict = false;
    for raw_line in yaml_text.lines() {
        let leading = raw_line.trim_start_matches(' ');
        if !in_char_dict {
            if leading.trim_end_matches([' ', '\t', '\r']) == "character_dict:" {
                in_char_dict = true;
            }
            continue;
        }

        if let Some(rest) = leading.strip_prefix("- ") {
            // Preserve Unicode whitespace characters such as U+3000 (fullwidth space) that
            // PaddleOCR includes as explicit dictionary entries; only strip trailing CR/LF.
            let token = unquote_yaml_scalar(rest.trim_end_matches(['\r', '\n']));
            dict.push(token);
        } else if !leading.trim_end_matches([' ', '\t', '\r']).is_empty()
            && !leading.starts_with('#')
        {
            break;
        }
    }

    // PaddleOCR `use_space_char: true` appends a single space token at the tail.
    dict.push(" ".to_owned());
    dict
}

#[cfg(any(not(target_os = "android"), test))]
fn unquote_yaml_scalar(raw: &str) -> String {
    if raw.len() >= 2 && raw.starts_with('\'') && raw.ends_with('\'') {
        let inner = &raw[1..raw.len() - 1];
        return inner.replace("''", "'");
    }
    if raw.len() >= 2 && raw.starts_with('"') && raw.ends_with('"') {
        let inner = &raw[1..raw.len() - 1];
        return inner.replace("\\\"", "\"").replace("\\\\", "\\");
    }
    raw.to_owned()
}

/// Decodes raw CTC logits `[seq_len, num_classes]` using greedy argmax, blank skipping (`idx == 0`),
/// and duplicate collapsing. Returns `(decoded_text, mean_confidence)`.
#[cfg(any(not(target_os = "android"), test))]
pub(crate) fn ctc_greedy_decode(
    logits: &[f32],
    seq_len: usize,
    num_classes: usize,
    dict: &[String],
) -> (String, f32) {
    if seq_len == 0 || num_classes == 0 || logits.len() < seq_len.saturating_mul(num_classes) {
        return (String::new(), 0.0);
    }

    let mut out = String::new();
    let mut prev_idx: usize = 0;
    let mut conf_sum = 0.0_f32;
    let mut conf_count = 0_u32;

    for t in 0..seq_len {
        let row_start = t.saturating_mul(num_classes);
        let row = &logits[row_start..row_start + num_classes];
        let mut best_idx = 0_usize;
        let mut best_val = f32::NEG_INFINITY;
        for (c, &val) in row.iter().enumerate() {
            if val > best_val {
                best_val = val;
                best_idx = c;
            }
        }

        if best_idx != 0 && best_idx != prev_idx {
            if let Some(tok) = dict.get(best_idx) {
                out.push_str(tok);
            }
            conf_sum += best_val.clamp(0.0, 1.0);
            conf_count = conf_count.saturating_add(1);
        }
        prev_idx = best_idx;
    }

    let mean_conf = if conf_count == 0 {
        0.0
    } else {
        let denom = u32_to_f32(conf_count);
        (conf_sum / denom).clamp(0.0, 1.0)
    };
    (out, mean_conf)
}

/// Extracts normalized `[0..=1000]` text bounding boxes from a `DBNet` 2D probability map using
/// connected-component labeling, noise filtering, unclip padding, and manga reading-order sorting.
#[cfg(any(not(target_os = "android"), test))]
pub(crate) fn extract_dbnet_boxes(
    prob_map: &[f32],
    map_w: usize,
    map_h: usize,
    threshold: f32,
) -> Vec<[u16; 4]> {
    if map_w == 0 || map_h == 0 || prob_map.len() < map_w.saturating_mul(map_h) {
        return Vec::new();
    }

    let total_px = map_w.saturating_mul(map_h);
    let mut visited = vec![false; total_px];
    let mut queue: VecDeque<(usize, usize)> = VecDeque::new();
    let mut raw_boxes: Vec<[u16; 4]> = Vec::new();

    for y in 0..map_h {
        for x in 0..map_w {
            let idx = y * map_w + x;
            if visited[idx] || prob_map[idx] < threshold {
                continue;
            }
            visited[idx] = true;
            queue.push_back((x, y));

            let mut min_x = x;
            let mut max_x = x;
            let mut min_y = y;
            let mut max_y = y;
            let mut count = 0_usize;

            while let Some((cx, cy)) = queue.pop_front() {
                count = count.saturating_add(1);
                min_x = min_x.min(cx);
                max_x = max_x.max(cx);
                min_y = min_y.min(cy);
                max_y = max_y.max(cy);

                let neighbors = [
                    (cx.wrapping_sub(1), cy),
                    (cx + 1, cy),
                    (cx, cy.wrapping_sub(1)),
                    (cx, cy + 1),
                ];
                for (nx, ny) in neighbors {
                    if nx < map_w && ny < map_h {
                        let n_idx = ny * map_w + nx;
                        if !visited[n_idx] && prob_map[n_idx] >= threshold {
                            visited[n_idx] = true;
                            queue.push_back((nx, ny));
                        }
                    }
                }
            }

            let bw = max_x.saturating_sub(min_x).saturating_add(1);
            let bh = max_y.saturating_sub(min_y).saturating_add(1);
            if count < 12 || bw < 3 || bh < 3 {
                continue;
            }

            let pad_x = usize_to_f64(bw) * DBNET_UNCLIP_PAD_RATIO;
            let pad_y = usize_to_f64(bh) * DBNET_UNCLIP_PAD_RATIO;
            let x1 = (usize_to_f64(min_x) - pad_x).max(0.0);
            let y1 = (usize_to_f64(min_y) - pad_y).max(0.0);
            let x2 = (usize_to_f64(max_x + 1) + pad_x).min(usize_to_f64(map_w));
            let y2 = (usize_to_f64(max_y + 1) + pad_y).min(usize_to_f64(map_h));

            let prob_cols = u32::try_from(map_w).unwrap_or(u32::MAX);
            let prob_rows = u32::try_from(map_h).unwrap_or(u32::MAX);
            if let Some(norm) = pixel_to_normalized(x1, y1, x2, y2, prob_cols, prob_rows) {
                raw_boxes.push(norm);
            }
        }
    }

    sort_manga_reading_order(&mut raw_boxes);
    raw_boxes.truncate(64);
    raw_boxes
}

/// Fast pure-Rust luminance/connected-component speech-bubble detector fallback.
#[expect(
    clippy::too_many_lines,
    reason = "self-contained downscale, flood-fill bubble segmentation, ink verification, and NMS merge"
)]
pub(crate) fn detect_speech_bubbles_fallback(rgb: &RgbImage) -> Vec<[u16; 4]> {
    let orig_w = rgb.width();
    let orig_h = rgb.height();
    if orig_w < 16 || orig_h < 16 {
        return Vec::new();
    }

    let max_side = orig_w.max(orig_h);
    let (grid_cols, grid_rows) = if max_side > FALLBACK_GRID_MAX {
        let scale = f64::from(FALLBACK_GRID_MAX) / f64::from(max_side);
        let w = round_positive_u32(f64::from(orig_w) * scale).clamp(16, FALLBACK_GRID_MAX);
        let h = round_positive_u32(f64::from(orig_h) * scale).clamp(16, FALLBACK_GRID_MAX);
        (w, h)
    } else {
        (orig_w, orig_h)
    };

    let gw = usize::try_from(grid_cols).unwrap_or(0);
    let gh = usize::try_from(grid_rows).unwrap_or(0);
    let total = gw.saturating_mul(gh);
    if total == 0 {
        return Vec::new();
    }

    let mut luma = vec![0_u8; total];
    for gy in 0..gh {
        let sy = sample_coord(gy, gh, orig_h);
        for gx in 0..gw {
            let sx = sample_coord(gx, gw, orig_w);
            let p = rgb.get_pixel(sx, sy);
            let y_val = (u32::from(p[0]) * 77 + u32::from(p[1]) * 150 + u32::from(p[2]) * 29) >> 8;
            luma[gy * gw + gx] = u8::try_from(y_val.min(255)).unwrap_or(255);
        }
    }

    let mut visited = vec![false; total];
    let mut queue: VecDeque<(usize, usize)> = VecDeque::new();
    let mut candidates: Vec<[u16; 4]> = Vec::new();

    let min_area = (total / 300).max(24);
    let max_area = total / 3;

    for y in 1..gh.saturating_sub(1) {
        for x in 1..gw.saturating_sub(1) {
            let idx = y * gw + x;
            if visited[idx] || luma[idx] < BUBBLE_BRIGHT_LUMA {
                continue;
            }
            visited[idx] = true;
            queue.push_back((x, y));

            let mut min_x = x;
            let mut max_x = x;
            let mut min_y = y;
            let mut max_y = y;
            let mut bright_count = 0_usize;
            let mut touches_edge = false;

            while let Some((cx, cy)) = queue.pop_front() {
                bright_count = bright_count.saturating_add(1);
                min_x = min_x.min(cx);
                max_x = max_x.max(cx);
                min_y = min_y.min(cy);
                max_y = max_y.max(cy);
                if cx == 0 || cy == 0 || cx + 1 == gw || cy + 1 == gh {
                    touches_edge = true;
                }

                let neighbors = [
                    (cx.wrapping_sub(1), cy),
                    (cx + 1, cy),
                    (cx, cy.wrapping_sub(1)),
                    (cx, cy + 1),
                ];
                for (nx, ny) in neighbors {
                    if nx < gw && ny < gh {
                        let n_idx = ny * gw + nx;
                        if !visited[n_idx] && luma[n_idx] >= BUBBLE_BRIGHT_LUMA {
                            visited[n_idx] = true;
                            queue.push_back((nx, ny));
                        }
                    }
                }
            }

            if touches_edge || bright_count < min_area || bright_count > max_area {
                continue;
            }

            let bw = max_x.saturating_sub(min_x).saturating_add(1);
            let bh = max_y.saturating_sub(min_y).saturating_add(1);
            let box_area = bw.saturating_mul(bh);
            if bw < 8 || bh < 8 || box_area == 0 {
                continue;
            }

            let aspect = usize_to_f64(bw) / usize_to_f64(bh);
            if !(0.20..=4.8).contains(&aspect) {
                continue;
            }

            let fill_ratio = usize_to_f64(bright_count) / usize_to_f64(box_area);
            if fill_ratio < 0.32 {
                continue;
            }

            let mut ink_count = 0_usize;
            let ink_col_start = min_x.saturating_add(bw / 10);
            let ink_col_end = max_x.saturating_sub(bw / 10);
            let ink_row_start = min_y.saturating_add(bh / 10);
            let ink_row_end = max_y.saturating_sub(bh / 10);
            for iy in ink_row_start..=ink_row_end {
                for ix in ink_col_start..=ink_col_end {
                    if luma[iy * gw + ix] <= BUBBLE_INK_LUMA {
                        ink_count = ink_count.saturating_add(1);
                    }
                }
            }
            let ink_ratio = usize_to_f64(ink_count) / usize_to_f64(box_area);
            if ink_count < 6 || !(0.006..=0.55).contains(&ink_ratio) {
                continue;
            }

            if let Some(norm) = pixel_to_normalized(
                usize_to_f64(min_x),
                usize_to_f64(min_y),
                usize_to_f64(max_x + 1),
                usize_to_f64(max_y + 1),
                grid_cols,
                grid_rows,
            ) {
                candidates.push(norm);
            }
        }
    }

    let mut merged = merge_overlapping_boxes(candidates);
    sort_manga_reading_order(&mut merged);
    merged.truncate(32);
    merged
}

fn merge_overlapping_boxes(boxes: Vec<[u16; 4]>) -> Vec<[u16; 4]> {
    let mut out: Vec<[u16; 4]> = Vec::new();
    for b in boxes {
        if let Some(existing) = out.iter_mut().find(|e| boxes_overlap_significantly(**e, b)) {
            existing[0] = existing[0].min(b[0]);
            existing[1] = existing[1].min(b[1]);
            existing[2] = existing[2].max(b[2]);
            existing[3] = existing[3].max(b[3]);
        } else {
            out.push(b);
        }
    }
    out
}

fn boxes_overlap_significantly(a: [u16; 4], b: [u16; 4]) -> bool {
    let ix1 = a[0].max(b[0]);
    let iy1 = a[1].max(b[1]);
    let ix2 = a[2].min(b[2]);
    let iy2 = a[3].min(b[3]);
    if ix2 <= ix1 || iy2 <= iy1 {
        return false;
    }
    let inter = u32::from(ix2 - ix1) * u32::from(iy2 - iy1);
    let area_a = u32::from(a[2] - a[0]) * u32::from(a[3] - a[1]);
    let area_b = u32::from(b[2] - b[0]) * u32::from(b[3] - b[1]);
    let min_area = area_a.min(area_b).max(1);
    inter.saturating_mul(100) >= min_area.saturating_mul(35)
}

/// Sorts speech bubbles in approximate Japanese manga reading order (top-to-bottom bands,
/// right-to-left within each vertical band).
fn sort_manga_reading_order(boxes: &mut [[u16; 4]]) {
    boxes.sort_by(|a, b| {
        let band_a = a[1] / 120;
        let band_b = b[1] / 120;
        band_a.cmp(&band_b).then_with(|| b[0].cmp(&a[0]))
    });
}

#[cfg(not(target_os = "android"))]
pub(crate) fn locate_tier1_model_dir(
    storage_root: &Path,
    app: Option<&AppHandle>,
) -> Option<PathBuf> {
    let mut candidates = vec![storage_root.join("tier1")];
    if let Some(handle) = app
        && let Ok(res_dir) = handle.path().resource_dir()
    {
        candidates.push(res_dir.join("ai-lite"));
        candidates.push(res_dir.join("resources").join("ai-lite"));
    }
    if let Ok(exe) = std::env::current_exe()
        && let Some(exe_dir) = exe.parent()
    {
        candidates.push(exe_dir.join("ai-lite"));
        candidates.push(exe_dir.join("resources").join("ai-lite"));
    }
    candidates.push(PathBuf::from("src-tauri/resources/ai-lite"));
    candidates.push(PathBuf::from("resources/ai-lite"));
    candidates
        .into_iter()
        .find(|dir| dir.join("det.onnx").is_file())
}

#[cfg(not(target_os = "android"))]
fn try_init_ort_runtime(model_dir: &Path) -> Result<OrtTier1Runtime, AppError> {
    let env = ort::init().build().map_err(|e| AppError::Internal {
        message: format!("failed to initialize ONNX Runtime environment: {e}"),
    })?;

    let det_path = model_dir.join("det.onnx");
    let det_session = create_ort_session(&env, &det_path)?;

    let rec_path = model_dir.join("rec.onnx");
    let (rec_session, rec_init_error) = if rec_path.is_file() {
        match create_ort_session(&env, &rec_path) {
            Ok(session) => (Some(session), None),
            Err(err) => (None, Some(err.to_string())),
        }
    } else {
        (
            None,
            Some(format!(
                "OCR recognition model not found at '{}'",
                rec_path.display()
            )),
        )
    };

    let dict_path = model_dir.join("inference.yml");
    let dict = std::fs::read_to_string(&dict_path)
        .map(|raw| parse_paddle_dict_yaml(&raw))
        .unwrap_or_default();

    Ok(OrtTier1Runtime {
        env,
        det_session,
        rec_session,
        rec_init_error,
        dict,
        nmt_sessions: HashMap::new(),
    })
}

#[cfg(not(target_os = "android"))]
fn create_ort_session(
    env: &ort::environment::Environment,
    model_path: &Path,
) -> Result<ort::session::Session, AppError> {
    use ort::ep;
    use ort::session::Session;

    let intra_threads =
        (std::thread::available_parallelism().map_or(2, std::num::NonZeroUsize::get) / 2)
            .clamp(1, 4);

    // Prefer DirectML GPU acceleration on Windows, falling back cleanly to capped-thread CPU EP.
    #[cfg(target_os = "windows")]
    if let Ok(builder) = Session::builder(env)
        && let Ok(builder) = builder.with_intra_threads(intra_threads)
        && let Ok(builder) = builder.with_inter_threads(1)
        && let Ok(mut with_dml) =
            builder.with_execution_providers([ep::DirectML::default().build()])
        && let Ok(session) = with_dml.commit_from_file(model_path)
    {
        return Ok(session);
    }

    Session::builder(env)
        .map_err(|e| AppError::Internal {
            message: format!("failed to create ONNX SessionBuilder: {e}"),
        })?
        .with_intra_threads(intra_threads)
        .map_err(|e| AppError::Internal {
            message: format!("failed to configure ONNX intra threads: {e}"),
        })?
        .with_inter_threads(1)
        .map_err(|e| AppError::Internal {
            message: format!("failed to configure ONNX inter threads: {e}"),
        })?
        .commit_from_file(model_path)
        .map_err(|e| AppError::Internal {
            message: format!("failed to load ONNX model '{}': {e}", model_path.display()),
        })
}

#[cfg(not(target_os = "android"))]
fn run_ort_dbnet_det(
    session: &mut ort::session::Session,
    rgb: &RgbImage,
) -> Result<Vec<[u16; 4]>, AppError> {
    use image::DynamicImage;
    use image::imageops::FilterType;
    use ort::value::Tensor;

    const MEAN: [f32; 3] = [0.485, 0.456, 0.406];
    const STD: [f32; 3] = [0.229, 0.224, 0.225];

    let orig_w = rgb.width();
    let orig_h = rgb.height();
    let max_side = orig_w.max(orig_h).max(1);
    let scale = if max_side > DBNET_MAX_SIDE {
        f64::from(DBNET_MAX_SIDE) / f64::from(max_side)
    } else {
        1.0
    };
    let det_w =
        round_up_32(round_positive_u32(f64::from(orig_w) * scale)).clamp(32, DBNET_MAX_SIDE);
    let det_h =
        round_up_32(round_positive_u32(f64::from(orig_h) * scale)).clamp(32, DBNET_MAX_SIDE);

    let resized = DynamicImage::ImageRgb8(rgb.clone())
        .resize_exact(det_w, det_h, FilterType::Triangle)
        .to_rgb8();

    let w_us = usize::try_from(det_w).unwrap_or(32);
    let h_us = usize::try_from(det_h).unwrap_or(32);
    let plane = w_us.saturating_mul(h_us);
    let mut tensor_data = vec![0.0_f32; 3 * plane];

    for y in 0..det_h {
        let y_us = usize::try_from(y).unwrap_or(0);
        for x in 0..det_w {
            let x_us = usize::try_from(x).unwrap_or(0);
            let px = resized.get_pixel(x, y);
            let idx = y_us * w_us + x_us;
            tensor_data[idx] = (f32::from(px[0]) / 255.0 - MEAN[0]) / STD[0];
            tensor_data[plane + idx] = (f32::from(px[1]) / 255.0 - MEAN[1]) / STD[1];
            tensor_data[2 * plane + idx] = (f32::from(px[2]) / 255.0 - MEAN[2]) / STD[2];
        }
    }

    let input = Tensor::from_array(([1_usize, 3, h_us, w_us], tensor_data)).map_err(|e| {
        AppError::Internal {
            message: format!("failed to build DBNet input tensor: {e}"),
        }
    })?;
    let outputs = session
        .run(ort::inputs![input])
        .map_err(|e| AppError::Internal {
            message: format!("DBNet ONNX inference failed: {e}"),
        })?;
    let (shape, prob_map) =
        outputs[0]
            .try_extract_tensor::<f32>()
            .map_err(|e| AppError::Internal {
                message: format!("failed to extract DBNet probability map: {e}"),
            })?;

    let dims: &[i64] = shape;
    let (map_h, map_w) = match dims.len() {
        4 => (
            usize::try_from(dims[2]).unwrap_or(h_us),
            usize::try_from(dims[3]).unwrap_or(w_us),
        ),
        3 => (
            usize::try_from(dims[1]).unwrap_or(h_us),
            usize::try_from(dims[2]).unwrap_or(w_us),
        ),
        _ => (h_us, w_us),
    };

    Ok(extract_dbnet_boxes(
        prob_map,
        map_w,
        map_h,
        DBNET_PROB_THRESHOLD,
    ))
}

/// Runs `PP-OCRv6_tiny` CTC recognition with adaptive handling for both horizontal text lines
/// and upright vertical manga text columns (`crop_h > crop_w * 1.45`).
#[cfg(not(target_os = "android"))]
fn run_ort_ctc_rec_adaptive(
    session: &mut ort::session::Session,
    rgb: &RgbImage,
    bbox: [u16; 4],
    dict: &[String],
) -> Result<(String, f32), AppError> {
    let img_w = rgb.width();
    let img_h = rgb.height();
    let px_rect = normalized_to_pixel(bbox, f64::from(img_w), f64::from(img_h));
    let x1 = round_positive_u32(px_rect.x1).min(img_w.saturating_sub(1));
    let y1 = round_positive_u32(px_rect.y1).min(img_h.saturating_sub(1));
    let x2 = round_positive_u32(px_rect.x2).clamp(x1 + 1, img_w);
    let y2 = round_positive_u32(px_rect.y2).clamp(y1 + 1, img_h);

    let crop = image::imageops::crop_imm(rgb, x1, y1, x2 - x1, y2 - y1).to_image();
    let cw = crop.width();
    let ch = crop.height();

    if ch.saturating_mul(10) > cw.saturating_mul(15) && cw >= 6 {
        // Upright vertical manga column: slice top-to-bottom into near-square character cells so
        // horizontal CTC sees upright kanji/kana without distorting aspect ratio.
        let step = cw.max(10);
        let mut combined = String::new();
        let mut conf_sum = 0.0_f32;
        let mut count = 0_u32;
        let mut cy = 0_u32;
        while cy < ch {
            let slice_h = step.saturating_mul(11).saturating_div(10).min(ch - cy);
            if slice_h < 6 {
                break;
            }
            let sub = image::imageops::crop_imm(&crop, 0, cy, cw, slice_h).to_image();
            if let Ok((txt, conf)) = run_ort_ctc_rec_crop(session, &sub, dict) {
                let clean = txt.trim();
                if !clean.is_empty() && conf >= 0.30 {
                    combined.push_str(clean);
                    conf_sum += conf;
                    count = count.saturating_add(1);
                }
            }
            cy = cy.saturating_add(step);
        }

        // Also try 90-degree CCW rotation (for sideways horizontal captions) and pick best.
        let rotated = image::imageops::rotate270(&crop);
        let rot_res = run_ort_ctc_rec_crop(session, &rotated, dict).unwrap_or_default();

        let vertical_conf = if count > 0 {
            conf_sum / u32_to_f32(count)
        } else {
            0.0
        };
        if !combined.is_empty() && (vertical_conf >= rot_res.1 || rot_res.0.trim().is_empty()) {
            return Ok((combined, vertical_conf));
        }
        if !rot_res.0.trim().is_empty() {
            return Ok(rot_res);
        }
    }

    run_ort_ctc_rec_crop(session, &crop, dict)
}

#[cfg(not(target_os = "android"))]
fn run_ort_ctc_rec_crop(
    session: &mut ort::session::Session,
    crop: &RgbImage,
    dict: &[String],
) -> Result<(String, f32), AppError> {
    use image::DynamicImage;
    use image::imageops::FilterType;
    use ort::value::Tensor;

    let aspect = f64::from(crop.width()) / f64::from(crop.height().max(1));
    let target_w =
        round_positive_u32(aspect * f64::from(REC_TARGET_HEIGHT)).clamp(32, REC_MAX_WIDTH);
    let resized = DynamicImage::ImageRgb8(crop.clone())
        .resize_exact(target_w, REC_TARGET_HEIGHT, FilterType::Triangle)
        .to_rgb8();

    let w_us = usize::try_from(target_w).unwrap_or(32);
    let h_us = usize::try_from(REC_TARGET_HEIGHT).unwrap_or(48);
    let plane = w_us.saturating_mul(h_us);
    let mut tensor_data = vec![0.0_f32; 3 * plane];

    for y in 0..REC_TARGET_HEIGHT {
        let y_us = usize::try_from(y).unwrap_or(0);
        for x in 0..target_w {
            let x_us = usize::try_from(x).unwrap_or(0);
            let px = resized.get_pixel(x, y);
            let idx = y_us * w_us + x_us;
            // PP-OCR recognition expects BGR normalized into [-1, 1].
            tensor_data[idx] = (f32::from(px[2]) / 255.0 - 0.5) / 0.5;
            tensor_data[plane + idx] = (f32::from(px[1]) / 255.0 - 0.5) / 0.5;
            tensor_data[2 * plane + idx] = (f32::from(px[0]) / 255.0 - 0.5) / 0.5;
        }
    }

    let input = Tensor::from_array(([1_usize, 3, h_us, w_us], tensor_data)).map_err(|e| {
        AppError::Internal {
            message: format!("failed to build CTC input tensor: {e}"),
        }
    })?;
    let outputs = session
        .run(ort::inputs![input])
        .map_err(|e| AppError::Internal {
            message: format!("CTC ONNX inference failed: {e}"),
        })?;
    let (shape, logits) =
        outputs[0]
            .try_extract_tensor::<f32>()
            .map_err(|e| AppError::Internal {
                message: format!("failed to extract CTC logits: {e}"),
            })?;
    let dims: &[i64] = shape;
    if dims.len() < 3 {
        return Ok((String::new(), 0.0));
    }
    let seq_len = usize::try_from(dims[1]).unwrap_or(0);
    let num_classes = usize::try_from(dims[2]).unwrap_or(0);
    Ok(ctc_greedy_decode(logits, seq_len, num_classes, dict))
}

#[cfg(not(target_os = "android"))]
fn round_up_32(v: u32) -> u32 {
    let rem = v % 32;
    if rem == 0 {
        v.max(32)
    } else {
        v.saturating_add(32 - rem)
    }
}

fn sample_coord(grid_idx: usize, grid_len: usize, orig_len: u32) -> u32 {
    if grid_len == 0 || orig_len == 0 {
        return 0;
    }
    let scaled = (usize_to_f64(grid_idx) + 0.5) / usize_to_f64(grid_len) * f64::from(orig_len);
    round_positive_u32(scaled).min(orig_len.saturating_sub(1))
}

fn round_positive_u32(value: f64) -> u32 {
    if !value.is_finite() || value <= 0.0 {
        return 0;
    }
    let clamped = value.round().clamp(0.0, f64::from(u32::MAX));
    #[expect(
        clippy::as_conversions,
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        reason = "value is explicitly finite, non-negative, rounded, and clamped to 0..=u32::MAX"
    )]
    {
        clamped as u32
    }
}

fn usize_to_f64(v: usize) -> f64 {
    #[expect(
        clippy::as_conversions,
        clippy::cast_precision_loss,
        reason = "image dimensions are small (< 16384) and exact in f64"
    )]
    {
        v as f64
    }
}

#[cfg(any(not(target_os = "android"), test))]
fn u32_to_f32(v: u32) -> f32 {
    #[expect(
        clippy::as_conversions,
        clippy::cast_precision_loss,
        reason = "token count per line is small (< 1000) and exact in f32"
    )]
    {
        v as f32
    }
}

#[cfg(test)]
mod tests {
    use image::{ImageBuffer, Rgb};

    use super::*;

    #[test]
    fn parses_paddle_inference_yaml_character_dict() {
        let sample_yml = r#"Global:
  model_name: PP-OCRv6_tiny_rec
PostProcess:
  name: CTCLabelDecode
  character_dict:
  - '!'
  - '"'
  - ''''
  - 　
  - あ
  - 漢
"#;
        let dict = parse_paddle_dict_yaml(sample_yml);
        assert_eq!(dict[0], "", "index 0 reserved for CTC blank");
        assert_eq!(dict[1], "!", "single-quoted exclamation unquoted");
        assert_eq!(dict[2], "\"", "single-quoted double quote preserved");
        assert_eq!(dict[3], "'", "escaped single quote decoded");
        assert_eq!(
            dict[4], "\u{3000}",
            "ideographic space must not truncate dictionary"
        );
        assert_eq!(dict[5], "あ", "hiragana preserved after fullwidth space");
        assert_eq!(dict[6], "漢", "kanji preserved");
        assert_eq!(dict[7], " ", "trailing space token appended");
    }

    #[test]
    fn ctc_greedy_decoder_collapses_repeats_and_skips_blanks() {
        let dict = vec![
            String::new(),
            "H".to_owned(),
            "i".to_owned(),
            "!".to_owned(),
        ];
        let logits = vec![
            0.1, 0.9, 0.0, 0.0, // H
            0.1, 0.85, 0.0, 0.0, // H (collapsed)
            0.95, 0.0, 0.0, 0.0, // blank
            0.0, 0.0, 0.8, 0.1, // i
            0.9, 0.0, 0.0, 0.0, // blank
            0.0, 0.0, 0.1, 0.95, // !
        ];
        let (text, conf) = ctc_greedy_decode(&logits, 6, 4, &dict);
        assert_eq!(text, "Hi!", "CTC repeats collapsed and blanks stripped");
        assert!(
            conf > 0.80 && conf <= 1.0,
            "mean confidence computed cleanly: {conf}"
        );
    }

    #[test]
    fn dbnet_box_extractor_finds_connected_regions_in_manga_order() {
        let w = 100;
        let h = 100;
        let mut prob = vec![0.0_f32; w * h];
        for y in 10..30 {
            for x in 65..85 {
                prob[y * w + x] = 0.85;
            }
        }
        for y in 12..32 {
            for x in 10..30 {
                prob[y * w + x] = 0.90;
            }
        }
        let boxes = extract_dbnet_boxes(&prob, w, h, DBNET_PROB_THRESHOLD);
        assert_eq!(boxes.len(), 2, "both text regions extracted");
        assert!(
            boxes[0][0] > boxes[1][0],
            "right-side bubble ordered first for manga RTL reading: {boxes:?}"
        );
    }

    #[test]
    fn bubble_clustering_merges_multiline_dialogue_in_reading_order() {
        let lines = vec![
            RecognizedLine {
                bbox: [100, 120, 260, 150],
                text: "Hello".to_owned(),
                confidence: 0.9,
            },
            RecognizedLine {
                bbox: [105, 160, 255, 190],
                text: "world!".to_owned(),
                confidence: 0.8,
            },
            // Distant second bubble.
            RecognizedLine {
                bbox: [650, 100, 820, 140],
                text: "Watch out!".to_owned(),
                confidence: 0.95,
            },
        ];
        let bubbles = group_recognized_lines_into_bubbles(&lines);
        assert_eq!(bubbles.len(), 2, "two distinct bubbles formed");
        assert_eq!(
            bubbles[0].text, "Watch out!",
            "right-side bubble comes first in manga order"
        );
        assert_eq!(
            bubbles[1].text, "Hello world!",
            "stacked horizontal lines join with space"
        );
        assert_eq!(bubbles[1].bbox, [100, 120, 260, 190], "union bbox exact");
    }

    #[test]
    fn fallback_detector_finds_bubbles_with_ink_and_ignores_blank_margins() {
        let mut img = ImageBuffer::from_pixel(300, 400, Rgb([45_u8, 45, 45]));
        for y in 0..40 {
            for x in 0..300 {
                img.put_pixel(x, y, Rgb([255, 255, 255]));
            }
        }
        for y in 250..350 {
            for x in 30..120 {
                img.put_pixel(x, y, Rgb([250, 250, 250]));
            }
        }
        for y in 80..200 {
            for x in 140..270 {
                img.put_pixel(x, y, Rgb([252, 252, 252]));
            }
        }
        for y in 100..180 {
            if y % 6 == 0 {
                for x in 160..250 {
                    img.put_pixel(x, y, Rgb([20, 20, 20]));
                }
            }
        }

        let bubbles = detect_speech_bubbles_fallback(&img);
        assert_eq!(
            bubbles.len(),
            1,
            "only the enclosed speech bubble with ink should be detected: {bubbles:?}"
        );
        let b = bubbles[0];
        assert!(
            b[0] >= 400 && b[2] <= 950,
            "x range matches right bubble: {b:?}"
        );
        assert!(
            b[1] >= 180 && b[3] <= 550,
            "y range matches upper bubble: {b:?}"
        );
    }

    #[cfg(not(target_os = "android"))]
    #[test]
    fn bundled_onnx_ocr_models_load_and_run_dbnet_inference() {
        let ai_lite_dir = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("resources")
            .join("ai-lite");
        assert!(
            ai_lite_dir.join("det.onnx").is_file()
                && ai_lite_dir.join("rec.onnx").is_file()
                && ai_lite_dir.join("inference.yml").is_file(),
            "bundled ai-lite resources must exist in {}",
            ai_lite_dir.display()
        );

        let mut runtime = try_init_ort_runtime(&ai_lite_dir)
            .expect("statically linked ort + DirectML/CPU must load bundled det.onnx and rec.onnx");
        assert!(
            runtime.rec_session.is_some(),
            "bundled rec.onnx must initialize alongside det.onnx"
        );
        assert!(
            runtime.dict.len() > 6000,
            "PP-OCRv6 character dictionary should retain all CJK entries (>6000), got {}",
            runtime.dict.len()
        );

        let sample = ImageBuffer::from_pixel(320, 320, Rgb([255_u8, 255, 255]));
        let boxes = run_ort_dbnet_det(&mut runtime.det_session, &sample)
            .expect("DBNet ONNX inference must succeed on synthetic RGB image");
        assert!(
            boxes.len() <= 32,
            "blank image should not produce excessive spurious DBNet boxes: {}",
            boxes.len()
        );
        let rec_crop = ImageBuffer::from_pixel(160, 48, Rgb([255_u8, 255, 255]));
        let rec_session = runtime
            .rec_session
            .as_mut()
            .expect("rec session already verified present");
        let _ = run_ort_ctc_rec_crop(rec_session, &rec_crop, &runtime.dict)
            .expect("CTC recognition ONNX inference must succeed on synthetic crop");
    }

    #[test]
    fn bubble_groups_prioritize_bubbles_closest_to_viewport_focus_y() {
        let lines = vec![
            [100_u16, 50, 260, 120],
            [105, 130, 255, 190], // clusters with top bubble (~center y=120)
            [620, 460, 820, 560], // middle bubble (~center y=510)
            [200, 840, 420, 930], // bottom bubble (~center y=885)
        ];

        let mid_first = group_line_boxes_into_bubble_groups(&lines, 500);
        assert_eq!(
            mid_first.len(),
            3,
            "two nearby top lines merge into one bubble"
        );
        assert_eq!(
            mid_first[0].0,
            [620, 460, 820, 560],
            "bubble closest to viewport center (y=500) must translate first"
        );

        let bottom_first = group_line_boxes_into_bubble_groups(&lines, 900);
        assert_eq!(
            bottom_first[0].0,
            [200, 840, 420, 930],
            "bubble closest to bottom viewport (y=900) must translate first"
        );
    }
}
