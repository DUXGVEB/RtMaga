use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

use mangacore::CancellationToken;
use mangacore::url_manga::download::{
    TrangThaiChuong, doc_manifest, ghi_manifest, tai_full_truyen, tai_mot_chuong, tao_manifest,
};
use mangacore::url_manga::meta::lay_thong_tin_truyen;
use mangacore::url_manga::nguon::bo_sung_nguon;
use mangacore::url_manga::{UrlMangaError, kiem_tra_url, ten_thu_muc};
use serde::Serialize;
use tauri::{AppHandle, Emitter};
use url::Url;

use crate::android_env;
use crate::android_webview::AndroidUrlMangaWebView;
use crate::error::AppError;
use crate::image_proxy::encode_page_token;
use crate::repo::manga::OfflineMangaDetails;
use crate::services::library::{self, MangaView};
use crate::services::reader::PageImageView;
use crate::state::AppState;

const MIN_FREE_SPACE_BYTES: u64 = 150 * 1024 * 1024;
static PROBE_NONCE: AtomicU64 = AtomicU64::new(1);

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
    pub current_chapter_status: Option<TrangThaiChuong>,
    pub images_done: usize,
    pub images_total: usize,
    pub error: Option<String>,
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

#[expect(clippy::too_many_lines, reason = "offline manga import flow")]
pub(crate) async fn import_manga_from_url(
    app: &AppHandle,
    state: &std::sync::Arc<AppState>,
    raw_url: &str,
) -> Result<ImportMangaResult, AppError> {
    check_free_space(app)?;
    let root = offline_root(&state.data_dir);
    let _ = std::fs::create_dir_all(&root);
    let nonce = PROBE_NONCE.fetch_add(1, Ordering::Relaxed);
    let probe_dir = root.join(format!(".probe_{nonce}"));
    let _ = std::fs::create_dir_all(&probe_dir);

    let cancel = CancellationToken::new();
    let webview = AndroidUrlMangaWebView::new(app.clone());
    let res = lay_thong_tin_truyen(
        &state.url_manga_client,
        raw_url,
        &root,
        &probe_dir,
        &webview,
        &cancel,
        false,
    )
    .await;

    let mut info = match res {
        Ok(v) => v,
        Err(e) => {
            let _ = std::fs::remove_dir_all(&probe_dir);
            return Err(map_url_manga_err(e));
        }
    };

    // External sources (MAL, AniList, Kitsu, MangaUpdates): ratings plus tag /
    // description fallback. Best effort: failures leave the scraped data as is.
    let ratings = bo_sung_nguon(&state.url_manga_client, &mut info, &cancel).await;
    let ratings_json = if ratings.iter().any(|r| r.score.is_some() || r.url.is_some()) {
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
    let _ = std::fs::create_dir_all(&manga_dir);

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

    let mut manifest = tao_manifest(
        info.tieu_de.clone(),
        info.tags.clone(),
        info.url.clone(),
        cover_uri.clone(),
        info.chuong,
    );

    if let Ok(Some(existing)) = doc_manifest(&manga_dir) {
        let mut done_map: HashMap<String, (TrangThaiChuong, usize)> = HashMap::new();
        for ch in existing.chuong {
            if ch.trang_thai == TrangThaiChuong::Done {
                done_map.insert(ch.url, (ch.trang_thai, ch.so_anh));
            }
        }
        for ch in &mut manifest.chuong {
            if let Some((st, pages)) = done_map.get(&ch.url) {
                ch.trang_thai = *st;
                ch.so_anh = *pages;
            }
        }
    }

    if let Some(ref pf) = info.prefetched_chapter {
        for ch in &mut manifest.chuong {
            if ch.url == pf.url && ch.trang_thai != TrangThaiChuong::Done {
                let dst = manga_dir.join(&ch.thu_muc);
                let _ = std::fs::create_dir_all(&dst);
                if let Ok(entries) = std::fs::read_dir(&pf.dir) {
                    for entry in entries.flatten() {
                        let name = entry.file_name();
                        let s = name.to_string_lossy();
                        if !s.starts_with(".slot_") && !s.ends_with(".tmp") {
                            let _ = std::fs::rename(entry.path(), dst.join(&name));
                        }
                    }
                }
                ch.trang_thai = TrangThaiChuong::Done;
                ch.so_anh = pf.so_anh;
                ch.loi = None;
                break;
            }
        }
    }
    let _ = std::fs::remove_dir_all(&probe_dir);

    ghi_manifest(&manga_dir, &manifest).map_err(map_url_manga_err)?;

    let db_chapters: Vec<(String, String, Option<f64>, String, String, i64)> = manifest
        .chuong
        .iter()
        .map(|c| {
            let num = c.so_chap.parse::<f64>().ok();
            let status = match c.trang_thai {
                TrangThaiChuong::Done => "done",
                TrangThaiChuong::Failed => "failed",
                TrangThaiChuong::Downloading => "downloading",
                TrangThaiChuong::Pending => "pending",
            };
            let name = c
                .tieu_de
                .clone()
                .filter(|t| !t.is_empty())
                .unwrap_or_else(|| format!("Chapter {}", c.so_chap));
            (
                c.url.clone(),
                name,
                num,
                c.thu_muc.clone(),
                status.to_owned(),
                i64::try_from(c.so_anh).unwrap_or(0),
            )
        })
        .collect();

    let host = series_url.host_str().unwrap_or("web").to_owned();
    let manga_id = state
        .db
        .upsert_offline_manga(
            &info.url,
            &host,
            &manifest.ten,
            cover_uri.as_deref(),
            &manifest.tag,
            &OfflineMangaDetails {
                alt_titles: &alt_titles,
                description: Some(info.mo_ta.as_str()),
                ratings_json: ratings_json.as_deref(),
            },
            &manga_dir_name,
            "downloading",
            &db_chapters,
        )
        .await?;

    spawn_full_download_job(app.clone(), std::sync::Arc::clone(state), manga_id).await;

    let manga = library::get_manga(state, manga_id).await?;
    Ok(ImportMangaResult {
        manga,
        start_chapter_url: info.start_chapter_url,
    })
}

#[expect(clippy::too_many_lines, reason = "background download job")]
pub(crate) async fn spawn_full_download_job(
    app: AppHandle,
    state: std::sync::Arc<AppState>,
    manga_id: i64,
) {
    let token = CancellationToken::new();
    {
        let mut jobs = state.download_jobs.lock().await;
        if let Some(old) = jobs.insert(manga_id, token.clone()) {
            old.cancel();
        }
    }
    android_env::start_download_keep_alive(&app);
    let _ = state
        .db
        .update_manga_download_status(manga_id, "downloading")
        .await;

    tokio::spawn(async move {
        let root = offline_root(&state.data_dir);
        let log_path = root.clone();
        let cache_path = root.clone();

        let Ok(Some(manga_row)) = state.db.get_manga_by_id(manga_id).await else {
            finish_job(&app, &state, manga_id).await;
            return;
        };
        let Some(local_dir) = manga_row.local_dir else {
            finish_job(&app, &state, manga_id).await;
            return;
        };
        let manga_dir = root.join(&local_dir);
        let Ok(Some(mut manifest)) = doc_manifest(&manga_dir) else {
            finish_job(&app, &state, manga_id).await;
            return;
        };

        let webview = AndroidUrlMangaWebView::new(app.clone());
        let db = state.db.clone();
        let app_ev = app.clone();
        let total = manifest.chuong.len();

        let (tx, mut rx) = tokio::sync::mpsc::unbounded_channel::<(
            mangacore::url_manga::download::DownloadProgress,
            String,
            usize,
            usize,
        )>();
        let db_task = tokio::spawn(async move {
            while let Some((p, ch_url, done_cnt, fail_cnt)) = rx.recv().await {
                let st = match p.chapter_status {
                    TrangThaiChuong::Pending => "pending",
                    TrangThaiChuong::Downloading => "downloading",
                    TrangThaiChuong::Done => "done",
                    TrangThaiChuong::Failed => "failed",
                };
                let _ = db
                    .update_chapter_download_state(
                        manga_id,
                        &ch_url,
                        st,
                        i64::try_from(p.images_done).unwrap_or(0),
                        p.error.as_deref(),
                    )
                    .await;
                let _ = app_ev.emit(
                    "manga-download-progress",
                    MangaDownloadProgressEvent {
                        manga_id,
                        status: "downloading".to_owned(),
                        completed_chapters: done_cnt,
                        failed_chapters: fail_cnt,
                        total_chapters: total,
                        current_chapter_index: Some(p.chapter_index),
                        current_chapter_so: Some(p.chapter_so),
                        current_chapter_status: Some(p.chapter_status),
                        images_done: p.images_done,
                        images_total: p.images_total,
                        error: p.error,
                    },
                );
            }
        });

        let urls: Vec<String> = manifest.chuong.iter().map(|c| c.url.clone()).collect();
        let done_counter = std::sync::atomic::AtomicUsize::new(
            manifest
                .chuong
                .iter()
                .filter(|c| c.trang_thai == TrangThaiChuong::Done)
                .count(),
        );
        let fail_counter = std::sync::atomic::AtomicUsize::new(0);

        let res = tai_full_truyen(
            &state.url_manga_client,
            &manga_dir,
            &mut manifest,
            &cache_path,
            &log_path,
            &webview,
            None,
            &token,
            |p| {
                if p.chapter_status == TrangThaiChuong::Done {
                    done_counter.fetch_add(1, Ordering::Relaxed);
                } else if p.chapter_status == TrangThaiChuong::Failed {
                    fail_counter.fetch_add(1, Ordering::Relaxed);
                }
                if let Some(u) = urls.get(p.chapter_index) {
                    let _ = tx.send((
                        p,
                        u.clone(),
                        done_counter.load(Ordering::Relaxed),
                        fail_counter.load(Ordering::Relaxed),
                    ));
                }
            },
        )
        .await;

        drop(tx);
        let _ = db_task.await;

        let done_final = manifest
            .chuong
            .iter()
            .filter(|c| c.trang_thai == TrangThaiChuong::Done)
            .count();
        let failed_final = manifest
            .chuong
            .iter()
            .filter(|c| c.trang_thai == TrangThaiChuong::Failed)
            .count();

        let final_status = match res {
            Ok(()) if failed_final == 0 => "done",
            Ok(()) if done_final > 0 => "partial",
            Err(UrlMangaError::Cancelled) => "cancelled",
            Ok(()) | Err(_) => "failed",
        };
        let err_msg = res.err().map(|e| e.to_string());

        let _ = state
            .db
            .update_manga_download_status(manga_id, final_status)
            .await;
        let _ = app.emit(
            "manga-download-progress",
            MangaDownloadProgressEvent {
                manga_id,
                status: final_status.to_owned(),
                completed_chapters: done_final,
                failed_chapters: failed_final,
                total_chapters: total,
                current_chapter_index: None,
                current_chapter_so: None,
                current_chapter_status: None,
                images_done: 0,
                images_total: 0,
                error: err_msg,
            },
        );
        finish_job(&app, &state, manga_id).await;
    });
}

async fn finish_job(app: &AppHandle, state: &AppState, manga_id: i64) {
    let empty = {
        let mut jobs = state.download_jobs.lock().await;
        jobs.remove(&manga_id);
        jobs.is_empty()
    };
    if empty {
        android_env::stop_download_keep_alive(app);
    }
}

pub(crate) async fn cancel_manga_download(state: &AppState, manga_id: i64) -> Result<(), AppError> {
    {
        let jobs = state.download_jobs.lock().await;
        if let Some(tok) = jobs.get(&manga_id) {
            tok.cancel();
        }
    }
    state
        .db
        .update_manga_download_status(manga_id, "cancelled")
        .await
}

pub(crate) async fn resume_manga_download(
    app: &AppHandle,
    state: &std::sync::Arc<AppState>,
    manga_id: i64,
) -> Result<(), AppError> {
    check_free_space(app)?;
    spawn_full_download_job(app.clone(), std::sync::Arc::clone(state), manga_id).await;
    Ok(())
}

#[expect(clippy::too_many_lines, reason = "single-chapter retry flow")]
pub(crate) async fn retry_chapter_download(
    app: &AppHandle,
    state: &std::sync::Arc<AppState>,
    manga_id: i64,
    chapter_url: &str,
) -> Result<MangaView, AppError> {
    check_free_space(app)?;
    let parsed = Url::parse(chapter_url).map_err(|e| AppError::Internal {
        message: format!("invalid chapter url: {e}"),
    })?;
    kiem_tra_url(&parsed, false).map_err(map_url_manga_err)?;

    let manga = state
        .db
        .get_manga_by_id(manga_id)
        .await?
        .ok_or_else(|| AppError::NotFound {
            message: format!("manga {manga_id} not found"),
        })?;
    let local_dir = manga.local_dir.ok_or_else(|| AppError::Internal {
        message: "manga has no local_dir".to_owned(),
    })?;

    let root = offline_root(&state.data_dir);
    let manga_dir = root.join(&local_dir);
    let mut manifest = doc_manifest(&manga_dir)
        .map_err(map_url_manga_err)?
        .ok_or_else(|| AppError::Internal {
            message: "manga.json not found".to_owned(),
        })?;

    let idx = manifest
        .chuong
        .iter()
        .position(|c| c.url == chapter_url)
        .ok_or_else(|| AppError::Internal {
            message: "chapter not found in manifest".to_owned(),
        })?;

    let chap_dir = manga_dir.join(&manifest.chuong[idx].thu_muc);
    let cancel = CancellationToken::new();
    let webview = AndroidUrlMangaWebView::new(app.clone());
    let _ = state
        .db
        .update_chapter_download_state(manga_id, chapter_url, "downloading", 0, None)
        .await;

    let res = tai_mot_chuong(
        &state.url_manga_client,
        &manifest.chuong[idx],
        &chap_dir,
        &root,
        &root,
        &webview,
        None,
        &cancel,
        |_, _| {},
    )
    .await;

    match res {
        Ok((pages, _)) => {
            manifest.chuong[idx].trang_thai = TrangThaiChuong::Done;
            manifest.chuong[idx].so_anh = pages;
            manifest.chuong[idx].loi = None;
            let _ = ghi_manifest(&manga_dir, &manifest);
            state
                .db
                .update_chapter_download_state(
                    manga_id,
                    chapter_url,
                    "done",
                    i64::try_from(pages).unwrap_or(0),
                    None,
                )
                .await?;
        }
        Err(e) => {
            let msg = e.to_string();
            manifest.chuong[idx].trang_thai = TrangThaiChuong::Failed;
            manifest.chuong[idx].loi = Some(msg.clone());
            let _ = ghi_manifest(&manga_dir, &manifest);
            state
                .db
                .update_chapter_download_state(manga_id, chapter_url, "failed", 0, Some(&msg))
                .await?;
            return Err(map_url_manga_err(e));
        }
    }

    let done_cnt = manifest
        .chuong
        .iter()
        .filter(|c| c.trang_thai == TrangThaiChuong::Done)
        .count();
    let fail_cnt = manifest
        .chuong
        .iter()
        .filter(|c| c.trang_thai == TrangThaiChuong::Failed)
        .count();
    let manga_st = if fail_cnt == 0 && done_cnt == manifest.chuong.len() {
        "done"
    } else if done_cnt > 0 {
        "partial"
    } else {
        "failed"
    };
    let _ = state
        .db
        .update_manga_download_status(manga_id, manga_st)
        .await;
    let _ = app.emit(
        "manga-download-progress",
        MangaDownloadProgressEvent {
            manga_id,
            status: manga_st.to_owned(),
            completed_chapters: done_cnt,
            failed_chapters: fail_cnt,
            total_chapters: manifest.chuong.len(),
            current_chapter_index: None,
            current_chapter_so: None,
            current_chapter_status: None,
            images_done: 0,
            images_total: 0,
            error: None,
        },
    );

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
    let chapters = state.db.list_chapters(manga_id).await?;
    let completed = chapters
        .iter()
        .filter(|c| c.download_status == "done")
        .count();
    let failed = chapters
        .iter()
        .filter(|c| c.download_status == "failed")
        .count();
    Ok(MangaDownloadProgressEvent {
        manga_id,
        status: manga.download_status,
        completed_chapters: completed,
        failed_chapters: failed,
        total_chapters: chapters.len(),
        current_chapter_index: None,
        current_chapter_so: None,
        current_chapter_status: None,
        images_done: 0,
        images_total: 0,
        error: None,
    })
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
    _manga_id: i64,
    manga_dir: &str,
    chapter_dir: &str,
) -> Result<Vec<PageImageView>, AppError> {
    let dir = offline_root(&state.data_dir)
        .join(manga_dir)
        .join(chapter_dir);
    let entries = std::fs::read_dir(&dir).map_err(|e| AppError::Internal {
        message: format!("failed to read offline chapter dir: {e}"),
    })?;

    let mut files: Vec<String> = entries
        .flatten()
        .filter_map(|e| {
            let name = e.file_name().to_string_lossy().into_owned();
            if name.starts_with(".slot_")
                || std::path::Path::new(&name)
                    .extension()
                    .is_some_and(|ext| ext.eq_ignore_ascii_case("tmp"))
            {
                return None;
            }
            let stem = name.split('.').next()?;
            if stem.len() >= 3 && stem.chars().all(|c| c.is_ascii_digit()) {
                Some(name)
            } else {
                None
            }
        })
        .collect();
    files.sort();

    let pages = files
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
