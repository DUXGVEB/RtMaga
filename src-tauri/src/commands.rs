use std::path::PathBuf;
use std::sync::Arc;

use mangacore::{
    CatalogFilterQuery, DohConfig, DohTestResult, NetworkProviderInfo, ProxyEndpoint,
    ProxyTestResult, SiteFilterSchema, network_provider_catalog, test_doh_config,
};
use serde::Serialize;
use tauri::ipc::Channel;
use tauri::{AppHandle, Emitter, Manager, State};
use tauri_plugin_opener::OpenerExt;

use crate::android_env::{DeviceEnvInfo, NotificationPermissionInfo, OrientationLockReply};
use crate::app_release::{AppReleaseInfo, CURRENT_APP_VERSION, InstallUpdateOutcome};
use crate::cache::{CacheInfo, CacheMangaStats, CacheSourceStats};
use crate::error::AppError;
use crate::repo::bookmark::BookmarkSort;
use crate::repo::diagnostics::{
    DiagnosticLogEntry, NewDiagnosticLog, redact_sensitive, scrub_personal_paths,
};
use crate::repo::history::LastReadingDestination;
use crate::repo::manga::HideAction;
use crate::repo::session::CrashRecoverySession;
use crate::repo::sources::{SourcePlacement, VisibilityFilter, VisibilityPatch};
use crate::services::backup_service::{
    BackupExportResult, BackupImportMode, BackupImportReport, BackupPreviewView,
    BackupProgressEvent,
};
use crate::services::comics::{TachibkBackupPreview, TachibkImportReport, TachibkImportRequest};
use crate::services::layout_detect::LayoutDetectionResult;
use crate::services::library::{
    BookmarkItemView, CatalogPageView, HiddenMangaView, HistoryItemView, MangaView,
    NotificationItemView, StorageMangaItemView, StorageOverviewView, StorageSourceItemView,
};
use crate::services::reader::{ChapterView, SavedImageOutcome, SetCoverOutcome};
use crate::services::rtmaga_codec::BackupBlockSelection;
use crate::services::sources::{
    MultiSourceSearchResponse, SavedSourceView, SourceSearchStreamEvent,
};
use crate::services::updater::{CheckScope, UpdateSummary};
use crate::services::url_extension::{
    ExtensionHistoryItemView, ExtensionRefreshMode, ExtensionUrlPreview,
    ImportExtensionSourcesResult, SelectedExtensionSourceInput, SourceBarSubmitOutcome,
};
use crate::services::{
    app_release, backup_service, comics, layout_detect, library, reader, sources, updater,
    url_extension,
};
use crate::settings::{ReaderSettings, Settings, SettingsSection};
use crate::state::AppState;

pub(crate) fn generate_qr_svg(content: &str) -> Result<String, String> {
    let trimmed = content.trim();
    if trimmed.is_empty() {
        return Err("empty QR content".to_owned());
    }
    let code = qrcode::QrCode::with_error_correction_level(trimmed.as_bytes(), qrcode::EcLevel::M)
        .map_err(|e| format!("failed to generate QR code: {e}"))?;
    let n = code.width();
    let colors = code.to_colors();
    let mut d = String::with_capacity(n * n * 4);
    for r in 0..n {
        for c in 0..n {
            if colors[r * n + c] == qrcode::Color::Dark {
                use std::fmt::Write;
                let _ = write!(&mut d, "M{c} {r}h1v1h-1z");
            }
        }
    }
    Ok(format!(
        "<svg xmlns=\"http://www.w3.org/2000/svg\" viewBox=\"0 0 {n} {n}\" shape-rendering=\"crispEdges\" aria-hidden=\"true\"><path d=\"{d}\" fill=\"currentColor\"/></svg>"
    ))
}

#[tauri::command]
pub(crate) fn render_qr_svg(content: &str) -> String {
    generate_qr_svg(content).unwrap_or_default()
}

#[tauri::command]
pub(crate) async fn save_flexcard_image(
    app: tauri::AppHandle,
    png_base64: String,
    title: String,
) -> Result<SavedImageOutcome, AppError> {
    use base64::Engine as _;
    let raw_b64 = png_base64
        .trim()
        .strip_prefix("data:image/png;base64,")
        .unwrap_or(png_base64.trim());
    let bytes = base64::engine::general_purpose::STANDARD
        .decode(raw_b64)
        .map_err(|e| AppError::Internal {
            message: format!("invalid flexcard PNG base64: {e}"),
        })?;
    if bytes.len() < 8 || bytes.len() > 16 * 1024 * 1024 || &bytes[0..8] != b"\x89PNG\r\n\x1a\n" {
        return Err(AppError::Internal {
            message: "invalid flexcard PNG payload".to_owned(),
        });
    }
    let safe_slug: String = title
        .chars()
        .map(|c| if c.is_ascii_alphanumeric() { c } else { '_' })
        .take(40)
        .collect();
    let file_name = if safe_slug.trim_matches('_').is_empty() {
        format!("RtMaga_FlexCard_{}.png", crate::repo::now_unix_secs())
    } else {
        format!(
            "RtMaga_{}_{}.png",
            safe_slug.trim_matches('_'),
            crate::repo::now_unix_secs()
        )
    };
    let cache_dir = app.path().app_cache_dir().map_err(|e| AppError::Internal {
        message: format!("failed to resolve app cache dir: {e}"),
    })?;
    let _ = tokio::fs::create_dir_all(&cache_dir).await;
    let tmp_path = cache_dir.join(&file_name);
    tokio::fs::write(&tmp_path, &bytes)
        .await
        .map_err(|e| AppError::Internal {
            message: format!("failed to stage flexcard PNG: {e}"),
        })?;
    let outcome =
        crate::android_env::save_image_to_gallery(&app, &tmp_path, &file_name, "image/png");
    let _ = tokio::fs::remove_file(&tmp_path).await;
    let reply = outcome?;
    Ok(SavedImageOutcome {
        saved_path: reply.saved_path,
        file_name,
        bytes: u64::try_from(bytes.len()).unwrap_or(0),
    })
}

#[tauri::command]
pub(crate) async fn import_manga_from_url(
    app: tauri::AppHandle,
    state: State<'_, Arc<AppState>>,
    url: String,
) -> Result<crate::services::url_manga::ImportMangaResult, AppError> {
    crate::services::url_manga::import_manga_from_url(&app, &state, &url).await
}

#[tauri::command]
pub(crate) async fn cancel_manga_download(
    app: tauri::AppHandle,
    state: State<'_, Arc<AppState>>,
    manga_id: i64,
) -> Result<(), AppError> {
    crate::services::url_manga::cancel_manga_download(&app, &state, manga_id).await
}

#[tauri::command]
pub(crate) async fn retry_chapter_download(
    app: tauri::AppHandle,
    state: State<'_, Arc<AppState>>,
    manga_id: i64,
    chapter_url: String,
) -> Result<MangaView, AppError> {
    crate::services::url_manga::retry_chapter_download(&app, &state, manga_id, &chapter_url).await
}

#[tauri::command]
pub(crate) async fn get_offline_chapter(
    app: tauri::AppHandle,
    state: State<'_, Arc<AppState>>,
    manga_id: i64,
    chapter_url: String,
    cache_only: Option<bool>,
    request_seq: Option<u64>,
) -> Result<ChapterView, AppError> {
    let load_policy = if cache_only.unwrap_or(false) {
        crate::services::url_manga::ChapterLoadPolicy::CacheOnly
    } else {
        crate::services::url_manga::ChapterLoadPolicy::CacheOrFetch
    };
    reader::get_offline_chapter(
        &app,
        &state,
        manga_id,
        &chapter_url,
        load_policy,
        request_seq,
    )
    .await
}

#[tauri::command]
pub(crate) async fn find_library_manga_by_url(
    state: State<'_, Arc<AppState>>,
    url: String,
) -> Result<Option<MangaView>, AppError> {
    library::find_library_manga_by_url(&state, &url).await
}

#[tauri::command]
pub(crate) async fn get_manga(
    app: AppHandle,
    state: State<'_, Arc<AppState>>,
    id: i64,
) -> Result<MangaView, AppError> {
    if let Ok(Some(row)) = state.db.get_manga_by_id(id).await {
        let _ = crate::services::cover_engine::enqueue_for_series(app, &state, &row);
    }
    library::get_manga(&state, id).await
}

#[tauri::command]
pub(crate) async fn open_manual_verification(
    state: State<'_, Arc<AppState>>,
    url: String,
) -> Result<(), AppError> {
    sources::open_manual_verification(&state, &url).await
}

#[tauri::command]
pub(crate) async fn save_progress(
    state: State<'_, Arc<AppState>>,
    manga_id: i64,
    chapter_url: String,
    chapter_name: String,
    scroll_ratio: f64,
    page_index: Option<i64>,
) -> Result<(), AppError> {
    library::save_progress(
        &state,
        manga_id,
        &chapter_url,
        &chapter_name,
        scroll_ratio,
        page_index.unwrap_or(0),
    )
    .await
}

#[tauri::command]
pub(crate) async fn get_last_reading_destination(
    state: State<'_, Arc<AppState>>,
) -> Result<Option<LastReadingDestination>, AppError> {
    library::get_last_reading_destination(&state).await
}

#[tauri::command]
pub(crate) async fn toggle_bookmark(
    state: State<'_, Arc<AppState>>,
    manga_id: i64,
) -> Result<bool, AppError> {
    library::toggle_bookmark(&state, manga_id).await
}

#[tauri::command]
pub(crate) async fn list_bookmarks(
    state: State<'_, Arc<AppState>>,
    sort: Option<BookmarkSort>,
) -> Result<Vec<BookmarkItemView>, AppError> {
    library::list_bookmarks(&state, sort.unwrap_or_default()).await
}

#[tauri::command]
pub(crate) async fn set_manga_reader_settings(
    state: State<'_, Arc<AppState>>,
    manga_id: i64,
    reader_settings: Option<ReaderSettings>,
) -> Result<Option<ReaderSettings>, AppError> {
    library::set_manga_reader_settings(&state, manga_id, reader_settings).await
}

#[tauri::command]
pub(crate) async fn read_clipboard_text(app: AppHandle) -> Result<Option<String>, AppError> {
    tokio::task::spawn_blocking(move || crate::android_env::read_clipboard_text(&app))
        .await
        .map_err(|e| AppError::Internal {
            message: format!("clipboard task failed: {e}"),
        })?
}

#[tauri::command]
pub(crate) async fn share_text(
    app: AppHandle,
    title: String,
    text: String,
) -> Result<(), AppError> {
    let trimmed = text.trim().to_owned();
    if trimmed.is_empty() {
        return Err(AppError::Internal {
            message: "share text must not be empty".to_owned(),
        });
    }
    let clean_title = title.trim().to_owned();
    tokio::task::spawn_blocking(move || {
        crate::android_env::share_text_android(&app, &clean_title, &trimmed)
    })
    .await
    .map_err(|e| AppError::Internal {
        message: format!("share task failed: {e}"),
    })?
}

