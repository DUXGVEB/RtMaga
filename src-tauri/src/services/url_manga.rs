//! Central data service for URL-imported manga.
//!
//! Importing a series only reads light metadata (title, cover, tags,
//! description, chapter list). Chapter pages are fetched lazily, one chapter
//! at a time, when the reader asks for them:
//!
//! * a chapter already on disk is served from disk (no network);
//! * at most one load per manga is in flight; asking for another chapter
//!   cancels the previous one, so rapid chapter switching only downloads the
//!   last chapter;
//! * pages are downloaded into a staging directory and published with one
//!   atomic rename, so a cancelled/failed chapter never leaves partial data.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Duration;

use mangacore::CancellationToken;
use mangacore::url_manga::download::{liet_ke_trang, tai_mot_chuong, ten_thu_muc_chuong};
use mangacore::url_manga::meta::lay_thong_tin_truyen;
use mangacore::url_manga::nguon::bo_sung_nguon;
use mangacore::url_manga::{TOI_THIEU, UrlMangaError, kiem_tra_url, ten_thu_muc};
use serde::Serialize;
use tauri::{AppHandle, Emitter};
use tokio::sync::watch;
use url::Url;

use crate::android_env;
use crate::android_webview::AndroidUrlMangaWebView;
use crate::error::AppError;
use crate::image_proxy::encode_page_token;
use crate::repo::manga::{ChapterRow, MangaRow, OfflineMangaDetails};
use crate::services::library::{self, MangaView};
use crate::services::reader::PageImageView;
use crate::state::AppState;

const MIN_FREE_SPACE_BYTES: u64 = 150 * 1024 * 1024;
static LOAD_GENERATION: AtomicU64 = AtomicU64::new(1);

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct ImportMangaResult {
    pub manga: MangaView,
    pub start_chapter_url: Option<String>,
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
    pub current_chapter_so: Option<String>,
    /// `pending` | `downloading` | `done` | `failed`.
    pub current_chapter_status: Option<String>,
    pub images_done: usize,
    pub images_total: usize,
    pub error: Option<String>,
}

/// Result published to everyone waiting on one chapter load.
#[derive(Debug, Clone)]
pub(crate) enum LoadOutcome {
    Ready,
    Cancelled,
    Failed(String),
}

/// The single in-flight chapter load of a manga.
#[derive(Debug)]
pub(crate) struct ActiveChapterLoad {
    generation: u64,
    chapter_url: String,
    token: CancellationToken,
    done: watch::Receiver<Option<LoadOutcome>>,
}

pub(crate) fn offline_root(data_dir: &Path) -> PathBuf {
    data_dir.join("offline_manga")
}

