use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64};

use mangacore::Registry;
use tokio::sync::{Mutex, RwLock, watch};
use tokio::task::JoinHandle;

use crate::cache::{CatalogCache, ImageCache};
use crate::repo::Database;
use crate::repo::site_profiles::SqliteProfileStore;
use crate::services::app_release::AppReleaseInfo;
use crate::services::extension_runtime::ExtensionRuntimePool;
use crate::services::extraction_jobs::ExtractionJobManager;
use crate::services::sync::SyncManager;
use crate::services::url_manga::MangaLoadSlot;
use crate::settings::Settings;

#[derive(Debug)]
pub(crate) struct AppState {
    pub data_dir: PathBuf,
    pub db: Database,
    pub profiles: SqliteProfileStore,
    pub registry: Registry,
    pub images: ImageCache,
    pub catalogs: CatalogCache,
    pub settings: RwLock<Settings>,
    pub max_cache_mb: AtomicU32,
    pub proxy_key: [u8; 32],
    pub update_task: Mutex<Option<JoinHandle<()>>>,
    pub update_check_running: AtomicBool,
    pub update_cancel_gen: AtomicU64,
    pub update_cancel_tx: watch::Sender<u64>,
    pub update_install_running: AtomicBool,
    pub latest_release: RwLock<Option<AppReleaseInfo>>,
    pub sync: SyncManager,
    pub chapter_loads: Mutex<std::collections::HashMap<i64, MangaLoadSlot>>,
    pub active_import_cancel: Mutex<Option<mangacore::CancellationToken>>,
    pub url_manga_client: reqwest::Client,
    pub ext_runtime: ExtensionRuntimePool,
    pub extraction_jobs: ExtractionJobManager,
}

impl AppState {
    pub(crate) fn new(
        data_dir: PathBuf,
        db: Database,
        profiles: SqliteProfileStore,
        registry: Registry,
        images: ImageCache,
        settings: Settings,
        proxy_key: [u8; 32],
    ) -> Arc<Self> {
        let (update_cancel_tx, _update_rx) = watch::channel(0_u64);
        let ext_runtime = ExtensionRuntimePool::new(&data_dir);
        let url_manga_client = mangacore::url_manga::build_http_client().expect("url_manga client");

        let max_cache_mb = AtomicU32::new(settings.cache.max_mb);

        Arc::new(Self {
            data_dir,
            db,
            profiles,
            registry,
            images,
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
            chapter_loads: Mutex::new(std::collections::HashMap::new()),
            active_import_cancel: Mutex::new(None),
            url_manga_client,
            ext_runtime,
            extraction_jobs: ExtractionJobManager::new(),
        })
    }

    pub(crate) async fn current_settings(&self) -> Settings {
        self.settings.read().await.clone()
    }
}
