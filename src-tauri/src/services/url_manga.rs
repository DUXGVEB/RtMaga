use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Duration;

use mangacore::url_manga::download::{
    chapter_folder_name, download_single_chapter, list_chapter_pages,
};
use mangacore::url_manga::failure::{
    FetchFailure, LiveDnsProber, clear_host_read_mode as clear_runtime_read_mode,
    diagnose_network_failure, get_active_clearance, get_host_read_mode as get_runtime_read_mode,
    host_from_url, is_offline_error_text, is_reset_error_text, is_timeout_error_text,
    set_host_clearance, set_host_read_mode as set_runtime_read_mode,
};
use mangacore::url_manga::meta::fetch_series_info_with_runtime;
use mangacore::url_manga::rating_sources::enrich_external_ratings;
use mangacore::url_manga::{UA, UrlMangaError, series_dir_name, validate_url};
use mangacore::{
    CancellationToken, ChapterAccessState, ChapterRef, Manga, SiteId, normalize_host_key,
    normalize_url,
};
use serde::Serialize;
use sha2::{Digest, Sha256};
use tauri::{AppHandle, Emitter};
use tokio::sync::watch;
use url::Url;

use crate::android_env;
use crate::android_webview::{
    self, AndroidUrlMangaWebView, ChallengeSessionReply, ReaderWebViewLabels,
};
use crate::cache::{CacheMangaStats, CacheSourceStats, CoverHydrationTarget};
use crate::error::AppError;
use crate::image_proxy::encode_page_token;
use crate::repo::manga::{ChapterRow, MangaRow, OfflineMangaDetails};
use crate::services::library::{self, MangaView};
use crate::services::reader::{ChapterView, PageImageView};
use crate::state::AppState;

const MIN_FREE_SPACE_BYTES: u64 = 150 * 1024 * 1024;
const METADATA_MISSING_KEY: &str = "metadata_missing_manga_ids_v1";
const CACHE_CLEARED_AT_KEY: &str = "offline_cache_cleared_at_v1";
static LOAD_GENERATION: AtomicU64 = AtomicU64::new(1);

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

pub(crate) fn offline_root(data_dir: &Path) -> PathBuf {
    data_dir.join("offline_manga")
}

pub(crate) fn is_offline_manga_url(url: &str) -> bool {
    url.starts_with("offline-manga://")
}