#[tauri::command]
pub(crate) async fn open_external_url(app: AppHandle, url: String) -> Result<(), AppError> {
    let normalized = mangacore::normalize_url(&url).map_err(AppError::from)?;
    mangacore::http::validate_public_http_url(&normalized).map_err(AppError::from)?;

    if crate::android_env::open_external_url_android(&app, normalized.as_str()).is_ok() {
        return Ok(());
    }

    app.opener()
        .open_url(normalized.as_str(), None::<&str>)
        .map_err(|e| AppError::Internal {
            message: format!("failed to open external URL: {e}"),
        })
}

#[tauri::command]
pub(crate) async fn mark_manga_detected_webtoon(
    state: State<'_, Arc<AppState>>,
    manga_id: i64,
) -> Result<(), AppError> {
    library::mark_manga_detected_webtoon(&state, manga_id).await
}

#[tauri::command]
pub(crate) async fn list_notifications(
    state: State<'_, Arc<AppState>>,
) -> Result<Vec<NotificationItemView>, AppError> {
    library::list_notifications(&state).await
}

#[tauri::command]
pub(crate) async fn mark_notification_read(
    state: State<'_, Arc<AppState>>,
    id: i64,
) -> Result<(), AppError> {
    library::mark_notification_read(&state, id).await
}

#[tauri::command]
pub(crate) async fn mark_all_notifications_read(
    state: State<'_, Arc<AppState>>,
) -> Result<(), AppError> {
    library::mark_all_notifications_read(&state).await
}

#[tauri::command]
pub(crate) async fn delete_notification(
    state: State<'_, Arc<AppState>>,
    id: i64,
) -> Result<(), AppError> {
    library::delete_notification(&state, id).await
}

#[tauri::command]
pub(crate) async fn clear_notifications(state: State<'_, Arc<AppState>>) -> Result<(), AppError> {
    library::clear_notifications(&state).await
}

#[tauri::command]
pub(crate) async fn mark_read(
    state: State<'_, Arc<AppState>>,
    manga_id: i64,
    chapter_url: String,
) -> Result<(), AppError> {
    library::mark_read(&state, manga_id, &chapter_url).await
}

#[tauri::command]
pub(crate) async fn list_history(
    state: State<'_, Arc<AppState>>,
) -> Result<Vec<HistoryItemView>, AppError> {
    library::list_history(&state).await
}

#[tauri::command]
pub(crate) async fn remove_history(
    state: State<'_, Arc<AppState>>,
    manga_id: i64,
) -> Result<(), AppError> {
    library::remove_history(&state, manga_id).await
}

#[tauri::command]
pub(crate) async fn clear_history(state: State<'_, Arc<AppState>>) -> Result<(), AppError> {
    library::clear_history(&state).await
}

#[tauri::command]
pub(crate) async fn check_updates_now(
    app: AppHandle,
    state: State<'_, Arc<AppState>>,
) -> Result<UpdateSummary, AppError> {
    updater::run_update_check(&app, &state, CheckScope::ManualNow).await
}

#[tauri::command]
#[expect(
    clippy::needless_pass_by_value,
    reason = "tauri::command macro passes AppHandle and State by value for sync commands"
)]
pub(crate) fn cancel_update_check(app: AppHandle, state: State<'_, Arc<AppState>>) -> u64 {
    updater::cancel_update_check(&app, &state)
}

#[tauri::command]
pub(crate) async fn get_settings(state: State<'_, Arc<AppState>>) -> Result<Settings, AppError> {
    Ok(state.current_settings().await)
}

#[tauri::command]
pub(crate) async fn set_settings(
    app: AppHandle,
    state: State<'_, Arc<AppState>>,
    settings: Settings,
) -> Result<Settings, AppError> {
    let saved = state.db.save_settings(&settings).await?;
    apply_settings_side_effects(&app, &state, saved).await
}

async fn apply_settings_side_effects(
    app: &AppHandle,
    state: &Arc<AppState>,
    saved: Settings,
) -> Result<Settings, AppError> {
    let (
        schedule_changed,
        doh_changed,
        proxy_changed,
        conn_changed,
        speed_changed,
        battery_mode_changed,
        turned_battery_saver_on,
    ) = {
        let mut guard = state.settings.write().await;
        let sched = guard.updates.enabled != saved.updates.enabled
            || guard.updates.interval_hours != saved.updates.interval_hours
            || guard.updates.background_network != saved.updates.background_network
            || guard.is_battery_saver_active() != saved.is_battery_saver_active();
        let doh = guard.doh != saved.doh;
        let prox = guard.proxy != saved.proxy;
        let conn = guard.effective_max_conn_per_host() != saved.effective_max_conn_per_host();
        let speed = guard.effective_speed_limit_kbps() != saved.effective_speed_limit_kbps();
        let batt_changed = guard.accessibility.battery_saver != saved.accessibility.battery_saver;
        let batt_turned_on = !guard.is_battery_saver_active() && saved.is_battery_saver_active();
        *guard = saved.clone();
        (sched, doh, prox, conn, speed, batt_changed, batt_turned_on)
    };
    if doh_changed {
        state.registry.http().set_doh_config(saved.doh.clone());
    }
    if proxy_changed {
        state.registry.http().set_proxy_config(saved.proxy.clone());
    }
    if doh_changed || proxy_changed {
        state.rebuild_url_manga_client(&saved.doh, &saved.proxy);
        crate::image_proxy::clear_all_retry_caches();
    }
    if conn_changed {
        state
            .registry
            .http()
            .set_max_conn_per_host(usize::from(saved.effective_max_conn_per_host()));
    }
    if speed_changed {
        state
            .registry
            .http()
            .set_speed_limit_kbps(saved.effective_speed_limit_kbps());
    }
    if battery_mode_changed {
        let fps = saved.accessibility.battery_saver.target_fps();
        let app_fps = app.clone();
        let _ = tokio::task::spawn_blocking(move || {
            let _ = crate::android_env::set_app_frame_rate_cap(&app_fps, fps);
        })
        .await;
    }
    if turned_battery_saver_on {
        let app_ai = app.clone();
        tokio::task::spawn_blocking(move || {
            crate::android_ai::release_ai_resources(&app_ai);
        });
    }
    let _ = app.emit("settings://changed", &saved);
    state
        .max_cache_mb
        .store(saved.cache.max_mb, std::sync::atomic::Ordering::Relaxed);
    let images_for_evict = state.images.clone();
    let max_mb = saved.cache.max_mb;
    tokio::spawn(async move {
        images_for_evict.evict_if_needed(max_mb).await;
    });
    if schedule_changed {
        updater::restart_background_loop(app.clone(), Arc::clone(state)).await;
        let payload = crate::android_env::UpdateSchedulePayload {
            enabled: saved.updates.enabled,
            interval_hours: saved.updates.interval_hours,
            wifi_only: saved.updates.background_network
                == crate::settings::BackgroundNetworkPolicy::WifiOnly,
            battery_saver: saved.is_battery_saver_active(),
            data_dir: state.data_dir.to_string_lossy().into_owned(),
        };
        let app_sched = app.clone();
        tokio::task::spawn_blocking(move || {
            let _ = crate::android_env::sync_background_update_schedule(&app_sched, &payload);
        });
    }
    Ok(saved)
}

#[tauri::command]
pub(crate) async fn reset_settings_section(
    app: AppHandle,
    state: State<'_, Arc<AppState>>,
    section: SettingsSection,
) -> Result<Settings, AppError> {
    let mut current = state.current_settings().await;
    current.reset_section(section);
    if section == SettingsSection::Appearance {
        crate::services::background::clear_background_files(&state.data_dir);
    }
    let saved = state.db.save_settings(&current).await?;
    apply_settings_side_effects(&app, &state, saved).await
}

#[tauri::command]
pub(crate) async fn reset_all_settings(
    app: AppHandle,
    state: State<'_, Arc<AppState>>,
) -> Result<Settings, AppError> {
    crate::services::background::clear_background_files(&state.data_dir);
    let saved = state.db.save_settings(&Settings::default()).await?;
    apply_settings_side_effects(&app, &state, saved).await
}

#[tauri::command]
pub(crate) async fn set_manga_hidden(
    state: State<'_, Arc<AppState>>,
    manga_id: i64,
    action: HideAction,
) -> Result<bool, AppError> {
    library::set_manga_hidden(&state, manga_id, action).await
}

#[tauri::command]
pub(crate) async fn list_hidden_manga(
    state: State<'_, Arc<AppState>>,
) -> Result<Vec<HiddenMangaView>, AppError> {
    library::list_hidden_manga(&state).await
}

#[tauri::command]
pub(crate) async fn delete_manga_permanently(
    app: AppHandle,
    state: State<'_, Arc<AppState>>,
    manga_id: i64,
) -> Result<(), AppError> {
    crate::services::extraction_jobs::cancel_prefetch_jobs_for_manga(&app, &state, manga_id).await;
    library::delete_manga_permanently(&state, manga_id).await
}

#[tauri::command]
pub(crate) async fn storage_overview(
    state: State<'_, Arc<AppState>>,
) -> Result<StorageOverviewView, AppError> {
    library::storage_overview(&state).await
}

#[tauri::command]
pub(crate) async fn list_storage_manga(
    state: State<'_, Arc<AppState>>,
) -> Result<Vec<StorageMangaItemView>, AppError> {
    library::list_storage_manga(&state).await
}

#[tauri::command]
pub(crate) async fn list_storage_sources(
    state: State<'_, Arc<AppState>>,
) -> Result<Vec<StorageSourceItemView>, AppError> {
    library::list_storage_sources(&state).await
}

#[tauri::command]
pub(crate) async fn clear_all_library_manga(
    app: AppHandle,
    state: State<'_, Arc<AppState>>,
) -> Result<StorageOverviewView, AppError> {
    library::clear_all_library_manga(&app, &state).await
}

#[tauri::command]
pub(crate) async fn clear_all_saved_sources(
    state: State<'_, Arc<AppState>>,
) -> Result<StorageOverviewView, AppError> {
    library::clear_all_saved_sources(&state).await
}

#[tauri::command]
#[expect(
    clippy::fn_params_excessive_bools,
    reason = "IPC command toggles Android FLAG_KEEP_SCREEN_ON with owned AppHandle"
)]
pub(crate) async fn set_keep_screen_on(app: AppHandle, enabled: bool) -> Result<(), AppError> {
    tokio::task::spawn_blocking(move || crate::android_env::set_keep_screen_on(&app, enabled))
        .await
        .map_err(|e| AppError::Internal {
            message: format!("set_keep_screen_on worker failed: {e}"),
        })?
}

#[tauri::command]
pub(crate) async fn get_background_permissions_status(
    app: AppHandle,
) -> Result<crate::android_env::BackgroundPermissionsStatus, AppError> {
    tokio::task::spawn_blocking(move || crate::android_env::check_background_permissions(&app))
        .await
        .map_err(|e| AppError::Internal {
            message: format!("check_background_permissions worker failed: {e}"),
        })?
}

