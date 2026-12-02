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

use std::collections::{HashMap, HashSet, VecDeque};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::{Duration, Instant, SystemTime};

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
use crate::services::extensions::{
    ExtensionError, RUNTIME_ANDROID_APK_DEX, check_host_os_compatibility, current_host_os,
};
use crate::state::AppState;

/// Default idle eviction window for loaded extension runtimes (5 minutes).
pub(crate) const DEFAULT_IDLE_UNLOAD_DURATION: Duration = Duration::from_secs(300);

/// Periodic wake interval for the background idle-runtime reaper (60 seconds).
pub(crate) const IDLE_REAPER_CHECK_INTERVAL: Duration = Duration::from_secs(60);

/// Maximum number of extension runtimes held warm in RAM concurrently.
const MAX_CONCURRENT_WARM_RUNTIMES: usize = 8;

/// Bounded history of recent per-extension unloads used to cancel in-flight loads cleanly.
const MAX_RECENT_UNLOAD_RECORDS: usize = 64;

#[derive(Debug)]
struct PoolEntry {
    provider: Arc<dyn SourceProvider>,
    fingerprint_hash: String,
    last_used: Instant,
}

#[derive(Debug, Default)]
struct PoolInner {
    entries: HashMap<i64, PoolEntry>,
    next_epoch: u64,
    last_unload_all_epoch: u64,
    recent_unloads: VecDeque<(i64, u64)>,
}

impl PoolInner {
    fn record_unload(&mut self, extension_id: i64) {
        self.next_epoch = self.next_epoch.saturating_add(1);
        let epoch = self.next_epoch;
        self.recent_unloads.push_back((extension_id, epoch));
        while self.recent_unloads.len() > MAX_RECENT_UNLOAD_RECORDS {
            let _ = self.recent_unloads.pop_front();
        }
    }

    fn record_unload_all(&mut self) {
        self.next_epoch = self.next_epoch.saturating_add(1);
        self.last_unload_all_epoch = self.next_epoch;
        self.recent_unloads.clear();
    }

    fn was_invalidated_since(&self, extension_id: i64, start_epoch: u64) -> bool {
        self.last_unload_all_epoch > start_epoch
            || self
                .recent_unloads
                .iter()
                .any(|(uid, ep)| *uid == extension_id && *ep > start_epoch)
    }
}

/// Lazy-loading pool managing active [`SourceProvider`] instances and temporary runtime hygiene.
#[derive(Debug)]
pub(crate) struct ExtensionRuntimePool {
    extensions_root: PathBuf,
    tmp_root: PathBuf,
    inner: RwLock<PoolInner>,
    loaded_count: AtomicUsize,
}

impl ExtensionRuntimePool {
    /// Constructs an empty lazy runtime pool with zero VMs allocated at startup.
    #[must_use]
    pub(crate) fn new(data_dir: &Path) -> Self {
        let extensions_root = data_dir.join("extensions");
        let tmp_root = extensions_root.join(".tmp");
        Self {
            extensions_root,
            tmp_root,
            inner: RwLock::new(PoolInner::default()),
            loaded_count: AtomicUsize::new(0),
        }
    }

    /// Returns `true` when zero extension runtimes are currently loaded in RAM (lock-free).
    #[must_use]
    pub(crate) fn is_empty(&self) -> bool {
        self.loaded_count.load(Ordering::Acquire) == 0
    }

    /// Returns the number of extension runtimes currently loaded in RAM.
    #[cfg(test)]
    #[must_use]
    pub(crate) fn loaded_count(&self) -> usize {
        self.loaded_count.load(Ordering::Acquire)
    }

    /// Removes any stale `.tmp` staging workspaces left in `<data_dir>/extensions/.tmp/`.
    pub(crate) fn sweep_stale_temp_dirs(&self) {
        StagingTempDir::sweep_stale_temp_dirs(&self.extensions_root);
    }

