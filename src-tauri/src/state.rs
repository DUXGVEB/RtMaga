use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering};
use std::sync::{Arc, PoisonError, RwLock as StdRwLock};

use dashmap::DashMap;
use mangacore::ai_translate::unigram_tokenizer::UnigramTokenizer;
use mangacore::{DohConfig, ProxyConfig, Registry};
use tokio::sync::{Mutex, RwLock, Semaphore, watch};
use tokio::task::JoinHandle;

use crate::cache::{CatalogCache, ImageCache};
use crate::error::AppError;
use crate::repo::Database;
use crate::repo::site_profiles::SqliteProfileStore;
use crate::services::api_sources::ApiSourceService;
use crate::services::app_release::AppReleaseInfo;
use crate::services::cover_engine::CoverEngineManager;
use crate::services::engine_tune::EngineTuneManager;
use crate::services::extraction_jobs::ExtractionJobManager;
use crate::services::url_manga::MangaLoadSlot;
use crate::settings::Settings;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum TransportRefreshMode {
    IfChanged,
    Force,
}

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
    pub chapter_loads: Mutex<std::collections::HashMap<i64, MangaLoadSlot>>,
    pub active_import_cancel: Mutex<Option<mangacore::CancellationToken>>,
    url_manga_client: StdRwLock<Result<reqwest::Client, String>>,
    vpn_active: AtomicBool,
    system_proxy_url: StdRwLock<Option<String>>,
    pub extraction_jobs: ExtractionJobManager,
    pub cover_engine: CoverEngineManager,
    pub engine_tune: EngineTuneManager,
    pub api_sources: ApiSourceService,
    pub ai_translate_semaphore: Arc<Semaphore>,
    pub ai_local_nmt_lock: Arc<Mutex<()>>,
    pub ai_chapter_scripts: DashMap<String, String>,
    pub ai_chapter_prev_lines: DashMap<String, Vec<String>>,
    pub ai_active_cancels: DashMap<String, mangacore::CancellationToken>,
    pub webview_translate_cancel: Mutex<Option<mangacore::CancellationToken>>,
    pub ai_downloaded_nmt_packs: StdRwLock<Option<Vec<String>>>,
    pub ai_ner_tokenizer_path: StdRwLock<Option<PathBuf>>,
    pub ai_ner_tokenizer: StdRwLock<Option<(PathBuf, Arc<UnigramTokenizer>)>>,
    pub url_discover_cancel: Mutex<Option<mangacore::CancellationToken>>,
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
        let initial_net_ctx = mangacore::url_manga::UrlMangaNetworkContext {
            vpn_active: false,
            system_proxy_url: None,
            cookie_jar: Some(registry.http().cookie_jar()),
            user_agent: registry.http().preferred_webview_user_agent(),
        };
        let url_manga_client = StdRwLock::new(
            mangacore::url_manga::build_http_client_with_context(
                &settings.doh,
                &settings.proxy,
                &initial_net_ctx,
            )
            .map_err(|e| e.to_string()),
        );

        let max_cache_mb = AtomicU32::new(settings.cache.max_mb);
        let api_sources = ApiSourceService::new(data_dir.join("api_sources.json"));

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
            chapter_loads: Mutex::new(std::collections::HashMap::new()),
            active_import_cancel: Mutex::new(None),
            url_manga_client,
            vpn_active: AtomicBool::new(false),
            system_proxy_url: StdRwLock::new(None),
            extraction_jobs: ExtractionJobManager::new(),
            cover_engine: CoverEngineManager::new(),
            engine_tune: EngineTuneManager::new(),
            api_sources,
            ai_translate_semaphore: Arc::new(Semaphore::new(2)),
            ai_local_nmt_lock: Arc::new(Mutex::new(())),
            ai_chapter_scripts: DashMap::new(),
            ai_chapter_prev_lines: DashMap::new(),
            ai_active_cancels: DashMap::new(),
            webview_translate_cancel: Mutex::new(None),
            ai_downloaded_nmt_packs: StdRwLock::new(None),
            ai_ner_tokenizer_path: StdRwLock::new(None),
            ai_ner_tokenizer: StdRwLock::new(None),
            url_discover_cancel: Mutex::new(None),
        })
    }

    pub(crate) fn is_vpn_active(&self) -> bool {
        self.vpn_active.load(Ordering::Acquire)
    }

    pub(crate) fn cached_nmt_packs(&self) -> Option<Vec<String>> {
        self.ai_downloaded_nmt_packs
            .read()
            .unwrap_or_else(PoisonError::into_inner)
            .clone()
    }

    pub(crate) fn set_cached_nmt_packs(&self, packs: Vec<String>) {
        *self
            .ai_downloaded_nmt_packs
            .write()
            .unwrap_or_else(PoisonError::into_inner) = Some(packs);
    }

    pub(crate) fn cached_ner_tokenizer_path(&self) -> Option<PathBuf> {
        self.ai_ner_tokenizer_path
            .read()
            .unwrap_or_else(PoisonError::into_inner)
            .clone()
    }

    pub(crate) fn set_cached_ner_tokenizer_path(&self, path: Option<PathBuf>) {
        *self
            .ai_ner_tokenizer_path
            .write()
            .unwrap_or_else(PoisonError::into_inner) = path;
    }

    pub(crate) fn get_or_load_ner_tokenizer(
        &self,
        path: &Path,
    ) -> Result<Arc<UnigramTokenizer>, AppError> {
        if let Some((cached_path, tok)) = self
            .ai_ner_tokenizer
            .read()
            .unwrap_or_else(PoisonError::into_inner)
            .as_ref()
            && cached_path == path
        {
            return Ok(Arc::clone(tok));
        }
        let loaded = Arc::new(
            UnigramTokenizer::from_file(path).map_err(|message| AppError::Internal { message })?,
        );
        *self
            .ai_ner_tokenizer
            .write()
            .unwrap_or_else(PoisonError::into_inner) =
            Some((path.to_path_buf(), Arc::clone(&loaded)));
        Ok(loaded)
    }

    pub(crate) fn clear_ner_tokenizer(&self) {
        *self
            .ai_ner_tokenizer
            .write()
            .unwrap_or_else(PoisonError::into_inner) = None;
        *self
            .ai_ner_tokenizer_path
            .write()
            .unwrap_or_else(PoisonError::into_inner) = None;
    }

    pub(crate) async fn current_settings(&self) -> Settings {
        self.settings.read().await.clone()
    }

    pub(crate) fn url_manga_client(&self) -> Result<reqwest::Client, AppError> {
        let guard = self
            .url_manga_client
            .read()
            .unwrap_or_else(PoisonError::into_inner);
        guard
            .clone()
            .map_err(|message| AppError::Network { message })
    }

    pub(crate) fn url_manga_client_or_err(
        &self,
    ) -> Result<reqwest::Client, mangacore::url_manga::UrlMangaError> {
        let guard = self
            .url_manga_client
            .read()
            .unwrap_or_else(PoisonError::into_inner);
        guard
            .clone()
            .map_err(mangacore::url_manga::UrlMangaError::Network)
    }

    pub(crate) fn rebuild_url_manga_client(&self, doh: &DohConfig, proxy: &ProxyConfig) {
        let network_ctx = mangacore::url_manga::UrlMangaNetworkContext {
            vpn_active: self.vpn_active.load(Ordering::Acquire),
            system_proxy_url: self
                .system_proxy_url
                .read()
                .unwrap_or_else(PoisonError::into_inner)
                .clone(),
            cookie_jar: Some(self.registry.http().cookie_jar()),
            user_agent: self.registry.http().preferred_webview_user_agent(),
        };
        let rebuilt =
            mangacore::url_manga::build_http_client_with_context(doh, proxy, &network_ctx)
                .map_err(|e| e.to_string());
        let mut guard = self
            .url_manga_client
            .write()
            .unwrap_or_else(PoisonError::into_inner);
        *guard = rebuilt;
    }

    pub(crate) async fn refresh_network_transport(
        &self,
        routing_ctx: mangacore::doh::DohRoutingContext,
        system_proxy_url: Option<String>,
        mode: TransportRefreshMode,
    ) {
        let vpn_active = matches!(
            routing_ctx,
            mangacore::doh::DohRoutingContext::SystemVpnActive
        );
        let prev_vpn = self.vpn_active.swap(vpn_active, Ordering::AcqRel);
        let proxy_changed = {
            let mut guard = self
                .system_proxy_url
                .write()
                .unwrap_or_else(PoisonError::into_inner);
            if *guard == system_proxy_url {
                false
            } else {
                guard.clone_from(&system_proxy_url);
                true
            }
        };
        if mode == TransportRefreshMode::IfChanged && prev_vpn == vpn_active && !proxy_changed {
            return;
        }
        let settings = self.current_settings().await;
        self.registry
            .http()
            .rebuild_for_network_change(routing_ctx, system_proxy_url.as_deref());
        self.rebuild_url_manga_client(&settings.doh, &settings.proxy);
        crate::image_proxy::clear_all_retry_caches();
    }
}
