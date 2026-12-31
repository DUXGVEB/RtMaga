use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::time::Duration;

use mangacore::CancellationToken;
use mangacore::pipeline::constants::{
    NETWORK_WAIT_MAX_SECONDS, PROGRESS_UPDATE_MIN_INTERVAL_MS, ROTATING_USER_AGENTS,
};
use mangacore::pipeline::{
    ApiSourceError, CanvasChapterOutcome, ChapterReadiness, ChapterSlot, EnqueueOutcome,
    ExtractionJobKind, ExtractionJobState, ExtractionJobSummary, ExtractionQueuePlanner,
    Layer0ChapterOutcome, PipelineError, PipelineOutcome, PrefetchAction, PrefetchWindowState,
    ReaderForegroundState, RetryTiming, has_sufficient_free_storage, make_chapter_key,
    run_canvas_chapter_policy, run_chapter_image_pipeline, validate_decoded_image_bytes,
};
use sha2::{Digest, Sha256};
use tauri::{AppHandle, Emitter};
use tokio::sync::{Mutex, Notify};
use url::Url;

use crate::android_env;
use crate::android_webview::{AndroidCanvasBackend, AndroidPipelineWebView};
use crate::error::AppError;
use crate::repo::extraction_jobs::NewExtractionJob;
use crate::repo::notification::ChapterExtractionNotification;
use crate::repo::structural_rules::SqliteStructuralRuleStore;
use crate::services::api_sources;
use crate::state::AppState;

static JOB_SEQ: AtomicU64 = AtomicU64::new(1);
const EXTRACTION_JOB_HARD_DEADLINE_SECS: u64 = 24;

pub(crate) const EVENT_EXTRACTION_PROGRESS: &str = "extraction-job-progress";
pub(crate) const EVENT_EXTRACTION_DONE: &str = "extraction-job-done";
pub(crate) const EVENT_EXTRACTION_FAILED: &str = "extraction-job-failed";

#[derive(Debug)]
pub(crate) struct ExtractionJobManager {
    planner: Mutex<ExtractionQueuePlanner>,
    prefetch: Mutex<PrefetchWindowState>,
    cancel_tokens: Mutex<HashMap<String, CancellationToken>>,
    wakeup: Notify,
    worker_started: AtomicBool,
    reader_foreground: AtomicBool,
}

impl ExtractionJobManager {
    pub(crate) fn new() -> Self {
        Self {
            planner: Mutex::new(ExtractionQueuePlanner::new()),
            prefetch: Mutex::new(PrefetchWindowState::new()),
            cancel_tokens: Mutex::new(HashMap::new()),
            wakeup: Notify::new(),
            worker_started: AtomicBool::new(false),
            reader_foreground: AtomicBool::new(true),
        }
    }

    pub(crate) fn is_reader_foreground(&self) -> bool {
        self.reader_foreground.load(Ordering::Acquire)
    }

    pub(crate) async fn set_reader_foreground(&self, state: ReaderForegroundState) {
        let is_fg = state == ReaderForegroundState::Foreground;
        self.reader_foreground.store(is_fg, Ordering::Release);
        {
            let mut pf = self.prefetch.lock().await;
            pf.set_foreground(state);
        }
        if is_fg {
            self.wakeup.notify_one();
        }
    }
}

pub(crate) fn extract_tmp_root(data_dir: &Path) -> PathBuf {
    data_dir.join("cache").join("extract_tmp")
}

pub(crate) fn derive_chapter_dir_slug(
    chapter_url: &str,
    existing_local_dir: Option<&str>,
) -> String {
    if let Some(dir) = existing_local_dir.map(str::trim).filter(|s| !s.is_empty()) {
        return dir.to_owned();
    }
    let digest = Sha256::digest(chapter_url.trim().as_bytes());
    let mut out = String::with_capacity(18);
    out.push_str("c_");
    for b in &digest[..8] {
        use std::fmt::Write as _;
        let _ = write!(out, "{b:02x}");
    }
    out
}

pub(crate) fn chapter_target_dir(
    data_dir: &Path,
    manga_id: i64,
    manga_local_dir: Option<&str>,
    chapter_dir_slug: &str,
) -> PathBuf {
    let series_folder = manga_local_dir
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map_or_else(|| format!("m_{manga_id}"), str::to_owned);
    data_dir
        .join("offline_manga")
        .join(series_folder)
        .join(chapter_dir_slug)
}

pub(crate) async fn startup_recover_extraction_jobs(app: &AppHandle, state: &Arc<AppState>) {
    android_env::stop_download_keep_alive(app);
    let tmp_root = extract_tmp_root(&state.data_dir);
    if tmp_root.exists() {
        let _ = tokio::fs::remove_dir_all(&tmp_root).await;
    }

    let Ok(leftovers) = state.db.mark_leftover_jobs_interrupted().await else {
        return;
    };
    let mut created_notifs = 0usize;
    for row in leftovers {
        if ExtractionJobKind::from_db_str(&row.kind) != ExtractionJobKind::Explicit {
            continue;
        }
        let manga_opt = state.db.get_manga_by_id(row.manga_id).await.ok().flatten();
        let cover = manga_opt.as_ref().and_then(|m| m.cover_url.as_deref());
        let manga_url = manga_opt.as_ref().map_or("", |m| m.url.as_str());
        let notif = ChapterExtractionNotification {
            manga_id: row.manga_id,
            manga_title: &row.manga_title,
            cover_url: cover,
            manga_url,
            chapter_key: &row.chapter_key,
            chapter_name: &row.chapter_name,
            chapter_url: &row.chapter_url,
            status: "interrupted",
            error_code: Some("app_restarted"),
            can_open_webview: i64::from(row.is_canvas != 0),
        };
        if state
            .db
            .upsert_chapter_extraction_notification(&notif)
            .await
            .is_ok()
        {
            created_notifs += 1;
        }
    }
    if created_notifs > 0 {
        let _ = app.emit("notifications://updated", created_notifs);
    }
}

