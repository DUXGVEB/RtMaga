//! Unified 2-Tier on-device AI inference orchestrator with hot-switching, generation-based
//! cancellation, offline NMT pack provisioning, and immediate hard-unload + RAM/disk cache purge.

use std::future::Future;
use std::path::{Path, PathBuf};
use std::pin::Pin;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering};
use std::time::Instant;

use mangacore::ProxyConfig;
use sha2::{Digest, Sha256};
use tauri::ipc::Channel;
use tauri::{AppHandle, Emitter};
use tokio::sync::{OwnedSemaphorePermit, RwLock, Semaphore, watch};
use tracing::debug;

use crate::android_env::AiRuntimeCapabilities;
use crate::error::AppError;
#[cfg(target_os = "android")]
use crate::services::ai::AiDownloadStage;
use crate::services::ai::cache::{AiResultCache, hex_lower};
use crate::services::ai::downloader::{
    DownloadControl, DownloadOutcome, cleanup_partial_tier2_downloads, delete_tier2_assets,
    download_tier2_bundle, installed_tier2_bytes, partial_tier2_bytes, resolve_storage_root,
};
#[cfg(not(target_os = "android"))]
use crate::services::ai::downloader::{delete_opus_nmt_pack, download_opus_nmt_packs};
#[cfg(not(target_os = "android"))]
use crate::services::ai::llama_tier2::GpuOffloadMode;
use crate::services::ai::llama_tier2::Tier2LlamaBackend;
use crate::services::ai::manifest::{
    SidecarTarget, TIER1_BUDGET_BYTES, tier1_ocr_assets, tier2_bundle_assets, total_bytes,
};
#[cfg(not(target_os = "android"))]
use crate::services::ai::nmt_opus::list_opus_nmt_packs;
use crate::services::ai::onnx_tier1::Tier1OnnxBackend;
use crate::services::ai::preprocess::{PreprocessedPage, preprocess_image_bytes};
use crate::services::ai::{
    AiDownloadProgressEvent, AiModelEntryView, AiModelStatus, AiNmtPackView, AiPageMode,
    AiStatusView, PageAiResultView, TranslatedRegionView,
};
use crate::settings::TranslationModelTier;
use crate::state::AppState;

/// Approximate per-language offline ML Kit translation model size (`~30 MB`).
#[cfg(target_os = "android")]
const MLKIT_MODEL_APPROX_BYTES: u64 = 30 * 1024 * 1024;

/// Core manga/app language codes managed via Android ML Kit offline models.
#[cfg(target_os = "android")]
const ANDROID_MLKIT_MANAGED_LANGS: [&str; 7] = ["ja", "zh", "ko", "en", "vi", "ru", "th"];

/// Callback invoked progressively as detected or translated speech bubbles complete.
pub(crate) type PartialRegionsCallback = Arc<dyn Fn(Vec<TranslatedRegionView>) + Send + Sync>;

/// Request scope passed to an [`InferenceBackend`] implementation.
pub(crate) struct InferenceRequest<'a> {
    pub app: Option<&'a AppHandle>,
    pub storage_root: &'a Path,
    pub temp_dir: &'a Path,
    pub page: &'a PreprocessedPage,
    pub target_lang: &'a str,
    pub mode: AiPageMode,
    /// Normalized vertical viewport center (`0..=1000`) used to translate visible bubbles first.
    pub focus_y: u16,
    /// Optional streaming callback emitted after detection and after each translated bubble chunk.
    pub on_partial: Option<PartialRegionsCallback>,
    #[cfg(not(target_os = "android"))]
    pub offload: GpuOffloadMode,
}

impl std::fmt::Debug for InferenceRequest<'_> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("InferenceRequest")
            .field("target_lang", &self.target_lang)
            .field("mode", &self.mode)
            .field("focus_y", &self.focus_y)
            .field("has_partial_cb", &self.on_partial.is_some())
            .finish_non_exhaustive()
    }
}

/// Completed page payload returned by a backend (including optional missing NMT packs or errors).
#[derive(Debug, Clone, Default)]
pub(crate) struct BackendPageResult {
    pub regions: Vec<TranslatedRegionView>,
    pub missing_nmt_packs: Vec<AiNmtPackView>,
    pub error: Option<String>,
}

/// Output produced by an [`InferenceBackend`] for a single preprocessed page.
#[derive(Debug)]
pub(crate) enum BackendOutput {
    /// Inference completed with zero or more normalized regions.
    Completed(BackendPageResult),
    /// Inference was aborted early because a newer generation arrived.
    Cancelled,
}

/// Object-safe async backend trait allowing seamless hot-switching between Tier 1 (`Lite`) and
/// Tier 2 (`Qwen3Vl2B`) without restarting the application.
pub(crate) trait InferenceBackend: Send + Sync {
    /// Identifies which [`TranslationModelTier`] this backend serves.
    fn tier(&self) -> TranslationModelTier;

    /// Returns `true` while native runtime sessions or sidecar processes are loaded in memory.
    #[expect(dead_code, reason = "trait method retained for backend parity")]
    fn is_loaded(&self) -> bool;

    /// Runs page inference on an already downscaled (`<= 1024px`) manga page.
    fn infer_page<'a>(
        &'a self,
        req: &'a InferenceRequest<'a>,
        cancel_rx: watch::Receiver<u64>,
        expected_gen: u64,
    ) -> Pin<Box<dyn Future<Output = Result<BackendOutput, AppError>> + Send + 'a>>;

    /// Cancels any active inference work immediately.
    #[expect(dead_code, reason = "trait method retained for backend parity")]
    fn cancel_active<'a>(
        &'a self,
        app: Option<&'a AppHandle>,
    ) -> Pin<Box<dyn Future<Output = ()> + Send + 'a>>;

    /// Hard-unloads native sessions / kills sidecar workers to reclaim RAM/VRAM immediately.
    fn hard_unload<'a>(
        &'a self,
        app: Option<&'a AppHandle>,
    ) -> Pin<Box<dyn Future<Output = ()> + Send + 'a>>;
}

impl InferenceBackend for Tier1OnnxBackend {
    fn tier(&self) -> TranslationModelTier {
        TranslationModelTier::Lite
    }

    fn is_loaded(&self) -> bool {
        self.is_loaded()
    }

    fn infer_page<'a>(
        &'a self,
        req: &'a InferenceRequest<'a>,
        cancel_rx: watch::Receiver<u64>,
        expected_gen: u64,
    ) -> Pin<Box<dyn Future<Output = Result<BackendOutput, AppError>> + Send + 'a>> {
        Box::pin(async move {
            match self.infer_page(req, cancel_rx, expected_gen).await? {
                Some(result) => Ok(BackendOutput::Completed(result)),
                None => Ok(BackendOutput::Cancelled),
            }
        })
    }

    fn cancel_active<'a>(
        &'a self,
        app: Option<&'a AppHandle>,
    ) -> Pin<Box<dyn Future<Output = ()> + Send + 'a>> {
        self.cancel_active(app);
        Box::pin(async {})
    }

    fn hard_unload<'a>(
        &'a self,
        app: Option<&'a AppHandle>,
    ) -> Pin<Box<dyn Future<Output = ()> + Send + 'a>> {
        Box::pin(async move {
            self.hard_unload(app).await;
        })
    }
}

impl InferenceBackend for Tier2LlamaBackend {
    fn tier(&self) -> TranslationModelTier {
        TranslationModelTier::Qwen3Vl2B
    }

    fn is_loaded(&self) -> bool {
        self.is_loaded()
    }

    fn infer_page<'a>(
        &'a self,
        req: &'a InferenceRequest<'a>,
        cancel_rx: watch::Receiver<u64>,
        expected_gen: u64,
    ) -> Pin<Box<dyn Future<Output = Result<BackendOutput, AppError>> + Send + 'a>> {
        Box::pin(async move {
            match self.infer_page(req, cancel_rx, expected_gen).await? {
                Some(regions) => Ok(BackendOutput::Completed(BackendPageResult {
                    regions,
                    missing_nmt_packs: Vec::new(),
                    error: None,
                })),
                None => Ok(BackendOutput::Cancelled),
            }
        })
    }

    fn cancel_active<'a>(
        &'a self,
        app: Option<&'a AppHandle>,
    ) -> Pin<Box<dyn Future<Output = ()> + Send + 'a>> {
        Box::pin(async move {
            self.cancel_active(app).await;
        })
    }

    fn hard_unload<'a>(
        &'a self,
        app: Option<&'a AppHandle>,
    ) -> Pin<Box<dyn Future<Output = ()> + Send + 'a>> {
        Box::pin(async move {
            self.hard_unload(app).await;
        })
    }
}

/// Central on-device AI subsystem owned by [`AppState`].
pub(crate) struct AiEngine {
    data_dir: PathBuf,
    active_tier: RwLock<TranslationModelTier>,
    active_engine: RwLock<crate::settings::TranslationEngine>,
    tier1: Arc<Tier1OnnxBackend>,
    tier2: Arc<Tier2LlamaBackend>,
    cache: AiResultCache,
    job_generation: AtomicU64,
    job_cancel_tx: watch::Sender<u64>,
    active_jobs: AtomicU32,
    download_running: AtomicBool,
    download_paused: AtomicBool,
    downloading_pack_id: RwLock<Option<String>>,
    download_control_tx: watch::Sender<DownloadControl>,
    inference_gate: Arc<Semaphore>,
}

impl std::fmt::Debug for AiEngine {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("AiEngine")
            .field("data_dir", &self.data_dir)
            .field(
                "job_generation",
                &self.job_generation.load(Ordering::Relaxed),
            )
            .field("active_jobs", &self.active_jobs.load(Ordering::Relaxed))
            .field(
                "download_running",
                &self.download_running.load(Ordering::Relaxed),
            )
            .finish_non_exhaustive()
    }
}

