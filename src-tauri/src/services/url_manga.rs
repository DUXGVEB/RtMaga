use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, LazyLock};
use std::time::Duration;

use dashmap::DashMap;

use mangacore::pipeline::{ApiSourceError, Layer0ChapterOutcome, Layer0SeriesOutcome};
use mangacore::url_manga::download::{
    LayerPinMode, chapter_folder_name, download_single_chapter_with_pin_mode, list_chapter_pages,
};
use mangacore::url_manga::failure::{
    FetchFailure, LiveDnsProber, clear_host_clearance,
    clear_host_read_mode as clear_runtime_read_mode, diagnose_network_failure,
    get_active_clearance, get_host_read_mode as get_runtime_read_mode, host_from_url,
    is_offline_error_text, is_reset_error_text, is_timeout_error_text, set_host_clearance,
    set_host_read_mode as set_runtime_read_mode,
};
use mangacore::url_manga::meta::{
    extract_chapter_list_from_html, extract_chapter_number_str,
    extract_chapters_from_captured_json, extract_chapters_from_embedded_json,
    fetch_series_info_with_runtime,
};
use mangacore::url_manga::rating_sources::enrich_external_ratings;
use mangacore::url_manga::{UrlMangaError, series_dir_name, validate_url};
use mangacore::{
    CancellationToken, ChapterAccessState, ChapterOrderHint, ChapterRef,
    DEFAULT_LOGIN_SESSION_TTL_SECS, FastHtmlChaptersOutcome, HostAuthSession,
    HostAuthSessionSummary, ScopedCookieEntry, SiteId, UpdateAdapterKind, classify_update_error,
    fetch_chapters_fast_html, fetch_series_chapters_webview_fast, filter_incremental_new_chapters,
    normalize_auth_domain, normalize_cookie_domain, normalize_host_key, normalize_url,
    sanitize_storage_token, try_rest_manga_v5_series_feed_fast, with_auth_sessions,
};
use serde::Serialize;
use sha2::{Digest, Sha256};
use tauri::{AppHandle, Emitter};
use tokio::sync::{Semaphore, watch};
use url::Url;

use crate::android_env;
use crate::android_webview::{
    self, AndroidUrlMangaWebView, ChallengeSessionReply, LoginWebViewLabels, ReaderWebViewLabels,
    ReaderWebViewRequest,
};
use crate::cache::{CacheMangaStats, CacheSourceStats, CoverHydrationTarget};
use crate::error::AppError;
use crate::image_proxy::encode_page_token;
use crate::repo::Database;
use crate::repo::manga::{ChapterRow, MangaRow, OfflineMangaDetails, UpdateMetaPatch};
use crate::services::api_sources;
use crate::services::library::{self, MangaView};
use crate::services::reader::{ChapterView, PageImageView};
use crate::state::AppState;

const MIN_FREE_SPACE_BYTES: u64 = 150 * 1024 * 1024;
const METADATA_MISSING_KEY: &str = "metadata_missing_manga_ids_v1";
const CACHE_CLEARED_AT_KEY: &str = "offline_cache_cleared_at_v1";
static LOAD_GENERATION: AtomicU64 = AtomicU64::new(1);
static OFFLINE_ROOT_CANON_CACHE: LazyLock<DashMap<PathBuf, PathBuf>> = LazyLock::new(DashMap::new);
static UPDATE_WEBVIEW_SEM: LazyLock<Semaphore> = LazyLock::new(|| Semaphore::new(1));
const UPDATE_HTTP_TIMEOUT_SECS: u64 = 8;
const UPDATE_WEBVIEW_TIMEOUT_SECS: u64 = 14;
const FOREGROUND_HARD_DEADLINE_SECS: u64 = 24;

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct ImportMangaResult {
    pub manga: MangaView,
    pub start_chapter_url: Option<String>,
    pub metadata_missing: bool,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct WebViewReaderOutcome {
    pub action: String,
    pub manga_id: i64,
    pub final_url: String,
    pub final_title: String,
    pub bookmarked: bool,
    pub error: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct MangaDownloadProgressEvent {
    pub manga_id: i64,
    pub status: String,
    pub completed_chapters: usize,
    pub failed_chapters: usize,
    pub total_chapters: usize,
    pub current_chapter_index: Option<usize>,
    pub current_chapter_number: Option<String>,
    pub current_chapter_status: Option<String>,
    pub images_done: usize,
    pub images_total: usize,
    pub error: Option<String>,
}

#[derive(Debug, Clone)]
pub(crate) enum LoadOutcome {
    Ready,
    Cancelled,
    Failed(String),
    ApiError(ApiSourceError),
}

enum ChapterDownloadErr {
    UrlManga(UrlMangaError),
    ApiTerminal(ApiSourceError),
}

#[derive(Debug)]
pub(crate) struct ActiveChapterLoad {
    generation: u64,
    chapter_url: String,
    token: CancellationToken,
    done: watch::Receiver<Option<LoadOutcome>>,
}

#[derive(Debug, Default)]
pub(crate) struct MangaLoadSlot {
    last_seq: u64,
    active: Option<ActiveChapterLoad>,
}

impl MangaLoadSlot {
    pub(crate) fn is_active(&self) -> bool {
        self.active.is_some()
    }
}

pub(crate) fn offline_root(data_dir: &Path) -> PathBuf {
    data_dir.join("offline_manga")
}

pub(crate) fn is_offline_manga_url(url: &str) -> bool {
    url.starts_with("offline-manga://")
}

fn is_debug_emulator_local(raw: &str) -> bool {
    if !cfg!(debug_assertions) {
        return false;
    }
    Url::parse(raw.trim())
        .ok()
        .and_then(|u| u.host_str().map(str::to_owned))
        .is_some_and(|h| h == "10.0.2.2" || h == "127.0.0.1")
}

fn manga_dir_name_for_url(series_url: &Url) -> String {
    let base = series_dir_name(series_url);
    let trimmed = series_url.as_str().trim_end_matches('/');
    let digest = Sha256::digest(trimmed.as_bytes());
    let mut suffix = String::with_capacity(8);
    for b in &digest[..4] {
        use std::fmt::Write as _;
        let _ = write!(suffix, "{b:02x}");
    }
    let prefix: String = base
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | '_') {
                c.to_ascii_lowercase()
            } else {
                '_'
            }
        })
        .take(68)
        .collect::<String>()
        .trim_matches(['_', '.'])
        .to_owned();
    if prefix.is_empty() {
        format!("m_{suffix}")
    } else {
        format!("{prefix}_{suffix}")
    }
}

fn canonical_site_key(host: &str) -> String {
    let bare = normalize_host_key(host);
    let label = if bare.is_empty() {
        "web"
    } else {
        bare.as_str()
    };
    SiteId::generic(label).as_storage_key()
}