#[tauri::command]
pub(crate) async fn open_battery_optimization_settings(app: AppHandle) -> Result<bool, AppError> {
    tokio::task::spawn_blocking(move || {
        crate::android_env::request_ignore_battery_optimizations(&app)
    })
    .await
    .map_err(|e| AppError::Internal {
        message: format!("open_battery_optimization_settings worker failed: {e}"),
    })?
}

#[tauri::command]
pub(crate) async fn set_app_frame_rate_cap(
    app: AppHandle,
    target_fps: u32,
) -> Result<(), AppError> {
    tokio::task::spawn_blocking(move || {
        crate::android_env::set_app_frame_rate_cap(&app, target_fps)
    })
    .await
    .map_err(|e| AppError::Internal {
        message: format!("set_app_frame_rate_cap worker failed: {e}"),
    })?
}

#[tauri::command]
pub(crate) async fn get_android_power_save_mode(app: AppHandle) -> Result<bool, AppError> {
    tokio::task::spawn_blocking(move || crate::android_env::get_android_power_save_mode(&app))
        .await
        .map_err(|e| AppError::Internal {
            message: format!("get_android_power_save_mode worker failed: {e}"),
        })?
}

#[tauri::command]
pub(crate) async fn sync_background_update_schedule(
    app: AppHandle,
    state: State<'_, Arc<AppState>>,
) -> Result<(), AppError> {
    let saved = state.current_settings().await;
    let payload = crate::android_env::UpdateSchedulePayload {
        enabled: saved.updates.enabled,
        interval_hours: saved.updates.interval_hours,
        wifi_only: saved.updates.background_network
            == crate::settings::BackgroundNetworkPolicy::WifiOnly,
        battery_saver: saved.is_battery_saver_active(),
        data_dir: state.data_dir.to_string_lossy().into_owned(),
    };
    tokio::task::spawn_blocking(move || {
        crate::android_env::sync_background_update_schedule(&app, &payload)
    })
    .await
    .map_err(|e| AppError::Internal {
        message: format!("sync_background_update_schedule worker failed: {e}"),
    })?
}

#[tauri::command]
pub(crate) async fn upsert_reader_session(
    state: State<'_, Arc<AppState>>,
    manga_id: i64,
    chapter_url: String,
    chapter_name: String,
    scroll_ratio: f64,
    page_index: i64,
    reading_mode: String,
) -> Result<(), AppError> {
    state
        .db
        .upsert_reader_session(
            manga_id,
            &chapter_url,
            &chapter_name,
            scroll_ratio,
            page_index,
            &reading_mode,
        )
        .await
}

#[tauri::command]
pub(crate) async fn clear_reader_session(state: State<'_, Arc<AppState>>) -> Result<(), AppError> {
    state.db.clear_reader_session().await
}

#[tauri::command]
pub(crate) async fn get_crash_recovery_session(
    state: State<'_, Arc<AppState>>,
) -> Result<Option<CrashRecoverySession>, AppError> {
    state.db.get_crash_recovery_session().await
}

#[tauri::command]
pub(crate) async fn log_client_error(
    state: State<'_, Arc<AppState>>,
    entry: NewDiagnosticLog,
) -> Result<i64, AppError> {
    state.db.record_diagnostic_log(&entry).await
}

#[tauri::command]
pub(crate) async fn list_diagnostic_logs(
    state: State<'_, Arc<AppState>>,
    limit: Option<i64>,
) -> Result<Vec<DiagnosticLogEntry>, AppError> {
    let mut rows = state.db.list_diagnostic_logs(limit.unwrap_or(100)).await?;
    for row in &mut rows {
        row.failed_url = None;
        row.resolved_url = None;
        row.chapter_url = None;
        row.adapter = None;
        row.parsing_stage = None;
        row.api_error = None;
        row.stack_trace = None;
        row.message = mangacore::redact_error_for_log(&row.message);
        row.detail = None;
    }
    Ok(rows)
}

#[tauri::command]
pub(crate) async fn clear_diagnostic_logs(state: State<'_, Arc<AppState>>) -> Result<(), AppError> {
    state.db.clear_diagnostic_logs().await
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct SavedDiagnosticFile {
    pub path: String,
    pub bytes: u64,
    pub log_count: usize,
}

async fn build_diagnostic_export_json(
    app: &AppHandle,
    state: &AppState,
) -> Result<(String, usize), AppError> {
    let settings = state.current_settings().await;
    let logs = state.db.list_diagnostic_logs(100).await?;
    let log_count = logs.len();
    let cache = state.images.info().await.ok();
    let env = crate::android_env::get_device_env(app).ok();

    let payload = serde_json::json!({
        "app": "RtMaga",
        "version": CURRENT_APP_VERSION,
        "exportedAtUnix": crate::repo::now_unix_secs(),
        "platform": "android",
        "device": env.map(|e| serde_json::json!({
            "platform": e.platform,
            "sdkInt": e.sdk_int,
            "skin": e.skin,
            "orientation": e.orientation,
            "viewportDp": [e.viewport_width_dp, e.viewport_height_dp],
        })),
        "cache": cache,
        "settings": settings.redacted_for_diagnostics(),
        "logCount": log_count,
        "logs": logs,
    });

    let pretty = serde_json::to_string_pretty(&payload).map_err(|e| AppError::Internal {
        message: format!("failed to serialize diagnostic bundle: {e}"),
    })?;
    Ok((pretty, log_count))
}

#[tauri::command]
pub(crate) async fn export_diagnostic_logs(
    app: AppHandle,
    state: State<'_, Arc<AppState>>,
) -> Result<String, AppError> {
    let (json, _) = build_diagnostic_export_json(&app, &state).await?;
    Ok(json)
}

#[tauri::command]
pub(crate) async fn save_diagnostic_logs_file(
    app: AppHandle,
    state: State<'_, Arc<AppState>>,
) -> Result<SavedDiagnosticFile, AppError> {
    let (json, log_count) = build_diagnostic_export_json(&app, &state).await?;
    let ts = crate::repo::now_unix_secs();
    write_export_file(
        &app,
        &format!("rtmaga-diagnostics-{ts}.json"),
        &json,
        log_count,
    )
    .await
}

async fn write_export_file(
    app: &AppHandle,
    filename: &str,
    contents: &str,
    log_count: usize,
) -> Result<SavedDiagnosticFile, AppError> {
    let target_dir = app
        .path()
        .download_dir()
        .or_else(|_| app.path().document_dir())
        .or_else(|_| app.path().app_local_data_dir().map(|d| d.join("logs")))
        .map_err(|e| AppError::Internal {
            message: format!("failed to resolve export directory: {e}"),
        })?;

    tokio::fs::create_dir_all(&target_dir)
        .await
        .map_err(|e| AppError::Internal {
            message: format!(
                "failed to prepare export directory '{}': {e}",
                target_dir.display()
            ),
        })?;

    let dest_path = target_dir.join(filename);
    let tmp_path = target_dir.join(format!(".{filename}.tmp"));
    let data = contents.as_bytes();

    if let Err(err) = tokio::fs::write(&tmp_path, data).await {
        return Err(AppError::Internal {
            message: format!("failed to write export file: {err}"),
        });
    }
    if let Err(err) = tokio::fs::rename(&tmp_path, &dest_path).await {
        let _ = tokio::fs::remove_file(&tmp_path).await;
        return Err(AppError::Internal {
            message: format!(
                "failed to finalize export file '{}': {err}",
                dest_path.display()
            ),
        });
    }

    let final_path = tokio::fs::canonicalize(&dest_path)
        .await
        .unwrap_or(dest_path);
    let display_path = final_path
        .to_string_lossy()
        .trim_start_matches(r"\\?\")
        .to_owned();
    let bytes = u64::try_from(data.len()).unwrap_or(0);

    Ok(SavedDiagnosticFile {
        path: display_path,
        bytes,
        log_count,
    })
}

fn canonical_cache_source_key(raw: &str) -> String {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return "unknown".to_owned();
    }
    let stripped = trimmed
        .strip_prefix("generic:")
        .or_else(|| trimmed.strip_prefix("host:"))
        .unwrap_or(trimmed)
        .trim();
    if stripped.is_empty() {
        "unknown".to_owned()
    } else {
        stripped.to_ascii_lowercase()
    }
}

#[tauri::command]
pub(crate) async fn list_cache_by_source(
    state: State<'_, Arc<AppState>>,
) -> Result<Vec<CacheSourceStats>, AppError> {
    let mut by_site: std::collections::HashMap<String, (u64, u64)> =
        std::collections::HashMap::new();
    for row in state.images.list_by_source().await? {
        let key = canonical_cache_source_key(&row.site);
        let entry = by_site.entry(key).or_insert((0, 0));
        entry.0 = entry.0.saturating_add(row.bytes);
        entry.1 = entry.1.saturating_add(row.files);
    }
    for row in crate::services::url_manga::offline_storage_by_source(&state).await {
        let key = canonical_cache_source_key(&row.site);
        let entry = by_site.entry(key).or_insert((0, 0));
        entry.0 = entry.0.saturating_add(row.bytes);
        entry.1 = entry.1.saturating_add(row.files);
    }
    let mut out: Vec<CacheSourceStats> = by_site
        .into_iter()
        .map(|(site, (bytes, files))| CacheSourceStats { site, bytes, files })
        .collect();
    out.sort_by_key(|a| std::cmp::Reverse(a.bytes));
    Ok(out)
}

#[tauri::command]
pub(crate) async fn list_cache_by_manga(
    state: State<'_, Arc<AppState>>,
) -> Result<Vec<CacheMangaStats>, AppError> {
    let mut by_id: std::collections::HashMap<i64, CacheMangaStats> =
        std::collections::HashMap::new();
    for row in state.images.list_by_manga().await? {
        by_id.insert(row.manga_id, row);
    }
    for row in crate::services::url_manga::offline_storage_by_manga(&state).await {
        by_id
            .entry(row.manga_id)
            .and_modify(|e| {
                e.bytes = e.bytes.saturating_add(row.bytes);
                e.files = e.files.saturating_add(row.files);
            })
            .or_insert(row);
    }
    let mut out: Vec<CacheMangaStats> = by_id.into_values().collect();
    out.sort_by_key(|a| std::cmp::Reverse(a.bytes));
    Ok(out)
}

#[tauri::command]
pub(crate) async fn clear_cache_by_source(
    state: State<'_, Arc<AppState>>,
    site: String,
) -> Result<CacheInfo, AppError> {
    crate::services::url_manga::clear_offline_chapters_for_site(&state, &site).await?;
    let mut info = state.images.purge_user_cache_by_source(&site).await?;
    let (off_bytes, off_files) = crate::services::url_manga::offline_storage_totals(&state).await;
    info.bytes = info.bytes.saturating_add(off_bytes);
    info.files = info.files.saturating_add(off_files);
    Ok(info)
}

#[tauri::command]
pub(crate) async fn clear_cache_by_manga(
    state: State<'_, Arc<AppState>>,
    manga_id: i64,
) -> Result<CacheInfo, AppError> {
    crate::services::url_manga::clear_offline_chapters_for_manga(&state, manga_id).await?;
    let mut info = state.images.purge_user_cache_by_manga(manga_id).await?;
    let (off_bytes, off_files) = crate::services::url_manga::offline_storage_totals(&state).await;
    info.bytes = info.bytes.saturating_add(off_bytes);
    info.files = info.files.saturating_add(off_files);
    Ok(info)
}

#[tauri::command]
pub(crate) fn get_network_providers() -> Vec<NetworkProviderInfo> {
    network_provider_catalog()
}

#[tauri::command]
pub(crate) async fn test_doh_provider(config: DohConfig) -> Result<DohTestResult, AppError> {
    test_doh_config(&config).await.map_err(AppError::from)
}

#[tauri::command]
pub(crate) async fn get_device_env(app: AppHandle) -> Result<DeviceEnvInfo, AppError> {
    tokio::task::spawn_blocking(move || crate::android_env::get_device_env(&app))
        .await
        .map_err(|e| AppError::Internal {
            message: format!("get_device_env worker failed: {e}"),
        })?
}

#[tauri::command]
pub(crate) async fn set_orientation_lock(
    app: AppHandle,
    mode: String,
) -> Result<OrientationLockReply, AppError> {
    tokio::task::spawn_blocking(move || crate::android_env::set_orientation_lock(&app, &mode))
        .await
        .map_err(|e| AppError::Internal {
            message: format!("set_orientation_lock worker failed: {e}"),
        })?
}

#[tauri::command]
#[expect(
    clippy::fn_params_excessive_bools,
    reason = "IPC command toggles immersive fullscreen mode with owned AppHandle"
)]
pub(crate) async fn set_immersive(app: AppHandle, enabled: bool) -> Result<(), AppError> {
    tokio::task::spawn_blocking(move || crate::android_env::set_immersive(&app, enabled))
        .await
        .map_err(|e| AppError::Internal {
            message: format!("set_immersive worker failed: {e}"),
        })?
}