impl AiEngine {
    /// Constructs an idle [`AiEngine`] with zero models loaded in RAM.
    pub(crate) fn new(data_dir: &Path, initial_tier: TranslationModelTier) -> Self {
        let (job_cancel_tx, _job_rx) = watch::channel(0_u64);
        let (download_control_tx, _dl_rx) = watch::channel(DownloadControl::Running);
        Self {
            data_dir: data_dir.to_path_buf(),
            active_tier: RwLock::new(initial_tier),
            active_engine: RwLock::new(crate::settings::TranslationEngine::default()),
            tier1: Arc::new(Tier1OnnxBackend::new()),
            tier2: Arc::new(Tier2LlamaBackend::new()),
            cache: AiResultCache::new(data_dir),
            job_generation: AtomicU64::new(0),
            job_cancel_tx,
            active_jobs: AtomicU32::new(0),
            download_running: AtomicBool::new(false),
            download_paused: AtomicBool::new(false),
            downloading_pack_id: RwLock::new(None),
            download_control_tx,
            inference_gate: Arc::new(Semaphore::new(1)),
        }
    }

    /// Constructs an idle [`AiEngine`] with zero models loaded in RAM and explicit initial engine.
    pub(crate) fn new_with_engine(
        data_dir: &Path,
        initial_tier: TranslationModelTier,
        initial_engine: crate::settings::TranslationEngine,
    ) -> Self {
        let engine = Self::new(data_dir, initial_tier);
        if let Ok(mut guard) = engine.active_engine.try_write() {
            *guard = initial_engine;
        }
        engine
    }
    fn backend_for(&self, tier: TranslationModelTier) -> &dyn InferenceBackend {
        match tier {
            TranslationModelTier::Lite => self.tier1.as_ref(),
            TranslationModelTier::Qwen3Vl2B => self.tier2.as_ref(),
        }
    }

    /// Resolves the storage root for AI model weights.
    pub(crate) fn storage_root(&self, app: Option<&AppHandle>) -> PathBuf {
        resolve_storage_root(&self.data_dir, app)
    }

    /// Subscribes to the engine's live job-cancellation channel and returns `(rx, expected_gen)`.
    pub(crate) fn subscribe_cancel(&self) -> (watch::Receiver<u64>, u64) {
        let current_gen = self.job_generation.load(Ordering::Acquire);
        (self.job_cancel_tx.subscribe(), current_gen)
    }

    /// Builds a live [`AiStatusView`] snapshot for Settings -> Accessibility and the Reader AI pill.
    pub(crate) async fn status(&self, app: Option<&AppHandle>) -> AiStatusView {
        let storage_root = self.storage_root(app);
        let caps = app.map_or_else(
            AiRuntimeCapabilities::default,
            crate::android_env::get_runtime_capabilities,
        );
        let tier2_supported = if cfg!(target_os = "android") {
            caps.llama_jni_ready
        } else {
            true
        };
        let tier2_installed = tier2_supported && Tier2LlamaBackend::is_installed(&storage_root);
        let downloading = self.download_running.load(Ordering::Acquire);
        let downloading_pack = self.downloading_pack_id.read().await.clone();
        let tier2_downloading = downloading && downloading_pack.is_none();

        let mut active_tier = *self.active_tier.read().await;
        if active_tier == TranslationModelTier::Qwen3Vl2B && !tier2_installed {
            active_tier = TranslationModelTier::Lite;
        }

        let tier1_req = total_bytes(&tier1_ocr_assets()).min(TIER1_BUDGET_BYTES);
        let tier1_installed_bytes = Tier1OnnxBackend::installed_bytes(&storage_root, app);
        let sidecar_target = select_sidecar_target(&caps);
        let tier2_req = total_bytes(&tier2_bundle_assets(sidecar_target));
        let tier2_installed_bytes = installed_tier2_bytes(&storage_root);
        let tier2_partial_bytes = partial_tier2_bytes(&storage_root, sidecar_target);
        let download_paused = !tier2_installed
            && !tier2_downloading
            && (self.download_paused.load(Ordering::Acquire) || tier2_partial_bytes > 0);

        let tier2_status = if tier2_downloading {
            AiModelStatus::Downloading
        } else if tier2_installed {
            AiModelStatus::Ready
        } else {
            AiModelStatus::NotDownloaded
        };

        let tier1_accel = if cfg!(target_os = "android") {
            "XNNPACK / NNAPI".to_owned()
        } else if cfg!(target_os = "windows") {
            "DirectML / CPU".to_owned()
        } else {
            "CPU".to_owned()
        };

        let tier2_accel = if caps.vulkan_supported {
            "Vulkan (FP16 / Q8_0 KV)".to_owned()
        } else {
            "CPU (Q8_0 KV)".to_owned()
        };

        let models = vec![
            AiModelEntryView {
                tier: self.tier1.tier(),
                id: "lite_ocr_nmt".to_owned(),
                display_name: "Lite (Built-in)".to_owned(),
                status: AiModelStatus::Ready,
                installed_bytes: tier1_installed_bytes,
                required_bytes: tier1_req,
                ready: true,
                bundled: true,
                accelerator: tier1_accel,
            },
            AiModelEntryView {
                tier: self.tier2.tier(),
                id: "qwen3_vl_2b".to_owned(),
                display_name: "Qwen3-VL-2B (High Accuracy)".to_owned(),
                status: tier2_status,
                installed_bytes: tier2_installed_bytes,
                required_bytes: tier2_req,
                ready: tier2_installed,
                bundled: false,
                accelerator: tier2_accel,
            },
        ];

        #[cfg(not(target_os = "android"))]
        let nmt_packs = list_opus_nmt_packs(&storage_root, downloading_pack.as_deref());
        #[cfg(target_os = "android")]
        let nmt_packs =
            Self::collect_android_mlkit_pack_views(app, downloading_pack.as_deref()).await;

        #[cfg(target_os = "android")]
        let ocr_ready = caps.onnx_ready;
        #[cfg(not(target_os = "android"))]
        let ocr_ready =
            crate::services::ai::onnx_tier1::locate_tier1_model_dir(&storage_root, app).is_some();

        AiStatusView {
            active_tier,
            platform: current_platform().to_owned(),
            storage_dir: storage_root.to_string_lossy().into_owned(),
            tier1_ready: true,
            ocr_ready,
            tier2_supported,
            tier2_ready: tier2_installed,
            downloading,
            download_paused,
            tier2_partial_bytes,
            vulkan_supported: caps.vulkan_supported,
            loaded_in_memory: self.tier1.is_loaded() || self.tier2.is_loaded(),
            active_jobs: self.active_jobs.load(Ordering::Relaxed),
            models,
            nmt_packs,
            active_engine: *self.active_engine.read().await,
        }
    }

    #[cfg(target_os = "android")]
    async fn collect_android_mlkit_pack_views(
        app: Option<&AppHandle>,
        downloading_pack: Option<&str>,
    ) -> Vec<AiNmtPackView> {
        let installed_langs: Vec<String> = match app {
            Some(handle) => {
                let h = handle.clone();
                tokio::task::spawn_blocking(move || crate::android_env::list_ml_kit_models(&h))
                    .await
                    .unwrap_or_default()
            }
            None => Vec::new(),
        };
        ANDROID_MLKIT_MANAGED_LANGS
            .iter()
            .map(|&code| {
                let is_ready = installed_langs
                    .iter()
                    .any(|lang| lang.eq_ignore_ascii_case(code));
                android_mlkit_pack_view(code, is_ready, downloading_pack)
            })
            .collect()
    }

    /// Synchronizes the active tier from persisted settings without failing when weights are absent.
    pub(crate) async fn sync_active_tier(&self, tier: TranslationModelTier) {
        *self.active_tier.write().await = tier;
    }

    /// Updates the active translation engine (`gg_translate` or `ai_local`).
    pub(crate) async fn set_engine(&self, engine: crate::settings::TranslationEngine) {
        *self.active_engine.write().await = engine;
    }

    /// Hot-switches the active AI backend tier without restarting the app, hard-unloading the
    /// previously active tier to keep RAM minimal.
    ///
    /// # Errors
    ///
    /// Returns [`AppError::NotFound`] if `Qwen3Vl2B` is selected before downloading its weights or
    /// when the native Tier 2 runtime is unavailable on this build.
    pub(crate) async fn set_tier(
        &self,
        app: Option<&AppHandle>,
        tier: TranslationModelTier,
    ) -> Result<AiStatusView, AppError> {
        let storage_root = self.storage_root(app);
        if tier == TranslationModelTier::Qwen3Vl2B {
            if cfg!(target_os = "android") {
                let caps = app.map_or_else(
                    AiRuntimeCapabilities::default,
                    crate::android_env::get_runtime_capabilities,
                );
                if !caps.llama_jni_ready {
                    return Err(AppError::Internal {
                        message: "Qwen3-VL-2B native runtime is unavailable in this Android build"
                            .to_owned(),
                    });
                }
            }
            if !Tier2LlamaBackend::is_installed(&storage_root) {
                return Err(AppError::NotFound {
                    message: "Qwen3-VL-2B weights are not downloaded yet".to_owned(),
                });
            }
        }

        let prev = {
            let mut guard = self.active_tier.write().await;
            let old = *guard;
            *guard = tier;
            old
        };

        if prev != tier {
            let _ = self.cancel_jobs(app).await;
            self.backend_for(prev).hard_unload(app).await;
        }

        Ok(self.status(app).await)
    }