fn check_free_space(app: &AppHandle) -> Result<(), AppError> {
    if let Some(avail) = android_env::get_available_storage_bytes(app)
        && avail < MIN_FREE_SPACE_BYTES
    {
        return Err(AppError::Internal {
            message: format!(
                "INSUFFICIENT_STORAGE: {} MB available, need at least 150 MB",
                avail / (1024 * 1024)
            ),
        });
    }
    Ok(())
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum WebViewAvailability {
    Available,
    Unavailable,
}

fn encode_other_fetch_failure(
    url: &str,
    host: String,
    detail: String,
    webview: WebViewAvailability,
) -> AppError {
    let failure = FetchFailure::Other {
        url: url.to_owned(),
        host,
        detail,
        is_offline: false,
        is_timeout: false,
        webview_unavailable: webview == WebViewAvailability::Unavailable,
    };
    AppError::Internal {
        message: failure.encode_envelope(),
    }
}

async fn encode_login_required_failure(
    state: &AppState,
    target_url: &str,
    fallback_host: String,
    login_url: &str,
) -> AppError {
    let h = host_from_url(login_url);
    let eff_host = if h.is_empty() { fallback_host } else { h };
    let target_for_check = Url::parse(login_url)
        .or_else(|_| Url::parse(target_url))
        .ok();
    let expired = target_for_check
        .as_ref()
        .is_some_and(|parsed| state.registry.http().has_active_login_session_for(parsed));
    if expired && !eff_host.is_empty() {
        state.registry.http().clear_login_session(&eff_host);
        let _ = state.db.delete_host_login_session(&eff_host).await;
        let root = offline_root(&state.data_dir);
        clear_host_clearance(&root, &eff_host);
    }
    let failure = FetchFailure::LoginRequired {
        url: target_url.to_owned(),
        host: eff_host,
        expired,
    };
    AppError::Internal {
        message: failure.encode_envelope(),
    }
}

async fn map_url_manga_err_with_diag(
    app: &AppHandle,
    state: &AppState,
    target_url: &str,
    err: UrlMangaError,
) -> AppError {
    let host = host_from_url(target_url);
    match err {
        UrlMangaError::CatalogPage(u) => AppError::Internal {
            message: format!("CATALOG_PAGE: {u}"),
        },
        UrlMangaError::LoginRequired(u) => {
            encode_login_required_failure(state, target_url, host, &u).await
        }
        UrlMangaError::PaidContent(u) => {
            let h = host_from_url(&u);
            let failure = FetchFailure::PaidContent {
                url: u,
                host: if h.is_empty() { host } else { h },
            };
            AppError::Internal {
                message: failure.encode_envelope(),
            }
        }
        UrlMangaError::Cancelled => AppError::Cancelled { code: "CANCELLED" },
        UrlMangaError::Challenge {
            url,
            status,
            markers,
        } => {
            let h = host_from_url(&url);
            let failure = FetchFailure::Challenge {
                url,
                host: if h.is_empty() { host } else { h },
                status,
                markers,
            };
            AppError::Internal {
                message: failure.encode_envelope(),
            }
        }
        UrlMangaError::CanvasProtected { url, signals } => {
            let h = host_from_url(&url);
            let (canvas_count, html_image_count) =
                mangacore::url_manga::failure::parse_canvas_signal_counts(&signals);
            let failure = FetchFailure::CanvasProtected {
                url,
                host: if h.is_empty() { host } else { h },
                signals,
                canvas_count,
                html_image_count,
            };
            AppError::Internal {
                message: failure.encode_envelope(),
            }
        }
        UrlMangaError::ProtectedContent(u) => {
            let h = host_from_url(&u);
            let failure = FetchFailure::CanvasProtected {
                url: u,
                host: if h.is_empty() { host } else { h },
                signals: vec!["canvas_extraction_blocked".to_owned()],
                canvas_count: 1,
                html_image_count: 0,
            };
            AppError::Internal {
                message: failure.encode_envelope(),
            }
        }
        UrlMangaError::Network(msg) => {
            if msg.contains("WEBVIEW_UNAVAILABLE") {
                return encode_other_fetch_failure(
                    target_url,
                    host,
                    msg,
                    WebViewAvailability::Unavailable,
                );
            }
            if is_reset_error_text(&msg)
                || is_timeout_error_text(&msg)
                || is_offline_error_text(&msg)
            {
                let private_dns = android_env::get_private_dns_info(app);
                if let Ok(failure) = tokio::time::timeout(
                    Duration::from_secs(2),
                    diagnose_network_failure(target_url, &msg, &private_dns, &LiveDnsProber),
                )
                .await
                {
                    return AppError::Internal {
                        message: failure.encode_envelope(),
                    };
                }
            }
            encode_other_fetch_failure(target_url, host, msg, WebViewAvailability::Available)
        }
        other => encode_other_fetch_failure(
            target_url,
            host,
            other.to_string(),
            WebViewAvailability::Available,
        ),
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum MetadataMissingState {
    Missing,
    Present,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum ChapterLoadPolicy {
    CacheOrFetch,
    CacheOnly,
}

pub(crate) async fn is_manga_metadata_missing(
    state: &AppState,
    manga_id: i64,
) -> Result<bool, AppError> {
    let raw: Option<(String,)> = sqlx::query_as("SELECT value FROM settings WHERE key = ?")
        .bind(METADATA_MISSING_KEY)
        .fetch_optional(state.db.pool())
        .await?;
    let ids: HashSet<i64> = raw
        .and_then(|(v,)| serde_json::from_str(&v).ok())
        .unwrap_or_default();
    Ok(ids.contains(&manga_id))
}

pub(crate) async fn set_manga_metadata_missing(
    state: &AppState,
    manga_id: i64,
    missing: MetadataMissingState,
) -> Result<(), AppError> {
    let raw: Option<(String,)> = sqlx::query_as("SELECT value FROM settings WHERE key = ?")
        .bind(METADATA_MISSING_KEY)
        .fetch_optional(state.db.pool())
        .await?;
    let mut ids: HashSet<i64> = raw
        .and_then(|(v,)| serde_json::from_str(&v).ok())
        .unwrap_or_default();
    let changed = match missing {
        MetadataMissingState::Missing => ids.insert(manga_id),
        MetadataMissingState::Present => ids.remove(&manga_id),
    };
    if changed && let Ok(json) = serde_json::to_string(&ids) {
        sqlx::query(
            "INSERT INTO settings (key, value) VALUES (?, ?)
             ON CONFLICT(key) DO UPDATE SET value = excluded.value",
        )
        .bind(METADATA_MISSING_KEY)
        .bind(json)
        .execute(state.db.pool())
        .await?;
    }
    Ok(())
}

pub(crate) fn get_host_read_mode(state: &AppState, raw_url: &str) -> Option<String> {
    let host = host_from_url(raw_url);
    if host.is_empty() {
        return None;
    }
    let root = offline_root(&state.data_dir);
    get_runtime_read_mode(&root, &host)
}

pub(crate) fn set_host_read_mode(state: &AppState, raw_url: &str, mode: &str) {
    let host = host_from_url(raw_url);
    if host.is_empty() {
        return;
    }
    let root = offline_root(&state.data_dir);
    let _ = std::fs::create_dir_all(&root);
    set_runtime_read_mode(&root, &host, mode);
}

pub(crate) fn clear_host_read_mode(state: &AppState, raw_url: &str) {
    let host = host_from_url(raw_url);
    if host.is_empty() {
        return;
    }
    let root = offline_root(&state.data_dir);
    clear_runtime_read_mode(&root, &host);
}

fn is_interstitial_title(title: &str) -> bool {
    let low = title.trim().to_ascii_lowercase();
    if low.is_empty() {
        return false;
    }
    [
        "just a moment",
        "attention required",
        "checking your browser",
        "verify you are human",
        "ddos-guard",
    ]
    .iter()
    .any(|needle| low.contains(needle))
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum HostLoginStatus {
    Completed,
    Cancelled,
    TimedOut,
    GoogleBlocked,
    NetworkError,
    WebviewError,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct HostLoginOutcome {
    pub status: HostLoginStatus,
    pub domain: String,
    pub has_credentials: bool,
    pub still_on_login_page: bool,
    pub error_detail: Option<String>,
}

fn ensure_https_login_url(raw_url: &str) -> Result<Url, AppError> {
    let mut parsed = normalize_url(raw_url.trim()).map_err(AppError::from)?;
    if parsed.scheme().eq_ignore_ascii_case("http") {
        parsed
            .set_scheme("https")
            .map_err(|()| AppError::InvalidUrl {
                message: "login requires https URL".to_owned(),
            })?;
    }
    if !parsed.scheme().eq_ignore_ascii_case("https") {
        return Err(AppError::InvalidUrl {
            message: "login requires https URL".to_owned(),
        });
    }
    mangacore::http::validate_public_http_url(&parsed).map_err(AppError::from)?;
    Ok(parsed)
}

async fn persist_login_credentials(
    state: &AppState,
    domain: &str,
    reply: &crate::android_webview::LoginSessionReply,
) -> bool {
    let mut seen = HashSet::new();
    let mut scoped_cookies: Vec<ScopedCookieEntry> = Vec::new();
    for c in &reply.cookies {
        let clean_host = normalize_cookie_domain(&c.host);
        let clean_name = c.name.trim();
        let clean_val = c.value.trim();
        if clean_host.is_empty()
            || clean_name.is_empty()
            || clean_val.contains(['\r', '\n'])
            || !seen.insert((clean_host.clone(), clean_name.to_owned()))
        {
            continue;
        }
        scoped_cookies.push(ScopedCookieEntry {
            name: clean_name.to_owned(),
            value: clean_val.to_owned(),
            domain: clean_host,
            include_subdomains: c.include_subdomains,
            path: "/".to_owned(),
            secure_only: true,
        });
    }

    let auth_token = sanitize_storage_token(reply.auth_token.as_deref());
    let has_credentials = !scoped_cookies.is_empty() || auth_token.is_some();
    if !has_credentials || domain.is_empty() {
        return false;
    }

    let now_u64 = u64::try_from(crate::repo::now_unix_secs().max(0)).unwrap_or(0);
    let effective_ua = {
        let trimmed = reply.user_agent.trim();
        if trimmed.is_empty() {
            mangacore::http::DEFAULT_USER_AGENT.to_owned()
        } else {
            trimmed.to_owned()
        }
    };
    let session = HostAuthSession {
        domain: domain.to_owned(),
        user_agent: effective_ua.clone(),
        cookies: scoped_cookies,
        auth_token,
        updated_at: now_u64,
        expires_at: now_u64.saturating_add(DEFAULT_LOGIN_SESSION_TTL_SECS),
    };
    state.registry.http().set_login_session(session.clone());
    let _ = state.db.upsert_host_login_session(&session).await;

    let root = offline_root(&state.data_dir);
    let _ = std::fs::create_dir_all(&root);
    set_host_clearance(&root, domain, &effective_ua, DEFAULT_LOGIN_SESSION_TTL_SECS);
    if let Ok(final_u) = Url::parse(&reply.final_url)
        && let Some(fh) = final_u.host_str()
        && normalize_auth_domain(fh) != domain
    {
        set_host_clearance(&root, fh, &effective_ua, DEFAULT_LOGIN_SESSION_TTL_SECS);
    }

    let settings = state.current_settings().await;
    state.rebuild_url_manga_client(&settings.doh, &settings.proxy);
    state.catalogs.invalidate_all();
    crate::image_proxy::clear_all_retry_caches();
    true
}

pub(crate) async fn open_host_login(
    app: &AppHandle,
    state: &AppState,
    raw_url: &str,
    labels: LoginWebViewLabels,
) -> Result<HostLoginOutcome, AppError> {
    let parsed = ensure_https_login_url(raw_url)?;
    let initial_domain = parsed
        .host_str()
        .map(normalize_auth_domain)
        .unwrap_or_default();

    let reply = android_webview::open_login_session(app.clone(), parsed.to_string(), labels)
        .await
        .map_err(|message| AppError::Internal { message })?;

    let final_domain = Url::parse(&reply.final_url)
        .ok()
        .and_then(|u| u.host_str().map(normalize_auth_domain))
        .filter(|d| !d.is_empty());
    let domain = if initial_domain.is_empty() {
        final_domain.unwrap_or_else(|| normalize_auth_domain(&reply.host))
    } else {
        initial_domain
    };

    let status = match reply.status.as_str() {
        "completed" => HostLoginStatus::Completed,
        "timed_out" => HostLoginStatus::TimedOut,
        "google_blocked" => HostLoginStatus::GoogleBlocked,
        "network_error" => HostLoginStatus::NetworkError,
        "webview_error" => HostLoginStatus::WebviewError,
        _ => HostLoginStatus::Cancelled,
    };

    if status != HostLoginStatus::Completed {
        return Ok(HostLoginOutcome {
            status,
            domain,
            has_credentials: false,
            still_on_login_page: reply.still_on_login_page,
            error_detail: reply.error_detail,
        });
    }

    let has_credentials = persist_login_credentials(state, &domain, &reply).await;
    Ok(HostLoginOutcome {
        status: HostLoginStatus::Completed,
        domain,
        has_credentials,
        still_on_login_page: reply.still_on_login_page,
        error_detail: None,
    })
}

pub(crate) async fn list_host_login_sessions(
    state: &AppState,
) -> Result<Vec<HostAuthSessionSummary>, AppError> {
    state.db.list_host_login_domains().await
}

pub(crate) async fn logout_host_login_session(
    app: &AppHandle,
    state: &AppState,
    raw_domain: &str,
) -> Result<Vec<HostAuthSessionSummary>, AppError> {
    let domain = normalize_auth_domain(raw_domain);
    if !domain.is_empty() {
        state.registry.http().clear_login_session(&domain);
        let _ = state.db.delete_host_login_session(&domain).await;
        let root = offline_root(&state.data_dir);
        clear_host_clearance(&root, &domain);
        let _ = android_webview::clear_web_login_data(app.clone(), Some(domain)).await;
        let settings = state.current_settings().await;
        state.rebuild_url_manga_client(&settings.doh, &settings.proxy);
        state.catalogs.invalidate_all();
        crate::image_proxy::clear_all_retry_caches();
    }
    state.db.list_host_login_domains().await
}

pub(crate) async fn clear_all_host_login_sessions(
    app: &AppHandle,
    state: &AppState,
) -> Result<Vec<HostAuthSessionSummary>, AppError> {
    let existing = state.db.list_host_login_domains().await.unwrap_or_default();
    state.registry.http().clear_all_login_sessions();
    state.db.delete_all_host_login_sessions().await?;
    let root = offline_root(&state.data_dir);
    for item in existing {
        clear_host_clearance(&root, &item.domain);
    }
    let _ = android_webview::clear_web_login_data(app.clone(), None).await;
    let settings = state.current_settings().await;
    state.rebuild_url_manga_client(&settings.doh, &settings.proxy);
    state.catalogs.invalidate_all();
    crate::image_proxy::clear_all_retry_caches();
    Ok(Vec::new())
}

pub(crate) async fn solve_host_challenge(
    app: &AppHandle,
    state: &AppState,
    raw_url: &str,
    cancel_label: &str,
    done_label: &str,
) -> Result<ChallengeSessionReply, AppError> {
    let parsed = Url::parse(raw_url.trim()).map_err(|e| AppError::Internal {
        message: format!("invalid url: {e}"),
    })?;
    let reply = android_webview::open_challenge_session(
        app.clone(),
        parsed.to_string(),
        String::new(),
        cancel_label.to_owned(),
        done_label.to_owned(),
    )
    .await
    .map_err(|message| AppError::Internal { message })?;

    if !reply.cancelled && !reply.timed_out && reply.webview_error.is_none() {
        let cookies = reply.cookies_header.trim();
        let ua = reply.user_agent.trim();
        let ttl_secs = if reply.expires_in_secs > 0 {
            reply.expires_in_secs.clamp(60, 86_400)
        } else {
            86_400
        };
        if !cookies.is_empty() {
            let ttl = std::time::Duration::from_secs(ttl_secs);
            let ttl_i64 = i64::try_from(ttl_secs).unwrap_or(86_400);
            let initial_host = host_from_url(raw_url);
            if !initial_host.is_empty() {
                state
                    .registry
                    .http()
                    .set_clearance(&initial_host, ua, cookies, ttl);
                let _ = state
                    .db
                    .upsert_host_clearance_cookie(&initial_host, ua, cookies, ttl_i64)
                    .await;
            }
            let final_host = host_from_url(&reply.final_url);
            if !final_host.is_empty() && final_host != initial_host {
                state
                    .registry
                    .http()
                    .set_clearance(&final_host, ua, cookies, ttl);
                let _ = state
                    .db
                    .upsert_host_clearance_cookie(&final_host, ua, cookies, ttl_i64)
                    .await;
            }
            state.catalogs.invalidate_all();
        }
    }

    Ok(reply)
}

pub(crate) fn confirm_host_challenge(
    state: &AppState,
    raw_url: &str,
    final_url: Option<&str>,
    user_agent: Option<&str>,
    expires_in_secs: Option<u64>,
) {
    let root = offline_root(&state.data_dir);
    let _ = std::fs::create_dir_all(&root);
    let ua = user_agent
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or_default();
    let ttl = expires_in_secs.filter(|&v| v > 0).unwrap_or(7200);
    let initial_host = host_from_url(raw_url);
    if !initial_host.is_empty() {
        set_host_clearance(&root, &initial_host, ua, ttl);
    }
    if let Some(fu) = final_url {
        let final_host = host_from_url(fu);
        if !final_host.is_empty() && final_host != initial_host {
            set_host_clearance(&root, &final_host, ua, ttl);
        }
    }
}

async fn ensure_webview_manga_entry(
    state: &AppState,
    raw_url: &str,
    title_hint: Option<&str>,
) -> Result<(i64, bool, String), AppError> {
    let parsed = Url::parse(raw_url.trim()).map_err(|e| AppError::Internal {
        message: format!("invalid url: {e}"),
    })?;
    let normalized =
        normalize_url(parsed.as_str()).map_or_else(|_| parsed.to_string(), String::from);
    if let Some(existing) = state.db.find_manga_by_url(&normalized).await? {
        let bookmarked = state.db.is_bookmarked(existing.id).await?;
        return Ok((existing.id, bookmarked, existing.title));
    }
    if let Some(ch_manga_id) = state.db.find_manga_id_by_chapter_url(&normalized).await?
        && let Some(existing) = state.db.get_manga_by_id(ch_manga_id).await?
    {
        let bookmarked = state.db.is_bookmarked(existing.id).await?;
        return Ok((existing.id, bookmarked, existing.title));
    }
    let host = parsed.host_str().unwrap_or("web").to_ascii_lowercase();
    let title = title_hint
        .map(str::trim)
        .filter(|s| !s.is_empty() && !is_interstitial_title(s))
        .unwrap_or(&host)
        .to_owned();
    let site_key = canonical_site_key(&host);
    let manga_dir_name = manga_dir_name_for_url(&parsed);
    let db_chapters = vec![(
        normalized.clone(),
        title.clone(),
        extract_chapter_number_str(&normalized).or(Some(1.0_f64)),
        chapter_folder_name(&normalized),
        "pending".to_owned(),
        0_i64,
    )];
    let manga_id = state
        .db
        .upsert_offline_manga(
            &normalized,
            &site_key,
            &title,
            None,
            &[],
            &OfflineMangaDetails {
                alt_titles: &[],
                description: None,
                ratings_json: None,
                source_cover_url: None,
            },
            &manga_dir_name,
            "none",
            &db_chapters,
        )
        .await?;
    let _ = set_manga_metadata_missing(state, manga_id, MetadataMissingState::Missing).await;
    let _ = crate::services::sources::ensure_source_db_only_for_url(state, &parsed, &[]).await;
    let bookmarked = state.db.is_bookmarked(manga_id).await?;
    Ok((manga_id, bookmarked, title))
}

pub(crate) async fn record_webview_reader_progress(
    state: &AppState,
    manga_id: i64,
    current_url: &str,
    title: &str,
    scroll_ratio: f64,
    migrated_origin_host: Option<&str>,
) -> Result<(), AppError> {
    let trimmed_url = current_url.trim();
    if trimmed_url.is_empty() {
        return Ok(());
    }
    let Ok(parsed) = Url::parse(trimmed_url) else {
        return Ok(());
    };
    if !matches!(parsed.scheme(), "http" | "https") {
        return Ok(());
    }
    let cand_host = parsed.host_str().unwrap_or_default();
    let manga_row_opt = state.db.get_manga_by_id(manga_id).await.ok().flatten();
    let expected_origin = migrated_origin_host
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_owned)
        .or_else(|| {
            manga_row_opt
                .as_ref()
                .and_then(|row| Url::parse(row.url.trim()).ok())
                .and_then(|u| u.host_str().map(str::to_owned))
        });
    if let Some(ref origin) = expected_origin
        && !mangacore::is_same_origin_domain_host(cand_host, origin)
    {
        return Ok(());
    }
    let raw_title = title.trim();
    if is_interstitial_title(raw_title) {
        return Ok(());
    }
    let chapter_num =
        extract_chapter_number_str(raw_title).or_else(|| extract_chapter_number_str(trimmed_url));
    let chapter_label = if !raw_title.is_empty() {
        raw_title.to_owned()
    } else if let Some(n) = chapter_num {
        format!("Chapter {n}")
    } else {
        trimmed_url.to_owned()
    };
    let clean_ratio = if scroll_ratio.is_finite() {
        scroll_ratio.clamp(0.0, 1.0)
    } else {
        0.0
    };
    state
        .db
        .record_webview_chapter_visit(
            manga_id,
            trimmed_url,
            &chapter_label,
            chapter_num,
            &chapter_folder_name(trimmed_url),
        )
        .await?;
    state
        .db
        .save_history(manga_id, trimmed_url, &chapter_label, clean_ratio, 0)
        .await?;

    let host = cand_host.to_ascii_lowercase();
    let canonical_host = host.strip_prefix("www.").unwrap_or(&host).to_owned();
    if !raw_title.is_empty()
        && !raw_title.eq_ignore_ascii_case(&host)
        && !raw_title.eq_ignore_ascii_case(&canonical_host)
        && let Some(manga_row) = manga_row_opt
    {
        let current_title = manga_row.title.trim();
        let lower_title = current_title.to_ascii_lowercase();
        let is_placeholder_title = current_title.is_empty()
            || current_title == manga_row.url
            || lower_title.starts_with("http://")
            || lower_title.starts_with("https://")
            || (!host.is_empty()
                && (lower_title == host || lower_title.starts_with(&format!("{host}/"))))
            || (!canonical_host.is_empty()
                && (lower_title == canonical_host
                    || lower_title.starts_with(&format!("{canonical_host}/"))));
        if is_placeholder_title {
            let _ = sqlx::query("UPDATE manga SET title = ? WHERE id = ?")
                .bind(raw_title)
                .bind(manga_id)
                .execute(state.db.pool())
                .await;
        }
    }
    let _ = crate::services::sources::ensure_source_db_only_for_url(state, &parsed, &[]).await;
    Ok(())
}

pub(crate) async fn open_webview_reader(
    app: &AppHandle,
    state: &AppState,
    raw_url: &str,
    manga_id_opt: Option<i64>,
    labels: ReaderWebViewLabels,
) -> Result<WebViewReaderOutcome, AppError> {
    let effective_url =
        crate::services::sources::rewrite_raw_url_if_mirrored(state, raw_url.trim()).await;
    if mangacore::url_gate_manga::gate(&effective_url) == 0 {
        return Err(AppError::InvalidUrl {
            message: mangacore::url_gate_manga::BLOCKED_MESSAGE.to_owned(),
        });
    }
    let parsed_wv = normalize_url(&effective_url).map_err(|e| AppError::InvalidUrl {
        message: e.to_string(),
    })?;
    if !matches!(parsed_wv.scheme(), "http" | "https")
        || (!is_debug_emulator_local(parsed_wv.as_str())
            && mangacore::http::validate_public_http_url(&parsed_wv).is_err())
    {
        return Err(AppError::InvalidUrl {
            message: "Invalid or non-public HTTP(S) URL".to_owned(),
        });
    }
    let target_url = parsed_wv.as_str();

    let (manga_id, initial_bookmarked, display_title) = if let Some(id) = manga_id_opt {
        if let Some(existing) = state.db.get_manga_by_id(id).await? {
            let b = state.db.is_bookmarked(id).await?;
            (id, b, existing.title)
        } else {
            ensure_webview_manga_entry(state, target_url, None).await?
        }
    } else {
        ensure_webview_manga_entry(state, target_url, None).await?
    };

    let host = host_from_url(target_url);
    let _ = crate::services::sources::ensure_source_db_only_for_url(state, &parsed_wv, &[]).await;
    let root = offline_root(&state.data_dir);
    let ua = get_active_clearance(&root, &host).map_or_else(String::new, |c| c.user_agent);

    let reply = android_webview::open_reader_webview(
        app.clone(),
        ReaderWebViewRequest {
            url: target_url.to_owned(),
            user_agent: ua,
            manga_id,
            bookmarked: initial_bookmarked,
            display_title,
            labels,
        },
    )
    .await
    .map_err(|message| AppError::Internal { message })?;

    if !reply.final_url.trim().is_empty() {
        let _ = record_webview_reader_progress(
            state,
            manga_id,
            &reply.final_url,
            &reply.final_title,
            reply.scroll_ratio,
            reply.migrated_origin_host.as_deref(),
        )
        .await;
    }
    let current_bookmarked = state
        .db
        .is_bookmarked(manga_id)
        .await
        .unwrap_or(initial_bookmarked);
    if reply.bookmarked != current_bookmarked {
        let _ = state.db.toggle_bookmark(manga_id).await;
    }
    if reply.action == "normal_mode" {
        clear_host_read_mode(state, target_url);
        clear_host_read_mode(state, &reply.final_url);
    }

    Ok(WebViewReaderOutcome {
        action: reply.action,
        manga_id,
        final_url: reply.final_url,
        final_title: reply.final_title,
        bookmarked: reply.bookmarked,
        error: reply.error,
    })
}

fn db_err(e: &AppError) -> UrlMangaError {
    UrlMangaError::Io(e.to_string())
}

pub(crate) async fn find_manga_by_url(
    state: &AppState,
    raw_url: &str,
) -> Result<Option<MangaView>, AppError> {
    let trimmed = raw_url.trim();
    if trimmed.is_empty() {
        return Ok(None);
    }
    let normalized = normalize_url(trimmed).map_or_else(|_| trimmed.to_owned(), String::from);
    match state.db.find_manga_by_url(&normalized).await? {
        Some(m) => Ok(Some(library::get_manga(state, m.id).await?)),
        None => Ok(None),
    }
}

#[expect(clippy::too_many_lines, reason = "lightweight series import pipeline")]
pub(crate) async fn import_manga_from_url(
    app: &AppHandle,
    state: &std::sync::Arc<AppState>,
    raw_url: &str,
) -> Result<ImportMangaResult, AppError> {
    let root = offline_root(&state.data_dir);
    let _ = std::fs::create_dir_all(&root);

    let effective_url = crate::services::sources::rewrite_raw_url_if_mirrored(state, raw_url).await;
    if mangacore::url_gate_manga::gate(&effective_url) == 0 {
        return Err(AppError::InvalidUrl {
            message: mangacore::url_gate_manga::BLOCKED_MESSAGE.to_owned(),
        });
    }
    let normalized_lookup =
        normalize_url(&effective_url).map_or_else(|_| effective_url.clone(), String::from);
    let now_secs = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0_i64, |d| i64::try_from(d.as_secs()).unwrap_or(0));
    let cache_cleared_at: i64 =
        sqlx::query_scalar::<_, String>("SELECT value FROM settings WHERE key = ?")
            .bind(CACHE_CLEARED_AT_KEY)
            .fetch_optional(state.db.pool())
            .await
            .ok()
            .flatten()
            .and_then(|s| s.parse::<i64>().ok())
            .unwrap_or(0);
    if let Ok(Some(cached_row)) = state.db.find_manga_by_url(&normalized_lookup).await
        && cached_row.cover_url.is_some()
        && let Ok(updated_at) = state.db.get_manga_updated_at(cached_row.id).await
        && updated_at > cache_cleared_at
        && now_secs.saturating_sub(updated_at) < 900
        && let Ok(cached_manga) = library::get_manga(state, cached_row.id).await
        && cached_manga.chapters.len() > 5
    {
        let _ = crate::services::cover_engine::enqueue_for_series(app.clone(), state, &cached_row);
        let start_chapter_url = cached_manga
            .chapters
            .iter()
            .find(|c| c.url.trim_end_matches('/') == normalized_lookup.trim_end_matches('/'))
            .map(|c| c.url.clone());
        let metadata_missing = is_manga_metadata_missing(state, cached_row.id)
            .await
            .unwrap_or(false);
        return Ok(ImportMangaResult {
            manga: cached_manga,
            start_chapter_url,
            metadata_missing,
        });
    }
    let cancel = CancellationToken::new();
    {
        let mut guard = state.active_import_cancel.lock().await;
        if let Some(prev) = guard.replace(cancel.clone()) {
            prev.cancel();
        }
    }
    {
        let mut loads = state.chapter_loads.lock().await;
        for slot in loads.values_mut() {
            if let Some(active) = slot.active.take() {
                active.token.cancel();
            }
        }
    }
    let import_started = std::time::Instant::now();
    let app_net = app.clone();
    if let Ok(transport) = tokio::task::spawn_blocking(move || {
        crate::android_env::get_network_transport_state(&app_net)
    })
    .await
    {
        let routing_ctx = if transport.is_vpn_active {
            mangacore::doh::DohRoutingContext::SystemVpnActive
        } else {
            mangacore::doh::DohRoutingContext::Direct
        };
        let sys_proxy = transport.system_proxy_url();
        state
            .refresh_network_transport(
                routing_ctx,
                sys_proxy,
                crate::state::TransportRefreshMode::IfChanged,
            )
            .await;
    }
    let deadline_cancel = CancellationToken::new();
    let import_timed_out = Arc::new(AtomicBool::new(false));
    let deadline_guard = {
        let parent_c = cancel.clone();
        let child_c = deadline_cancel.clone();
        let to_flag = Arc::clone(&import_timed_out);
        tokio::spawn(async move {
            tokio::select! {
                biased;
                () = parent_c.cancelled() => {
                    child_c.cancel();
                }
                () = tokio::time::sleep(Duration::from_secs(FOREGROUND_HARD_DEADLINE_SECS)) => {
                    to_flag.store(true, Ordering::Release);
                    child_c.cancel();
                }
            }
        })
    };
    let url_manga_client = state.url_manga_client()?;
    let (mut info, used_layer0_api, api_metadata_only) = match api_sources::resolve_series_layer0(
        state,
        &url_manga_client,
        &effective_url,
        &deadline_cancel,
    )
    .await
    {
        Layer0SeriesOutcome::Matched {
            series,
            start_chapter_url,
        } => {
            let meta_only = series.metadata_only;
            (series.into_series_info(start_chapter_url), true, meta_only)
        }
        Layer0SeriesOutcome::TerminalError(err) => {
            deadline_guard.abort();
            if import_timed_out.load(Ordering::Acquire) && !cancel.is_cancelled() {
                return Err(map_url_manga_err_with_diag(
                    app,
                    state,
                    &effective_url,
                    UrlMangaError::Network("series fetch timed out (24s)".to_owned()),
                )
                .await);
            }
            return Err(api_sources::api_error_to_app_error(err));
        }
        Layer0SeriesOutcome::NoMatch | Layer0SeriesOutcome::FallbackToChain { .. } | _ => {
            let webview = AndroidUrlMangaWebView::new(app.clone());
            let allow_local = is_debug_emulator_local(&effective_url);
            let fetch_res = with_auth_sessions(
                state.registry.http().auth_sessions(),
                Box::pin(fetch_series_info_with_runtime(
                    &url_manga_client,
                    &effective_url,
                    &webview,
                    &deadline_cancel,
                    allow_local,
                    Some(&root),
                )),
            )
            .await;
            let fetched = match fetch_res {
                Ok(v) => v,
                Err(err) => {
                    deadline_guard.abort();
                    let mapped_err = if matches!(err, UrlMangaError::Cancelled)
                        && import_timed_out.load(Ordering::Acquire)
                        && !cancel.is_cancelled()
                    {
                        UrlMangaError::Network("series fetch timed out (24s)".to_owned())
                    } else {
                        err
                    };
                    let mut guard = state.active_import_cancel.lock().await;
                    if guard
                        .as_ref()
                        .is_some_and(|tok| tok.is_cancelled() == cancel.is_cancelled())
                        && cancel.is_cancelled()
                    {
                        *guard = None;
                    }
                    return Err(map_url_manga_err_with_diag(
                        app,
                        state,
                        &effective_url,
                        mapped_err,
                    )
                    .await);
                }
            };
            (fetched, false, false)
        }
    };

    let fetch_ms = import_started.elapsed().as_millis();
    let db_started = std::time::Instant::now();
    let existing_before_id = state
        .db
        .find_manga_by_url(&info.url)
        .await
        .ok()
        .flatten()
        .map(|m| m.id);
    let pinned_chapter_engine = crate::services::engine_tune::load_effective_manga_pin(
        state,
        existing_before_id,
        mangacore::engine_tune::EngineKind::Chapter,
        crate::services::engine_tune::CanvasScopeMode::NormalDomain,
    )
    .await;
    let stopped_chapter_engine = pinned_chapter_engine.unwrap_or(if info.used_webview {
        mangacore::engine_tune::StoppedEngine::ChapterWebViewDom
    } else {
        mangacore::engine_tune::StoppedEngine::ChapterStaticHtml
    });
    if !used_layer0_api {
        state.engine_tune.record_stopped_engine(
            &info.url,
            mangacore::engine_tune::EngineKind::Chapter,
            stopped_chapter_engine,
        );
        if let Some(tuned_chapters) =
            crate::services::engine_tune::apply_saved_chapter_level_if_any(
                Some(app),
                state,
                &info.url,
                &info.found_chapters,
                pinned_chapter_engine,
                &deadline_cancel,
            )
            .await
        {
            info.found_chapters = tuned_chapters;
        }
    }
    deadline_guard.abort();

    let mut alt_titles: Vec<String> = Vec::new();
    for t in info.display_name.iter().chain(&info.alt_titles_list) {
        if !t.eq_ignore_ascii_case(&info.series_title)
            && !alt_titles.iter().any(|x| x.eq_ignore_ascii_case(t))
        {
            alt_titles.push(t.clone());
        }
    }

    let series_url = Url::parse(&info.url).map_err(|e| AppError::Internal {
        message: format!("invalid series url: {e}"),
    })?;
    let existing = state.db.find_manga_by_url(&info.url).await?;
    let manga_dir_name = existing
        .as_ref()
        .and_then(|m| m.local_dir.clone())
        .unwrap_or_else(|| manga_dir_name_for_url(&series_url));
    let manga_dir = root.join(&manga_dir_name);
    std::fs::create_dir_all(&manga_dir).map_err(|e| AppError::Internal {
        message: format!("cannot create manga dir: {e}"),
    })?;

    let remote_cover_url = info.cover_image_url.as_deref().map(str::trim).filter(|u| {
        Url::parse(u).is_ok_and(|p| mangacore::http::validate_public_http_url(&p).is_ok())
    });

    let db_chapters: Vec<(String, String, Option<f64>, String, String, i64)> = info
        .found_chapters
        .iter()
        .map(|c| {
            (
                c.url.clone(),
                if c.display_name.is_empty() {
                    c.chapter_num
                        .map_or_else(|| "Chapter".to_owned(), |n| format!("Chapter {n}"))
                } else {
                    c.display_name.clone()
                },
                c.chapter_num,
                chapter_folder_name(&c.url),
                "pending".to_owned(),
                0,
            )
        })
        .collect();

    let clean_tags = mangacore::sanitize_tag_list(&info.tags);
    let site_key = canonical_site_key(series_url.host_str().unwrap_or("web"));
    let manga_id = state
        .db
        .upsert_offline_manga(
            &info.url,
            &site_key,
            &info.series_title,
            None,
            &clean_tags,
            &OfflineMangaDetails {
                alt_titles: &alt_titles,
                description: Some(info.synopsis.as_str()),
                ratings_json: None,
                source_cover_url: remote_cover_url,
            },
            &manga_dir_name,
            "none",
            &db_chapters,
        )
        .await?;
    {
        let bg_db = state.db.clone();
        let bg_client = url_manga_client.clone();
        let mut bg_info = info.clone();
        tokio::spawn(async move {
            let bg_cancel = CancellationToken::new();
            let ratings = enrich_external_ratings(&bg_client, &mut bg_info, &bg_cancel).await;
            let ratings_json = if ratings.iter().any(|r| r.score.is_some() || r.url.is_some()) {
                serde_json::to_string(&ratings).ok()
            } else {
                None
            };
            let clean_bg_tags = mangacore::sanitize_tag_list(&bg_info.tags);
            let desc = (!bg_info.synopsis.trim().is_empty()).then_some(bg_info.synopsis.as_str());
            let _ = bg_db
                .update_manga_external_enrichment(
                    manga_id,
                    ratings_json.as_deref(),
                    desc,
                    &clean_bg_tags,
                )
                .await;
        });
    }
    state.engine_tune.record_manga_stopped_engine(
        manga_id,
        mangacore::engine_tune::EngineKind::Chapter,
        stopped_chapter_engine,
    );
    let missing_state = if info.metadata_missing {
        MetadataMissingState::Missing
    } else {
        MetadataMissingState::Present
    };
    let _ = set_manga_metadata_missing(state, manga_id, missing_state).await;
    state
        .db
        .refresh_manga_download_status(Some(manga_id))
        .await?;
    purge_orphan_files(state, manga_id).await;

    if !api_metadata_only {
        crate::services::sources::ensure_source_for_url_manga(state, &series_url, &clean_tags)
            .await;
    }

    if let Some(row) = state.db.get_manga_by_id(manga_id).await? {
        let _ = crate::services::cover_engine::enqueue_for_series(app.clone(), state, &row);
    }

    let manga = library::get_manga(state, manga_id).await?;
    tracing::info!(
        target = %mangacore::redact_url_for_diagnostics(&info.url),
        elapsed_ms = import_started.elapsed().as_millis(),
        fetch_ms,
        db_ms = db_started.elapsed().as_millis(),
        chapters = manga.chapters.len(),
        used_webview = info.used_webview,
        used_layer0_api,
        "import_manga_from_url completed"
    );
    Ok(ImportMangaResult {
        manga,
        start_chapter_url: info.start_chapter_url,
        metadata_missing: info.metadata_missing,
    })
}

pub(crate) enum UpdaterWebViewAccess {
    Disabled,
    Foreground(AppHandle),
}

enum UpdateFetchOutcome {
    NotModified {
        adapter: UpdateAdapterKind,
    },
    Chapters {
        chapters: Vec<mangacore::url_manga::meta::FoundChapter>,
        final_url: String,
        etag: Option<String>,
        last_modified: Option<String>,
        adapter: UpdateAdapterKind,
    },
}

struct UpdateAttemptParams<'a> {
    client: &'a reqwest::Client,
    effective_url: &'a str,
    root: &'a Path,
    etag: Option<&'a str>,
    last_modified: Option<&'a str>,
    order_hint: ChapterOrderHint,
    adapter: UpdateAdapterKind,
}

async fn run_webview_update_fetch(
    app: &AppHandle,
    _client: &reqwest::Client,
    effective_url: &str,
    root: &Path,
    cancel: &CancellationToken,
) -> Result<UpdateFetchOutcome, UrlMangaError> {
    let permit_res = tokio::select! {
        biased;
        () = cancel.cancelled() => return Err(UrlMangaError::Cancelled),
        res = UPDATE_WEBVIEW_SEM.acquire() => res,
    };
    let Ok(_permit) = permit_res else {
        return Err(UrlMangaError::Cancelled);
    };
    let attempt_cancel = CancellationToken::new();
    let timed_out = Arc::new(AtomicBool::new(false));
    let parent_cancel = cancel.clone();
    let child_cancel = attempt_cancel.clone();
    let timed_out_flag = Arc::clone(&timed_out);
    let guard_task = tokio::spawn(async move {
        tokio::select! {
            () = parent_cancel.cancelled() => {
                child_cancel.cancel();
            }
            () = tokio::time::sleep(Duration::from_secs(UPDATE_WEBVIEW_TIMEOUT_SECS)) => {
                timed_out_flag.store(true, Ordering::Release);
                child_cancel.cancel();
            }
        }
    });
    let webview = AndroidUrlMangaWebView::new(app.clone());
    let host = host_from_url(effective_url);
    let effective_ua = (!host.is_empty())
        .then(|| get_active_clearance(root, &host))
        .flatten()
        .map_or_else(
            || mangacore::http::DEFAULT_USER_AGENT.to_owned(),
            |cl| cl.user_agent,
        );
    let res =
        fetch_series_chapters_webview_fast(effective_url, &webview, &attempt_cancel, &effective_ua)
            .await;
    guard_task.abort();
    let preview = match res {
        Ok(Some(p)) => p,
        Ok(None) => return Err(UrlMangaError::NoChapters(effective_url.to_owned())),
        Err(UrlMangaError::Cancelled)
            if timed_out.load(Ordering::Acquire) && !cancel.is_cancelled() =>
        {
            return Err(UrlMangaError::Network(
                "update webview timed out (14s)".to_owned(),
            ));
        }
        Err(err) => return Err(err),
    };
    let final_url_str = preview
        .final_url
        .as_deref()
        .filter(|s| !s.trim().is_empty())
        .unwrap_or(effective_url)
        .to_owned();
    let parsed_final = Url::parse(&final_url_str)
        .or_else(|_| Url::parse(effective_url))
        .map_err(|e| UrlMangaError::InvalidUrl(e.to_string()))?;
    let mut chapters = if preview.captured_json.is_empty() {
        Vec::new()
    } else {
        extract_chapters_from_captured_json(&preview.captured_json, &parsed_final, None).0
    };
    if !preview.dom.is_empty() {
        let dom_chaps = extract_chapter_list_from_html(&preview.dom, &parsed_final);
        if dom_chaps.len() > chapters.len() {
            chapters = dom_chaps;
        }
        let emb_chaps = extract_chapters_from_embedded_json(&preview.dom, &parsed_final, None);
        if emb_chaps.len() > chapters.len() {
            chapters = emb_chaps;
        }
    }
    if chapters.is_empty() {
        return Err(UrlMangaError::NoChapters(final_url_str));
    }
    Ok(UpdateFetchOutcome::Chapters {
        chapters,
        final_url: final_url_str,
        etag: None,
        last_modified: None,
        adapter: UpdateAdapterKind::WebViewDom,
    })
}

async fn try_layer0_update_attempt(
    params: &UpdateAttemptParams<'_>,
    state: Option<&AppState>,
    api_layer: Option<&api_sources::ApiSourceService>,
    cancel: &CancellationToken,
) -> Result<Option<UpdateFetchOutcome>, UrlMangaError> {
    if !matches!(
        params.adapter,
        UpdateAdapterKind::Auto | UpdateAdapterKind::Layer0Api
    ) {
        return Ok(None);
    }
    let layer0_outcome = if let Some(st) = state {
        Some(
            tokio::time::timeout(
                Duration::from_secs(UPDATE_HTTP_TIMEOUT_SECS),
                api_sources::resolve_series_layer0(st, params.client, params.effective_url, cancel),
            )
            .await
            .map_err(|_| UrlMangaError::Network("layer 0 api timed out (12s)".to_owned()))?,
        )
    } else if let Some(svc) = api_layer {
        let layer = svc.current_layer();
        Some(
            tokio::time::timeout(
                Duration::from_secs(UPDATE_HTTP_TIMEOUT_SECS),
                layer.resolve_series(params.client, params.effective_url, None, cancel),
            )
            .await
            .map_err(|_| UrlMangaError::Network("layer 0 api timed out (12s)".to_owned()))?,
        )
    } else {
        None
    };
    let Some(outcome) = layer0_outcome else {
        return Ok(None);
    };
    match outcome {
        Layer0SeriesOutcome::Matched {
            series,
            start_chapter_url,
        } => {
            if series.metadata_only {
                return Ok(Some(UpdateFetchOutcome::NotModified {
                    adapter: UpdateAdapterKind::Layer0Api,
                }));
            }
            let info = series.into_series_info(start_chapter_url);
            Ok(Some(UpdateFetchOutcome::Chapters {
                chapters: info.found_chapters,
                final_url: info.url,
                etag: None,
                last_modified: None,
                adapter: UpdateAdapterKind::Layer0Api,
            }))
        }
        Layer0SeriesOutcome::TerminalError(ApiSourceError::Cancelled) => {
            Err(UrlMangaError::Cancelled)
        }
        Layer0SeriesOutcome::TerminalError(err) => Err(UrlMangaError::Network(err.to_string())),
        Layer0SeriesOutcome::NoMatch | Layer0SeriesOutcome::FallbackToChain { .. } | _ => Ok(None),
    }
}

async fn run_http_or_api_update_attempt(
    params: &UpdateAttemptParams<'_>,
    state: Option<&AppState>,
    api_layer: Option<&api_sources::ApiSourceService>,
    cancel: &CancellationToken,
) -> Result<UpdateFetchOutcome, UrlMangaError> {
    let parsed_url =
        Url::parse(params.effective_url).map_err(|e| UrlMangaError::InvalidUrl(e.to_string()))?;

    let attempt_fut = async {
        if matches!(
            params.adapter,
            UpdateAdapterKind::Auto | UpdateAdapterKind::RestV5Api
        ) && let Some(chaps) =
            try_rest_manga_v5_series_feed_fast(params.client, &parsed_url, cancel).await
        {
            return Ok(UpdateFetchOutcome::Chapters {
                chapters: chaps,
                final_url: params.effective_url.to_owned(),
                etag: None,
                last_modified: None,
                adapter: UpdateAdapterKind::RestV5Api,
            });
        }

        if let Some(layer0) = try_layer0_update_attempt(params, state, api_layer, cancel).await? {
            return Ok(layer0);
        }

        let html_outcome = fetch_chapters_fast_html(
            params.client,
            &parsed_url,
            params.etag,
            params.last_modified,
            params.order_hint,
            cancel,
        )
        .await?;

        match html_outcome {
            FastHtmlChaptersOutcome::NotModified => Ok(UpdateFetchOutcome::NotModified {
                adapter: if params.adapter == UpdateAdapterKind::Auto {
                    UpdateAdapterKind::StaticHtml
                } else {
                    params.adapter
                },
            }),
            FastHtmlChaptersOutcome::Chapters {
                chapters,
                final_url,
                etag,
                last_modified,
                adapter,
            } => Ok(UpdateFetchOutcome::Chapters {
                chapters,
                final_url: final_url.to_string(),
                etag,
                last_modified,
                adapter,
            }),
            _ => Err(UrlMangaError::NoChapters(params.effective_url.to_owned())),
        }
    };

    tokio::time::timeout(
        Duration::from_secs(UPDATE_HTTP_TIMEOUT_SECS + 2),
        attempt_fut,
    )
    .await
    .map_err(|_| UrlMangaError::Network("update http fetch timed out (10s)".to_owned()))?
}

async fn execute_two_attempt_update_fetch(
    params: &UpdateAttemptParams<'_>,
    state: Option<&AppState>,
    api_layer: Option<&api_sources::ApiSourceService>,
    webview_access: &UpdaterWebViewAccess,
    cancel: &CancellationToken,
) -> Result<UpdateFetchOutcome, UrlMangaError> {
    let host = host_from_url(params.effective_url);
    let has_clearance = !host.is_empty() && get_active_clearance(params.root, &host).is_some();
    let prefer_webview_first = matches!(webview_access, UpdaterWebViewAccess::Foreground(_))
        && (params.adapter == UpdateAdapterKind::WebViewDom || has_clearance);

    let first_res =
        if prefer_webview_first && let UpdaterWebViewAccess::Foreground(app) = webview_access {
            run_webview_update_fetch(
                app,
                params.client,
                params.effective_url,
                params.root,
                cancel,
            )
            .await
        } else {
            run_http_or_api_update_attempt(params, state, api_layer, cancel).await
        };

    let first_err = match first_res {
        Ok(outcome) => return Ok(outcome),
        Err(UrlMangaError::Cancelled) => return Err(UrlMangaError::Cancelled),
        Err(err) => err,
    };

    let err_kind = classify_update_error(&first_err);
    if err_kind.is_hard_stop() {
        return Err(first_err);
    }

    if !prefer_webview_first
        && err_kind == mangacore::UpdateErrorKind::ParseEmpty
        && let UpdaterWebViewAccess::Foreground(app) = webview_access
    {
        return run_webview_update_fetch(
            app,
            params.client,
            params.effective_url,
            params.root,
            cancel,
        )
        .await;
    }

    let retry_adapter = if err_kind == mangacore::UpdateErrorKind::NetworkBlocked
        && params.adapter == UpdateAdapterKind::Layer0Api
    {
        UpdateAdapterKind::Layer0Api
    } else {
        UpdateAdapterKind::Auto
    };
    let retry_params = UpdateAttemptParams {
        etag: None,
        last_modified: None,
        adapter: retry_adapter,
        ..*params
    };
    let retry_timeout_secs = if err_kind == mangacore::UpdateErrorKind::NetworkBlocked {
        5
    } else {
        UPDATE_HTTP_TIMEOUT_SECS + 2
    };
    tokio::time::timeout(
        Duration::from_secs(retry_timeout_secs),
        run_http_or_api_update_attempt(&retry_params, state, api_layer, cancel),
    )
    .await
    .map_err(|_| UrlMangaError::Network("update retry timed out".to_owned()))?
}

fn convert_found_to_chapter_refs(
    items: Vec<mangacore::url_manga::meta::FoundChapter>,
) -> Vec<ChapterRef> {
    items
        .into_iter()
        .filter_map(|c| {
            Url::parse(&c.url).ok().map(|u| {
                let num = c
                    .chapter_num
                    .and_then(|v| v.to_string().parse::<f32>().ok());
                ChapterRef::simple(u, c.display_name, num)
            })
        })
        .collect()
}

struct PersistIncrementalInput<'a> {
    manga_id: i64,
    found_chapters: &'a [mangacore::url_manga::meta::FoundChapter],
    existing_urls: &'a HashSet<String>,
    known_max_chapter: Option<f64>,
    max_idx: i64,
    order_hint: ChapterOrderHint,
    used_adapter: UpdateAdapterKind,
    etag: Option<&'a str>,
    last_modified: Option<&'a str>,
}

async fn persist_updater_chapters(
    db: &Database,
    state_for_purge: Option<&AppState>,
    input: &PersistIncrementalInput<'_>,
) -> Result<Vec<ChapterRef>, UrlMangaError> {
    let (incremental_new, detected_order) = filter_incremental_new_chapters(
        input.found_chapters,
        input.existing_urls,
        input.known_max_chapter,
        input.order_hint,
    );
    let patch = UpdateMetaPatch {
        adapter: Some(input.used_adapter.as_str()),
        sort_dir: (detected_order != ChapterOrderHint::Unknown).then_some(detected_order.as_str()),
        etag: input.etag,
        last_modified: input.last_modified,
    };
    let _ = db
        .clear_update_action_required_for_manga(input.manga_id)
        .await;

    if incremental_new.is_empty() {
        db.touch_update_checked_only(input.manga_id, &patch)
            .await
            .map_err(|e| db_err(&e))?;
        return Ok(Vec::new());
    }

    let new_refs = convert_found_to_chapter_refs(incremental_new);
    let inserted = db
        .append_incremental_new_chapters(input.manga_id, &new_refs, input.max_idx, &patch)
        .await
        .map_err(|e| db_err(&e))?;
    if inserted.is_empty() {
        return Ok(Vec::new());
    }
    for ch in &inserted {
        let dir = chapter_folder_name(ch.url.as_str());
        let _ = db
            .set_chapter_local_dir(input.manga_id, ch.url.as_str(), &dir)
            .await;
    }
    let _ = db.refresh_manga_download_status(Some(input.manga_id)).await;
    if let Some(st) = state_for_purge {
        purge_orphan_files(st, input.manga_id).await;
    }
    Ok(inserted)
}

pub(crate) async fn refresh_manga_for_updater(
    state: &AppState,
    manga_row: &MangaRow,
    webview_access: &UpdaterWebViewAccess,
    cancel: &CancellationToken,
) -> Result<Vec<ChapterRef>, UrlMangaError> {
    let effective_url =
        crate::services::sources::rewrite_raw_url_if_mirrored(state, &manga_row.url).await;
    let root = offline_root(&state.data_dir);
    let url_manga_client = state.url_manga_client_or_err()?;
    let (existing_urls, known_max_chapter, max_idx) = state
        .db
        .load_existing_chapter_baseline(manga_row.id)
        .await
        .map_err(|e| db_err(&e))?;
    let mut saved_adapter = UpdateAdapterKind::from_db(manga_row.update_adapter.as_deref());
    let pinned_chapter_engine = crate::services::engine_tune::load_effective_manga_pin(
        state,
        Some(manga_row.id),
        mangacore::engine_tune::EngineKind::Chapter,
        crate::services::engine_tune::CanvasScopeMode::NormalDomain,
    )
    .await;
    if pinned_chapter_engine == Some(mangacore::engine_tune::StoppedEngine::ChapterWebViewDom)
        && saved_adapter == UpdateAdapterKind::Auto
    {
        saved_adapter = UpdateAdapterKind::WebViewDom;
    }
    let order_hint = ChapterOrderHint::from_db(manga_row.update_sort_dir.as_deref());
    let params = UpdateAttemptParams {
        client: &url_manga_client,
        effective_url: &effective_url,
        root: &root,
        etag: manga_row.update_etag.as_deref(),
        last_modified: manga_row.update_last_modified.as_deref(),
        order_hint,
        adapter: saved_adapter,
    };
    let outcome = with_auth_sessions(
        state.registry.http().auth_sessions(),
        execute_two_attempt_update_fetch(&params, Some(state), None, webview_access, cancel),
    )
    .await?;

    let (mut found_chapters, final_url, etag, last_modified, used_adapter) = match outcome {
        UpdateFetchOutcome::NotModified { adapter } => {
            let patch = UpdateMetaPatch {
                adapter: Some(adapter.as_str()),
                sort_dir: None,
                etag: None,
                last_modified: None,
            };
            let _ = state
                .db
                .touch_update_checked_only(manga_row.id, &patch)
                .await;
            let _ = state
                .db
                .clear_update_action_required_for_manga(manga_row.id)
                .await;
            return Ok(Vec::new());
        }
        UpdateFetchOutcome::Chapters {
            chapters,
            final_url,
            etag,
            last_modified,
            adapter,
        } => (chapters, final_url, etag, last_modified, adapter),
    };

    if !matches!(
        used_adapter,
        UpdateAdapterKind::Layer0Api | UpdateAdapterKind::RestV5Api
    ) {
        let app_opt = match webview_access {
            UpdaterWebViewAccess::Foreground(app) => Some(app),
            UpdaterWebViewAccess::Disabled => None,
        };
        if let Some(tuned_chapters) =
            crate::services::engine_tune::apply_saved_chapter_level_if_any(
                app_opt,
                state,
                &final_url,
                &found_chapters,
                pinned_chapter_engine,
                cancel,
            )
            .await
        {
            found_chapters = tuned_chapters;
        }
    }

    let persist_input = PersistIncrementalInput {
        manga_id: manga_row.id,
        found_chapters: &found_chapters,
        existing_urls: &existing_urls,
        known_max_chapter,
        max_idx,
        order_hint,
        used_adapter,
        etag: etag.as_deref(),
        last_modified: last_modified.as_deref(),
    };
    persist_updater_chapters(&state.db, Some(state), &persist_input).await
}

pub(crate) async fn refresh_manga_for_updater_headless(
    db: &Database,
    client: &reqwest::Client,
    api_layer: &api_sources::ApiSourceService,
    data_dir: &Path,
    manga_row: &MangaRow,
    cancel: &CancellationToken,
) -> Result<Vec<ChapterRef>, UrlMangaError> {
    let root = offline_root(data_dir);
    let (existing_urls, known_max_chapter, max_idx) = db
        .load_existing_chapter_baseline(manga_row.id)
        .await
        .map_err(|e| db_err(&e))?;
    let saved_adapter = UpdateAdapterKind::from_db(manga_row.update_adapter.as_deref());
    let order_hint = ChapterOrderHint::from_db(manga_row.update_sort_dir.as_deref());
    let params = UpdateAttemptParams {
        client,
        effective_url: &manga_row.url,
        root: &root,
        etag: manga_row.update_etag.as_deref(),
        last_modified: manga_row.update_last_modified.as_deref(),
        order_hint,
        adapter: saved_adapter,
    };
    let outcome = execute_two_attempt_update_fetch(
        &params,
        None,
        Some(api_layer),
        &UpdaterWebViewAccess::Disabled,
        cancel,
    )
    .await?;

    let (found_chapters, etag, last_modified, used_adapter) = match outcome {
        UpdateFetchOutcome::NotModified { adapter } => {
            let patch = UpdateMetaPatch {
                adapter: Some(adapter.as_str()),
                sort_dir: None,
                etag: None,
                last_modified: None,
            };
            let _ = db.touch_update_checked_only(manga_row.id, &patch).await;
            let _ = db
                .clear_update_action_required_for_manga(manga_row.id)
                .await;
            return Ok(Vec::new());
        }
        UpdateFetchOutcome::Chapters {
            chapters,
            etag,
            last_modified,
            adapter,
            ..
        } => (chapters, etag, last_modified, adapter),
    };

    let (incremental_new, detected_order) = filter_incremental_new_chapters(
        &found_chapters,
        &existing_urls,
        known_max_chapter,
        order_hint,
    );
    let patch = UpdateMetaPatch {
        adapter: Some(used_adapter.as_str()),
        sort_dir: (detected_order != ChapterOrderHint::Unknown).then_some(detected_order.as_str()),
        etag: etag.as_deref(),
        last_modified: last_modified.as_deref(),
    };
    let _ = db
        .clear_update_action_required_for_manga(manga_row.id)
        .await;

    if incremental_new.is_empty() {
        db.touch_update_checked_only(manga_row.id, &patch)
            .await
            .map_err(|e| db_err(&e))?;
        return Ok(Vec::new());
    }

    let new_refs = convert_found_to_chapter_refs(incremental_new);
    let inserted = db
        .append_incremental_new_chapters(manga_row.id, &new_refs, max_idx, &patch)
        .await
        .map_err(|e| db_err(&e))?;
    for ch in &inserted {
        let dir = chapter_folder_name(ch.url.as_str());
        let _ = db
            .set_chapter_local_dir(manga_row.id, ch.url.as_str(), &dir)
            .await;
    }
    if !inserted.is_empty() {
        let _ = db.refresh_manga_download_status(Some(manga_row.id)).await;
    }
    Ok(inserted)
}

fn chapter_cached(root: &Path, manga_dir: &str, chapter: &ChapterRow) -> bool {
    if chapter.download_status != "done" {
        return false;
    }
    let Some(cdir) = chapter.local_dir.as_deref() else {
        return false;
    };
    let pages = list_chapter_pages(&root.join(manga_dir).join(cdir)).len();
    pages >= 1 && (chapter.page_count <= 0 || usize::try_from(chapter.page_count) == Ok(pages))
}

async fn ensure_manga_local_dir(state: &AppState, manga: &MangaRow) -> Result<String, AppError> {
    if let Some(ref dir) = manga.local_dir {
        return Ok(dir.clone());
    }
    let series_url = Url::parse(&manga.url).map_err(|e| AppError::Internal {
        message: format!("invalid manga url: {e}"),
    })?;
    let dir = manga_dir_name_for_url(&series_url);
    state.db.set_manga_local_dir(manga.id, &dir).await?;
    Ok(dir)
}

#[expect(
    clippy::too_many_lines,
    reason = "single-flight lazy chapter load with seq ordering"
)]
pub(crate) async fn ensure_chapter(
    app: &AppHandle,
    state: &std::sync::Arc<AppState>,
    manga_id: i64,
    chapter_url: &str,
    load_policy: ChapterLoadPolicy,
    request_seq: Option<u64>,
) -> Result<(), AppError> {
    let cache_only = load_policy == ChapterLoadPolicy::CacheOnly;
    let manga = state
        .db
        .get_manga_by_id(manga_id)
        .await?
        .ok_or_else(|| AppError::NotFound {
            message: format!("manga {manga_id} not found"),
        })?;
    if !cache_only
        && let Ok(parsed_series) = Url::parse(manga.url.trim())
        && matches!(parsed_series.scheme(), "http" | "https")
    {
        crate::services::sources::ensure_source_for_url_manga(state, &parsed_series, &[]).await;
    }
    let chapter = state
        .db
        .get_chapter_by_url(manga_id, chapter_url)
        .await?
        .ok_or_else(|| AppError::NotFound {
            message: "chapter not found".to_owned(),
        })?;
    let canonical_ch_url = chapter.url.clone();
    let manga_dir = ensure_manga_local_dir(state, &manga).await?;

    let root = offline_root(&state.data_dir);
    if chapter_cached(&root, &manga_dir, &chapter) {
        if !cache_only {
            let mut loads = state.chapter_loads.lock().await;
            let slot = loads.entry(manga_id).or_default();
            if let Some(seq) = request_seq {
                if seq < slot.last_seq {
                    return Err(AppError::Cancelled { code: "CANCELLED" });
                }
                slot.last_seq = seq;
            }
            if slot
                .active
                .as_ref()
                .is_some_and(|a| a.chapter_url != canonical_ch_url)
                && let Some(old) = slot.active.take()
            {
                old.token.cancel();
            }
        }
        return Ok(());
    }
    if chapter.download_status == "done" {
        state
            .db
            .update_chapter_download_state(manga_id, &canonical_ch_url, "pending", 0, None)
            .await?;
        state
            .db
            .refresh_manga_download_status(Some(manga_id))
            .await?;
    }
    if cache_only {
        return Err(AppError::Internal {
            message: "CHAPTER_NOT_CACHED".to_owned(),
        });
    }
    let parsed = Url::parse(&canonical_ch_url).map_err(|e| AppError::Internal {
        message: format!("invalid chapter url: {e}"),
    })?;
    let allow_local = is_debug_emulator_local(parsed.as_str());
    validate_url(&parsed, allow_local).map_err(|e| AppError::Internal {
        message: e.to_string(),
    })?;
    check_free_space(app)?;
    crate::services::extraction_jobs::cancel_prefetch_jobs_for_manga(app, state, manga_id).await;

    let mut rx = {
        let mut loads = state.chapter_loads.lock().await;
        let slot = loads.entry(manga_id).or_default();
        if let Some(seq) = request_seq {
            if seq < slot.last_seq {
                return Err(AppError::Cancelled { code: "CANCELLED" });
            }
            slot.last_seq = seq;
        }
        match slot.active.as_ref() {
            Some(active)
                if active.chapter_url == canonical_ch_url && !active.token.is_cancelled() =>
            {
                active.done.clone()
            }
            _ => {
                if let Some(old) = slot.active.take() {
                    old.token.cancel();
                }
                let generation = LOAD_GENERATION.fetch_add(1, Ordering::Relaxed);
                let token = CancellationToken::new();
                let (tx, rx) = watch::channel(None);
                slot.active = Some(ActiveChapterLoad {
                    generation,
                    chapter_url: canonical_ch_url.clone(),
                    token: token.clone(),
                    done: rx.clone(),
                });
                tokio::spawn(run_chapter_load(
                    app.clone(),
                    std::sync::Arc::clone(state),
                    manga_id,
                    canonical_ch_url,
                    generation,
                    token,
                    tx,
                ));
                rx
            }
        }
    };

    loop {
        if let Some(outcome) = rx.borrow().clone() {
            return match outcome {
                LoadOutcome::Ready => Ok(()),
                LoadOutcome::Cancelled => Err(AppError::Cancelled { code: "CANCELLED" }),
                LoadOutcome::Failed(message) => Err(AppError::Internal { message }),
                LoadOutcome::ApiError(err) => Err(api_sources::api_error_to_app_error(err)),
            };
        }
        if rx.changed().await.is_err() {
            return Err(AppError::Cancelled { code: "CANCELLED" });
        }
    }
}

