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
use crate::services::extension_runtime::provider::{
    ExtensionCatalogPage, ExtensionChapterEntry, ExtensionMangaDetails,
};
use crate::services::extensions::{ExtensionError, ExtensionRepoView, InstalledExtensionView};
use crate::services::layout_detect::LayoutDetectionResult;
use crate::services::library::{
    BookmarkItemView, CatalogPageView, HiddenMangaView, HistoryItemView, MangaView,
    NotificationItemView,
};
use crate::services::reader::{ChapterView, SavedImageOutcome, SetCoverOutcome};
use crate::services::rtmaga_codec::BackupBlockSelection;
use crate::services::sources::{
    MultiSourceSearchResponse, SavedSourceView, SourceSearchStreamEvent,
};
use crate::services::sync::{SyncDecision, SyncSenderMode, SyncStatusView};
use crate::services::updater::{CheckScope, UpdateSummary};
use crate::services::{
    app_release, backup_service, comics, extensions, layout_detect, library, reader, sources, sync,
    updater,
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
    state: State<'_, Arc<AppState>>,
    manga_id: i64,
) -> Result<(), AppError> {
    crate::services::url_manga::cancel_manga_download(&state, manga_id).await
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
    reader::get_offline_chapter(
        &app,
        &state,
        manga_id,
        &chapter_url,
        cache_only.unwrap_or(false),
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
    state: State<'_, Arc<AppState>>,
    id: i64,
) -> Result<MangaView, AppError> {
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
    let (schedule_changed, doh_changed, proxy_changed, conn_changed, speed_changed) = {
        let mut guard = state.settings.write().await;
        let sched = guard.updates.enabled != saved.updates.enabled
            || guard.updates.interval_hours != saved.updates.interval_hours;
        let doh = guard.doh != saved.doh;
        let prox = guard.proxy != saved.proxy;
        let conn = guard.sources.max_conn_per_host != saved.sources.max_conn_per_host;
        let speed = guard.sources.speed_limit_kbps != saved.sources.speed_limit_kbps;
        *guard = saved.clone();
        (sched, doh, prox, conn, speed)
    };
    if doh_changed {
        state.registry.http().set_doh_config(saved.doh.clone());
    }
    if proxy_changed {
        state.registry.http().set_proxy_config(saved.proxy.clone());
    }
    if doh_changed || proxy_changed {
        let _ = state.ext_runtime.unload_all(Some(app)).await;
    }
    if conn_changed {
        state
            .registry
            .http()
            .set_max_conn_per_host(usize::from(saved.sources.max_conn_per_host));
    }
    if speed_changed {
        state
            .registry
            .http()
            .set_speed_limit_kbps(saved.sources.speed_limit_kbps);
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
    state: State<'_, Arc<AppState>>,
    manga_id: i64,
) -> Result<(), AppError> {
    library::delete_manga_permanently(&state, manga_id).await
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
    let logs = state.db.list_diagnostic_logs(500).await?;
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
    out.sort_by(|a, b| b.bytes.cmp(&a.bytes));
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
    out.sort_by(|a, b| b.bytes.cmp(&a.bytes));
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
pub(crate) async fn sync_get_status(
    app: AppHandle,
    state: State<'_, Arc<AppState>>,
) -> Result<SyncStatusView, AppError> {
    let mut status = state.sync.status().await;
    let custom = state.current_settings().await.device.custom_name;
    status.local_device_name =
        crate::android_env::resolve_display_device_name(Some(&app), custom.as_deref());
    Ok(status)
}

#[tauri::command]
pub(crate) async fn sync_start_sender(
    app: AppHandle,
    state: State<'_, Arc<AppState>>,
    mode: SyncSenderMode,
) -> Result<SyncStatusView, AppError> {
    sync::start_sender(&app, &state, mode).await
}

#[tauri::command]
pub(crate) async fn sync_cancel(
    app: AppHandle,
    state: State<'_, Arc<AppState>>,
) -> Result<SyncStatusView, AppError> {
    Ok(state.sync.cancel(&app).await)
}

#[tauri::command]
pub(crate) async fn sync_host_respond(
    app: AppHandle,
    state: State<'_, Arc<AppState>>,
    decision: SyncDecision,
) -> Result<SyncStatusView, AppError> {
    sync::host_respond(&app, &state, decision).await
}

#[tauri::command]
pub(crate) async fn sync_connect_qr(
    app: AppHandle,
    state: State<'_, Arc<AppState>>,
    qr_payload: String,
) -> Result<SyncStatusView, AppError> {
    sync::connect_via_qr(&app, &state, &qr_payload).await
}

#[tauri::command]
pub(crate) async fn sync_connect_pin(
    app: AppHandle,
    state: State<'_, Arc<AppState>>,
    pin: String,
    manual_addr: Option<String>,
) -> Result<SyncStatusView, AppError> {
    sync::connect_via_pin(&app, &state, &pin, manual_addr.as_deref()).await
}

#[tauri::command]
pub(crate) async fn sync_receiver_confirm(
    app: AppHandle,
    state: State<'_, Arc<AppState>>,
    decision: SyncDecision,
) -> Result<SyncStatusView, AppError> {
    sync::receiver_confirm(&app, &state, decision).await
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
    state
        .images
        .clear_chapter_pages(manga_id, &chapter_url)
        .await
}

#[tauri::command]
pub(crate) async fn purge_manga_page_cache(
    state: State<'_, Arc<AppState>>,
    manga_id: i64,
) -> Result<CacheInfo, AppError> {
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
pub(crate) async fn list_extension_repos(
    state: State<'_, Arc<AppState>>,
) -> Result<Vec<ExtensionRepoView>, ExtensionError> {
    extensions::list_extension_repos(&state).await
}

#[tauri::command]
pub(crate) async fn add_extension_repo(
    state: State<'_, Arc<AppState>>,
    url: String,
    name: Option<String>,
) -> Result<ExtensionRepoView, ExtensionError> {
    extensions::add_extension_repo(&state, &url, name.as_deref()).await
}

#[tauri::command]
pub(crate) async fn refresh_extension_repo(
    state: State<'_, Arc<AppState>>,
    id: i64,
) -> Result<ExtensionRepoView, ExtensionError> {
    extensions::refresh_extension_repo(&state, id).await
}

#[tauri::command]
pub(crate) async fn remove_extension_repo(
    state: State<'_, Arc<AppState>>,
    id: i64,
) -> Result<(), ExtensionError> {
    extensions::remove_extension_repo(&state, id).await
}

#[tauri::command]
pub(crate) async fn list_installed_extensions(
    state: State<'_, Arc<AppState>>,
) -> Result<Vec<InstalledExtensionView>, ExtensionError> {
    extensions::list_installed_extensions(&state).await
}

#[tauri::command]
pub(crate) async fn import_extension_from_url(
    state: State<'_, Arc<AppState>>,
    url: String,
    repo_id: Option<i64>,
) -> Result<InstalledExtensionView, ExtensionError> {
    extensions::import_extension_from_url(&state, &url, repo_id).await
}

#[tauri::command]
pub(crate) async fn import_direct_url_or_source(
    state: State<'_, Arc<AppState>>,
    url: String,
) -> Result<extensions::DirectUrlImportOutcome, ExtensionError> {
    extensions::import_direct_url_or_source(&state, &url).await
}

#[tauri::command]
pub(crate) async fn import_extension_from_file(
    state: State<'_, Arc<AppState>>,
    path: Option<String>,
    file_name: Option<String>,
    bytes_base64: Option<String>,
) -> Result<InstalledExtensionView, ExtensionError> {
    extensions::import_extension_from_file(
        &state,
        path.as_deref(),
        file_name.as_deref(),
        bytes_base64.as_deref(),
    )
    .await
}

#[tauri::command]
#[expect(
    clippy::fn_params_excessive_bools,
    reason = "Tauri IPC command toggle maps directly to boolean enabled flag"
)]
pub(crate) async fn set_extension_enabled(
    app: AppHandle,
    state: State<'_, Arc<AppState>>,
    id: i64,
    enabled: bool,
) -> Result<InstalledExtensionView, ExtensionError> {
    extensions::set_extension_enabled(&state, Some(&app), id, enabled).await
}

#[tauri::command]
pub(crate) async fn remove_installed_extension(
    app: AppHandle,
    state: State<'_, Arc<AppState>>,
    id: i64,
) -> Result<(), ExtensionError> {
    extensions::remove_installed_extension(&state, Some(&app), id).await
}

#[tauri::command]
pub(crate) async fn extension_catalog(
    app: AppHandle,
    state: State<'_, Arc<AppState>>,
    extension_id: i64,
    page: Option<u32>,
) -> Result<ExtensionCatalogPage, ExtensionError> {
    extensions::extension_catalog(&state, Some(&app), extension_id, page.unwrap_or(1)).await
}

#[tauri::command]
pub(crate) async fn extension_search(
    app: AppHandle,
    state: State<'_, Arc<AppState>>,
    extension_id: i64,
    query: String,
    page: Option<u32>,
) -> Result<ExtensionCatalogPage, ExtensionError> {
    extensions::extension_search(&state, Some(&app), extension_id, &query, page.unwrap_or(1)).await
}

#[tauri::command]
pub(crate) async fn extension_manga_details(
    app: AppHandle,
    state: State<'_, Arc<AppState>>,
    extension_id: i64,
    manga_id: String,
) -> Result<ExtensionMangaDetails, ExtensionError> {
    extensions::extension_manga_details(&state, Some(&app), extension_id, &manga_id).await
}

#[tauri::command]
pub(crate) async fn extension_chapters(
    app: AppHandle,
    state: State<'_, Arc<AppState>>,
    extension_id: i64,
    manga_id: String,
) -> Result<Vec<ExtensionChapterEntry>, ExtensionError> {
    extensions::extension_chapters(&state, Some(&app), extension_id, &manga_id).await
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
) -> Result<crate::android_webview::ChallengeSessionReply, AppError> {
    crate::services::url_manga::solve_host_challenge(&app, &state, &url, &cancel_label).await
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
) -> Result<(), AppError> {
    crate::services::url_manga::record_webview_reader_progress(&state, manga_id, &url, &title).await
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
    crate::services::extraction_jobs::set_reader_foreground_state(&state, foreground).await;
    Ok(())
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