pub(crate) async fn enqueue_chapter_extraction(
    app: &AppHandle,
    state: &Arc<AppState>,
    manga_id: i64,
    chapter_url: &str,
    kind: ExtractionJobKind,
) -> Result<ExtractionJobSummary, AppError> {
    let manga = state
        .db
        .get_manga_by_id(manga_id)
        .await?
        .ok_or_else(|| AppError::NotFound {
            message: format!("manga {manga_id} not found"),
        })?;
    let chapters = state.db.list_chapters(manga_id).await?;
    let norm = chapter_url.trim().trim_end_matches('/');
    let matched = chapters
        .iter()
        .find(|c| c.url.trim().trim_end_matches('/') == norm);
    let chapter_name = matched.map_or_else(|| "Chapter".to_owned(), |c| c.name.clone());
    let chapter_dir_slug =
        derive_chapter_dir_slug(chapter_url, matched.and_then(|c| c.local_dir.as_deref()));
    let chapter_key = make_chapter_key(manga_id, &chapter_dir_slug);

    let seq = JOB_SEQ.fetch_add(1, Ordering::Relaxed);
    let new_job_id = format!("job_{}_{seq}", crate::repo::now_unix_secs());

    let outcome = {
        let mut planner = state.extraction_jobs.planner.lock().await;
        planner
            .enqueue(new_job_id.clone(), chapter_key.clone(), kind)
            .map_err(|e| AppError::Internal {
                message: e.to_string(),
            })?
    };

    let summary =
        match outcome {
            EnqueueOutcome::EnqueuedNew {
                job_id,
                preempt_running_prefetch,
            } => {
                let row = state
                    .db
                    .insert_extraction_job(&NewExtractionJob {
                        job_id: &job_id,
                        chapter_key: &chapter_key,
                        manga_id,
                        chapter_url,
                        manga_title: &manga.title,
                        chapter_name: &chapter_name,
                        kind,
                    })
                    .await?;
                {
                    let mut tokens = state.extraction_jobs.cancel_tokens.lock().await;
                    tokens.insert(job_id.clone(), CancellationToken::new());
                }
                if preempt_running_prefetch {
                    state.extraction_jobs.wakeup.notify_one();
                }
                row.to_summary()
            }
            EnqueueOutcome::JoinedExisting {
                job_id,
                promoted_to_explicit,
                ..
            } => {
                if promoted_to_explicit {
                    state
                        .db
                        .update_extraction_job_kind(&job_id, ExtractionJobKind::Explicit)
                        .await?;
                }
                let row = state.db.get_extraction_job(&job_id).await?.ok_or_else(|| {
                    AppError::NotFound {
                        message: format!("job {job_id} not found"),
                    }
                })?;
                row.to_summary()
            }
            _ => {
                return Err(AppError::Internal {
                    message: "unexpected queue outcome".to_owned(),
                });
            }
        };

    ensure_worker_spawned(app, state);
    state.extraction_jobs.wakeup.notify_one();
    Ok(summary)
}

pub(crate) async fn cancel_chapter_extraction(
    app: &AppHandle,
    state: &Arc<AppState>,
    job_id: &str,
) -> Result<bool, AppError> {
    {
        let mut planner = state.extraction_jobs.planner.lock().await;
        planner.finish_job(job_id, ExtractionJobState::Cancelled);
    }
    let had_active_token = if let Some(tok) = state
        .extraction_jobs
        .cancel_tokens
        .lock()
        .await
        .remove(job_id)
    {
        tok.cancel();
        true
    } else {
        false
    };
    let tmp_dir = extract_tmp_root(&state.data_dir).join(job_id);
    if had_active_token || tmp_dir.exists() {
        crate::android_webview::cancel_canvas_job(app, &tmp_dir);
    }
    let _ = tokio::fs::remove_dir_all(&tmp_dir).await;
    let has_explicit_remaining = {
        let planner = state.extraction_jobs.planner.lock().await;
        planner.queued_explicit_count() > 0
    };
    if !has_explicit_remaining {
        android_env::stop_download_keep_alive(app);
    }
    state
        .db
        .update_extraction_job_state(job_id, ExtractionJobState::Cancelled, None, None)
        .await?;
    if let Some(row) = state.db.get_extraction_job(job_id).await? {
        let _ = app.emit(EVENT_EXTRACTION_FAILED, row.to_summary());
    }
    Ok(true)
}

pub(crate) async fn cancel_prefetch_for_chapter_key(
    app: &AppHandle,
    state: &Arc<AppState>,
    chapter_key: &str,
) {
    let cancelled_id = {
        let mut planner = state.extraction_jobs.planner.lock().await;
        planner.cancel_prefetch_for_chapter(chapter_key)
    };
    if let Some(job_id) = cancelled_id {
        let had_active_token = if let Some(tok) = state
            .extraction_jobs
            .cancel_tokens
            .lock()
            .await
            .remove(&job_id)
        {
            tok.cancel();
            true
        } else {
            false
        };
        let tmp_dir = extract_tmp_root(&state.data_dir).join(&job_id);
        if had_active_token || tmp_dir.exists() {
            crate::android_webview::cancel_canvas_job(app, &tmp_dir);
        }
        let _ = tokio::fs::remove_dir_all(&tmp_dir).await;
        let _ = state
            .db
            .update_extraction_job_state(&job_id, ExtractionJobState::Cancelled, None, None)
            .await;
    }
}

pub(crate) async fn cancel_prefetch_jobs_for_manga(
    app: &AppHandle,
    state: &Arc<AppState>,
    manga_id: i64,
) {
    let prefix = format!("{manga_id}:");
    let cancelled_ids = {
        let mut planner = state.extraction_jobs.planner.lock().await;
        planner.cancel_all_prefetches_for_prefix(&prefix)
    };
    if cancelled_ids.is_empty() {
        return;
    }
    for job_id in cancelled_ids {
        let had_active_token = if let Some(tok) = state
            .extraction_jobs
            .cancel_tokens
            .lock()
            .await
            .remove(&job_id)
        {
            tok.cancel();
            true
        } else {
            false
        };
        let tmp_dir = extract_tmp_root(&state.data_dir).join(&job_id);
        if had_active_token || tmp_dir.exists() {
            crate::android_webview::cancel_canvas_job(app, &tmp_dir);
        }
        let _ = tokio::fs::remove_dir_all(&tmp_dir).await;
        let _ = state
            .db
            .update_extraction_job_state(&job_id, ExtractionJobState::Cancelled, None, None)
            .await;
    }
}

async fn collect_chapter_readiness(
    state: &Arc<AppState>,
    manga_id: i64,
    manga_local_dir: Option<&str>,
    slots: &[ChapterSlot],
) -> HashMap<String, ChapterReadiness> {
    let mut map = HashMap::with_capacity(slots.len());
    for slot in slots {
        let slug = slot.chapter_key.split_once(':').map_or("", |(_, s)| s);
        let dir = chapter_target_dir(&state.data_dir, manga_id, manga_local_dir, slug);
        let mut has_files = false;
        if let Ok(mut rd) = tokio::fs::read_dir(&dir).await {
            while let Ok(Some(entry)) = rd.next_entry().await {
                if entry.path().is_file() {
                    has_files = true;
                    break;
                }
            }
        }
        if has_files {
            map.insert(slot.chapter_key.clone(), ChapterReadiness::Ready);
            continue;
        }
        if let Ok(Some(job)) = state
            .db
            .get_latest_extraction_job_for_chapter(&slot.chapter_key)
            .await
            && ExtractionJobState::from_db_str(&job.state) == ExtractionJobState::WebviewOnly
        {
            map.insert(slot.chapter_key.clone(), ChapterReadiness::WebviewOnly);
            continue;
        }
        map.insert(slot.chapter_key.clone(), ChapterReadiness::NotReady);
    }
    map
}

async fn apply_prefetch_actions(
    app: &AppHandle,
    state: &Arc<AppState>,
    manga_id: i64,
    actions: Vec<PrefetchAction>,
) {
    for action in actions {
        match action {
            PrefetchAction::CancelPrefetch(chapter_key) => {
                cancel_prefetch_for_chapter_key(app, state, &chapter_key).await;
            }
            PrefetchAction::EnqueuePrefetch(slot) => {
                let _ = enqueue_chapter_extraction(
                    app,
                    state,
                    manga_id,
                    &slot.chapter_url,
                    ExtractionJobKind::Prefetch,
                )
                .await;
            }
            _ => {}
        }
    }
}