    /// Asynchronously removes stale runtime temp caches (`rt_<id>` for unloaded extensions),
    /// abandoned staging workspaces under `<data_dir>/extensions/.tmp/`, and orphaned partial
    /// `*.tmp` package files under `<data_dir>/extensions/` without disrupting active runtimes
    /// or in-progress installs.
    pub(crate) async fn purge_stale_temp_dirs(&self, max_age: Duration) -> usize {
        let mut removed = 0_usize;

        if let Ok(mut entries) = tokio::fs::read_dir(&self.tmp_root).await {
            let active_ids: HashSet<i64> = if self.is_empty() {
                HashSet::new()
            } else {
                let guard = self.inner.read().await;
                guard.entries.keys().copied().collect()
            };

            let current_pid = std::process::id();
            while let Ok(Some(entry)) = entries.next_entry().await {
                let name_os = entry.file_name();
                let name = name_os.to_string_lossy();
                let path = entry.path();

                let should_remove = if let Some(raw_id) = name.strip_prefix("rt_")
                    && let Ok(ext_id) = raw_id.parse::<i64>()
                {
                    !active_ids.contains(&ext_id)
                } else if is_foreign_process_stage_dir(&name, current_pid) {
                    true
                } else {
                    max_age.is_zero() || entry_is_older_than(&entry, max_age).await
                };

                if should_remove && remove_path_best_effort(&path).await {
                    removed = removed.saturating_add(1);
                }
            }

            // Remove `.tmp` itself when completely empty so no idle directories linger.
            let _ = tokio::fs::remove_dir(&self.tmp_root).await;
        }

        if let Ok(mut root_entries) = tokio::fs::read_dir(&self.extensions_root).await {
            while let Ok(Some(entry)) = root_entries.next_entry().await {
                let name_os = entry.file_name();
                let name = name_os.to_string_lossy();
                if name == ".tmp" || !name.ends_with(".tmp") {
                    continue;
                }
                let path = entry.path();
                let is_file = entry.file_type().await.is_ok_and(|ft| ft.is_file());
                if is_file
                    && (max_age.is_zero() || entry_is_older_than(&entry, max_age).await)
                    && tokio::fs::remove_file(&path).await.is_ok()
                {
                    removed = removed.saturating_add(1);
                }
            }
        }

        removed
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
        // If an existing entry has a stale fingerprint, evict it BEFORE instantiating the
        // replacement so Android `DexClassLoader` teardown runs prior to loading the new DEX.
        let (start_epoch, stale_replaced) = {
            let mut guard = self.inner.write().await;
            if let Some(entry) = guard.entries.get_mut(&row.id)
                && entry.fingerprint_hash == fingerprint_hash
            {
                entry.last_used = Instant::now();
                return Ok(Arc::clone(&entry.provider));
            }
            let replaced = guard.entries.remove(&row.id).map(|e| e.provider);
            self.loaded_count
                .store(guard.entries.len(), Ordering::Release);
            (guard.next_epoch, replaced)
        };

        if let Some(old_provider) = stale_replaced {
            let _ = old_provider.unload().await;
            self.remove_runtime_temp_dir(row.id).await;
        }

        let provider = instantiate_provider(row, app, transport).await?;
        tracing::debug!(
            extension_id = row.id,
            runtime = provider.runtime_kind(),
            "lazily initialized extension runtime"
        );

        let (invalidated, evicted) = {
            let mut guard = self.inner.write().await;
            if guard.was_invalidated_since(row.id, start_epoch) {
                (true, Vec::new())
            } else {
                let mut dropped_list: Vec<(i64, Arc<dyn SourceProvider>)> = Vec::new();
                if let Some(old) = guard.entries.insert(
                    row.id,
                    PoolEntry {
                        provider: Arc::clone(&provider),
                        fingerprint_hash,
                        last_used: Instant::now(),
                    },
                ) && old.provider.runtime_kind() != RUNTIME_ANDROID_APK_DEX
                {
                    dropped_list.push((row.id, old.provider));
                }
                while guard.entries.len() > MAX_CONCURRENT_WARM_RUNTIMES {
                    let oldest_id = guard
                        .entries
                        .iter()
                        .filter(|(id, _)| **id != row.id)
                        .min_by_key(|(_, entry)| entry.last_used)
                        .map(|(id, _)| *id);
                    let Some(evict_id) = oldest_id else {
                        break;
                    };
                    if let Some(removed) = guard.entries.remove(&evict_id) {
                        dropped_list.push((evict_id, removed.provider));
                    }
                }
                self.loaded_count
                    .store(guard.entries.len(), Ordering::Release);
                (false, dropped_list)
            }
        };

        if invalidated {
            let _ = provider.unload().await;
            unload_android_extension(app, row.id).await;
            self.remove_runtime_temp_dir(row.id).await;
            return Err(ExtensionError::invalid(
                "This extension was disabled or removed while loading.",
                None,
            ));
        }

        for (evict_id, old_provider) in evicted {
            let _ = old_provider.unload().await;
            if evict_id != row.id {
                unload_android_extension(app, evict_id).await;
                self.remove_runtime_temp_dir(evict_id).await;
            }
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
            let mut guard = self.inner.write().await;
            guard.record_unload(extension_id);
            let entry = guard.entries.remove(&extension_id);
            self.loaded_count
                .store(guard.entries.len(), Ordering::Release);
            entry
        };
        let was_loaded = removed.is_some();
        if let Some(entry) = removed {
            let _ = entry.provider.unload().await;
        }
        unload_android_extension(app, extension_id).await;
        self.remove_runtime_temp_dir(extension_id).await;
        was_loaded
    }

