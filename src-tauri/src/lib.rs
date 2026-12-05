// Copyright (c) 2025-2026 RtMaga (DUXGVEB). Source-available, not Open Source.
// See LICENSE and COPYRIGHT.md in the repository root for permitted uses and restrictions.

//! `RtMaga` application library shared by desktop (Windows) and mobile (Android) entry points.

mod android_env;
mod android_installer;
mod android_notifications;
mod android_webview;
mod cache;
mod commands;
mod error;
mod image_proxy;
mod repo;
mod services;
mod settings;
mod state;
#[cfg(desktop)]
mod window_bounds;

use std::sync::Arc;

use mangacore::{HttpClient, HttpPolicy, Registry};
use tauri::Manager;
use tracing::{info, warn};
use tracing_subscriber::EnvFilter;

use crate::cache::ImageCache;
use crate::repo::Database;
use crate::repo::site_profiles::SqliteProfileStore;
use crate::services::{app_release, updater};
use crate::state::AppState;

/// Number of days to keep non-history manga records before automatic cleanup.
const STALE_MANGA_RETENTION_DAYS: i64 = 30;

/// Launches the `RtMaga` Tauri application on desktop or Android.
///
/// # Panics
///
/// Panics if the local data directory, `SQLite` database, or Tauri runtime fails to initialize.
#[cfg_attr(mobile, tauri::mobile_entry_point)]
#[expect(
    clippy::too_many_lines,
    reason = "Tauri application builder and generate_handler IPC registry"
)]
pub fn run() {
    init_logging();

    let builder = tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_notification::init())
        .plugin(tauri_plugin_opener::init());

    #[cfg(target_os = "android")]
    let builder = builder
        .plugin(android_installer::init_plugin())
        .plugin(android_env::init_plugin())
        .plugin(android_env::init_ai_plugin())
        .plugin(android_notifications::init_plugin())
        .plugin(android_webview::init_plugin())
        .plugin(services::flex_card::init_plugin())
        .plugin(services::extension_runtime::jvm_dex_runtime::init_plugin());

    let builder = builder
        .register_asynchronous_uri_scheme_protocol("img", |ctx, request, responder| {
            let app = ctx.app_handle().clone();
            let uri = request.uri().to_string();
            tauri::async_runtime::spawn(async move {
                let state = app.state::<Arc<AppState>>();
                let response = image_proxy::handle_protocol_request(&state, &uri).await;
                responder.respond(response);
            });
        })
        .setup(setup_app)
        .invoke_handler(tauri::generate_handler![
            commands::resolve_url,
            commands::lookup_manga_by_url,
            commands::get_manga,
            commands::refresh_manga,
            commands::open_manual_verification,
            commands::open_browser_login_session,
            commands::get_chapter,
            commands::get_chapter_stream,
            commands::cancel_chapter_fetch,
            commands::save_progress,
            commands::get_last_reading_destination,
            commands::mark_read,
            commands::list_history,
            commands::remove_history,
            commands::clear_history,
            commands::toggle_bookmark,
            commands::list_bookmarks,
            commands::set_manga_hidden,
            commands::list_hidden_manga,
            commands::delete_manga_permanently,
            commands::set_manga_reader_override,
            commands::set_manga_reader_settings,
            commands::mark_manga_detected_webtoon,
            commands::read_clipboard_text,
            commands::open_external_url,
            commands::list_notifications,
            commands::mark_notification_read,
            commands::mark_all_notifications_read,
            commands::delete_notification,
            commands::clear_notifications,
            commands::check_updates_now,
            commands::cancel_update_check,
            commands::get_settings,
            commands::set_settings,
            commands::reset_settings_section,
            commands::reset_all_settings,
            commands::get_platform,
            commands::get_device_env,
            commands::set_orientation_lock,
            commands::set_immersive,
            commands::set_keep_screen_on,
            commands::check_notification_permission,
            commands::request_notification_permission,
            commands::upsert_reader_session,
            commands::clear_reader_session,
            commands::get_crash_recovery_session,
            commands::log_client_error,
            commands::list_diagnostic_logs,
            commands::clear_diagnostic_logs,
            commands::export_diagnostic_logs,
            commands::save_diagnostic_logs_file,
            commands::get_network_providers,
            commands::test_doh_provider,
            commands::test_proxy,
            commands::sync_get_status,
            commands::sync_start_sender,
            commands::sync_cancel,
            commands::sync_host_respond,
            commands::sync_connect_qr,
            commands::sync_connect_pin,
            commands::sync_receiver_confirm,
            commands::get_app_version,
            commands::get_cached_app_release,
            commands::check_app_release,
            commands::open_release_url,
            commands::download_and_install_update,
            commands::cache_info,
            commands::list_cache_by_source,
            commands::list_cache_by_manga,
            commands::clear_cache_by_source,
            commands::clear_cache_by_manga,
            commands::purge_chapter_page_cache,
            commands::purge_manga_page_cache,
            commands::purge_all_page_cache,
            commands::clear_image_cache,
            commands::list_saved_sources,
            commands::add_saved_source,
            commands::update_saved_source,
            commands::delete_saved_source,
            commands::browse_saved_source,
            commands::browse_catalog_url,
            commands::get_web_filter_schema,
            commands::search_saved_sources,
            commands::search_saved_sources_stream,
            commands::pick_and_import_cbz,
            commands::import_cbz_paths,
            commands::begin_cbz_upload,
            commands::append_cbz_chunk,
            commands::finish_cbz_upload,
            commands::detect_tachibk_paths,
            commands::preview_tachibk_backup,
            commands::preview_tachibk_upload,
            commands::discard_tachibk_upload,
            commands::import_tachibk_backup,
            commands::rtmaga_backup_export,
            commands::rtmaga_backup_pick_preview,
            commands::rtmaga_backup_preview_path,
            commands::rtmaga_backup_discard_temp,
            commands::rtmaga_backup_import,
            commands::download_reader_image,
            commands::set_manga_cover_from_page,
            commands::detect_chapter_layout,
            commands::ai_get_status,
            commands::ai_set_tier,
            commands::ai_download_tier2,
            commands::ai_download_nmt_packs,
            commands::ai_delete_nmt_pack,
            commands::ai_pause_download,
            commands::ai_cancel_download,
            commands::ai_delete_tier2,
            commands::ai_translate_page,
            commands::ai_set_engine,
            commands::ai_get_series_context,
            commands::ai_save_series_context,
            commands::ai_rescan_series_context,
            commands::ai_list_glossary,
            commands::ai_upsert_glossary_entry,
            commands::ai_delete_glossary_entry,
            commands::ai_cancel_jobs,
            commands::ai_hard_unload_and_purge,
            commands::build_feedback_report,
            commands::save_feedback_report_file,
            commands::list_extension_repos,
            commands::add_extension_repo,
            commands::refresh_extension_repo,
            commands::remove_extension_repo,
            commands::list_installed_extensions,
            commands::import_extension_from_url,
            commands::import_extension_from_file,
            commands::set_extension_enabled,
            commands::remove_installed_extension,
            commands::extension_catalog,
            commands::extension_search,
            commands::extension_manga_details,
            commands::extension_chapters,
            commands::extension_pages,
            commands::unload_idle_extension_runtimes,
            commands::update_reading_progress_notification,
            commands::dismiss_reading_progress_notification,
            commands::take_pending_reading_notification_action,
            commands::save_flex_card_media,
            commands::copy_flex_card_to_clipboard,
            commands::share_flex_card_media,
        ]);

    match builder.build(tauri::generate_context!()) {
        Ok(app) => app.run(|handle, event| handle_run_event(handle, &event)),
        Err(err) => {
            tracing::error!(%err, "error while building RtMaga application");
            #[cfg(all(target_os = "windows", not(test)))]
            show_windows_startup_error(&err.to_string());
        }
    }
}