pub(crate) async fn update_reader_prefetch_window(
    app: &AppHandle,
    state: &Arc<AppState>,
    manga_id: i64,
    c0_url: &str,
) -> Result<(), AppError> {
    let manga = state.db.get_manga_by_id(manga_id).await?;
    let chapters = state.db.list_chapters(manga_id).await?;
    let slots: Vec<ChapterSlot> = chapters
        .iter()
        .map(|ch| {
            let slug = derive_chapter_dir_slug(&ch.url, ch.local_dir.as_deref());
            ChapterSlot {
                chapter_key: make_chapter_key(manga_id, &slug),
                chapter_url: ch.url.clone(),
            }
        })
        .collect();
    let readiness = collect_chapter_readiness(
        state,
        manga_id,
        manga.as_ref().and_then(|m| m.local_dir.as_deref()),
        &slots,
    )
    .await;
    let actions = {
        let mut pf = state.extraction_jobs.prefetch.lock().await;
        pf.open_chapter(&slots, c0_url, &readiness)
    };
    apply_prefetch_actions(app, state, manga_id, actions).await;
    Ok(())
}

pub(crate) async fn report_reader_scroll_ratio(
    state: &Arc<AppState>,
    manga_id: i64,
    chapter_url: &str,
    scroll_ratio: f64,
) -> Result<(), AppError> {
    let chapters = state.db.list_chapters(manga_id).await?;
    let norm = chapter_url.trim().trim_end_matches('/');
    let matched = chapters
        .iter()
        .find(|c| c.url.trim().trim_end_matches('/') == norm);
    let slug = derive_chapter_dir_slug(chapter_url, matched.and_then(|c| c.local_dir.as_deref()));
    let chapter_key = make_chapter_key(manga_id, &slug);
    let mut pf = state.extraction_jobs.prefetch.lock().await;
    pf.on_chapter_progress(&chapter_key, scroll_ratio);
    Ok(())
}

pub(crate) async fn set_reader_foreground_state(
    state: &Arc<AppState>,
    foreground: ReaderForegroundState,
) {
    state
        .extraction_jobs
        .set_reader_foreground(foreground)
        .await;
}

async fn notify_prefetch_terminal(
    app: &AppHandle,
    state: &Arc<AppState>,
    manga_id: i64,
    chapter_key: &str,
    terminal_state: ExtractionJobState,
) {
    let manga = state.db.get_manga_by_id(manga_id).await.ok().flatten();
    let chapters = state.db.list_chapters(manga_id).await.unwrap_or_default();
    let slots: Vec<ChapterSlot> = chapters
        .iter()
        .map(|ch| {
            let slug = derive_chapter_dir_slug(&ch.url, ch.local_dir.as_deref());
            ChapterSlot {
                chapter_key: make_chapter_key(manga_id, &slug),
                chapter_url: ch.url.clone(),
            }
        })
        .collect();
    let readiness = collect_chapter_readiness(
        state,
        manga_id,
        manga.as_ref().and_then(|m| m.local_dir.as_deref()),
        &slots,
    )
    .await;
    let actions = {
        let mut pf = state.extraction_jobs.prefetch.lock().await;
        pf.on_prefetch_finished(chapter_key, terminal_state, &readiness)
    };
    if !actions.is_empty() {
        let is_retry = terminal_state == ExtractionJobState::Failed
            || terminal_state == ExtractionJobState::Interrupted;
        if is_retry {
            tokio::time::sleep(Duration::from_millis(1200)).await;
        }
        apply_prefetch_actions(app, state, manga_id, actions).await;
    }
}

pub(crate) async fn set_notify_on_done(
    state: &Arc<AppState>,
    job_id: &str,
    notify_flag: i64,
) -> Result<Option<ExtractionJobSummary>, AppError> {
    state
        .db
        .set_extraction_job_notify_on_done(job_id, notify_flag)
        .await?;
    let row = state.db.get_extraction_job(job_id).await?;
    Ok(row.map(|r| r.to_summary()))
}

#[derive(Debug, Clone, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct ChapterReadyCheckView {
    pub available: bool,
    pub chapter_url: String,
    pub chapter_name: String,
    pub scroll_ratio: f64,
    pub page_index: i64,
}

pub(crate) async fn check_chapter_ready_for_read(
    state: &Arc<AppState>,
    manga_id: i64,
    chapter_url: &str,
) -> Result<ChapterReadyCheckView, AppError> {
    let manga = state.db.get_manga_by_id(manga_id).await?;
    let chapters = state.db.list_chapters(manga_id).await?;
    let norm = chapter_url.trim().trim_end_matches('/');
    let matched = chapters
        .iter()
        .find(|c| c.url.trim().trim_end_matches('/') == norm);
    let chapter_name = matched.map_or_else(|| "Chapter".to_owned(), |c| c.name.clone());
    let slug = derive_chapter_dir_slug(chapter_url, matched.and_then(|c| c.local_dir.as_deref()));
    let target_dir = chapter_target_dir(
        &state.data_dir,
        manga_id,
        manga.as_ref().and_then(|m| m.local_dir.as_deref()),
        &slug,
    );
    let mut available = false;
    if let Ok(mut rd) = tokio::fs::read_dir(&target_dir).await {
        while let Ok(Some(entry)) = rd.next_entry().await {
            if entry.path().is_file() {
                available = true;
                break;
            }
        }
    }
    let history = state.db.get_history_for_manga(manga_id).await?;
    let (scroll_ratio, page_index) = match history {
        Some(h) if h.chapter_url.trim().trim_end_matches('/') == norm => {
            (h.scroll_ratio, h.page_index)
        }
        _ => (0.0, 0),
    };
    Ok(ChapterReadyCheckView {
        available,
        chapter_url: chapter_url.to_owned(),
        chapter_name,
        scroll_ratio,
        page_index,
    })
}

pub(crate) async fn list_active_jobs(
    state: &Arc<AppState>,
) -> Result<Vec<ExtractionJobSummary>, AppError> {
    let rows = state.db.list_active_extraction_jobs().await?;
    Ok(rows.into_iter().map(|r| r.to_summary()).collect())
}

fn ensure_worker_spawned(app: &AppHandle, state: &Arc<AppState>) {
    if state
        .extraction_jobs
        .worker_started
        .compare_exchange(false, true, Ordering::AcqRel, Ordering::Acquire)
        .is_err()
    {
        return;
    }
    let app_c = app.clone();
    let state_c = Arc::clone(state);
    tauri::async_runtime::spawn(async move {
        worker_loop(app_c, state_c).await;
    });
}