    /// Downloads the verified Tier 2 `Qwen3-VL-2B` bundle (and Windows `llama.cpp` sidecar on
    /// Windows), streaming progress over `on_progress` and `"ai://download-progress"`.
    ///
    /// Auto-registers and hot-switches active tier to `Qwen3Vl2B` upon completion.
    ///
    /// # Errors
    ///
    /// Returns [`AppError`] if a download is already running, unsupported on this build,
    /// cancelled, or fails verification.
    pub(crate) async fn download_tier2(
        &self,
        app: &AppHandle,
        proxy: Option<&ProxyConfig>,
        on_progress: Channel<AiDownloadProgressEvent>,
    ) -> Result<AiStatusView, AppError> {
        let caps = crate::android_env::get_runtime_capabilities(app);
        if cfg!(target_os = "android") && !caps.llama_jni_ready {
            return Err(AppError::Internal {
                message: "Qwen3-VL-2B native runtime is not bundled in this Android build"
                    .to_owned(),
            });
        }

        if self
            .download_running
            .compare_exchange(false, true, Ordering::AcqRel, Ordering::Acquire)
            .is_err()
        {
            return Err(AppError::Internal {
                message: "AI model download is already in progress".to_owned(),
            });
        }

        *self.downloading_pack_id.write().await = None;
        self.download_paused.store(false, Ordering::Release);
        let _ = self
            .download_control_tx
            .send_replace(DownloadControl::Running);
        let control_rx = self.download_control_tx.subscribe();
        let storage_root = self.storage_root(Some(app));
        let sidecar = select_sidecar_target(&caps);

        let app_clone = app.clone();
        let download_res =
            download_tier2_bundle(&storage_root, sidecar, proxy, control_rx, move |ev| {
                let _ = on_progress.send(ev.clone());
                let _ = app_clone.emit("ai://download-progress", &ev);
            })
            .await;

        self.download_running.store(false, Ordering::Release);
        let outcome = download_res?;
        match outcome {
            DownloadOutcome::Paused => {
                self.download_paused.store(true, Ordering::Release);
                return Ok(self.status(Some(app)).await);
            }
            DownloadOutcome::Cancelled => {
                self.download_paused.store(false, Ordering::Release);
                let _ = cleanup_partial_tier2_downloads(&storage_root).await;
                return Ok(self.status(Some(app)).await);
            }
            DownloadOutcome::Completed => {
                self.download_paused.store(false, Ordering::Release);
            }
        }

        // Auto-register and hot-switch immediately without restart.
        *self.active_tier.write().await = TranslationModelTier::Qwen3Vl2B;
        self.tier1.hard_unload(Some(app)).await;
        Ok(self.status(Some(app)).await)
    }

    /// Downloads one or more offline Lite NMT language packs (Windows OPUS-MT ONNX packs or
    /// Android ML Kit offline language models).
    ///
    /// # Errors
    ///
    /// Returns [`AppError`] if another download is active, a pack ID is invalid, or downloading
    /// fails.
    pub(crate) async fn download_nmt_packs(
        &self,
        app: &AppHandle,
        pack_ids: &[String],
        proxy: Option<&ProxyConfig>,
        on_progress: Channel<AiDownloadProgressEvent>,
    ) -> Result<AiStatusView, AppError> {
        if pack_ids.is_empty() {
            return Ok(self.status(Some(app)).await);
        }
        if self
            .download_running
            .compare_exchange(false, true, Ordering::AcqRel, Ordering::Acquire)
            .is_err()
        {
            return Err(AppError::Internal {
                message: "Another AI download is already in progress".to_owned(),
            });
        }

        let first_id = pack_ids.first().cloned();
        *self.downloading_pack_id.write().await = first_id;
        let _ = self
            .download_control_tx
            .send_replace(DownloadControl::Running);

        #[cfg(not(target_os = "android"))]
        let res = {
            let control_rx = self.download_control_tx.subscribe();
            let storage_root = self.storage_root(Some(app));
            let app_clone = app.clone();
            download_opus_nmt_packs(&storage_root, pack_ids, proxy, control_rx, move |ev| {
                let _ = on_progress.send(ev.clone());
                let _ = app_clone.emit("ai://download-progress", &ev);
            })
            .await
        };

        #[cfg(target_os = "android")]
        let res = {
            let _ = proxy;
            self.download_android_mlkit_packs(app, pack_ids, &on_progress)
                .await
        };

        *self.downloading_pack_id.write().await = None;
        self.download_running.store(false, Ordering::Release);
        res?;
        Ok(self.status(Some(app)).await)
    }

    #[cfg(target_os = "android")]
    async fn download_android_mlkit_packs(
        &self,
        app: &AppHandle,
        pack_ids: &[String],
        on_progress: &Channel<AiDownloadProgressEvent>,
    ) -> Result<(), AppError> {
        let total_count = u32::try_from(pack_ids.len()).unwrap_or(1);
        let total_bytes_est = u64::from(total_count).saturating_mul(MLKIT_MODEL_APPROX_BYTES);
        let emit_ev = |ev: AiDownloadProgressEvent| {
            let _ = on_progress.send(ev.clone());
            let _ = app.emit("ai://download-progress", &ev);
        };

        for (idx, lang) in pack_ids.iter().enumerate() {
            let file_index = u32::try_from(idx + 1).unwrap_or(total_count);
            let base_bytes = u64::try_from(idx)
                .unwrap_or(0)
                .saturating_mul(MLKIT_MODEL_APPROX_BYTES);
            if *self.download_control_tx.borrow() != DownloadControl::Running {
                emit_ev(AiDownloadProgressEvent {
                    stage: AiDownloadStage::Cancelled,
                    asset_id: lang.clone(),
                    file_index,
                    file_count: total_count,
                    downloaded_bytes: base_bytes,
                    total_bytes: total_bytes_est,
                    percent: 0.0,
                    speed_bytes_per_sec: 0,
                    message: Some("Download cancelled".to_owned()),
                });
                return Err(AppError::Internal {
                    message: "ML Kit language pack download cancelled".to_owned(),
                });
            }

            *self.downloading_pack_id.write().await = Some(lang.clone());
            #[expect(
                clippy::as_conversions,
                clippy::cast_precision_loss,
                reason = "small file index percentage for UI progress bar"
            )]
            let pct = ((idx as f32) / (total_count.max(1) as f32)) * 100.0;
            emit_ev(AiDownloadProgressEvent {
                stage: AiDownloadStage::Downloading,
                asset_id: lang.clone(),
                file_index,
                file_count: total_count,
                downloaded_bytes: base_bytes,
                total_bytes: total_bytes_est,
                percent: pct.max(5.0),
                speed_bytes_per_sec: 0,
                message: Some(format!("Downloading ML Kit model ({lang})")),
            });

            let h = app.clone();
            let lang_owned = lang.clone();
            let dl_step = tokio::task::spawn_blocking(move || {
                crate::android_env::download_ml_kit_model(&h, &lang_owned)
            })
            .await
            .map_err(|e| AppError::Internal {
                message: format!("ML Kit download worker failed: {e}"),
            })
            .and_then(|inner| inner);

