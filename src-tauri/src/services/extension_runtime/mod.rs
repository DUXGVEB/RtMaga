//! Unified multi-runtime extension execution engine and lazy-loaded runtime pool.
//!
//! Runtimes are never allocated at application startup. Each installed extension is instantiated
//! lazily upon its first [`SourceProvider`] call, tracked by `last_used` timestamp, automatically
//! reloaded if its persisted manifest/package hash changes, and evicted cleanly on disable,
//! uninstall, idle timeout, or application shutdown.

pub(crate) mod fingerprint;
pub(crate) mod http_manifest;
pub(crate) mod js_runtime;
pub(crate) mod jvm_dex_runtime;
pub(crate) mod lua_runtime;
pub(crate) mod provider;
pub(crate) mod wasm_runtime;

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, Instant};

use mangacore::ProxyConfig;
use sha2::{Digest, Sha256};
use tauri::AppHandle;
use tokio::sync::RwLock;
use url::Url;

use crate::repo::extensions::InstalledExtensionRow;
use crate::services::extension_runtime::fingerprint::{RuntimeFamily, StagingTempDir};
use crate::services::extension_runtime::http_manifest::HttpManifestProvider;
use crate::services::extension_runtime::js_runtime::JsSourceProvider;
use crate::services::extension_runtime::jvm_dex_runtime::JvmDexSourceProvider;
use crate::services::extension_runtime::lua_runtime::LuaSourceProvider;
use crate::services::extension_runtime::provider::{
    LiveHttpTransport, SandboxedHttpTransport, SourceProvider,
};
use crate::services::extension_runtime::wasm_runtime::WasmSourceProvider;
use crate::services::extensions::{ExtensionError, check_host_os_compatibility, current_host_os};

/// Default idle eviction window for loaded extension runtimes (5 minutes).
pub(crate) const DEFAULT_IDLE_UNLOAD_DURATION: Duration = Duration::from_secs(300);

/// Maximum number of extension runtimes held warm in RAM concurrently.
const MAX_CONCURRENT_WARM_RUNTIMES: usize = 8;

#[derive(Debug)]
struct PoolEntry {
    provider: Arc<dyn SourceProvider>,
    fingerprint_hash: String,
    last_used: Instant,
}

/// Lazy-loading pool managing active [`SourceProvider`] instances and temporary runtime hygiene.
#[derive(Debug)]
pub(crate) struct ExtensionRuntimePool {
    extensions_root: PathBuf,
    entries: RwLock<HashMap<i64, PoolEntry>>,
}

impl ExtensionRuntimePool {
    /// Constructs an empty lazy runtime pool with zero VMs allocated at startup.
    #[must_use]
    pub(crate) fn new(data_dir: &Path) -> Self {
        Self {
            extensions_root: data_dir.join("extensions"),
            entries: RwLock::new(HashMap::new()),
        }
    }

    /// Returns the number of extension runtimes currently loaded in RAM.
    #[cfg(test)]
    pub(crate) async fn loaded_count(&self) -> usize {
        self.entries.read().await.len()
    }

    /// Removes any stale `.tmp` staging workspaces left in `<data_dir>/extensions/.tmp/`.
    pub(crate) fn sweep_stale_temp_dirs(&self) {
        StagingTempDir::sweep_stale_temp_dirs(&self.extensions_root);
    }

    /// Returns an existing warm [`SourceProvider`] for `row` or lazily instantiates it.
    ///
    /// # Errors
    ///
    /// Returns [`ExtensionError::InvalidOrUnsupported`] if the extension is disabled or corrupted,
    /// [`ExtensionError::UnsupportedHostOs`] if its runtime is unsupported on this OS, or
    /// [`ExtensionError::Internal`] on unexpected initialization failure.
    pub(crate) async fn get_or_load(
        &self,
        row: &InstalledExtensionRow,
        app: Option<&AppHandle>,
        proxy_cfg: &ProxyConfig,
    ) -> Result<Arc<dyn SourceProvider>, ExtensionError> {
        let transport: Arc<dyn SandboxedHttpTransport> =
            Arc::new(LiveHttpTransport::new(proxy_cfg.clone()));
        self.get_or_load_with_transport(row, app, transport).await
    }