async fn worker_loop(app: AppHandle, state: Arc<AppState>) {
    loop {
        let next_id = {
            let mut planner = state.extraction_jobs.planner.lock().await;
            planner.pop_next_to_run()
        };
        let Some(job_id) = next_id else {
            state.extraction_jobs.wakeup.notified().await;
            continue;
        };

        let Ok(Some(row)) = state.db.get_extraction_job(&job_id).await else {
            let mut planner = state.extraction_jobs.planner.lock().await;
            planner.finish_job(&job_id, ExtractionJobState::Failed);
            continue;
        };
        let kind = ExtractionJobKind::from_db_str(&row.kind);
        if kind == ExtractionJobKind::Prefetch && !state.extraction_jobs.is_reader_foreground() {
            {
                let mut planner = state.extraction_jobs.planner.lock().await;
                let _ = planner.yield_running_prefetch_to_queue();
            }
            let _ = state
                .db
                .update_extraction_job_state(
                    &job_id,
                    ExtractionJobState::Paused,
                    None,
                    Some("paused"),
                )
                .await;
            tokio::time::sleep(Duration::from_millis(500)).await;
            continue;
        }

        if kind == ExtractionJobKind::Explicit {
            android_env::start_download_keep_alive(&app);
        }

        run_single_job(&app, &state, &job_id).await;

        let has_explicit_remaining = {
            let planner = state.extraction_jobs.planner.lock().await;
            planner.queued_explicit_count() > 0
        };
        if !has_explicit_remaining {
            android_env::stop_download_keep_alive(&app);
        }
    }
}

fn check_free_storage_ok(app: &AppHandle) -> bool {
    android_env::get_available_storage_bytes(app).is_none_or(has_sufficient_free_storage)
}

async fn wait_for_network_if_offline(
    app: &AppHandle,
    state: &Arc<AppState>,
    job_id: &str,
    cancel: &CancellationToken,
) -> Result<(), &'static str> {
    if android_env::is_network_available(app) {
        return Ok(());
    }
    let _ = state
        .db
        .update_extraction_job_state(
            job_id,
            ExtractionJobState::Paused,
            None,
            Some("waiting for network"),
        )
        .await;
    if let Ok(Some(r)) = state.db.get_extraction_job(job_id).await {
        let _ = app.emit(EVENT_EXTRACTION_PROGRESS, r.to_summary());
    }
    let deadline = tokio::time::Instant::now() + Duration::from_secs(NETWORK_WAIT_MAX_SECONDS);
    while tokio::time::Instant::now() < deadline {
        if cancel.is_cancelled() {
            return Err("cancelled");
        }
        tokio::time::sleep(Duration::from_secs(2)).await;
        if android_env::is_network_available(app) {
            let _ = state
                .db
                .update_extraction_job_state(job_id, ExtractionJobState::Running, None, None)
                .await;
            return Ok(());
        }
    }
    Err("network_timeout")
}

async fn count_existing_chapter_pages(
    state: &Arc<AppState>,
    row: &crate::repo::extraction_jobs::ExtractionJobRow,
) -> Option<u32> {
    let manga = state
        .db
        .get_manga_by_id(row.manga_id)
        .await
        .ok()
        .flatten()?;
    let chapter_slug = row.chapter_key.split_once(':').map_or_else(
        || derive_chapter_dir_slug(&row.chapter_url, None),
        |(_, slug)| slug.to_owned(),
    );
    let final_dir = chapter_target_dir(
        &state.data_dir,
        row.manga_id,
        manga.local_dir.as_deref(),
        &chapter_slug,
    );
    let count = mangacore::url_manga::download::list_chapter_pages(&final_dir).len();
    (count >= 1).then(|| u32::try_from(count).unwrap_or(u32::MAX))
}

