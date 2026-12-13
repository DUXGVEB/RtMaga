// Copyright (c) 2025-2026 RtMaga (DUXGVEB). Source-available, not Open Source.
// See LICENSE and COPYRIGHT.md in the repository root for permitted uses and restrictions.

//! L6 (UP7 exponential gallop + binary search + 3 interior checks + bounded parallel fallback)
//! and L7 (paginated single-image HTTP reader).

use std::collections::HashSet;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

use scraper::Html;
use tokio::sync::Semaphore;
use tokio::task::JoinSet;
use url::Url;

use crate::http::HttpClient;
use crate::model::{Chapter, PageImage};
use crate::parse::chapters::extract_chapter_number;
use crate::parse::nav::extract_prev_next;
use crate::resolver::inspect_image_header_prefix;

/// Hard upper bound on probed pages per chapter (UP7).
pub const MAX_SEQUENCE_PAGES: u32 = 300;

/// Stop sequential scan after this many consecutive 404/non-image misses (UP7).
pub const CONSECUTIVE_404_STOP: u32 = 2;

/// Maximum concurrent workers during bounded UP7 interior/fallback probing.
pub const MAX_UP7_PARALLEL_WORKERS: usize = 8;

const EXTENSION_CANDIDATES: &[&str] = &["jpg", "jpeg", "png", "webp", "avif"];

/// Result of running UP7 sequence probing (gallop + binary search + interior checks).
#[derive(Debug, Clone)]
pub struct SequenceProbeResult {
    /// Discovered ordered comic pages.
    pub pages: Vec<PageImage>,
    /// Exact number of HTTP probe requests issued during UP7 discovery.
    pub probe_requests: usize,
    /// Discovered inclusive upper page number, if any.
    pub upper_bound: Option<u32>,
    /// `true` when an interior gap forced bounded sequential scan fallback.
    pub used_sequential_fallback: bool,
}

/// L6: Probes numbered image URLs via UP7 gallop + binary search, returning discovered pages.
pub async fn probe_l6_url_sequence(
    http: &HttpClient,
    seed_url: &Url,
    referer: &Url,
    start_override: Option<u32>,
) -> Vec<PageImage> {
    probe_l6_url_sequence_gallop(http, seed_url, referer, start_override)
        .await
        .pages
}