fn handle_run_event(handle: &tauri::AppHandle, event: &tauri::RunEvent) {
    let should_purge = matches!(
        event,
        tauri::RunEvent::Exit
            | tauri::RunEvent::ExitRequested { .. }
            | tauri::RunEvent::WindowEvent {
                event: tauri::WindowEvent::CloseRequested { .. } | tauri::WindowEvent::Destroyed,
                ..
            }
    );
    if should_purge
        && let Some(state) = handle.try_state::<Arc<AppState>>()
        && !state.db.pool().is_closed()
    {
        let images = state.images.clone();
        let chapters = state.chapters.clone();
        let catalogs = state.catalogs.clone();
        let state_ref = Arc::clone(&state);
        let handle_clone = handle.clone();
        let _ = tauri::async_runtime::block_on(async move {
            let _ = state_ref
                .ai
                .hard_unload_and_purge(Some(&handle_clone))
                .await;
            let _ = state_ref.ext_runtime.unload_all(Some(&handle_clone)).await;
            state_ref.registry.shutdown_tier3().await;
            chapters.invalidate_all();
            catalogs.invalidate_all();
            images.clear_all_chapter_pages().await
        });
    }
}

fn spawn_startup_cover_warmup(state_for_covers: Arc<AppState>) {
    tauri::async_runtime::spawn(async move {
        tokio::time::sleep(std::time::Duration::from_millis(250)).await;
        state_for_covers.images.warm_covers_from_disk(120).await;

        tokio::time::sleep(std::time::Duration::from_millis(900)).await;
        let mut targets: Vec<cache::CoverHydrationTarget> = Vec::new();
        if let Ok(manga_rows) = state_for_covers.db.list_targets_for_updates().await {
            for row in manga_rows {
                if let Some(ref raw_cover) = row.cover_url
                    && let Ok(cover_url) = url::Url::parse(raw_cover)
                    && matches!(cover_url.scheme(), "http" | "https")
                {
                    let referer = url::Url::parse(&row.url).unwrap_or_else(|_| cover_url.clone());
                    targets.push(cache::CoverHydrationTarget {
                        cover_url,
                        referer,
                        site: Some(row.site),
                        manga_id: Some(row.id),
                    });
                }
            }
        }
        if let Ok(sources) = state_for_covers
            .db
            .list_saved_sources(repo::sources::VisibilityFilter::All)
            .await
        {
            for src in sources {
                if let Some(ref raw_icon) = src.icon_url
                    && let Ok(icon_url) = url::Url::parse(raw_icon)
                    && matches!(icon_url.scheme(), "http" | "https")
                {
                    let referer =
                        url::Url::parse(&src.base_url).unwrap_or_else(|_| icon_url.clone());
                    let host = referer
                        .host_str()
                        .map(|h| h.trim_start_matches("www.").to_ascii_lowercase());
                    targets.push(cache::CoverHydrationTarget {
                        cover_url: icon_url,
                        referer,
                        site: host,
                        manga_id: None,
                    });
                }
            }
        }
        if !targets.is_empty() {
            state_for_covers
                .images
                .spawn_batch_cover_hydration(state_for_covers.registry.http().clone(), targets);
        }
    });
}