#[expect(
    clippy::too_many_lines,
    reason = "executes extraction job lifecycle with storage/network guards, canvas policy, validation, atomic publish, and notifications"
)]
async fn run_single_job(app: &AppHandle, state: &Arc<AppState>, job_id: &str) {
    let cancel = {
        let mut tokens = state.extraction_jobs.cancel_tokens.lock().await;
        tokens
            .entry(job_id.to_owned())
            .or_insert_with(CancellationToken::new)
            .clone()
    };

    let Ok(Some(row)) = state.db.get_extraction_job(job_id).await else {
        finish_and_cleanup(state, job_id, ExtractionJobState::Failed).await;
        return;
    };
    let kind = ExtractionJobKind::from_db_str(&row.kind);

    if cancel.is_cancelled() {
        finish_and_cleanup(state, job_id, ExtractionJobState::Cancelled).await;
        return;
    }

    if let Some(existing_pages) = count_existing_chapter_pages(state, &row).await {
        let _ = state
            .db
            .update_extraction_job_progress(
                &row.job_id,
                row.is_canvas,
                existing_pages,
                Some(existing_pages),
                None,
            )
            .await;
        let _ = state
            .db
            .update_extraction_job_state(&row.job_id, ExtractionJobState::Ready, None, None)
            .await;
        finish_and_cleanup(state, &row.job_id, ExtractionJobState::Ready).await;
        if kind == ExtractionJobKind::Prefetch {
            notify_prefetch_terminal(
                app,
                state,
                row.manga_id,
                &row.chapter_key,
                ExtractionJobState::Ready,
            )
            .await;
        }
        if let Ok(Some(done_row)) = state.db.get_extraction_job(&row.job_id).await {
            let _ = app.emit(EVENT_EXTRACTION_DONE, done_row.to_summary());
        }
        return;
    }

    if kind == ExtractionJobKind::Prefetch {
        let fg_busy = state
            .chapter_loads
            .lock()
            .await
            .get(&row.manga_id)
            .is_some_and(crate::services::url_manga::MangaLoadSlot::is_active);
        if fg_busy {
            let _ = state
                .db
                .update_extraction_job_state(&row.job_id, ExtractionJobState::Cancelled, None, None)
                .await;
            finish_and_cleanup(state, &row.job_id, ExtractionJobState::Cancelled).await;
            return;
        }
    }

    if !check_free_storage_ok(app) {
        fail_job(
            app,
            state,
            &row,
            kind,
            "storage_low",
            Some("storage low"),
            0,
        )
        .await;
        return;
    }

    if let Err(err_code) = wait_for_network_if_offline(app, state, job_id, &cancel).await {
        if err_code == "cancelled" {
            finish_and_cleanup(state, job_id, ExtractionJobState::Cancelled).await;
        } else {
            fail_job(
                app,
                state,
                &row,
                kind,
                err_code,
                Some("waiting for network timed out"),
                0,
            )
            .await;
        }
        return;
    }

    let _ = state
        .db
        .update_extraction_job_state(job_id, ExtractionJobState::Running, None, None)
        .await;
    if let Ok(Some(r)) = state.db.get_extraction_job(job_id).await {
        let _ = app.emit(EVENT_EXTRACTION_PROGRESS, r.to_summary());
    }

    let tmp_dir = extract_tmp_root(&state.data_dir).join(job_id);
    let _ = tokio::fs::remove_dir_all(&tmp_dir).await;
    if tokio::fs::create_dir_all(&tmp_dir).await.is_err() {
        fail_job(
            app,
            state,
            &row,
            kind,
            "io_error",
            Some("failed to create temp folder"),
            0,
        )
        .await;
        return;
    }

    let webview_backend = AndroidPipelineWebView::new(app.clone());
    let rule_store = SqliteStructuralRuleStore::new(state.db.clone());
    let Ok(url_manga_client) = state.url_manga_client() else {
        let _ = tokio::fs::remove_dir_all(&tmp_dir).await;
        fail_job(
            app,
            state,
            &row,
            kind,
            "network_config",
            Some("network client unavailable"),
            0,
        )
        .await;
        return;
    };

    let job_cancel = CancellationToken::new();
    let job_timed_out = Arc::new(AtomicBool::new(false));
    let job_deadline_guard = {
        let parent_c = cancel.clone();
        let child_c = job_cancel.clone();
        let to_flag = Arc::clone(&job_timed_out);
        let app_c = app.clone();
        let tmp_c = tmp_dir.clone();
        tokio::spawn(async move {
            tokio::select! {
                biased;
                () = parent_c.cancelled() => {
                    child_c.cancel();
                }
                () = tokio::time::sleep(Duration::from_secs(EXTRACTION_JOB_HARD_DEADLINE_SECS)) => {
                    to_flag.store(true, Ordering::Release);
                    child_c.cancel();
                    crate::android_webview::cancel_canvas_job(&app_c, &tmp_c);
                }
            }
        })
    };

    match api_sources::resolve_chapter_layer0(
        state,
        &url_manga_client,
        &row.chapter_url,
        &job_cancel,
    )
    .await
    {
        Layer0ChapterOutcome::Matched(api_chapter) => {
            match api_sources::download_api_chapter_pages(
                &url_manga_client,
                &api_chapter,
                &tmp_dir,
                &job_cancel,
                |_done, _total| {},
            )
            .await
            {
                Ok(files) if !job_cancel.is_cancelled() => {
                    job_deadline_guard.abort();
                    finalize_and_publish(app, state, &row, kind, &tmp_dir, &files, 0).await;
                    return;
                }
                Ok(_) | Err(ApiSourceError::Cancelled) => {
                    job_deadline_guard.abort();
                    let _ = tokio::fs::remove_dir_all(&tmp_dir).await;
                    if job_timed_out.load(Ordering::Acquire) && !cancel.is_cancelled() {
                        fail_job(
                            app,
                            state,
                            &row,
                            kind,
                            "timeout",
                            Some("timed out (24s)"),
                            0,
                        )
                        .await;
                    } else {
                        finish_and_cleanup(state, job_id, ExtractionJobState::Cancelled).await;
                    }
                    return;
                }
                Err(err) if err.blocks_fallback() => {
                    job_deadline_guard.abort();
                    let _ = tokio::fs::remove_dir_all(&tmp_dir).await;
                    let (code, detail) = api_sources::api_error_job_code_and_detail(&err);
                    fail_job(app, state, &row, kind, code, Some(&detail), 0).await;
                    return;
                }
                Err(_) => {
                    let _ = tokio::fs::remove_dir_all(&tmp_dir).await;
                    let _ = tokio::fs::create_dir_all(&tmp_dir).await;
                }
            }
        }
        Layer0ChapterOutcome::TerminalError(ApiSourceError::Cancelled) => {
            job_deadline_guard.abort();
            let _ = tokio::fs::remove_dir_all(&tmp_dir).await;
            if job_timed_out.load(Ordering::Acquire) && !cancel.is_cancelled() {
                fail_job(
                    app,
                    state,
                    &row,
                    kind,
                    "timeout",
                    Some("timed out (24s)"),
                    0,
                )
                .await;
            } else {
                finish_and_cleanup(state, job_id, ExtractionJobState::Cancelled).await;
            }
            return;
        }
        Layer0ChapterOutcome::TerminalError(err) => {
            job_deadline_guard.abort();
            let _ = tokio::fs::remove_dir_all(&tmp_dir).await;
            let (code, detail) = api_sources::api_error_job_code_and_detail(&err);
            fail_job(app, state, &row, kind, code, Some(&detail), 0).await;
            return;
        }
        Layer0ChapterOutcome::NoMatch | Layer0ChapterOutcome::FallbackToChain { .. } | _ => {}
    }

    let mut pipeline_result = run_chapter_image_pipeline(
        &url_manga_client,
        &webview_backend,
        Some(&rule_store),
        &row.chapter_url,
        &tmp_dir,
        None,
        RetryTiming::Production,
        &job_cancel,
    )
    .await;

    if !job_cancel.is_cancelled()
        && !android_env::is_network_available(app)
        && matches!(
            pipeline_result,
            Ok(PipelineOutcome::WebViewOnly { .. }) | Err(PipelineError::Exhausted { .. })
        )
    {
        match wait_for_network_if_offline(app, state, job_id, &job_cancel).await {
            Ok(()) => {
                let retry_client = state.url_manga_client().unwrap_or(url_manga_client);
                pipeline_result = run_chapter_image_pipeline(
                    &retry_client,
                    &webview_backend,
                    Some(&rule_store),
                    &row.chapter_url,
                    &tmp_dir,
                    None,
                    RetryTiming::Production,
                    &job_cancel,
                )
                .await;
            }
            Err("cancelled") => {
                job_deadline_guard.abort();
                let _ = tokio::fs::remove_dir_all(&tmp_dir).await;
                if job_timed_out.load(Ordering::Acquire) && !cancel.is_cancelled() {
                    fail_job(
                        app,
                        state,
                        &row,
                        kind,
                        "timeout",
                        Some("timed out (24s)"),
                        0,
                    )
                    .await;
                } else {
                    finish_and_cleanup(state, job_id, ExtractionJobState::Cancelled).await;
                }
                return;
            }
            Err(err_code) => {
                job_deadline_guard.abort();
                let _ = tokio::fs::remove_dir_all(&tmp_dir).await;
                fail_job(
                    app,
                    state,
                    &row,
                    kind,
                    err_code,
                    Some("waiting for network timed out"),
                    0,
                )
                .await;
                return;
            }
        }
    }

    if kind == ExtractionJobKind::Prefetch {
        let should_yield = {
            let planner = state.extraction_jobs.planner.lock().await;
            planner.is_preempt_requested()
        };
        if should_yield {
            job_deadline_guard.abort();
            let _ = tokio::fs::remove_dir_all(&tmp_dir).await;
            let mut planner = state.extraction_jobs.planner.lock().await;
            let _ = planner.yield_running_prefetch_to_queue();
            let _ = state
                .db
                .update_extraction_job_state(job_id, ExtractionJobState::Queued, None, None)
                .await;
            return;
        }
    }

    match pipeline_result {
        Ok(PipelineOutcome::Extracted { pages, .. }) => {
            job_deadline_guard.abort();
            let files: Vec<PathBuf> = pages.into_iter().map(|p| p.file_path).collect();
            finalize_and_publish(app, state, &row, kind, &tmp_dir, &files, 0).await;
        }
        Ok(PipelineOutcome::CanvasModeRequired {
            final_url,
            static_image_positions,
            structural_key,
            ..
        }) => {
            let _ = state
                .db
                .update_extraction_job_progress(job_id, 1, 0, None, Some("scanning"))
                .await;
            if let Ok(Some(r)) = state.db.get_extraction_job(job_id).await {
                if kind == ExtractionJobKind::Explicit {
                    android_env::update_extraction_progress_notification(
                        app,
                        job_id,
                        &r.manga_title,
                        &r.chapter_name,
                        0,
                        None,
                        Some("Scanning"),
                    );
                }
                let _ = app.emit(EVENT_EXTRACTION_PROGRESS, r.to_summary());
            }
            let Ok(parsed_url) = Url::parse(&final_url) else {
                job_deadline_guard.abort();
                fail_job(app, state, &row, kind, "invalid_url", None, 1).await;
                return;
            };
            let canvas_backend = AndroidCanvasBackend::new(app.clone());
            let storage_low_flag = Arc::new(AtomicBool::new(false));
            let watch_stop = Arc::new(AtomicBool::new(false));
            let watch_app = app.clone();
            let watch_state = Arc::clone(state);
            let watch_job_id = job_id.to_owned();
            let watch_progress_path = tmp_dir.join(".canvas_progress.json");
            let watch_tmp_dir = tmp_dir.clone();
            let watch_cancel = job_cancel.clone();
            let watch_storage_flag = Arc::clone(&storage_low_flag);
            let watch_stop_c = Arc::clone(&watch_stop);
            let progress_watcher = tauri::async_runtime::spawn(async move {
                let mut hw_saved = 0u32;
                let mut hw_total: Option<u32> = None;
                let mut last_hint: Option<String> = None;
                let mut last_emit_ms = 0u128;
                while !watch_stop_c.load(Ordering::Acquire) {
                    tokio::time::sleep(Duration::from_millis(450)).await;
                    if watch_stop_c.load(Ordering::Acquire) {
                        break;
                    }
                    if !check_free_storage_ok(&watch_app) {
                        watch_storage_flag.store(true, Ordering::Release);
                        watch_cancel.cancel();
                        crate::android_webview::cancel_canvas_job(&watch_app, &watch_tmp_dir);
                        break;
                    }
                    let Ok(raw) = tokio::fs::read_to_string(&watch_progress_path).await else {
                        continue;
                    };
                    let Ok(val) = serde_json::from_str::<serde_json::Value>(&raw) else {
                        continue;
                    };
                    let in_saved = val
                        .get("saved")
                        .and_then(serde_json::Value::as_u64)
                        .and_then(|v| u32::try_from(v).ok())
                        .unwrap_or(0);
                    let in_total = val
                        .get("total")
                        .and_then(serde_json::Value::as_u64)
                        .and_then(|v| u32::try_from(v).ok())
                        .filter(|&v| v > 0);
                    let in_hint = val
                        .get("hint")
                        .and_then(serde_json::Value::as_str)
                        .map(str::trim)
                        .filter(|s| !s.is_empty())
                        .map(str::to_owned);
                    let next_saved = hw_saved.max(in_saved);
                    let next_total = match (hw_total, in_total) {
                        (Some(a), Some(b)) => Some(a.max(b).max(next_saved)),
                        (Some(a), None) => Some(a.max(next_saved)),
                        (None, Some(b)) => Some(b.max(next_saved)),
                        (None, None) => None,
                    };
                    let changed =
                        next_saved != hw_saved || next_total != hw_total || in_hint != last_hint;
                    if !changed {
                        continue;
                    }
                    let now_ms = std::time::SystemTime::now()
                        .duration_since(std::time::UNIX_EPOCH)
                        .map_or(0, |d| d.as_millis());
                    if in_hint == last_hint
                        && now_ms.saturating_sub(last_emit_ms)
                            < u128::from(PROGRESS_UPDATE_MIN_INTERVAL_MS)
                    {
                        continue;
                    }
                    hw_saved = next_saved;
                    hw_total = next_total;
                    last_hint = in_hint.clone();
                    last_emit_ms = now_ms;
                    let _ = watch_state
                        .db
                        .update_extraction_job_progress(
                            &watch_job_id,
                            1,
                            hw_saved,
                            hw_total,
                            last_hint.as_deref(),
                        )
                        .await;
                    if let Ok(Some(r)) = watch_state.db.get_extraction_job(&watch_job_id).await {
                        if ExtractionJobKind::from_db_str(&r.kind) == ExtractionJobKind::Explicit {
                            android_env::update_extraction_progress_notification(
                                &watch_app,
                                &watch_job_id,
                                &r.manga_title,
                                &r.chapter_name,
                                hw_saved,
                                hw_total,
                                last_hint.as_deref(),
                            );
                        }
                        let _ = watch_app.emit(EVENT_EXTRACTION_PROGRESS, r.to_summary());
                    }
                }
            });
            let mut last_emit_ms = 0u128;
            let canvas_out = run_canvas_chapter_policy(
                &canvas_backend,
                Some(&rule_store),
                structural_key.as_ref(),
                &parsed_url,
                ROTATING_USER_AGENTS[0],
                &tmp_dir,
                &job_cancel,
                |saved, total, status_hint| {
                    let now_ms = std::time::SystemTime::now()
                        .duration_since(std::time::UNIX_EPOCH)
                        .map_or(0, |d| d.as_millis());
                    if now_ms.saturating_sub(last_emit_ms)
                        >= u128::from(PROGRESS_UPDATE_MIN_INTERVAL_MS)
                        || status_hint.is_some()
                    {
                        last_emit_ms = now_ms;
                        let app_e = app.clone();
                        let state_e = Arc::clone(state);
                        let jid = job_id.to_owned();
                        let saved_u32 = u32::try_from(saved).unwrap_or(u32::MAX);
                        let total_u32 = total.map(|t| u32::try_from(t).unwrap_or(u32::MAX));
                        let hint_owned = status_hint.map(str::to_owned);
                        tauri::async_runtime::spawn(async move {
                            let _ = state_e
                                .db
                                .update_extraction_job_progress(
                                    &jid,
                                    1,
                                    saved_u32,
                                    total_u32,
                                    hint_owned.as_deref(),
                                )
                                .await;
                            if let Ok(Some(r)) = state_e.db.get_extraction_job(&jid).await {
                                if ExtractionJobKind::from_db_str(&r.kind)
                                    == ExtractionJobKind::Explicit
                                {
                                    android_env::update_extraction_progress_notification(
                                        &app_e,
                                        &jid,
                                        &r.manga_title,
                                        &r.chapter_name,
                                        saved_u32,
                                        total_u32,
                                        hint_owned.as_deref(),
                                    );
                                }
                                let _ = app_e.emit(EVENT_EXTRACTION_PROGRESS, r.to_summary());
                            }
                        });
                    }
                },
            )
            .await;
            job_deadline_guard.abort();
            watch_stop.store(true, Ordering::Release);
            progress_watcher.abort();
            let _ = tokio::fs::remove_file(tmp_dir.join(".canvas_progress.json")).await;

            if storage_low_flag.load(Ordering::Acquire) {
                let _ = tokio::fs::remove_dir_all(&tmp_dir).await;
                fail_job(
                    app,
                    state,
                    &row,
                    kind,
                    "storage_low",
                    Some("storage low"),
                    1,
                )
                .await;
                return;
            }

            match canvas_out {
                Ok(CanvasChapterOutcome::Captured { pages, .. }) => {
                    let mut ordered: Vec<(f64, PathBuf)> = pages
                        .into_iter()
                        .map(|p| (p.absolute_top, p.file_path))
                        .collect();
                    if let Ok(url_manga_client) = state.url_manga_client() {
                        for (idx, (img_url, top)) in static_image_positions.into_iter().enumerate()
                        {
                            if let Ok(resp) = url_manga_client
                                .get(&img_url)
                                .header(reqwest::header::USER_AGENT, ROTATING_USER_AGENTS[0])
                                .header(reqwest::header::REFERER, parsed_url.as_str())
                                .timeout(Duration::from_secs(6))
                                .send()
                                .await
                                && resp.status().is_success()
                                && let Ok(bytes) = resp.bytes().await
                                && let Some((_, _, ext)) = validate_decoded_image_bytes(&bytes)
                            {
                                let p = tmp_dir.join(format!("mixed_img_{idx:03}.{ext}"));
                                if tokio::fs::write(&p, &bytes).await.is_ok() {
                                    ordered.push((top, p));
                                }
                            }
                        }
                    }
                    ordered.sort_by(|a, b| a.0.total_cmp(&b.0));
                    let files: Vec<PathBuf> = ordered.into_iter().map(|(_, p)| p).collect();
                    finalize_and_publish(app, state, &row, kind, &tmp_dir, &files, 1).await;
                }
                Ok(CanvasChapterOutcome::InterruptedBackgroundTimeout { .. }) => {
                    let _ = tokio::fs::remove_dir_all(&tmp_dir).await;
                    mark_interrupted(app, state, &row, kind, "background_pause_timeout", 1).await;
                }
                Err(_) if job_cancel.is_cancelled() => {
                    let _ = tokio::fs::remove_dir_all(&tmp_dir).await;
                    if job_timed_out.load(Ordering::Acquire) && !cancel.is_cancelled() {
                        fail_job(
                            app,
                            state,
                            &row,
                            kind,
                            "timeout",
                            Some("timed out (24s)"),
                            1,
                        )
                        .await;
                    } else {
                        finish_and_cleanup(state, job_id, ExtractionJobState::Cancelled).await;
                    }
                }
                Err(_) => {
                    let _ = tokio::fs::remove_dir_all(&tmp_dir).await;
                    fail_job(app, state, &row, kind, "canvas_failed", None, 1).await;
                }
                _ => {
                    let _ = tokio::fs::remove_dir_all(&tmp_dir).await;
                    mark_webview_only(app, state, &row).await;
                }
            }
        }
        Err(PipelineError::Cancelled) => {
            job_deadline_guard.abort();
            let _ = tokio::fs::remove_dir_all(&tmp_dir).await;
            if job_timed_out.load(Ordering::Acquire) && !cancel.is_cancelled() {
                fail_job(
                    app,
                    state,
                    &row,
                    kind,
                    "timeout",
                    Some("timed out (24s)"),
                    0,
                )
                .await;
            } else {
                finish_and_cleanup(state, job_id, ExtractionJobState::Cancelled).await;
            }
        }
        Err(err) => {
            job_deadline_guard.abort();
            let _ = tokio::fs::remove_dir_all(&tmp_dir).await;
            let code = match err {
                PipelineError::LoginRequired => "login_required",
                PipelineError::PaidContent => "paid_content",
                PipelineError::RegionRestricted => "region_restricted",
                PipelineError::SeriesOverviewPage => "series_overview",
                _ => "extraction_failed",
            };
            fail_job(app, state, &row, kind, code, None, 0).await;
        }
        _ => {
            job_deadline_guard.abort();
            let _ = tokio::fs::remove_dir_all(&tmp_dir).await;
            mark_webview_only(app, state, &row).await;
        }
    }
}

