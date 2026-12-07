// Copyright (c) 2025-2026 RtMaga (DUXGVEB). Source-available, not Open Source.
// See LICENSE and COPYRIGHT.md in the repository root for permitted uses and restrictions.

//! L2: Cheap page variants (AMP, mobile subdomain, `?style=list`, `?print=1`) and framework
//! payload extraction (`/_next/data/`, Nuxt `_payload.json`, HTTP `Link: rel=preload`).

use std::sync::LazyLock;

use regex::Regex;
use scraper::{Html, Selector};
use serde_json::Value;
use url::Url;

use crate::http::{FetchedPage, HttpClient};
use crate::model::{Chapter, PageImage};
use crate::parse::dom::{abs_url, effective_base_url};
use crate::resolver::{CandidateOrigin, RawImageCandidate, resolve_page_images};

static AMP_LINK_SEL: LazyLock<Selector> =
    LazyLock::new(|| Selector::parse("link[rel='amphtml']").expect("valid amphtml selector"));

static LINK_PRELOAD_RE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r#"<([^>]+)>;\s*[^<]*rel\s*=\s*"?preload"?[^<]*as\s*=\s*"?image"?"#)
        .expect("valid link preload regex")
});

/// Extracts image URLs declared in HTTP `Link: <...>; rel=preload; as=image` response headers.
#[must_use]
pub fn extract_preload_images_from_link_headers(page: &FetchedPage, base: &Url) -> Vec<PageImage> {
    let mut candidates = Vec::new();
    for header_val in &page.link_headers {
        for caps in LINK_PRELOAD_RE.captures_iter(header_val) {
            if let Some(raw_url) = caps.get(1).map(|m| m.as_str().trim()) {
                candidates.push(RawImageCandidate {
                    raw_url: raw_url.to_owned(),
                    fallbacks: Vec::new(),
                    referer: page.final_url.clone(),
                    origin: CandidateOrigin::MetadataTag,
                });
            }
        }
    }
    resolve_page_images(candidates, base).pages
}

/// Builds ordered cheap variant URLs for L2 probing when L1 found too few images.
#[must_use]
pub fn build_l2_variant_urls(doc: &Html, page_url: &Url) -> Vec<Url> {
    let mut out = Vec::new();
    let base = effective_base_url(doc, page_url);

    if let Some(amp_el) = doc.select(&AMP_LINK_SEL).next()
        && let Some(href) = amp_el.value().attr("href")
        && let Some(u) = abs_url(&base, href)
    {
        out.push(u);
    }

    let mut style_list = page_url.clone();
    style_list.query_pairs_mut().append_pair("style", "list");
    out.push(style_list);

    let mut amp_q = page_url.clone();
    amp_q.query_pairs_mut().append_pair("amp", "1");
    out.push(amp_q);

    let mut print_q = page_url.clone();
    print_q.query_pairs_mut().append_pair("print", "1");
    out.push(print_q);

    if let Some(host) = page_url.host_str()
        && !host.starts_with("m.")
    {
        let mut mobile_u = page_url.clone();
        let _ = mobile_u.set_host(Some(&format!("m.{host}")));
        out.push(mobile_u);
    }

    out
}

/// Attempts to build a Next.js `/_next/data/<buildId>/<path>.json` URL from `#__NEXT_DATA__`.
#[must_use]
pub fn extract_next_data_json_url(html: &str, page_url: &Url) -> Option<Url> {
    let marker = "id=\"__NEXT_DATA__\"";
    let pos = html.find(marker)?;
    let after = &html[pos..];
    let start = after.find('>')? + 1;
    let end = after[start..].find("</script>")?;
    let val: Value = serde_json::from_str(&after[start..start + end]).ok()?;
    let build_id = val.get("buildId").and_then(Value::as_str)?;
    if build_id.is_empty() {
        return None;
    }
    let path = page_url.path().trim_end_matches('/');
    let json_path = if path.is_empty() {
        format!("/_next/data/{build_id}/index.json")
    } else {
        format!("/_next/data/{build_id}{path}.json")
    };
    page_url.join(&json_path).ok()
}

/// Runs L2 cheap variant & framework payload probes, returning the first [`Chapter`] that yields images.
pub async fn probe_l2_variants(http: &HttpClient, initial_page: &FetchedPage) -> Option<Chapter> {
    let (base, preload_pages, variant_urls) = {
        let doc = Html::parse_document(&initial_page.html);
        let base = effective_base_url(&doc, &initial_page.final_url);
        let preload_pages = extract_preload_images_from_link_headers(initial_page, &base);
        let variant_urls = build_l2_variant_urls(&doc, &initial_page.final_url);
        (base, preload_pages, variant_urls)
    };
    if preload_pages.len() >= 3 {
        return Some(Chapter {
            url: initial_page.final_url.clone(),
            name: "Chapter".to_owned(),
            images: preload_pages,
            prev: None,
            next: None,
            manga_url: None,
            is_partial: false,
            has_signed_urls: false,
        });
    }

    if let Some(next_json_url) =
        extract_next_data_json_url(&initial_page.html, &initial_page.final_url)
        && let Ok(fetched) = http.fetch_html(&next_json_url).await
        && let Ok(val) = serde_json::from_str::<Value>(&fetched.html)
        && let Some(discovered) = crate::extract::discover_images_in_json(
            &val,
            &initial_page.final_url,
            &base,
            None,
            None,
        )
        && discovered.pages.len() >= 3
    {
        return Some(Chapter {
            url: initial_page.final_url.clone(),
            name: "Chapter".to_owned(),
            images: discovered.pages,
            prev: None,
            next: None,
            manga_url: None,
            is_partial: false,
            has_signed_urls: false,
        });
    }

    for variant_url in variant_urls.into_iter().take(4) {
        if let Ok(variant_page) = http.fetch_html(&variant_url).await
            && let Ok(ch) = crate::source::generic::GenericSource::parse_chapter_html(
                &variant_page.html,
                &variant_page.final_url,
            )
            && !ch.images.is_empty()
        {
            return Some(ch);
        }
    }

    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_link_preload_headers_and_next_data_url() {
        let base = Url::parse("https://example.com/manga/solo/ch-1").unwrap();
        let page = FetchedPage {
            final_url: base.clone(),
            html: "<script id=\"__NEXT_DATA__\" type=\"application/json\">{\"buildId\":\"b123\"}</script>".to_owned(),
            status: 200,
            content_type: Some("text/html".to_owned()),
            response_bytes: 100,
            link_headers: vec![
                "<https://cdn.example.com/001.jpg>; rel=\"preload\"; as=\"image\", <https://cdn.example.com/002.jpg>; rel=preload; as=image, <https://cdn.example.com/003.jpg>; rel=preload; as=image".to_owned(),
            ],
            detected_encoding: Some("UTF-8".to_owned()),
        };
        let imgs = extract_preload_images_from_link_headers(&page, &base);
        assert_eq!(imgs.len(), 3);

        let next_url = extract_next_data_json_url(&page.html, &base).unwrap();
        assert_eq!(
            next_url.as_str(),
            "https://example.com/_next/data/b123/manga/solo/ch-1.json"
        );
    }
}