pub(crate) async fn load_chapter_for_reader(
    app: &AppHandle,
    state: &std::sync::Arc<AppState>,
    manga_id: i64,
    chapter_url: &str,
    load_policy: ChapterLoadPolicy,
    request_seq: Option<u64>,
) -> Result<ChapterView, AppError> {
    ensure_chapter(app, state, manga_id, chapter_url, load_policy, request_seq).await?;

    let manga = state
        .db
        .get_manga_by_id(manga_id)
        .await?
        .ok_or_else(|| AppError::NotFound {
            message: format!("manga {manga_id} not found"),
        })?;
    let chapter = state
        .db
        .get_chapter_by_url(manga_id, chapter_url)
        .await?
        .ok_or_else(|| AppError::NotFound {
            message: "chapter not found".to_owned(),
        })?;
    if chapter.download_status != "done" {
        return Err(AppError::Internal {
            message: "CHAPTER_NOT_DOWNLOADED".to_owned(),
        });
    }
    let manga_dir = manga.local_dir.ok_or_else(|| AppError::Internal {
        message: "CHAPTER_NOT_DOWNLOADED".to_owned(),
    })?;
    let chapter_dir = chapter.local_dir.ok_or_else(|| AppError::Internal {
        message: "CHAPTER_NOT_DOWNLOADED".to_owned(),
    })?;

    let pages = list_offline_chapter_pages(state, &manga_dir, &chapter_dir);
    if pages.is_empty() {
        let _ = state
            .db
            .update_chapter_download_state(manga_id, &chapter.url, "pending", 0, None)
            .await;
        let _ = state.db.refresh_manga_download_status(Some(manga_id)).await;
        return Err(AppError::Internal {
            message: "CHAPTER_CACHE_MISSING".to_owned(),
        });
    }
    let images = pages.into_iter().map(|p| p.img_url).collect();

    let chapters = state.db.list_chapters(manga_id).await?;
    let norm_cur = chapter.url.trim_end_matches('/');
    let pos = chapters
        .iter()
        .position(|c| c.url.trim_end_matches('/') == norm_cur);
    let prev = pos
        .and_then(|i| i.checked_sub(1))
        .map(|i| chapters[i].url.clone());
    let next = pos.and_then(|i| chapters.get(i + 1)).map(|c| c.url.clone());

    Ok(ChapterView {
        url: chapter.url,
        name: chapter.name,
        images,
        prev: prev.clone(),
        next: next.clone(),
        prev_free: prev,
        next_free: next,
        manga_id: Some(manga_id),
        access_state: ChapterAccessState::from_storage_str(&chapter.access_state),
        wait_free_at: chapter.wait_free_at,
        scanlation_group: chapter.scanlation_group,
        lock_reason: None,
    })
}