fn setup_app(app: &mut tauri::App) -> Result<(), Box<dyn std::error::Error>> {
    let data_dir = app.path().app_local_data_dir()?;
    let db_path = data_dir.join("rtmaga.db");
    let cache_dir = data_dir.join("cache").join("img");
    let crash_file = data_dir.join("crash_last.txt");
    install_panic_hook(crash_file.clone());

    let startup_ts = repo::now_unix_secs();
    let app_handle_init = app.handle().clone();
    let app_state = match tauri::async_runtime::block_on(init_app_state(
        app_handle_init,
        data_dir,
        &db_path,
        cache_dir,
        &crash_file,
    )) {
        Ok(state) => state,
        Err(err) => {
            let report = format!("startup initialization failed: {err}");
            if let Some(parent) = crash_file.parent() {
                let _ = std::fs::create_dir_all(parent);
            }
            let _ = std::fs::write(&crash_file, repo::diagnostics::redact_sensitive(&report));
            return Err(Box::new(err));
        }
    };

    let handle = app.handle().clone();
    let handle_for_release = app.handle().clone();
    let handle_for_ext_reaper = app.handle().clone();
    let state_for_bg = Arc::clone(&app_state);
    let state_for_release = Arc::clone(&app_state);
    let state_for_maintenance = Arc::clone(&app_state);
    let state_for_ext_reaper = Arc::clone(&app_state);
    let cache_root_for_cleanup = app.path().app_cache_dir().ok();
    app.manage(app_state);

    // Warm persistent covers & favicons into RAM shortly after first paint so Library, Bookmarks,
    // History, Notifications, Random, and Sources render thumbnails instantaneously.
    spawn_startup_cover_warmup(Arc::clone(&state_for_maintenance));

    // Run non-critical startup hygiene asynchronously after first-frame render so app launch
    // never blocks on disk sweeps or SQLite WAL checkpoints.
    tauri::async_runtime::spawn(async move {
        tokio::time::sleep(std::time::Duration::from_millis(1500)).await;
        let _ = state_for_maintenance
            .ext_runtime
            .purge_stale_temp_dirs(std::time::Duration::from_secs(60))
            .await;
        let _ = tokio::fs::remove_dir_all(
            state_for_maintenance
                .data_dir
                .join("cache")
                .join("tier3_tmp"),
        )
        .await;
        state_for_maintenance
            .images
            .clear_stale_chapter_pages_before(startup_ts)
            .await;

        match state_for_maintenance
            .db
            .prune_stale_manga(STALE_MANGA_RETENTION_DAYS)
            .await
        {
            Ok(pruned_ids) if !pruned_ids.is_empty() => {
                for pid in &pruned_ids {
                    let _ = state_for_maintenance.images.clear_by_manga(*pid).await;
                }
                info!(
                    removed = pruned_ids.len(),
                    "pruned stale manga entries and cached images"
                );
            }
            Err(err) => warn!(%err, "failed to prune stale manga entries"),
            _ => {}
        }
    });

    if let Some(cache_root) = cache_root_for_cleanup {
        tauri::async_runtime::spawn(async move {
            app_release::cleanup_stale_installers(cache_root).await;
        });
    }

    tauri::async_runtime::spawn(async move {
        updater::restart_background_loop(handle, state_for_bg).await;
    });
    services::extension_runtime::spawn_idle_reaper(handle_for_ext_reaper, state_for_ext_reaper);
    app_release::spawn_startup_check(handle_for_release, state_for_release);

    #[cfg(desktop)]
    if let Some(window) = app.get_webview_window("main") {
        window_bounds::attach_resize_guard(&window);
        if let Err(err) = window.set_fullscreen(true) {
            warn!(%err, "failed to enter default desktop fullscreen mode on startup");
        }
    }

    Ok(())
}

