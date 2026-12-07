// Copyright (c) 2025-2026 RtMaga (DUXGVEB). Source-available, not Open Source.
// See LICENSE and COPYRIGHT.md in the repository root for permitted uses and restrictions.

//! L6 (sequential URL pattern probing) and L7 (paginated single-image HTTP reader).

use std::collections::HashSet;

use scraper::Html;
use url::Url;

use crate::http::HttpClient;
use crate::model::{Chapter, PageImage};
use crate::parse::chapters::extract_chapter_number;
use crate::parse::nav::extract_prev_next;

const MAX_SEQUENCE_PAGES: u32 = 300;
const CONSECUTIVE_404_STOP: u32 = 2;

/// L6: Probes sequential numbered image URLs starting from a seed URL, stopping after 2 consecutive 404s.
pub async fn probe_l6_url_sequence(
    http: &HttpClient,
    seed_url: &Url,
    referer: &Url,
    start_override: Option<u32>,
) -> Vec<PageImage> {
    let Some((prefix, start_num, pad, ext)) = parse_numbered_image_seed(seed_url) else {
        return Vec::new();
    };
    let mut pages = Vec::new();
    let mut consecutive_misses = 0_u32;
    let mut idx = start_override.unwrap_or(start_num);
    let end_limit = idx.saturating_add(MAX_SEQUENCE_PAGES);

    while idx < end_limit {
        let width = usize::from(pad.max(1));
        let candidate_raw = format!("{prefix}{idx:0width$}.{ext}");
        let Ok(candidate_url) = Url::parse(&candidate_raw) else {
            break;
        };
        if http
            .fetch_image_header_bytes(&candidate_url, Some(referer), 4096)
            .await
            .is_ok()
        {
            pages.push(PageImage::simple(
                candidate_url,
                Vec::new(),
                referer.clone(),
            ));
            consecutive_misses = 0;
        } else {
            consecutive_misses += 1;
            if consecutive_misses >= CONSECUTIVE_404_STOP {
                break;
            }
        }
        idx = idx.saturating_add(1);
    }

    pages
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
        current_doc_next = {
            let doc = Html::parse_document(&page.html);
            extract_prev_next(&doc, &page.final_url, &page.final_url).next
        };
    }

    if all_pages.len() >= 3 {
        Some(Chapter {
            url: initial_url.clone(),
            name: "Chapter".to_owned(),
            images: all_pages,
            prev: None,
            next: None,
            manga_url: None,
            is_partial: false,
            has_signed_urls: false,
        })
    } else {
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_numbered_image_seed_padding_and_extension() {
        let u = Url::parse("https://cdn.example.com/ch12/004.webp").unwrap();
        let (prefix, num, pad, ext) = parse_numbered_image_seed(&u).unwrap();
        assert_eq!(prefix, "https://cdn.example.com/ch12/");
        assert_eq!(num, 4);
        assert_eq!(pad, 3);
        assert_eq!(ext, "webp");
    }
}