async fn run_chapter_load(
    app: AppHandle,
    state: std::sync::Arc<AppState>,
    manga_id: i64,
    chapter_url: String,
    generation: u64,
    token: CancellationToken,
    tx: watch::Sender<Option<LoadOutcome>>,
) {
    android_env::start_download_keep_alive(&app);
    let result = download_chapter(&app, &state, manga_id, &chapter_url, generation, &token).await;
    let outcome = finish_load(&app, &state, manga_id, &chapter_url, generation, result).await;
    let _ = tx.send(Some(outcome));
}

fn progress_event(
    manga_id: i64,
    status: &str,
    counts: (usize, usize, usize),
    current: Option<(usize, String, &str)>,
    images: (usize, usize),
    error: Option<String>,
) -> MangaDownloadProgressEvent {
    let (current_chapter_index, current_chapter_number, current_chapter_status) = match current {
        Some((i, chapter_num, st)) => (Some(i), Some(chapter_num), Some(st.to_owned())),
        None => (None, None, None),
    };
    MangaDownloadProgressEvent {
        manga_id,
        status: status.to_owned(),
        completed_chapters: counts.0,
        failed_chapters: counts.1,
        total_chapters: counts.2,
        current_chapter_index,
        current_chapter_number,
        current_chapter_status,
        images_done: images.0,
        images_total: images.1,
        error,
    }
}