async fn stage_validated_chapter_pages(
    publish_stage: &Path,
    files: &[PathBuf],
) -> Result<u32, &'static str> {
    let _ = tokio::fs::remove_dir_all(publish_stage).await;
    if tokio::fs::create_dir_all(publish_stage).await.is_err() {
        return Err("io_error");
    }
    let mut valid_count = 0u32;
    for (idx, path) in files.iter().enumerate() {
        let Ok(bytes) = tokio::fs::read(path).await else {
            return Err("corrupt_page");
        };
        let Some((_, _, ext)) = validate_decoded_image_bytes(&bytes) else {
            return Err("corrupt_page");
        };
        let dest_file = publish_stage.join(format!("{:03}.{ext}", idx + 1));
        if tokio::fs::rename(path, &dest_file).await.is_err()
            && tokio::fs::write(&dest_file, &bytes).await.is_err()
        {
            return Err("io_error");
        }
        valid_count += 1;
    }
    Ok(valid_count)
}

async fn record_published_extraction_job(
    app: &AppHandle,
    state: &Arc<AppState>,
    row: &crate::repo::extraction_jobs::ExtractionJobRow,
    kind: ExtractionJobKind,
    chapter_slug: &str,
    published_count: u32,
    is_canvas: i64,
) {
    let _ = state
        .db
        .set_chapter_local_dir(row.manga_id, &row.chapter_url, chapter_slug)
        .await;
    let _ = state
        .db
        .update_chapter_download_state(
            row.manga_id,
            &row.chapter_url,
            "done",
            i64::from(published_count),
            None,
        )
        .await;
    let _ = state
        .db
        .update_extraction_job_progress(
            &row.job_id,
            is_canvas,
            published_count,
            Some(published_count),
            None,
        )
        .await;
    let _ = state
        .db
        .update_extraction_job_state(&row.job_id, ExtractionJobState::Ready, None, None)
        .await;
    finish_and_cleanup(state, &row.job_id, ExtractionJobState::Ready).await;

    let latest_row = state
        .db
        .get_extraction_job(&row.job_id)
        .await
        .ok()
        .flatten();
    let effective_kind = latest_row
        .as_ref()
        .map_or(kind, |r| ExtractionJobKind::from_db_str(&r.kind));
    if effective_kind == ExtractionJobKind::Prefetch {
        notify_prefetch_terminal(
            app,
            state,
            row.manga_id,
            &row.chapter_key,
            ExtractionJobState::Ready,
        )
        .await;
    }

    if let Some(done_row) = latest_row {
        let _ = app.emit(EVENT_EXTRACTION_DONE, done_row.to_summary());
    }
}