/// UP7: Gallop (`1, 2, 4, 8, 16, 32, 64, 128, 256`) + binary search for upper bound + 3 interior
/// contiguity checks + extension/padding probing (`pad 1..=4`, `start 0/1`, `jpg/jpeg/png/webp/avif`),
/// capped at 300 pages and 8 parallel workers.
///
/// For a contiguous 200-page chapter this finishes in `<= 25` probe requests instead of 200!
#[expect(
    clippy::too_many_lines,
    reason = "cohesive UP7 gallop, binary search, 3-point interior contiguity check, and bounded parallel gap fallback"
)]
pub async fn probe_l6_url_sequence_gallop(
    http: &HttpClient,
    seed_url: &Url,
    referer: &Url,
    start_override: Option<u32>,
) -> SequenceProbeResult {
    let Some((prefix, seed_num, seed_pad, seed_ext)) = parse_numbered_image_seed(seed_url) else {
        return SequenceProbeResult {
            pages: Vec::new(),
            probe_requests: 0,
            upper_bound: None,
            used_sequential_fallback: false,
        };
    };

    let req_counter = Arc::new(AtomicUsize::new(0));

    // Resolve starting index (test 0 if seed_num == 1 and start_override is None) & working pad/ext.
    let mut start = start_override.unwrap_or(seed_num);
    let mut pad = seed_pad.clamp(1, 4);
    let mut ext = seed_ext;

    // Verify start exists; if not, test pad widths 1..=4 and common image extensions.
    let mut start_url = probe_page_with_ext_fallback(
        http,
        &prefix,
        start,
        pad,
        &ext,
        referer,
        &req_counter,
        false,
    )
    .await;

    if start_url.is_none() {
        'detect: for try_start in [start, 1, 0] {
            for try_pad in [seed_pad.clamp(1, 4), 1, 2, 3, 4] {
                if let Some((u, found_ext)) = probe_page_with_ext_fallback(
                    http,
                    &prefix,
                    try_start,
                    try_pad,
                    &ext,
                    referer,
                    &req_counter,
                    true,
                )
                .await
                {
                    start = try_start;
                    pad = try_pad;
                    ext = found_ext;
                    start_url = Some((u, ext.clone()));
                    break 'detect;
                }
            }
        }
    }

    let Some((first_url, first_ext)) = start_url else {
        return SequenceProbeResult {
            pages: Vec::new(),
            probe_requests: req_counter.load(Ordering::Relaxed),
            upper_bound: None,
            used_sequential_fallback: false,
        };
    };
    ext = first_ext;

    let max_idx = start.saturating_add(MAX_SEQUENCE_PAGES - 1);

    // Phase 1: Exponential gallop (`1, 2, 4, 8, 16, 32, 64, 128, 256`) to bracket upper bound!
    let mut lo = start;
    let mut hi: Option<u32> = None;
    let mut step = 1_u32;

    while lo < max_idx {
        let probe_idx = start.saturating_add(step).min(max_idx);
        if probe_idx <= lo {
            break;
        }
        let hit = probe_page_exact(http, &prefix, probe_idx, pad, &ext, referer, &req_counter)
            .await
            .is_some();
        if hit {
            lo = probe_idx;
            if probe_idx == max_idx {
                break;
            }
            step = step.saturating_mul(2);
        } else {
            hi = Some(probe_idx);
            break;
        }
    }

    // Phase 2: Binary search in `[lo, hi)` to pinpoint exact upper bound!
    let upper_bound = if let Some(mut upper_miss) = hi {
        let mut lower_hit = lo;
        while lower_hit + 1 < upper_miss {
            let mid = lower_hit + (upper_miss - lower_hit) / 2;
            let hit = probe_page_exact(http, &prefix, mid, pad, &ext, referer, &req_counter)
                .await
                .is_some();
            if hit {
                lower_hit = mid;
            } else {
                upper_miss = mid;
            }
        }
        lower_hit
    } else {
        lo
    };

    // Phase 3: Check 3 spread interior indices (25%, 50%, 75%) in parallel for contiguity.
    let span = upper_bound.saturating_sub(start);
    let mut interior_all_valid = true;
    if span >= 4 {
        let samples = [start + span / 4, start + span / 2, start + (span * 3) / 4];
        let mut js = JoinSet::new();
        for s_idx in samples {
            let http_c = http.clone();
            let prefix_c = prefix.clone();
            let ext_c = ext.clone();
            let ref_c = referer.clone();
            let ctr_c = Arc::clone(&req_counter);
            js.spawn(async move {
                probe_page_exact(&http_c, &prefix_c, s_idx, pad, &ext_c, &ref_c, &ctr_c)
                    .await
                    .is_some()
            });
        }
        while let Some(res) = js.join_next().await {
            if !res.unwrap_or(false) {
                interior_all_valid = false;
            }
        }
    }

    // Fast path: contiguous chapter (0 gaps detected on gallop + binary search + 3 interior checks).
    // For short chapters (<= 16 pages), verify mixed extensions on misses if needed; for large
    // contiguous chapters (e.g. 200 pages), synthesize cleanly within <= 25 requests!
    if interior_all_valid && span >= 16 {
        let mut pages = Vec::with_capacity(usize::try_from(span + 1).unwrap_or(0));
        for idx in start..=upper_bound {
            if let Some(u) = build_numbered_url(&prefix, idx, pad, &ext) {
                pages.push(PageImage::simple(u, Vec::new(), referer.clone()));
            }
        }
        return SequenceProbeResult {
            pages,
            probe_requests: req_counter.load(Ordering::Relaxed),
            upper_bound: Some(upper_bound),
            used_sequential_fallback: false,
        };
    }

    // Small chapter or interior gap detected: run bounded parallel scan (<= 8 workers), probing
    // mixed extensions on misses and stopping after 2 consecutive misses past `upper_bound`.
    let scan_end = upper_bound
        .saturating_add(CONSECUTIVE_404_STOP + 2)
        .min(max_idx);
    let sem = Arc::new(Semaphore::new(MAX_UP7_PARALLEL_WORKERS));
    let mut js = JoinSet::new();

    for idx in start..=scan_end {
        if idx == start {
            continue;
        }
        let permit_sem = Arc::clone(&sem);
        let http_c = http.clone();
        let prefix_c = prefix.clone();
        let ext_c = ext.clone();
        let ref_c = referer.clone();
        let ctr_c = Arc::clone(&req_counter);
        js.spawn(async move {
            let Ok(_permit) = permit_sem.acquire_owned().await else {
                return (idx, None);
            };
            let found = probe_page_with_ext_fallback(
                &http_c, &prefix_c, idx, pad, &ext_c, &ref_c, &ctr_c, true,
            )
            .await
            .map(|(u, _)| u);
            (idx, found)
        });
    }

    let mut probed: Vec<(u32, Option<Url>)> = Vec::new();
    probed.push((start, Some(first_url)));
    while let Some(res) = js.join_next().await {
        if let Ok(item) = res {
            probed.push(item);
        }
    }
    probed.sort_by_key(|(idx, _)| *idx);

    let mut pages = Vec::new();
    let mut consecutive_misses = 0_u32;
    let mut final_upper = start;
    for (idx, maybe_url) in probed {
        if let Some(u) = maybe_url {
            pages.push(PageImage::simple(u, Vec::new(), referer.clone()));
            consecutive_misses = 0;
            final_upper = idx;
        } else {
            consecutive_misses += 1;
            if consecutive_misses >= CONSECUTIVE_404_STOP {
                break;
            }
        }
    }

    SequenceProbeResult {
        pages,
        probe_requests: req_counter.load(Ordering::Relaxed),
        upper_bound: Some(final_upper),
        used_sequential_fallback: !interior_all_valid,
    }
}