            if let Err(err) = dl_step {
                emit_ev(AiDownloadProgressEvent {
                    stage: AiDownloadStage::Failed,
                    asset_id: lang.clone(),
                    file_index,
                    file_count: total_count,
                    downloaded_bytes: base_bytes,
                    total_bytes: total_bytes_est,
                    percent: pct,
                    speed_bytes_per_sec: 0,
                    message: Some(err.to_string()),
                });
                return Err(err);
            }
        }

        emit_ev(AiDownloadProgressEvent {
            stage: AiDownloadStage::Completed,
            asset_id: pack_ids.first().cloned().unwrap_or_default(),
            file_index: total_count,
            file_count: total_count,
            downloaded_bytes: total_bytes_est,
            total_bytes: total_bytes_est,
            percent: 100.0,
            speed_bytes_per_sec: 0,
            message: Some("Offline translation pack ready".to_owned()),
        });
        Ok(())
    }

    /// Deletes a single downloaded offline Lite NMT language pack.
    ///
    /// # Errors
    ///
    /// Returns [`AppError`] if removal fails or the pack ID is invalid.
    pub(crate) async fn delete_nmt_pack(
        &self,
        app: Option<&AppHandle>,
        pack_id: &str,
    ) -> Result<AiStatusView, AppError> {
        let _ = self.cancel_jobs(app).await;
        self.tier1.hard_unload(app).await;

        #[cfg(not(target_os = "android"))]
        {
            let storage_root = self.storage_root(app);
            delete_opus_nmt_pack(&storage_root, pack_id).await?;
        }

        #[cfg(target_os = "android")]
        {
            let handle = app.ok_or_else(|| AppError::Internal {
                message: "Android AppHandle unavailable for ML Kit deletion".to_owned(),
            })?;
            let h = handle.clone();
            let lang = pack_id.to_owned();
            tokio::task::spawn_blocking(move || crate::android_env::delete_ml_kit_model(&h, &lang))
                .await
                .map_err(|e| AppError::Internal {
                    message: format!("ML Kit deletion worker failed: {e}"),
                })??;
        }

        Ok(self.status(app).await)
    }

    /// Pauses an active Tier 2 model download immediately while preserving `.part` files on disk
    /// for HTTP `Range` resumption.
    pub(crate) async fn pause_download(&self, app: Option<&AppHandle>) -> AiStatusView {
        self.download_paused.store(true, Ordering::Release);
        let _ = self
            .download_control_tx
            .send_replace(DownloadControl::Pause);
        self.status(app).await
    }

    /// Stops any active or paused AI model download completely and removes all partial `.part` files.
    pub(crate) async fn cancel_download(&self, app: Option<&AppHandle>) -> AiStatusView {
        self.download_paused.store(false, Ordering::Release);
        let _ = self.download_control_tx.send_replace(DownloadControl::Stop);
        if !self.download_running.load(Ordering::Acquire) {
            let storage_root = self.storage_root(app);
            let _ = cleanup_partial_tier2_downloads(&storage_root).await;
        }
        self.status(app).await
    }

    /// Cancels downloads/jobs, hard-unloads Tier 2, removes Tier 2 files from disk, and switches
    /// active tier back to `Lite`.
    ///
    /// # Errors
    ///
    /// Returns [`AppError`] if removing downloaded Tier 2 directories fails.
    pub(crate) async fn delete_tier2(
        &self,
        app: Option<&AppHandle>,
    ) -> Result<AiStatusView, AppError> {
        self.download_paused.store(false, Ordering::Release);
        let _ = self.download_control_tx.send_replace(DownloadControl::Stop);
        let _ = self.cancel_jobs(app).await;
        self.tier2.hard_unload(app).await;

        let storage_root = self.storage_root(app);
        delete_tier2_assets(&storage_root).await?;
        *self.active_tier.write().await = TranslationModelTier::Lite;
        Ok(self.status(app).await)
    }

    /// Returns the current monotonic AI job generation counter.
    #[must_use]
    pub(crate) fn current_job_generation(&self) -> u64 {
        self.job_generation.load(Ordering::Acquire)
    }

    /// Returns the currently configured translation model tier.
    pub(crate) async fn active_tier(&self) -> TranslationModelTier {
        *self.active_tier.read().await
    }

    /// Returns the currently active translation engine.
    pub(crate) async fn active_engine(&self) -> crate::settings::TranslationEngine {
        *self.active_engine.read().await
    }

    /// Unloads only Tier 2 (local LLM sidecar / JNI context) without touching Tier 1 OCR or
    /// cached translations — called when switching engine away from `ai_local` to reclaim RAM.
    pub(crate) async fn unload_tier2(&self, app: Option<&AppHandle>) {
        self.tier2.hard_unload(app).await;
    }

    /// Increments the monotonic generation counter and cancels all queued / in-flight inference
    /// jobs immediately (used on fast page swipe or user cancellation).
    pub(crate) async fn cancel_jobs(&self, app: Option<&AppHandle>) -> u64 {
        let next = self
            .job_generation
            .fetch_add(1, Ordering::AcqRel)
            .saturating_add(1);
        let _ = self.job_cancel_tx.send_replace(next);
        // On Android, `android_env::cancel_active_ai_jobs` cancels both Tier 1 and Tier 2 inside
        // the single `AiRuntimePlugin`, so pass `None` to sub-backends to avoid 3x JNI calls.
        #[cfg(target_os = "android")]
        {
            self.tier1.cancel_active(None);
            self.tier2.cancel_active(None).await;
            if let Some(handle) = app {
                crate::android_env::cancel_active_ai_jobs(handle);
            }
        }
        #[cfg(not(target_os = "android"))]
        {
            self.tier1.cancel_active(app);
            self.tier2.cancel_active(app).await;
        }
        next
    }

    /// Immediately cancels all active jobs, hard-unloads ALL native ONNX sessions / Windows
    /// `llama-server.exe` sidecars / Android JNI contexts, clears + shrinks the in-memory `DashMap`
    /// cache, and deletes ALL AI disk cache files under `<data_dir>/cache/ai/`.
    ///
    /// Never touches downloaded Tier 2 weights or NMT packs under `ai_models/`.
    ///
    /// # Errors
    ///
    /// Returns [`AppError`] if removing AI disk cache files fails.
    pub(crate) async fn hard_unload_and_purge(
        &self,
        app: Option<&AppHandle>,
    ) -> Result<AiStatusView, AppError> {
        let _ = self.cancel_jobs(app).await;
        #[cfg(target_os = "android")]
        {
            self.tier1.hard_unload(None).await;
            self.tier2.hard_unload(None).await;
            if let Some(handle) = app {
                let _ = crate::android_env::hard_unload_all_ai(handle);
            }
        }
        #[cfg(not(target_os = "android"))]
        {
            self.tier1.hard_unload(app).await;
            self.tier2.hard_unload(app).await;
        }
        let _stats = self.cache.purge_all().await?;
        Ok(self.status(app).await)
    }

    /// Hard-unloads all AI runtimes, purges RAM/disk caches, and purges SQLite Tier 2 & Tier 3
    /// caches while preserving Tier 1 (`series_ai_context` and `series_glossary`).
    ///
    /// # Errors
    ///
    /// Returns [`AppError`] if purging disk or SQLite caches fails.
    pub(crate) async fn hard_unload_and_purge_with_db(
        &self,
        app: Option<&AppHandle>,
        db: &crate::repo::Database,
    ) -> Result<AiStatusView, AppError> {
        let status = self.hard_unload_and_purge(app).await?;
        db.purge_ai_tier2_and_tier3_caches().await?;
        Ok(status)
    }

    /// v4.1.0 Dual-Engine page translation with 3-Tier Cache, Tier 2 OCR reuse, 3-Stream Context,
    /// XML protocol, hallucination retry, and Cache Integrity Guard.
    ///
    /// # Errors
    ///
    /// Returns [`AppError`] if image decoding or fatal runtime errors occur.
    #[expect(
        clippy::too_many_arguments,
        clippy::too_many_lines,
        clippy::fn_params_excessive_bools,
        reason = "v4.1.0 page translation entrypoint carries optional series/chapter/layout/engine/refresh context"
    )]
    pub(crate) async fn translate_page_with_context(
        &self,
        app: Option<&AppHandle>,
        image_bytes: &[u8],
        page_key: &str,
        target_lang: &str,
        mode: AiPageMode,
        focus_y: Option<u16>,
        on_region: Option<&tauri::ipc::Channel<TranslatedRegionView>>,
        series_id: Option<i64>,
        chapter_id: Option<&str>,
        page_index: Option<i64>,
        layout: Option<crate::services::ai::ReadingLayoutMode>,
        engine_override: Option<crate::settings::TranslationEngine>,
        force_refresh: bool,
        db: Option<&crate::repo::Database>,
        proxy: Option<&mangacore::ProxyConfig>,
    ) -> Result<PageAiResultView, AppError> {
        let started = Instant::now();
        let normalized_lang = normalize_target_lang(target_lang);
        let target_lang = normalized_lang.as_str();
        if mode.is_detect_only() {
            return self
                .infer_raw_bytes(
                    app,
                    page_key.to_owned(),
                    image_bytes.to_vec(),
                    target_lang.to_owned(),
                    mode,
                    self.job_generation.load(Ordering::Relaxed),
                    started,
                    focus_y.unwrap_or(500),
                    None,
                )
                .await;
        }

        let storage_root = self.storage_root(app);
        let requested_engine = match engine_override {
            Some(e) => e,
            None => *self.active_engine.read().await,
        };
        let caps = app.map_or_else(
            AiRuntimeCapabilities::default,
            crate::android_env::get_runtime_capabilities,
        );
        let tier2_supported = if cfg!(target_os = "android") {
            caps.llama_jni_ready
        } else {
            true
        };
        let tier2_installed = tier2_supported && Tier2LlamaBackend::is_installed(&storage_root);

        // STRICT: Never silently fall back from Local AI (`ai_local`) to Google Translate.
        // Surface an explicit actionable error so users know Local AI is not ready/installed.
        if requested_engine == crate::settings::TranslationEngine::AiLocal && !tier2_installed {
            let err_msg = if tier2_supported {
                "Local AI model (Qwen3-VL-2B) is not downloaded yet. Download it in the AI panel or switch to GG Translate."
            } else {
                "Local AI (Qwen3-VL-2B) native runtime is unavailable in this build. Switch engine to GG Translate."
            };
            return Ok(PageAiResultView {
                page_key: page_key.to_owned(),
                tier_used: TranslationModelTier::Qwen3Vl2B,
                target_lang: target_lang.to_owned(),
                detect_only: false,
                from_cache: false,
                cancelled: false,
                aborted: false,
                elapsed_ms: u64::try_from(started.elapsed().as_millis()).unwrap_or(u64::MAX),
                image_width: 0,
                image_height: 0,
                regions: Vec::new(),
                missing_nmt_packs: Vec::new(),
                error: Some(err_msg.to_owned()),
                engine_used: crate::settings::TranslationEngine::AiLocal,
                fallback_from_ai_local: false,
                new_characters: Vec::new(),
            });
        }

        let effective_engine = requested_engine;
        let pre_fallback_from_ai_local = false;

        let page_hash = AiResultCache::compute_image_hash(image_bytes);
        let mut main_context = String::new();
        let mut glossary_terms = Vec::new();
        if let (Some(sid), Some(database)) = (series_id, db) {
            if matches!(
                effective_engine,
                crate::settings::TranslationEngine::AiLocal
            ) && let Ok(Some(ctx)) = database.get_series_ai_context(sid).await
            {
                main_context = ctx.main_context;
            }
            if let Ok(entries) = database.list_series_glossary(sid, true).await {
                glossary_terms = entries
                    .into_iter()
                    .map(|g| crate::services::ai::protocol::GlossaryTerm {
                        raw_name: g.raw_name,
                        translated_name: g.translated_name,
                        pronouns: g.pronouns,
                        note: g.note,
                    })
                    .collect();
            }
        }

        let context_hash = if matches!(
            effective_engine,
            crate::settings::TranslationEngine::GgTranslate
        ) {
            AiResultCache::compute_context_hash("", &glossary_terms)
        } else {
            AiResultCache::compute_context_hash(&main_context, &glossary_terms)
        };
        let tier3_key = AiResultCache::tier3_cache_key(
            &page_hash,
            effective_engine,
            &context_hash,
            target_lang,
        );

        if !force_refresh
            && let Some(mut cached) = self.cache.get(&tier3_key).await
            && cached.error.is_none()
            && !cached.regions.is_empty()
        {
            cached.from_cache = true;
            cached.engine_used = effective_engine;
            cached.fallback_from_ai_local = pre_fallback_from_ai_local;
            if let Some(ch) = on_region {
                for r in &cached.regions {
                    let _ = ch.send(r.clone());
                }
            }
            return Ok(cached);
        }

        if !force_refresh
            && let Some(database) = db
            && let Ok(Some(json)) = database
                .get_ai_translation_cache(
                    &page_hash,
                    AiResultCache::engine_id_str(effective_engine),
                    &context_hash,
                    target_lang,
                )
                .await
            && let Ok(mut parsed) = serde_json::from_str::<PageAiResultView>(&json)
            && parsed.error.is_none()
            && !parsed.regions.is_empty()
        {
            parsed.from_cache = true;
            parsed.engine_used = effective_engine;
            parsed.fallback_from_ai_local = pre_fallback_from_ai_local;
            if let Some(ch) = on_region {
                for r in &parsed.regions {
                    let _ = ch.send(r.clone());
                }
            }
            return Ok(parsed);
        }

        let expected_gen = self.job_generation.load(Ordering::Acquire);
        let cancel_rx = self.job_cancel_tx.subscribe();
        let make_cancelled =
            |img_w: u32, img_h: u32, tier: TranslationModelTier| PageAiResultView {
                page_key: page_key.to_owned(),
                tier_used: tier,
                target_lang: target_lang.to_owned(),
                detect_only: false,
                from_cache: false,
                cancelled: true,
                aborted: true,
                elapsed_ms: u64::try_from(started.elapsed().as_millis()).unwrap_or(u64::MAX),
                image_width: img_w,
                image_height: img_h,
                regions: Vec::new(),
                missing_nmt_packs: Vec::new(),
                error: None,
                engine_used: effective_engine,
                fallback_from_ai_local: pre_fallback_from_ai_local,
                new_characters: Vec::new(),
            };

        let Some(_permit) = self.acquire_inference_permit(expected_gen).await? else {
            let tier = *self.active_tier.read().await;
            return Ok(make_cancelled(0, 0, tier));
        };

        self.active_jobs.fetch_add(1, Ordering::AcqRel);
        let _active_guard = ActiveJobGuard(&self.active_jobs);

        if *cancel_rx.borrow() != expected_gen {
            let tier = *self.active_tier.read().await;
            return Ok(make_cancelled(0, 0, tier));
        }

        // Tier 2 OCR Cache lookup or PP-OCRv6_tiny extraction.
        #[expect(
            clippy::items_after_statements,
            reason = "local serialization DTO for Tier 2 OCR cache"
        )]
        #[derive(serde::Serialize, serde::Deserialize)]
        struct CachedOcrBox {
            bbox: [u16; 4],
            text: String,
            confidence: f32,
        }
        let mut raw_boxes: Option<(u32, u32, Vec<crate::services::ai::clustering::RawOcrBox>)> =
            None;
        if let (Some(chap_id), Some(p_idx), Some(database)) = (chapter_id, page_index, db)
            && let Ok(Some((w, h, b_json))) =
                database.get_ai_ocr_cache(chap_id, p_idx, &page_hash).await
            && let Ok(cached_boxes) = serde_json::from_str::<Vec<CachedOcrBox>>(&b_json)
            && (!cached_boxes.is_empty() || !force_refresh)
        {
            let boxes = cached_boxes
                .into_iter()
                .map(|b| crate::services::ai::clustering::RawOcrBox {
                    bbox: b.bbox,
                    text: b.text,
                    confidence: b.confidence,
                })
                .collect();
            raw_boxes = Some((w, h, boxes));
        }

        let (image_width, image_height, boxes) = if let Some(hit) = raw_boxes {
            hit
        } else {
            let raw_vec = image_bytes.to_vec();
            let page_owned = tokio::task::spawn_blocking(move || {
                crate::services::ai::preprocess::preprocess_image_bytes(&raw_vec)
            })
            .await
            .map_err(|e| AppError::Internal {
                message: format!("preprocess worker failed: {e}"),
            })??;
            if *cancel_rx.borrow() != expected_gen {
                let tier = *self.active_tier.read().await;
                return Ok(make_cancelled(
                    page_owned.original_width,
                    page_owned.original_height,
                    tier,
                ));
            }
            let req = InferenceRequest {
                app,
                storage_root: &storage_root,
                temp_dir: &self.cache.temp_dir(),
                page: &page_owned,
                target_lang,
                mode: AiPageMode::Translate,
                focus_y: focus_y.unwrap_or(500),
                on_partial: None,
                #[cfg(not(target_os = "android"))]
                offload: GpuOffloadMode::CpuFallback,
            };
            let Some((w, h, extracted)) = self
                .tier1
                .extract_ocr_boxes(&req, cancel_rx.clone(), expected_gen)
                .await?
            else {
                let tier = *self.active_tier.read().await;
                return Ok(make_cancelled(
                    page_owned.original_width,
                    page_owned.original_height,
                    tier,
                ));
            };
            if *cancel_rx.borrow() != expected_gen {
                let tier = *self.active_tier.read().await;
                return Ok(make_cancelled(w, h, tier));
            }
            if !extracted.is_empty()
                && let (Some(chap_id), Some(p_idx), Some(database)) = (chapter_id, page_index, db)
            {
                let to_cache: Vec<CachedOcrBox> = extracted
                    .iter()
                    .map(|b| CachedOcrBox {
                        bbox: b.bbox,
                        text: b.text.clone(),
                        confidence: b.confidence,
                    })
                    .collect();
                if let Ok(b_json) = serde_json::to_string(&to_cache) {
                    let _ = database
                        .put_ai_ocr_cache(chap_id, p_idx, &page_hash, w, h, &b_json)
                        .await;
                }
            }
            (w, h, extracted)
        };

        let bubbles = crate::services::ai::clustering::cluster_and_order_bubbles(
            &boxes,
            layout.unwrap_or_default(),
        );

        let mut new_characters = Vec::new();
        let final_engine = effective_engine;
        let mut translation_error: Option<String> = None;
        let mut has_partial_ocr_fallback = false;
        let translated_texts: Vec<String> = if bubbles.is_empty() {
            Vec::new()
        } else {
            match effective_engine {
                crate::settings::TranslationEngine::GgTranslate => {
                    if let Some(texts) = crate::services::ai::gg_translate::translate_bubbles_gg(
                        proxy,
                        &bubbles,
                        target_lang,
                        &glossary_terms,
                        cancel_rx.clone(),
                        expected_gen,
                    )
                    .await?
                    {
                        texts
                    } else {
                        let tier = *self.active_tier.read().await;
                        return Ok(make_cancelled(image_width, image_height, tier));
                    }
                }
                crate::settings::TranslationEngine::AiLocal => {
                    let sys_prompt = crate::services::ai::protocol::build_translation_system_prompt(
                        target_lang,
                        &main_context,
                        &glossary_terms,
                    );
                    let usr_prompt =
                        crate::services::ai::protocol::build_translation_user_payload(&bubbles);
                    let mut parsed_ok = None;
                    for temp in [0.15_f32, 0.02_f32] {
                        let Some(raw) = self
                            .tier2
                            .infer_text_only(
                                app,
                                &storage_root,
                                &sys_prompt,
                                &usr_prompt,
                                temp,
                                cancel_rx.clone(),
                                expected_gen,
                            )
                            .await?
                        else {
                            return Ok(make_cancelled(
                                image_width,
                                image_height,
                                TranslationModelTier::Qwen3Vl2B,
                            ));
                        };
                        let parsed = crate::services::ai::protocol::parse_xml_translation_output(
                            &raw, &bubbles,
                        );
                        // Reject outputs where the model failed to produce XML tags for the page
                        // (0 translated bubbles or majority raw-OCR backfill) so we retry at low
                        // temperature instead of treating raw OCR as a valid translation.
                        let has_sufficient_coverage = bubbles.is_empty()
                            || (parsed.translated_count > 0
                                && parsed.translated_count.saturating_mul(2) >= bubbles.len());
                        if !has_sufficient_coverage {
                            continue;
                        }
                        let src_all: String = bubbles
                            .iter()
                            .map(|b| b.source_text.as_str())
                            .collect::<Vec<_>>()
                            .join("\n");
                        let out_all: String = bubbles
                            .iter()
                            .map(|b| {
                                parsed
                                    .translations
                                    .get(&b.id)
                                    .map_or(b.source_text.as_str(), String::as_str)
                            })
                            .collect::<Vec<_>>()
                            .join("\n");
                        if matches!(
                            crate::services::ai::protocol::check_hallucination(&src_all, &out_all),
                            crate::services::ai::protocol::HallucinationVerdict::Ok
                        ) {
                            parsed_ok = Some(parsed);
                            break;
                        }
                    }

                    if let Some(parsed) = parsed_ok {
                        has_partial_ocr_fallback = parsed.fallback_count > 0;
                        new_characters = parsed.new_characters;
                        bubbles
                            .iter()
                            .map(|b| {
                                parsed
                                    .translations
                                    .get(&b.id)
                                    .cloned()
                                    .unwrap_or_else(|| b.source_text.clone())
                            })
                            .collect()
                    } else {
                        // STRICT: Never silently switch to GG Translate when Local AI fails.
                        translation_error = Some(
                            "Local AI failed to produce a valid translation for this page. Tap Retry."
                                .to_owned(),
                        );
                        Vec::new()
                    }
                }
            }
        };

        if *cancel_rx.borrow() != expected_gen {
            let tier = match final_engine {
                crate::settings::TranslationEngine::GgTranslate => TranslationModelTier::Lite,
                crate::settings::TranslationEngine::AiLocal => TranslationModelTier::Qwen3Vl2B,
            };
            return Ok(make_cancelled(image_width, image_height, tier));
        }

        let regions: Vec<TranslatedRegionView> = if translation_error.is_some() {
            Vec::new()
        } else {
            bubbles
                .iter()
                .zip(translated_texts)
                .map(|(b, text)| TranslatedRegionView {
                    text,
                    source_text: Some(b.source_text.clone()),
                    bbox: b.bbox,
                    confidence: b.confidence,
                    id: b.id,
                    rect: b.rect,
                    role: b.role,
                })
                .collect()
        };

        if let Some(ch) = on_region {
            for r in &regions {
                let _ = ch.send(r.clone());
            }
        }

        let result = PageAiResultView {
            page_key: page_key.to_owned(),
            tier_used: match final_engine {
                crate::settings::TranslationEngine::GgTranslate => TranslationModelTier::Lite,
                crate::settings::TranslationEngine::AiLocal => TranslationModelTier::Qwen3Vl2B,
            },
            target_lang: target_lang.to_owned(),
            detect_only: false,
            from_cache: false,
            cancelled: false,
            aborted: false,
            elapsed_ms: u64::try_from(started.elapsed().as_millis()).unwrap_or(u64::MAX),
            image_width,
            image_height,
            regions,
            missing_nmt_packs: Vec::new(),
            error: translation_error,
            engine_used: final_engine,
            fallback_from_ai_local: false,
            new_characters,
        };

        // Cache Integrity Guard: NEVER persist cancelled, errored, empty, or partially
        // untranslated (raw-OCR fallback) results into durable caches.
        if !result.cancelled
            && !result.aborted
            && result.error.is_none()
            && !result.regions.is_empty()
            && !has_partial_ocr_fallback
            && *cancel_rx.borrow() == expected_gen
        {
            let final_context_hash = if matches!(
                final_engine,
                crate::settings::TranslationEngine::GgTranslate
            ) {
                AiResultCache::compute_context_hash("", &glossary_terms)
            } else {
                context_hash.clone()
            };
            let final_tier3_key = AiResultCache::tier3_cache_key(
                &page_hash,
                final_engine,
                &final_context_hash,
                target_lang,
            );
            self.cache.put(&final_tier3_key, &result).await;
            if let Some(database) = db
                && let Ok(json) = serde_json::to_string(&result)
            {
                let _ = database
                    .put_ai_translation_cache(
                        &page_hash,
                        AiResultCache::engine_id_str(final_engine),
                        &final_context_hash,
                        target_lang,
                        &json,
                    )
                    .await;
            }
        }

        Ok(result)
    }

    /// Runs speech-bubble detection (`AiPageMode::DetectOnly`) or progressive viewport-first
    /// on-device manga page translation (`AiPageMode::Translate`) for a signed `img://` `page_token`.
    ///
    /// # Errors
    ///
    /// Returns [`AppError`] if resolving or decoding the page image fails, or the active backend
    /// returns an unrecoverable inference error.
    #[expect(dead_code, reason = "legacy entrypoint retained for compatibility")]
    #[expect(
        clippy::too_many_arguments,
        reason = "page translation entrypoint carries optional streaming channel and viewport focus coordinate"
    )]
    pub(crate) async fn translate_page(
        &self,
        app: Option<&AppHandle>,
        state: &AppState,
        page_token: &str,
        target_lang: &str,
        mode: AiPageMode,
        client_generation: Option<u64>,
        focus_y: u16,
        on_progress: Option<Channel<PageAiResultView>>,
    ) -> Result<PageAiResultView, AppError> {
        let started = Instant::now();
        let normalized_lang = normalize_target_lang(target_lang);
        let page_key = derive_page_key(page_token);
        let storage_root = self.storage_root(app);

        let selected_tier = self.resolve_effective_tier(&storage_root, mode).await;
        let expected_gen = self.capture_request_generation(client_generation);

        let cache_key = AiResultCache::cache_key(&page_key, selected_tier, &normalized_lang, mode);
        if let Some(hit) = self.cache.get(&cache_key).await {
            return Ok(hit);
        }

        let (raw_bytes, _mime, _verified) =
            crate::image_proxy::resolve_image_bytes(state, page_token).await?;

        self.infer_raw_bytes(
            app,
            page_key,
            raw_bytes,
            normalized_lang,
            mode,
            expected_gen,
            started,
            focus_y,
            on_progress,
        )
        .await
    }

    fn capture_request_generation(&self, _client_generation: Option<u64>) -> u64 {
        self.job_generation.load(Ordering::Acquire)
    }

    /// Core inference path operating directly on raw image bytes (also exercised by unit tests).
    #[expect(
        clippy::too_many_arguments,
        clippy::too_many_lines,
        reason = "internal page inference pipeline carrying cache key, bytes, target language, mode, focus coordinate, and streaming channel"
    )]
    pub(crate) async fn infer_raw_bytes(
        &self,
        app: Option<&AppHandle>,
        page_key: String,
        raw_bytes: Vec<u8>,
        target_lang: String,
        mode: AiPageMode,
        expected_gen: u64,
        started: Instant,
        focus_y: u16,
        on_progress: Option<Channel<PageAiResultView>>,
    ) -> Result<PageAiResultView, AppError> {
        let storage_root = self.storage_root(app);
        let effective_tier = self.resolve_effective_tier(&storage_root, mode).await;
        let cache_key = AiResultCache::cache_key(&page_key, effective_tier, &target_lang, mode);

        if let Some(hit) = self.cache.get(&cache_key).await {
            return Ok(hit);
        }
        if self.job_generation.load(Ordering::Acquire) != expected_gen {
            return Ok(cancelled_result(
                page_key,
                effective_tier,
                target_lang,
                mode,
                started,
            ));
        }

        let preprocessed = tokio::task::spawn_blocking(move || preprocess_image_bytes(&raw_bytes))
            .await
            .map_err(|e| AppError::Internal {
                message: format!("AI image preprocessing task failed: {e}"),
            })??;

        let Some(permit) = self.acquire_inference_permit(expected_gen).await? else {
            return Ok(cancelled_result(
                page_key,
                effective_tier,
                target_lang,
                mode,
                started,
            ));
        };

        self.active_jobs.fetch_add(1, Ordering::AcqRel);
        let _active_guard = ActiveJobGuard(&self.active_jobs);

        #[cfg(not(target_os = "android"))]
        let offload = resolve_desktop_offload(app);
        let on_partial = build_partial_regions_callback(
            on_progress,
            &page_key,
            effective_tier,
            &target_lang,
            mode,
            started,
            preprocessed.original_width,
            preprocessed.original_height,
        );

        let temp_dir = self.cache.temp_dir();
        let req = InferenceRequest {
            app,
            storage_root: &storage_root,
            temp_dir: &temp_dir,
            page: &preprocessed,
            target_lang: &target_lang,
            mode,
            focus_y: focus_y.min(1000),
            on_partial,
            #[cfg(not(target_os = "android"))]
            offload,
        };

        let backend = self.backend_for(effective_tier);
        debug!(tier = ?backend.tier(), ?mode, "dispatching page AI inference");
        let backend_out = backend
            .infer_page(&req, self.job_cancel_tx.subscribe(), expected_gen)
            .await;

        drop(permit);

        match backend_out? {
            BackendOutput::Cancelled => Ok(cancelled_result(
                page_key,
                effective_tier,
                target_lang,
                mode,
                started,
            )),
            BackendOutput::Completed(page_res) => {
                let elapsed_ms = u64::try_from(started.elapsed().as_millis()).unwrap_or(u64::MAX);
                let cacheable = page_res.missing_nmt_packs.is_empty()
                    && page_res.error.is_none()
                    && !page_res.regions.is_empty();
                let result = PageAiResultView {
                    page_key,
                    tier_used: effective_tier,
                    target_lang,
                    detect_only: mode.is_detect_only(),
                    from_cache: false,
                    cancelled: false,
                    elapsed_ms,
                    image_width: preprocessed.original_width,
                    image_height: preprocessed.original_height,
                    regions: page_res.regions,
                    missing_nmt_packs: page_res.missing_nmt_packs,
                    error: page_res.error,
                    engine_used: crate::settings::TranslationEngine::default(),
                    fallback_from_ai_local: false,
                    aborted: false,
                    new_characters: Vec::new(),
                };
                if cacheable {
                    self.cache.put(&cache_key, &result).await;
                }
                Ok(result)
            }
        }
    }

    async fn acquire_inference_permit(
        &self,
        expected_gen: u64,
    ) -> Result<Option<OwnedSemaphorePermit>, AppError> {
        let mut cancel_rx = self.job_cancel_tx.subscribe();
        let permit = tokio::select! {
            acq = Arc::clone(&self.inference_gate).acquire_owned() => {
                acq.map_err(|_| AppError::Internal {
                    message: "AI inference semaphore closed".to_owned(),
                })?
            }
            () = wait_until_generation_changes(&mut cancel_rx, expected_gen) => {
                return Ok(None);
            }
        };
        if self.job_generation.load(Ordering::Acquire) != expected_gen {
            drop(permit);
            return Ok(None);
        }
        Ok(Some(permit))
    }

    async fn resolve_effective_tier(
        &self,
        storage_root: &Path,
        mode: AiPageMode,
    ) -> TranslationModelTier {
        let _started = Instant::now();
        if mode.is_detect_only() {
            return TranslationModelTier::Lite;
        }
        let requested = *self.active_tier.read().await;
        if requested == TranslationModelTier::Qwen3Vl2B
            && Tier2LlamaBackend::is_installed(storage_root)
        {
            TranslationModelTier::Qwen3Vl2B
        } else {
            TranslationModelTier::Lite
        }
    }
}