    /// Executes one lightweight background reaper tick.
    ///
    /// Performs zero lock acquisition, zero Android plugin IPC, and zero directory scans when the
    /// runtime pool is empty and no `<data_dir>/extensions/.tmp` directory exists.
    pub(crate) async fn reap_idle_tick(
        &self,
        max_idle: Duration,
        app: Option<&AppHandle>,
    ) -> usize {
        if self.is_empty() && !tokio::fs::try_exists(&self.tmp_root).await.unwrap_or(false) {
            return 0;
        }
        self.unload_idle_runtimes(max_idle, app).await
    }

    /// Evicts all loaded runtimes idle for at least `max_idle` and returns the count unloaded.
    pub(crate) async fn unload_idle_runtimes(
        &self,
        max_idle: Duration,
        app: Option<&AppHandle>,
    ) -> usize {
        let stale: Vec<(i64, Arc<dyn SourceProvider>)> = if self.is_empty() {
            Vec::new()
        } else {
            let now = Instant::now();
            let mut guard = self.inner.write().await;
            let stale_ids: Vec<i64> = guard
                .entries
                .iter()
                .filter(|(_, entry)| now.saturating_duration_since(entry.last_used) >= max_idle)
                .map(|(id, _)| *id)
                .collect();
            let removed: Vec<(i64, Arc<dyn SourceProvider>)> = stale_ids
                .into_iter()
                .filter_map(|id| guard.entries.remove(&id).map(|e| (id, e.provider)))
                .collect();
            self.loaded_count
                .store(guard.entries.len(), Ordering::Release);
            removed
        };

        let count = stale.len();
        for (ext_id, provider) in stale {
            let _ = provider.unload().await;
            unload_android_extension(app, ext_id).await;
            self.remove_runtime_temp_dir(ext_id).await;
        }

        let _ = self.purge_stale_temp_dirs(max_idle).await;
        count
    }

    /// Unloads all active extension runtimes and sweeps temporary runtime directories.
    pub(crate) async fn unload_all(&self, app: Option<&AppHandle>) -> usize {
        let drained: Vec<Arc<dyn SourceProvider>> = {
            let mut guard = self.inner.write().await;
            guard.record_unload_all();
            let items = guard.entries.drain().map(|(_, e)| e.provider).collect();
            self.loaded_count.store(0, Ordering::Release);
            items
        };
        let count = drained.len();
        for provider in drained {
            let _ = provider.unload().await;
        }
        unload_android_all(app).await;
        let _ = self.purge_stale_temp_dirs(Duration::ZERO).await;
        self.sweep_stale_temp_dirs();
        count
    }

    async fn remove_runtime_temp_dir(&self, extension_id: i64) {
        let rt_tmp = self.tmp_root.join(format!("rt_{extension_id}"));
        if tokio::fs::try_exists(&rt_tmp).await.unwrap_or(false) {
            let _ = remove_path_best_effort(&rt_tmp).await;
        }
        let _ = tokio::fs::remove_dir(&self.tmp_root).await;
    }
}