#[tauri::command]
pub(crate) async fn check_notification_permission(
    app: AppHandle,
) -> Result<NotificationPermissionInfo, AppError> {
    tokio::task::spawn_blocking(move || crate::android_env::check_notification_permission(&app))
        .await
        .map_err(|e| AppError::Internal {
            message: format!("check_notification_permission worker failed: {e}"),
        })?
}

#[tauri::command]
pub(crate) async fn request_notification_permission(
    app: AppHandle,
) -> Result<NotificationPermissionInfo, AppError> {
    tokio::task::spawn_blocking(move || crate::android_env::request_notification_permission(&app))
        .await
        .map_err(|e| AppError::Internal {
            message: format!("request_notification_permission worker failed: {e}"),
        })?
}

#[tauri::command]
pub(crate) async fn test_proxy(
    state: State<'_, Arc<AppState>>,
    endpoint: ProxyEndpoint,
    test_url: Option<String>,
) -> Result<ProxyTestResult, AppError> {
    state
        .registry
        .http()
        .test_proxy(&endpoint, test_url.as_deref())
        .await
        .map_err(AppError::from)
}

#[tauri::command]
pub(crate) fn get_app_version() -> &'static str {
    CURRENT_APP_VERSION
}

#[tauri::command]
pub(crate) async fn get_cached_app_release(
    state: State<'_, Arc<AppState>>,
) -> Result<Option<AppReleaseInfo>, AppError> {
    Ok(state.latest_release.read().await.clone())
}

#[tauri::command]
pub(crate) async fn check_app_release(
    app: AppHandle,
    state: State<'_, Arc<AppState>>,
) -> Result<AppReleaseInfo, AppError> {
    let info = app_release::check_latest_release(&state).await?;
    if info.update_available {
        let _ = app.emit("app://release-available", &info);
    }
    Ok(info)
}

#[tauri::command]
pub(crate) async fn open_release_url(app: AppHandle, url: String) -> Result<(), AppError> {
    if !app_release::is_allowed_release_url(&url) {
        return Err(AppError::InvalidUrl {
            message: "only official release links may be opened".to_owned(),
        });
    }
    app.opener()
        .open_url(url, None::<&str>)
        .map_err(|e| AppError::Internal {
            message: format!("failed to open release link: {e}"),
        })
}

#[tauri::command]
pub(crate) async fn download_and_install_update(
    app: AppHandle,
    state: State<'_, Arc<AppState>>,
) -> Result<InstallUpdateOutcome, AppError> {
    app_release::download_and_install_update(&app, &state).await
}

#[tauri::command]
pub(crate) async fn cache_info(state: State<'_, Arc<AppState>>) -> Result<CacheInfo, AppError> {
    let mut info = state.images.info().await?;
    let (off_bytes, off_files) = crate::services::url_manga::offline_storage_totals(&state).await;
    info.bytes = info.bytes.saturating_add(off_bytes);
    info.files = info.files.saturating_add(off_files);
    Ok(info)
}

#[tauri::command]
pub(crate) async fn purge_chapter_page_cache(
    state: State<'_, Arc<AppState>>,
    manga_id: i64,
    chapter_url: String,
) -> Result<CacheInfo, AppError> {
    crate::services::url_manga::clear_offline_chapter_for_manga(&state, manga_id, &chapter_url)
        .await?;
    state
        .images
        .clear_chapter_pages(manga_id, &chapter_url)
        .await
}

#[tauri::command]
pub(crate) async fn purge_manga_page_cache(
    app: AppHandle,
    state: State<'_, Arc<AppState>>,
    manga_id: i64,
) -> Result<CacheInfo, AppError> {
    crate::services::extraction_jobs::cancel_prefetch_jobs_for_manga(&app, &state, manga_id).await;
    crate::services::url_manga::clear_offline_chapters_for_manga(&state, manga_id).await?;
    state.images.clear_manga_pages(manga_id).await
}

#[tauri::command]
pub(crate) async fn purge_all_page_cache(
    state: State<'_, Arc<AppState>>,
) -> Result<CacheInfo, AppError> {
    crate::services::url_manga::clear_all_offline_chapters(&state).await?;
    let mut info = state.images.clear_all_chapter_pages().await?;
    let (off_bytes, off_files) = crate::services::url_manga::offline_storage_totals(&state).await;
    info.bytes = info.bytes.saturating_add(off_bytes);
    info.files = info.files.saturating_add(off_files);
    Ok(info)
}

#[tauri::command]
pub(crate) async fn clear_image_cache(
    state: State<'_, Arc<AppState>>,
) -> Result<CacheInfo, AppError> {
    crate::services::url_manga::clear_all_offline_chapters(&state).await?;
    let _ = sqlx::query("DELETE FROM structural_rule_cache")
        .execute(state.db.pool())
        .await;
    state.catalogs.invalidate_all();
    let mut info = state.images.purge_user_cache().await?;
    let (off_bytes, off_files) = crate::services::url_manga::offline_storage_totals(&state).await;
    info.bytes = info.bytes.saturating_add(off_bytes);
    info.files = info.files.saturating_add(off_files);
    Ok(info)
}

#[tauri::command]
pub(crate) async fn list_saved_sources(
    state: State<'_, Arc<AppState>>,
    filter: Option<VisibilityFilter>,
) -> Result<Vec<SavedSourceView>, AppError> {
    sources::list_saved_sources(&state, filter.unwrap_or_default()).await
}

#[tauri::command]
pub(crate) async fn add_saved_source(
    state: State<'_, Arc<AppState>>,
    url: String,
    display_name: Option<String>,
    placement: Option<SourcePlacement>,
) -> Result<SavedSourceView, AppError> {
    sources::add_saved_source(
        &state,
        &url,
        display_name.as_deref(),
        placement.unwrap_or_default(),
    )
    .await
}

#[tauri::command]
pub(crate) async fn update_saved_source(
    state: State<'_, Arc<AppState>>,
    id: i64,
    display_name: Option<String>,
    base_url: Option<String>,
    is_enabled: Option<bool>,
    visibility: Option<VisibilityPatch>,
) -> Result<SavedSourceView, AppError> {
    sources::update_saved_source(
        &state,
        id,
        display_name.as_deref(),
        base_url.as_deref(),
        is_enabled,
        visibility.unwrap_or_default(),
    )
    .await
}

#[tauri::command]
pub(crate) async fn delete_saved_source(
    state: State<'_, Arc<AppState>>,
    id: i64,
) -> Result<(), AppError> {
    sources::delete_saved_source(&state, id).await
}

#[tauri::command]
pub(crate) async fn browse_saved_source(
    state: State<'_, Arc<AppState>>,
    source_id: i64,
    query: Option<String>,
    filters: Option<CatalogFilterQuery>,
    page: Option<u32>,
    force_refresh: Option<bool>,
) -> Result<CatalogPageView, AppError> {
    sources::browse_saved_source(
        &state,
        source_id,
        query.as_deref(),
        filters,
        page.unwrap_or(1),
        force_refresh.unwrap_or(false),
    )
    .await
}

#[tauri::command]
pub(crate) async fn browse_catalog_url(
    state: State<'_, Arc<AppState>>,
    url: String,
    filters: Option<CatalogFilterQuery>,
    page: Option<u32>,
    force_refresh: Option<bool>,
) -> Result<CatalogPageView, AppError> {
    sources::browse_catalog_url(
        &state,
        &url,
        filters,
        page.unwrap_or(1),
        force_refresh.unwrap_or(false),
    )
    .await
}

#[tauri::command]
pub(crate) async fn get_web_filter_schema(
    state: State<'_, Arc<AppState>>,
    source_id: Option<i64>,
    url: Option<String>,
) -> Result<SiteFilterSchema, AppError> {
    sources::get_web_filter_schema(&state, source_id, url.as_deref()).await
}

#[tauri::command]
pub(crate) async fn search_saved_sources_stream(
    state: State<'_, Arc<AppState>>,
    query: String,
    filter: Option<VisibilityFilter>,
    on_event: Channel<SourceSearchStreamEvent>,
) -> Result<MultiSourceSearchResponse, AppError> {
    sources::search_across_sources_stream(&state, &query, filter.unwrap_or_default(), on_event)
        .await
}

#[tauri::command]
pub(crate) fn cancel_saved_sources_search(filter: Option<VisibilityFilter>) {
    sources::cancel_saved_sources_search(filter.unwrap_or_default());
}

#[tauri::command]
pub(crate) async fn begin_cbz_upload(
    state: State<'_, Arc<AppState>>,
    filename: String,
) -> Result<String, AppError> {
    comics::begin_comic_staging(&state.data_dir, &filename).await
}

#[tauri::command]
pub(crate) async fn append_cbz_chunk(
    state: State<'_, Arc<AppState>>,
    upload_id: String,
    chunk_base64: String,
) -> Result<(), AppError> {
    comics::append_comic_staging_chunk(&state.data_dir, &upload_id, &chunk_base64).await
}

#[tauri::command]
pub(crate) async fn finish_cbz_upload(
    state: State<'_, Arc<AppState>>,
    upload_ids: Vec<String>,
    target_manga_id: Option<i64>,
) -> Result<MangaView, AppError> {
    comics::finish_comic_staging_import(&state.data_dir, &state, &upload_ids, target_manga_id).await
}