/// Builds an [`AiNmtPackView`] for an Android ML Kit offline language model.
#[cfg(target_os = "android")]
pub(crate) fn android_mlkit_pack_view(
    lang_code: &str,
    ready: bool,
    downloading_pack_id: Option<&str>,
) -> AiNmtPackView {
    let norm = lang_code.trim().to_ascii_lowercase();
    let display = match norm.as_str() {
        "ja" => "Japanese (JA)",
        "zh" => "Chinese (ZH)",
        "ko" => "Korean (KO)",
        "en" => "English (EN)",
        "vi" => "Vietnamese (VI)",
        "ru" => "Russian (RU)",
        "th" => "Thai (TH)",
        _ => lang_code,
    };
    let downloading = downloading_pack_id.is_some_and(|id| id.eq_ignore_ascii_case(&norm));
    let status = if downloading {
        AiModelStatus::Downloading
    } else if ready {
        AiModelStatus::Ready
    } else {
        AiModelStatus::NotDownloaded
    };
    AiNmtPackView {
        id: norm.clone(),
        display_name: display.to_owned(),
        source_lang: norm.clone(),
        target_lang: norm,
        status,
        installed_bytes: if ready { MLKIT_MODEL_APPROX_BYTES } else { 0 },
        required_bytes: MLKIT_MODEL_APPROX_BYTES,
        ready,
    }
}

