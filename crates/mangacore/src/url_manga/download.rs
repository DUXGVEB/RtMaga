use std::fmt::Write as _;
use std::path::Path;

use percent_encoding::percent_decode_str;
use sha2::{Digest, Sha256};

use crate::engine_tune::{
    CanvasReadPolicy, DomainEngineRule, StoppedEngine, apply_manga_filter_rule,
    build_manga_level_pool, detect_canvas_reading_area, extract_baseline_manga_snapshot,
    split_manga_level_urls,
};
use crate::http::CancellationToken;
use crate::url_manga::failure::{
    clear_host_clearance, get_active_clearance, host_from_url, is_reset_error_text,
};
use crate::url_manga::meta::{chapter_number_from_doc, extract_chapter_number_str};
use crate::url_manga::{
    UA, UrlMangaError, WebViewBridge, append_error_log, check_access_block_without_content,
    download_and_save_with_expansion, extract_layer_html, extract_layer_linked, extract_layer_raw,
    extract_layer_web_with_rule, fetch_html, fetch_html_with_url, find_next_subpage_url,
    is_junk_url, is_spa_shell_html, read_layer_cache, select_image_groups, strip_tracking_query,
    write_layer_cache,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ChapterDownloadOutcome {
    pub saved_pages: usize,
    pub layer: usize,
    pub failed_expansion_images: usize,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub enum LayerPinMode {
    Cascade(Option<usize>),
    PinnedOnly(usize),
}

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
    reason = "preserves existing signature while forwarding to policy-aware chapter downloader"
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
    download_single_chapter_with_policy(
        client,
        target_chapter_url,
        chapter_staging_dir,
        cache_path,
        log_path,
        webview,
        preferred_layer,
        CanvasReadPolicy::AskUser,
        None,
        cancel,
        on_image_progress,
    )
    .await
}

#[expect(
    clippy::too_many_arguments,
    reason = "preserves existing signature while forwarding to report-returning chapter downloader"
)]
pub async fn download_single_chapter_with_policy(
    client: &reqwest::Client,
    target_chapter_url: &str,
    chapter_staging_dir: &Path,
    cache_path: &Path,
    log_path: &Path,
    webview: &dyn WebViewBridge,
    preferred_layer: Option<usize>,
    canvas_policy: CanvasReadPolicy,
    domain_rule: Option<&DomainEngineRule>,
    cancel: &CancellationToken,
    on_image_progress: impl Fn(usize, usize) + Send + Sync,
) -> Result<(usize, usize), UrlMangaError> {
    download_single_chapter_with_report(
        client,
        target_chapter_url,
        chapter_staging_dir,
        cache_path,
        log_path,
        webview,
        preferred_layer,
        canvas_policy,
        domain_rule,
        cancel,
        on_image_progress,
    )
    .await
    .map(|o| (o.saved_pages, o.layer))
}

#[expect(
    clippy::too_many_arguments,
    reason = "preserves existing signature while forwarding to pin-mode-aware chapter downloader"
)]
pub async fn download_single_chapter_with_report(
    client: &reqwest::Client,
    target_chapter_url: &str,
    chapter_staging_dir: &Path,
    cache_path: &Path,
    log_path: &Path,
    webview: &dyn WebViewBridge,
    preferred_layer: Option<usize>,
    canvas_policy: CanvasReadPolicy,
    domain_rule: Option<&DomainEngineRule>,
    cancel: &CancellationToken,
    on_image_progress: impl Fn(usize, usize) + Send + Sync,
) -> Result<ChapterDownloadOutcome, UrlMangaError> {
    download_single_chapter_with_pin_mode(
        client,
        target_chapter_url,
        chapter_staging_dir,
        cache_path,
        log_path,
        webview,
        LayerPinMode::Cascade(preferred_layer),
        canvas_policy,
        domain_rule,
        cancel,
        on_image_progress,
    )
    .await
}

#[expect(
    clippy::too_many_arguments,
    reason = "enforces 27s hard deadline around per-chapter multi-layer extraction"
)]
pub async fn download_single_chapter_with_pin_mode(
    client: &reqwest::Client,
    target_chapter_url: &str,
    chapter_staging_dir: &Path,
    cache_path: &Path,
    log_path: &Path,
    webview: &dyn WebViewBridge,
    pin_mode: LayerPinMode,
    canvas_policy: CanvasReadPolicy,
    domain_rule: Option<&DomainEngineRule>,
    cancel: &CancellationToken,
    on_image_progress: impl Fn(usize, usize) + Send + Sync,
) -> Result<ChapterDownloadOutcome, UrlMangaError> {
    crate::url_manga::run_with_hard_deadline(
        cancel,
        std::time::Duration::from_secs(crate::url_manga::URL_MANGA_HARD_TIMEOUT_SECS),
        "chapter fetch",
        |scoped_cancel| async move {
            download_single_chapter_with_pin_mode_inner(
                client,
                target_chapter_url,
                chapter_staging_dir,
                cache_path,
                log_path,
                webview,
                pin_mode,
                canvas_policy,
                domain_rule,
                &scoped_cancel,
                on_image_progress,
            )
            .await
        },
    )
    .await
}