#[tauri::command]
pub(crate) async fn preview_tachibk_upload(
    state: State<'_, Arc<AppState>>,
    upload_id: String,
) -> Result<TachibkBackupPreview, AppError> {
    comics::preview_tachibk_from_upload(&state.data_dir, &state, &upload_id).await
}

#[tauri::command]
pub(crate) async fn discard_tachibk_upload(
    state: State<'_, Arc<AppState>>,
    upload_id: String,
) -> Result<(), AppError> {
    comics::discard_tachibk_upload(&state.data_dir, &upload_id).await
}

#[tauri::command]
pub(crate) async fn import_tachibk_backup(
    state: State<'_, Arc<AppState>>,
    request: TachibkImportRequest,
) -> Result<TachibkImportReport, AppError> {
    comics::import_tachibk_backup(&state.data_dir, &state, &request).await
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
#[non_exhaustive]
pub(crate) enum FeedbackReportKind {
    Bug,
    Suggestion,
}

#[derive(Debug, Clone, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct FeedbackReportRequest {
    pub kind: FeedbackReportKind,
    pub title: String,
    pub description: String,
    pub attach_logs: bool,
    #[serde(default)]
    pub log_ids: Vec<i64>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct FormattedFeedbackReport {
    pub markdown: String,
    pub github_issue_url: String,
    pub url_truncated: bool,
    pub included_logs: usize,
}

async fn compose_feedback_report_inner(
    app: &AppHandle,
    state: &AppState,
    request: &FeedbackReportRequest,
) -> Result<FormattedFeedbackReport, AppError> {
    let clean_title = scrub_personal_paths(&redact_sensitive(request.title.trim()));
    if clean_title.is_empty() {
        return Err(AppError::InvalidUrl {
            message: "report title must not be empty".to_owned(),
        });
    }
    let clean_desc = scrub_personal_paths(&redact_sensitive(request.description.trim()));
    let logs = if request.attach_logs && !request.log_ids.is_empty() {
        state
            .db
            .list_diagnostic_logs_by_ids(&request.log_ids)
            .await?
    } else {
        Vec::new()
    };

    let env = crate::android_env::get_device_env(app).ok();
    let kind_label = match request.kind {
        FeedbackReportKind::Bug => "Bug Report",
        FeedbackReportKind::Suggestion => "Feature Suggestion",
    };
    let issue_prefix = match request.kind {
        FeedbackReportKind::Bug => "[Bug]",
        FeedbackReportKind::Suggestion => "[Feedback]",
    };
    let github_label = match request.kind {
        FeedbackReportKind::Bug => "bug",
        FeedbackReportKind::Suggestion => "enhancement",
    };

    let markdown =
        render_feedback_markdown(kind_label, &clean_title, &clean_desc, env.as_ref(), &logs);
    let issue_title = format!("{issue_prefix} {clean_title}");
    let safe_issue_body =
        render_short_issue_body(kind_label, &clean_desc, env.as_ref(), logs.len());
    let github_issue_url = build_github_issue_url(&issue_title, github_label, &safe_issue_body);
    let url_truncated = !logs.is_empty();

    Ok(FormattedFeedbackReport {
        markdown,
        github_issue_url,
        url_truncated,
        included_logs: logs.len(),
    })
}

fn render_feedback_markdown(
    kind_label: &str,
    title: &str,
    description: &str,
    env: Option<&DeviceEnvInfo>,
    logs: &[DiagnosticLogEntry],
) -> String {
    use std::fmt::Write as _;
    let mut out = String::with_capacity(1024);
    let _ = writeln!(out, "## [{kind_label}] {title}\n");
    let _ = writeln!(out, "### Description\n{description}\n");
    let _ = writeln!(out, "### Environment");
    let _ = writeln!(out, "- **App**: RtMaga v{CURRENT_APP_VERSION}");
    let _ = writeln!(out, "- **Platform**: android");
    if let Some(e) = env {
        let _ = writeln!(
            out,
            "- **Device**: {} {} ({}, SDK {}, {}x{}dp)",
            e.platform, e.skin, e.orientation, e.sdk_int, e.viewport_width_dp, e.viewport_height_dp
        );
    }
    if !logs.is_empty() {
        let _ = writeln!(out, "\n### Attached Diagnostic Logs ({})", logs.len());
        for entry in logs {
            let msg = scrub_personal_paths(&redact_sensitive(&entry.message));
            let src = entry.source.as_deref().unwrap_or("-");
            let _ = writeln!(
                out,
                "\n#### #{} [{}] `{}` (`{src}`)",
                entry.id, entry.level, entry.category
            );
            let _ = writeln!(out, "- **Message**: {msg}");
            if let Some(code) = entry.http_status {
                let _ = writeln!(out, "- **HTTP Status**: {code}");
            }
            if let Some(ref st) = entry.parsing_stage {
                let _ = writeln!(out, "- **Stage**: `{st}`");
            }
            if let Some(ref det) = entry.detail {
                let safe_det = scrub_personal_paths(&redact_sensitive(det));
                let _ = writeln!(
                    out,
                    "<details><summary>Detail</summary>\n\n```text\n{safe_det}\n```\n</details>"
                );
            }
        }
    }
    out
}

fn render_short_issue_body(
    kind_label: &str,
    description: &str,
    env: Option<&DeviceEnvInfo>,
    log_count: usize,
) -> String {
    use std::fmt::Write as _;
    let mut out = String::with_capacity(512);
    let _ = writeln!(out, "**Type**: {kind_label}");
    let _ = writeln!(out, "**App**: RtMaga v{CURRENT_APP_VERSION} (android)");
    if let Some(e) = env {
        let _ = writeln!(
            out,
            "**Orientation**: {} ({}x{}dp)",
            e.orientation, e.viewport_width_dp, e.viewport_height_dp
        );
    }
    let scrubbed_desc = mangacore::redact_error_for_log(&description);
    let trimmed_desc: String = scrubbed_desc.chars().take(1200).collect();
    let _ = writeln!(out, "\n### Description\n{trimmed_desc}\n");
    if log_count > 0 {
        let _ = writeln!(
            out,
            "\n*(Export your local report file manually if you choose to attach full details; source URLs and logs are excluded from pre-filled issue links.)*"
        );
    }
    out
}

fn build_github_issue_url(title: &str, label: &str, body: &str) -> String {
    let mut ser = url::form_urlencoded::Serializer::new(String::new());
    ser.append_pair("title", title);
    ser.append_pair("labels", label);
    ser.append_pair("body", body);
    format!(
        "https://github.com/DUXGVEB/RtMaga/issues/new?{}",
        ser.finish()
    )
}

#[tauri::command]
pub(crate) async fn build_feedback_report(
    app: AppHandle,
    state: State<'_, Arc<AppState>>,
    request: FeedbackReportRequest,
) -> Result<FormattedFeedbackReport, AppError> {
    compose_feedback_report_inner(&app, &state, &request).await
}

#[tauri::command]
pub(crate) async fn save_feedback_report_file(
    app: AppHandle,
    state: State<'_, Arc<AppState>>,
    request: FeedbackReportRequest,
) -> Result<SavedDiagnosticFile, AppError> {
    let report = compose_feedback_report_inner(&app, &state, &request).await?;
    let ts = crate::repo::now_unix_secs();
    write_export_file(
        &app,
        &format!("rtmaga-feedback-{ts}.md"),
        &report.markdown,
        report.included_logs,
    )
    .await
}

#[tauri::command]
pub(crate) async fn rtmaga_backup_export(
    app: AppHandle,
    state: State<'_, Arc<AppState>>,
    selection: BackupBlockSelection,
    on_progress: Channel<BackupProgressEvent>,
) -> Result<BackupExportResult, AppError> {
    backup_service::export_rtmaga_interactive(&app, &state, selection, on_progress).await
}

#[tauri::command]
pub(crate) async fn rtmaga_backup_pick_preview(
    app: AppHandle,
) -> Result<Option<BackupPreviewView>, AppError> {
    backup_service::pick_and_preview_rtmaga(&app).await
}

#[tauri::command]
pub(crate) async fn rtmaga_backup_discard_temp(app: AppHandle, file_path: String) {
    backup_service::discard_temp_backup_file(&app, &file_path).await;
}

#[tauri::command]
#[expect(
    clippy::fn_params_excessive_bools,
    reason = "Tauri IPC command boundary maps directly to frontend boolean flag"
)]
pub(crate) async fn rtmaga_backup_import(
    app: AppHandle,
    state: State<'_, Arc<AppState>>,
    file_path: String,
    mode: BackupImportMode,
    is_temp_file: bool,
    on_progress: Channel<BackupProgressEvent>,
) -> Result<BackupImportReport, AppError> {
    let origin = if is_temp_file {
        backup_service::BackupFileOrigin::TempStaging
    } else {
        backup_service::BackupFileOrigin::UserFile
    };
    backup_service::import_rtmaga_file(
        &app,
        &state,
        &PathBuf::from(file_path),
        mode,
        origin,
        on_progress,
    )
    .await
}

#[tauri::command]
pub(crate) async fn download_reader_image(
    app: AppHandle,
    state: State<'_, Arc<AppState>>,
    token: String,
    manga_title: Option<String>,
    page_index: Option<u32>,
) -> Result<SavedImageOutcome, AppError> {
    reader::download_reader_image(&app, &state, &token, manga_title.as_deref(), page_index).await
}

#[tauri::command]
pub(crate) async fn set_manga_cover_from_page(
    state: State<'_, Arc<AppState>>,
    manga_id: i64,
    token: String,
) -> Result<SetCoverOutcome, AppError> {
    reader::set_manga_cover_from_page(&state, manga_id, &token).await
}

#[tauri::command]
pub(crate) async fn detect_chapter_layout(
    state: State<'_, Arc<AppState>>,
    manga_id: i64,
    page_tokens: Vec<String>,
) -> Result<LayoutDetectionResult, AppError> {
    layout_detect::detect_chapter_layout(&state, manga_id, &page_tokens).await
}

#[tauri::command]
pub(crate) async fn submit_source_or_extension_url(
    state: State<'_, Arc<AppState>>,
    url: String,
    placement: Option<SourcePlacement>,
) -> Result<SourceBarSubmitOutcome, AppError> {
    url_extension::submit_source_or_extension_url(
        &state,
        &url,
        placement.unwrap_or(SourcePlacement::ForceMain),
    )
    .await
}

#[tauri::command]
pub(crate) async fn resolve_extension_url(
    state: State<'_, Arc<AppState>>,
    url: String,
    refresh_mode: Option<ExtensionRefreshMode>,
) -> Result<ExtensionUrlPreview, AppError> {
    url_extension::resolve_extension_url(
        &state,
        &url,
        refresh_mode.unwrap_or(ExtensionRefreshMode::Refresh),
    )
    .await
}

#[tauri::command]
pub(crate) async fn list_extension_url_history(
    state: State<'_, Arc<AppState>>,
) -> Result<Vec<ExtensionHistoryItemView>, AppError> {
    url_extension::list_extension_url_history(&state).await
}

