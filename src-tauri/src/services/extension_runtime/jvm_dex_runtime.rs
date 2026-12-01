//! Android native `DexClassLoader` extension runtime bridge (`ExtensionRuntimePlugin.kt`).
//!
//! On Android (`target_os = "android"`), delegates APK / DEX / `.cs3` loading, isolated method
//! invocation, and explicit cache teardown to `com.rtmaga.reader.ExtensionRuntimePlugin`.
//! On Windows and all other non-Android hosts, returns [`ExtensionError::UnsupportedHostOs`]
//! immediately without bundling any JVM or native Dalvik dependencies.

#[cfg(target_os = "android")]
use std::path::PathBuf;

use async_trait::async_trait;
#[cfg(target_os = "android")]
use tauri::AppHandle;

use crate::services::extension_runtime::provider::{
    ExtensionCatalogPage, ExtensionChapterEntry, ExtensionMangaDetails, ExtensionPageItem,
    SourceProvider,
};
#[cfg(not(target_os = "android"))]
use crate::services::extensions::current_host_os;
use crate::services::extensions::{ExtensionError, RUNTIME_ANDROID_APK_DEX};

#[cfg(target_os = "android")]
use crate::services::extension_runtime::provider::{
    normalize_catalog_page, normalize_chapters, normalize_manga_details, normalize_pages,
};

#[cfg(target_os = "android")]
mod android_plugin {
    use std::path::Path;

    use serde::Deserialize;
    use tauri::plugin::{Builder as PluginBuilder, PluginHandle, TauriPlugin};
    use tauri::{AppHandle, Manager, Runtime};

    use crate::services::extensions::ExtensionError;

    struct ExtensionRuntimePluginState<R: Runtime>(PluginHandle<R>);

    #[derive(Debug, Deserialize)]
    #[serde(rename_all = "camelCase")]
    pub(super) struct LoadDexReply {
        pub loaded: bool,
        #[serde(default)]
        pub entry_class: Option<String>,
        #[serde(default)]
        pub error: Option<String>,
    }

    #[derive(Debug, Deserialize)]
    #[serde(rename_all = "camelCase")]
    pub(super) struct InvokeDexReply {
        pub ok: bool,
        #[serde(default)]
        pub result_json: Option<String>,
        #[serde(default)]
        pub error: Option<String>,
    }

    #[derive(Debug, Deserialize)]
    #[serde(rename_all = "camelCase")]
    pub(super) struct UnloadDexReply {
        pub unloaded: bool,
    }

    /// Registers the Android Kotlin `ExtensionRuntimePlugin` with the Tauri mobile runtime.
    pub(crate) fn init_plugin<R: Runtime>() -> TauriPlugin<R> {
        PluginBuilder::new("extension-runtime")
            .setup(|app, api| {
                let handle =
                    api.register_android_plugin("com.rtmaga.reader", "ExtensionRuntimePlugin")?;
                app.manage(ExtensionRuntimePluginState(handle));
                Ok(())
            })
            .build()
    }

    pub(super) fn load_extension(
        app: &AppHandle,
        extension_id: i64,
        package_path: &Path,
    ) -> Result<LoadDexReply, ExtensionError> {
        let state = app
            .try_state::<ExtensionRuntimePluginState<tauri::Wry>>()
            .ok_or_else(|| ExtensionError::Internal {
                message: "Android extension runtime plugin is not initialized.".to_owned(),
            })?;
        state
            .0
            .run_mobile_plugin(
                "loadExtension",
                serde_json::json!({
                    "extensionId": extension_id.to_string(),
                    "packagePath": package_path.to_string_lossy(),
                }),
            )
            .map_err(|e| ExtensionError::Internal {
                message: format!("Android extension loader failed: {e}"),
            })
    }

    pub(super) fn invoke_method(
        app: &AppHandle,
        extension_id: i64,
        action: &str,
        payload_json: &str,
    ) -> Result<InvokeDexReply, ExtensionError> {
        let state = app
            .try_state::<ExtensionRuntimePluginState<tauri::Wry>>()
            .ok_or_else(|| ExtensionError::Internal {
                message: "Android extension runtime plugin is not initialized.".to_owned(),
            })?;
        state
            .0
            .run_mobile_plugin(
                "invokeMethod",
                serde_json::json!({
                    "extensionId": extension_id.to_string(),
                    "action": action,
                    "payloadJson": payload_json,
                }),
            )
            .map_err(|e| ExtensionError::Internal {
                message: format!("Android extension invocation failed: {e}"),
            })
    }

