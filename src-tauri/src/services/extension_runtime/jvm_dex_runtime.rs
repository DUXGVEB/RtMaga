//! Android native `DexClassLoader` extension runtime bridge (`ExtensionRuntimePlugin.kt`).
//!
//! Delegates APK / DEX / `.cs3` loading, isolated method invocation, and explicit cache teardown
//! to `com.rtmaga.reader.ExtensionRuntimePlugin`.

use std::path::PathBuf;

use async_trait::async_trait;
use tauri::AppHandle;

use crate::services::extension_runtime::provider::{
    ExtensionCatalogPage, ExtensionChapterEntry, ExtensionMangaDetails, ExtensionPageItem,
    SourceProvider, normalize_catalog_page, normalize_chapters, normalize_manga_details,
    normalize_pages,
};
use crate::services::extensions::{ExtensionError, RUNTIME_ANDROID_APK_DEX};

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

pub(crate) use android_plugin::init_plugin;

/// Unloads a specific Android DEX extension from `ExtensionRuntimePlugin`.
pub(crate) fn unload_native_extension(app: &AppHandle, extension_id: i64) {
    let _ = android_plugin::unload_extension(app, extension_id);
}

/// Unloads all Android DEX extensions and wipes `codeCacheDir/ext-dex`.
pub(crate) fn unload_all_native_extensions(app: &AppHandle) {
    let _ = android_plugin::unload_all(app);
}

/// Android native `DexClassLoader` [`SourceProvider`].
#[derive(Debug)]
pub(crate) struct JvmDexSourceProvider {
    extension_id: i64,
    package_path: PathBuf,
    app: AppHandle,
}

impl JvmDexSourceProvider {
    /// Lazily prepares an Android `DexClassLoader` runtime for an installed APK/DEX extension.
    ///
    /// # Errors
    ///
    /// Returns [`ExtensionError::InvalidOrUnsupported`] or [`ExtensionError::Internal`] if the
    /// package is missing or fails DEX verification.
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

    async fn catalog(&self, page: u32) -> Result<ExtensionCatalogPage, ExtensionError> {
        let safe_page = page.max(1);
        let val = self
            .invoke_bridge("catalog", serde_json::json!({ "page": safe_page }))
            .await?;
        normalize_catalog_page(&val, safe_page, None)
    }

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

    async fn chapters(
        &self,
        manga_id_or_url: &str,
    ) -> Result<Vec<ExtensionChapterEntry>, ExtensionError> {
        let val = self
            .invoke_bridge("chapters", serde_json::json!({ "id": manga_id_or_url }))
            .await?;
        normalize_chapters(&val, None)
    }

    async fn pages(
        &self,
        chapter_id_or_url: &str,
    ) -> Result<Vec<ExtensionPageItem>, ExtensionError> {
        let val = self
            .invoke_bridge("pages", serde_json::json!({ "id": chapter_id_or_url }))
            .await?;
        normalize_pages(&val, None)
    }

    async fn unload(&self) -> Result<(), ExtensionError> {
        let _ = &self.package_path;
        unload_native_extension(&self.app, self.extension_id);
        Ok(())
    }
}