#[tauri::command]
pub(crate) async fn open_extension_url_history(
    state: State<'_, Arc<AppState>>,
    id: i64,
    refresh_mode: Option<ExtensionRefreshMode>,
) -> Result<ExtensionUrlPreview, AppError> {
    url_extension::open_extension_url_history(
        &state,
        id,
        refresh_mode.unwrap_or(ExtensionRefreshMode::Cached),
    )
    .await
}

#[tauri::command]
pub(crate) async fn delete_extension_url_history(
    state: State<'_, Arc<AppState>>,
    id: i64,
) -> Result<(), AppError> {
    url_extension::delete_extension_url_history(&state, id).await
}

#[tauri::command]
pub(crate) async fn import_selected_extension_sources(
    state: State<'_, Arc<AppState>>,
    entries: Vec<SelectedExtensionSourceInput>,
) -> Result<ImportExtensionSourcesResult, AppError> {
    url_extension::import_selected_extension_sources(&state, entries).await
}

#[tauri::command]
pub(crate) async fn update_reading_progress_notification(
    app: AppHandle,
    state: State<'_, Arc<AppState>>,
    input: crate::android_notifications::ReadingProgressInput,
) -> Result<crate::android_notifications::ReadingNotificationShowResult, AppError> {
    crate::android_notifications::handle_update_reading_progress_notification(&app, &state, input)
        .await
}

#[tauri::command]
pub(crate) async fn dismiss_reading_progress_notification(app: AppHandle) -> Result<(), AppError> {
    tokio::task::spawn_blocking(move || {
        crate::android_notifications::handle_dismiss_reading_progress_notification(&app)
    })
    .await
    .map_err(|e| AppError::Internal {
        message: format!("dismiss notification task failed: {e}"),
    })?
}

#[tauri::command]
pub(crate) async fn sync_reading_notification_channel(
    app: AppHandle,
    input: crate::android_notifications::SyncReadingChannelInput,
) -> Result<(), AppError> {
    tokio::task::spawn_blocking(move || {
        crate::android_notifications::handle_sync_reading_notification_channel(&app, &input)
    })
    .await
    .map_err(|e| AppError::Internal {
        message: format!("sync notification channel task failed: {e}"),
    })?
}

#[tauri::command]
pub(crate) async fn take_pending_reading_notification_action(
    app: AppHandle,
) -> Result<Option<crate::android_notifications::ReadingNotificationDeepLink>, AppError> {
    tokio::task::spawn_blocking(move || {
        crate::android_notifications::handle_take_pending_reading_notification_action(&app)
    })
    .await
    .map_err(|e| AppError::Internal {
        message: format!("take pending notification action task failed: {e}"),
    })?
}

#[tauri::command]
pub(crate) async fn pick_custom_background(
    app: AppHandle,
    state: State<'_, Arc<AppState>>,
) -> Result<crate::services::background::PickedBackgroundPreview, AppError> {
    crate::services::background::pick_background(&app, &state).await
}

#[tauri::command]
pub(crate) async fn commit_custom_background_video(
    app: AppHandle,
    state: State<'_, Arc<AppState>>,
    staging_name: String,
    mime_type: String,
) -> Result<Settings, AppError> {
    crate::services::background::commit_video(&app, &state, &staging_name, &mime_type).await
}

#[tauri::command]
pub(crate) async fn commit_custom_background_image(
    app: AppHandle,
    state: State<'_, Arc<AppState>>,
    staging_name: String,
    cropped_base64: Option<String>,
) -> Result<Settings, AppError> {
    crate::services::background::commit_image(
        &app,
        &state,
        &staging_name,
        cropped_base64.as_deref(),
    )
    .await
}

#[tauri::command]
#[expect(
    clippy::needless_pass_by_value,
    reason = "tauri::command macro passes State by value for sync commands"
)]
pub(crate) fn discard_staged_background(
    state: State<'_, Arc<AppState>>,
    staging_name: Option<String>,
) {
    crate::services::background::discard_staged(&state, staging_name.as_deref());
}

#[tauri::command]
pub(crate) async fn clear_custom_background(
    app: AppHandle,
    state: State<'_, Arc<AppState>>,
) -> Result<Settings, AppError> {
    crate::services::background::clear_background(&app, &state).await
}

#[tauri::command]
pub(crate) async fn open_network_settings(app: AppHandle) -> Result<(), AppError> {
    tokio::task::spawn_blocking(move || crate::android_env::open_network_settings(&app))
        .await
        .map_err(|e| AppError::Internal {
            message: e.to_string(),
        })?
}

#[tauri::command]
pub(crate) async fn solve_host_challenge(
    app: AppHandle,
    state: State<'_, Arc<AppState>>,
    url: String,
    cancel_label: String,
    done_label: Option<String>,
) -> Result<crate::android_webview::ChallengeSessionReply, AppError> {
    let effective_done = done_label.as_deref().unwrap_or("Done");
    crate::services::url_manga::solve_host_challenge(
        &app,
        &state,
        &url,
        &cancel_label,
        effective_done,
    )
    .await
}

#[tauri::command]
pub(crate) async fn open_host_login(
    app: AppHandle,
    state: State<'_, Arc<AppState>>,
    url: String,
    labels: Option<crate::android_webview::LoginWebViewLabels>,
) -> Result<crate::services::url_manga::HostLoginOutcome, AppError> {
    let mut resolved = labels.unwrap_or_default();
    if resolved.close.trim().is_empty() {
        "Close".clone_into(&mut resolved.close);
    }
    if resolved.done.trim().is_empty() {
        "Done".clone_into(&mut resolved.done);
    }
    if resolved.https_only_notice.trim().is_empty() {
        "Only HTTPS links are allowed for login.".clone_into(&mut resolved.https_only_notice);
    }
    if resolved.google_blocked_notice.trim().is_empty() {
        "Google sign-in is blocked in embedded WebView. Use another sign-in method."
            .clone_into(&mut resolved.google_blocked_notice);
    }
    if resolved.offline_notice.trim().is_empty() {
        "Network connection lost. Check your internet and try again."
            .clone_into(&mut resolved.offline_notice);
    }
    crate::services::url_manga::open_host_login(&app, &state, &url, resolved).await
}

#[tauri::command]
pub(crate) async fn list_host_login_sessions(
    state: State<'_, Arc<AppState>>,
) -> Result<Vec<mangacore::HostAuthSessionSummary>, AppError> {
    crate::services::url_manga::list_host_login_sessions(&state).await
}

#[tauri::command]
pub(crate) async fn logout_host_login_session(
    app: AppHandle,
    state: State<'_, Arc<AppState>>,
    domain: String,
) -> Result<Vec<mangacore::HostAuthSessionSummary>, AppError> {
    crate::services::url_manga::logout_host_login_session(&app, &state, &domain).await
}

#[tauri::command]
pub(crate) async fn clear_all_host_login_sessions(
    app: AppHandle,
    state: State<'_, Arc<AppState>>,
) -> Result<Vec<mangacore::HostAuthSessionSummary>, AppError> {
    crate::services::url_manga::clear_all_host_login_sessions(&app, &state).await
}

#[tauri::command]
#[expect(
    clippy::needless_pass_by_value,
    reason = "tauri::command macro passes State by value for sync commands"
)]
pub(crate) fn confirm_host_challenge(
    state: State<'_, Arc<AppState>>,
    url: String,
    final_url: Option<String>,
    user_agent: Option<String>,
    expires_in_secs: Option<u64>,
) {
    crate::services::url_manga::confirm_host_challenge(
        &state,
        &url,
        final_url.as_deref(),
        user_agent.as_deref(),
        expires_in_secs,
    );
}

#[tauri::command]
#[expect(
    clippy::needless_pass_by_value,
    reason = "tauri::command macro passes State by value for sync commands"
)]
pub(crate) fn get_host_read_mode(state: State<'_, Arc<AppState>>, url: String) -> Option<String> {
    crate::services::url_manga::get_host_read_mode(&state, &url)
}

#[tauri::command]
#[expect(
    clippy::needless_pass_by_value,
    reason = "tauri::command macro passes State by value for sync commands"
)]
pub(crate) fn set_host_read_mode(state: State<'_, Arc<AppState>>, url: String, mode: String) {
    crate::services::url_manga::set_host_read_mode(&state, &url, &mode);
}

#[tauri::command]
#[expect(
    clippy::needless_pass_by_value,
    reason = "tauri::command macro passes State by value for sync commands"
)]
pub(crate) fn clear_host_read_mode(state: State<'_, Arc<AppState>>, url: String) {
    crate::services::url_manga::clear_host_read_mode(&state, &url);
}

#[tauri::command]
pub(crate) async fn open_webview_reader(
    app: AppHandle,
    state: State<'_, Arc<AppState>>,
    url: String,
    manga_id: Option<i64>,
    labels: crate::android_webview::ReaderWebViewLabels,
) -> Result<crate::services::url_manga::WebViewReaderOutcome, AppError> {
    crate::services::url_manga::open_webview_reader(&app, &state, &url, manga_id, labels).await
}

#[tauri::command]
pub(crate) async fn record_webview_reader_progress(
    state: State<'_, Arc<AppState>>,
    manga_id: i64,
    url: String,
    title: String,
    scroll_ratio: Option<f64>,
    migrated_origin_host: Option<String>,
) -> Result<(), AppError> {
    crate::services::url_manga::record_webview_reader_progress(
        &state,
        manga_id,
        &url,
        &title,
        scroll_ratio.unwrap_or(0.0),
        migrated_origin_host.as_deref(),
    )
    .await
}

#[tauri::command]
pub(crate) async fn start_chapter_extraction(
    app: AppHandle,
    state: State<'_, Arc<AppState>>,
    manga_id: i64,
    chapter_url: String,
) -> Result<mangacore::pipeline::ExtractionJobSummary, AppError> {
    crate::services::extraction_jobs::enqueue_chapter_extraction(
        &app,
        &state,
        manga_id,
        &chapter_url,
        mangacore::pipeline::ExtractionJobKind::Explicit,
    )
    .await
}

#[tauri::command]
pub(crate) async fn cancel_chapter_extraction(
    app: AppHandle,
    state: State<'_, Arc<AppState>>,
    job_id: String,
) -> Result<bool, AppError> {
    crate::services::extraction_jobs::cancel_chapter_extraction(&app, &state, &job_id).await
}

#[tauri::command]
#[expect(
    clippy::fn_params_excessive_bools,
    reason = "Tauri IPC command maps frontend boolean flag for background completion notification"
)]
pub(crate) async fn set_extraction_notify_on_done(
    state: State<'_, Arc<AppState>>,
    job_id: String,
    notify: bool,
) -> Result<Option<mangacore::pipeline::ExtractionJobSummary>, AppError> {
    crate::services::extraction_jobs::set_notify_on_done(&state, &job_id, i64::from(notify)).await
}

#[tauri::command]
pub(crate) async fn list_active_extraction_jobs(
    state: State<'_, Arc<AppState>>,
) -> Result<Vec<mangacore::pipeline::ExtractionJobSummary>, AppError> {
    crate::services::extraction_jobs::list_active_jobs(&state).await
}