    pub(super) fn unload_extension(app: &AppHandle, extension_id: i64) -> bool {
        let Some(state) = app.try_state::<ExtensionRuntimePluginState<tauri::Wry>>() else {
            return false;
        };
        state
            .0
            .run_mobile_plugin::<UnloadDexReply>(
                "unloadExtension",
                serde_json::json!({ "extensionId": extension_id.to_string() }),
            )
            .is_ok_and(|r| r.unloaded)
    }

    pub(super) fn unload_all(app: &AppHandle) -> bool {
        let Some(state) = app.try_state::<ExtensionRuntimePluginState<tauri::Wry>>() else {
            return false;
        };
        state
            .0
            .run_mobile_plugin::<UnloadDexReply>("unloadAll", serde_json::json!({}))
            .is_ok_and(|r| r.unloaded)
    }
}

#[cfg(target_os = "android")]
pub(crate) use android_plugin::init_plugin;

/// Unloads a specific Android DEX extension from `ExtensionRuntimePlugin` (no-op on non-Android).
#[cfg(target_os = "android")]
pub(crate) fn unload_native_extension(app: &AppHandle, extension_id: i64) {
    let _ = android_plugin::unload_extension(app, extension_id);
}

/// Unloads all Android DEX extensions and wipes `codeCacheDir/ext-dex` (no-op on non-Android).
#[cfg(target_os = "android")]
pub(crate) fn unload_all_native_extensions(app: &AppHandle) {
    let _ = android_plugin::unload_all(app);
}

/// Returns the canonical brand-agnostic [`ExtensionError::UnsupportedHostOs`] error for DEX/APK
/// extensions on non-Android hosts.
#[cfg(not(target_os = "android"))]
#[must_use]
pub(crate) fn unsupported_host_os_error() -> ExtensionError {
    ExtensionError::UnsupportedHostOs {
        host_os: current_host_os().to_owned(),
        required_runtime: RUNTIME_ANDROID_APK_DEX.to_owned(),
        message: "This extension is not supported on this operating system.".to_owned(),
    }
}

/// Android native `DexClassLoader` [`SourceProvider`] (explicit `UnsupportedHostOs` on non-Android).
#[derive(Debug)]
pub(crate) struct JvmDexSourceProvider {
    #[cfg(target_os = "android")]
    extension_id: i64,
    #[cfg(target_os = "android")]
    package_path: PathBuf,
    #[cfg(target_os = "android")]
    app: AppHandle,
    #[cfg(not(target_os = "android"))]
    _private: (),
}

impl JvmDexSourceProvider {
    /// Lazily prepares an Android `DexClassLoader` runtime for an installed APK/DEX extension.
    ///
    /// # Errors
    ///
    /// Always returns [`ExtensionError::UnsupportedHostOs`] on non-Android platforms. On Android,
    /// returns [`ExtensionError::InvalidOrUnsupported`] or [`ExtensionError::Internal`] if the
    /// package is missing or fails DEX verification.
    #[cfg(target_os = "android")]
    pub(crate) fn new(
        extension_id: i64,
        package_path: PathBuf,
        app: Option<&AppHandle>,
    ) -> Result<Self, ExtensionError> {
        let Some(handle) = app else {
            return Err(ExtensionError::Internal {
                message:
                    "Android application handle is required to load mobile bytecode extensions."
                        .to_owned(),
            });
        };
        if !package_path.is_file() {
            return Err(ExtensionError::invalid(
                "Extension package file is missing from local storage.",
                None,
            ));
        }
        let reply = android_plugin::load_extension(handle, extension_id, &package_path)?;
        if !reply.loaded {
            return Err(ExtensionError::invalid(
                "Extension bytecode package could not be loaded.",
                reply.error,
            ));
        }
        tracing::debug!(
            extension_id,
            entry = reply.entry_class.as_deref().unwrap_or("unknown"),
            "loaded Android DEX extension via DexClassLoader"
        );
        Ok(Self {
            extension_id,
            package_path,
            app: handle.clone(),
        })
    }

    /// Returns [`ExtensionError::UnsupportedHostOs`] cleanly on non-Android platforms without
    /// bundling any JVM.
    ///
    /// # Errors
    ///
    /// Always returns [`ExtensionError::UnsupportedHostOs`].
    #[cfg(not(target_os = "android"))]
    pub(crate) fn new(
        _extension_id: i64,
        _package_path: std::path::PathBuf,
        _app: Option<&tauri::AppHandle>,
    ) -> Result<Self, ExtensionError> {
        Err(unsupported_host_os_error())
    }

