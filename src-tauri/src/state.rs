//! Shared application state owned by the Tauri runtime.

use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64};

use mangacore::{CancellationToken, Registry};
use tokio::sync::{Mutex, RwLock, watch};
use tokio::task::JoinHandle;

use crate::cache::{CatalogCache, ChapterCache, ImageCache};
use crate::repo::Database;
use crate::repo::site_profiles::SqliteProfileStore;
use crate::services::app_release::AppReleaseInfo;
use crate::services::extension_runtime::ExtensionRuntimePool;
use crate::services::sync::SyncManager;
use crate::settings::Settings;

/// Central state injected into Tauri commands, background tasks, and the `img://` proxy.
#[derive(Debug)]
pub(crate) struct AppState {
    /// Local application data directory (`<app_local_data_dir>`), housing `rtmaga.db`, `cache/`, and `cbz/`.
    pub data_dir: PathBuf,
    /// Local SQLite database handle.
    pub db: Database,
    /// Self-learning, self-healing per-host extraction profile store backed by SQLite `site_profiles`.
    pub profiles: SqliteProfileStore,
    /// Domain-agnostic Adaptive Source Engine facade and shared HTTP client.
    pub registry: Registry,
    /// Disk-backed LRU image cache.
    pub images: ImageCache,
    /// Short-lived in-memory chapter metadata cache.
    pub chapters: ChapterCache,
    /// Short-lived in-memory catalog & filter page cache.
    pub catalogs: CatalogCache,
    /// Live user settings synchronized with SQLite.
    pub settings: RwLock<Settings>,
    /// Lock-free mirror of `settings.cache.max_mb` for hot `img://` proxy requests.
    pub max_cache_mb: AtomicU32,
    /// Persistent local HMAC key securing `img://` proxy tokens across app restarts.
    pub proxy_key: [u8; 32],
    /// Handle to the background periodic update-checker task.
    pub update_task: Mutex<Option<JoinHandle<()>>>,
    /// Guards against overlapping manual and scheduled chapter-update runs.
    pub update_check_running: AtomicBool,
    /// Monotonic cancellation counter for aborting an in-progress chapter update check.
    pub update_cancel_gen: AtomicU64,
    /// Broadcast channel notifying in-flight update tasks when the user cancels a check.
    pub update_cancel_tx: watch::Sender<u64>,
    /// Guards against concurrent in-app update downloads/installations.
    pub update_install_running: AtomicBool,
    /// Cached result of the latest application release check.
    pub latest_release: RwLock<Option<AppReleaseInfo>>,
    /// Serverless peer-to-peer LAN synchronization session coordinator.
    pub sync: SyncManager,
    /// Monotonic counter of primary chapter load requests for cancelling superseded scrapes.
    pub chapter_load_seq: AtomicU64,
    /// Broadcast channel notifying in-flight chapter loads when a newer primary request starts.
    pub chapter_cancel_tx: watch::Sender<u64>,
    /// Active request-scoped primary chapter abort handle `(client_request_id, cancel_token)`.
    pub active_chapter_abort: std::sync::Mutex<Option<(u64, CancellationToken)>>,
    /// Active request-scoped URL resolve abort handle `(client_request_id, cancel_token)`.
    pub active_resolve_abort: std::sync::Mutex<Option<(u64, CancellationToken)>>,
    /// Lazy-loading multi-runtime pool for installed third-party extensions.
    pub ext_runtime: ExtensionRuntimePool,
}

impl AppState {
    /// Constructs [`AppState`] with a persistent local proxy HMAC key.
    pub(crate) fn new(
        data_dir: PathBuf,
        db: Database,
        profiles: SqliteProfileStore,
        registry: Registry,
        images: ImageCache,
        settings: Settings,
        proxy_key: [u8; 32],
    ) -> Arc<Self> {
        let (chapter_cancel_tx, _rx) = watch::channel(0_u64);
        let (update_cancel_tx, _update_rx) = watch::channel(0_u64);
        let ext_runtime = ExtensionRuntimePool::new(&data_dir);

        let max_cache_mb = AtomicU32::new(settings.cache.max_mb);

        Arc::new(Self {
            data_dir,
            db,
            profiles,
            registry,
            images,
            chapters: ChapterCache::new(),
            catalogs: CatalogCache::new(),
            settings: RwLock::new(settings),
            max_cache_mb,
            proxy_key,
            update_task: Mutex::new(None),
            update_check_running: AtomicBool::new(false),
            update_cancel_gen: AtomicU64::new(0),
            update_cancel_tx,
            update_install_running: AtomicBool::new(false),
            latest_release: RwLock::new(None),
            sync: SyncManager::new(),
            chapter_load_seq: AtomicU64::new(0),
            chapter_cancel_tx,
            active_chapter_abort: std::sync::Mutex::new(None),
            active_resolve_abort: std::sync::Mutex::new(None),
            ext_runtime,
        })
    }

    /// Returns a cloned snapshot of the current [`Settings`].
    pub(crate) async fn current_settings(&self) -> Settings {
        self.settings.read().await.clone()
    }
}
