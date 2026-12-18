//! Per-chapter page download. Chapters are fetched lazily, one at a time, by
//! the app layer; nothing here walks a whole series.

use std::path::Path;

use percent_encoding::percent_decode_str;
use sha2::{Digest, Sha256};

use crate::http::CancellationToken;
use crate::url_manga::meta::{chap_noi_dung, so_chap};
use crate::url_manga::{
    UrlMangaError, WebViewBridge, chon, doc_cache, ghi_cache, ghi_loi, lop_html, lop_lienket,
    lop_raw, lop_web, tai_html, tai_luu,
};

/// Stable directory name for a chapter: independent of list position, so a
/// re-ordered or extended chapter list never orphans downloaded pages.
pub fn ten_thu_muc_chuong(chapter_url: &str) -> String {
    let digest = Sha256::digest(chapter_url.as_bytes());
    let mut name = String::from("c_");
    for b in &digest[..8] {
        name.push_str(&format!("{b:02x}"));
    }
    name
}

/// Final page file names (`001.jpg`, ...) of a chapter directory, sorted.
/// Staging leftovers (`.slot_*`, `*.tmp`) are ignored.
pub fn liet_ke_trang(dir: &Path) -> Vec<String> {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return Vec::new();
    };
    let mut files: Vec<String> = entries
        .flatten()
        .filter_map(|e| {
            let name = e.file_name().to_string_lossy().into_owned();
            if name.starts_with(".slot_") || name.ends_with(".tmp") {
                return None;
            }
            let stem = name.split('.').next()?;
            (stem.len() >= 3 && stem.chars().all(|c| c.is_ascii_digit())).then_some(name)
        })
        .collect();
    files.sort();
    files
}

/// Downloads one chapter into `thu_muc_chap` and returns `(pages, layer)`.
///
/// `thu_muc_chap` must be a fresh staging directory: the caller publishes it
/// (atomic rename) only on `Ok` and deletes it on any error or cancellation,
/// so a half-downloaded chapter is never visible.
#[expect(clippy::too_many_arguments, reason = "mirrors main.rs per-chapter flow")]
pub async fn tai_mot_chuong(
    client: &reqwest::Client,
    chuong_url: &str,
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

    let host = url::Url::parse(chuong_url)
        .ok()
        .and_then(|u| u.host_str().map(str::to_lowercase))
        .unwrap_or_default();
    let lop_cache = doc_cache(cache_path, &host);
    let goc_url =
        url::Url::parse(chuong_url).map_err(|e| UrlMangaError::InvalidUrl(e.to_string()))?;

    let uu_tien = lop_uu_tien.or(lop_cache);
    let html = tai_html(client, chuong_url, chuong_url, cancel).await?;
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
                chuong_url,
                webview,
                client,
                thu_muc_chap,
                cancel,
                Some(&on_image_progress),
                hien,
            )
            .await
            {
                Ok(Some((n, _urls, _dom))) if n >= 3 => {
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
                    ghi_loi(log_path, chuong_url, &e.to_string());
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

        for ds in chon(raw_urls, hien, false) {
            if ds.len() < 3 {
                continue;
            }
            let n = tai_luu(
                client,
                &ds,
                chuong_url,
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

    ghi_loi(log_path, chuong_url, "khong tim thay nhom anh hop le");
    Err(UrlMangaError::NoImages(chuong_url.to_owned()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn chapter_dir_is_stable_and_distinct() {
        let a = ten_thu_muc_chuong("https://a.com/x/1");
        assert_eq!(a, ten_thu_muc_chuong("https://a.com/x/1"), "stable");
        assert_ne!(a, ten_thu_muc_chuong("https://a.com/x/2"), "distinct");
        assert_eq!(a.len(), 18, "c_ + 16 hex");
    }
}