    #[cfg(target_os = "android")]
    async fn invoke_bridge(
        &self,
        action: &'static str,
        payload: serde_json::Value,
    ) -> Result<serde_json::Value, ExtensionError> {
        let app = self.app.clone();
        let ext_id = self.extension_id;
        let payload_str =
            serde_json::to_string(&payload).map_err(|e| ExtensionError::Internal {
                message: format!("failed to serialize mobile extension arguments: {e}"),
            })?;
        let reply = tokio::task::spawn_blocking(move || {
            android_plugin::invoke_method(&app, ext_id, action, &payload_str)
        })
        .await
        .map_err(|e| ExtensionError::Internal {
            message: format!("mobile extension worker panicked: {e}"),
        })??;

        if !reply.ok {
            return Err(ExtensionError::invalid(
                "Extension action failed on mobile runtime.",
                reply.error,
            ));
        }
        let raw_json = reply.result_json.ok_or_else(|| {
            ExtensionError::invalid("Extension returned an empty mobile response.", None)
        })?;
        serde_json::from_str(&raw_json).map_err(|_| {
            ExtensionError::invalid(
                "Extension returned malformed JSON from mobile runtime.",
                None,
            )
        })
    }
}

#[async_trait]
impl SourceProvider for JvmDexSourceProvider {
    fn runtime_kind(&self) -> &'static str {
        RUNTIME_ANDROID_APK_DEX
    }

    #[cfg(target_os = "android")]
    async fn catalog(&self, page: u32) -> Result<ExtensionCatalogPage, ExtensionError> {
        let safe_page = page.max(1);
        let val = self
            .invoke_bridge("catalog", serde_json::json!({ "page": safe_page }))
            .await?;
        normalize_catalog_page(&val, safe_page, None)
    }

    #[cfg(not(target_os = "android"))]
    async fn catalog(&self, _page: u32) -> Result<ExtensionCatalogPage, ExtensionError> {
        Err(unsupported_host_os_error())
    }

    #[cfg(target_os = "android")]
    async fn search(&self, query: &str, page: u32) -> Result<ExtensionCatalogPage, ExtensionError> {
        let safe_page = page.max(1);
        let val = self
            .invoke_bridge(
                "search",
                serde_json::json!({ "query": query, "page": safe_page }),
            )
            .await?;
        normalize_catalog_page(&val, safe_page, None)
    }

    #[cfg(not(target_os = "android"))]
    async fn search(
        &self,
        _query: &str,
        _page: u32,
    ) -> Result<ExtensionCatalogPage, ExtensionError> {
        Err(unsupported_host_os_error())
    }

    #[cfg(target_os = "android")]
    async fn manga_details(
        &self,
        manga_id_or_url: &str,
    ) -> Result<ExtensionMangaDetails, ExtensionError> {
        let val = self
            .invoke_bridge(
                "manga_details",
                serde_json::json!({ "id": manga_id_or_url }),
            )
            .await?;
        normalize_manga_details(&val, manga_id_or_url, None)
    }

    #[cfg(not(target_os = "android"))]
    async fn manga_details(
        &self,
        _manga_id_or_url: &str,
    ) -> Result<ExtensionMangaDetails, ExtensionError> {
        Err(unsupported_host_os_error())
    }

    #[cfg(target_os = "android")]
    async fn chapters(
        &self,
        manga_id_or_url: &str,
    ) -> Result<Vec<ExtensionChapterEntry>, ExtensionError> {
        let val = self
            .invoke_bridge("chapters", serde_json::json!({ "id": manga_id_or_url }))
            .await?;
        normalize_chapters(&val, None)
    }

    #[cfg(not(target_os = "android"))]
    async fn chapters(
        &self,
        _manga_id_or_url: &str,
    ) -> Result<Vec<ExtensionChapterEntry>, ExtensionError> {
        Err(unsupported_host_os_error())
    }

    #[cfg(target_os = "android")]
    async fn pages(
        &self,
        chapter_id_or_url: &str,
    ) -> Result<Vec<ExtensionPageItem>, ExtensionError> {
        let val = self
            .invoke_bridge("pages", serde_json::json!({ "id": chapter_id_or_url }))
            .await?;
        normalize_pages(&val, None)
    }

    #[cfg(not(target_os = "android"))]
    async fn pages(
        &self,
        _chapter_id_or_url: &str,
    ) -> Result<Vec<ExtensionPageItem>, ExtensionError> {
        Err(unsupported_host_os_error())
    }

    async fn unload(&self) -> Result<(), ExtensionError> {
        #[cfg(target_os = "android")]
        {
            let _ = &self.package_path;
            unload_native_extension(&self.app, self.extension_id);
        }
        Ok(())
    }
}