async fn finalize_and_publish(
    app: &AppHandle,
    state: &Arc<AppState>,
    row: &crate::repo::extraction_jobs::ExtractionJobRow,
    kind: ExtractionJobKind,
    tmp_dir: &Path,
    files: &[PathBuf],
    is_canvas: i64,
) {
    if !check_free_storage_ok(app) {
        let _ = tokio::fs::remove_dir_all(tmp_dir).await;
        fail_job(
            app,
            state,
            row,
            kind,
            "storage_low",
            Some("storage low"),
            is_canvas,
        )
        .await;
        return;
    }
    if files.is_empty() {
        let _ = tokio::fs::remove_dir_all(tmp_dir).await;
        fail_job(app, state, row, kind, "empty_chapter", None, is_canvas).await;
        return;
    }

    let publish_stage = tmp_dir.join("publish_ready");
    let valid_count = match stage_validated_chapter_pages(&publish_stage, files).await {
        Ok(count) => count,
        Err(err_code) => {
            let _ = tokio::fs::remove_dir_all(tmp_dir).await;
            fail_job(app, state, row, kind, err_code, None, is_canvas).await;
            return;
        }
    };

    let manga = state.db.get_manga_by_id(row.manga_id).await.ok().flatten();
    let existing_dir = manga
        .as_ref()
        .and_then(|m| m.local_dir.as_deref())
        .map(str::trim)
        .filter(|s| !s.is_empty());
    let series_folder = existing_dir.map_or_else(|| format!("m_{}", row.manga_id), str::to_owned);
    if existing_dir.is_none() {
        let _ = state
            .db
            .set_manga_local_dir(row.manga_id, &series_folder)
            .await;
    }
    let chapter_slug = row.chapter_key.split_once(':').map_or_else(
        || derive_chapter_dir_slug(&row.chapter_url, None),
        |(_, slug)| slug.to_owned(),
    );
    let final_dir = chapter_target_dir(
        &state.data_dir,
        row.manga_id,
        Some(&series_folder),
        &chapter_slug,
    );
    if let Some(parent) = final_dir.parent() {
        let _ = tokio::fs::create_dir_all(parent).await;
    }
    let existing_pages = mangacore::url_manga::download::list_chapter_pages(&final_dir).len();
    let published_count = if existing_pages >= 1 {
        u32::try_from(existing_pages).unwrap_or(valid_count)
    } else {
        if final_dir.exists() {
            let _ = tokio::fs::remove_dir_all(&final_dir).await;
        }
        if tokio::fs::rename(&publish_stage, &final_dir).await.is_err() {
            let _ = tokio::fs::remove_dir_all(tmp_dir).await;
            fail_job(
                app,
                state,
                row,
                kind,
                "atomic_rename_failed",
                None,
                is_canvas,
            )
            .await;
            return;
        }
        valid_count
    };
    let _ = tokio::fs::remove_dir_all(tmp_dir).await;
    record_published_extraction_job(
        app,
        state,
        row,
        kind,
        &chapter_slug,
        published_count,
        is_canvas,
    )
    .await;
}