fn build_numbered_url(prefix: &str, idx: u32, pad: u8, ext: &str) -> Option<Url> {
    let width = usize::from(pad.max(1));
    Url::parse(&format!("{prefix}{idx:0width$}.{ext}")).ok()
}

async fn probe_page_exact(
    http: &HttpClient,
    prefix: &str,
    idx: u32,
    pad: u8,
    ext: &str,
    referer: &Url,
    counter: &AtomicUsize,
) -> Option<Url> {
    let url = build_numbered_url(prefix, idx, pad, ext)?;
    counter.fetch_add(1, Ordering::Relaxed);
    let bytes = http
        .fetch_image_header_bytes(&url, Some(referer), 4096)
        .await
        .ok()?;
    if inspect_image_header_prefix(&bytes).is_ok() {
        return Some(url);
    }
    if bytes.len() >= 2 && bytes[0] == 0xFF && bytes[1] == 0xD8 {
        let retry = http
            .fetch_image_header_bytes(&url, Some(referer), 65_536)
            .await
            .ok()?;
        inspect_image_header_prefix(&retry).ok()?;
        return Some(url);
    }
    None
}

#[expect(
    clippy::too_many_arguments,
    clippy::fn_params_excessive_bools,
    reason = "internal helper controlling whether alternate image extensions are probed on miss"
)]
async fn probe_page_with_ext_fallback(
    http: &HttpClient,
    prefix: &str,
    idx: u32,
    pad: u8,
    primary_ext: &str,
    referer: &Url,
    counter: &AtomicUsize,
    try_alt_extensions: bool,
) -> Option<(Url, String)> {
    if let Some(u) = probe_page_exact(http, prefix, idx, pad, primary_ext, referer, counter).await {
        return Some((u, primary_ext.to_owned()));
    }
    if !try_alt_extensions {
        return None;
    }
    for &alt in EXTENSION_CANDIDATES {
        if alt.eq_ignore_ascii_case(primary_ext) {
            continue;
        }
        if let Some(u) = probe_page_exact(http, prefix, idx, pad, alt, referer, counter).await {
            return Some((u, alt.to_owned()));
        }
    }
    None
}

fn parse_numbered_image_seed(url: &Url) -> Option<(String, u32, u8, String)> {
    let raw = url.as_str().split(['?', '#']).next()?;
    let (before_ext, ext) = raw.rsplit_once('.')?;
    if ext.is_empty() || ext.len() > 5 {
        return None;
    }
    let digits: String = before_ext
        .chars()
        .rev()
        .take_while(char::is_ascii_digit)
        .collect::<String>()
        .chars()
        .rev()
        .collect();
    if digits.is_empty() || digits.len() > 5 {
        return None;
    }
    let prefix = &before_ext[..before_ext.len() - digits.len()];
    let num = digits.parse::<u32>().ok()?;
    let pad = u8::try_from(digits.len()).ok()?;
    Some((prefix.to_owned(), num, pad, ext.to_owned()))
}

/// L7: Follows single-page reader `rel=next` / next-page links over HTTP while staying in the same chapter.
pub async fn probe_l7_paginated_reader(
    http: &HttpClient,
    initial_html: &str,
    initial_url: &Url,
    initial_pages: Vec<PageImage>,
) -> Option<Chapter> {
    let initial_ch_num = extract_chapter_number(initial_url.path());
    let mut visited = HashSet::new();
    visited.insert(initial_url.as_str().to_owned());

    let mut all_pages = initial_pages;
    let mut current_doc_next = {
        let initial_doc = Html::parse_document(initial_html);
        extract_prev_next(&initial_doc, initial_url, initial_url).next
    };

    for _ in 0..MAX_SEQUENCE_PAGES {
        let Some(next_url) = current_doc_next.take() else {
            break;
        };
        if !visited.insert(next_url.as_str().to_owned()) {
            break;
        }
        let next_ch_num = extract_chapter_number(next_url.path());
        if initial_ch_num.is_some() && next_ch_num.is_some() && initial_ch_num != next_ch_num {
            break;
        }
        let Ok(page) = http.fetch_html(&next_url).await else {
            break;
        };
        if let Ok(ch) =
            crate::source::generic::GenericSource::parse_chapter_html(&page.html, &page.final_url)
        {
            for img in ch.images {
                if !all_pages.iter().any(|p| p.url == img.url) {
                    all_pages.push(img);
                }
            }
        }
        let next_doc = Html::parse_document(&page.html);
        current_doc_next = extract_prev_next(&next_doc, &page.final_url, &page.final_url).next;
    }

    if all_pages.len() >= 2 {
        let nav = extract_prev_next(
            &Html::parse_document(initial_html),
            initial_url,
            initial_url,
        );
        let has_signed_urls = all_pages
            .iter()
            .any(|p| crate::url_template::has_expiring_signature(&p.url));
        Some(Chapter {
            url: initial_url.clone(),
            name: "Chapter".to_owned(),
            images: all_pages,
            prev: nav.prev,
            next: nav.next,
            manga_url: None,
            is_partial: false,
            has_signed_urls,
        })
    } else {
        None
    }
}