struct ActiveJobGuard<'a>(&'a AtomicU32);

impl Drop for ActiveJobGuard<'_> {
    fn drop(&mut self) {
        self.0.fetch_sub(1, Ordering::AcqRel);
    }
}

async fn wait_until_generation_changes(cancel_rx: &mut watch::Receiver<u64>, expected_gen: u64) {
    loop {
        if *cancel_rx.borrow() != expected_gen {
            return;
        }
        if cancel_rx.changed().await.is_err() {
            return;
        }
    }
}

#[cfg(not(target_os = "android"))]
fn resolve_desktop_offload(app: Option<&AppHandle>) -> GpuOffloadMode {
    let caps = app.map_or_else(
        AiRuntimeCapabilities::default,
        crate::android_env::get_runtime_capabilities,
    );
    if caps.vulkan_supported {
        GpuOffloadMode::VulkanFull
    } else {
        GpuOffloadMode::CpuFallback
    }
}

#[expect(
    clippy::too_many_arguments,
    reason = "packs page metadata needed to construct streamed PageAiResultView frames"
)]
fn build_partial_regions_callback(
    on_progress: Option<Channel<PageAiResultView>>,
    page_key: &str,
    effective_tier: TranslationModelTier,
    target_lang: &str,
    mode: AiPageMode,
    started: Instant,
    original_width: u32,
    original_height: u32,
) -> Option<PartialRegionsCallback> {
    let ch = on_progress?;
    let pk = page_key.to_owned();
    let tl = target_lang.to_owned();
    let cb: PartialRegionsCallback = Arc::new(move |regions: Vec<TranslatedRegionView>| {
        let elapsed_ms = u64::try_from(started.elapsed().as_millis()).unwrap_or(u64::MAX);
        let _ = ch.send(PageAiResultView {
            page_key: pk.clone(),
            tier_used: effective_tier,
            target_lang: tl.clone(),
            detect_only: mode.is_detect_only(),
            from_cache: false,
            cancelled: false,
            elapsed_ms,
            image_width: original_width,
            image_height: original_height,
            regions,
            missing_nmt_packs: Vec::new(),
            error: None,
            engine_used: crate::settings::TranslationEngine::default(),
            fallback_from_ai_local: false,
            aborted: false,
            new_characters: Vec::new(),
        });
    });
    Some(cb)
}