async fn init_app_state(
    app_handle: tauri::AppHandle,
    data_dir: std::path::PathBuf,
    db_path: &std::path::Path,
    cache_dir: std::path::PathBuf,
    crash_file: &std::path::Path,
) -> Result<Arc<AppState>, error::AppError> {
    let db = Database::open(db_path).await?;
    import_pending_crash_file(&db, crash_file).await;
    let proxy_key = db.load_or_init_proxy_secret().await?;
    let settings = db.load_settings().await?;
    let policy = HttpPolicy {
        max_conn_per_host: usize::from(settings.sources.max_conn_per_host),
        doh: settings.doh.clone(),
        proxy: settings.proxy.clone(),
        speed_limit_kbps: settings.sources.speed_limit_kbps,
        ..HttpPolicy::default()
    };
    let http = match HttpClient::with_policy(policy) {
        Ok(client) => client,
        Err(err) => {
            warn!(
                %err,
                "failed to initialize HTTP client with saved policy; falling back to defaults"
            );
            HttpClient::new().map_err(error::AppError::from)?
        }
    };

    let profiles = SqliteProfileStore::new(db.clone());
    profiles.warm_cache().await;
    let tier3: Arc<dyn mangacore::Tier3BrowserBackend> = {
        #[cfg(target_os = "android")]
        {
            let staging_dir = data_dir.join("cache").join("tier3_tmp");
            Arc::new(android_webview::AndroidWebViewBackend::new(
                app_handle,
                staging_dir,
            ))
        }
        #[cfg(not(target_os = "android"))]
        {
            let _ = app_handle;
            mangacore::default_tier3_backend()
        }
    };
    let registry = Registry::with_adaptive(http, Arc::new(profiles.clone()), tier3);
    let images = ImageCache::new(cache_dir, db.clone()).await?;

    Ok(AppState::new(
        data_dir, db, profiles, registry, images, settings, proxy_key,
    ))
}

