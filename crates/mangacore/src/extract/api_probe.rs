// Copyright (c) 2025-2026 RtMaga (DUXGVEB). Source-available, not Open Source.
// See LICENSE and COPYRIGHT.md in the repository root for permitted uses and restrictions.

//! L3 (CMS/API recognition & universal JSON tree assembly) and L4 (external JS bundle scanner).

use std::sync::LazyLock;

use regex::Regex;
use scraper::{Html, Selector};
use serde_json::Value;
use url::Url;

use crate::http::HttpClient;
use crate::model::{Chapter, PageImage};
use crate::parse::dom::{abs_url, effective_base_url};
use crate::resolver::{CandidateOrigin, RawImageCandidate, resolve_page_images};

static SCRIPT_SRC_SEL: LazyLock<Selector> =
    LazyLock::new(|| Selector::parse("script[src]").expect("valid script src selector"));

static API_PATH_RE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r#"["']((?:https?://[^"'\s]+)?/(?:api|ajax|v1|v2|chapter|images|pages|read)/[^"'\s]{2,120})["']"#)
        .expect("valid api path regex")
});

static CDN_BASE_RE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r#"["'](https?://(?:cdn|img|images|static|media)[^"'\s]{3,80})["']"#)
        .expect("valid cdn base regex")
});

/// Walks an arbitrary JSON [`Value`] tree to extract page images, automatically assembling
/// `baseUrl`/`server`/`host`/`cdn` + `path`/`hash` + bare filenames (Section 14.4).
#[must_use]
pub fn extract_images_from_arbitrary_json(
    val: &Value,
    page_url: &Url,
    base: &Url,
) -> Vec<PageImage> {
    if let Some(discovered) =
        crate::extract::discover_images_in_json(val, page_url, base, None, None)
        && !discovered.pages.is_empty()
    {
        return discovered.pages;
    }

    let base_prefix =
        find_json_string_by_keys(val, &["baseUrl", "base_url", "server", "host", "cdn"]);
    let path_hash = find_json_string_by_keys(val, &["hash", "path"]);

    let mut raw_files = Vec::new();
    collect_filename_strings(val, &mut raw_files);
    if raw_files.is_empty() {
        return Vec::new();
    }

    let prefix = match (base_prefix, path_hash) {
        (Some(b), Some(h)) => format!("{}/{}/", b.trim_end_matches('/'), h.trim_matches('/')),
        (Some(b), None) => format!("{}/", b.trim_end_matches('/')),
        _ => return Vec::new(),
    };

    let candidates: Vec<RawImageCandidate> = raw_files
        .into_iter()
        .map(|f| RawImageCandidate {
            raw_url: format!("{prefix}{}", f.trim_start_matches('/')),
            fallbacks: Vec::new(),
            referer: page_url.clone(),
            origin: CandidateOrigin::StructuredJson,
        })
        .collect();
    resolve_page_images(candidates, base).pages
}

fn find_json_string_by_keys<'a>(val: &'a Value, keys: &[&str]) -> Option<&'a str> {
    match val {
        Value::Object(map) => {
            for k in keys {
                if let Some(s) = map.get(*k).and_then(Value::as_str)
                    && !s.trim().is_empty()
                {
                    return Some(s.trim());
                }
            }
            for child in map.values() {
                if let Some(found) = find_json_string_by_keys(child, keys) {
                    return Some(found);
                }
            }
            None
        }
        Value::Array(arr) => arr
            .iter()
            .find_map(|item| find_json_string_by_keys(item, keys)),
        _ => None,
    }
}

fn collect_filename_strings(val: &Value, out: &mut Vec<String>) {
    match val {
        Value::String(s) => {
            let trimmed = s.trim();
            if !trimmed.contains("://")
                && std::path::Path::new(trimmed)
                    .extension()
                    .and_then(|e| e.to_str())
                    .is_some_and(|ext| {
                        matches!(
                            ext.to_ascii_lowercase().as_str(),
                            "jpg" | "jpeg" | "png" | "webp" | "avif"
                        )
                    })
            {
                out.push(trimmed.to_owned());
            }
        }
        Value::Array(arr) => {
            for item in arr {
                collect_filename_strings(item, out);
            }
        }
        Value::Object(map) => {
            for v in map.values() {
                collect_filename_strings(v, out);
            }
        }
        _ => {}
    }
}

/// L4: Scans up to 5 prioritized external `<script src>` bundles for API paths and probes them.
pub async fn probe_l4_external_js(
    http: &HttpClient,
    html: &str,
    page_url: &Url,
) -> Option<Chapter> {
    let (base, scripts) = {
        let doc = Html::parse_document(html);
        let base = effective_base_url(&doc, page_url);
        let mut scripts: Vec<(u8, Url)> = Vec::new();
        for el in doc.select(&SCRIPT_SRC_SEL) {
            let Some(src) = el.value().attr("src") else {
                continue;
            };
            let Some(u) = abs_url(&base, src) else {
                continue;
            };
            let lower = u.path().to_ascii_lowercase();
            let priority = if ["chapter", "reader", "read", "viewer"]
                .iter()
                .any(|k| lower.contains(k))
            {
                0
            } else if ["main", "app", "bundle"].iter().any(|k| lower.contains(k)) {
                1
            } else {
                2
            };
            scripts.push((priority, u));
        }
        scripts.sort_by_key(|(p, _)| *p);
        (base, scripts)
    };

    let chapter_id = page_url
        .path_segments()
        .and_then(|mut s| s.rfind(|x| !x.is_empty()))
        .unwrap_or("");

    let mut candidate_apis = Vec::new();
    for (_, script_url) in scripts.into_iter().take(5) {
        let Ok(fetched) = http.fetch_html(&script_url).await else {
            continue;
        };
        if fetched.response_bytes > 2 * 1024 * 1024 {
            continue;
        }
        for caps in API_PATH_RE.captures_iter(&fetched.html) {
            if let Some(raw_path) = caps.get(1).map(|m| m.as_str()) {
                let replaced = raw_path
                    .replace("{id}", chapter_id)
                    .replace("${id}", chapter_id)
                    .replace("{chapterId}", chapter_id);
                if let Some(api_url) = abs_url(&base, &replaced)
                    && !candidate_apis.contains(&api_url)
                {
                    candidate_apis.push(api_url);
                }
            }
        }
        let _ = CDN_BASE_RE.find(&fetched.html);
    }

    for api_url in candidate_apis.into_iter().take(5) {
        if let Ok(resp) = http.fetch_html(&api_url).await
            && let Ok(val) = serde_json::from_str::<Value>(&resp.html)
        {
            let pages = extract_images_from_arbitrary_json(&val, page_url, &base);
            if pages.len() >= 3 {
                return Some(Chapter {
                    url: page_url.clone(),
                    name: "Chapter".to_owned(),
                    images: pages,
                    prev: None,
                    next: None,
                    manga_url: None,
                    is_partial: false,
                    has_signed_urls: false,
                });
            }
        }
    }

    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn assembles_images_from_arbitrary_json_base_hash_and_filenames() {
        let page_url = Url::parse("https://example.com/chapter/1").unwrap();
        let val = serde_json::json!({
            "baseUrl": "https://cdn.example.org",
            "chapter": {
                "hash": "abc123",
                "data": ["001.jpg", "002.jpg", "003.jpg"]
            }
        });
        let pages = extract_images_from_arbitrary_json(&val, &page_url, &page_url);
        assert_eq!(pages.len(), 3);
        assert_eq!(
            pages[0].url.as_str(),
            "https://cdn.example.org/abc123/001.jpg"
        );
    }
}