    /// Variant of [`Self::get_or_load`] accepting a custom [`SandboxedHttpTransport`] for
    /// deterministic offline testing.
    ///
    /// # Errors
    ///
    /// Returns [`ExtensionError`] if the extension is disabled, incompatible with the host OS, or
    /// fails runtime initialization.
    pub(crate) async fn get_or_load_with_transport(
        &self,
        row: &InstalledExtensionRow,
        app: Option<&AppHandle>,
        transport: Arc<dyn SandboxedHttpTransport>,
    ) -> Result<Arc<dyn SourceProvider>, ExtensionError> {
        if row.enabled == 0 {
            return Err(ExtensionError::invalid(
                "This extension is currently disabled.",
                None,
            ));
        }

        check_host_os_compatibility(&row.runtime_kind, current_host_os())?;
        let fingerprint_hash = compute_row_fingerprint(row);

        // Fast path: cache hit with matching manifest/package fingerprint.
        {
            let mut guard = self.entries.write().await;
            if let Some(entry) = guard.get_mut(&row.id)
                && entry.fingerprint_hash == fingerprint_hash
            {
                entry.last_used = Instant::now();
                return Ok(Arc::clone(&entry.provider));
            }
        }

        let provider = instantiate_provider(row, app, transport).await?;
        tracing::debug!(
            extension_id = row.id,
            runtime = provider.runtime_kind(),
            "lazily initialized extension runtime"
        );

        let evicted = {
            let mut guard = self.entries.write().await;
            let mut dropped_list: Vec<Arc<dyn SourceProvider>> = Vec::new();
            if let Some(old) = guard.insert(
                row.id,
                PoolEntry {
                    provider: Arc::clone(&provider),
                    fingerprint_hash,
                    last_used: Instant::now(),
                },
            ) {
                dropped_list.push(old.provider);
            }
            while guard.len() > MAX_CONCURRENT_WARM_RUNTIMES {
                let oldest_id = guard
                    .iter()
                    .filter(|(id, _)| **id != row.id)
                    .min_by_key(|(_, entry)| entry.last_used)
                    .map(|(id, _)| *id);
                let Some(evict_id) = oldest_id else {
                    break;
                };
                if let Some(removed) = guard.remove(&evict_id) {
                    dropped_list.push(removed.provider);
                }
            }
            dropped_list
        };

        for old_provider in evicted {
            let _ = old_provider.unload().await;
        }

        Ok(provider)
    }

    /// Unloads a single extension runtime from RAM and purges any runtime temp artifacts.
    pub(crate) async fn unload_extension(
        &self,
        extension_id: i64,
        app: Option<&AppHandle>,
    ) -> bool {
        let removed = {
            let mut guard = self.entries.write().await;
            guard.remove(&extension_id)
        };
        let was_loaded = removed.is_some();
        if let Some(entry) = removed {
            let _ = entry.provider.unload().await;
        }
        #[cfg(target_os = "android")]
        if let Some(handle) = app {
            jvm_dex_runtime::unload_native_extension(handle, extension_id);
        }
        #[cfg(not(target_os = "android"))]
        let _ = app;

        let rt_tmp = self
            .extensions_root
            .join(".tmp")
            .join(format!("rt_{extension_id}"));
        if rt_tmp.exists() {
            let _ = tokio::fs::remove_dir_all(&rt_tmp).await;
        }
        was_loaded
    }

    /// Evicts all loaded runtimes idle for at least `max_idle` and returns the count unloaded.
    pub(crate) async fn unload_idle_runtimes(
        &self,
        max_idle: Duration,
        app: Option<&AppHandle>,
    ) -> usize {
        let now = Instant::now();
        let stale: Vec<(i64, Arc<dyn SourceProvider>)> = {
            let mut guard = self.entries.write().await;
            let stale_ids: Vec<i64> = guard
                .iter()
                .filter(|(_, entry)| now.saturating_duration_since(entry.last_used) >= max_idle)
                .map(|(id, _)| *id)
                .collect();
            stale_ids
                .into_iter()
                .filter_map(|id| guard.remove(&id).map(|e| (id, e.provider)))
                .collect()
        };

        let count = stale.len();
        for (ext_id, provider) in stale {
            let _ = provider.unload().await;
            #[cfg(target_os = "android")]
            if let Some(handle) = app {
                jvm_dex_runtime::unload_native_extension(handle, ext_id);
            }
            #[cfg(not(target_os = "android"))]
            let _ = (app, ext_id);
        }

        if count > 0 {
            self.sweep_stale_temp_dirs();
        }
        count
    }

    /// Unloads all active extension runtimes and sweeps temporary runtime directories.
    pub(crate) async fn unload_all(&self, app: Option<&AppHandle>) -> usize {
        let drained: Vec<Arc<dyn SourceProvider>> = {
            let mut guard = self.entries.write().await;
            guard.drain().map(|(_, e)| e.provider).collect()
        };
        let count = drained.len();
        for provider in drained {
            let _ = provider.unload().await;
        }
        #[cfg(target_os = "android")]
        if let Some(handle) = app {
            jvm_dex_runtime::unload_all_native_extensions(handle);
        }
        #[cfg(not(target_os = "android"))]
        let _ = app;
        self.sweep_stale_temp_dirs();
        count
    }
}

