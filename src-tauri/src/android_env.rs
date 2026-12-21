#![expect(
    dead_code,
    reason = "legacy Tier 1 JNI structs retained for compatibility"
)]

use serde::{Deserialize, Serialize};
use tauri::AppHandle;

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct DeviceInsets {
    pub cutout_top: u16,
    pub cutout_bottom: u16,
    pub cutout_left: u16,
    pub cutout_right: u16,
    pub gesture_left: u16,
    pub gesture_right: u16,
    pub ime_bottom: u16,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub(crate) struct DeviceEnvInfo {
    pub platform: String,
    pub sdk_int: u32,
    pub manufacturer: String,
    pub model: String,
    pub skin: String,
    pub real_device_name: String,
    pub orientation: String,
    pub orientation_lock: String,
    pub viewport_width_dp: u32,
    pub viewport_height_dp: u32,
    pub immersive: bool,
    pub insets: DeviceInsets,
}

impl Default for DeviceEnvInfo {
    fn default() -> Self {
        Self {
            platform: "android".to_owned(),
            sdk_int: 0,
            manufacturer: String::new(),
            model: String::new(),
            skin: "aosp".to_owned(),
            real_device_name: detect_os_device_name(),
            orientation: "portrait".to_owned(),
            orientation_lock: "auto".to_owned(),
            viewport_width_dp: 0,
            viewport_height_dp: 0,
            immersive: false,
            insets: DeviceInsets::default(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub(crate) struct NotificationPermissionInfo {
    pub granted: bool,
    pub can_request: bool,
}

impl Default for NotificationPermissionInfo {
    fn default() -> Self {
        Self {
            granted: true,
            can_request: false,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct OrientationLockReply {
    pub ok: bool,
    pub mode: String,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub(crate) struct SafExportReply {
    pub cancelled: bool,
    pub uri: Option<String>,
    pub bytes: u64,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub(crate) struct SafPickReply {
    pub cancelled: bool,
    pub path: Option<String>,
    pub display_name: Option<String>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub(crate) struct GallerySaveReply {
    pub saved_path: String,
    pub uri: Option<String>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub(crate) struct BackgroundPickReply {
    pub cancelled: bool,
    pub temp_path: Option<String>,
    pub media_kind: Option<String>,
    pub mime_type: Option<String>,
    pub ext: Option<String>,
    pub width: u32,
    pub height: u32,
    pub fps: Option<f32>,
    pub size_bytes: u64,
}

pub(crate) fn detect_os_device_name() -> String {
    std::env::var("HOSTNAME")
        .ok()
        .map(|s| s.trim().to_owned())
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| "Android Device".to_owned())
}

pub(crate) fn resolve_display_device_name(
    app: Option<&AppHandle>,
    custom_override: Option<&str>,
) -> String {
    if let Some(custom) = custom_override.map(str::trim).filter(|s| !s.is_empty()) {
        return custom.chars().take(48).collect();
    }
    if let Some(handle) = app
        && let Ok(env) = get_device_env(handle)
        && !env.real_device_name.trim().is_empty()
    {
        return env.real_device_name;
    }
    detect_os_device_name()
}

mod imp {
    use std::path::Path;

    use serde::Deserialize;
    use tauri::plugin::{Builder as PluginBuilder, PluginHandle, TauriPlugin};
    use tauri::{AppHandle, Manager, Runtime};

    use super::{
        BackgroundPickReply, DeviceEnvInfo, GallerySaveReply, NotificationPermissionInfo,
        OrientationLockReply, SafExportReply, SafPickReply,
    };
    use crate::error::AppError;

    #[derive(Debug, Deserialize)]
    struct SendNotifReply {
        sent: bool,
    }

    #[derive(Debug, Deserialize)]
    struct ClipboardTextReply {
        text: Option<String>,
    }

    struct DeviceEnvState<R: Runtime>(PluginHandle<R>);
    pub(crate) fn init_plugin<R: Runtime>() -> TauriPlugin<R> {
        PluginBuilder::new("device_env")
            .setup(|app, api| {
                let handle = api.register_android_plugin("com.rtmaga.reader", "DeviceEnvPlugin")?;
                app.manage(DeviceEnvState(handle));
                Ok(())
            })
            .build()
    }

    pub(crate) fn get_device_env(app: &AppHandle) -> Result<DeviceEnvInfo, AppError> {
        let state = app.state::<DeviceEnvState<tauri::Wry>>();
        state
            .0
            .run_mobile_plugin("getDeviceEnv", serde_json::json!({}))
            .map_err(|e| AppError::Internal {
                message: format!("failed to query Android device environment: {e}"),
            })
    }

    pub(crate) fn set_orientation_lock(
        app: &AppHandle,
        mode: &str,
    ) -> Result<OrientationLockReply, AppError> {
        let state = app.state::<DeviceEnvState<tauri::Wry>>();
        state
            .0
            .run_mobile_plugin("setOrientationLock", serde_json::json!({ "mode": mode }))
            .map_err(|e| AppError::Internal {
                message: format!("failed to set Android orientation lock: {e}"),
            })
    }

    #[expect(
        clippy::fn_params_excessive_bools,
        reason = "mirrors Android immersive toggle IPC argument"
    )]
    pub(crate) fn set_immersive(app: &AppHandle, enabled: bool) -> Result<(), AppError> {
        let state = app.state::<DeviceEnvState<tauri::Wry>>();
        let _: serde_json::Value = state
            .0
            .run_mobile_plugin("setImmersive", serde_json::json!({ "enabled": enabled }))
            .map_err(|e| AppError::Internal {
                message: format!("failed to update Android immersive mode: {e}"),
            })?;
        Ok(())
    }

    #[expect(
        clippy::fn_params_excessive_bools,
        reason = "mirrors Android keep-screen-on toggle IPC argument"
    )]
    pub(crate) fn set_keep_screen_on(app: &AppHandle, enabled: bool) -> Result<(), AppError> {
        let state = app.state::<DeviceEnvState<tauri::Wry>>();
        let _: serde_json::Value = state
            .0
            .run_mobile_plugin("setKeepScreenOn", serde_json::json!({ "enabled": enabled }))
            .map_err(|e| AppError::Internal {
                message: format!("failed to update Android keep-screen-on flag: {e}"),
            })?;
        Ok(())
    }

    pub(crate) fn check_notification_permission(
        app: &AppHandle,
    ) -> Result<NotificationPermissionInfo, AppError> {
        let state = app.state::<DeviceEnvState<tauri::Wry>>();
        state
            .0
            .run_mobile_plugin("checkNotificationPermission", serde_json::json!({}))
            .map_err(|e| AppError::Internal {
                message: format!("failed to check Android notification permission: {e}"),
            })
    }

    pub(crate) fn request_notification_permission(
        app: &AppHandle,
    ) -> Result<NotificationPermissionInfo, AppError> {
        let state = app.state::<DeviceEnvState<tauri::Wry>>();
        state
            .0
            .run_mobile_plugin("requestNotificationPermission", serde_json::json!({}))
            .map_err(|e| AppError::Internal {
                message: format!("failed to request Android notification permission: {e}"),
            })
    }

    pub(crate) fn send_android_notification(
        app: &AppHandle,
        title: &str,
        body: &str,
        notification_id: i32,
    ) -> bool {
        let state = app.state::<DeviceEnvState<tauri::Wry>>();
        state
            .0
            .run_mobile_plugin::<SendNotifReply>(
                "sendLocalNotification",
                serde_json::json!({
                    "title": title,
                    "body": body,
                    "notificationId": notification_id
                }),
            )
            .is_ok_and(|r| r.sent)
    }

    pub(crate) fn read_clipboard_text(app: &AppHandle) -> Result<Option<String>, AppError> {
        let state = app.state::<DeviceEnvState<tauri::Wry>>();
        let reply: ClipboardTextReply = state
            .0
            .run_mobile_plugin("readClipboardText", serde_json::json!({}))
            .map_err(|e| AppError::Internal {
                message: format!("failed to read Android clipboard: {e}"),
            })?;
        Ok(reply.text.and_then(|raw| {
            let trimmed = raw.trim();
            if trimmed.is_empty() {
                None
            } else {
                Some(trimmed.to_owned())
            }
        }))
    }

    pub(crate) fn export_backup_saf(
        app: &AppHandle,
        temp_path: &Path,
        file_name: &str,
        mime_type: &str,
    ) -> Result<SafExportReply, AppError> {
        let state = app.state::<DeviceEnvState<tauri::Wry>>();
        state
            .0
            .run_mobile_plugin(
                "exportBackupSaf",
                serde_json::json!({
                    "tempPath": temp_path.to_string_lossy(),
                    "fileName": file_name,
                    "mimeType": mime_type,
                }),
            )
            .map_err(|e| AppError::Internal {
                message: format!("failed to export backup via Android SAF: {e}"),
            })
    }

    pub(crate) fn pick_backup_saf(app: &AppHandle) -> Result<SafPickReply, AppError> {
        let state = app.state::<DeviceEnvState<tauri::Wry>>();
        state
            .0
            .run_mobile_plugin("pickBackupSaf", serde_json::json!({}))
            .map_err(|e| AppError::Internal {
                message: format!("failed to pick backup via Android SAF: {e}"),
            })
    }

    pub(crate) fn save_image_to_gallery(
        app: &AppHandle,
        temp_path: &Path,
        file_name: &str,
        mime_type: &str,
    ) -> Result<GallerySaveReply, AppError> {
        let state = app.state::<DeviceEnvState<tauri::Wry>>();
        state
            .0
            .run_mobile_plugin(
                "saveImageToGallery",
                serde_json::json!({
                    "tempPath": temp_path.to_string_lossy(),
                    "fileName": file_name,
                    "mimeType": mime_type,
                }),
            )
            .map_err(|e| AppError::Internal {
                message: format!("failed to save image to Android Gallery: {e}"),
            })
    }

    pub(crate) fn open_external_url_android(app: &AppHandle, url: &str) -> Result<(), AppError> {
        let state = app.state::<DeviceEnvState<tauri::Wry>>();
        let _: serde_json::Value = state
            .0
            .run_mobile_plugin("openExternalUrl", serde_json::json!({ "url": url }))
            .map_err(|e| AppError::Internal {
                message: format!("failed to open external browser intent: {e}"),
            })?;
        Ok(())
    }

    pub(crate) fn pick_background_media_saf(
        app: &AppHandle,
    ) -> Result<BackgroundPickReply, AppError> {
        let state = app.state::<DeviceEnvState<tauri::Wry>>();
        state
            .0
            .run_mobile_plugin("pickBackgroundMediaSaf", serde_json::json!({}))
            .map_err(|e| {
                let msg = e.to_string();
                if msg.contains("UNSUPPORTED_FORMAT") || msg.contains("SIZE_EXCEEDED") {
                    AppError::UnsupportedFormat { message: msg }
                } else {
                    AppError::Internal {
                        message: format!("failed to pick background media via Android SAF: {msg}"),
                    }
                }
            })
    }

    pub(crate) fn start_download_keep_alive(app: &AppHandle) {
        if let Some(state) = app.try_state::<DeviceEnvState<tauri::Wry>>() {
            let _: Result<serde_json::Value, _> = state.0.run_mobile_plugin(
                "setDownloadKeepAlive",
                serde_json::json!({ "active": true }),
            );
        }
    }

    pub(crate) fn update_extraction_progress_notification(
        app: &AppHandle,
        job_id: &str,
        title: &str,
        chapter_name: &str,
        pages_saved: u32,
        pages_total: Option<u32>,
        status_hint: Option<&str>,
    ) {
        if let Some(state) = app.try_state::<DeviceEnvState<tauri::Wry>>() {
            let total_i32 = pages_total
                .and_then(|v| i32::try_from(v).ok())
                .unwrap_or(-1);
            let _: Result<serde_json::Value, _> = state.0.run_mobile_plugin(
                "updateExtractionProgressNotification",
                serde_json::json!({
                    "jobId": job_id,
                    "title": title,
                    "chapterName": chapter_name,
                    "pagesSaved": pages_saved,
                    "pagesTotal": total_i32,
                    "statusHint": status_hint.unwrap_or(""),
                }),
            );
        }
    }

    pub(crate) fn send_chapter_ready_notification(
        app: &AppHandle,
        manga_title: &str,
        chapter_name: &str,
        notification_id: i32,
    ) -> bool {
        let Some(state) = app.try_state::<DeviceEnvState<tauri::Wry>>() else {
            return false;
        };
        state
            .0
            .run_mobile_plugin::<SendNotifReply>(
                "sendChapterReadyNotification",
                serde_json::json!({
                    "mangaTitle": manga_title,
                    "chapterName": chapter_name,
                    "notificationId": notification_id,
                }),
            )
            .is_ok_and(|r| r.sent)
    }

    pub(crate) fn stop_download_keep_alive(app: &AppHandle) {
        if let Some(state) = app.try_state::<DeviceEnvState<tauri::Wry>>() {
            let _: Result<serde_json::Value, _> = state.0.run_mobile_plugin(
                "setDownloadKeepAlive",
                serde_json::json!({ "active": false }),
            );
        }
    }

    pub(crate) fn is_network_available(app: &AppHandle) -> bool {
        #[derive(serde::Deserialize)]
        #[serde(rename_all = "camelCase")]
        struct Reply {
            #[serde(default = "default_net_true")]
            available: bool,
        }
        fn default_net_true() -> bool {
            true
        }
        let Some(state) = app.try_state::<DeviceEnvState<tauri::Wry>>() else {
            return true;
        };
        state
            .0
            .run_mobile_plugin::<Reply>("isNetworkAvailable", serde_json::json!({}))
            .map_or(true, |r| r.available)
    }

    pub(crate) fn get_available_storage_bytes(app: &AppHandle) -> Option<u64> {
        #[derive(serde::Deserialize)]
        #[serde(rename_all = "camelCase")]
        struct Reply {
            available_bytes: u64,
        }
        let state = app.try_state::<DeviceEnvState<tauri::Wry>>()?;
        let reply: Reply = state
            .0
            .run_mobile_plugin("getAvailableStorageBytes", serde_json::json!({}))
            .ok()?;
        Some(reply.available_bytes)
    }

    pub(crate) fn get_private_dns_info(
        app: &AppHandle,
    ) -> mangacore::url_manga::failure::PrivateDnsInfo {
        let Some(state) = app.try_state::<DeviceEnvState<tauri::Wry>>() else {
            return mangacore::url_manga::failure::PrivateDnsInfo::default();
        };
        state
            .0
            .run_mobile_plugin("getPrivateDnsInfo", serde_json::json!({}))
            .unwrap_or_default()
    }

    pub(crate) fn open_network_settings(app: &AppHandle) -> Result<(), AppError> {
        let state = app.state::<DeviceEnvState<tauri::Wry>>();
        let _: serde_json::Value = state
            .0
            .run_mobile_plugin("openNetworkSettings", serde_json::json!({}))
            .map_err(|e| AppError::Internal {
                message: format!("failed to open Android network settings: {e}"),
            })?;
        Ok(())
    }
}

pub(crate) use imp::{
    check_notification_permission, export_backup_saf, get_available_storage_bytes, get_device_env,
    get_private_dns_info, init_plugin, is_network_available, open_external_url_android,
    open_network_settings, pick_background_media_saf, pick_backup_saf, read_clipboard_text,
    request_notification_permission, save_image_to_gallery, send_android_notification,
    send_chapter_ready_notification, set_immersive, set_keep_screen_on, set_orientation_lock,
    start_download_keep_alive, stop_download_keep_alive, update_extraction_progress_notification,
};
