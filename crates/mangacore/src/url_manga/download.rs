#![expect(
    clippy::too_many_arguments,
    clippy::too_many_lines,
    clippy::exhaustive_enums,
    clippy::redundant_clone,
    clippy::map_unwrap_or,
    reason = "url_manga download pipeline"
)]

use std::path::Path;

use percent_encoding::percent_decode_str;
use serde::{Deserialize, Serialize};

use crate::http::CancellationToken;
use crate::url_manga::meta::{ChuongTaiSan, ChuongTimDuoc, chap_noi_dung, so_chap};
use crate::url_manga::{
    UrlMangaError, WebViewBridge, chon, doc_cache, ghi_cache, ghi_loi, lop_html, lop_lienket,
    lop_raw, lop_web, tai_html, tai_luu,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TrangThaiChuong {
    Pending,
    Downloading,
    Done,
    Failed,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ChuongManifest {
    pub so_chap: String,
    pub tieu_de: Option<String>,
    pub url: String,
    pub thu_muc: String,
    pub trang_thai: TrangThaiChuong,
    pub so_anh: usize,
    pub loi: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MangaManifest {
    pub ten: String,
    pub tag: Vec<String>,
    pub url_goc: String,
    pub bia: Option<String>,
    pub chuong: Vec<ChuongManifest>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DownloadProgress {
    pub chapter_index: usize,
    pub total_chapters: usize,
    pub chapter_so: String,
    pub chapter_status: TrangThaiChuong,
    pub images_done: usize,
    pub images_total: usize,
    pub error: Option<String>,
}

pub fn ghi_manifest(thu_muc_truyen: &Path, manifest: &MangaManifest) -> Result<(), UrlMangaError> {
    std::fs::create_dir_all(thu_muc_truyen).map_err(|e| UrlMangaError::Io(e.to_string()))?;
    let path = thu_muc_truyen.join("manga.json");
    let tmp = thu_muc_truyen.join("manga.json.tmp");
    let data = serde_json::to_vec_pretty(manifest).map_err(|e| UrlMangaError::Io(e.to_string()))?;
    std::fs::write(&tmp, data).map_err(|e| UrlMangaError::Io(e.to_string()))?;
    std::fs::rename(&tmp, &path).map_err(|e| UrlMangaError::Io(e.to_string()))?;
    Ok(())
}

pub fn doc_manifest(thu_muc_truyen: &Path) -> Result<Option<MangaManifest>, UrlMangaError> {
    let path = thu_muc_truyen.join("manga.json");
    if !path.exists() {
        return Ok(None);
    }
    let data = std::fs::read(&path).map_err(|e| UrlMangaError::Io(e.to_string()))?;
    let m: MangaManifest =
        serde_json::from_slice(&data).map_err(|e| UrlMangaError::Io(e.to_string()))?;
    Ok(Some(m))
}

fn count_existing_pages(dir: &Path) -> usize {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return 0;
    };
    entries
        .flatten()
        .filter(|e| {
            let name = e.file_name().to_string_lossy().into_owned();
            !name.starts_with(".slot_")
                && !name.ends_with(".tmp")
                && name
                    .split('.')
                    .next()
                    .is_some_and(|stem| stem.len() >= 3 && stem.chars().all(|c| c.is_ascii_digit()))
        })
        .count()
}

pub async fn tai_mot_chuong(
    client: &reqwest::Client,
    chuong: &ChuongManifest,
    thu_muc_chap: &Path,
    cache_path: &Path,
    log_path: &Path,
    webview: &dyn WebViewBridge,
    lop_uu_tien: Option<usize>,
    cancel: &CancellationToken,
    on_image_progress: impl Fn(usize, usize) + Send + Sync,
) -> Result<(usize, usize), UrlMangaError> {
    if cancel.is_cancelled() {
        return Err(UrlMangaError::Cancelled);
    }

    let host = url::Url::parse(&chuong.url)
        .ok()
        .and_then(|u| u.host_str().map(str::to_lowercase))
        .unwrap_or_default();

    let lop_cache = doc_cache(cache_path, &host);

    let existing = count_existing_pages(thu_muc_chap);
    if existing >= 3 {
        on_image_progress(existing, existing);
        return Ok((existing, lop_cache.unwrap_or(0)));
    }

    let goc_url =
        url::Url::parse(&chuong.url).map_err(|e| UrlMangaError::InvalidUrl(e.to_string()))?;

    let uu_tien = lop_uu_tien.or(lop_cache);
    let html = tai_html(client, &chuong.url, &chuong.url, cancel).await?;
    let hien = {
        let d = scraper::Html::parse_document(&html);
        chap_noi_dung(&d)
            .or_else(|| so_chap(&percent_decode_str(goc_url.path()).decode_utf8_lossy()))
    };

    let mut thu_tu: Vec<usize> = Vec::new();
    if let Some(u) = uu_tien
        && u < 4
    {
        thu_tu.push(u);
    }
    for l in 0..4usize {
        if !thu_tu.contains(&l) {
            thu_tu.push(l);
        }
    }

    std::fs::create_dir_all(thu_muc_chap).map_err(|e| UrlMangaError::Io(e.to_string()))?;

    for lop in thu_tu {
        if cancel.is_cancelled() {
            return Err(UrlMangaError::Cancelled);
        }

        if lop == 3 {
            match lop_web(
                &chuong.url,
                webview,
                client,
                thu_muc_chap,
                cancel,
                Some(&on_image_progress),
                hien,
            )
            .await
            {
                Ok(Some((n, _urls, _reason))) if n >= 3 => {
                    if !host.is_empty() && lop_cache != Some(3) {
                        ghi_cache(cache_path, &host, 3);
                    }
                    return Ok((n, 3));
                }
                Ok(_) => {}
                Err(UrlMangaError::Cancelled) => return Err(UrlMangaError::Cancelled),
                Err(e @ (UrlMangaError::LoginRequired(_) | UrlMangaError::PaidContent(_))) => {
                    return Err(e);
                }
                Err(e) => {
                    ghi_loi(log_path, &chuong.url, &e.to_string());
                }
            }
            continue;
        }

        let raw_urls = match lop {
            0 => lop_html(&html, &goc_url),
            1 => lop_raw(&html, &goc_url),
            2 => lop_lienket(client, &html, &goc_url, cancel).await,
            _ => Vec::new(),
        };

        let nhom = chon(raw_urls, hien, false);
        for ds in nhom {
            if ds.len() < 3 {
                continue;
            }
            let n = tai_luu(
                client,
                &ds,
                &chuong.url,
                thu_muc_chap,
                cancel,
                Some(&on_image_progress),
            )
            .await?;
            if n >= 3 {
                if !host.is_empty() && lop_cache != Some(lop) {
                    ghi_cache(cache_path, &host, lop);
                }
                return Ok((n, lop));
            }
        }
    }

    ghi_loi(log_path, &chuong.url, "khong tim thay nhom anh hop le");
    Err(UrlMangaError::NoImages(chuong.url.clone()))
}

pub async fn tai_full_truyen(
    client: &reqwest::Client,
    thu_muc_truyen: &Path,
    manifest: &mut MangaManifest,
    cache_path: &Path,
    log_path: &Path,
    webview: &dyn WebViewBridge,
    prefetched: Option<&ChuongTaiSan>,
    cancel: &CancellationToken,
    on_progress: impl Fn(DownloadProgress) + Send + Sync,
) -> Result<(), UrlMangaError> {
    if let Some(pf) = prefetched {
        for ch in &mut manifest.chuong {
            if ch.url == pf.url && ch.trang_thai != TrangThaiChuong::Done {
                let dst = thu_muc_truyen.join(&ch.thu_muc);
                if count_existing_pages(&pf.dir) >= 3 {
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
                    let _ = ghi_manifest(thu_muc_truyen, manifest);
                }
                break;
            }
        }
    }

    let mut lop_truoc: Option<usize> = None;
    let total = manifest.chuong.len();

    for idx in 0..total {
        if cancel.is_cancelled() {
            return Err(UrlMangaError::Cancelled);
        }

        if manifest.chuong[idx].trang_thai == TrangThaiChuong::Done {
            on_progress(DownloadProgress {
                chapter_index: idx,
                total_chapters: total,
                chapter_so: manifest.chuong[idx].so_chap.clone(),
                chapter_status: TrangThaiChuong::Done,
                images_done: manifest.chuong[idx].so_anh,
                images_total: manifest.chuong[idx].so_anh,
                error: None,
            });
            continue;
        }

        manifest.chuong[idx].trang_thai = TrangThaiChuong::Downloading;
        manifest.chuong[idx].loi = None;
        ghi_manifest(thu_muc_truyen, manifest)?;

        let chap_dir = thu_muc_truyen.join(&manifest.chuong[idx].thu_muc);
        let so_chap = manifest.chuong[idx].so_chap.clone();

        let kq = tai_mot_chuong(
            client,
            &manifest.chuong[idx],
            &chap_dir,
            cache_path,
            log_path,
            webview,
            lop_truoc,
            cancel,
            |done, tot| {
                on_progress(DownloadProgress {
                    chapter_index: idx,
                    total_chapters: total,
                    chapter_so: so_chap.clone(),
                    chapter_status: TrangThaiChuong::Downloading,
                    images_done: done,
                    images_total: tot,
                    error: None,
                });
            },
        )
        .await;

        match kq {
            Ok((so_anh, lop)) => {
                lop_truoc = Some(lop);
                manifest.chuong[idx].trang_thai = TrangThaiChuong::Done;
                manifest.chuong[idx].so_anh = so_anh;
                manifest.chuong[idx].loi = None;
                ghi_manifest(thu_muc_truyen, manifest)?;
                on_progress(DownloadProgress {
                    chapter_index: idx,
                    total_chapters: total,
                    chapter_so: manifest.chuong[idx].so_chap.clone(),
                    chapter_status: TrangThaiChuong::Done,
                    images_done: so_anh,
                    images_total: so_anh,
                    error: None,
                });
            }
            Err(UrlMangaError::Cancelled) => {
                manifest.chuong[idx].trang_thai = TrangThaiChuong::Pending;
                ghi_manifest(thu_muc_truyen, manifest)?;
                return Err(UrlMangaError::Cancelled);
            }
            Err(e @ (UrlMangaError::LoginRequired(_) | UrlMangaError::PaidContent(_))) => {
                let msg = e.to_string();
                manifest.chuong[idx].trang_thai = TrangThaiChuong::Failed;
                manifest.chuong[idx].loi = Some(msg.clone());
                let _ = ghi_manifest(thu_muc_truyen, manifest);
                return Err(e);
            }
            Err(e) => {
                let msg = e.to_string();
                manifest.chuong[idx].trang_thai = TrangThaiChuong::Failed;
                manifest.chuong[idx].loi = Some(msg.clone());
                ghi_manifest(thu_muc_truyen, manifest)?;
                on_progress(DownloadProgress {
                    chapter_index: idx,
                    total_chapters: total,
                    chapter_so: manifest.chuong[idx].so_chap.clone(),
                    chapter_status: TrangThaiChuong::Failed,
                    images_done: 0,
                    images_total: 0,
                    error: Some(msg),
                });
            }
        }
    }

    Ok(())
}

pub fn tao_manifest(
    ten: String,
    tag: Vec<String>,
    url_goc: String,
    bia: Option<String>,
    chuong: Vec<ChuongTimDuoc>,
) -> MangaManifest {
    let items = chuong
        .into_iter()
        .enumerate()
        .map(|(i, c)| {
            let so =
                c.so.map(|n| n.to_string())
                    .unwrap_or_else(|| (i + 1).to_string());
            let clean: String = so
                .chars()
                .map(|ch| {
                    if ch.is_ascii_alphanumeric() || ch == '.' || ch == '-' {
                        ch
                    } else {
                        '_'
                    }
                })
                .collect();
            ChuongManifest {
                thu_muc: format!("{:04}_{}", i + 1, clean),
                so_chap: so,
                tieu_de: Some(c.ten),
                url: c.url,
                trang_thai: TrangThaiChuong::Pending,
                so_anh: 0,
                loi: None,
            }
        })
        .collect();
    MangaManifest {
        ten,
        tag,
        url_goc,
        bia,
        chuong: items,
    }
}