async fn counts(state: &AppState, manga_id: i64) -> (usize, usize, usize) {
    let (d, f, t) = state
        .db
        .chapter_download_counts(manga_id)
        .await
        .unwrap_or((0, 0, 0));
    (
        usize::try_from(d).unwrap_or(0),
        usize::try_from(f).unwrap_or(0),
        usize::try_from(t).unwrap_or(0),
    )
}

#[expect(
    clippy::too_many_lines,
    reason = "staged single-chapter download and atomic publish"
)]
async fn download_chapter(
    app: &AppHandle,
    state: &AppState,
    manga_id: i64,
    chapter_url: &str,
    generation: u64,
    token: &CancellationToken,
) -> Result<usize, ChapterDownloadErr> {
    if token.is_cancelled() {
        return Err(ChapterDownloadErr::UrlManga(UrlMangaError::Cancelled));
    }
    let manga: MangaRow = state
        .db
        .get_manga_by_id(manga_id)
        .await
        .map_err(|e| ChapterDownloadErr::UrlManga(db_err(&e)))?
        .ok_or_else(|| {
            ChapterDownloadErr::UrlManga(UrlMangaError::Io("manga not found".to_owned()))
        })?;
    let chapter = state
        .db
        .get_chapter_by_url(manga_id, chapter_url)
        .await
        .map_err(|e| ChapterDownloadErr::UrlManga(db_err(&e)))?
        .ok_or_else(|| {
            ChapterDownloadErr::UrlManga(UrlMangaError::Io("chapter not found".to_owned()))
        })?;
    let manga_dir_name = ensure_manga_local_dir(state, &manga)
        .await
        .map_err(|e| ChapterDownloadErr::UrlManga(db_err(&e)))?;
    let chapter_dir_name = chapter
        .local_dir
        .clone()
        .unwrap_or_else(|| chapter_folder_name(chapter_url));
    if chapter.local_dir.is_none() {
        state
            .db
            .set_chapter_local_dir(manga_id, chapter_url, &chapter_dir_name)
            .await
            .map_err(|e| ChapterDownloadErr::UrlManga(db_err(&e)))?;
    }

    let root = offline_root(&state.data_dir);
    let manga_path = root.join(&manga_dir_name);
    std::fs::create_dir_all(&manga_path)
        .map_err(|e| ChapterDownloadErr::UrlManga(UrlMangaError::Io(e.to_string())))?;
    let final_dir = manga_path.join(&chapter_dir_name);
    let staging = manga_path.join(format!("{chapter_dir_name}.part-{generation}"));
    let _ = std::fs::remove_dir_all(&staging);

    state
        .db
        .update_chapter_download_state(manga_id, chapter_url, "downloading", 0, None)
        .await
        .map_err(|e| ChapterDownloadErr::UrlManga(db_err(&e)))?;
    let _ = state.db.refresh_manga_download_status(Some(manga_id)).await;
    let index = usize::try_from(chapter.idx).unwrap_or(0);
    let label = chapter
        .number
        .map_or_else(|| chapter.name.clone(), |n| n.to_string());
    let base_counts = counts(state, manga_id).await;
    let _ = app.emit(
        "manga-download-progress",
        progress_event(
            manga_id,
            "downloading",
            base_counts,
            Some((index, label.clone(), "downloading")),
            (0, 0),
            None,
        ),
    );

    let effective_ch_url =
        crate::services::sources::rewrite_raw_url_if_mirrored(state, chapter_url).await;
    let url_manga_client = state
        .url_manga_client_or_err()
        .map_err(ChapterDownloadErr::UrlManga)?;

    let dl_started = std::time::Instant::now();
    let dl_cancel = CancellationToken::new();
    let dl_timed_out = Arc::new(AtomicBool::new(false));
    let dl_guard = {
        let parent_c = token.clone();
        let child_c = dl_cancel.clone();
        let to_flag = Arc::clone(&dl_timed_out);
        tokio::spawn(async move {
            tokio::select! {
                biased;
                () = parent_c.cancelled() => {
                    child_c.cancel();
                }
                () = tokio::time::sleep(Duration::from_secs(FOREGROUND_HARD_DEADLINE_SECS)) => {
                    to_flag.store(true, Ordering::Release);
                    child_c.cancel();
                }
            }
        })
    };

    match api_sources::resolve_chapter_layer0(
        state,
        &url_manga_client,
        &effective_ch_url,
        &dl_cancel,
    )
    .await
    {
        Layer0ChapterOutcome::Matched(api_chapter) => {
            let app_api = app.clone();
            let label_api = label.clone();
            let token_api = dl_cancel.clone();
            match api_sources::download_api_chapter_pages(
                &url_manga_client,
                &api_chapter,
                &staging,
                &dl_cancel,
                move |done, total| {
                    if token_api.is_cancelled() {
                        return;
                    }
                    let _ = app_api.emit(
                        "manga-download-progress",
                        progress_event(
                            manga_id,
                            "downloading",
                            base_counts,
                            Some((index, label_api.clone(), "downloading")),
                            (done, total),
                            None,
                        ),
                    );
                },
            )
            .await
            {
                Ok(_) if !dl_cancel.is_cancelled() => {
                    dl_guard.abort();
                    let saved = publish_staging(&staging, &final_dir)
                        .map_err(ChapterDownloadErr::UrlManga)?;
                    tracing::info!(
                        target = %mangacore::redact_url_for_diagnostics(&effective_ch_url),
                        elapsed_ms = dl_started.elapsed().as_millis(),
                        pages = saved,
                        layer = "layer0_api",
                        "download_chapter completed"
                    );
                    return Ok(saved);
                }
                Ok(_) | Err(ApiSourceError::Cancelled) => {
                    dl_guard.abort();
                    let _ = std::fs::remove_dir_all(&staging);
                    if dl_timed_out.load(Ordering::Acquire) && !token.is_cancelled() {
                        return Err(ChapterDownloadErr::UrlManga(UrlMangaError::Network(
                            "chapter download timed out (24s)".to_owned(),
                        )));
                    }
                    return Err(ChapterDownloadErr::UrlManga(UrlMangaError::Cancelled));
                }
                Err(err) if err.blocks_fallback() => {
                    dl_guard.abort();
                    let _ = std::fs::remove_dir_all(&staging);
                    return Err(ChapterDownloadErr::ApiTerminal(err));
                }
                Err(err) => {
                    tracing::info!(
                        target_host = %mangacore::log_domain_str(&effective_ch_url),
                        reason = %err,
                        "layer 0 api page download falling back to existing chain"
                    );
                    let _ = std::fs::remove_dir_all(&staging);
                }
            }
        }
        Layer0ChapterOutcome::TerminalError(ApiSourceError::Cancelled) => {
            dl_guard.abort();
            let _ = std::fs::remove_dir_all(&staging);
            if dl_timed_out.load(Ordering::Acquire) && !token.is_cancelled() {
                return Err(ChapterDownloadErr::UrlManga(UrlMangaError::Network(
                    "chapter download timed out (24s)".to_owned(),
                )));
            }
            return Err(ChapterDownloadErr::UrlManga(UrlMangaError::Cancelled));
        }
        Layer0ChapterOutcome::TerminalError(err) => {
            dl_guard.abort();
            let _ = std::fs::remove_dir_all(&staging);
            return Err(ChapterDownloadErr::ApiTerminal(err));
        }
        Layer0ChapterOutcome::NoMatch | Layer0ChapterOutcome::FallbackToChain { .. } | _ => {}
    }

    let canvas_policy = state.engine_tune.chapter_canvas_policy(&effective_ch_url);
    let rule_scope = if canvas_policy == mangacore::engine_tune::CanvasReadPolicy::HtmlCssOnly {
        crate::services::engine_tune::CanvasScopeMode::CanvasSessionOnly
    } else {
        crate::services::engine_tune::CanvasScopeMode::NormalDomain
    };
    let active_domain_rule = crate::services::engine_tune::load_effective_rule(
        state,
        &effective_ch_url,
        mangacore::engine_tune::EngineKind::Manga,
        rule_scope,
    )
    .await;
    let pinned_manga_engine = crate::services::engine_tune::load_effective_manga_pin(
        state,
        Some(manga_id),
        mangacore::engine_tune::EngineKind::Manga,
        rule_scope,
    )
    .await;
    let pin_mode = match pinned_manga_engine
        .and_then(mangacore::engine_tune::StoppedEngine::to_url_manga_layer)
    {
        Some(pinned_layer) => {
            tracing::info!(
                host = %mangacore::log_domain_str(&effective_ch_url),
                manga_id,
                pinned_layer,
                "using per-manga pinned chapter image layer and skipping other layers"
            );
            LayerPinMode::PinnedOnly(pinned_layer)
        }
        None => LayerPinMode::Cascade(None),
    };
    let webview = AndroidUrlMangaWebView::new(app.clone());
    let app_ev = app.clone();
    let label_ev = label.clone();
    let token_ev = dl_cancel.clone();
    let res = with_auth_sessions(
        state.registry.http().auth_sessions(),
        download_single_chapter_with_pin_mode(
            &url_manga_client,
            &effective_ch_url,
            &staging,
            &root,
            &root,
            &webview,
            pin_mode,
            canvas_policy,
            active_domain_rule.as_ref(),
            &dl_cancel,
            move |done, total| {
                if token_ev.is_cancelled() {
                    return;
                }
                let _ = app_ev.emit(
                    "manga-download-progress",
                    progress_event(
                        manga_id,
                        "downloading",
                        base_counts,
                        Some((index, label_ev.clone(), "downloading")),
                        (done, total),
                        None,
                    ),
                );
            },
        ),
    )
    .await;
    dl_guard.abort();

    match res {
        Ok(outcome) if !dl_cancel.is_cancelled() => {
            let stopped =
                mangacore::engine_tune::StoppedEngine::from_url_manga_layer(outcome.layer);
            state.engine_tune.record_stopped_engine(
                &effective_ch_url,
                mangacore::engine_tune::EngineKind::Manga,
                stopped,
            );
            state.engine_tune.record_manga_stopped_engine(
                manga_id,
                mangacore::engine_tune::EngineKind::Manga,
                stopped,
            );
            if outcome.failed_expansion_images > 0 {
                tracing::warn!(
                    host = %mangacore::log_domain_str(&effective_ch_url),
                    failed_expansion_images = outcome.failed_expansion_images,
                    saved_pages = outcome.saved_pages,
                    "engine expansion images failed; kept baseline group"
                );
                let _ = app.emit(
                    "engine-tune-expansion-partial",
                    serde_json::json!({
                        "chapterUrl": chapter_url,
                        "failedCount": outcome.failed_expansion_images,
                        "savedCount": outcome.saved_pages,
                    }),
                );
            }
            let published =
                publish_staging(&staging, &final_dir).map_err(ChapterDownloadErr::UrlManga)?;
            tracing::info!(
                target = %mangacore::redact_url_for_diagnostics(&effective_ch_url),
                elapsed_ms = dl_started.elapsed().as_millis(),
                pages = published,
                layer = outcome.layer,
                "download_chapter completed"
            );
            Ok(published)
        }
        Ok(_) => {
            let _ = std::fs::remove_dir_all(&staging);
            if dl_timed_out.load(Ordering::Acquire) && !token.is_cancelled() {
                Err(ChapterDownloadErr::UrlManga(UrlMangaError::Network(
                    "chapter download timed out (24s)".to_owned(),
                )))
            } else {
                Err(ChapterDownloadErr::UrlManga(UrlMangaError::Cancelled))
            }
        }
        Err(e) => {
            let _ = std::fs::remove_dir_all(&staging);
            if matches!(e, UrlMangaError::Cancelled)
                && dl_timed_out.load(Ordering::Acquire)
                && !token.is_cancelled()
            {
                Err(ChapterDownloadErr::UrlManga(UrlMangaError::Network(
                    "chapter download timed out (24s)".to_owned(),
                )))
            } else {
                Err(ChapterDownloadErr::UrlManga(e))
            }
        }
    }
}

