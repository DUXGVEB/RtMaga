use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::time::{Duration, Instant};

use dashmap::DashMap;
use mangacore::engine_tune::{
    CanvasReadPolicy, DomainEngineRule, EngineKind, EnginePreviewDiff, MangaExtractionSnapshot,
    PickedElementSample, SavedFilterRule, SourceExtractionSnapshot, StoppedEngine, UrlHostPolicy,
    apply_chapter_level, apply_manga_filter_rule, apply_manga_level, apply_source_filter_rule,
    apply_source_level, build_chapter_level_pool, build_manga_level_pool, build_source_level_pool,
    clamp_engine_level, compute_chapter_list_preview_diff, compute_image_list_preview_diff,
    compute_source_preview_diff, extract_baseline_manga_snapshot, normalize_rule_domain,
    sanitize_picked_samples, search_manga_filter, search_source_filter, snapshot_from_catalog_page,
};
use mangacore::pipeline::constants::ENGINE_TUNE_WATCHDOG_SECS;
use mangacore::url_manga::failure::detect_challenge_markers;
use mangacore::url_manga::meta::FoundChapter;
use mangacore::{CancellationToken, log_domain_str};
use serde::{Deserialize, Serialize};
use tauri::AppHandle;
use tokio::sync::Mutex;
use tracing::{info, warn};
use url::Url;

use crate::android_webview::{AndroidUrlMangaWebView, TargetPickerRequest};
use crate::error::AppError;
use crate::repo::now_unix_secs;
use crate::state::AppState;

const MIN_RAM_MB_FOR_ENGINE_TUNE: u64 = 64;
const MIN_STORAGE_BYTES_FOR_ENGINE_TUNE: u64 = 50 * 1024 * 1024;

#[derive(Debug)]
struct ActiveEngineTask {
    task_id: u64,
    cancel: CancellationToken,
    captcha_paused: Arc<AtomicBool>,
    last_progress_ms: Arc<AtomicU64>,
    force_stop_reason: Arc<std::sync::Mutex<Option<String>>>,
    temp_dir: PathBuf,
}

#[derive(Debug)]
pub(crate) struct EngineTuneManager {
    next_task_id: AtomicU64,
    active_task: Mutex<Option<ActiveEngineTask>>,
    stopped_engines: DashMap<(String, EngineKind), StoppedEngine>,
    manga_stopped_engines: DashMap<(i64, EngineKind), StoppedEngine>,
    session_canvas_pins: DashMap<(i64, EngineKind), StoppedEngine>,
    pending_chapter_previews: DashMap<(String, i8), Vec<FoundChapter>>,
    session_canvas_rules: DashMap<String, DomainEngineRule>,
    session_html_only_chapters: DashMap<String, bool>,
    pending_recovery_notice: AtomicBool,
}

impl EngineTuneManager {
    pub(crate) fn new() -> Self {
        Self {
            next_task_id: AtomicU64::new(1),
            active_task: Mutex::new(None),
            stopped_engines: DashMap::new(),
            manga_stopped_engines: DashMap::new(),
            session_canvas_pins: DashMap::new(),
            pending_chapter_previews: DashMap::new(),
            session_canvas_rules: DashMap::new(),
            session_html_only_chapters: DashMap::new(),
            pending_recovery_notice: AtomicBool::new(false),
        }
    }

    pub(crate) fn record_stopped_engine(
        &self,
        raw_url_or_host: &str,
        kind: EngineKind,
        engine: StoppedEngine,
    ) {
        let domain = normalize_rule_domain(raw_url_or_host);
        if !domain.is_empty() {
            self.stopped_engines.insert((domain, kind), engine);
        }
    }

    pub(crate) fn record_manga_stopped_engine(
        &self,
        manga_id: i64,
        kind: EngineKind,
        engine: StoppedEngine,
    ) {
        if manga_id > 0 {
            self.manga_stopped_engines.insert((manga_id, kind), engine);
        }
    }

    pub(crate) fn has_recorded_stopped_engine(
        &self,
        raw_url_or_host: &str,
        kind: EngineKind,
    ) -> bool {
        let domain = normalize_rule_domain(raw_url_or_host);
        !domain.is_empty() && self.stopped_engines.contains_key(&(domain, kind))
    }

    pub(crate) fn last_stopped_engine(
        &self,
        raw_url_or_host: &str,
        kind: EngineKind,
    ) -> StoppedEngine {
        self.last_stopped_engine_for(raw_url_or_host, kind, None)
    }

    pub(crate) fn last_stopped_engine_for(
        &self,
        raw_url_or_host: &str,
        kind: EngineKind,
        manga_id: Option<i64>,
    ) -> StoppedEngine {
        if let Some(mid) = manga_id
            && let Some(entry) = self.manga_stopped_engines.get(&(mid, kind))
        {
            return *entry;
        }
        let domain = normalize_rule_domain(raw_url_or_host);
        let default_engine = match kind {
            EngineKind::Source => StoppedEngine::SourceGenericHtml,
            EngineKind::Chapter => StoppedEngine::ChapterStaticHtml,
            _ => StoppedEngine::MangaStaticHtml,
        };
        self.stopped_engines
            .get(&(domain, kind))
            .map_or(default_engine, |r| *r)
    }

    pub(crate) fn get_session_canvas_pin(
        &self,
        manga_id: i64,
        kind: EngineKind,
    ) -> Option<StoppedEngine> {
        self.session_canvas_pins.get(&(manga_id, kind)).map(|r| *r)
    }

    pub(crate) fn set_session_canvas_pin(
        &self,
        manga_id: i64,
        kind: EngineKind,
        engine: StoppedEngine,
    ) {
        self.session_canvas_pins.insert((manga_id, kind), engine);
    }

    pub(crate) fn remove_session_canvas_pin(&self, manga_id: i64, kind: EngineKind) -> bool {
        self.session_canvas_pins.remove(&(manga_id, kind)).is_some()
    }

    pub(crate) fn store_pending_chapter_preview(
        &self,
        raw_url: &str,
        level: i8,
        chapters: Vec<FoundChapter>,
    ) {
        let key = raw_url.trim().trim_end_matches('/').to_owned();
        if key.is_empty() {
            return;
        }
        self.pending_chapter_previews
            .retain(|(existing_url, _), _| existing_url != &key);
        self.pending_chapter_previews.insert((key, level), chapters);
    }

    pub(crate) fn take_pending_chapter_preview(
        &self,
        raw_url: &str,
        level: i8,
    ) -> Option<Vec<FoundChapter>> {
        let key = raw_url.trim().trim_end_matches('/').to_owned();
        self.pending_chapter_previews
            .remove(&(key, level))
            .map(|(_, chaps)| chaps)
    }

    pub(crate) fn set_chapter_html_only(&self, chapter_url: &str) {
        let key = chapter_url.trim().trim_end_matches('/').to_owned();
        if !key.is_empty() {
            self.session_html_only_chapters.insert(key, true);
        }
    }

    pub(crate) fn chapter_canvas_policy(&self, chapter_url: &str) -> CanvasReadPolicy {
        let key = chapter_url.trim().trim_end_matches('/');
        if self.session_html_only_chapters.contains_key(key) {
            CanvasReadPolicy::HtmlCssOnly
        } else {
            CanvasReadPolicy::AskUser
        }
    }

    pub(crate) fn get_session_canvas_rule(&self, session_key: &str) -> Option<DomainEngineRule> {
        self.session_canvas_rules
            .get(session_key)
            .map(|r| r.clone())
    }

    pub(crate) fn set_session_canvas_rule(&self, session_key: String, rule: DomainEngineRule) {
        self.session_canvas_rules.insert(session_key, rule);
    }

    pub(crate) fn mark_recovery_notice(&self) {
        self.pending_recovery_notice.store(true, Ordering::Release);
    }