/// Spawns the lightweight background extension runtime idle-reaper loop.
///
/// Checks every [`IDLE_REAPER_CHECK_INTERVAL`] (60 seconds), performs zero work when the pool is
/// empty and no temporary staging directory exists, automatically unloads runtimes idle beyond
/// [`DEFAULT_IDLE_UNLOAD_DURATION`] (5 minutes), triggers Android DEX/OAT cleanup, and purges
/// stale staging directories under `<data_dir>/extensions/.tmp`.
pub(crate) fn spawn_idle_reaper(handle: AppHandle, state: Arc<AppState>) {
    tauri::async_runtime::spawn(async move {
        let mut ticker = tokio::time::interval(IDLE_REAPER_CHECK_INTERVAL);
        ticker.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
        // Consume the immediate t=0 tick so app startup performs zero eager work.
        ticker.tick().await;

        loop {
            ticker.tick().await;
            if state.db.pool().is_closed() {
                break;
            }
            let evicted = state
                .ext_runtime
                .reap_idle_tick(DEFAULT_IDLE_UNLOAD_DURATION, Some(&handle))
                .await;
            if evicted > 0 {
                tracing::debug!(evicted, "automatically unloaded idle extension runtimes");
            }
        }
    });
}

#[cfg_attr(
    not(target_os = "android"),
    expect(
        clippy::unused_async,
        reason = "awaits spawn_blocking Android JNI teardown on target_os = android"
    )
)]
async fn unload_android_extension(app: Option<&AppHandle>, extension_id: i64) {
    #[cfg(target_os = "android")]
    if let Some(handle) = app {
        let handle_owned = handle.clone();
        let _ = tokio::task::spawn_blocking(move || {
            jvm_dex_runtime::unload_native_extension(&handle_owned, extension_id);
        })
        .await;
    }
    #[cfg(not(target_os = "android"))]
    let _ = (app, extension_id);
}

#[cfg_attr(
    not(target_os = "android"),
    expect(
        clippy::unused_async,
        reason = "awaits spawn_blocking Android JNI teardown on target_os = android"
    )
)]
async fn unload_android_all(app: Option<&AppHandle>) {
    #[cfg(target_os = "android")]
    if let Some(handle) = app {
        let handle_owned = handle.clone();
        let _ = tokio::task::spawn_blocking(move || {
            jvm_dex_runtime::unload_all_native_extensions(&handle_owned);
        })
        .await;
    }
    #[cfg(not(target_os = "android"))]
    let _ = app;
}

fn is_foreign_process_stage_dir(name: &str, current_pid: u32) -> bool {
    let Some(rest) = name.strip_prefix("stage_") else {
        return false;
    };
    let Some((pid_str, _)) = rest.split_once('_') else {
        return false;
    };
    pid_str.parse::<u32>().is_ok_and(|pid| pid != current_pid)
}

async fn entry_is_older_than(entry: &tokio::fs::DirEntry, max_age: Duration) -> bool {
    let Ok(meta) = entry.metadata().await else {
        return false;
    };
    let Ok(modified) = meta.modified() else {
        return false;
    };
    SystemTime::now()
        .duration_since(modified)
        .is_ok_and(|age| age >= max_age)
}