fn publish_staging(staging: &Path, final_dir: &Path) -> Result<usize, UrlMangaError> {
    let existing = list_chapter_pages(final_dir).len();
    if existing >= 1 {
        let _ = std::fs::remove_dir_all(staging);
        return Ok(existing);
    }
    let staged_pages = list_chapter_pages(staging).len();
    if staged_pages < 1 {
        let _ = std::fs::remove_dir_all(staging);
        return Err(UrlMangaError::NoImages(
            "staged chapter contained too few pages".to_owned(),
        ));
    }
    if final_dir.exists() {
        std::fs::remove_dir_all(final_dir).map_err(|e| UrlMangaError::Io(e.to_string()))?;
    }
    if let Err(e) = std::fs::rename(staging, final_dir) {
        let _ = std::fs::remove_dir_all(staging);
        return Err(UrlMangaError::Io(e.to_string()));
    }
    Ok(list_chapter_pages(final_dir).len())
}

async fn finish_load(
    app: &AppHandle,
    state: &AppState,
    manga_id: i64,
    chapter_url: &str,
    generation: u64,
    result: Result<usize, ChapterDownloadErr>,
) -> LoadOutcome {
    let (is_active, superseded_same) = {
        let loads = state.chapter_loads.lock().await;
        match loads.get(&manga_id).and_then(|s| s.active.as_ref()) {
            Some(a) if a.generation == generation => (true, false),
            Some(a) if a.chapter_url == chapter_url => (false, true),
            _ => (false, false),
        }
    };

    let (outcome, db_state, pages, error): (LoadOutcome, &str, usize, Option<String>) = match result
    {
        Ok(n) => (LoadOutcome::Ready, "done", n, None),
        Err(
            ChapterDownloadErr::UrlManga(UrlMangaError::Cancelled)
            | ChapterDownloadErr::ApiTerminal(ApiSourceError::Cancelled),
        ) => (LoadOutcome::Cancelled, "pending", 0, None),
        Err(ChapterDownloadErr::ApiTerminal(err)) => {
            let detail = err.to_string();
            let host = mangacore::log_domain_str(chapter_url);
            tracing::warn!(host = %host, "layer 0 api chapter terminal error");
            (LoadOutcome::ApiError(err), "failed", 0, Some(detail))
        }
        Err(ChapterDownloadErr::UrlManga(e)) => {
            let host = mangacore::log_domain_str(chapter_url);
            tracing::warn!(host = %host, "chapter fetch failed");
            let mapped = map_url_manga_err_with_diag(app, state, chapter_url, e).await;
            let msg = match mapped {
                AppError::Internal { message } => message,
                other => other.to_string(),
            };
            (LoadOutcome::Failed(msg.clone()), "failed", 0, Some(msg))
        }
    };

    if !superseded_same {
        let _ = state
            .db
            .update_chapter_download_state(
                manga_id,
                chapter_url,
                db_state,
                i64::try_from(pages).unwrap_or(0),
                error.as_deref(),
            )
            .await;
        let _ = state.db.refresh_manga_download_status(Some(manga_id)).await;
        if is_active {
            let manga_status = state
                .db
                .get_manga_by_id(manga_id)
                .await
                .ok()
                .flatten()
                .map_or_else(|| "none".to_owned(), |m| m.download_status);
            let index = state
                .db
                .get_chapter_by_url(manga_id, chapter_url)
                .await
                .ok()
                .flatten()
                .map_or(0, |c| usize::try_from(c.idx).unwrap_or(0));
            let _ = app.emit(
                "manga-download-progress",
                progress_event(
                    manga_id,
                    &manga_status,
                    counts(state, manga_id).await,
                    Some((index, String::new(), db_state)),
                    (pages, pages),
                    error,
                ),
            );
        }
    }

    let idle = {
        let mut loads = state.chapter_loads.lock().await;
        if let Some(slot) = loads.get_mut(&manga_id)
            && slot
                .active
                .as_ref()
                .is_some_and(|a| a.generation == generation)
        {
            slot.active = None;
        }
        loads.values().all(|s| s.active.is_none())
    };
    if idle {
        android_env::stop_download_keep_alive(app);
    }
    outcome
}