fn cancelled_result(
    page_key: String,
    tier_used: TranslationModelTier,
    target_lang: String,
    mode: AiPageMode,
    started: Instant,
) -> PageAiResultView {
    PageAiResultView {
        page_key,
        tier_used,
        target_lang,
        detect_only: mode.is_detect_only(),
        from_cache: false,
        cancelled: true,
        elapsed_ms: u64::try_from(started.elapsed().as_millis()).unwrap_or(u64::MAX),
        image_width: 0,
        image_height: 0,
        regions: Vec::new(),
        missing_nmt_packs: Vec::new(),
        error: None,
        engine_used: crate::settings::TranslationEngine::default(),
        fallback_from_ai_local: false,
        aborted: true,
        new_characters: Vec::new(),
    }
}

pub(crate) fn derive_page_key_pub(page_token: &str) -> String {
    derive_page_key(page_token)
}

fn derive_page_key(page_token: &str) -> String {
    let digest = Sha256::digest(page_token.as_bytes());
    let hex = hex_lower(&digest);
    hex.chars().take(24).collect()
}

fn normalize_target_lang(raw: &str) -> String {
    let trimmed = raw.trim().to_ascii_lowercase();
    match trimmed.as_str() {
        "vi" | "zh" | "ja" | "ru" | "ko" | "th" | "en" => trimmed,
        _ => "en".to_owned(),
    }
}

const fn select_sidecar_target(caps: &AiRuntimeCapabilities) -> SidecarTarget {
    if cfg!(target_os = "windows") {
        if caps.vulkan_supported {
            SidecarTarget::WindowsVulkan
        } else {
            SidecarTarget::WindowsCpu
        }
    } else {
        SidecarTarget::None
    }
}

const fn current_platform() -> &'static str {
    if cfg!(target_os = "android") {
        "android"
    } else if cfg!(target_os = "windows") {
        "windows"
    } else {
        "other"
    }
}

#[cfg(test)]
mod tests {
    use std::io::Cursor;

    use image::{DynamicImage, ImageBuffer, ImageFormat, Rgb};

    use super::*;

    fn synthetic_manga_page_png() -> Vec<u8> {
        let mut img = ImageBuffer::from_pixel(400, 600, Rgb([60_u8, 60, 60]));
        for y in 80..220 {
            for x in 180..360 {
                img.put_pixel(x, y, Rgb([252_u8, 252, 252]));
            }
        }
        for y in 110..190 {
            if y % 6 == 0 {
                for x in 210..330 {
                    img.put_pixel(x, y, Rgb([20_u8, 20, 20]));
                }
            }
        }
        let mut out = Cursor::new(Vec::new());
        DynamicImage::ImageRgb8(img)
            .write_to(&mut out, ImageFormat::Png)
            .expect("encode synthetic manga page");
        out.into_inner()
    }

    #[tokio::test]
    async fn engine_detects_bubble_caches_cancels_and_hard_purges() {
        let root = std::env::temp_dir().join(format!(
            "rtmaga_engine_test_{}_{}",
            std::process::id(),
            crate::repo::now_unix_secs()
        ));
        std::fs::create_dir_all(&root).expect("create test data_dir");

        let engine = AiEngine::new(&root, TranslationModelTier::Lite);
        let status = engine.status(None).await;
        assert_eq!(
            status.active_tier,
            TranslationModelTier::Lite,
            "starts Lite"
        );
        assert!(status.tier1_ready, "Tier 1 always ready");
        assert!(!status.tier2_ready, "Tier 2 not downloaded yet");
        assert!(!status.loaded_in_memory, "idle engine uses zero model RAM");

        let switch_err = engine
            .set_tier(None, TranslationModelTier::Qwen3Vl2B)
            .await
            .expect_err("cannot switch to undownloaded Tier 2");
        assert!(
            matches!(switch_err, AppError::NotFound { .. }),
            "expected NotFound when Tier 2 weights are missing"
        );

        let page_bytes = synthetic_manga_page_png();
        let gen0 = engine.job_generation.load(Ordering::Acquire);
        let res = engine
            .infer_raw_bytes(
                None,
                "page-bubble-1".to_owned(),
                page_bytes.clone(),
                "en".to_owned(),
                AiPageMode::DetectOnly,
                gen0,
                Instant::now(),
                500,
                None,
            )
            .await
            .expect("detect_only bubble inference succeeds");
        assert!(!res.cancelled, "fresh job not cancelled");
        assert!(!res.from_cache, "first run computes fresh");
        assert!(
            !res.regions.is_empty(),
            "synthetic speech bubble must be detected by Tier 1"
        );

        let cached = engine
            .infer_raw_bytes(
                None,
                "page-bubble-1".to_owned(),
                page_bytes.clone(),
                "en".to_owned(),
                AiPageMode::DetectOnly,
                gen0,
                Instant::now(),
                500,
                None,
            )
            .await
            .expect("cached lookup succeeds");
        assert!(cached.from_cache, "second request served from cache");

        let gen1 = engine.cancel_jobs(None).await;
        assert!(gen1 > gen0, "generation monotonically increases");
        let stale = engine
            .infer_raw_bytes(
                None,
                "page-bubble-2".to_owned(),
                page_bytes,
                "en".to_owned(),
                AiPageMode::DetectOnly,
                gen0,
                Instant::now(),
                500,
                None,
            )
            .await
            .expect("stale job returns cancelled result cleanly");
        assert!(stale.cancelled, "stale generation aborts immediately");

        let after_purge = engine
            .hard_unload_and_purge(None)
            .await
            .expect("hard_unload_and_purge succeeds");
        assert!(
            !after_purge.loaded_in_memory,
            "loaded_in_memory is false after hard unload"
        );
        let ai_cache_dir = root.join("cache").join("ai");
        let leftover_files = std::fs::read_dir(&ai_cache_dir).map_or(0, Iterator::count);
        assert_eq!(leftover_files, 0, "all AI disk cache files purged");

        let _ = std::fs::remove_dir_all(&root);
    }

