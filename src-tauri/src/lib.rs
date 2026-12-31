// Copyright (c) 2025-2026 RtMaga (DUXGVEB)
// SPDX-License-Identifier: AGPL-3.0-only

mod android_ai;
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

use std::sync::Arc;

use mangacore::{HttpClient, HttpPolicy, Registry};
use tauri::{Emitter, Manager};
use tracing::{info, warn};
use tracing_subscriber::EnvFilter;

use crate::cache::ImageCache;
use crate::repo::Database;
use crate::repo::site_profiles::SqliteProfileStore;
use crate::services::{app_release, updater};
use crate::state::AppState;

const STALE_MANGA_RETENTION_DAYS: i64 = 30;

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
        .plugin(tauri_plugin_opener::init())
        .plugin(android_installer::init_plugin())
        .plugin(android_env::init_plugin())
        .plugin(android_notifications::init_plugin())
        .plugin(android_webview::init_plugin())
        .plugin(android_ai::init_plugin());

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
        .register_asynchronous_uri_scheme_protocol("bgmedia", |ctx, request, responder| {
            let app = ctx.app_handle().clone();
            let uri = request.uri().to_string();
            let range_header = request
                .headers()
                .get("range")
                .and_then(|v| v.to_str().ok())
                .map(str::to_owned);
            tauri::async_runtime::spawn(async move {
                let state = app.state::<Arc<AppState>>();
                let response = services::background::handle_protocol_request(
                    &state,
                    &uri,
                    range_header.as_deref(),
                )
                .await;
                responder.respond(response);
            });
        })
        .setup(setup_app)
        .invoke_handler(tauri::generate_handler![
            commands::render_qr_svg,
            commands::save_flexcard_image,
            commands::import_manga_from_url,
            commands::cancel_manga_download,
            commands::retry_chapter_download,
            commands::get_offline_chapter,
            commands::find_library_manga_by_url,
            commands::get_manga,
            commands::open_manual_verification,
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
            commands::set_manga_reader_settings,
            commands::mark_manga_detected_webtoon,
            commands::read_clipboard_text,
            commands::share_text,
            commands::open_external_url,
            commands::list_notifications,
            commands::mark_notification_read,
            commands::mark_all_notifications_read,
            commands::delete_notification,
            commands::clear_notifications,
            commands::check_updates_now,
            commands::cancel_update_check,
            commands::get_background_permissions_status,
            commands::open_battery_optimization_settings,
            commands::set_app_frame_rate_cap,
            commands::get_android_power_save_mode,
            commands::sync_background_update_schedule,
            commands::get_settings,
            commands::set_settings,
            commands::reset_settings_section,
            commands::reset_all_settings,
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
            commands::storage_overview,
            commands::list_storage_manga,
            commands::list_storage_sources,
            commands::clear_all_library_manga,
            commands::clear_all_saved_sources,
            commands::list_saved_sources,
            commands::add_saved_source,
            commands::update_saved_source,
            commands::delete_saved_source,
            commands::browse_saved_source,
            commands::browse_catalog_url,
            commands::get_web_filter_schema,
            commands::search_saved_sources_stream,
            commands::cancel_saved_sources_search,
            commands::begin_cbz_upload,
            commands::append_cbz_chunk,
            commands::finish_cbz_upload,
            commands::preview_tachibk_upload,
            commands::discard_tachibk_upload,
            commands::import_tachibk_backup,
            commands::rtmaga_backup_export,
            commands::rtmaga_backup_pick_preview,
            commands::rtmaga_backup_discard_temp,
            commands::rtmaga_backup_import,
            commands::download_reader_image,
            commands::set_manga_cover_from_page,
            commands::detect_chapter_layout,
            commands::build_feedback_report,
            commands::save_feedback_report_file,
            commands::submit_source_or_extension_url,
            commands::resolve_extension_url,
            commands::list_extension_url_history,
            commands::open_extension_url_history,
            commands::delete_extension_url_history,
            commands::import_selected_extension_sources,
            commands::update_reading_progress_notification,
            commands::sync_reading_notification_channel,
            commands::dismiss_reading_progress_notification,
            commands::take_pending_reading_notification_action,
            commands::pick_custom_background,
            commands::commit_custom_background_video,
            commands::commit_custom_background_image,
            commands::discard_staged_background,
            commands::clear_custom_background,
            commands::open_network_settings,
            commands::solve_host_challenge,
            commands::confirm_host_challenge,
            commands::open_host_login,
            commands::list_host_login_sessions,
            commands::logout_host_login_session,
            commands::clear_all_host_login_sessions,
            commands::get_host_read_mode,
            commands::set_host_read_mode,
            commands::clear_host_read_mode,
            commands::open_webview_reader,
            commands::record_webview_reader_progress,
            commands::start_chapter_extraction,
            commands::cancel_chapter_extraction,
            commands::set_extraction_notify_on_done,
            commands::list_active_extraction_jobs,
            commands::check_chapter_ready_for_read,
            commands::update_reader_prefetch_window,
            commands::report_reader_scroll_ratio,
            commands::set_reader_foreground_state,
            commands::discover_manga_urls_stream,
            commands::cancel_manga_url_discovery,
            commands::translate_manga_page,
            commands::translate_manga_pages_batch,
            commands::cancel_ai_translation_jobs,
            commands::translate_webview_snapshot,
            commands::cancel_webview_snapshot_translate,
            commands::update_reader_webview_overlay,
            commands::resume_reader_webview,
            commands::bake_translated_page_image,
            commands::get_ai_translation_capabilities,
            commands::manage_local_nmt_model,
            commands::manage_local_ocr_model,
            commands::manage_local_ner_model,
            commands::manage_local_slm_model,
            commands::fetch_ai_provider_models,
            commands::manage_ai_manga_glossary,
            commands::set_manga_translation_prefs,
            commands::clear_ai_translation_cache,
            commands::notify_network_changed,
            commands::get_engine_tune_state,
            commands::save_manga_pinned_engine,
            commands::preview_engine_level_change,
            commands::confirm_engine_level_change,
            commands::undo_engine_level_change,
            commands::open_report_wrong_picker,
            commands::run_report_wrong_filter_search,
            commands::confirm_report_wrong_rule,
            commands::restore_previous_engine_rule,
            commands::force_stop_engine_tune,
            commands::set_engine_tune_captcha_paused,
            commands::set_chapter_canvas_html_only,
            commands::consume_engine_tune_recovery_notice,
        ]);

    match builder.build(tauri::generate_context!()) {
        Ok(app) => app.run(|handle, event| handle_run_event(handle, &event)),
        Err(err) => {
            tracing::error!(%err, "error while building RtMaga application");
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
        let _ = &state;
        let catalogs = state.catalogs.clone();
        let state_ref = Arc::clone(&state);
        let _ = tauri::async_runtime::block_on(async move {
            services::url_manga::purge_all_transient_offline_chapters(&state_ref).await;
            state_ref.registry.shutdown_tier3().await;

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
        let mut targets =
            services::url_manga::collect_remote_cover_targets(&state_for_covers).await;
        targets.extend(services::sources::collect_source_icon_targets(&state_for_covers).await);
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
    let handle_for_maintenance = app.handle().clone();
    let handle_for_release = app.handle().clone();
    let state_for_bg = Arc::clone(&app_state);
    let state_for_release = Arc::clone(&app_state);
    let state_for_maintenance = Arc::clone(&app_state);
    let initial_settings = app_state.settings.try_read().ok().map(|g| g.clone());
    app.manage(app_state);
    if let Some(settings) = initial_settings {
        let _ = app.emit("settings://changed", &settings);
    }
    let cache_root_for_cleanup = app.path().app_cache_dir().ok();

    spawn_startup_cover_warmup(Arc::clone(&state_for_maintenance));
    drop(tauri::async_runtime::spawn_blocking(
        mangacore::warmup_static_parsers,
    ));

    tauri::async_runtime::spawn(async move {
        tokio::time::sleep(std::time::Duration::from_millis(1500)).await;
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

        services::url_manga::purge_all_transient_offline_chapters(&state_for_maintenance).await;
        services::ai_translate::cleanup_ai_temp_dir(
            &handle_for_maintenance,
            &state_for_maintenance,
        )
        .await;
        let _ = state_for_maintenance
            .db
            .prune_stale_ai_cache_schema(mangacore::ai_translate::AI_PIPELINE_SCHEMA_VERSION)
            .await;
        services::extraction_jobs::startup_recover_extraction_jobs(
            &handle_for_maintenance,
            &state_for_maintenance,
        )
        .await;
        services::engine_tune::startup_recover_engine_tune(&state_for_maintenance).await;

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

    spawn_startup_updater_and_native_sync(handle, state_for_bg);
    app_release::spawn_startup_check(handle_for_release, state_for_release);

    Ok(())
}

fn spawn_startup_updater_and_native_sync(handle: tauri::AppHandle, state_for_bg: Arc<AppState>) {
    tauri::async_runtime::spawn(async move {
        let initial = state_for_bg.current_settings().await;
        let fps = initial.accessibility.battery_saver.target_fps();
        let sched_payload = android_env::UpdateSchedulePayload {
            enabled: initial.updates.enabled,
            interval_hours: initial.updates.interval_hours,
            wifi_only: initial.updates.background_network
                == settings::BackgroundNetworkPolicy::WifiOnly,
            battery_saver: initial.is_battery_saver_active(),
            data_dir: state_for_bg.data_dir.to_string_lossy().into_owned(),
        };
        let handle_native = handle.clone();
        tokio::task::spawn_blocking(move || {
            let _ = android_env::set_app_frame_rate_cap(&handle_native, fps);
            let _ = android_env::sync_background_update_schedule(&handle_native, &sched_payload);
        });
        updater::restart_background_loop(handle, state_for_bg).await;
    });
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
        max_conn_per_host: usize::from(settings.effective_max_conn_per_host()),
        doh: settings.doh.clone(),
        proxy: settings.proxy.clone(),
        speed_limit_kbps: settings.effective_speed_limit_kbps(),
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

    let now_secs = repo::now_unix_secs();
    if let Ok(saved_clearances) = db.load_active_host_clearance_cookies().await {
        for row in saved_clearances {
            let remaining = row.expires_at.saturating_sub(now_secs);
            if remaining > 0 {
                let ttl = std::time::Duration::from_secs(u64::try_from(remaining).unwrap_or(3600));
                http.set_clearance(&row.domain, &row.user_agent, &row.cookies_header, ttl);
            }
        }
    }
    if let Ok(saved_logins) = db.load_active_host_login_sessions().await {
        for session in saved_logins {
            http.set_login_session(session);
        }
    }

    let profiles = SqliteProfileStore::new(db.clone());
    profiles.warm_cache().await;
    let staging_dir = data_dir.join("cache").join("tier3_tmp");
    let tier3: Arc<dyn mangacore::Tier3BrowserBackend> =
        Arc::new(android_webview::AndroidWebViewBackend::new(
            app_handle,
            staging_dir,
            data_dir.clone(),
            db.clone(),
        ));
    let registry = Registry::with_adaptive(http, Arc::new(profiles.clone()), tier3);
    let images = ImageCache::new(cache_dir, db.clone()).await?;

    Ok(AppState::new(
        data_dir, db, profiles, registry, images, settings, proxy_key,
    ))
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

#[cfg(target_os = "android")]
mod android_log_bridge {
    use std::ffi::{CString, c_char, c_int};
    use std::io::{self, Write};

    unsafe extern "C" {
        fn __android_log_write(prio: c_int, tag: *const c_char, text: *const c_char) -> c_int;
    }

    pub(super) struct AndroidLogWriter {
        buf: Vec<u8>,
    }

    impl AndroidLogWriter {
        pub(super) fn new() -> Self {
            Self {
                buf: Vec::with_capacity(256),
            }
        }

        fn flush_line(&mut self) {
            if self.buf.is_empty() {
                return;
            }
            let text = String::from_utf8_lossy(&self.buf);
            let trimmed = text.trim();
            if !trimmed.is_empty() {
                let prio: c_int = if trimmed.contains(" ERROR ") {
                    6
                } else if trimmed.contains(" WARN ") {
                    5
                } else if trimmed.contains(" DEBUG ") {
                    3
                } else {
                    4
                };
                if let (Ok(tag), Ok(msg)) = (
                    CString::new("RtMagaRust"),
                    CString::new(trimmed.replace('\0', " ")),
                ) {
                    #[expect(
                        unsafe_code,
                        clippy::undocumented_unsafe_blocks,
                        reason = "FFI call to Android NDK liblog __android_log_write with valid NUL-terminated CStrings"
                    )]
                    unsafe {
                        __android_log_write(prio, tag.as_ptr(), msg.as_ptr());
                    }
                }
            }
            self.buf.clear();
        }
    }

    impl Write for AndroidLogWriter {
        fn write(&mut self, data: &[u8]) -> io::Result<usize> {
            for &b in data {
                if b == b'\n' {
                    self.flush_line();
                } else if self.buf.len() < 3500 {
                    self.buf.push(b);
                }
            }
            Ok(data.len())
        }

        fn flush(&mut self) -> io::Result<()> {
            self.flush_line();
            Ok(())
        }
    }

    impl Drop for AndroidLogWriter {
        fn drop(&mut self) {
            self.flush_line();
        }
    }
}

fn init_logging() {
    let filter = EnvFilter::try_from_default_env()
        .unwrap_or_else(|_| EnvFilter::new("rtmaga_lib=info,mangacore=info"));
    #[cfg(target_os = "android")]
    {
        let _ = tracing_subscriber::fmt()
            .with_env_filter(filter)
            .with_ansi(false)
            .with_writer(android_log_bridge::AndroidLogWriter::new)
            .try_init();
    }
    #[cfg(not(target_os = "android"))]
    {
        let _ = tracing_subscriber::fmt().with_env_filter(filter).try_init();
    }
}

#[cfg(target_os = "android")]
mod android_bg_updater_jni {
    use std::path::PathBuf;

    use jni::JNIEnv;
    use jni::objects::{JClass, JString};
    use jni::sys::jstring;

    #[unsafe(no_mangle)]
    #[expect(
        unreachable_pub,
        reason = "JNI symbol exported dynamically in cdylib for Android ChapterUpdateWorker"
    )]
    pub extern "system" fn Java_com_rtmaga_reader_ChapterUpdateWorker_nativeRunBackgroundUpdateCheck<
        'local,
    >(
        mut env: JNIEnv<'local>,
        _class: JClass<'local>,
        data_dir: JString<'local>,
    ) -> jstring {
        let dir_str: String = env
            .get_string(&data_dir)
            .map(Into::into)
            .unwrap_or_default();
        let json = if dir_str.trim().is_empty() {
            "{}".to_owned()
        } else {
            let rt = tokio::runtime::Builder::new_current_thread()
                .enable_all()
                .build();
            match rt {
                Ok(runtime) => {
                    let summary = runtime.block_on(
                        crate::services::updater::run_background_update_check_headless(
                            PathBuf::from(dir_str),
                        ),
                    );
                    serde_json::to_string(&summary).unwrap_or_else(|_| "{}".to_owned())
                }
                Err(_) => "{}".to_owned(),
            }
        };
        env.new_string(json)
            .map_or(std::ptr::null_mut(), JString::into_raw)
    }

    #[unsafe(no_mangle)]
    #[expect(
        unreachable_pub,
        reason = "JNI symbol exported dynamically in cdylib for Android ChapterUpdateWorker"
    )]
    pub extern "system" fn Java_com_rtmaga_reader_ChapterUpdateWorker_nativeCancelBackgroundUpdateCheck<
        'local,
    >(
        _env: JNIEnv<'local>,
        _class: JClass<'local>,
    ) {
        crate::services::updater::cancel_background_update_check_headless();
    }
}