pub(crate) async fn cancel_chapter_loads(state: &AppState, manga_id: i64) {
    let waiter = {
        let mut loads = state.chapter_loads.lock().await;
        loads.get_mut(&manga_id).and_then(|s| {
            s.last_seq = 0;
            s.active.as_ref().map(|a| {
                a.token.cancel();
                a.done.clone()
            })
        })
    };
    if let Some(mut rx) = waiter {
        let _ = tokio::time::timeout(Duration::from_secs(5), async {
            while rx.borrow().is_none() {
                if rx.changed().await.is_err() {
                    break;
                }
            }
        })
        .await;
    }
}

pub(crate) async fn cancel_manga_download(
    app: &AppHandle,
    state: &std::sync::Arc<AppState>,
    manga_id: i64,
) -> Result<(), AppError> {
    cancel_chapter_loads(state, manga_id).await;
    crate::services::extraction_jobs::cancel_prefetch_jobs_for_manga(app, state, manga_id).await;
    Ok(())
}

pub(crate) async fn cancel_all_chapter_loads(state: &AppState) {
    let waiters: Vec<watch::Receiver<Option<LoadOutcome>>> = {
        let loads = state.chapter_loads.lock().await;
        loads
            .values()
            .filter_map(|s| {
                s.active.as_ref().map(|a| {
                    a.token.cancel();
                    a.done.clone()
                })
            })
            .collect()
    };
    for mut rx in waiters {
        let _ = tokio::time::timeout(Duration::from_secs(3), async {
            while rx.borrow().is_none() {
                if rx.changed().await.is_err() {
                    break;
                }
            }
        })
        .await;
    }
}

pub(crate) async fn retry_chapter_download(
    app: &AppHandle,
    state: &std::sync::Arc<AppState>,
    manga_id: i64,
    chapter_url: &str,
) -> Result<MangaView, AppError> {
    ensure_chapter(
        app,
        state,
        manga_id,
        chapter_url,
        ChapterLoadPolicy::CacheOrFetch,
        None,
    )
    .await?;
    library::get_manga(state, manga_id).await
}

pub(crate) async fn delete_manga_data(state: &AppState, manga_id: i64) -> Result<(), AppError> {
    let manga_row = state.db.get_manga_by_id(manga_id).await?;
    let cover_url = manga_row.as_ref().and_then(|m| m.cover_url.clone());
    let local_dir = manga_row.and_then(|m| m.local_dir);

    cancel_chapter_loads(state, manga_id).await;
    crate::services::comics::delete_local_files_for_manga(&state.data_dir, state, manga_id).await;
    state.db.delete_manga_permanently(manga_id).await?;

    cancel_chapter_loads(state, manga_id).await;
    {
        let mut loads = state.chapter_loads.lock().await;
        loads.remove(&manga_id);
    }

    if let Some(dir) = local_dir {
        let _ = std::fs::remove_dir_all(offline_root(&state.data_dir).join(dir));
    }
    let _ = state.images.clear_by_manga(manga_id).await;
    if let Some(ref url) = cover_url {
        let _ = state.images.remove_cover_if_unreferenced(url).await;
    }
    Ok(())
}

pub(crate) async fn save_custom_cover(
    state: &AppState,
    manga: &MangaRow,
    bytes: &[u8],
    ext: &str,
) -> Result<String, AppError> {
    let manga_dir_name = ensure_manga_local_dir(state, manga).await?;
    let manga_path = offline_root(&state.data_dir).join(&manga_dir_name);
    std::fs::create_dir_all(&manga_path).map_err(|e| AppError::Internal {
        message: format!("cannot create manga dir for custom cover: {e}"),
    })?;
    let ts = crate::repo::now_unix_secs();
    let file_name = format!("cover_custom_{ts}.{ext}");
    let tmp = manga_path.join(format!("{file_name}.tmp"));
    let dst = manga_path.join(&file_name);
    std::fs::write(&tmp, bytes).map_err(|e| AppError::Internal {
        message: format!("failed writing custom cover: {e}"),
    })?;
    if let Err(e) = std::fs::rename(&tmp, &dst) {
        let _ = std::fs::remove_file(&tmp);
        return Err(AppError::Internal {
            message: format!("failed publishing custom cover: {e}"),
        });
    }
    if let Ok(entries) = std::fs::read_dir(&manga_path) {
        for entry in entries.flatten() {
            let name = entry.file_name().to_string_lossy().into_owned();
            if name.starts_with("cover_custom_") && name != file_name {
                let _ = std::fs::remove_file(entry.path());
            }
        }
    }
    Ok(format!("offline-manga://{manga_dir_name}/{file_name}"))
}

pub(crate) async fn persist_resolved_cover_bytes(
    state: &AppState,
    manga: &MangaRow,
    bytes: &[u8],
    mime: &str,
    ext: &str,
) -> Result<String, AppError> {
    let manga_dir_name = ensure_manga_local_dir(state, manga).await?;
    let manga_path = offline_root(&state.data_dir).join(&manga_dir_name);
    std::fs::create_dir_all(&manga_path).map_err(|e| AppError::Internal {
        message: format!("cannot create manga dir for cover: {e}"),
    })?;
    let ts_ms = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0_u128, |d| d.as_millis());
    let cover_name = format!("cover.v{ts_ms}.{ext}");
    let tmp = manga_path.join(format!("{cover_name}.tmp"));
    let dst = manga_path.join(&cover_name);
    std::fs::write(&tmp, bytes).map_err(|e| AppError::Internal {
        message: format!("failed writing resolved cover: {e}"),
    })?;
    if let Err(e) = std::fs::rename(&tmp, &dst) {
        let _ = std::fs::remove_file(&tmp);
        return Err(AppError::Internal {
            message: format!("failed publishing resolved cover: {e}"),
        });
    }
    if let Ok(entries) = std::fs::read_dir(&manga_path) {
        for entry in entries.flatten() {
            let name = entry.file_name().to_string_lossy().into_owned();
            if name.starts_with("cover.") && name != cover_name {
                let _ = std::fs::remove_file(entry.path());
            }
        }
    }
    let cover_uri = format!("offline-manga://{manga_dir_name}/{cover_name}");
    let cover_key = crate::cache::ImageCache::key_for_url(&cover_uri);
    let _ = state
        .images
        .put_cover(
            &cover_key,
            &bytes::Bytes::copy_from_slice(bytes),
            mime,
            crate::cache::image::CacheEntryMeta {
                site: Some(&manga.site),
                manga_id: Some(manga.id),
                is_cover: true,
                chapter_url: None,
            },
        )
        .await;
    Ok(cover_uri)
}

fn measure_manga_chapter_cache(manga_path: &Path) -> (u64, u64) {
    let Ok(entries) = std::fs::read_dir(manga_path) else {
        return (0, 0);
    };
    let mut bytes = 0_u64;
    let mut files = 0_u64;
    for entry in entries.flatten() {
        let path = entry.path();
        if !path.is_dir() {
            continue;
        }
        if let Ok(pages) = std::fs::read_dir(&path) {
            for p in pages.flatten() {
                if let Ok(meta) = p.metadata()
                    && meta.is_file()
                {
                    bytes = bytes.saturating_add(meta.len());
                    files = files.saturating_add(1);
                }
            }
        }
    }
    (bytes, files)
}

pub(crate) async fn offline_storage_totals(state: &AppState) -> (u64, u64) {
    let Ok(rows) = state.db.list_offline_manga_dirs().await else {
        return (0, 0);
    };
    let root = offline_root(&state.data_dir);
    tokio::task::spawn_blocking(move || {
        let mut bytes = 0_u64;
        let mut files = 0_u64;
        for (_, dir) in rows {
            let (b, f) = measure_manga_chapter_cache(&root.join(dir));
            bytes = bytes.saturating_add(b);
            files = files.saturating_add(f);
        }
        (bytes, files)
    })
    .await
    .unwrap_or((0, 0))
}

pub(crate) async fn offline_storage_by_manga(state: &AppState) -> Vec<CacheMangaStats> {
    let Ok(rows) = state.db.list_offline_manga_meta().await else {
        return Vec::new();
    };
    let root = offline_root(&state.data_dir);
    tokio::task::spawn_blocking(move || {
        let mut out = Vec::new();
        for (manga_id, title, site, dir) in rows {
            let (bytes, files) = measure_manga_chapter_cache(&root.join(dir));
            if bytes > 0 || files > 0 {
                out.push(CacheMangaStats {
                    manga_id,
                    title,
                    site,
                    bytes,
                    files,
                });
            }
        }
        out
    })
    .await
    .unwrap_or_default()
}

pub(crate) async fn offline_storage_by_source(state: &AppState) -> Vec<CacheSourceStats> {
    let by_manga = offline_storage_by_manga(state).await;
    let mut acc: HashMap<String, (u64, u64)> = HashMap::new();
    for m in by_manga {
        let site = if m.site.trim().is_empty() {
            "unknown".to_owned()
        } else {
            m.site
        };
        let entry = acc.entry(site).or_insert((0, 0));
        entry.0 = entry.0.saturating_add(m.bytes);
        entry.1 = entry.1.saturating_add(m.files);
    }
    acc.into_iter()
        .map(|(site, (bytes, files))| CacheSourceStats { site, bytes, files })
        .collect()
}

pub(crate) async fn purge_chapter_offline_cache(
    state: &AppState,
    manga_id: i64,
    chapter_url: &str,
) -> Result<(), AppError> {
    cancel_chapter_loads(state, manga_id).await;
    clear_offline_chapter_for_manga(state, manga_id, chapter_url).await
}

pub(crate) async fn clear_offline_chapter_for_manga(
    state: &AppState,
    manga_id: i64,
    chapter_url: &str,
) -> Result<(), AppError> {
    let norm_target = chapter_url.trim().trim_end_matches('/');
    let is_actively_loading = {
        let loads = state.chapter_loads.lock().await;
        loads
            .get(&manga_id)
            .and_then(|s| s.active.as_ref())
            .is_some_and(|a| a.chapter_url.trim().trim_end_matches('/') == norm_target)
    };
    if is_actively_loading {
        return Ok(());
    }
    let Some(manga) = state.db.get_manga_by_id(manga_id).await? else {
        return Ok(());
    };
    let chapter_opt = state.db.get_chapter_by_url(manga_id, chapter_url).await?;
    let chapter_dir_name = chapter_opt
        .as_ref()
        .and_then(|c| c.local_dir.clone())
        .unwrap_or_else(|| chapter_folder_name(chapter_url));
    let canonical_ch_url = chapter_opt
        .as_ref()
        .map_or_else(|| chapter_url.to_owned(), |c| c.url.clone());

    if let Some(dir) = manga.local_dir {
        let chapter_path = offline_root(&state.data_dir)
            .join(dir)
            .join(chapter_dir_name);
        let _ = tokio::task::spawn_blocking(move || {
            if chapter_path.is_dir() {
                let _ = std::fs::remove_dir_all(&chapter_path);
            }
        })
        .await;
    }

    state
        .db
        .update_chapter_download_state(manga_id, &canonical_ch_url, "pending", 0, None)
        .await?;
    state.db.refresh_manga_download_status(Some(manga_id)).await
}

pub(crate) async fn clear_offline_chapters_for_manga(
    state: &AppState,
    manga_id: i64,
) -> Result<(), AppError> {
    cancel_chapter_loads(state, manga_id).await;
    let Some(manga) = state.db.get_manga_by_id(manga_id).await? else {
        return Ok(());
    };
    if let Some(dir) = manga.local_dir {
        let manga_path = offline_root(&state.data_dir).join(dir);
        let _ = tokio::task::spawn_blocking(move || {
            if let Ok(entries) = std::fs::read_dir(&manga_path) {
                for entry in entries.flatten() {
                    let path = entry.path();
                    if path.is_dir() {
                        let _ = std::fs::remove_dir_all(&path);
                    }
                }
            }
        })
        .await;
    }
    state.db.reset_manga_chapters_cache_state(manga_id).await
}

pub(crate) async fn purge_all_transient_offline_chapters(state: &AppState) {
    cancel_all_chapter_loads(state).await;
    let extract_tmp = crate::services::extraction_jobs::extract_tmp_root(&state.data_dir);
    if extract_tmp.exists() {
        let _ = tokio::fs::remove_dir_all(&extract_tmp).await;
    }
    let manga_dirs = state.db.list_offline_manga_dirs().await.unwrap_or_default();
    let keep_names: HashSet<String> = manga_dirs.iter().map(|(_, d)| d.clone()).collect();
    let root = offline_root(&state.data_dir);
    let _ = tokio::task::spawn_blocking(move || {
        let Ok(entries) = std::fs::read_dir(&root) else {
            return;
        };
        for entry in entries.flatten() {
            let path = entry.path();
            if !path.is_dir() {
                continue;
            }
            let name = entry.file_name().to_string_lossy().into_owned();
            if !keep_names.contains(&name) {
                let _ = std::fs::remove_dir_all(&path);
                continue;
            }
            if let Ok(children) = std::fs::read_dir(&path) {
                for child in children.flatten() {
                    let cpath = child.path();
                    if cpath.is_dir() {
                        let _ = std::fs::remove_dir_all(&cpath);
                    } else if let Some(cname) = child.file_name().to_str()
                        && (cname == "manga.json"
                            || cname == "manga.json.tmp"
                            || cpath
                                .extension()
                                .is_some_and(|e| e.eq_ignore_ascii_case("tmp")))
                    {
                        let _ = std::fs::remove_file(&cpath);
                    }
                }
            }
        }
    })
    .await;

    let _ = sqlx::query(
        "UPDATE chapter
         SET download_status = 'pending', page_count = 0, download_error = NULL
         WHERE download_status <> 'pending' OR page_count <> 0",
    )
    .execute(state.db.pool())
    .await;
    let _ = state.db.refresh_manga_download_status(None).await;
}