    #[tokio::test]
    async fn hard_unload_then_translate_with_older_client_generation_succeeds() {
        let root = std::env::temp_dir().join(format!(
            "rtmaga_engine_toggle_test_{}_{}",
            std::process::id(),
            crate::repo::now_unix_secs()
        ));
        std::fs::create_dir_all(&root).expect("create test data_dir");

        let engine = AiEngine::new(&root, TranslationModelTier::Lite);
        let stale_client_gen = engine.job_generation.load(Ordering::Acquire);

        let _ = engine
            .hard_unload_and_purge(None)
            .await
            .expect("first hard_unload_and_purge succeeds");
        let _ = engine
            .hard_unload_and_purge(None)
            .await
            .expect("second hard_unload_and_purge succeeds");
        let server_gen_after_purge = engine.job_generation.load(Ordering::Acquire);
        assert!(
            server_gen_after_purge > stale_client_gen,
            "hard_unload_and_purge must advance server job_generation"
        );

        let page_bytes = synthetic_manga_page_png();
        let expected_gen = engine.capture_request_generation(Some(stale_client_gen));
        assert_eq!(
            expected_gen, server_gen_after_purge,
            "fresh request must capture current server generation despite older client_generation"
        );

        let res = engine
            .infer_raw_bytes(
                None,
                "page-after-toggle".to_owned(),
                page_bytes.clone(),
                "en".to_owned(),
                AiPageMode::DetectOnly,
                expected_gen,
                Instant::now(),
                500,
                None,
            )
            .await
            .expect("translation after hard_unload_and_purge succeeds");
        assert!(
            !res.cancelled,
            "fresh translation with older client_generation must NOT be cancelled"
        );
        assert!(
            !res.regions.is_empty(),
            "detected speech bubble must be returned after OFF -> ON toggle"
        );

        let _ = engine.cancel_jobs(None).await;
        let cancelled = engine
            .infer_raw_bytes(
                None,
                "page-cancelled-midflight".to_owned(),
                page_bytes,
                "en".to_owned(),
                AiPageMode::DetectOnly,
                expected_gen,
                Instant::now(),
                500,
                None,
            )
            .await
            .expect("post-start cancellation returns cancelled result cleanly");
        assert!(
            cancelled.cancelled,
            "generation bump after request start must cancel in-flight job"
        );

        let _ = std::fs::remove_dir_all(&root);
    }

    #[tokio::test]
    async fn gg_translate_never_requests_opus_nmt_packs() {
        let root = std::env::temp_dir().join(format!(
            "rtmaga_gg_no_opus_{}_{}",
            std::process::id(),
            crate::repo::now_unix_secs()
        ));
        std::fs::create_dir_all(&root).expect("create test data_dir");

        let engine = AiEngine::new_with_engine(
            &root,
            TranslationModelTier::Lite,
            crate::settings::TranslationEngine::GgTranslate,
        );
        let status = engine.status(None).await;
        assert_eq!(
            status.active_engine,
            crate::settings::TranslationEngine::GgTranslate,
            "engine must be gg_translate"
        );
        let page_bytes = synthetic_manga_page_png();
        let res = engine
            .translate_page_with_context(
                None,
                &page_bytes,
                "gg-no-opus",
                "vi",
                AiPageMode::Translate,
                Some(500),
                None,
                None,
                None,
                None,
                None,
                Some(crate::settings::TranslationEngine::GgTranslate),
                false,
                None,
                None,
            )
            .await;
        // Without bundled ai-lite OCR models in temp dir, it must fail cleanly with NotFound (OCR)
        // or succeed with empty missing_nmt_packs, NEVER requesting OPUS-MT packs.
        match res {
            Ok(out) => assert!(
                out.missing_nmt_packs.is_empty(),
                "gg_translate must never request OPUS-MT packs"
            ),
            Err(err) => assert!(
                matches!(err, AppError::NotFound { .. }),
                "missing OCR must report NotFound, got: {err}"
            ),
        }

        let _ = std::fs::remove_dir_all(&root);
    }

    #[tokio::test]
    async fn ai_local_without_weights_returns_explicit_error_without_gg_fallback() {
        let root = std::env::temp_dir().join(format!(
            "rtmaga_ailocal_no_fallback_{}_{}",
            std::process::id(),
            crate::repo::now_unix_secs()
        ));
        std::fs::create_dir_all(&root).expect("create test data_dir");

        let engine = AiEngine::new_with_engine(
            &root,
            TranslationModelTier::Lite,
            crate::settings::TranslationEngine::AiLocal,
        );
        let status = engine.status(None).await;
        assert!(
            !status.tier2_ready,
            "Tier 2 weights must not exist in fresh temp dir"
        );
        assert_eq!(
            status.active_engine,
            crate::settings::TranslationEngine::AiLocal,
            "active_engine reflects user selection"
        );

        let page_bytes = synthetic_manga_page_png();
        let res = engine
            .translate_page_with_context(
                None,
                &page_bytes,
                "ai-local-missing-weights",
                "vi",
                AiPageMode::Translate,
                Some(500),
                None,
                None,
                None,
                None,
                None,
                Some(crate::settings::TranslationEngine::AiLocal),
                false,
                None,
                None,
            )
            .await
            .expect("missing weights returns structured result with explicit error");
        assert_eq!(
            res.engine_used,
            crate::settings::TranslationEngine::AiLocal,
            "must stay on ai_local instead of silently switching to gg_translate"
        );
        assert!(
            !res.fallback_from_ai_local,
            "must not fall back to gg_translate"
        );
        assert!(
            res.error.is_some(),
            "must surface an explicit error telling user Qwen3-VL-2B is not downloaded"
        );

        let _ = std::fs::remove_dir_all(&root);
    }

    #[tokio::test]
    #[expect(
        clippy::too_many_lines,
        reason = "end-to-end async test verifies active job counter, SQLite persistence, and Tier 2/3 cache invariants"
    )]
    async fn translate_page_with_context_never_underflows_active_jobs_and_preserves_sqlite_tier2_tier3()
     {
        let root = std::env::temp_dir().join(format!(
            "rtmaga_active_jobs_test_{}_{}",
            std::process::id(),
            crate::repo::now_unix_secs()
        ));
        std::fs::create_dir_all(&root).expect("create test data_dir");

        let db = crate::repo::Database::open_in_memory()
            .await
            .expect("open in-memory db");
        let engine = AiEngine::new_with_engine(
            &root,
            TranslationModelTier::Lite,
            crate::settings::TranslationEngine::GgTranslate,
        );

        let page_bytes = synthetic_manga_page_png();
        let page_hash = AiResultCache::compute_image_hash(&page_bytes);
        // Seed Tier 2 OCR with an empty bubble list so translation completes offline deterministically.
        db.put_ai_ocr_cache("chap://1", 0, &page_hash, 400, 600, "[]")
            .await
            .expect("seed tier 2 ocr");

        let res = engine
            .translate_page_with_context(
                None,
                &page_bytes,
                "active-jobs-check",
                "vi",
                AiPageMode::Translate,
                Some(500),
                None,
                None,
                Some("chap://1"),
                Some(0),
                None,
                Some(crate::settings::TranslationEngine::GgTranslate),
                false,
                Some(&db),
                None,
            )
            .await
            .expect("empty-bubble translation succeeds offline");
        assert_eq!(
            res.engine_used,
            crate::settings::TranslationEngine::GgTranslate
        );
        assert_eq!(
            engine.active_jobs.load(Ordering::Acquire),
            0,
            "active_jobs must return to 0 and never underflow to u32::MAX"
        );

        // Seed a non-empty Tier 3 translation cache entry to verify SQLite Tier 2 & Tier 3 survive unload.
        let seeded = PageAiResultView {
            regions: vec![TranslatedRegionView {
                id: 1,
                text: "Xin chào".to_owned(),
                source_text: Some("こんにちは".to_owned()),
                bbox: [100, 100, 300, 200],
                rect: crate::services::ai::clustering::bbox_u16_to_normalized_rect([
                    100, 100, 300, 200,
                ]),
                role: crate::services::ai::BubbleRole::Dialogue,
                confidence: 0.95,
            }],
            ..res
        };
        let empty_ctx_hash = AiResultCache::compute_context_hash("", &[]);
        db.put_ai_translation_cache(
            &page_hash,
            AiResultCache::engine_id_str(crate::settings::TranslationEngine::GgTranslate),
            &empty_ctx_hash,
            "vi",
            &serde_json::to_string(&seeded).expect("serialize seeded result"),
        )
        .await
        .expect("seed tier 3 cache");

        // Unloading RAM/tmp cache must preserve SQLite Tier 2 & Tier 3 for 0ms re-open (Choice 3A).
        let _ = engine
            .hard_unload_and_purge(None)
            .await
            .expect("hard_unload_and_purge succeeds");
        let cached_ocr = db
            .get_ai_ocr_cache("chap://1", 0, &page_hash)
            .await
            .expect("query tier 2");
        assert!(
            cached_ocr.is_some(),
            "SQLite Tier 2 OCR must survive unload"
        );

        let cached_res = engine
            .translate_page_with_context(
                None,
                &page_bytes,
                "active-jobs-check",
                "vi",
                AiPageMode::Translate,
                Some(500),
                None,
                None,
                Some("chap://1"),
                Some(0),
                None,
                Some(crate::settings::TranslationEngine::GgTranslate),
                false,
                Some(&db),
                None,
            )
            .await
            .expect("SQLite Tier 3 cache hit succeeds");
        assert!(cached_res.from_cache, "served from preserved SQLite Tier 3");
        assert_eq!(cached_res.regions.len(), 1);

        let _ = std::fs::remove_dir_all(&root);
    }
}