async fn mark_webview_only(
    app: &AppHandle,
    state: &Arc<AppState>,
    row: &crate::repo::extraction_jobs::ExtractionJobRow,
) {
    let _ = state
        .db
        .update_extraction_job_state(
            &row.job_id,
            ExtractionJobState::WebviewOnly,
            None,
            Some("WebView, no offline"),
        )
        .await;
    finish_and_cleanup(state, &row.job_id, ExtractionJobState::WebviewOnly).await;
    if ExtractionJobKind::from_db_str(&row.kind) == ExtractionJobKind::Prefetch {
        notify_prefetch_terminal(
            app,
            state,
            row.manga_id,
            &row.chapter_key,
            ExtractionJobState::WebviewOnly,
        )
        .await;
    }
    if let Ok(Some(done_row)) = state.db.get_extraction_job(&row.job_id).await {
        let _ = app.emit(EVENT_EXTRACTION_DONE, done_row.to_summary());
    }
}

async fn mark_interrupted(
    app: &AppHandle,
    state: &Arc<AppState>,
    row: &crate::repo::extraction_jobs::ExtractionJobRow,
    kind: ExtractionJobKind,
    error_code: &str,
    can_open_webview: i64,
) {
    let _ = state
        .db
        .update_extraction_job_state(
            &row.job_id,
            ExtractionJobState::Interrupted,
            Some(error_code),
            Some("Interrupted, tap to retry"),
        )
        .await;
    finish_and_cleanup(state, &row.job_id, ExtractionJobState::Interrupted).await;
    if kind == ExtractionJobKind::Explicit {
        let manga = state.db.get_manga_by_id(row.manga_id).await.ok().flatten();
        let cover = manga.as_ref().and_then(|m| m.cover_url.as_deref());
        let manga_url = manga.as_ref().map_or("", |m| m.url.as_str());
        let _ = state
            .db
            .upsert_chapter_extraction_notification(&ChapterExtractionNotification {
                manga_id: row.manga_id,
                manga_title: &row.manga_title,
                cover_url: cover,
                manga_url,
                chapter_key: &row.chapter_key,
                chapter_name: &row.chapter_name,
                chapter_url: &row.chapter_url,
                status: "interrupted",
                error_code: Some(error_code),
                can_open_webview,
            })
            .await;
        let _ = app.emit("notifications://updated", 1usize);
    }
    if let Ok(Some(failed_row)) = state.db.get_extraction_job(&row.job_id).await {
        let _ = app.emit(EVENT_EXTRACTION_FAILED, failed_row.to_summary());
    }
}

async fn fail_job(
    app: &AppHandle,
    state: &Arc<AppState>,
    row: &crate::repo::extraction_jobs::ExtractionJobRow,
    kind: ExtractionJobKind,
    error_code: &str,
    status_detail: Option<&str>,
    can_open_webview: i64,
) {
    let _ = state
        .db
        .update_extraction_job_state(
            &row.job_id,
            ExtractionJobState::Failed,
            Some(error_code),
            status_detail,
        )
        .await;
    finish_and_cleanup(state, &row.job_id, ExtractionJobState::Failed).await;
    if kind == ExtractionJobKind::Explicit {
        let manga = state.db.get_manga_by_id(row.manga_id).await.ok().flatten();
        let cover = manga.as_ref().and_then(|m| m.cover_url.as_deref());
        let manga_url = manga.as_ref().map_or("", |m| m.url.as_str());
        let _ = state
            .db
            .upsert_chapter_extraction_notification(&ChapterExtractionNotification {
                manga_id: row.manga_id,
                manga_title: &row.manga_title,
                cover_url: cover,
                manga_url,
                chapter_key: &row.chapter_key,
                chapter_name: &row.chapter_name,
                chapter_url: &row.chapter_url,
                status: "failed",
                error_code: Some(error_code),
                can_open_webview,
            })
            .await;
        let _ = app.emit("notifications://updated", 1usize);
    }
    if kind == ExtractionJobKind::Prefetch {
        notify_prefetch_terminal(
            app,
            state,
            row.manga_id,
            &row.chapter_key,
            ExtractionJobState::Failed,
        )
        .await;
    }
    if let Ok(Some(failed_row)) = state.db.get_extraction_job(&row.job_id).await {
        let _ = app.emit(EVENT_EXTRACTION_FAILED, failed_row.to_summary());
    }
}

async fn finish_and_cleanup(state: &Arc<AppState>, job_id: &str, terminal: ExtractionJobState) {
    {
        let mut planner = state.extraction_jobs.planner.lock().await;
        planner.finish_job(job_id, terminal);
    }
    state
        .extraction_jobs
        .cancel_tokens
        .lock()
        .await
        .remove(job_id);
}