async fn instantiate_provider(
    row: &InstalledExtensionRow,
    app: Option<&AppHandle>,
    transport: Arc<dyn SandboxedHttpTransport>,
) -> Result<Arc<dyn SourceProvider>, ExtensionError> {
    let family = RuntimeFamily::from_runtime_kind(&row.runtime_kind).ok_or_else(|| {
        ExtensionError::invalid(
            "Invalid or unsupported extension runtime.",
            Some(format!("unknown runtime '{}'", row.runtime_kind)),
        )
    })?;

    let base_url = extract_manifest_base_url(&row.manifest_json, row.source_url.as_deref());

    match family {
        RuntimeFamily::HttpManifest => {
            let provider = HttpManifestProvider::from_manifest_json(
                &row.manifest_json,
                row.source_url.as_deref(),
                transport,
            )?;
            Ok(Arc::new(provider))
        }
        RuntimeFamily::Wasm => {
            let pkg_path = require_package_path(row)?;
            let provider = tokio::task::spawn_blocking(move || {
                WasmSourceProvider::from_package_path(&pkg_path, base_url, transport)
            })
            .await
            .map_err(|e| ExtensionError::Internal {
                message: format!("failed to compile WebAssembly extension: {e}"),
            })??;
            Ok(Arc::new(provider))
        }
        RuntimeFamily::JsBundle => {
            let manifest_json = row.manifest_json.clone();
            let pkg_path = row
                .package_path
                .as_deref()
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(PathBuf::from);
            let provider = tokio::task::spawn_blocking(move || {
                JsSourceProvider::from_installed(
                    &manifest_json,
                    pkg_path.as_deref(),
                    base_url,
                    transport,
                )
            })
            .await
            .map_err(|e| ExtensionError::Internal {
                message: format!("failed to load JavaScript extension: {e}"),
            })??;
            Ok(Arc::new(provider))
        }
        RuntimeFamily::LuaScript => {
            let pkg_path = require_package_path(row)?;
            let provider = tokio::task::spawn_blocking(move || {
                LuaSourceProvider::from_package_path(&pkg_path, base_url, transport)
            })
            .await
            .map_err(|e| ExtensionError::Internal {
                message: format!("failed to load Lua extension: {e}"),
            })??;
            Ok(Arc::new(provider))
        }
        RuntimeFamily::JvmDexApk => {
            let pkg_path = require_package_path(row)?;
            let provider = JvmDexSourceProvider::new(row.id, pkg_path, app)?;
            Ok(Arc::new(provider))
        }
    }
}

fn require_package_path(row: &InstalledExtensionRow) -> Result<PathBuf, ExtensionError> {
    let raw = row
        .package_path
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .ok_or_else(|| {
            ExtensionError::invalid(
                "Extension package artifact is missing from local storage.",
                None,
            )
        })?;
    Ok(PathBuf::from(raw))
}

fn extract_manifest_base_url(manifest_json: &str, source_url: Option<&str>) -> Option<Url> {
    if let Ok(val) = serde_json::from_str::<serde_json::Value>(manifest_json)
        && let Some(obj) = val.as_object()
    {
        for key in ["baseUrl", "base_url", "websiteBaseURL", "apiUrl", "url"] {
            if let Some(raw) = obj.get(key).and_then(serde_json::Value::as_str)
                && let Ok(parsed) = Url::parse(raw.trim())
                && matches!(parsed.scheme(), "http" | "https")
            {
                return Some(parsed);
            }
        }
    }
    source_url
        .and_then(|s| Url::parse(s).ok())
        .filter(|u| matches!(u.scheme(), "http" | "https"))
}

fn compute_row_fingerprint(row: &InstalledExtensionRow) -> String {
    let mut hasher = Sha256::new();
    hasher.update(row.runtime_kind.as_bytes());
    hasher.update(b"|");
    hasher.update(row.version.as_bytes());
    hasher.update(b"|");
    if let Some(pkg) = row.package_path.as_deref() {
        hasher.update(pkg.as_bytes());
    }
    hasher.update(b"|");
    hasher.update(row.manifest_json.as_bytes());
    let digest = hasher.finalize();
    let mut hex = String::with_capacity(32);
    for byte in digest.iter().take(16) {
        use std::fmt::Write as _;
        let _ = write!(hex, "{byte:02x}");
    }
    hex
}