#[expect(
    clippy::too_many_arguments,
    clippy::too_many_lines,
    reason = "per-chapter multi-layer extraction with strict per-manga layer pinning, domain tuning rules, isolated expansion failure reporting, and non-adapting canvas detection"
)]
async fn download_single_chapter_with_pin_mode_inner(
    client: &reqwest::Client,
    target_chapter_url: &str,
    chapter_staging_dir: &Path,
    cache_path: &Path,
    log_path: &Path,
    webview: &dyn WebViewBridge,
    pin_mode: LayerPinMode,
    canvas_policy: CanvasReadPolicy,
    domain_rule: Option<&DomainEngineRule>,
    cancel: &CancellationToken,
    on_image_progress: impl Fn(usize, usize) + Send + Sync,
) -> Result<ChapterDownloadOutcome, UrlMangaError> {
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

    let pinned_strict = match pin_mode {
        LayerPinMode::PinnedOnly(layer) if layer < 4 => Some(layer),
        _ => None,
    };
    let preferred_layer = match pin_mode {
        LayerPinMode::Cascade(pref) => pref,
        LayerPinMode::PinnedOnly(layer) => Some(layer),
    };

    let rule_layer = domain_rule.and_then(|r| r.stopped_engine.to_url_manga_layer());
    let initial_layer = if active_clearance.is_some() && webview.available() {
        Some(3)
    } else {
        preferred_layer.or(rule_layer).or(cached_layer)
    };
    let skip_static_html =
        (active_clearance.is_some() || pinned_strict == Some(3)) && webview.available();
    let mut html_fetch_err: Option<UrlMangaError> = None;
    let mut fetched_final_url = parsed_url.clone();
    let html_opt = if skip_static_html {
        None
    } else {
        let html_timeout = if webview.available() {
            std::time::Duration::from_secs(6)
        } else {
            std::time::Duration::from_secs(12)
        };
        let html_res = match tokio::time::timeout(
            html_timeout,
            fetch_html_with_url(client, clean_url, clean_url, cancel),
        )
        .await
        {
            Ok(r) => r,
            Err(_) => Err(UrlMangaError::Network(
                "static chapter html timed out".to_owned(),
            )),
        };
        match html_res {
            Ok((h, final_u)) => {
                fetched_final_url = final_u;
                Some(h)
            }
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
                    && !webview.available()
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

    let html_was_reset = matches!(
        &html_fetch_err,
        Some(UrlMangaError::Network(msg)) if is_reset_error_text(msg)
    );
    let is_spa = html_opt.as_deref().is_some_and(is_spa_shell_html);
    let mut layer_order: Vec<usize> = Vec::new();
    if let Some(pinned) = pinned_strict {
        layer_order.push(pinned);
    } else if (active_clearance.is_some() || html_was_reset) && webview.available() {
        layer_order.push(3);
    } else if is_spa && webview.available() {
        layer_order.push(0);
        layer_order.push(3);
    } else {
        if html_opt.is_some()
            && initial_layer == Some(3)
            && rule_layer != Some(3)
            && preferred_layer != Some(3)
        {
            layer_order.push(0);
        }
        if let Some(u) = initial_layer
            && u < 4
            && !layer_order.contains(&u)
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
            match extract_layer_web_with_rule(
                clean_url,
                webview,
                client,
                chapter_staging_dir,
                cancel,
                Some(&on_image_progress),
                current_chapter_num,
                effective_ua,
                canvas_policy,
                domain_rule,
            )
            .await
            {
                Ok(Some((n, _urls, _dom, failed_expansion_images))) if n >= 1 => {
                    if !host.is_empty() && cached_layer != Some(3) {
                        write_layer_cache(cache_path, &host, 3);
                    }
                    return Ok(ChapterDownloadOutcome {
                        saved_pages: n,
                        layer: 3,
                        failed_expansion_images,
                    });
                }
                Ok(_) => {}
                Err(UrlMangaError::Challenge {
                    url,
                    status,
                    markers,
                }) => {
                    if active_clearance.is_some() && !host.is_empty() {
                        clear_host_clearance(cache_path, &host);
                        let redirected_host = host_from_url(&url);
                        if !redirected_host.is_empty() && redirected_host != host {
                            clear_host_clearance(cache_path, &redirected_host);
                        }
                    }
                    return Err(UrlMangaError::Challenge {
                        url,
                        status,
                        markers,
                    });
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

        if matches!(canvas_policy, CanvasReadPolicy::AskUser) && layer_idx == 0 {
            let canvas_info = detect_canvas_reading_area(html, 0, &raw_urls);
            if canvas_info.has_large_canvas {
                let signals = vec![
                    "large_canvas".to_owned(),
                    format!("canvas_count:{}", canvas_info.canvas_count),
                    format!("html_images:{}", canvas_info.html_image_count),
                ];
                return Err(UrlMangaError::CanvasProtected {
                    url: target_chapter_url.to_owned(),
                    signals,
                });
            }
        }

        let mut candidate_groups: Vec<(Vec<String>, Vec<String>)> =
            select_image_groups(raw_urls.clone(), current_chapter_num, false)
                .into_iter()
                .map(|g| (g, Vec::new()))
                .collect();
        if let Some(rule) = domain_rule {
            let stopped = StoppedEngine::from_url_manga_layer(layer_idx);
            let mut origin_imgs = candidate_groups
                .first()
                .map_or_else(|| raw_urls.clone(), |(g, _)| g.clone());
            if let Some(ref filter) = rule.active_filter {
                let base_snap = extract_baseline_manga_snapshot(html, &parsed_url, stopped);
                let filtered =
                    apply_manga_filter_rule(html, &parsed_url, stopped, filter, &base_snap);
                if !filtered.images.is_empty() {
                    origin_imgs = filtered.images;
                }
            }
            if rule.active_level != 0 {
                let pool = build_manga_level_pool(html, &parsed_url, stopped, &origin_imgs);
                let (base_part, exp_part) = split_manga_level_urls(&pool, rule.active_level);
                if !base_part.is_empty() {
                    candidate_groups.insert(0, (base_part, exp_part));
                }
            } else if rule.active_filter.is_some() && !origin_imgs.is_empty() {
                candidate_groups.insert(0, (origin_imgs, Vec::new()));
            }
        }

        let min_required =
            if domain_rule.is_some() || matches!(canvas_policy, CanvasReadPolicy::HtmlCssOnly) {
                1
            } else {
                3
            };

        for (mut image_urls, expansion_urls) in candidate_groups {
            if image_urls.len() < min_required {
                continue;
            }
            if let Some(mut next_sub) = find_next_subpage_url(html, &parsed_url) {
                let mut visited_sub = std::collections::HashSet::new();
                visited_sub.insert(parsed_url.as_str().trim_end_matches('/').to_owned());
                let mut seen_img: std::collections::HashSet<String> =
                    image_urls.iter().cloned().collect();
                let mut cur_sub = parsed_url.clone();
                let sub_started = std::time::Instant::now();
                for _ in 0..10 {
                    if cancel.is_cancelled()
                        || sub_started.elapsed() >= std::time::Duration::from_secs(8)
                        || !visited_sub.insert(next_sub.trim_end_matches('/').to_owned())
                    {
                        break;
                    }
                    let Ok(parsed_sub) = url::Url::parse(&next_sub) else {
                        break;
                    };
                    let Ok(Ok(sub_html)) = tokio::time::timeout(
                        std::time::Duration::from_secs(3),
                        fetch_html(client, parsed_sub.as_str(), cur_sub.as_str(), cancel),
                    )
                    .await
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
            match download_and_save_with_expansion(
                client,
                &image_urls,
                &expansion_urls,
                clean_url,
                chapter_staging_dir,
                cancel,
                Some(&on_image_progress),
                min_required,
            )
            .await
            {
                Ok((n, _, failed_expansion_images)) if n >= min_required => {
                    if !host.is_empty() && cached_layer != Some(layer_idx) {
                        write_layer_cache(cache_path, &host, layer_idx);
                    }
                    return Ok(ChapterDownloadOutcome {
                        saved_pages: n,
                        layer: layer_idx,
                        failed_expansion_images,
                    });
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

    if let Some(html) = html_opt.as_deref()
        && let Some(gate) =
            check_access_block_without_content(&parsed_url, &fetched_final_url, html)
    {
        return Err(gate);
    }
    if let Some(e) = html_fetch_err
        && !webview.available()
    {
        return Err(e);
    }
    if let Some(e) = last_layer_err {
        append_error_log(log_path, clean_url, &e.to_string());
        if let UrlMangaError::Network(ref msg) = e
            && msg.contains("WEBVIEW_UNAVAILABLE")
        {
            return Err(e);
        }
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