    pub(crate) fn consume_recovery_notice(&self) -> bool {
        self.pending_recovery_notice.swap(false, Ordering::AcqRel)
    }
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct EngineTuneStateView {
    pub domain: String,
    pub kind: EngineKind,
    pub stopped_engine: StoppedEngine,
    pub pinned_engine: Option<StoppedEngine>,
    pub active_level: i8,
    pub undo_level: Option<i8>,
    pub can_undo: bool,
    pub has_active_filter: bool,
    pub has_previous_filter: bool,
    pub recovery_status: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct EngineLevelPreviewView {
    pub task_id: u64,
    pub status: String,
    pub stopped_engine: StoppedEngine,
    pub current_level: i8,
    pub proposed_level: i8,
    pub diff: EnginePreviewDiff,
    pub captcha_url: Option<String>,
    pub suggest_webview: bool,
    pub error_reason: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct ReportWrongRunView {
    pub task_id: u64,
    pub status: String,
    pub stopped_engine: StoppedEngine,
    pub matched: bool,
    pub tried_filters: usize,
    pub winning_rule: Option<SavedFilterRule>,
    pub diff: EnginePreviewDiff,
    pub cross_check_passed: Option<bool>,
    pub cross_check_url: Option<String>,
    pub cross_check_count: Option<usize>,
    pub captcha_url: Option<String>,
    pub suggest_webview: bool,
    pub error_reason: Option<String>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct PickerLabelsPayload {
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

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct PickerSessionView {
    pub cancelled: bool,
    pub samples: Vec<PickedElementSample>,
    pub final_url: String,
    pub captcha_detected: bool,
    pub webview_crashed: bool,
    pub error: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum CanvasScopeMode {
    NormalDomain,
    CanvasSessionOnly,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum CaptchaPauseMode {
    Paused,
    Running,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum CaptchaRetryState {
    Initial,
    AfterUserSolved,
}

fn epoch_ms() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .ok()
        .and_then(|d| u64::try_from(d.as_millis()).ok())
        .unwrap_or(0)
}

fn session_rule_key(url: &str, kind: EngineKind) -> String {
    format!(
        "{}:{}",
        kind.as_storage_str(),
        url.trim().trim_end_matches('/')
    )
}

pub(crate) async fn startup_recover_engine_tune(state: &AppState) {
    let tmp_root = state.data_dir.join("cache").join("engine_tune_tmp");
    let _ = tokio::fs::remove_dir_all(&tmp_root).await;
    match state.db.recover_interrupted_engine_tune_tasks().await {
        Ok(rows) if !rows.is_empty() => {
            for temp_dir in rows.iter().flatten() {
                let _ = tokio::fs::remove_dir_all(temp_dir).await;
            }
            state.engine_tune.mark_recovery_notice();
            info!(
                recovered = rows.len(),
                "recovered interrupted engine tuning tasks and cleaned temp files"
            );
        }
        Err(err) => {
            warn!(%err, "failed to recover engine tune journal on startup");
        }
        _ => {}
    }
}

pub(crate) async fn load_effective_rule(
    state: &AppState,
    url: &str,
    kind: EngineKind,
    scope: CanvasScopeMode,
) -> Option<DomainEngineRule> {
    if scope == CanvasScopeMode::CanvasSessionOnly {
        return state
            .engine_tune
            .get_session_canvas_rule(&session_rule_key(url, kind));
    }
    let domain = normalize_rule_domain(url);
    state
        .db
        .load_domain_engine_rule(&domain, kind)
        .await
        .ok()
        .flatten()
}

pub(crate) async fn load_effective_manga_pin(
    state: &AppState,
    manga_id: Option<i64>,
    kind: EngineKind,
    scope: CanvasScopeMode,
) -> Option<StoppedEngine> {
    let mid = manga_id.filter(|&id| id > 0)?;
    if !matches!(kind, EngineKind::Manga | EngineKind::Chapter) {
        return None;
    }
    if scope == CanvasScopeMode::CanvasSessionOnly {
        return state.engine_tune.get_session_canvas_pin(mid, kind);
    }
    state
        .db
        .load_manga_pinned_engine(mid, kind)
        .await
        .ok()
        .flatten()
}

fn resolve_stopped_engine_with_disk_cache(
    state: &AppState,
    raw_url: &str,
    kind: EngineKind,
    manga_id: Option<i64>,
) -> StoppedEngine {
    if let Some(mid) = manga_id
        && let Some(entry) = state.engine_tune.manga_stopped_engines.get(&(mid, kind))
    {
        return *entry;
    }
    let domain = normalize_rule_domain(raw_url);
    if !domain.is_empty()
        && let Some(entry) = state.engine_tune.stopped_engines.get(&(domain, kind))
    {
        return *entry;
    }
    if kind == EngineKind::Manga
        && let Ok(parsed) = Url::parse(raw_url.trim())
        && let Some(host) = parsed.host_str().map(str::to_ascii_lowercase)
        && let Some(cached_layer) = mangacore::url_manga::read_layer_cache(
            &crate::services::url_manga::offline_root(&state.data_dir),
            &host,
        )
    {
        return StoppedEngine::from_url_manga_layer(cached_layer);
    }
    state
        .engine_tune
        .last_stopped_engine_for(raw_url, kind, manga_id)
}

pub(crate) async fn get_engine_tune_state(
    state: &AppState,
    url: &str,
    kind: EngineKind,
    scope: CanvasScopeMode,
    manga_id: Option<i64>,
) -> Result<EngineTuneStateView, AppError> {
    let domain = normalize_rule_domain(url);
    let pinned_engine = load_effective_manga_pin(state, manga_id, kind, scope).await;
    let stopped_engine = resolve_stopped_engine_with_disk_cache(state, url, kind, manga_id);
    let rule = load_effective_rule(state, url, kind, scope).await;
    let (active_level, undo_level, has_active_filter, has_previous_filter, resolved_engine) =
        match rule {
            Some(r) => (
                r.active_level,
                r.undo_level,
                r.active_filter.is_some(),
                r.previous_filter.is_some(),
                pinned_engine.unwrap_or(r.stopped_engine),
            ),
            None => (
                0,
                None,
                false,
                false,
                pinned_engine.unwrap_or(stopped_engine),
            ),
        };
    Ok(EngineTuneStateView {
        domain,
        kind,
        stopped_engine: resolved_engine,
        pinned_engine,
        active_level,
        can_undo: undo_level.is_some() || pinned_engine.is_some(),
        undo_level,
        has_active_filter,
        has_previous_filter,
        recovery_status: state
            .engine_tune
            .consume_recovery_notice()
            .then(|| "interrupted_recovered".to_owned()),
    })
}

pub(crate) async fn save_manga_pinned_engine(
    state: &AppState,
    raw_url: &str,
    kind: EngineKind,
    scope: CanvasScopeMode,
    manga_id: i64,
    stopped_engine_override: Option<StoppedEngine>,
) -> Result<EngineTuneStateView, AppError> {
    if manga_id <= 0 || !matches!(kind, EngineKind::Manga | EngineKind::Chapter) {
        return Err(AppError::Internal {
            message: "unsupported_kind".to_owned(),
        });
    }
    let engine = stopped_engine_override.unwrap_or_else(|| {
        resolve_stopped_engine_with_disk_cache(state, raw_url, kind, Some(manga_id))
    });
    match scope {
        CanvasScopeMode::CanvasSessionOnly => {
            state
                .engine_tune
                .set_session_canvas_pin(manga_id, kind, engine);
        }
        CanvasScopeMode::NormalDomain => {
            state
                .db
                .save_manga_pinned_engine_atomic(manga_id, kind, engine)
                .await?;
        }
    }
    info!(
        host = %log_domain_str(raw_url),
        manga_id,
        kind = kind.as_storage_str(),
        engine = engine.as_str(),
        "saved per-manga pinned engine"
    );
    get_engine_tune_state(state, raw_url, kind, scope, Some(manga_id)).await
}

fn check_device_resources(app: &AppHandle) -> Result<(), &'static str> {
    if !crate::android_env::is_network_available(app) {
        return Err("network_lost");
    }
    if let Some(avail_bytes) = crate::android_env::get_available_storage_bytes(app)
        && avail_bytes < MIN_STORAGE_BYTES_FOR_ENGINE_TUNE
    {
        return Err("low_storage");
    }
    let mem = crate::android_env::get_memory_status(app);
    if mem.low_memory || (mem.avail_mb > 0 && mem.avail_mb < MIN_RAM_MB_FOR_ENGINE_TUNE) {
        return Err("low_memory");
    }
    Ok(())
}

struct TaskGuard {
    state: Arc<AppState>,
    task_id: u64,
    temp_dir: PathBuf,
    cancel: CancellationToken,
    last_progress_ms: Arc<AtomicU64>,
    force_stop_reason: Arc<std::sync::Mutex<Option<String>>>,
    watchdog_handle: Option<tokio::task::JoinHandle<()>>,
}

impl TaskGuard {
    fn touch_progress(&self) {
        self.last_progress_ms.store(epoch_ms(), Ordering::Release);
    }

    fn force_stop_reason(&self) -> Option<String> {
        self.force_stop_reason.lock().ok().and_then(|g| g.clone())
    }

    async fn finish(mut self, final_state: &str) {
        if let Some(handle) = self.watchdog_handle.take() {
            handle.abort();
        }
        {
            let mut slot = self.state.engine_tune.active_task.lock().await;
            if slot.as_ref().is_some_and(|t| t.task_id == self.task_id) {
                *slot = None;
            }
        }
        let _ = tokio::fs::remove_dir_all(&self.temp_dir).await;
        if let Ok(id_i64) = i64::try_from(self.task_id) {
            let _ = self
                .state
                .db
                .finish_engine_tune_journal(id_i64, final_state)
                .await;
        }
    }
}

fn spawn_engine_tune_watchdog(
    wd_app: AppHandle,
    wd_cancel: CancellationToken,
    wd_paused: Arc<AtomicBool>,
    wd_progress: Arc<AtomicU64>,
    wd_reason: Arc<std::sync::Mutex<Option<String>>>,
) -> tokio::task::JoinHandle<()> {
    tokio::spawn(async move {
        let mut active_stalled_secs = 0u64;
        let mut last_seen_progress = wd_progress.load(Ordering::Acquire);
        let mut ticker = tokio::time::interval_at(
            tokio::time::Instant::now() + Duration::from_secs(1),
            Duration::from_secs(1),
        );
        loop {
            ticker.tick().await;
            if wd_cancel.is_cancelled() {
                break;
            }
            if wd_paused.load(Ordering::Acquire) {
                continue;
            }
            if let Err(res_err) = check_device_resources(&wd_app) {
                if let Ok(mut g) = wd_reason.lock()
                    && g.is_none()
                {
                    *g = Some(res_err.to_owned());
                }
                wd_cancel.cancel();
                let _ = crate::android_webview::abort_engine_tune_webview(wd_app.clone()).await;
                break;
            }
            let cur = wd_progress.load(Ordering::Acquire);
            if cur == last_seen_progress {
                active_stalled_secs += 1;
                if active_stalled_secs >= ENGINE_TUNE_WATCHDOG_SECS {
                    if let Ok(mut g) = wd_reason.lock()
                        && g.is_none()
                    {
                        *g = Some("timeout_60s".to_owned());
                    }
                    wd_cancel.cancel();
                    let _ = crate::android_webview::abort_engine_tune_webview(wd_app.clone()).await;
                    break;
                }
            } else {
                last_seen_progress = cur;
                active_stalled_secs = 0;
            }
        }
    })
}

async fn acquire_single_flight_task(
    app: &AppHandle,
    state: &Arc<AppState>,
    url: &str,
    kind: EngineKind,
    action: &str,
) -> Result<TaskGuard, String> {
    let mut slot = state.engine_tune.active_task.lock().await;
    if slot.is_some() {
        return Err("task_already_running".to_owned());
    }
    let task_id = state
        .engine_tune
        .next_task_id
        .fetch_add(1, Ordering::AcqRel);
    let temp_dir = state
        .data_dir
        .join("cache")
        .join("engine_tune_tmp")
        .join(format!("task_{task_id}"));
    if tokio::fs::create_dir_all(&temp_dir).await.is_err() {
        return Err("low_storage".to_owned());
    }
    let cancel = CancellationToken::new();
    let captcha_paused = Arc::new(AtomicBool::new(false));
    let last_progress_ms = Arc::new(AtomicU64::new(epoch_ms()));
    let force_stop_reason = Arc::new(std::sync::Mutex::new(None));

    if let Ok(id_i64) = i64::try_from(task_id) {
        let _ = state
            .db
            .record_engine_tune_journal_start(
                id_i64,
                url,
                kind,
                action,
                &temp_dir.to_string_lossy(),
            )
            .await;
    }

    *slot = Some(ActiveEngineTask {
        task_id,
        cancel: cancel.clone(),
        captcha_paused: Arc::clone(&captcha_paused),
        last_progress_ms: Arc::clone(&last_progress_ms),
        force_stop_reason: Arc::clone(&force_stop_reason),
        temp_dir: temp_dir.clone(),
    });
    drop(slot);

    let watchdog_handle = spawn_engine_tune_watchdog(
        app.clone(),
        cancel.clone(),
        Arc::clone(&captcha_paused),
        Arc::clone(&last_progress_ms),
        Arc::clone(&force_stop_reason),
    );

    Ok(TaskGuard {
        state: Arc::clone(state),
        task_id,
        temp_dir,
        cancel,
        last_progress_ms,
        force_stop_reason,
        watchdog_handle: Some(watchdog_handle),
    })
}

pub(crate) async fn force_stop_engine_tune(app: &AppHandle, state: &AppState, reason: &str) {
    let active = {
        let mut slot = state.engine_tune.active_task.lock().await;
        slot.take()
    };
    if let Some(task) = active {
        if let Ok(mut g) = task.force_stop_reason.lock()
            && g.is_none()
        {
            *g = Some(reason.to_owned());
        }
        task.cancel.cancel();
        let _ = tokio::fs::remove_dir_all(&task.temp_dir).await;
        if let Ok(id_i64) = i64::try_from(task.task_id) {
            let _ = state
                .db
                .finish_engine_tune_journal(id_i64, "force_stopped")
                .await;
        }
    }
    let _ = crate::android_webview::abort_engine_tune_webview(app.clone()).await;
}

pub(crate) async fn set_engine_tune_captcha_paused(state: &AppState, mode: CaptchaPauseMode) {
    let paused = mode == CaptchaPauseMode::Paused;
    let slot = state.engine_tune.active_task.lock().await;
    if let Some(ref task) = *slot {
        task.captcha_paused.store(paused, Ordering::Release);
        if !paused {
            task.last_progress_ms.store(epoch_ms(), Ordering::Release);
        }
    }
}

enum PageFetchOutcome {
    Html { html: String, final_url: Url },
    Captcha { url: String },
    Failed { reason: String },
}

async fn fetch_html_via_webview(
    app: &AppHandle,
    state: &Arc<AppState>,
    target_url: &Url,
    cancel: &CancellationToken,
) -> PageFetchOutcome {
    let bridge = AndroidUrlMangaWebView::new(app.clone());
    let ua = state
        .registry
        .http()
        .clearance_user_agent_for(target_url)
        .or_else(|| state.registry.http().preferred_webview_user_agent())
        .unwrap_or_else(|| mangacore::url_manga::UA.to_owned());
    let tab =
        match mangacore::url_manga::WebViewBridge::open(&bridge, target_url.as_str(), &ua, cancel)
            .await
        {
            Ok(t) => t,
            Err(err) => {
                let low = err.to_ascii_lowercase();
                let reason = if low.contains("render_process_gone") || low.contains("crash") {
                    "webview_crash"
                } else if low.contains("cancel") {
                    "force_stopped"
                } else {
                    "fetch_failed"
                };
                return PageFetchOutcome::Failed {
                    reason: reason.to_owned(),
                };
            }
        };
    let _ = tab
        .eval_async(mangacore::url_manga::SCROLL_SCRIPT, cancel)
        .await;
    let html = tab.html(cancel).await.unwrap_or_default();
    let final_u = tab
        .eval_str("location.href", cancel)
        .await
        .ok()
        .and_then(|s| Url::parse(s.trim()).ok())
        .unwrap_or_else(|| target_url.clone());
    tab.close().await;
    if cancel.is_cancelled() {
        return PageFetchOutcome::Failed {
            reason: "force_stopped".to_owned(),
        };
    }
    let markers = detect_challenge_markers(None, None, &html, false);
    if !markers.is_empty() {
        return PageFetchOutcome::Captcha {
            url: final_u.to_string(),
        };
    }
    PageFetchOutcome::Html {
        html,
        final_url: final_u,
    }
}

async fn fetch_html_via_url_manga_client(
    state: &AppState,
    target_url: &Url,
    cancel: &CancellationToken,
) -> PageFetchOutcome {
    let Ok(url_manga_client) = state.url_manga_client_or_err() else {
        return PageFetchOutcome::Failed {
            reason: "network_error".to_owned(),
        };
    };
    let res = mangacore::with_auth_sessions(
        state.registry.http().auth_sessions(),
        mangacore::url_manga::fetch_html_with_url(
            &url_manga_client,
            target_url.as_str(),
            target_url.as_str(),
            cancel,
        ),
    )
    .await;
    match res {
        Ok((html, final_url)) => {
            let markers = detect_challenge_markers(Some(200), None, &html, false);
            if !markers.is_empty() {
                return PageFetchOutcome::Captcha {
                    url: final_url.to_string(),
                };
            }
            PageFetchOutcome::Html { html, final_url }
        }
        Err(mangacore::url_manga::UrlMangaError::Challenge { url, .. }) => {
            PageFetchOutcome::Captcha { url }
        }
        Err(mangacore::url_manga::UrlMangaError::LoginRequired(_)) => PageFetchOutcome::Failed {
            reason: "login_required".to_owned(),
        },
        Err(mangacore::url_manga::UrlMangaError::PaidContent(_)) => PageFetchOutcome::Failed {
            reason: "paid_content".to_owned(),
        },
        Err(mangacore::url_manga::UrlMangaError::Cancelled) => PageFetchOutcome::Failed {
            reason: "force_stopped".to_owned(),
        },
        Err(_) => PageFetchOutcome::Failed {
            reason: "network_error".to_owned(),
        },
    }
}

async fn fetch_html_for_stopped_engine(
    app: &AppHandle,
    state: &Arc<AppState>,
    target_url: &Url,
    engine: StoppedEngine,
    cancel: &CancellationToken,
) -> PageFetchOutcome {
    if matches!(
        engine,
        StoppedEngine::MangaWebViewDom | StoppedEngine::SourceWebViewDom
    ) {
        return fetch_html_via_webview(app, state, target_url, cancel).await;
    }

    if matches!(
        engine,
        StoppedEngine::MangaStaticHtml
            | StoppedEngine::MangaRawRegex
            | StoppedEngine::MangaLinkedResource
    ) {
        return fetch_html_via_url_manga_client(state, target_url, cancel).await;
    }

    let http_res = tokio::select! {
        biased;
        () = cancel.cancelled() => Err(mangacore::ScrapeError::Cancelled),
        res = state.registry.http().fetch_html(target_url) => res,
    };
    match http_res {
        Ok(page) => {
            let markers = detect_challenge_markers(Some(200), None, &page.html, false);
            if !markers.is_empty() {
                return PageFetchOutcome::Captcha {
                    url: page.final_url.to_string(),
                };
            }
            PageFetchOutcome::Html {
                html: page.html,
                final_url: page.final_url,
            }
        }
        Err(mangacore::ScrapeError::Blocked { url, .. }) => PageFetchOutcome::Captcha {
            url: url.to_string(),
        },
        Err(mangacore::ScrapeError::Classified(detail))
            if matches!(
                detail.code,
                mangacore::SourceErrorCode::LoginRequired
                    | mangacore::SourceErrorCode::SessionExpired
            ) =>
        {
            PageFetchOutcome::Failed {
                reason: "login_required".to_owned(),
            }
        }
        Err(mangacore::ScrapeError::Classified(detail))
            if matches!(
                detail.code,
                mangacore::SourceErrorCode::PaywallOrSubscriptionRequired
            ) =>
        {
            PageFetchOutcome::Failed {
                reason: "paid_content".to_owned(),
            }
        }
        Err(mangacore::ScrapeError::Cancelled) => PageFetchOutcome::Failed {
            reason: "force_stopped".to_owned(),
        },
        Err(_) => PageFetchOutcome::Failed {
            reason: "network_error".to_owned(),
        },
    }
}

fn rewrite_preview_diff_tokens(diff: &mut EnginePreviewDiff, referer_url: &str, key: &[u8; 32]) {
    let encode_if_http = |url: &mut String| {
        if url.starts_with("http://") || url.starts_with("https://") {
            *url = crate::image_proxy::encode_cover_token(url, referer_url, None, None, key);
        }
    };
    for item in &mut diff.image_changes {
        encode_if_http(&mut item.url);
    }
    for item in &mut diff.visible_images {
        encode_if_http(&mut item.url);
    }
}

enum ChapterPoolOutcome {
    Ready {
        stopped_engine: StoppedEngine,
        pool: mangacore::engine_tune::ChapterLevelPool,
    },
    Captcha {
        url: String,
    },
    Failed {
        reason: String,
    },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum AutoWebViewFallback {
    Allow,
    Strict,
}

async fn fetch_chapter_level_pool_webview(
    app: Option<&AppHandle>,
    state: &AppState,
    parsed_url: &Url,
    max_expand_level: i8,
    cancel: &CancellationToken,
) -> ChapterPoolOutcome {
    let Some(app_handle) = app else {
        return ChapterPoolOutcome::Failed {
            reason: "webview_unavailable".to_owned(),
        };
    };
    let bridge = AndroidUrlMangaWebView::new(app_handle.clone());
    let ua = state
        .registry
        .http()
        .clearance_user_agent_for(parsed_url)
        .or_else(|| state.registry.http().preferred_webview_user_agent())
        .unwrap_or_else(|| mangacore::url_manga::UA.to_owned());
    let client_opt = state.url_manga_client_or_err().ok();
    match mangacore::with_auth_sessions(
        state.registry.http().auth_sessions(),
        mangacore::url_manga::meta::collect_expanded_chapters_webview(
            client_opt.as_ref(),
            parsed_url,
            &bridge,
            &ua,
            max_expand_level,
            cancel,
        ),
    )
    .await
    {
        Ok((dom, origin, extras)) => ChapterPoolOutcome::Ready {
            stopped_engine: StoppedEngine::ChapterWebViewDom,
            pool: build_chapter_level_pool(&dom, parsed_url, &origin, &extras),
        },
        Err(mangacore::url_manga::UrlMangaError::Challenge { url, .. }) => {
            ChapterPoolOutcome::Captcha { url }
        }
        Err(mangacore::url_manga::UrlMangaError::Cancelled) => ChapterPoolOutcome::Failed {
            reason: "force_stopped".to_owned(),
        },
        Err(err) => {
            let low = err.to_string().to_ascii_lowercase();
            let reason = if low.contains("render_process_gone") || low.contains("crash") {
                "webview_crash"
            } else {
                "fetch_failed"
            };
            ChapterPoolOutcome::Failed {
                reason: reason.to_owned(),
            }
        }
    }
}

async fn fetch_chapter_level_pool(
    app: Option<&AppHandle>,
    state: &AppState,
    parsed_url: &Url,
    stopped_engine: StoppedEngine,
    fallback_mode: AutoWebViewFallback,
    max_expand_level: i8,
    cancel: &CancellationToken,
) -> ChapterPoolOutcome {
    if stopped_engine == StoppedEngine::ChapterWebViewDom {
        return fetch_chapter_level_pool_webview(app, state, parsed_url, max_expand_level, cancel)
            .await;
    }

    let (html, final_url) = match fetch_html_via_url_manga_client(state, parsed_url, cancel).await {
        PageFetchOutcome::Html { html, final_url } => (html, final_url),
        PageFetchOutcome::Captcha { url } => return ChapterPoolOutcome::Captcha { url },
        PageFetchOutcome::Failed { reason } => return ChapterPoolOutcome::Failed { reason },
    };
    let origin = mangacore::url_manga::meta::extract_chapter_list_from_html(&html, &final_url);
    if origin.is_empty() && fallback_mode == AutoWebViewFallback::Allow && app.is_some() {
        let wv_res =
            fetch_chapter_level_pool_webview(app, state, &final_url, max_expand_level, cancel)
                .await;
        if let ChapterPoolOutcome::Ready {
            stopped_engine: wv_eng,
            pool,
        } = wv_res
        {
            state.engine_tune.record_stopped_engine(
                final_url.as_str(),
                EngineKind::Chapter,
                wv_eng,
            );
            return ChapterPoolOutcome::Ready {
                stopped_engine: wv_eng,
                pool,
            };
        }
        return wv_res;
    }
    let extras = if max_expand_level > 0
        && !cancel.is_cancelled()
        && let Ok(client) = state.url_manga_client_or_err()
    {
        mangacore::with_auth_sessions(
            state.registry.http().auth_sessions(),
            mangacore::url_manga::meta::collect_expanded_chapters_static(
                &client,
                &final_url,
                &html,
                &origin,
                max_expand_level,
                cancel,
            ),
        )
        .await
    } else {
        Vec::new()
    };
    ChapterPoolOutcome::Ready {
        stopped_engine: StoppedEngine::ChapterStaticHtml,
        pool: build_chapter_level_pool(&html, &final_url, &origin, &extras),
    }
}

pub(crate) async fn apply_saved_chapter_level_if_any(
    app: Option<&AppHandle>,
    state: &AppState,
    raw_url: &str,
    baseline_chapters: &[FoundChapter],
    pinned_engine: Option<StoppedEngine>,
    cancel: &CancellationToken,
) -> Option<Vec<FoundChapter>> {
    let rule = load_effective_rule(
        state,
        raw_url,
        EngineKind::Chapter,
        CanvasScopeMode::NormalDomain,
    )
    .await?;
    if rule.active_level == 0 {
        return None;
    }
    let parsed_url = Url::parse(raw_url.trim()).ok()?;
    let expand_lvl = rule.active_level.max(0);
    let effective_engine = pinned_engine.unwrap_or(rule.stopped_engine);
    let ChapterPoolOutcome::Ready { pool, .. } = fetch_chapter_level_pool(
        app,
        state,
        &parsed_url,
        effective_engine,
        AutoWebViewFallback::Strict,
        expand_lvl,
        cancel,
    )
    .await
    else {
        return None;
    };
    let tuned = apply_chapter_level(&pool, rule.active_level);
    if tuned.is_empty() {
        return None;
    }
    if tuned.len() == baseline_chapters.len()
        && tuned
            .iter()
            .zip(baseline_chapters.iter())
            .all(|(a, b)| a.url.trim_end_matches('/') == b.url.trim_end_matches('/'))
    {
        return None;
    }
    info!(
        host = %log_domain_str(raw_url),
        level = rule.active_level,
        before = baseline_chapters.len(),
        after = tuned.len(),
        "applied saved chapter domain level rule"
    );
    Some(tuned)
}

#[expect(
    clippy::too_many_lines,
    clippy::too_many_arguments,
    reason = "chapter level preview helper with captcha, empty-list guard, and cache staging"
)]
async fn run_chapter_level_preview(
    app: &AppHandle,
    state: &Arc<AppState>,
    raw_url: &str,
    parsed_url: &Url,
    stopped_engine: StoppedEngine,
    current_level: i8,
    clamped_level: i8,
    fallback_mode: AutoWebViewFallback,
    captcha_retry: CaptchaRetryState,
    guard: TaskGuard,
) -> EngineLevelPreviewView {
    let task_id = guard.task_id;
    let max_expand = current_level.max(clamped_level).max(0);
    let outcome = fetch_chapter_level_pool(
        Some(app),
        state,
        parsed_url,
        stopped_engine,
        fallback_mode,
        max_expand,
        &guard.cancel,
    )
    .await;
    guard.touch_progress();
    match outcome {
        ChapterPoolOutcome::Captcha { url } => {
            guard.finish("captcha").await;
            let blocked = captcha_retry == CaptchaRetryState::AfterUserSolved;
            info!(
                host = %log_domain_str(raw_url),
                kind = "chapter",
                status = if blocked { "captcha_blocked" } else { "captcha_required" },
                "chapter level preview paused for captcha"
            );
            EngineLevelPreviewView {
                task_id,
                status: if blocked {
                    "captcha_blocked".to_owned()
                } else {
                    "captcha_required".to_owned()
                },
                stopped_engine,
                current_level,
                proposed_level: clamped_level,
                diff: EnginePreviewDiff::default(),
                captcha_url: Some(url),
                suggest_webview: blocked,
                error_reason: blocked.then(|| "captcha_still_blocked".to_owned()),
            }
        }
        ChapterPoolOutcome::Failed { reason } => {
            let final_reason = guard.force_stop_reason().unwrap_or(reason);
            guard.finish("failed").await;
            info!(
                host = %log_domain_str(raw_url),
                kind = "chapter",
                status = "force_stopped",
                reason = %final_reason,
                "chapter level preview failed"
            );
            EngineLevelPreviewView {
                task_id,
                status: "force_stopped".to_owned(),
                stopped_engine,
                current_level,
                proposed_level: clamped_level,
                diff: EnginePreviewDiff::default(),
                captcha_url: None,
                suggest_webview: false,
                error_reason: Some(final_reason),
            }
        }
        ChapterPoolOutcome::Ready {
            stopped_engine: resolved_engine,
            pool,
        } => {
            if guard.cancel.is_cancelled() {
                let reason = guard
                    .force_stop_reason()
                    .unwrap_or_else(|| "force_stopped".to_owned());
                guard.finish("force_stopped").await;
                return EngineLevelPreviewView {
                    task_id,
                    status: "force_stopped".to_owned(),
                    stopped_engine: resolved_engine,
                    current_level,
                    proposed_level: clamped_level,
                    diff: EnginePreviewDiff::default(),
                    captcha_url: None,
                    suggest_webview: false,
                    error_reason: Some(reason),
                };
            }
            let before_chaps = apply_chapter_level(&pool, current_level);
            let after_chaps = apply_chapter_level(&pool, clamped_level);
            if after_chaps.is_empty() {
                guard.finish("empty").await;
                info!(
                    host = %log_domain_str(raw_url),
                    kind = "chapter",
                    level = clamped_level,
                    "chapter level preview yielded 0 chapters; keeping old list"
                );
                return EngineLevelPreviewView {
                    task_id,
                    status: "force_stopped".to_owned(),
                    stopped_engine: resolved_engine,
                    current_level,
                    proposed_level: clamped_level,
                    diff: EnginePreviewDiff::default(),
                    captcha_url: None,
                    suggest_webview: false,
                    error_reason: Some("empty_chapters".to_owned()),
                };
            }
            let diff = compute_chapter_list_preview_diff(&before_chaps, &after_chaps);
            state
                .engine_tune
                .store_pending_chapter_preview(raw_url, clamped_level, after_chaps);
            guard.finish("done").await;
            info!(
                host = %log_domain_str(raw_url),
                kind = "chapter",
                engine = resolved_engine.as_str(),
                from = current_level,
                to = clamped_level,
                added = diff.added_count,
                removed = diff.removed_count,
                "chapter level preview ready"
            );
            EngineLevelPreviewView {
                task_id,
                status: "ready".to_owned(),
                stopped_engine: resolved_engine,
                current_level,
                proposed_level: clamped_level,
                diff,
                captcha_url: None,
                suggest_webview: false,
                error_reason: None,
            }
        }
    }
}

#[expect(
    clippy::too_many_lines,
    clippy::too_many_arguments,
    reason = "orchestrates single-flight level preview with captcha, resource checks, and watchdog"
)]
pub(crate) async fn preview_engine_level_change(
    app: &AppHandle,
    state: &Arc<AppState>,
    raw_url: &str,
    kind: EngineKind,
    target_level: i8,
    scope: CanvasScopeMode,
    stopped_engine_override: Option<StoppedEngine>,
    manga_id: Option<i64>,
    captcha_retry: CaptchaRetryState,
) -> Result<EngineLevelPreviewView, AppError> {
    let parsed_url = Url::parse(raw_url.trim()).map_err(|e| AppError::InvalidUrl {
        message: e.to_string(),
    })?;
    let clamped_level = clamp_engine_level(target_level);
    let pinned_engine = load_effective_manga_pin(state, manga_id, kind, scope).await;
    let stopped_engine = pinned_engine
        .or(stopped_engine_override)
        .unwrap_or_else(|| {
            state
                .engine_tune
                .last_stopped_engine_for(raw_url, kind, manga_id)
        });
    let current_rule = load_effective_rule(state, raw_url, kind, scope).await;
    let current_level = current_rule.as_ref().map_or(0, |r| r.active_level);

    if let Err(reason) = check_device_resources(app) {
        return Ok(EngineLevelPreviewView {
            task_id: 0,
            status: "force_stopped".to_owned(),
            stopped_engine,
            current_level,
            proposed_level: clamped_level,
            diff: EnginePreviewDiff::default(),
            captcha_url: None,
            suggest_webview: false,
            error_reason: Some(reason.to_owned()),
        });
    }

    let guard = match acquire_single_flight_task(app, state, raw_url, kind, "level_preview").await {
        Ok(g) => g,
        Err(reason) => {
            return Ok(EngineLevelPreviewView {
                task_id: 0,
                status: "busy".to_owned(),
                stopped_engine,
                current_level,
                proposed_level: clamped_level,
                diff: EnginePreviewDiff::default(),
                captcha_url: None,
                suggest_webview: false,
                error_reason: Some(reason),
            });
        }
    };
    let task_id = guard.task_id;
    guard.touch_progress();

    if kind == EngineKind::Chapter {
        let fallback_mode = if pinned_engine.is_none()
            && current_rule.is_none()
            && !state
                .engine_tune
                .has_recorded_stopped_engine(raw_url, EngineKind::Chapter)
        {
            AutoWebViewFallback::Allow
        } else {
            AutoWebViewFallback::Strict
        };
        let preview = run_chapter_level_preview(
            app,
            state,
            raw_url,
            &parsed_url,
            stopped_engine,
            current_level,
            clamped_level,
            fallback_mode,
            captcha_retry,
            guard,
        )
        .await;
        if let Some(mid) = manga_id
            && preview.status == "ready"
        {
            state.engine_tune.record_manga_stopped_engine(
                mid,
                EngineKind::Chapter,
                preview.stopped_engine,
            );
        }
        return Ok(preview);
    }

    let fetched =
        fetch_html_for_stopped_engine(app, state, &parsed_url, stopped_engine, &guard.cancel).await;
    guard.touch_progress();

    let (html, final_url) = match fetched {
        PageFetchOutcome::Html { html, final_url } => (html, final_url),
        PageFetchOutcome::Captcha { url } => {
            guard.finish("captcha").await;
            let blocked = captcha_retry == CaptchaRetryState::AfterUserSolved;
            info!(
                host = %log_domain_str(raw_url),
                kind = kind.as_storage_str(),
                status = if blocked { "captcha_blocked" } else { "captcha_required" },
                "engine level preview paused for captcha"
            );
            return Ok(EngineLevelPreviewView {
                task_id,
                status: if blocked {
                    "captcha_blocked".to_owned()
                } else {
                    "captcha_required".to_owned()
                },
                stopped_engine,
                current_level,
                proposed_level: clamped_level,
                diff: EnginePreviewDiff::default(),
                captcha_url: Some(url),
                suggest_webview: blocked,
                error_reason: if blocked {
                    Some("captcha_still_blocked".to_owned())
                } else {
                    None
                },
            });
        }
        PageFetchOutcome::Failed { reason } => {
            let final_reason = guard.force_stop_reason().unwrap_or(reason);
            guard.finish("failed").await;
            info!(
                host = %log_domain_str(raw_url),
                kind = kind.as_storage_str(),
                status = "force_stopped",
                reason = %final_reason,
                "engine level preview failed"
            );
            return Ok(EngineLevelPreviewView {
                task_id,
                status: "force_stopped".to_owned(),
                stopped_engine,
                current_level,
                proposed_level: clamped_level,
                diff: EnginePreviewDiff::default(),
                captcha_url: None,
                suggest_webview: false,
                error_reason: Some(final_reason),
            });
        }
    };

    if guard.cancel.is_cancelled() {
        let reason = guard
            .force_stop_reason()
            .unwrap_or_else(|| "force_stopped".to_owned());
        guard.finish("force_stopped").await;
        return Ok(EngineLevelPreviewView {
            task_id,
            status: "force_stopped".to_owned(),
            stopped_engine,
            current_level,
            proposed_level: clamped_level,
            diff: EnginePreviewDiff::default(),
            captcha_url: None,
            suggest_webview: false,
            error_reason: Some(reason),
        });
    }

    let mut diff = match kind {
        EngineKind::Manga => {
            let mut base_snap = extract_baseline_manga_snapshot(&html, &final_url, stopped_engine);
            if let Some(ref rule) = current_rule
                && let Some(ref filter) = rule.active_filter
            {
                base_snap =
                    apply_manga_filter_rule(&html, &final_url, stopped_engine, filter, &base_snap);
            }
            let pool = build_manga_level_pool(&html, &final_url, stopped_engine, &base_snap.images);
            let before_imgs = apply_manga_level(&pool, current_level);
            let after_imgs = apply_manga_level(&pool, clamped_level);
            compute_image_list_preview_diff(&before_imgs, &after_imgs)
        }
        EngineKind::Source => {
            let fallback_cat =
                mangacore::parse_catalog_html(&html, &final_url, mangacore::UrlKind::CatalogPage)
                    .ok();
            let base_entries = fallback_cat
                .as_ref()
                .map_or_else(Vec::new, |c| c.entries.clone());
            let pool = build_source_level_pool(&html, &final_url, &base_entries);
            let before_entries = apply_source_level(&pool, current_level);
            let after_entries = apply_source_level(&pool, clamped_level);
            let to_snap = |entries: Vec<mangacore::CatalogEntry>| SourceExtractionSnapshot {
                cards: entries
                    .into_iter()
                    .map(|e| mangacore::engine_tune::SourceCardSnapshot {
                        url: e.url.to_string(),
                        title: e.title,
                        cover: e.cover.map(|c| c.to_string()),
                    })
                    .collect(),
                ..SourceExtractionSnapshot::default()
            };
            compute_source_preview_diff(&to_snap(before_entries), &to_snap(after_entries))
        }
        _ => EnginePreviewDiff::default(),
    };
    rewrite_preview_diff_tokens(&mut diff, final_url.as_str(), &state.proxy_key);

    guard.finish("done").await;
    info!(
        host = %log_domain_str(raw_url),
        kind = kind.as_storage_str(),
        engine = stopped_engine.as_str(),
        from = current_level,
        to = clamped_level,
        added = diff.added_count,
        removed = diff.removed_count,
        "engine level preview ready"
    );
    Ok(EngineLevelPreviewView {
        task_id,
        status: "ready".to_owned(),
        stopped_engine,
        current_level,
        proposed_level: clamped_level,
        diff,
        captcha_url: None,
        suggest_webview: false,
        error_reason: None,
    })
}

async fn apply_confirmed_chapter_preview(
    state: &Arc<AppState>,
    raw_url: &str,
    confirmed_level: i8,
    manga_id: Option<i64>,
) -> Result<bool, AppError> {
    let Some(chaps) = state
        .engine_tune
        .take_pending_chapter_preview(raw_url, confirmed_level)
    else {
        return Ok(false);
    };
    if chaps.is_empty() {
        return Ok(false);
    }
    if let Some(mid) = manga_id {
        return state
            .db
            .sync_tuned_manga_chapters_with_snapshot(mid, &chaps)
            .await;
    }
    Ok(true)
}

#[expect(
    clippy::too_many_arguments,
    reason = "confirms level change with optional manga chapter cache invalidation"
)]
pub(crate) async fn confirm_engine_level_change(
    state: &Arc<AppState>,
    raw_url: &str,
    kind: EngineKind,
    confirmed_level: i8,
    scope: CanvasScopeMode,
    stopped_engine_override: Option<StoppedEngine>,
    manga_id: Option<i64>,
    chapter_url: Option<&str>,
) -> Result<EngineTuneStateView, AppError> {
    if kind == EngineKind::Chapter
        && !apply_confirmed_chapter_preview(state, raw_url, confirmed_level, manga_id).await?
    {
        return get_engine_tune_state(state, raw_url, kind, scope, manga_id).await;
    }

    let domain = normalize_rule_domain(raw_url);
    let stopped_engine = stopped_engine_override.unwrap_or_else(|| {
        state
            .engine_tune
            .last_stopped_engine_for(raw_url, kind, manga_id)
    });
    let mut rule = load_effective_rule(state, raw_url, kind, scope)
        .await
        .unwrap_or_else(|| DomainEngineRule::default_for(domain.clone(), kind, stopped_engine));
    rule.stopped_engine = stopped_engine;
    rule.apply_confirmed_level(confirmed_level, now_unix_secs());

    match scope {
        CanvasScopeMode::CanvasSessionOnly => {
            state
                .engine_tune
                .set_session_canvas_rule(session_rule_key(raw_url, kind), rule);
        }
        CanvasScopeMode::NormalDomain => {
            state.db.save_domain_engine_rule_atomic(&rule).await?;
        }
    }

    info!(
        host = %log_domain_str(raw_url),
        kind = kind.as_storage_str(),
        level = confirmed_level,
        "confirmed engine level adjustment"
    );
    invalidate_affected_caches(state, kind, manga_id, chapter_url).await;
    get_engine_tune_state(state, raw_url, kind, scope, manga_id).await
}

pub(crate) async fn undo_engine_level_change(
    state: &Arc<AppState>,
    raw_url: &str,
    kind: EngineKind,
    scope: CanvasScopeMode,
    manga_id: Option<i64>,
    chapter_url: Option<&str>,
) -> Result<EngineTuneStateView, AppError> {
    let mut unpinned = false;
    if let Some(mid) = manga_id.filter(|&id| id > 0)
        && matches!(kind, EngineKind::Manga | EngineKind::Chapter)
    {
        unpinned = match scope {
            CanvasScopeMode::CanvasSessionOnly => {
                state.engine_tune.remove_session_canvas_pin(mid, kind)
            }
            CanvasScopeMode::NormalDomain => state.db.delete_manga_pinned_engine(mid, kind).await?,
        };
    }

    let mut restored_level_opt = None;
    let mut restored_snapshot = false;
    if let Some(mut rule) = load_effective_rule(state, raw_url, kind, scope).await
        && let Some(restored_level) = rule.apply_undo_level(now_unix_secs())
    {
        match scope {
            CanvasScopeMode::CanvasSessionOnly => {
                state
                    .engine_tune
                    .set_session_canvas_rule(session_rule_key(raw_url, kind), rule);
            }
            CanvasScopeMode::NormalDomain => {
                state.db.save_domain_engine_rule_atomic(&rule).await?;
            }
        }
        if kind == EngineKind::Chapter
            && let Some(mid) = manga_id
        {
            restored_snapshot = state.db.restore_chapter_tune_undo_snapshot(mid).await?;
        }
        restored_level_opt = Some(restored_level);
    }

    if unpinned || restored_level_opt.is_some() {
        invalidate_affected_caches(state, kind, manga_id, chapter_url).await;
        info!(
            host = %log_domain_str(raw_url),
            kind = kind.as_storage_str(),
            restored_level = ?restored_level_opt,
            restored_snapshot,
            unpinned,
            "undid engine level or restored all filters"
        );
    }
    get_engine_tune_state(state, raw_url, kind, scope, manga_id).await
}

pub(crate) async fn open_report_wrong_picker(
    app: &AppHandle,
    state: &Arc<AppState>,
    raw_url: &str,
    kind: EngineKind,
    target_key: &str,
    labels: PickerLabelsPayload,
) -> Result<PickerSessionView, AppError> {
    let parsed_url = Url::parse(raw_url.trim()).map_err(|e| AppError::InvalidUrl {
        message: e.to_string(),
    })?;
    let ua = state
        .registry
        .http()
        .clearance_user_agent_for(&parsed_url)
        .or_else(|| state.registry.http().preferred_webview_user_agent())
        .unwrap_or_else(|| mangacore::url_manga::UA.to_owned());

    let reply = crate::android_webview::open_target_picker_session(
        app.clone(),
        TargetPickerRequest {
            url: parsed_url.to_string(),
            user_agent: ua,
            target_key: target_key.to_owned(),
            target_label: labels.target_label,
            required_count: labels.required_count,
            browse_label: labels.browse_label,
            select_label: labels.select_label,
            confirm_title: labels.confirm_title,
            confirm_ok_label: labels.confirm_ok_label,
            confirm_cancel_label: labels.confirm_cancel_label,
            done_label: labels.done_label,
            cancel_label: labels.cancel_label,
        },
    )
    .await
    .map_err(|message| AppError::Internal { message })?;

    let base_url = Url::parse(&reply.final_url).unwrap_or(parsed_url);
    let host_policy = if cfg!(debug_assertions) {
        UrlHostPolicy::AllowLoopbackForTest
    } else {
        UrlHostPolicy::PublicOnly
    };
    let validated = sanitize_picked_samples(kind, &reply.samples, Some(&base_url), host_policy)
        .map_err(|e| AppError::Internal {
            message: format!("picked selector rejected: {e}"),
        })?;

    Ok(PickerSessionView {
        cancelled: reply.cancelled,
        samples: validated,
        final_url: base_url.to_string(),
        captcha_detected: reply.captcha_detected,
        webview_crashed: reply.webview_crashed,
        error: reply.error,
    })
}

fn resolve_cross_check_url(
    kind: EngineKind,
    current_url: &Url,
    explicit_cross_url: Option<&str>,
    manga_snap: Option<&MangaExtractionSnapshot>,
    source_snap: Option<&SourceExtractionSnapshot>,
) -> Option<Url> {
    if let Some(raw) = explicit_cross_url
        && let Ok(u) = Url::parse(raw.trim())
        && u.as_str() != current_url.as_str()
    {
        return Some(u);
    }
    match kind {
        EngineKind::Manga => {
            if let Some(snap) = manga_snap {
                if let Some(ref nxt) = snap.next_chapter
                    && let Ok(u) = Url::parse(nxt)
                    && u.as_str() != current_url.as_str()
                {
                    return Some(u);
                }
                if let Some(ref prv) = snap.prev_chapter
                    && let Ok(u) = Url::parse(prv)
                    && u.as_str() != current_url.as_str()
                {
                    return Some(u);
                }
                for ch in &snap.chapter_urls {
                    if let Ok(u) = Url::parse(ch)
                        && u.as_str() != current_url.as_str()
                    {
                        return Some(u);
                    }
                }
            }
            None
        }
        EngineKind::Source => source_snap
            .and_then(|s| s.next_page.as_deref())
            .and_then(|raw| Url::parse(raw).ok())
            .filter(|u| u.as_str() != current_url.as_str()),
        _ => None,
    }
}

#[expect(
    clippy::too_many_lines,
    clippy::too_many_arguments,
    reason = "orchestrates single-flight report-wrong filter search with cross-chapter/page verification"
)]
pub(crate) async fn run_report_wrong_filter_search(
    app: &AppHandle,
    state: &Arc<AppState>,
    raw_url: &str,
    kind: EngineKind,
    raw_samples: &[PickedElementSample],
    stopped_engine_override: Option<StoppedEngine>,
    cross_check_url_hint: Option<&str>,
    captcha_retry: CaptchaRetryState,
) -> Result<ReportWrongRunView, AppError> {
    let parsed_url = Url::parse(raw_url.trim()).map_err(|e| AppError::InvalidUrl {
        message: e.to_string(),
    })?;
    let host_policy = if cfg!(debug_assertions) {
        UrlHostPolicy::AllowLoopbackForTest
    } else {
        UrlHostPolicy::PublicOnly
    };
    let samples = sanitize_picked_samples(kind, raw_samples, Some(&parsed_url), host_policy)
        .map_err(|e| AppError::Internal {
            message: format!("invalid picked sample: {e}"),
        })?;
    let stopped_engine = stopped_engine_override
        .unwrap_or_else(|| state.engine_tune.last_stopped_engine(raw_url, kind));
    if kind == EngineKind::Chapter {
        return Ok(ReportWrongRunView {
            task_id: 0,
            status: "exhausted".to_owned(),
            stopped_engine,
            matched: false,
            tried_filters: 0,
            winning_rule: None,
            diff: EnginePreviewDiff::default(),
            cross_check_passed: None,
            cross_check_url: None,
            cross_check_count: None,
            captcha_url: None,
            suggest_webview: false,
            error_reason: Some("unsupported_kind".to_owned()),
        });
    }

    if let Err(reason) = check_device_resources(app) {
        return Ok(ReportWrongRunView {
            task_id: 0,
            status: "force_stopped".to_owned(),
            stopped_engine,
            matched: false,
            tried_filters: 0,
            winning_rule: None,
            diff: EnginePreviewDiff::default(),
            cross_check_passed: None,
            cross_check_url: None,
            cross_check_count: None,
            captcha_url: None,
            suggest_webview: false,
            error_reason: Some(reason.to_owned()),
        });
    }

    let guard = match acquire_single_flight_task(app, state, raw_url, kind, "report_wrong").await {
        Ok(g) => g,
        Err(reason) => {
            return Ok(ReportWrongRunView {
                task_id: 0,
                status: "busy".to_owned(),
                stopped_engine,
                matched: false,
                tried_filters: 0,
                winning_rule: None,
                diff: EnginePreviewDiff::default(),
                cross_check_passed: None,
                cross_check_url: None,
                cross_check_count: None,
                captcha_url: None,
                suggest_webview: false,
                error_reason: Some(reason),
            });
        }
    };
    let task_id = guard.task_id;
    let started = Instant::now();
    guard.touch_progress();

    let fetched =
        fetch_html_for_stopped_engine(app, state, &parsed_url, stopped_engine, &guard.cancel).await;
    guard.touch_progress();

    let (html, final_url) = match fetched {
        PageFetchOutcome::Html { html, final_url } => (html, final_url),
        PageFetchOutcome::Captcha { url } => {
            guard.finish("captcha").await;
            let blocked = captcha_retry == CaptchaRetryState::AfterUserSolved;
            return Ok(ReportWrongRunView {
                task_id,
                status: if blocked {
                    "captcha_blocked".to_owned()
                } else {
                    "captcha_required".to_owned()
                },
                stopped_engine,
                matched: false,
                tried_filters: 0,
                winning_rule: None,
                diff: EnginePreviewDiff::default(),
                cross_check_passed: None,
                cross_check_url: None,
                cross_check_count: None,
                captcha_url: Some(url),
                suggest_webview: blocked,
                error_reason: if blocked {
                    Some("captcha_still_blocked".to_owned())
                } else {
                    None
                },
            });
        }
        PageFetchOutcome::Failed { reason } => {
            let final_reason = guard.force_stop_reason().unwrap_or(reason);
            guard.finish("failed").await;
            return Ok(ReportWrongRunView {
                task_id,
                status: "force_stopped".to_owned(),
                stopped_engine,
                matched: false,
                tried_filters: 0,
                winning_rule: None,
                diff: EnginePreviewDiff::default(),
                cross_check_passed: None,
                cross_check_url: None,
                cross_check_count: None,
                captcha_url: None,
                suggest_webview: false,
                error_reason: Some(final_reason),
            });
        }
    };

    match kind {
        EngineKind::Manga => {
            let baseline = extract_baseline_manga_snapshot(&html, &final_url, stopped_engine);
            let res = search_manga_filter(&html, &final_url, stopped_engine, &samples, &baseline);
            guard.touch_progress();
            if !res.matched {
                guard.finish("exhausted").await;
                info!(
                    host = %log_domain_str(raw_url),
                    kind = kind.as_storage_str(),
                    tried_filters = res.tried_filters,
                    matched = false,
                    "report wrong filter search exhausted"
                );
                return Ok(ReportWrongRunView {
                    task_id,
                    status: "exhausted".to_owned(),
                    stopped_engine,
                    matched: false,
                    tried_filters: res.tried_filters,
                    winning_rule: None,
                    diff: EnginePreviewDiff::default(),
                    cross_check_passed: None,
                    cross_check_url: None,
                    cross_check_count: None,
                    captcha_url: None,
                    suggest_webview: true,
                    error_reason: Some("no_filter_matched".to_owned()),
                });
            }
            let cross_url = resolve_cross_check_url(
                kind,
                &final_url,
                cross_check_url_hint,
                Some(&res.extracted),
                None,
            );
            let mut cross_passed = None;
            let mut cross_count = None;
            if let (Some(c_url), Some(rule)) = (&cross_url, &res.winning_rule)
                && !guard.cancel.is_cancelled()
                && started.elapsed() < Duration::from_secs(ENGINE_TUNE_WATCHDOG_SECS)
                && let PageFetchOutcome::Html {
                    html: c_html,
                    final_url: c_final,
                } =
                    fetch_html_for_stopped_engine(app, state, c_url, stopped_engine, &guard.cancel)
                        .await
            {
                let c_base = extract_baseline_manga_snapshot(&c_html, &c_final, stopped_engine);
                let c_applied =
                    apply_manga_filter_rule(&c_html, &c_final, stopped_engine, rule, &c_base);
                cross_count = Some(c_applied.images.len());
                cross_passed = Some(!c_applied.images.is_empty());
            }
            let mut diff = res.diff;
            rewrite_preview_diff_tokens(&mut diff, final_url.as_str(), &state.proxy_key);
            guard.finish("done").await;
            info!(
                host = %log_domain_str(raw_url),
                kind = kind.as_storage_str(),
                tried_filters = res.tried_filters,
                matched = true,
                added = diff.added_count,
                removed = diff.removed_count,
                cross_check_passed = ?cross_passed,
                "report wrong filter search matched"
            );
            Ok(ReportWrongRunView {
                task_id,
                status: "ready".to_owned(),
                stopped_engine,
                matched: true,
                tried_filters: res.tried_filters,
                winning_rule: res.winning_rule,
                diff,
                cross_check_passed: cross_passed,
                cross_check_url: cross_url.map(|u| u.to_string()),
                cross_check_count: cross_count,
                captcha_url: None,
                suggest_webview: false,
                error_reason: None,
            })
        }
        EngineKind::Source => {
            let baseline =
                mangacore::parse_catalog_html(&html, &final_url, mangacore::UrlKind::CatalogPage)
                    .map(|p| snapshot_from_catalog_page(&p))
                    .unwrap_or_default();
            let res = search_source_filter(&html, &final_url, &samples, &baseline);
            guard.touch_progress();
            if !res.matched {
                guard.finish("exhausted").await;
                info!(
                    host = %log_domain_str(raw_url),
                    kind = kind.as_storage_str(),
                    tried_filters = res.tried_filters,
                    matched = false,
                    "report wrong filter search exhausted"
                );
                return Ok(ReportWrongRunView {
                    task_id,
                    status: "exhausted".to_owned(),
                    stopped_engine,
                    matched: false,
                    tried_filters: res.tried_filters,
                    winning_rule: None,
                    diff: EnginePreviewDiff::default(),
                    cross_check_passed: None,
                    cross_check_url: None,
                    cross_check_count: None,
                    captcha_url: None,
                    suggest_webview: true,
                    error_reason: Some("no_filter_matched".to_owned()),
                });
            }
            let cross_url = resolve_cross_check_url(
                kind,
                &final_url,
                cross_check_url_hint,
                None,
                Some(&res.extracted),
            );
            let mut cross_passed = None;
            let mut cross_count = None;
            if let (Some(c_url), Some(rule)) = (&cross_url, &res.winning_rule)
                && !guard.cancel.is_cancelled()
                && started.elapsed() < Duration::from_secs(ENGINE_TUNE_WATCHDOG_SECS)
                && let PageFetchOutcome::Html {
                    html: c_html,
                    final_url: c_final,
                } =
                    fetch_html_for_stopped_engine(app, state, c_url, stopped_engine, &guard.cancel)
                        .await
            {
                let c_base = mangacore::parse_catalog_html(
                    &c_html,
                    &c_final,
                    mangacore::UrlKind::CatalogPage,
                )
                .map(|p| snapshot_from_catalog_page(&p))
                .unwrap_or_default();
                let c_applied = apply_source_filter_rule(&c_html, &c_final, rule, &c_base);
                cross_count = Some(c_applied.cards.len());
                cross_passed = Some(!c_applied.cards.is_empty());
            }
            let mut diff = res.diff;
            rewrite_preview_diff_tokens(&mut diff, final_url.as_str(), &state.proxy_key);
            guard.finish("done").await;
            info!(
                host = %log_domain_str(raw_url),
                kind = kind.as_storage_str(),
                tried_filters = res.tried_filters,
                matched = true,
                added = diff.added_count,
                removed = diff.removed_count,
                cross_check_passed = ?cross_passed,
                "report wrong filter search matched"
            );
            Ok(ReportWrongRunView {
                task_id,
                status: "ready".to_owned(),
                stopped_engine,
                matched: true,
                tried_filters: res.tried_filters,
                winning_rule: res.winning_rule,
                diff,
                cross_check_passed: cross_passed,
                cross_check_url: cross_url.map(|u| u.to_string()),
                cross_check_count: cross_count,
                captcha_url: None,
                suggest_webview: false,
                error_reason: None,
            })
        }
        _ => {
            guard.finish("failed").await;
            Ok(ReportWrongRunView {
                task_id,
                status: "exhausted".to_owned(),
                stopped_engine,
                matched: false,
                tried_filters: 0,
                winning_rule: None,
                diff: EnginePreviewDiff::default(),
                cross_check_passed: None,
                cross_check_url: None,
                cross_check_count: None,
                captcha_url: None,
                suggest_webview: true,
                error_reason: Some("unsupported_kind".to_owned()),
            })
        }
    }
}