async fn remove_path_best_effort(path: &Path) -> bool {
    match tokio::fs::symlink_metadata(path).await {
        Ok(meta) if meta.file_type().is_dir() => tokio::fs::remove_dir_all(path).await.is_ok(),
        Ok(_) => tokio::fs::remove_file(path).await.is_ok(),
        Err(_) => false,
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

#[cfg(test)]
mod tests {
    use std::path::PathBuf;
    use std::sync::Arc;
    use std::time::Duration;

    use async_trait::async_trait;
    use tokio::sync::watch;

    use super::{
        DEFAULT_IDLE_UNLOAD_DURATION, ExtensionRuntimePool, MAX_CONCURRENT_WARM_RUNTIMES,
        is_foreign_process_stage_dir,
    };
    use crate::repo::extensions::InstalledExtensionRow;
    use crate::services::extension_runtime::provider::{
        SandboxedHttpRequest, SandboxedHttpResponse, SandboxedHttpTransport,
    };
    use crate::services::extensions::{ExtensionError, RUNTIME_DECLARATIVE_JSON};

    #[derive(Debug)]
    struct NoopTransport;

    #[async_trait]
    impl SandboxedHttpTransport for NoopTransport {
        async fn send(
            &self,
            request: SandboxedHttpRequest,
        ) -> Result<SandboxedHttpResponse, ExtensionError> {
            Err(ExtensionError::Network {
                message: format!("unexpected offline request: {}", request.url),
            })
        }
    }

    fn temp_test_root(label: &str) -> PathBuf {
        std::env::temp_dir().join(format!(
            "rtmaga_ext_rt_{label}_{}_{}",
            std::process::id(),
            rand::random::<u64>()
        ))
    }

    fn inline_row(id: i64, enabled: i64) -> InstalledExtensionRow {
        InstalledExtensionRow {
            id,
            repo_id: None,
            name: format!("Inline Source {id}"),
            version: "1.0.0".to_owned(),
            language: "en".to_owned(),
            source_url: None,
            package_path: None,
            runtime_kind: RUNTIME_DECLARATIVE_JSON.to_owned(),
            manifest_json: format!(
                r#"{{"id":"inline.{id}","name":"Inline Source {id}","version":"1.0.0","items":[{{"id":"m-{id}","title":"Title {id}"}}]}}"#
            ),
            enabled,
            installed_at: 1_700_000_000,
        }
    }

    async fn run_reaper_until_shutdown(
        pool: Arc<ExtensionRuntimePool>,
        check_interval: Duration,
        max_idle: Duration,
        mut shutdown_rx: watch::Receiver<bool>,
    ) -> usize {
        let mut ticker = tokio::time::interval(check_interval);
        ticker.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
        ticker.tick().await;

        let mut total_evicted = 0_usize;
        loop {
            tokio::select! {
                _ = ticker.tick() => {
                    total_evicted = total_evicted.saturating_add(
                        pool.reap_idle_tick(max_idle, None).await,
                    );
                }
                changed = shutdown_rx.changed() => {
                    if changed.is_err() || *shutdown_rx.borrow() {
                        break;
                    }
                }
            }
        }
        total_evicted
    }

    #[tokio::test]
    async fn pool_enforces_zero_startup_allocation_and_empty_reaper_noop() {
        let root = temp_test_root("zero_startup");
        let pool = ExtensionRuntimePool::new(&root);

        assert!(
            pool.is_empty(),
            "runtime pool must start empty with zero eager runtimes"
        );
        assert_eq!(
            pool.loaded_count(),
            0,
            "loaded runtime count must be 0 on startup"
        );
        assert!(
            !root.join("extensions").exists(),
            "constructing ExtensionRuntimePool must not allocate directories eagerly"
        );

        let evicted = pool
            .reap_idle_tick(DEFAULT_IDLE_UNLOAD_DURATION, None)
            .await;
        assert_eq!(evicted, 0, "empty pool reaper tick must perform zero work");
        assert!(
            !root.join("extensions").exists(),
            "empty pool reaper tick must not create directories on disk"
        );
    }

    #[tokio::test]
    async fn idle_reaper_auto_evicts_expired_runtimes_and_purges_stale_temp_caches() {
        let root = temp_test_root("idle_reaper");
        let pool = Arc::new(ExtensionRuntimePool::new(&root));
        let transport: Arc<dyn SandboxedHttpTransport> = Arc::new(NoopTransport);

        let tmp_root = root.join("extensions").join(".tmp");
        let active_rt_dir = tmp_root.join("rt_42");
        let orphan_rt_dir = tmp_root.join("rt_999");
        let foreign_stage_dir = tmp_root.join("stage_4294967294_1");
        let stale_pkg_tmp = root.join("extensions").join("pkg_partial.wasm.tmp");
        tokio::fs::create_dir_all(&active_rt_dir)
            .await
            .expect("create active rt temp dir");
        tokio::fs::write(active_rt_dir.join("scratch.dat"), b"warm")
            .await
            .expect("write active rt temp file");
        tokio::fs::create_dir_all(&orphan_rt_dir)
            .await
            .expect("create orphan rt temp dir");
        tokio::fs::create_dir_all(&foreign_stage_dir)
            .await
            .expect("create stale foreign stage dir");
        tokio::fs::write(&stale_pkg_tmp, b"partial")
            .await
            .expect("write stale partial package tmp");

        // Advance past one OS clock tick so `stale_pkg_tmp` mtime strictly precedes `row`'s load.
        tokio::time::sleep(Duration::from_millis(25)).await;

        let row = inline_row(42, 1);
        let provider = pool
            .get_or_load_with_transport(&row, None, Arc::clone(&transport))
            .await
            .expect("lazy load must succeed");
        assert_eq!(
            pool.loaded_count(),
            1,
            "first query must lazily load exactly 1 runtime"
        );
        let page = provider.catalog(1).await.expect("catalog call");
        assert_eq!(page.items.len(), 1, "inline catalog must return 1 item");

        // Before TTL expires, the active runtime and its own rt_42 temp dir stay intact,
        // while orphaned rt_999 and foreign-PID staging dirs are cleaned safely.
        let early_evicted = pool
            .unload_idle_runtimes(Duration::from_secs(60), None)
            .await;
        assert_eq!(
            early_evicted, 0,
            "freshly used runtime must not be evicted before TTL"
        );
        assert_eq!(pool.loaded_count(), 1, "active runtime remains warm");
        assert!(
            active_rt_dir.is_dir(),
            "active runtime's own temp dir must not be removed while loaded"
        );
        assert!(
            !orphan_rt_dir.exists(),
            "orphaned rt_<id> temp dir for unloaded extension must be purged"
        );
        assert!(
            !foreign_stage_dir.exists(),
            "stale staging directory from a previous PID must be purged"
        );

        let (shutdown_tx, shutdown_rx) = watch::channel(false);
        let reaper_task = tokio::spawn(run_reaper_until_shutdown(
            Arc::clone(&pool),
            Duration::from_millis(15),
            Duration::from_millis(50),
            shutdown_rx,
        ));

        let wait_result = tokio::time::timeout(Duration::from_secs(2), async {
            while !pool.is_empty()
                || active_rt_dir.exists()
                || stale_pkg_tmp.exists()
                || tmp_root.exists()
            {
                tokio::time::sleep(Duration::from_millis(15)).await;
            }
        })
        .await;
        assert!(
            wait_result.is_ok(),
            "background idle reaper must automatically evict idle runtime and purge temp caches after TTL"
        );

        let _ = shutdown_tx.send(true);
        let reaped = tokio::time::timeout(Duration::from_secs(2), reaper_task)
            .await
            .expect("reaper task must terminate promptly on shutdown")
            .expect("reaper task must not panic");
        assert_eq!(
            reaped, 1,
            "background reaper must report exactly 1 evicted idle runtime"
        );
        assert!(
            !active_rt_dir.exists(),
            "evicted runtime temp cache rt_42 must be deleted"
        );
        assert!(
            !stale_pkg_tmp.exists(),
            "stale partial package .tmp file must be purged after TTL"
        );
        assert!(
            !tmp_root.exists(),
            "empty .tmp directory must be removed once all temp caches are purged"
        );

        let _ = tokio::fs::remove_dir_all(&root).await;
    }

    #[tokio::test]
    async fn unload_extension_immediately_evicts_runtime_and_temp_cache_and_blocks_disabled() {
        let root = temp_test_root("unload_disable");
        let pool = ExtensionRuntimePool::new(&root);
        let transport: Arc<dyn SandboxedHttpTransport> = Arc::new(NoopTransport);

        let row_a = inline_row(10, 1);
        let row_b = inline_row(20, 1);
        let _ = pool
            .get_or_load_with_transport(&row_a, None, Arc::clone(&transport))
            .await
            .expect("load extension A");
        let _ = pool
            .get_or_load_with_transport(&row_b, None, Arc::clone(&transport))
            .await
            .expect("load extension B");
        assert_eq!(pool.loaded_count(), 2, "both runtimes must be warm");

        let tmp_root = root.join("extensions").join(".tmp");
        let rt_a = tmp_root.join("rt_10");
        let rt_b = tmp_root.join("rt_20");
        tokio::fs::create_dir_all(&rt_a)
            .await
            .expect("create rt_10");
        tokio::fs::write(rt_a.join("blob.tmp"), b"a")
            .await
            .expect("write rt_10 file");
        tokio::fs::create_dir_all(&rt_b)
            .await
            .expect("create rt_20");
        tokio::fs::write(rt_b.join("blob.tmp"), b"b")
            .await
            .expect("write rt_20 file");

        assert!(
            pool.unload_extension(10, None).await,
            "unloading warm extension 10 must return true"
        );
        assert_eq!(pool.loaded_count(), 1, "only extension 20 should remain");
        assert!(
            !rt_a.exists(),
            "unloaded extension 10 temp directory must be removed immediately"
        );
        assert!(
            rt_b.is_dir(),
            "unrelated warm extension 20 temp directory must remain intact"
        );

        // Disabled extension must never be lazily re-instantiated.
        let disabled_a = inline_row(10, 0);
        let err = pool
            .get_or_load_with_transport(&disabled_a, None, Arc::clone(&transport))
            .await
            .expect_err("disabled extension must fail to load");
        assert!(
            matches!(err, ExtensionError::InvalidOrUnsupported { .. }),
            "disabled extension must return InvalidOrUnsupported, got: {err:?}"
        );
        assert_eq!(
            pool.loaded_count(),
            1,
            "disabled extension query must not allocate a runtime"
        );

        assert!(
            pool.unload_extension(20, None).await,
            "unloading warm extension 20 must return true"
        );
        assert!(
            pool.is_empty(),
            "pool must be empty after unloading all extensions"
        );
        assert!(!rt_b.exists(), "rt_20 temp directory must be removed");
        assert!(
            !tmp_root.exists(),
            "empty .tmp directory must be cleaned up after final unload"
        );

        let _ = tokio::fs::remove_dir_all(&root).await;
    }

    #[tokio::test]
    async fn lru_eviction_cleans_up_oldest_runtime_and_its_temp_dir() {
        let root = temp_test_root("lru_evict");
        let pool = ExtensionRuntimePool::new(&root);
        let transport: Arc<dyn SandboxedHttpTransport> = Arc::new(NoopTransport);

        let oldest_rt_dir = root.join("extensions").join(".tmp").join("rt_1");
        tokio::fs::create_dir_all(&oldest_rt_dir)
            .await
            .expect("create rt_1");

        let total = i64::try_from(MAX_CONCURRENT_WARM_RUNTIMES).expect("cap fits i64") + 1;
        for id in 1..=total {
            let row = inline_row(id, 1);
            let _ = pool
                .get_or_load_with_transport(&row, None, Arc::clone(&transport))
                .await
                .expect("load runtime within LRU pool");
            tokio::time::sleep(Duration::from_millis(2)).await;
        }

        assert_eq!(
            pool.loaded_count(),
            MAX_CONCURRENT_WARM_RUNTIMES,
            "warm pool must strictly enforce MAX_CONCURRENT_WARM_RUNTIMES cap"
        );
        assert!(
            !oldest_rt_dir.exists(),
            "LRU-evicted oldest runtime temp directory rt_1 must be purged"
        );
        assert!(
            !pool.unload_extension(1, None).await,
            "oldest extension 1 should already have been evicted by LRU"
        );

        let _ = tokio::fs::remove_dir_all(&root).await;
    }

    #[test]
    fn foreign_process_stage_dir_detection_matches_pid_prefix() {
        let my_pid = std::process::id();
        assert!(
            !is_foreign_process_stage_dir(&format!("stage_{my_pid}_1"), my_pid),
            "staging dir belonging to current process must not be flagged as foreign"
        );
        assert!(
            is_foreign_process_stage_dir("stage_4294967294_7", my_pid),
            "staging dir belonging to another PID must be flagged as foreign"
        );
        assert!(
            !is_foreign_process_stage_dir("rt_12", my_pid),
            "runtime temp dir must not match stage_ prefix"
        );
    }
}