pub(crate) async fn clear_offline_chapters_for_site(
    state: &AppState,
    site: &str,
) -> Result<(), AppError> {
    let rows = state.db.list_offline_manga_meta().await?;
    let target = site.trim();
    let target_bare = target
        .strip_prefix("generic:")
        .or_else(|| target.strip_prefix("host:"))
        .unwrap_or(target)
        .trim()
        .to_ascii_lowercase();
    for (manga_id, _, manga_site, _) in rows {
        let matches = if target_bare == "unknown" || target_bare.is_empty() {
            manga_site.trim().is_empty()
        } else {
            let manga_bare = manga_site
                .trim()
                .strip_prefix("generic:")
                .or_else(|| manga_site.trim().strip_prefix("host:"))
                .unwrap_or(manga_site.trim())
                .trim()
                .to_ascii_lowercase();
            manga_bare == target_bare
        };
        if matches {
            let _ = clear_offline_chapters_for_manga(state, manga_id).await;
        }
    }
    Ok(())
}

pub(crate) async fn clear_all_offline_chapters(state: &AppState) -> Result<(), AppError> {
    let rows = state.db.list_offline_manga_dirs().await?;
    for (manga_id, _) in rows {
        let _ = clear_offline_chapters_for_manga(state, manga_id).await;
    }
    let now_secs = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0_i64, |d| i64::try_from(d.as_secs()).unwrap_or(0));
    let _ = sqlx::query(
        "INSERT INTO settings (key, value) VALUES (?, ?)
         ON CONFLICT(key) DO UPDATE SET value = excluded.value",
    )
    .bind(CACHE_CLEARED_AT_KEY)
    .bind(now_secs.to_string())
    .execute(state.db.pool())
    .await;
    Ok(())
}

pub(crate) async fn collect_remote_cover_targets(state: &AppState) -> Vec<CoverHydrationTarget> {
    let mut targets = Vec::new();
    if let Ok(manga_rows) = state.db.list_targets_for_updates().await {
        for row in manga_rows {
            if let Some(ref raw_cover) = row.cover_url
                && let Ok(cover_url) = Url::parse(raw_cover)
                && matches!(cover_url.scheme(), "http" | "https")
            {
                let referer = Url::parse(&row.url).unwrap_or_else(|_| cover_url.clone());
                targets.push(CoverHydrationTarget {
                    cover_url,
                    referer,
                    site: Some(row.site),
                    manga_id: Some(row.id),
                });
            }
        }
    }
    targets
}

pub(crate) async fn purge_orphan_files(state: &AppState, manga_id: i64) {
    let Ok(Some(manga)) = state.db.get_manga_by_id(manga_id).await else {
        return;
    };
    let Some(dir) = manga.local_dir else { return };
    let Ok(referenced) = state.db.list_chapter_local_dirs(manga_id).await else {
        return;
    };
    let loading = state
        .chapter_loads
        .lock()
        .await
        .get(&manga_id)
        .is_some_and(|s| s.active.is_some());
    let manga_path = offline_root(&state.data_dir).join(dir);
    let Ok(entries) = std::fs::read_dir(&manga_path) else {
        return;
    };
    for entry in entries.flatten() {
        let name = entry.file_name().to_string_lossy().into_owned();
        let path = entry.path();
        if path.is_dir() {
            let staging = name.contains(".part-");
            if (staging && loading) || referenced.contains(&name) {
                continue;
            }
            let _ = std::fs::remove_dir_all(&path);
        } else if name == "manga.json"
            || name == "manga.json.tmp"
            || path
                .extension()
                .is_some_and(|e| e.eq_ignore_ascii_case("tmp"))
        {
            let _ = std::fs::remove_file(&path);
        }
    }
}

pub(crate) async fn startup_cleanup(state: &AppState) {
    let _ = state.db.reset_stale_downloads().await;
    let _ = state.db.refresh_manga_download_status(None).await;
    let Ok(manga_dirs) = state.db.list_offline_manga_dirs().await else {
        return;
    };
    let root = offline_root(&state.data_dir);
    if let Ok(entries) = std::fs::read_dir(&root) {
        for entry in entries.flatten() {
            let name = entry.file_name().to_string_lossy().into_owned();
            let path = entry.path();
            if path.is_dir() && !manga_dirs.iter().any(|(_, d)| *d == name) {
                let _ = std::fs::remove_dir_all(&path);
            }
        }
    }
    for (id, _) in manga_dirs {
        purge_orphan_files(state, id).await;
    }
}

fn decode_percent_utf8(input: &str) -> String {
    let bytes = input.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%'
            && i + 2 < bytes.len()
            && let Some(hi) = char::from(bytes[i + 1]).to_digit(16)
            && let Some(lo) = char::from(bytes[i + 2]).to_digit(16)
            && let Ok(val) = u8::try_from((hi << 4) | lo)
        {
            out.push(val);
            i += 3;
            continue;
        }
        out.push(bytes[i]);
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

fn canonical_offline_root(data_dir: &Path) -> Option<PathBuf> {
    let root = offline_root(data_dir);
    if let Some(cached) = OFFLINE_ROOT_CANON_CACHE.get(&root) {
        return Some(cached.clone());
    }
    let canon = std::fs::canonicalize(&root).ok()?;
    OFFLINE_ROOT_CANON_CACHE.insert(root, canon.clone());
    Some(canon)
}

fn read_offline_image_blocking(data_dir: &Path, rest: &str) -> Option<(Vec<u8>, &'static str)> {
    let root_canon = canonical_offline_root(data_dir)?;
    let target = root_canon.join(rest);
    let target_canon = std::fs::canonicalize(&target).ok()?;
    if !target_canon.starts_with(&root_canon) {
        return None;
    }
    let bytes = std::fs::read(&target_canon).ok()?;
    let ext = target_canon
        .extension()
        .and_then(|s| s.to_str())
        .map(str::to_ascii_lowercase);
    let mime = match ext.as_deref() {
        Some("png") => "image/png",
        Some("webp") => "image/webp",
        Some("gif") => "image/gif",
        Some("avif") => "image/avif",
        _ => "image/jpeg",
    };
    Some((bytes, mime))
}

pub(crate) async fn read_offline_image(
    data_dir: &Path,
    uri: &str,
) -> Option<(Vec<u8>, &'static str)> {
    let raw_rest = uri.strip_prefix("offline-manga://")?;
    let rest = decode_percent_utf8(raw_rest);
    if rest.is_empty() || rest.starts_with('/') || rest.contains("..") || rest.contains('\\') {
        return None;
    }
    let owned_dir = data_dir.to_path_buf();
    tokio::task::spawn_blocking(move || read_offline_image_blocking(&owned_dir, &rest))
        .await
        .ok()
        .flatten()
}

pub(crate) fn list_offline_chapter_pages(
    state: &AppState,
    manga_dir: &str,
    chapter_dir: &str,
) -> Vec<PageImageView> {
    let dir = offline_root(&state.data_dir)
        .join(manga_dir)
        .join(chapter_dir);
    list_chapter_pages(&dir)
        .into_iter()
        .enumerate()
        .map(|(index, filename)| {
            let uri = format!("offline-manga://{manga_dir}/{chapter_dir}/{filename}");
            let token = Url::parse(&uri).ok().map_or_else(String::new, |u| {
                let img = mangacore::PageImage::simple(u.clone(), Vec::new(), u);
                encode_page_token(&img, None, None, None, &state.proxy_key)
            });
            PageImageView {
                index,
                img_url: token,
                headers: HashMap::new(),
            }
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use super::*;
    use crate::cache::ImageCache;
    use crate::repo::Database;
    use crate::repo::manga::OfflineMangaDetails;
    use crate::repo::site_profiles::SqliteProfileStore;
    use crate::settings::Settings;

    async fn mk_test_state() -> (Arc<AppState>, PathBuf) {
        let dir = std::env::temp_dir().join(format!(
            "rtmaga_url_manga_cleanup_{}",
            rand::random::<u64>()
        ));
        std::fs::create_dir_all(&dir).expect("create test dir");
        let db = Database::open_in_memory().await.expect("open in-memory db");
        let profiles = SqliteProfileStore::new(db.clone());
        let registry = mangacore::Registry::new().expect("create registry");
        let images = ImageCache::new(dir.join("cache"), db.clone())
            .await
            .expect("create image cache");
        let state = AppState::new(
            dir.clone(),
            db,
            profiles,
            registry,
            images,
            Settings::default(),
            [7_u8; 32],
        );
        (state, dir)
    }

    #[tokio::test]
    async fn clear_offline_chapter_for_manga_deletes_only_target_chapter_and_preserves_cover() {
        let (state, dir) = mk_test_state().await;
        let chapters = vec![
            (
                "https://reader.example.org/series/a/ch-1".to_owned(),
                "Chapter 1".to_owned(),
                Some(1.0),
                "ch_1".to_owned(),
                "ready".to_owned(),
                2_i64,
            ),
            (
                "https://reader.example.org/series/a/ch-2".to_owned(),
                "Chapter 2".to_owned(),
                Some(2.0),
                "ch_2".to_owned(),
                "ready".to_owned(),
                2_i64,
            ),
        ];
        let manga_id = state
            .db
            .upsert_offline_manga(
                "https://reader.example.org/series/a",
                "generic:reader.example.org",
                "Series A",
                Some("offline-manga://series_a/cover.webp"),
                &["Action".to_owned()],
                &OfflineMangaDetails::default(),
                "series_a",
                "ready",
                &chapters,
            )
            .await
            .expect("seed offline manga");

        let manga_root = offline_root(&state.data_dir).join("series_a");
        let ch1_dir = manga_root.join("ch_1");
        let ch2_dir = manga_root.join("ch_2");
        std::fs::create_dir_all(&ch1_dir).expect("create ch1 dir");
        std::fs::create_dir_all(&ch2_dir).expect("create ch2 dir");
        let cover_file = manga_root.join("cover.webp");
        std::fs::write(&cover_file, b"COVER_BYTES").expect("write cover");
        std::fs::write(ch1_dir.join("0001.webp"), b"PAGE_1").expect("write ch1 page");
        std::fs::write(ch2_dir.join("0001.webp"), b"PAGE_2").expect("write ch2 page");

        clear_offline_chapter_for_manga(
            &state,
            manga_id,
            "https://reader.example.org/series/a/ch-1",
        )
        .await
        .expect("clear ch1");

        assert!(!ch1_dir.exists(), "target chapter dir must be deleted");
        assert!(
            ch2_dir.join("0001.webp").exists(),
            "other chapter dir must remain"
        );
        assert!(cover_file.exists(), "manga cover file must be preserved");

        let ch1 = state
            .db
            .get_chapter_by_url(manga_id, "https://reader.example.org/series/a/ch-1")
            .await
            .expect("query ch1")
            .expect("ch1 exists");
        let ch2 = state
            .db
            .get_chapter_by_url(manga_id, "https://reader.example.org/series/a/ch-2")
            .await
            .expect("query ch2")
            .expect("ch2 exists");
        assert_eq!(ch1.download_status, "pending");
        assert_eq!(ch1.page_count, 0);
        assert_eq!(ch2.download_status, "ready");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[tokio::test]
    async fn purge_all_transient_offline_chapters_keeps_covers_tags_ratings_and_history() {
        let (state, dir) = mk_test_state().await;
        let ratings = r#"[{"source":"AniList","score":9.1}]"#;
        let chapters = vec![(
            "https://reader.example.org/series/b/ch-1".to_owned(),
            "Chapter 1".to_owned(),
            Some(1.0),
            "ch_1".to_owned(),
            "ready".to_owned(),
            3_i64,
        )];
        let manga_id = state
            .db
            .upsert_offline_manga(
                "https://reader.example.org/series/b",
                "generic:reader.example.org",
                "Series B",
                Some("offline-manga://series_b/cover.webp"),
                &["Action".to_owned(), "Fantasy".to_owned()],
                &OfflineMangaDetails {
                    alt_titles: &["Alt B".to_owned()],
                    description: Some("Persistent description"),
                    ratings_json: Some(ratings),
                    source_cover_url: Some("https://cdn.example.org/b.webp"),
                },
                "series_b",
                "ready",
                &chapters,
            )
            .await
            .expect("seed offline manga");
        let _ = state.db.toggle_bookmark(manga_id).await.expect("bookmark");
        state
            .db
            .save_history(
                manga_id,
                "https://reader.example.org/series/b/ch-1",
                "Chapter 1",
                0.75,
                12,
            )
            .await
            .expect("save history");

        let manga_root = offline_root(&state.data_dir).join("series_b");
        let ch1_dir = manga_root.join("ch_1");
        let orphan_dir = offline_root(&state.data_dir)
            .join("orphan_dir")
            .join("ch_9");
        let extract_tmp =
            crate::services::extraction_jobs::extract_tmp_root(&state.data_dir).join("job_1");
        std::fs::create_dir_all(&ch1_dir).expect("create ch1");
        std::fs::create_dir_all(&orphan_dir).expect("create orphan");
        std::fs::create_dir_all(&extract_tmp).expect("create extract_tmp");
        let cover_file = manga_root.join("cover.webp");
        std::fs::write(&cover_file, b"PERSISTENT_COVER").expect("write cover");
        std::fs::write(ch1_dir.join("0001.webp"), b"HEAVY_CHAPTER_IMG").expect("write page");
        std::fs::write(orphan_dir.join("0001.webp"), b"ORPHAN_IMG").expect("write orphan");
        std::fs::write(extract_tmp.join("p1.jpg"), b"TMP_IMG").expect("write tmp");

        purge_all_transient_offline_chapters(&state).await;

        assert!(!ch1_dir.exists(), "chapter cache dir must be wiped");
        assert!(
            !offline_root(&state.data_dir).join("orphan_dir").exists(),
            "orphan manga dir must be wiped"
        );
        assert!(
            !crate::services::extraction_jobs::extract_tmp_root(&state.data_dir).exists(),
            "extract_tmp must be wiped"
        );
        assert!(cover_file.exists(), "cover file must remain in app data");

        let restored = state
            .db
            .get_manga_by_id(manga_id)
            .await
            .expect("query manga")
            .expect("manga preserved");
        assert!(
            restored
                .tags_json
                .as_deref()
                .is_some_and(|t| t.contains("Action") && t.contains("Fantasy")),
            "tags must be preserved"
        );
        assert_eq!(restored.external_ratings_json.as_deref(), Some(ratings));
        assert!(state.db.is_bookmarked(manga_id).await.expect("bm"));
        assert!(
            state
                .db
                .get_history_for_manga(manga_id)
                .await
                .expect("hist")
                .is_some()
        );
        let _ = std::fs::remove_dir_all(&dir);
    }
}