pub(crate) fn is_offline_manga_url(url: &str) -> bool {
    url.starts_with("offline-manga://")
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

fn map_url_manga_err(err: UrlMangaError) -> AppError {
    match err {
        UrlMangaError::LoginRequired(u) => AppError::Internal {
            message: format!("LOGIN_REQUIRED: {u}"),
        },
        UrlMangaError::PaidContent(u) => AppError::Internal {
            message: format!("PAID_CONTENT: {u}"),
        },
        UrlMangaError::Cancelled => AppError::Cancelled { code: "CANCELLED" },
        other => AppError::Internal {
            message: other.to_string(),
        },
    }
}

fn db_err(e: &AppError) -> UrlMangaError {
    UrlMangaError::Io(e.to_string())
}

/// Light import: series metadata, cover and chapter list. No page is fetched.
pub(crate) async fn import_manga_from_url(
    app: &AppHandle,
    state: &std::sync::Arc<AppState>,
    raw_url: &str,
) -> Result<ImportMangaResult, AppError> {
    let root = offline_root(&state.data_dir);
    let _ = std::fs::create_dir_all(&root);

    let cancel = CancellationToken::new();
    let webview = AndroidUrlMangaWebView::new(app.clone());
    let mut info =
        lay_thong_tin_truyen(&state.url_manga_client, raw_url, &webview, &cancel, false)
            .await
            .map_err(map_url_manga_err)?;

    // External sources (MAL, AniList, Kitsu, MangaUpdates): ratings plus tag /
    // description fallback. Best effort: failures leave the scraped data as is.
    let ratings = bo_sung_nguon(&state.url_manga_client, &mut info, &cancel).await;
    let ratings_json = if ratings
        .iter()
        .any(|r| r.score.is_some() || r.url.is_some())
    {
        serde_json::to_string(&ratings).ok()
    } else {
        None
    };
    let mut alt_titles: Vec<String> = Vec::new();
    for t in info.ten.iter().chain(&info.ten_khac) {
        if !t.eq_ignore_ascii_case(&info.tieu_de)
            && !alt_titles.iter().any(|x| x.eq_ignore_ascii_case(t))
        {
            alt_titles.push(t.clone());
        }
    }

    let series_url = Url::parse(&info.url).map_err(|e| AppError::Internal {
        message: format!("invalid series url: {e}"),
    })?;
    let manga_dir_name = ten_thu_muc(&series_url);
    let manga_dir = root.join(&manga_dir_name);
    std::fs::create_dir_all(&manga_dir).map_err(|e| AppError::Internal {
        message: format!("cannot create manga dir: {e}"),
    })?;

    let mut cover_uri: Option<String> = None;
    if let Some((bytes, ext)) = &info.bia {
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
        .chuong
        .iter()
        .map(|c| {
            (
                c.url.clone(),
                if c.ten.is_empty() {
                    c.so.map_or_else(|| "Chapter".to_owned(), |n| format!("Chapter {n}"))
                } else {
                    c.ten.clone()
                },
                c.so,
                ten_thu_muc_chuong(&c.url),
                "pending".to_owned(),
                0,
            )
        })
        .collect();

    let host = series_url.host_str().unwrap_or("web").to_owned();
    let manga_id = state
        .db
        .upsert_offline_manga(
            &info.url,
            &host,
            &info.tieu_de,
            cover_uri.as_deref(),
            &info.tags,
            &OfflineMangaDetails {
                alt_titles: &alt_titles,
                description: Some(info.mo_ta.as_str()),
                ratings_json: ratings_json.as_deref(),
            },
            &manga_dir_name,
            "none",
            &db_chapters,
        )
        .await?;
    state.db.refresh_manga_download_status(Some(manga_id)).await?;
    // Chapter rows dropped by a re-import must not leave their pages behind.
    purge_orphan_files(state, manga_id).await;

    let manga = library::get_manga(state, manga_id).await?;
    Ok(ImportMangaResult {
        manga,
        start_chapter_url: info.start_chapter_url,
    })
}

/// Light series fetch used by the background updater (no pages, no WebView,
/// no external rating lookups).
pub(crate) async fn fetch_series_light(
    state: &AppState,
    url: &str,
    cancel: &CancellationToken,
) -> Result<mangacore::url_manga::meta::ThongTinTruyen, UrlMangaError> {
    lay_thong_tin_truyen(
        &state.url_manga_client,
        url,
        &mangacore::url_manga::NoopWebViewBridge,
        cancel,
        false,
    )
    .await
}

/// True when the chapter is `done` in the DB *and* its pages are on disk.
fn chapter_cached(root: &Path, manga_dir: &str, chapter: &ChapterRow) -> bool {
    if chapter.download_status != "done" {
        return false;
    }
    let Some(cdir) = chapter.local_dir.as_deref() else {
        return false;
    };
    let pages = liet_ke_trang(&root.join(manga_dir).join(cdir)).len();
    pages >= TOI_THIEU
        && (chapter.page_count <= 0 || usize::try_from(chapter.page_count) == Ok(pages))
}

/// Makes sure a chapter's pages are on disk, downloading them if needed.
///
/// * cached: returns immediately without touching the network;
/// * `cache_only`: never downloads, returns `CHAPTER_NOT_CACHED` instead;
/// * same chapter already loading: joins that load (idempotent);
/// * different chapter of the same manga loading: that load is cancelled.
pub(crate) async fn ensure_chapter(
    app: &AppHandle,
    state: &std::sync::Arc<AppState>,
    manga_id: i64,
    chapter_url: &str,
    cache_only: bool,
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
    let manga_dir = manga.local_dir.as_deref().ok_or_else(|| AppError::Internal {
        message: "manga has no local_dir".to_owned(),
    })?;

    let root = offline_root(&state.data_dir);
    if chapter_cached(&root, manga_dir, &chapter) {
        return Ok(());
    }
    if chapter.download_status == "done" {
        // DB says done but pages vanished: heal the state, then fall through.
        state
            .db
            .update_chapter_download_state(manga_id, chapter_url, "pending", 0, None)
            .await?;
        state.db.refresh_manga_download_status(Some(manga_id)).await?;
    }
    if cache_only {
        return Err(AppError::Internal {
            message: "CHAPTER_NOT_CACHED".to_owned(),
        });
    }
    let parsed = Url::parse(chapter_url).map_err(|e| AppError::Internal {
        message: format!("invalid chapter url: {e}"),
    })?;
    kiem_tra_url(&parsed, false).map_err(map_url_manga_err)?;
    check_free_space(app)?;

    let mut rx = {
        let mut loads = state.chapter_loads.lock().await;
        match loads.get(&manga_id) {
            Some(active) if active.chapter_url == chapter_url && !active.token.is_cancelled() => {
                active.done.clone()
            }
            previous => {
                if let Some(old) = previous {
                    old.token.cancel();
                }
                let generation = LOAD_GENERATION.fetch_add(1, Ordering::Relaxed);
                let token = CancellationToken::new();
                let (tx, rx) = watch::channel(None);
                loads.insert(
                    manga_id,
                    ActiveChapterLoad {
                        generation,
                        chapter_url: chapter_url.to_owned(),
                        token: token.clone(),
                        done: rx.clone(),
                    },
                );
                tokio::spawn(run_chapter_load(
                    app.clone(),
                    std::sync::Arc::clone(state),
                    manga_id,
                    chapter_url.to_owned(),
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
    let (current_chapter_index, current_chapter_so, current_chapter_status) = match current {
        Some((i, so, st)) => (Some(i), Some(so), Some(st.to_owned())),
        None => (None, None, None),
    };
    MangaDownloadProgressEvent {
        manga_id,
        status: status.to_owned(),
        completed_chapters: counts.0,
        failed_chapters: counts.1,
        total_chapters: counts.2,
        current_chapter_index,
        current_chapter_so,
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

/// Downloads into a staging dir and publishes atomically. Never leaves
/// partial pages in the chapter directory.
async fn download_chapter(
    app: &AppHandle,
    state: &AppState,
    manga_id: i64,
    chapter_url: &str,
    generation: u64,
    token: &CancellationToken,
) -> Result<usize, UrlMangaError> {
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
    let manga_dir_name = manga
        .local_dir
        .ok_or_else(|| UrlMangaError::Io("manga has no local_dir".to_owned()))?;
    let chapter_dir_name = chapter
        .local_dir
        .clone()
        .unwrap_or_else(|| ten_thu_muc_chuong(chapter_url));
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
    let _ = app.emit(
        "manga-download-progress",
        progress_event(
            manga_id,
            "downloading",
            counts(state, manga_id).await,
            Some((index, label.clone(), "downloading")),
            (0, 0),
            None,
        ),
    );

    let webview = AndroidUrlMangaWebView::new(app.clone());
    let app_ev = app.clone();
    let label_ev = label.clone();
    let res = tai_mot_chuong(
        &state.url_manga_client,
        chapter_url,
        &staging,
        &root,
        &root,
        &webview,
        None,
        token,
        move |done, total| {
            let _ = app_ev.emit(
                "manga-download-progress",
                progress_event(
                    manga_id,
                    "downloading",
                    (0, 0, 0),
                    Some((index, label_ev.clone(), "downloading")),
                    (done, total),
                    None,
                ),
            );
        },
    )
    .await;

    match res {
        Ok(_) => publish_staging(&staging, &final_dir),
        Err(e) => {
            let _ = std::fs::remove_dir_all(&staging);
            Err(e)
        }
    }
}

/// Atomic publish: one directory rename. If another load already published a
/// complete chapter, keep it and drop the staging copy.
fn publish_staging(staging: &Path, final_dir: &Path) -> Result<usize, UrlMangaError> {
    let existing = liet_ke_trang(final_dir).len();
    if existing >= TOI_THIEU {
        let _ = std::fs::remove_dir_all(staging);
        return Ok(existing);
    }
    if final_dir.exists() {
        std::fs::remove_dir_all(final_dir).map_err(|e| UrlMangaError::Io(e.to_string()))?;
    }
    if let Err(e) = std::fs::rename(staging, final_dir) {
        let _ = std::fs::remove_dir_all(staging);
        return Err(UrlMangaError::Io(e.to_string()));
    }
    Ok(liet_ke_trang(final_dir).len())
}

async fn finish_load(
    app: &AppHandle,
    state: &AppState,
    manga_id: i64,
    chapter_url: &str,
    generation: u64,
    result: Result<usize, UrlMangaError>,
) -> LoadOutcome {
    // A newer load of the same chapter owns the DB row now; do not clobber it.
    let superseded_same = {
        let loads = state.chapter_loads.lock().await;
        loads
            .get(&manga_id)
            .is_some_and(|a| a.generation != generation && a.chapter_url == chapter_url)
    };

    let (outcome, db_state, pages, error): (LoadOutcome, &str, usize, Option<String>) = match result
    {
        Ok(n) => (LoadOutcome::Ready, "done", n, None),
        Err(UrlMangaError::Cancelled) => (LoadOutcome::Cancelled, "pending", 0, None),
        Err(e) => {
            let msg = match map_url_manga_err(e) {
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

    let idle = {
        let mut loads = state.chapter_loads.lock().await;
        if loads.get(&manga_id).is_some_and(|a| a.generation == generation) {
            loads.remove(&manga_id);
        }
        loads.is_empty()
    };
    if idle {
        android_env::stop_download_keep_alive(app);
    }
    outcome
}

/// Cancels the manga's in-flight chapter load (if any) and waits until its
/// staging data is gone, so callers can safely delete the manga directory.
pub(crate) async fn cancel_chapter_loads(state: &AppState, manga_id: i64) {
    let waiter = {
        let loads = state.chapter_loads.lock().await;
        loads.get(&manga_id).map(|a| {
            a.token.cancel();
            a.done.clone()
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
    state: &AppState,
    manga_id: i64,
) -> Result<(), AppError> {
    cancel_chapter_loads(state, manga_id).await;
    Ok(())
}

/// Re-downloads one chapter (failed or never loaded) and returns the manga.
pub(crate) async fn retry_chapter_download(
    app: &AppHandle,
    state: &std::sync::Arc<AppState>,
    manga_id: i64,
    chapter_url: &str,
) -> Result<MangaView, AppError> {
    ensure_chapter(app, state, manga_id, chapter_url, false).await?;
    library::get_manga(state, manga_id).await
}

pub(crate) async fn get_download_status(
    state: &AppState,
    manga_id: i64,
) -> Result<MangaDownloadProgressEvent, AppError> {
    let manga = state
        .db
        .get_manga_by_id(manga_id)
        .await?
        .ok_or_else(|| AppError::NotFound {
            message: format!("manga {manga_id} not found"),
        })?;
    Ok(progress_event(
        manga_id,
        &manga.download_status,
        counts(state, manga_id).await,
        None,
        (0, 0),
        None,
    ))
}

/// Removes every file under a manga directory that no chapter row references:
/// leftovers of pruned chapters, dead staging dirs and the legacy `manga.json`.
pub(crate) async fn purge_orphan_files(state: &AppState, manga_id: i64) {
    let Ok(Some(manga)) = state.db.get_manga_by_id(manga_id).await else {
        return;
    };
    let Some(dir) = manga.local_dir else { return };
    let Ok(referenced) = state.db.list_chapter_local_dirs(manga_id).await else {
        return;
    };
    let loading = state.chapter_loads.lock().await.contains_key(&manga_id);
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

/// Startup hygiene: loads killed mid-way hold no data, statuses are
/// recomputed, and directories/files no DB row owns are deleted.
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

pub(crate) fn read_offline_image(data_dir: &Path, uri: &str) -> Option<(Vec<u8>, &'static str)> {
    let rest = uri.strip_prefix("offline-manga://")?;
    if rest.is_empty() || rest.starts_with('/') || rest.contains("..") || rest.contains('\\') {
        return None;
    }
    let root = offline_root(data_dir);
    let root_canon = std::fs::canonicalize(&root).ok()?;
    let target = root.join(rest);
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
    let pages = liet_ke_trang(&dir)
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