fn manga_dir_name_for_url(series_url: &Url) -> String {
    let base = series_dir_name(series_url);
    let trimmed = series_url.as_str().trim_end_matches('/');
    let digest = Sha256::digest(trimmed.as_bytes());
    let mut suffix = String::with_capacity(8);
    for b in &digest[..4] {
        suffix.push_str(&format!("{b:02x}"));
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

async fn map_url_manga_err_with_diag(
    app: &AppHandle,
    target_url: &str,
    err: UrlMangaError,
) -> AppError {
    let host = host_from_url(target_url);
    match err {
        UrlMangaError::CatalogPage(u) => AppError::Internal {
            message: format!("CATALOG_PAGE: {u}"),
        },
        UrlMangaError::LoginRequired(u) => AppError::Internal {
            message: format!("LOGIN_REQUIRED: {u}"),
        },
        UrlMangaError::PaidContent(u) => AppError::Internal {
            message: format!("PAID_CONTENT: {u}"),
        },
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
            let failure = FetchFailure::CanvasProtected {
                url,
                host: if h.is_empty() { host } else { h },
                signals,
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
            };
            AppError::Internal {
                message: failure.encode_envelope(),
            }
        }
        UrlMangaError::Network(msg) => {
            if msg.contains("WEBVIEW_UNAVAILABLE") {
                let failure = FetchFailure::Other {
                    url: target_url.to_owned(),
                    host,
                    detail: msg,
                    is_offline: false,
                    is_timeout: false,
                    webview_unavailable: true,
                };
                return AppError::Internal {
                    message: failure.encode_envelope(),
                };
            }
            if is_reset_error_text(&msg)
                || is_timeout_error_text(&msg)
                || is_offline_error_text(&msg)
            {
                let private_dns = android_env::get_private_dns_info(app);
                let failure =
                    diagnose_network_failure(target_url, &msg, &private_dns, &LiveDnsProber).await;
                return AppError::Internal {
                    message: failure.encode_envelope(),
                };
            }
            let failure = FetchFailure::Other {
                url: target_url.to_owned(),
                host,
                detail: msg,
                is_offline: false,
                is_timeout: false,
                webview_unavailable: false,
            };
            AppError::Internal {
                message: failure.encode_envelope(),
            }
        }
        other => {
            let failure = FetchFailure::Other {
                url: target_url.to_owned(),
                host,
                detail: other.to_string(),
                is_offline: false,
                is_timeout: false,
                webview_unavailable: false,
            };
            AppError::Internal {
                message: failure.encode_envelope(),
            }
        }
    }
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
    missing: bool,
) -> Result<(), AppError> {
    let raw: Option<(String,)> = sqlx::query_as("SELECT value FROM settings WHERE key = ?")
        .bind(METADATA_MISSING_KEY)
        .fetch_optional(state.db.pool())
        .await?;
    let mut ids: HashSet<i64> = raw
        .and_then(|(v,)| serde_json::from_str(&v).ok())
        .unwrap_or_default();
    let changed = if missing {
        ids.insert(manga_id)
    } else {
        ids.remove(&manga_id)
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

pub(crate) async fn solve_host_challenge(
    app: &AppHandle,
    state: &AppState,
    raw_url: &str,
    cancel_label: &str,
) -> Result<ChallengeSessionReply, AppError> {
    let parsed = Url::parse(raw_url.trim()).map_err(|e| AppError::Internal {
        message: format!("invalid url: {e}"),
    })?;
    let reply = android_webview::open_challenge_session(
        app.clone(),
        parsed.to_string(),
        UA.to_owned(),
        cancel_label.to_owned(),
    )
    .await
    .map_err(|message| AppError::Internal { message })?;
    if reply.verified {
        let host = if reply.host.is_empty() {
            host_from_url(parsed.as_str())
        } else {
            reply.host.clone()
        };
        if !host.is_empty() {
            let root = offline_root(&state.data_dir);
            let _ = std::fs::create_dir_all(&root);
            let ua = if reply.user_agent.trim().is_empty() {
                UA.to_owned()
            } else {
                reply.user_agent.clone()
            };
            let ttl = if reply.expires_in_secs == 0 {
                7200
            } else {
                reply.expires_in_secs
            };
            set_host_clearance(&root, &host, &ua, ttl);
        }
    }
    Ok(reply)
}

async fn ensure_webview_manga_entry(
    state: &AppState,
    raw_url: &str,
    title_hint: Option<&str>,
) -> Result<(i64, bool), AppError> {
    let parsed = Url::parse(raw_url.trim()).map_err(|e| AppError::Internal {
        message: format!("invalid url: {e}"),
    })?;
    let normalized =
        normalize_url(parsed.as_str()).map_or_else(|_| parsed.to_string(), String::from);
    if let Some(existing) = state.db.find_manga_by_url(&normalized).await? {
        let bookmarked = state.db.is_bookmarked(existing.id).await?;
        return Ok((existing.id, bookmarked));
    }
    let host = parsed.host_str().unwrap_or("web").to_ascii_lowercase();
    let title = title_hint
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or(&host)
        .to_owned();
    let site_key = canonical_site_key(&host);
    let manga_dir_name = manga_dir_name_for_url(&parsed);
    let db_chapters = vec![(
        normalized.clone(),
        title.clone(),
        Some(1.0_f64),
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
            },
            &manga_dir_name,
            "none",
            &db_chapters,
        )
        .await?;
    let _ = set_manga_metadata_missing(state, manga_id, true).await;
    crate::services::sources::ensure_source_for_url_manga(state, &parsed, &[]).await;
    let bookmarked = state.db.is_bookmarked(manga_id).await?;
    Ok((manga_id, bookmarked))
}

pub(crate) async fn record_webview_reader_progress(
    state: &AppState,
    manga_id: i64,
    current_url: &str,
    title: &str,
) -> Result<(), AppError> {
    let trimmed_url = current_url.trim();
    if trimmed_url.is_empty() {
        return Ok(());
    }
    let clean_title = title.trim();
    let chapter_label = if clean_title.is_empty() {
        trimmed_url
    } else {
        clean_title
    };
    state
        .db
        .save_history(manga_id, trimmed_url, chapter_label, 0.0, 0)
        .await?;
    if !clean_title.is_empty()
        && let Ok(parsed) = Url::parse(trimmed_url)
    {
        let host = parsed.host_str().unwrap_or_default();
        if !clean_title.eq_ignore_ascii_case(host) {
            let _ = sqlx::query("UPDATE manga SET title = ? WHERE id = ?")
                .bind(clean_title)
                .bind(manga_id)
                .execute(state.db.pool())
                .await;
        }
        crate::services::sources::ensure_source_for_url_manga(state, &parsed, &[]).await;
    }
    Ok(())
}

pub(crate) async fn open_webview_reader(
    app: &AppHandle,
    state: &AppState,
    raw_url: &str,
    manga_id_opt: Option<i64>,
    labels: ReaderWebViewLabels,
) -> Result<WebViewReaderOutcome, AppError> {
    let (manga_id, initial_bookmarked) = if let Some(id) = manga_id_opt {
        if state.db.get_manga_by_id(id).await?.is_some() {
            let b = state.db.is_bookmarked(id).await?;
            (id, b)
        } else {
            ensure_webview_manga_entry(state, raw_url, None).await?
        }
    } else {
        ensure_webview_manga_entry(state, raw_url, None).await?
    };

    let host = host_from_url(raw_url);
    let root = offline_root(&state.data_dir);
    let ua = get_active_clearance(&root, &host).map_or_else(|| UA.to_owned(), |c| c.user_agent);

    let reply = android_webview::open_reader_webview(
        app.clone(),
        raw_url.to_owned(),
        ua,
        manga_id,
        initial_bookmarked,
        labels,
    )
    .await
    .map_err(|message| AppError::Internal { message })?;

    if !reply.final_url.trim().is_empty() {
        let _ =
            record_webview_reader_progress(state, manga_id, &reply.final_url, &reply.final_title)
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
        clear_host_read_mode(state, raw_url);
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
        && !cached_manga.chapters.is_empty()
    {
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
    let webview = AndroidUrlMangaWebView::new(app.clone());
    let fetch_res = fetch_series_info_with_runtime(
        &state.url_manga_client,
        &effective_url,
        &webview,
        &cancel,
        false,
        Some(&root),
    )
    .await;
    let mut info = match fetch_res {
        Ok(v) => v,
        Err(err) => {
            let mut guard = state.active_import_cancel.lock().await;
            if guard
                .as_ref()
                .is_some_and(|tok| tok.is_cancelled() == cancel.is_cancelled())
                && cancel.is_cancelled()
            {
                *guard = None;
            }
            return Err(map_url_manga_err_with_diag(app, &effective_url, err).await);
        }
    };

    let ratings = enrich_external_ratings(&state.url_manga_client, &mut info, &cancel).await;
    let ratings_json = if ratings.iter().any(|r| r.score.is_some() || r.url.is_some()) {
        serde_json::to_string(&ratings).ok()
    } else {
        None
    };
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

    let mut cover_uri: Option<String> = None;
    if let Some((bytes, ext)) = &info.cover_data {
        let cover_name = format!("cover.{ext}");
        let tmp = manga_dir.join(format!("{cover_name}.tmp"));
        let dst = manga_dir.join(&cover_name);
        if std::fs::write(&tmp, bytes).is_ok() && std::fs::rename(&tmp, &dst).is_ok() {
            cover_uri = Some(format!("offline-manga://{manga_dir_name}/{cover_name}"));
        } else {
            let _ = std::fs::remove_file(&tmp);
        }
    }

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
            cover_uri.as_deref(),
            &clean_tags,
            &OfflineMangaDetails {
                alt_titles: &alt_titles,
                description: Some(info.synopsis.as_str()),
                ratings_json: ratings_json.as_deref(),
            },
            &manga_dir_name,
            "none",
            &db_chapters,
        )
        .await?;
    let _ = set_manga_metadata_missing(state, manga_id, info.metadata_missing).await;
    state
        .db
        .refresh_manga_download_status(Some(manga_id))
        .await?;
    purge_orphan_files(state, manga_id).await;

    crate::services::sources::ensure_source_for_url_manga(state, &series_url, &clean_tags).await;

    let manga = library::get_manga(state, manga_id).await?;
    Ok(ImportMangaResult {
        manga,
        start_chapter_url: info.start_chapter_url,
        metadata_missing: info.metadata_missing,
    })
}

pub(crate) async fn refresh_manga_for_updater(
    state: &AppState,
    manga_row: &MangaRow,
    cancel: &CancellationToken,
) -> Result<Vec<ChapterRef>, UrlMangaError> {
    let effective_url =
        crate::services::sources::rewrite_raw_url_if_mirrored(state, &manga_row.url).await;
    let root = offline_root(&state.data_dir);
    let info = fetch_series_info_with_runtime(
        &state.url_manga_client,
        &effective_url,
        &mangacore::url_manga::NoopWebViewBridge,
        cancel,
        false,
        Some(&root),
    )
    .await?;

    let Ok(parsed_url) = Url::parse(&info.url) else {
        return Ok(Vec::new());
    };
    let bare_site = manga_row
        .site
        .strip_prefix("generic:")
        .unwrap_or(&manga_row.site);
    let site_id = SiteId::Generic(normalize_host_key(bare_site));
    let mut fresh = Manga::minimal(parsed_url, site_id, info.series_title, None, Vec::new());
    fresh.chapters = info
        .found_chapters
        .into_iter()
        .filter_map(|c| {
            Url::parse(&c.url).ok().map(|u| {
                let num = c
                    .chapter_num
                    .and_then(|v| v.to_string().parse::<f32>().ok());
                ChapterRef::simple(u, c.display_name, num)
            })
        })
        .collect();

    let discovered = state
        .db
        .record_update_check(manga_row.id, &fresh)
        .await
        .map_err(|e| db_err(&e))?;
    for ch in &discovered {
        let dir = chapter_folder_name(ch.url.as_str());
        let _ = state
            .db
            .set_chapter_local_dir(manga_row.id, ch.url.as_str(), &dir)
            .await;
    }
    let _ = state
        .db
        .refresh_manga_download_status(Some(manga_row.id))
        .await;
    purge_orphan_files(state, manga_row.id).await;
    Ok(discovered)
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
    cache_only: bool,
    request_seq: Option<u64>,
) -> Result<(), AppError> {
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
    validate_url(&parsed, false).map_err(|e| AppError::Internal {
        message: e.to_string(),
    })?;
    check_free_space(app)?;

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
    cache_only: bool,
    request_seq: Option<u64>,
) -> Result<ChapterView, AppError> {
    ensure_chapter(app, state, manga_id, chapter_url, cache_only, request_seq).await?;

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

    let pages = list_offline_chapter_pages(state, &manga_dir, &chapter_dir)?;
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
) -> Result<usize, UrlMangaError> {
    if token.is_cancelled() {
        return Err(UrlMangaError::Cancelled);
    }
    let manga: MangaRow = state
        .db
        .get_manga_by_id(manga_id)
        .await
        .map_err(|e| db_err(&e))?
        .ok_or_else(|| UrlMangaError::Io("manga not found".to_owned()))?;
    let chapter = state
        .db
        .get_chapter_by_url(manga_id, chapter_url)
        .await
        .map_err(|e| db_err(&e))?
        .ok_or_else(|| UrlMangaError::Io("chapter not found".to_owned()))?;
    let manga_dir_name = ensure_manga_local_dir(state, &manga)
        .await
        .map_err(|e| db_err(&e))?;
    let chapter_dir_name = chapter
        .local_dir
        .clone()
        .unwrap_or_else(|| chapter_folder_name(chapter_url));
    if chapter.local_dir.is_none() {
        state
            .db
            .set_chapter_local_dir(manga_id, chapter_url, &chapter_dir_name)
            .await
            .map_err(|e| db_err(&e))?;
    }

    let root = offline_root(&state.data_dir);
    let manga_path = root.join(&manga_dir_name);
    std::fs::create_dir_all(&manga_path).map_err(|e| UrlMangaError::Io(e.to_string()))?;
    let final_dir = manga_path.join(&chapter_dir_name);
    let staging = manga_path.join(format!("{chapter_dir_name}.part-{generation}"));
    let _ = std::fs::remove_dir_all(&staging);

    state
        .db
        .update_chapter_download_state(manga_id, chapter_url, "downloading", 0, None)
        .await
        .map_err(|e| db_err(&e))?;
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
    let webview = AndroidUrlMangaWebView::new(app.clone());
    let app_ev = app.clone();
    let label_ev = label.clone();
    let token_ev = token.clone();
    let res = download_single_chapter(
        &state.url_manga_client,
        &effective_ch_url,
        &staging,
        &root,
        &root,
        &webview,
        None,
        token,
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
    )
    .await;

    match res {
        Ok(_) if !token.is_cancelled() => publish_staging(&staging, &final_dir),
        Ok(_) => {
            let _ = std::fs::remove_dir_all(&staging);
            Err(UrlMangaError::Cancelled)
        }
        Err(e) => {
            let _ = std::fs::remove_dir_all(&staging);
            Err(e)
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
    result: Result<usize, UrlMangaError>,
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
        Err(UrlMangaError::Cancelled) => (LoadOutcome::Cancelled, "pending", 0, None),
        Err(e) => {
            tracing::warn!(url = %chapter_url, error = %e, "chapter fetch failed");
            let mapped = map_url_manga_err_with_diag(app, chapter_url, e).await;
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

pub(crate) async fn cancel_manga_download(state: &AppState, manga_id: i64) -> Result<(), AppError> {
    cancel_chapter_loads(state, manga_id).await;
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
    ensure_chapter(app, state, manga_id, chapter_url, false, None).await?;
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
            if (staging && loading) || referenced.iter().any(|r| *r == name) {
                continue;
            }
            let _ = std::fs::remove_dir_all(&path);
        } else if name == "manga.json" || name == "manga.json.tmp" || name.ends_with(".tmp") {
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
            && let Some(hi) = (bytes[i + 1] as char).to_digit(16)
            && let Some(lo) = (bytes[i + 2] as char).to_digit(16)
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

pub(crate) fn read_offline_image(data_dir: &Path, uri: &str) -> Option<(Vec<u8>, &'static str)> {
    let raw_rest = uri.strip_prefix("offline-manga://")?;
    let rest = decode_percent_utf8(raw_rest);
    if rest.is_empty() || rest.starts_with('/') || rest.contains("..") || rest.contains('\\') {
        return None;
    }
    let root = offline_root(data_dir);
    let root_canon = std::fs::canonicalize(&root).ok()?;
    let target = root.join(&rest);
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

pub(crate) fn list_offline_chapter_pages(
    state: &AppState,
    manga_dir: &str,
    chapter_dir: &str,
) -> Result<Vec<PageImageView>, AppError> {
    let dir = offline_root(&state.data_dir)
        .join(manga_dir)
        .join(chapter_dir);
    let pages = list_chapter_pages(&dir)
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
        .collect();
    Ok(pages)
}