#[cfg(all(target_os = "windows", not(test)))]
fn show_windows_startup_error(detail: &str) {
    use std::ffi::c_void;

    const MB_ICONERROR: u32 = 0x0000_0010;

    #[link(name = "user32")]
    unsafe extern "system" {
        fn MessageBoxW(hwnd: *mut c_void, text: *const u16, caption: *const u16, utype: u32)
        -> i32;
    }

    let safe_detail =
        repo::diagnostics::scrub_personal_paths(&repo::diagnostics::redact_sensitive(detail));
    let body: Vec<u16> = format!(
        "RtMaga could not open its local data store and cannot start.\n\nDetails: {safe_detail}\n"
    )
    .encode_utf16()
    .chain(std::iter::once(0))
    .collect();
    let caption: Vec<u16> = "RtMaga — Startup Error\0".encode_utf16().collect();

    // SAFETY: Both UTF-16 slices are NUL-terminated and outlive the synchronous modal call; a null HWND creates a top-level dialog.
    unsafe {
        let _ = MessageBoxW(
            std::ptr::null_mut(),
            body.as_ptr(),
            caption.as_ptr(),
            MB_ICONERROR,
        );
    }
}

fn install_panic_hook(crash_file: std::path::PathBuf) {
    let default_hook = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        let payload = info
            .payload()
            .downcast_ref::<&str>()
            .map(|s| (*s).to_owned())
            .or_else(|| info.payload().downcast_ref::<String>().cloned())
            .unwrap_or_else(|| "unexpected panic".to_owned());
        let location = info.location().map_or_else(
            || "unknown location".to_owned(),
            |loc| format!("{}:{}:{}", loc.file(), loc.line(), loc.column()),
        );
        let report = format!("panic at {location}: {payload}");
        let _ = std::fs::write(&crash_file, repo::diagnostics::redact_sensitive(&report));
        default_hook(info);
    }));
}

async fn import_pending_crash_file(db: &Database, crash_file: &std::path::Path) {
    if let Ok(contents) = tokio::fs::read_to_string(crash_file).await {
        let trimmed = contents.trim();
        if !trimmed.is_empty() {
            let _ = db
                .record_diagnostic_log(&repo::diagnostics::NewDiagnosticLog {
                    level: "crash".to_owned(),
                    category: "internal".to_owned(),
                    message: "Previous session ended with an unhandled crash".to_owned(),
                    detail: Some(trimmed.to_owned()),
                    stack_trace: Some(trimmed.to_owned()),
                    ..repo::diagnostics::NewDiagnosticLog::default()
                })
                .await;
        }
        let _ = tokio::fs::remove_file(crash_file).await;
    }
}

fn init_logging() {
    let filter = EnvFilter::try_from_default_env()
        .unwrap_or_else(|_| EnvFilter::new("rtmaga_lib=info,mangacore=info"));
    let _ = tracing_subscriber::fmt().with_env_filter(filter).try_init();
}