#[tauri::command]
pub(crate) async fn check_chapter_ready_for_read(
    state: State<'_, Arc<AppState>>,
    manga_id: i64,
    chapter_url: String,
) -> Result<crate::services::extraction_jobs::ChapterReadyCheckView, AppError> {
    crate::services::extraction_jobs::check_chapter_ready_for_read(&state, manga_id, &chapter_url)
        .await
}

#[tauri::command]
pub(crate) async fn update_reader_prefetch_window(
    app: AppHandle,
    state: State<'_, Arc<AppState>>,
    manga_id: i64,
    chapter_url: String,
) -> Result<(), AppError> {
    crate::services::extraction_jobs::update_reader_prefetch_window(
        &app,
        &state,
        manga_id,
        &chapter_url,
    )
    .await
}

#[tauri::command]
pub(crate) async fn report_reader_scroll_ratio(
    state: State<'_, Arc<AppState>>,
    manga_id: i64,
    chapter_url: String,
    scroll_ratio: f64,
) -> Result<(), AppError> {
    crate::services::extraction_jobs::report_reader_scroll_ratio(
        &state,
        manga_id,
        &chapter_url,
        scroll_ratio,
    )
    .await
}

#[tauri::command]
#[expect(
    clippy::fn_params_excessive_bools,
    reason = "Tauri IPC command maps frontend foreground visibility boolean"
)]
pub(crate) async fn set_reader_foreground_state(
    state: State<'_, Arc<AppState>>,
    foreground: bool,
) -> Result<(), AppError> {
    let fg_state = if foreground {
        mangacore::pipeline::ReaderForegroundState::Foreground
    } else {
        mangacore::pipeline::ReaderForegroundState::Background
    };
    crate::services::extraction_jobs::set_reader_foreground_state(&state, fg_state).await;
    Ok(())
}

#[tauri::command]
pub(crate) async fn discover_manga_urls_stream(
    state: State<'_, Arc<AppState>>,
    query: String,
    non_canvas_only: Option<bool>,
    on_event: Channel<crate::services::url_discovery::UrlDiscoveryStreamEvent>,
) -> Result<crate::services::url_discovery::UrlDiscoveryResponse, AppError> {
    crate::services::url_discovery::discover_manga_urls_stream(
        &state,
        &query,
        non_canvas_only.unwrap_or(false),
        on_event,
    )
    .await
}

#[tauri::command]
pub(crate) async fn cancel_manga_url_discovery(
    state: State<'_, Arc<AppState>>,
) -> Result<(), AppError> {
    crate::services::url_discovery::cancel_manga_url_discovery(&state).await;
    Ok(())
}

#[tauri::command]
pub(crate) async fn translate_manga_page(
    app: AppHandle,
    state: State<'_, Arc<AppState>>,
    manga_id: i64,
    chapter_url: String,
    page_token: String,
    force_refresh: Option<bool>,
) -> Result<mangacore::ai_translate::PageRenderJson, AppError> {
    crate::services::ai_translate::translate_manga_page(
        &app,
        &state,
        manga_id,
        &chapter_url,
        &page_token,
        force_refresh.unwrap_or(false),
    )
    .await
}

#[tauri::command]
pub(crate) async fn translate_manga_pages_batch(
    app: AppHandle,
    state: State<'_, Arc<AppState>>,
    manga_id: i64,
    chapter_url: String,
    page_tokens: Vec<String>,
    force_refresh: Option<bool>,
) -> Result<Vec<mangacore::ai_translate::PageRenderJson>, AppError> {
    crate::services::ai_translate::translate_manga_pages_batch(
        &app,
        &state,
        manga_id,
        &chapter_url,
        &page_tokens,
        force_refresh.unwrap_or(false),
    )
    .await
}

#[tauri::command]
pub(crate) async fn cancel_ai_translation_jobs(
    app: AppHandle,
    state: State<'_, Arc<AppState>>,
    chapter_url: Option<String>,
) -> Result<(), AppError> {
    crate::services::ai_translate::cancel_ai_translation_jobs(&app, &state, chapter_url.as_deref());
    Ok(())
}

#[tauri::command]
pub(crate) async fn translate_webview_snapshot(
    app: AppHandle,
    state: State<'_, Arc<AppState>>,
    manga_id: i64,
    chapter_url: String,
    image_path: String,
) -> Result<mangacore::ai_translate::PageRenderJson, AppError> {
    crate::services::ai_translate::translate_webview_snapshot(
        &app,
        &state,
        manga_id,
        &chapter_url,
        &image_path,
    )
    .await
}

#[tauri::command]
pub(crate) async fn cancel_webview_snapshot_translate(
    state: State<'_, Arc<AppState>>,
) -> Result<(), AppError> {
    crate::services::ai_translate::cancel_webview_snapshot_translate(&state).await;
    Ok(())
}

#[tauri::command]
pub(crate) async fn update_reader_webview_overlay(
    app: AppHandle,
    session_id: String,
    seq: u64,
    render_json: Option<String>,
    status_text: String,
    error_text: Option<String>,
) -> Result<(), AppError> {
    crate::android_webview::update_reader_webview_overlay(
        app,
        crate::android_webview::ReaderWebViewOverlayUpdate {
            session_id,
            seq,
            render_json,
            status_text,
            error_text,
        },
    )
    .await
    .map_err(|message| AppError::Internal { message })
}

#[tauri::command]
pub(crate) async fn resume_reader_webview(
    app: AppHandle,
    session_id: String,
    retranslate_now: Option<bool>,
) -> Result<(), AppError> {
    let mode = if retranslate_now.unwrap_or(false) {
        crate::android_webview::ReaderWebViewResumeMode::Retranslate
    } else {
        crate::android_webview::ReaderWebViewResumeMode::Keep
    };
    crate::android_webview::resume_reader_webview(app, session_id, mode)
        .await
        .map_err(|message| AppError::Internal { message })
}

#[tauri::command]
pub(crate) async fn bake_translated_page_image(
    app: AppHandle,
    state: State<'_, Arc<AppState>>,
    page_token: String,
    render_json: mangacore::ai_translate::PageRenderJson,
    manga_title: Option<String>,
    page_index: Option<u32>,
) -> Result<SavedImageOutcome, AppError> {
    crate::services::ai_translate::bake_translated_page_image(
        &app,
        &state,
        &page_token,
        &render_json,
        manga_title.as_deref(),
        page_index,
    )
    .await
}

#[tauri::command]
pub(crate) async fn get_ai_translation_capabilities(
    app: AppHandle,
    state: State<'_, Arc<AppState>>,
) -> Result<crate::services::ai_translate::AiCapabilitiesView, AppError> {
    crate::services::ai_translate::get_ai_translation_capabilities(&app, &state).await
}

#[tauri::command]
pub(crate) async fn manage_local_nmt_model(
    app: AppHandle,
    state: State<'_, Arc<AppState>>,
    action: crate::services::ai_translate::LocalModelAction,
    pack_id: Option<String>,
) -> Result<crate::services::ai_translate::LocalNmtModelsStatus, AppError> {
    crate::services::ai_translate::manage_local_nmt_model(&app, &state, action, pack_id.as_deref())
        .await
}

#[tauri::command]
pub(crate) async fn manage_local_ocr_model(
    app: AppHandle,
    state: State<'_, Arc<AppState>>,
    action: crate::services::ai_translate::LocalModelAction,
    pack_id: Option<String>,
) -> Result<crate::services::ai_translate::LocalOcrModelsStatus, AppError> {
    crate::services::ai_translate::manage_local_ocr_model(&app, &state, action, pack_id.as_deref())
        .await
}

#[tauri::command]
pub(crate) async fn manage_local_ner_model(
    app: AppHandle,
    state: State<'_, Arc<AppState>>,
    action: crate::services::ai_translate::LocalModelAction,
) -> Result<crate::services::ai_translate::LocalNerModelStatus, AppError> {
    crate::services::ai_translate::manage_local_ner_model(&app, &state, action).await
}

#[tauri::command]
pub(crate) async fn manage_local_slm_model(
    state: State<'_, Arc<AppState>>,
    action: crate::services::ai_translate::LocalSlmAction,
    endpoint_or_path: Option<String>,
) -> Result<crate::services::ai_translate::LocalSlmStatus, AppError> {
    crate::services::ai_translate::manage_local_slm_model(
        &state,
        action,
        endpoint_or_path.as_deref(),
    )
    .await
}

#[tauri::command]
pub(crate) async fn fetch_ai_provider_models(
    state: State<'_, Arc<AppState>>,
    provider: mangacore::ai_translate::TranslationEngineKind,
    api_key: Option<String>,
) -> Result<crate::services::ai_translate::ProviderModelsResult, AppError> {
    crate::services::ai_translate::fetch_ai_provider_models(&state, provider, api_key.as_deref())
        .await
}

#[tauri::command]
#[expect(
    clippy::too_many_arguments,
    reason = "maps Tauri IPC glossary fields without breaking camelCase contract"
)]
pub(crate) async fn manage_ai_manga_glossary(
    state: State<'_, Arc<AppState>>,
    action: crate::services::ai_translate::GlossaryAction,
    manga_id: i64,
    term_src: Option<String>,
    term_dst: Option<String>,
    aliases: Option<Vec<String>>,
    reading: Option<String>,
    entity_type: Option<mangacore::ai_translate::ner::EntityType>,
    locked: Option<bool>,
) -> Result<Vec<mangacore::ai_translate::glossary::GlossaryEntry>, AppError> {
    crate::services::ai_translate::manage_ai_manga_glossary(
        &state,
        action,
        manga_id,
        crate::services::ai_translate::GlossaryManageInput {
            term_src: term_src.as_deref(),
            term_dst: term_dst.as_deref(),
            aliases,
            reading: reading.as_deref(),
            entity_type,
            locked,
        },
    )
    .await
}

#[tauri::command]
pub(crate) async fn set_manga_translation_prefs(
    state: State<'_, Arc<AppState>>,
    manga_id: i64,
    source_lang: String,
    target_lang: Option<String>,
    reading_direction: mangacore::ai_translate::ReadingDirection,
) -> Result<crate::services::ai_translate::MangaTranslationPrefsView, AppError> {
    crate::services::ai_translate::set_manga_translation_prefs(
        &state,
        manga_id,
        &source_lang,
        target_lang.as_deref(),
        reading_direction,
    )
    .await
}

#[tauri::command]
pub(crate) async fn clear_ai_translation_cache(
    app: AppHandle,
    state: State<'_, Arc<AppState>>,
) -> Result<u64, AppError> {
    crate::services::ai_translate::clear_ai_translation_cache(&app, &state).await
}