#[expect(
    clippy::too_many_arguments,
    reason = "persists validated filter rule atomically or session-only for canvas"
)]
pub(crate) async fn confirm_report_wrong_rule(
    state: &Arc<AppState>,
    raw_url: &str,
    kind: EngineKind,
    filter_rule: SavedFilterRule,
    scope: CanvasScopeMode,
    stopped_engine_override: Option<StoppedEngine>,
    manga_id: Option<i64>,
    chapter_url: Option<&str>,
) -> Result<EngineTuneStateView, AppError> {
    if kind == EngineKind::Chapter {
        return Err(AppError::Internal {
            message: "unsupported_kind".to_owned(),
        });
    }
    for sel in filter_rule.selectors.values() {
        mangacore::engine_tune::validate_css_selector(sel).map_err(|e| AppError::Internal {
            message: format!("invalid rule selector: {e}"),
        })?;
    }
    let domain = normalize_rule_domain(raw_url);
    let stopped_engine = stopped_engine_override
        .unwrap_or_else(|| state.engine_tune.last_stopped_engine(raw_url, kind));
    let mut rule = load_effective_rule(state, raw_url, kind, scope)
        .await
        .unwrap_or_else(|| DomainEngineRule::default_for(domain.clone(), kind, stopped_engine));
    rule.stopped_engine = stopped_engine;
    rule.apply_confirmed_filter(filter_rule, now_unix_secs());

    match scope {
        CanvasScopeMode::CanvasSessionOnly => {
            state
                .engine_tune
                .set_session_canvas_rule(session_rule_key(raw_url, kind), rule);
        }
        CanvasScopeMode::NormalDomain => {
            state.db.save_domain_engine_rule_atomic(&rule).await?;
        }
    }

    invalidate_affected_caches(state, kind, manga_id, chapter_url).await;
    info!(
        host = %log_domain_str(raw_url),
        kind = kind.as_storage_str(),
        "confirmed report wrong domain filter rule"
    );
    get_engine_tune_state(state, raw_url, kind, scope, manga_id).await
}

