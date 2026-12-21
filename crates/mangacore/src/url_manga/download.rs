use std::fmt::Write as _;
use std::path::Path;

use percent_encoding::percent_decode_str;
use sha2::{Digest, Sha256};

use crate::http::CancellationToken;
use crate::url_manga::failure::{clear_host_clearance, get_active_clearance, is_reset_error_text};
use crate::url_manga::meta::{chapter_number_from_doc, extract_chapter_number_str};
use crate::url_manga::{
    UA, UrlMangaError, WebViewBridge, append_error_log, download_and_save_pages,
    extract_layer_html, extract_layer_linked, extract_layer_raw, extract_layer_web_with_ua,
    fetch_html, find_next_subpage_url, is_junk_url, is_spa_shell_html, read_layer_cache,
    select_image_groups, strip_tracking_query, write_layer_cache,
};

pub fn chapter_folder_name(chapter_url: &str) -> String {
    let digest = Sha256::digest(chapter_url.as_bytes());
    let mut name = String::from("c_");
    for b in &digest[..8] {
        let _ = write!(name, "{b:02x}");
    }
    name
}

pub fn list_chapter_pages(dir: &Path) -> Vec<String> {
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

#[expect(
    clippy::too_many_arguments,
    clippy::too_many_lines,
    reason = "mirrors main.rs per-chapter flow with resilient multi-layer fallback"
)]
pub async fn download_single_chapter(
    client: &reqwest::Client,
    target_chapter_url: &str,
    chapter_staging_dir: &Path,
    cache_path: &Path,
    log_path: &Path,
    webview: &dyn WebViewBridge,
    preferred_layer: Option<usize>,
    cancel: &CancellationToken,
    on_image_progress: impl Fn(usize, usize) + Send + Sync,
) -> Result<(usize, usize), UrlMangaError> {
    if cancel.is_cancelled() {
        return Err(UrlMangaError::Cancelled);
    }

    let mut parsed_url = url::Url::parse(target_chapter_url)
        .map_err(|e| UrlMangaError::InvalidUrl(e.to_string()))?;
    parsed_url.set_fragment(None);
    strip_tracking_query(&mut parsed_url);
    let clean_url = parsed_url.as_str();
    let host = parsed_url
        .host_str()
        .map(str::to_lowercase)
        .unwrap_or_default();
    let cached_layer = read_layer_cache(cache_path, &host);

    let active_clearance = (!host.is_empty())
        .then(|| get_active_clearance(cache_path, &host))
        .flatten();
    let effective_ua = active_clearance
        .as_ref()
        .map_or(UA, |c| c.user_agent.as_str());

    let initial_layer = if active_clearance.is_some() && webview.available() {
        Some(3)
    } else {
        preferred_layer.or(cached_layer)
    };
    let mut html_fetch_err: Option<UrlMangaError> = None;
    let html_opt = if active_clearance.is_some() && webview.available() {
        None
    } else {
        match fetch_html(client, clean_url, clean_url, cancel).await {
            Ok(h) => Some(h),
            Err(
                e @ (UrlMangaError::Cancelled
                | UrlMangaError::LoginRequired(_)
                | UrlMangaError::PaidContent(_)
                | UrlMangaError::ProtectedContent(_)
                | UrlMangaError::Challenge { .. }
                | UrlMangaError::CanvasProtected { .. }
                | UrlMangaError::InvalidUrl(_)),
            ) => return Err(e),
            Err(e) => {
                if let UrlMangaError::Network(ref msg) = e
                    && is_reset_error_text(msg)
                {
                    return Err(e);
                }
                html_fetch_err = Some(e);
                None
            }
        }
    };
    let current_chapter_num = html_opt
        .as_deref()
        .and_then(|html| chapter_number_from_doc(&scraper::Html::parse_document(html)))
        .or_else(|| {
            extract_chapter_number_str(&percent_decode_str(parsed_url.path()).decode_utf8_lossy())
        });

    let is_spa = html_opt.as_deref().is_some_and(is_spa_shell_html);
    let mut layer_order: Vec<usize> = Vec::new();
    if active_clearance.is_some() && webview.available() {
        layer_order.push(3);
    } else if is_spa && webview.available() {
        layer_order.push(0);
        layer_order.push(3);
    } else {
        if let Some(u) = initial_layer
            && u < 4
        {
            layer_order.push(u);
        }
        for l in 0..4usize {
            if !layer_order.contains(&l) {
                layer_order.push(l);
            }
        }
    }

    std::fs::create_dir_all(chapter_staging_dir).map_err(|e| UrlMangaError::Io(e.to_string()))?;

    let mut last_layer_err: Option<UrlMangaError> = None;
    for layer_idx in layer_order {
        if cancel.is_cancelled() {
            return Err(UrlMangaError::Cancelled);
        }

        if layer_idx == 3 {
            match extract_layer_web_with_ua(
                clean_url,
                webview,
                client,
                chapter_staging_dir,
                cancel,
                Some(&on_image_progress),
                current_chapter_num,
                effective_ua,
            )
            .await
            {
                Ok(Some((n, _urls, _dom))) if n >= 1 => {
                    if !host.is_empty() && cached_layer != Some(3) {
                        write_layer_cache(cache_path, &host, 3);
                    }
                    return Ok((n, 3));
                }
                Ok(_) => {}
                Err(e @ UrlMangaError::Challenge { .. }) => {
                    if active_clearance.is_some() && !host.is_empty() {
                        clear_host_clearance(cache_path, &host);
                    }
                    return Err(e);
                }
                Err(
                    e @ (UrlMangaError::Cancelled
                    | UrlMangaError::LoginRequired(_)
                    | UrlMangaError::PaidContent(_)
                    | UrlMangaError::ProtectedContent(_)
                    | UrlMangaError::CanvasProtected { .. }),
                ) => return Err(e),
                Err(e) => {
                    append_error_log(log_path, clean_url, &e.to_string());
                    last_layer_err = Some(e);
                }
            }
            continue;
        }

        let Some(html) = html_opt.as_deref() else {
            continue;
        };

        let raw_urls = match layer_idx {
            0 => extract_layer_html(html, &parsed_url),
            1 => extract_layer_raw(html, &parsed_url),
            2 => extract_layer_linked(client, html, &parsed_url, cancel).await,
            _ => Vec::new(),
        };

        for mut image_urls in select_image_groups(raw_urls, current_chapter_num, false) {
            if image_urls.len() < 3 {
                continue;
            }
            if let Some(mut next_sub) = find_next_subpage_url(html, &parsed_url) {
                let mut visited_sub = std::collections::HashSet::new();
                visited_sub.insert(parsed_url.as_str().trim_end_matches('/').to_owned());
                let mut seen_img: std::collections::HashSet<String> =
                    image_urls.iter().cloned().collect();
                let mut cur_sub = parsed_url.clone();
                for _ in 0..15 {
                    if cancel.is_cancelled()
                        || !visited_sub.insert(next_sub.trim_end_matches('/').to_owned())
                    {
                        break;
                    }
                    let Ok(parsed_sub) = url::Url::parse(&next_sub) else {
                        break;
                    };
                    let Ok(sub_html) =
                        fetch_html(client, parsed_sub.as_str(), cur_sub.as_str(), cancel).await
                    else {
                        break;
                    };
                    let sub_raw = match layer_idx {
                        0 => extract_layer_html(&sub_html, &parsed_sub),
                        1 => extract_layer_raw(&sub_html, &parsed_sub),
                        2 => extract_layer_linked(client, &sub_html, &parsed_sub, cancel).await,
                        _ => Vec::new(),
                    };
                    let picked = select_image_groups(sub_raw.clone(), current_chapter_num, false)
                        .into_iter()
                        .next()
                        .unwrap_or(sub_raw);
                    let mut added = false;
                    for u in picked {
                        if !is_junk_url(&u, false) && seen_img.insert(u.clone()) {
                            image_urls.push(u);
                            added = true;
                        }
                    }
                    if !added {
                        break;
                    }
                    cur_sub = parsed_sub;
                    let Some(nxt) = find_next_subpage_url(&sub_html, &cur_sub) else {
                        break;
                    };
                    next_sub = nxt;
                }
            }
            match download_and_save_pages(
                client,
                &image_urls,
                clean_url,
                chapter_staging_dir,
                cancel,
                Some(&on_image_progress),
            )
            .await
            {
                Ok(n) if n >= 3 => {
                    if !host.is_empty() && cached_layer != Some(layer_idx) {
                        write_layer_cache(cache_path, &host, layer_idx);
                    }
                    return Ok((n, layer_idx));
                }
                Ok(_) => {}
                Err(UrlMangaError::Cancelled) => return Err(UrlMangaError::Cancelled),
                Err(e) => {
                    append_error_log(log_path, clean_url, &e.to_string());
                    last_layer_err = Some(e);
                }
            }
        }
    }

    if let Some(e) = html_fetch_err
        && !webview.available()
    {
        return Err(e);
    }
    if let Some(e) = last_layer_err {
        append_error_log(log_path, clean_url, &e.to_string());
    } else {
        append_error_log(log_path, clean_url, "no valid image group found");
    }
    Err(UrlMangaError::NoImages(target_chapter_url.to_owned()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn chapter_dir_is_stable_and_distinct() {
        let a = chapter_folder_name("https://a.com/x/1");
        assert_eq!(a, chapter_folder_name("https://a.com/x/1"), "stable");
        assert_ne!(a, chapter_folder_name("https://a.com/x/2"), "distinct");
        assert_eq!(a.len(), 18, "c_ + 16 hex");
    }
}