#[tauri::command]
pub(crate) async fn notify_network_changed(
    app: AppHandle,
    state: State<'_, Arc<AppState>>,
    is_vpn_active: Option<bool>,
    system_proxy_host: Option<String>,
    system_proxy_port: Option<u16>,
) -> Result<(), AppError> {
    let refresh_mode = if is_vpn_active.is_some() {
        crate::state::TransportRefreshMode::Force
    } else {
        crate::state::TransportRefreshMode::IfChanged
    };
    let transport = if let Some(vpn) = is_vpn_active {
        crate::android_env::NetworkTransportState {
            has_internet: true,
            is_vpn_active: vpn,
            is_metered: false,
            system_proxy_host,
            system_proxy_port,
        }
    } else {
        let app_handle = app.clone();
        tokio::task::spawn_blocking(move || {
            crate::android_env::get_network_transport_state(&app_handle)
        })
        .await
        .unwrap_or_default()
    };
    let routing_ctx = if transport.is_vpn_active {
        mangacore::doh::DohRoutingContext::SystemVpnActive
    } else {
        mangacore::doh::DohRoutingContext::Direct
    };
    state
        .refresh_network_transport(routing_ctx, transport.system_proxy_url(), refresh_mode)
        .await;
    Ok(())
}

#[tauri::command]
pub(crate) async fn get_engine_tune_state(
    state: State<'_, Arc<AppState>>,
    url: String,
    kind: mangacore::engine_tune::EngineKind,
    is_canvas: Option<bool>,
    manga_id: Option<i64>,
) -> Result<crate::services::engine_tune::EngineTuneStateView, AppError> {
    let scope = if is_canvas.unwrap_or(false) {
        crate::services::engine_tune::CanvasScopeMode::CanvasSessionOnly
    } else {
        crate::services::engine_tune::CanvasScopeMode::NormalDomain
    };
    crate::services::engine_tune::get_engine_tune_state(&state, &url, kind, scope, manga_id).await
}

#[tauri::command]
pub(crate) async fn save_manga_pinned_engine(
    state: State<'_, Arc<AppState>>,
    url: String,
    kind: mangacore::engine_tune::EngineKind,
    manga_id: i64,
    is_canvas: Option<bool>,
    stopped_engine: Option<mangacore::engine_tune::StoppedEngine>,
) -> Result<crate::services::engine_tune::EngineTuneStateView, AppError> {
    let scope = if is_canvas.unwrap_or(false) {
        crate::services::engine_tune::CanvasScopeMode::CanvasSessionOnly
    } else {
        crate::services::engine_tune::CanvasScopeMode::NormalDomain
    };
    crate::services::engine_tune::save_manga_pinned_engine(
        &state,
        &url,
        kind,
        scope,
        manga_id,
        stopped_engine,
    )
    .await
}

#[expect(
    clippy::too_many_arguments,
    reason = "Tauri IPC command mapping frontend engine level preview request"
)]
#[tauri::command]
pub(crate) async fn preview_engine_level_change(
    app: AppHandle,
    state: State<'_, Arc<AppState>>,
    url: String,
    kind: mangacore::engine_tune::EngineKind,
    target_level: i8,
    is_canvas: Option<bool>,
    stopped_engine: Option<mangacore::engine_tune::StoppedEngine>,
    manga_id: Option<i64>,
    after_captcha: Option<bool>,
) -> Result<crate::services::engine_tune::EngineLevelPreviewView, AppError> {
    let scope = if is_canvas.unwrap_or(false) {
        crate::services::engine_tune::CanvasScopeMode::CanvasSessionOnly
    } else {
        crate::services::engine_tune::CanvasScopeMode::NormalDomain
    };
    let retry = if after_captcha.unwrap_or(false) {
        crate::services::engine_tune::CaptchaRetryState::AfterUserSolved
    } else {
        crate::services::engine_tune::CaptchaRetryState::Initial
    };
    crate::services::engine_tune::preview_engine_level_change(
        &app,
        &state,
        &url,
        kind,
        target_level,
        scope,
        stopped_engine,
        manga_id,
        retry,
    )
    .await
}

#[expect(
    clippy::too_many_arguments,
    reason = "Tauri IPC command confirming tuned engine level and cache refresh target"
)]
#[tauri::command]
pub(crate) async fn confirm_engine_level_change(
    state: State<'_, Arc<AppState>>,
    url: String,
    kind: mangacore::engine_tune::EngineKind,
    confirmed_level: i8,
    is_canvas: Option<bool>,
    stopped_engine: Option<mangacore::engine_tune::StoppedEngine>,
    manga_id: Option<i64>,
    chapter_url: Option<String>,
) -> Result<crate::services::engine_tune::EngineTuneStateView, AppError> {
    let scope = if is_canvas.unwrap_or(false) {
        crate::services::engine_tune::CanvasScopeMode::CanvasSessionOnly
    } else {
        crate::services::engine_tune::CanvasScopeMode::NormalDomain
    };
    crate::services::engine_tune::confirm_engine_level_change(
        &state,
        &url,
        kind,
        confirmed_level,
        scope,
        stopped_engine,
        manga_id,
        chapter_url.as_deref(),
    )
    .await
}

#[tauri::command]
pub(crate) async fn undo_engine_level_change(
    state: State<'_, Arc<AppState>>,
    url: String,
    kind: mangacore::engine_tune::EngineKind,
    is_canvas: Option<bool>,
    manga_id: Option<i64>,
    chapter_url: Option<String>,
) -> Result<crate::services::engine_tune::EngineTuneStateView, AppError> {
    let scope = if is_canvas.unwrap_or(false) {
        crate::services::engine_tune::CanvasScopeMode::CanvasSessionOnly
    } else {
        crate::services::engine_tune::CanvasScopeMode::NormalDomain
    };
    crate::services::engine_tune::undo_engine_level_change(
        &state,
        &url,
        kind,
        scope,
        manga_id,
        chapter_url.as_deref(),
    )
    .await
}

#[tauri::command]
pub(crate) async fn open_report_wrong_picker(
    app: AppHandle,
    state: State<'_, Arc<AppState>>,
    url: String,
    kind: mangacore::engine_tune::EngineKind,
    target_key: String,
    labels: crate::services::engine_tune::PickerLabelsPayload,
) -> Result<crate::services::engine_tune::PickerSessionView, AppError> {
    crate::services::engine_tune::open_report_wrong_picker(
        &app,
        &state,
        &url,
        kind,
        &target_key,
        labels,
    )
    .await
}

#[expect(
    clippy::too_many_arguments,
    reason = "Tauri IPC command invoking report-wrong filter search and cross-check"
)]
#[tauri::command]
pub(crate) async fn run_report_wrong_filter_search(
    app: AppHandle,
    state: State<'_, Arc<AppState>>,
    url: String,
    kind: mangacore::engine_tune::EngineKind,
    samples: Vec<mangacore::engine_tune::PickedElementSample>,
    stopped_engine: Option<mangacore::engine_tune::StoppedEngine>,
    cross_check_url: Option<String>,
    after_captcha: Option<bool>,
) -> Result<crate::services::engine_tune::ReportWrongRunView, AppError> {
    let retry = if after_captcha.unwrap_or(false) {
        crate::services::engine_tune::CaptchaRetryState::AfterUserSolved
    } else {
        crate::services::engine_tune::CaptchaRetryState::Initial
    };
    crate::services::engine_tune::run_report_wrong_filter_search(
        &app,
        &state,
        &url,
        kind,
        &samples,
        stopped_engine,
        cross_check_url.as_deref(),
        retry,
    )
    .await
}

#[expect(
    clippy::too_many_arguments,
    reason = "Tauri IPC command confirming report-wrong filter rule"
)]
#[tauri::command]
pub(crate) async fn confirm_report_wrong_rule(
    state: State<'_, Arc<AppState>>,
    url: String,
    kind: mangacore::engine_tune::EngineKind,
    filter_rule: mangacore::engine_tune::SavedFilterRule,
    is_canvas: Option<bool>,
    stopped_engine: Option<mangacore::engine_tune::StoppedEngine>,
    manga_id: Option<i64>,
    chapter_url: Option<String>,
) -> Result<crate::services::engine_tune::EngineTuneStateView, AppError> {
    let scope = if is_canvas.unwrap_or(false) {
        crate::services::engine_tune::CanvasScopeMode::CanvasSessionOnly
    } else {
        crate::services::engine_tune::CanvasScopeMode::NormalDomain
    };
    crate::services::engine_tune::confirm_report_wrong_rule(
        &state,
        &url,
        kind,
        filter_rule,
        scope,
        stopped_engine,
        manga_id,
        chapter_url.as_deref(),
    )
    .await
}

#[tauri::command]
pub(crate) async fn restore_previous_engine_rule(
    state: State<'_, Arc<AppState>>,
    url: String,
    kind: mangacore::engine_tune::EngineKind,
    manga_id: Option<i64>,
    chapter_url: Option<String>,
) -> Result<crate::services::engine_tune::EngineTuneStateView, AppError> {
    crate::services::engine_tune::restore_previous_engine_rule(
        &state,
        &url,
        kind,
        manga_id,
        chapter_url.as_deref(),
    )
    .await
}

#[tauri::command]
pub(crate) async fn force_stop_engine_tune(
    app: AppHandle,
    state: State<'_, Arc<AppState>>,
    reason: Option<String>,
) -> Result<(), AppError> {
    crate::services::engine_tune::force_stop_engine_tune(
        &app,
        &state,
        reason.as_deref().unwrap_or("user_force_stop"),
    )
    .await;
    Ok(())
}

#[tauri::command]
pub(crate) async fn set_engine_tune_captcha_paused(
    state: State<'_, Arc<AppState>>,
    mode: crate::services::engine_tune::CaptchaPauseMode,
) -> Result<(), AppError> {
    crate::services::engine_tune::set_engine_tune_captcha_paused(&state, mode).await;
    Ok(())
}

#[tauri::command]
pub(crate) async fn set_chapter_canvas_html_only(
    state: State<'_, Arc<AppState>>,
    manga_id: i64,
    chapter_url: String,
) -> Result<(), AppError> {
    state.engine_tune.set_chapter_html_only(&chapter_url);
    let _ = crate::services::url_manga::purge_chapter_offline_cache(&state, manga_id, &chapter_url)
        .await;
    Ok(())
}

#[tauri::command]
pub(crate) async fn consume_engine_tune_recovery_notice(
    state: State<'_, Arc<AppState>>,
) -> Result<bool, AppError> {
    Ok(state.engine_tune.consume_recovery_notice())
}

#[cfg(test)]
mod feedback_privacy_tests {
    use super::{build_github_issue_url, render_short_issue_body};

    #[test]
    fn prefilled_github_issue_url_excludes_source_urls_and_logs() {
        let body = render_short_issue_body(
            "Bug Report",
            "Failed on https://secret-source.invalid/series/123?token=abc&sig=xyz",
            None,
            4,
        );
        let url = build_github_issue_url("[Bug] Reader error", "bug", &body);
        assert!(
            !url.contains("series%2F123")
                && !url.contains("token%3Dabc")
                && !url.contains("sig%3Dxyz"),
            "prefilled issue URL must not contain source path or query secrets: {url}"
        );
        assert!(
            !url.contains("Attached+Diagnostic+Logs"),
            "prefilled issue URL must never inline diagnostic logs: {url}"
        );
    }
}