pub(crate) async fn restore_previous_engine_rule(
    state: &Arc<AppState>,
    raw_url: &str,
    kind: EngineKind,
    manga_id: Option<i64>,
    chapter_url: Option<&str>,
) -> Result<EngineTuneStateView, AppError> {
    let domain = normalize_rule_domain(raw_url);
    if let Some(mut rule) = state.db.load_domain_engine_rule(&domain, kind).await?
        && rule.restore_previous_filter(now_unix_secs())
    {
        state.db.save_domain_engine_rule_atomic(&rule).await?;
        invalidate_affected_caches(state, kind, manga_id, chapter_url).await;
    }
    get_engine_tune_state(
        state,
        raw_url,
        kind,
        CanvasScopeMode::NormalDomain,
        manga_id,
    )
    .await
}

async fn invalidate_affected_caches(
    state: &Arc<AppState>,
    kind: EngineKind,
    manga_id: Option<i64>,
    chapter_url: Option<&str>,
) {
    match kind {
        EngineKind::Manga => {
            if let (Some(mid), Some(ch)) = (manga_id, chapter_url) {
                let _ =
                    crate::services::url_manga::purge_chapter_offline_cache(state, mid, ch).await;
            }
        }
        EngineKind::Source => {
            state.catalogs.invalidate_all();
        }
        _ => {}
    }
}
