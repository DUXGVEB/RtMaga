//! Strategy C: Structured embedded data & JSON/JSON-LD/SPA hydration extraction.

use std::sync::LazyLock;

use regex::Regex;
use scraper::{Html, Selector};
use serde_json::Value;
use url::Url;

use crate::model::{Chapter, ChapterRef, Manga, SiteId};
use crate::parse::chapters::{extract_chapter_number, format_chapter_num};
use crate::parse::dom::{abs_url, clean_text};
use crate::parse::meta::extract_title;
use crate::parse::nav::{extract_manga_url_from_chapter, extract_prev_next};
use crate::resolver::{CandidateOrigin, RawImageCandidate, resolve_page_images};

static SCRIPT_SEL: LazyLock<Selector> =
    LazyLock::new(|| Selector::parse("script").expect("valid script selector"));

static TS_READER_RE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(?i)ts_reader\.run\s*\(").expect("valid ts_reader regex"));

static MADARA_PRELOAD_RE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?i)var\s+chapter_preloaded_images\s*=").expect("valid madara regex")
});

static EMBEDDED_ARRAY_RE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(
        r#"(?i)(?:"?(?:chapterImages|chapter_images|pageList|page_list|imgList|img_list|imageUrls|__PAGES__|__CHAPTER_IMAGES__|images|pages)"?\s*[:=]\s*)\["#,
    )
    .expect("valid embedded array regex")
});

/// Structured chapter extraction result returned by Strategy C.
#[derive(Debug, Clone)]
pub struct StructuredChapterExtraction {
    /// Constructed [`Chapter`] with ordered pages and resolved fallbacks/navigation.
    pub chapter: Chapter,
    /// Raw candidate URLs inspected before deduplication and ad/UI filtering.
    pub raw_candidates: usize,
    /// Extraction confidence (`0.0..=1.0`).
    pub confidence: f32,
    /// Structured payload family matched (`"ts_reader"`, `"next_data"`, `"json_ld"`, etc.).
    pub source_tag: &'static str,
}

/// Checks whether a fetched API/data response uses a binary, protobuf, or non-JSON format that
/// cannot be interpreted by JSON/HTML parsers.
#[must_use]
pub fn is_unsupported_api_payload(content_type: Option<&str>, body: &str) -> bool {
    if let Some(ct) = content_type {
        let lower = ct.to_ascii_lowercase();
        if lower.contains("protobuf")
            || lower.contains("grpc")
            || lower.contains("msgpack")
            || lower == "application/octet-stream"
        {
            return true;
        }
        if lower.contains("json") && !body.trim_start().starts_with(['{', '[']) {
            return true;
        }
    }
    let nul_or_ctrl = body
        .bytes()
        .take(256)
        .filter(|b| *b < 0x09 || (*b > 0x0D && *b < 0x20))
        .count();
    nul_or_ctrl >= 4
}

/// Attempts Strategy C chapter extraction from embedded JSON (`ts_reader.run`, Madara
/// `chapter_preloaded_images`, `#__NEXT_DATA__`, `application/ld+json`, or named JSON arrays).
#[must_use]
pub fn extract_structured_chapter(
    doc: &Html,
    html: &str,
    page_url: &Url,
    base: &Url,
) -> Option<StructuredChapterExtraction> {
    if let Some(res) = try_ts_reader(doc, html, page_url, base) {
        return Some(res);
    }
    if let Some(res) = try_madara_preloaded(doc, html, page_url, base) {
        return Some(res);
    }
    if let Some(res) = try_next_data_chapter(doc, page_url, base) {
        return Some(res);
    }
    if let Some(res) = try_json_ld_chapter(doc, page_url, base) {
        return Some(res);
    }
    try_embedded_script_arrays(doc, page_url, base)
}

/// Attempts Strategy C series detail & metadata extraction from `application/ld+json` or
/// `#__NEXT_DATA__` when plain HTML selectors lacked structured chapter lists.
#[must_use]
pub fn extract_structured_manga(doc: &Html, page_url: &Url, base: &Url) -> Option<Manga> {
    for script in doc.select(&SCRIPT_SEL) {
        let is_next = script.value().attr("id") == Some("__NEXT_DATA__");
        let is_ld = script.value().attr("type") == Some("application/ld+json");
        if !is_next && !is_ld {
            continue;
        }
        let body = script.text().collect::<String>();
        let Ok(val) = serde_json::from_str::<Value>(&body) else {
            continue;
        };
        if is_next && let Some(manga) = parse_next_data_manga(&val, page_url, base) {
            return Some(manga);
        }
        if is_ld && let Some(manga) = parse_json_ld_manga(doc, &val, page_url, base) {
            return Some(manga);
        }
    }
    None
}

fn try_ts_reader(
    doc: &Html,
    html: &str,
    page_url: &Url,
    base: &Url,
) -> Option<StructuredChapterExtraction> {
    let m = TS_READER_RE.find(html)?;
    let obj_slice = slice_balanced_json(&html[m.end()..], b'{', b'}')?;
    let val: Value = serde_json::from_str(obj_slice).ok()?;

    let sources = val.get("sources").and_then(Value::as_array)?;
    let mut primary_urls: Vec<String> = Vec::new();
    let mut per_page_fallbacks: Vec<Vec<String>> = Vec::new();

    for src in sources {
        let Some(imgs) = src.get("images").and_then(Value::as_array) else {
            continue;
        };
        let urls: Vec<String> = imgs
            .iter()
            .filter_map(Value::as_str)
            .map(str::to_owned)
            .collect();
        if urls.is_empty() {
            continue;
        }
        if primary_urls.is_empty() {
            per_page_fallbacks.resize_with(urls.len(), Vec::new);
            primary_urls = urls;
        } else {
            for (idx, u) in urls.into_iter().enumerate() {
                if let Some(slot) = per_page_fallbacks.get_mut(idx) {
                    slot.push(u);
                }
            }
        }
    }

    let candidates: Vec<RawImageCandidate> = primary_urls
        .into_iter()
        .enumerate()
        .map(|(i, raw_url)| RawImageCandidate {
            raw_url,
            fallbacks: per_page_fallbacks.get(i).cloned().unwrap_or_default(),
            referer: page_url.clone(),
            origin: CandidateOrigin::StructuredJson,
        })
        .collect();

    let resolved = resolve_page_images(candidates, base);
    if resolved.pages.is_empty() {
        return None;
    }

    let mut nav = extract_prev_next(doc, page_url, base);
    if nav.prev.is_none()
        && let Some(prev_raw) = val.get("prevUrl").and_then(Value::as_str)
    {
        nav.prev = abs_url(base, prev_raw);
    }
    if nav.next.is_none()
        && let Some(next_raw) = val.get("nextUrl").and_then(Value::as_str)
    {
        nav.next = abs_url(base, next_raw);
    }

    let name = derive_chapter_title(doc, page_url);
    Some(StructuredChapterExtraction {
        chapter: Chapter {
            url: page_url.clone(),
            name,
            images: resolved.pages,
            prev: nav.prev,
            next: nav.next,
            manga_url: extract_manga_url_from_chapter(doc, page_url, base),
            is_partial: false,
            has_signed_urls: false,
        },
        raw_candidates: resolved.raw_candidates,
        confidence: 0.94,
        source_tag: "ts_reader",
    })
}

fn try_madara_preloaded(
    doc: &Html,
    html: &str,
    page_url: &Url,
    base: &Url,
) -> Option<StructuredChapterExtraction> {
    let m = MADARA_PRELOAD_RE.find(html)?;
    let arr_slice = slice_balanced_json(&html[m.end()..], b'[', b']')?;
    let val: Value = serde_json::from_str(arr_slice).ok()?;
    let candidates = collect_image_candidates_from_value(&val, page_url, 0)?;
    build_structured_chapter(doc, page_url, base, candidates, 0.92, "madara_preloaded")
}

fn try_next_data_chapter(
    doc: &Html,
    page_url: &Url,
    base: &Url,
) -> Option<StructuredChapterExtraction> {
    for script in doc.select(&SCRIPT_SEL) {
        if script.value().attr("id") != Some("__NEXT_DATA__") {
            continue;
        }
        let body = script.text().collect::<String>();
        let Ok(val) = serde_json::from_str::<Value>(&body) else {
            continue;
        };
        let search_root = val.pointer("/props/pageProps").unwrap_or(&val);
        if let Some(candidates) = find_best_image_array(search_root, page_url, 0)
            && let Some(ext) =
                build_structured_chapter(doc, page_url, base, candidates, 0.91, "next_data")
        {
            return Some(ext);
        }
    }
    None
}

fn try_json_ld_chapter(
    doc: &Html,
    page_url: &Url,
    base: &Url,
) -> Option<StructuredChapterExtraction> {
    for script in doc.select(&SCRIPT_SEL) {
        if script.value().attr("type") != Some("application/ld+json") {
            continue;
        }
        let body = script.text().collect::<String>();
        let Ok(val) = serde_json::from_str::<Value>(&body) else {
            continue;
        };
        let is_comic_type = val.get("@type").and_then(Value::as_str).is_some_and(|t| {
            matches!(
                t.to_ascii_lowercase().as_str(),
                "comicissue" | "imagegallery" | "chapter" | "creativework"
            )
        });
        if !is_comic_type {
            continue;
        }
        if let Some(media) = val
            .get("associatedMedia")
            .or_else(|| val.get("image"))
            .and_then(|v| collect_image_candidates_from_value(v, page_url, 0))
            && let Some(ext) = build_structured_chapter(doc, page_url, base, media, 0.88, "json_ld")
        {
            return Some(ext);
        }
    }
    None
}

fn try_embedded_script_arrays(
    doc: &Html,
    page_url: &Url,
    base: &Url,
) -> Option<StructuredChapterExtraction> {
    for script in doc.select(&SCRIPT_SEL) {
        let body = script.text().collect::<String>();
        if body.len() < 16 {
            continue;
        }
        for caps in EMBEDDED_ARRAY_RE.find_iter(&body) {
            let bracket_pos = caps.end().saturating_sub(1);
            let Some(arr_slice) = slice_balanced_json(&body[bracket_pos..], b'[', b']') else {
                continue;
            };
            let Ok(val) = serde_json::from_str::<Value>(arr_slice) else {
                continue;
            };
            if let Some(candidates) = collect_image_candidates_from_value(&val, page_url, 0)
                && let Some(ext) =
                    build_structured_chapter(doc, page_url, base, candidates, 0.87, "embedded_json")
            {
                return Some(ext);
            }
        }
    }
    None
}

fn build_structured_chapter(
    doc: &Html,
    page_url: &Url,
    base: &Url,
    candidates: Vec<RawImageCandidate>,
    confidence: f32,
    source_tag: &'static str,
) -> Option<StructuredChapterExtraction> {
    let resolved = resolve_page_images(candidates, base);
    if resolved.pages.is_empty() {
        return None;
    }
    let nav = extract_prev_next(doc, page_url, base);
    let manga_url = extract_manga_url_from_chapter(doc, page_url, base);
    let name = derive_chapter_title(doc, page_url);

    Some(StructuredChapterExtraction {
        chapter: Chapter {
            url: page_url.clone(),
            name,
            images: resolved.pages,
            prev: nav.prev,
            next: nav.next,
            manga_url,
            is_partial: false,
            has_signed_urls: false,
        },
        raw_candidates: resolved.raw_candidates,
        confidence,
        source_tag,
    })
}

fn derive_chapter_title(doc: &Html, page_url: &Url) -> String {
    extract_title(doc).unwrap_or_else(|| {
        extract_chapter_number(page_url.path()).map_or_else(
            || "Chapter".to_owned(),
            |n| format!("Chapter {}", format_chapter_num(n)),
        )
    })
}

fn find_best_image_array(val: &Value, page_url: &Url, depth: u8) -> Option<Vec<RawImageCandidate>> {
    if depth > 10 {
        return None;
    }
    let mut best: Option<Vec<RawImageCandidate>> = None;
    match val {
        Value::Array(_) => {
            if let Some(cands) = collect_image_candidates_from_value(val, page_url, depth)
                && best.as_ref().is_none_or(|b| cands.len() > b.len())
            {
                best = Some(cands);
            }
        }
        Value::Object(map) => {
            for (k, v) in map {
                if is_non_image_collection_key(k) {
                    continue;
                }
                let lower = k.to_ascii_lowercase();
                if matches!(
                    lower.as_str(),
                    "images" | "pages" | "pagelist" | "chapterimages" | "imglist" | "imageurls"
                ) && let Some(cands) =
                    collect_image_candidates_from_value(v, page_url, depth + 1)
                    && best.as_ref().is_none_or(|b| cands.len() > b.len())
                {
                    best = Some(cands);
                }
                if let Some(nested) = find_best_image_array(v, page_url, depth + 1)
                    && best.as_ref().is_none_or(|b| nested.len() > b.len())
                {
                    best = Some(nested);
                }
            }
        }
        _ => {}
    }
    best
}

fn collect_image_candidates_from_value(
    val: &Value,
    page_url: &Url,
    depth: u8,
) -> Option<Vec<RawImageCandidate>> {
    if depth > 12 {
        return None;
    }
    let arr = val.as_array()?;
    if arr.is_empty() {
        return None;
    }

    let mut out = Vec::with_capacity(arr.len());
    for item in arr {
        match item {
            Value::String(s) if looks_like_candidate_url_or_path(s) => {
                out.push(RawImageCandidate {
                    raw_url: s.clone(),
                    fallbacks: Vec::new(),
                    referer: page_url.clone(),
                    origin: CandidateOrigin::StructuredJson,
                });
            }
            Value::Object(map) => {
                let primary = [
                    "image",
                    "imageUrl",
                    "image_url",
                    "img",
                    "imgUrl",
                    "img_url",
                    "src",
                    "contentUrl",
                    "primaryUrl",
                    "file",
                    "url",
                    "path",
                ]
                .iter()
                .find_map(|key| map.get(*key).and_then(Value::as_str).map(|v| (*key, v)));
                if let Some((key, p)) = primary
                    && looks_like_candidate_url_or_path(p)
                    && (!matches!(key, "url" | "path") || !looks_like_non_image_route(p))
                {
                    let mut fallbacks = Vec::new();
                    for fb_key in ["fallback", "fallbackUrl", "backup", "cdn"] {
                        if let Some(fb) = map.get(fb_key).and_then(Value::as_str)
                            && looks_like_candidate_url_or_path(fb)
                        {
                            fallbacks.push(fb.to_owned());
                        }
                    }
                    out.push(RawImageCandidate {
                        raw_url: p.to_owned(),
                        fallbacks,
                        referer: page_url.clone(),
                        origin: CandidateOrigin::StructuredJson,
                    });
                }
            }
            _ => {}
        }
    }

    if out.is_empty() { None } else { Some(out) }
}

fn is_non_image_collection_key(key: &str) -> bool {
    matches!(
        key.to_ascii_lowercase().as_str(),
        "chapters"
            | "chapterlist"
            | "chapter_list"
            | "chapterrefs"
            | "chapter_refs"
            | "episodes"
            | "episodelist"
            | "episode_list"
            | "stories"
            | "storylist"
            | "story_list"
            | "works"
            | "worklist"
            | "work_list"
            | "magazines"
            | "related"
            | "recommendations"
            | "similar"
            | "comments"
            | "genres"
            | "tags"
            | "authors"
            | "artists"
            | "users"
            | "creators"
            | "publishers"
            | "rankings"
            | "banners"
            | "ads"
            | "notices"
            | "announcements"
            | "breadcrumbs"
            | "links"
            | "navigation"
            | "nav"
            | "menu"
            | "mangas"
            | "series"
            | "comics"
            | "books"
            | "titles"
    )
}

fn is_likely_page_collection_pointer(pointer: &str) -> bool {
    let last_seg = pointer.rsplit('/').next().unwrap_or("");
    matches!(
        last_seg.to_ascii_lowercase().as_str(),
        "pages"
            | "page_list"
            | "pagelist"
            | "images"
            | "image_list"
            | "imagelist"
            | "imgs"
            | "pictures"
            | "pics"
            | "frames"
            | "slides"
    )
}

fn has_image_extension(raw: &str) -> bool {
    let path_part = raw.trim().split(['?', '#']).next().unwrap_or("");
    std::path::Path::new(path_part)
        .extension()
        .and_then(|e| e.to_str())
        .is_some_and(|ext| {
            matches!(
                ext.to_ascii_lowercase().as_str(),
                "jpg" | "jpeg" | "png" | "webp" | "avif" | "gif" | "bmp" | "heic" | "heif" | "jxl"
            )
        })
}

fn has_media_path_signal(raw: &str) -> bool {
    if has_image_extension(raw) {
        return true;
    }
    let path_part = raw.trim().split(['?', '#']).next().unwrap_or("");
    let lower = path_part.to_ascii_lowercase();
    [
        "/images/",
        "/image/",
        "/img/",
        "/imgs/",
        "/pages/",
        "/page/",
        "/media/",
        "/uploads/",
        "/cdn/",
    ]
    .iter()
    .any(|needle| lower.contains(needle))
}

fn url_indicates_client_scramble(raw: &str) -> bool {
    let lower = raw.trim().to_ascii_lowercase();
    lower.contains("gridshuffle") || lower.contains("scrambled")
}

fn object_indicates_client_scramble(map: &serde_json::Map<String, Value>) -> bool {
    let mut has_grid_or_scramble = false;
    let mut has_cipher_key = false;
    for k in map.keys() {
        let lower = k.to_ascii_lowercase();
        if matches!(
            lower.as_str(),
            "gridsize"
                | "grid_size"
                | "scramble"
                | "scramble_key"
                | "scramble_seed"
                | "drm_key"
                | "cipher"
                | "encryption_key"
        ) {
            has_grid_or_scramble = true;
        }
        if matches!(lower.as_str(), "key" | "seed" | "hash")
            && map.get(k).is_some_and(|v| {
                v.as_str().is_some_and(|s| !s.trim().is_empty()) || v.as_u64().is_some()
            })
        {
            has_cipher_key = true;
        }
    }
    has_grid_or_scramble
        || (has_cipher_key && (map.contains_key("width") && map.contains_key("height")))
}

fn looks_like_non_image_route(raw: &str) -> bool {
    if has_image_extension(raw) {
        return false;
    }
    let path_part = raw.trim().split(['?', '#']).next().unwrap_or("");
    let lower = path_part.to_ascii_lowercase();
    [
        "/chapter-",
        "/chapter/",
        "/chapters/",
        "/ch-",
        "/episode-",
        "/episode/",
        "/episodes/",
        "/stories/",
        "/story/",
        "/works/",
        "/work/",
        "/viewer/",
        "/view/",
        "/read/",
        "/reader/",
        "/manga/",
        "/mangas/",
        "/comic/",
        "/comics/",
        "/series/",
        "/books/",
        "/book/",
        "/titles/",
        "/title/",
        "/novels/",
        "/novel/",
        "/magazines/",
        "/magazine/",
        "/genre/",
        "/genres/",
        "/tag/",
        "/tags/",
        "/author/",
        "/authors/",
        "/artist/",
        "/artists/",
        "/users/",
        "/user/",
        "/api/",
        "/search",
    ]
    .iter()
    .any(|needle| lower.contains(needle))
}

fn looks_like_candidate_url_or_path(raw: &str) -> bool {
    let t = raw.trim();
    let path_part = t.split(['?', '#']).next().unwrap_or(t);
    let is_non_image_ext = std::path::Path::new(path_part)
        .extension()
        .and_then(|e| e.to_str())
        .is_some_and(|ext| {
            matches!(
                ext.to_ascii_lowercase().as_str(),
                "js" | "mjs"
                    | "cjs"
                    | "css"
                    | "html"
                    | "htm"
                    | "xml"
                    | "json"
                    | "txt"
                    | "php"
                    | "asp"
                    | "aspx"
                    | "jsp"
                    | "map"
                    | "woff"
                    | "woff2"
                    | "ttf"
                    | "otf"
                    | "ico"
            )
        });
    if t.is_empty() || t.starts_with("data:") || t.starts_with("javascript:") || is_non_image_ext {
        return false;
    }
    t.starts_with("http://")
        || t.starts_with("https://")
        || t.starts_with("//")
        || t.starts_with('/')
}

fn parse_next_data_manga(val: &Value, page_url: &Url, base: &Url) -> Option<Manga> {
    let root = val.pointer("/props/pageProps").unwrap_or(val);
    let chapters = find_chapters_array(root, base, 0)?;
    if chapters.is_empty() {
        return None;
    }
    let title = find_first_string_key(root, &["title", "name", "seriesTitle"], 0)
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| page_url.host_str().unwrap_or("Manga").to_owned());
    let cover = find_first_string_key(root, &["cover", "coverUrl", "thumbnail", "poster"], 0)
        .and_then(|c| abs_url(base, &c));
    let description = find_first_string_key(root, &["description", "synopsis", "summary"], 0);
    let host = page_url.host_str().unwrap_or("unknown").to_owned();
    let mut manga = Manga::minimal(
        page_url.clone(),
        SiteId::generic(host),
        title,
        cover,
        chapters,
    );
    manga.description = description;
    Some(manga)
}

fn parse_json_ld_manga(doc: &Html, val: &Value, page_url: &Url, base: &Url) -> Option<Manga> {
    let is_series = val.get("@type").and_then(Value::as_str).is_some_and(|t| {
        matches!(
            t.to_ascii_lowercase().as_str(),
            "comicseries" | "book" | "series"
        )
    });
    if !is_series {
        return None;
    }
    let chapters = crate::parse::chapters::extract_chapters(doc, base);
    if chapters.is_empty() {
        return None;
    }
    let title = val
        .get("name")
        .and_then(Value::as_str)
        .map(clean_text)
        .filter(|s| !s.is_empty())
        .or_else(|| extract_title(doc))?;
    let cover = val
        .get("image")
        .and_then(Value::as_str)
        .and_then(|u| abs_url(base, u));
    let host = page_url.host_str().unwrap_or("unknown").to_owned();
    let mut manga = Manga::minimal(
        page_url.clone(),
        SiteId::generic(host),
        title,
        cover,
        chapters,
    );
    manga.description = val
        .get("description")
        .and_then(Value::as_str)
        .map(clean_text);
    Some(manga)
}

fn find_chapters_array(val: &Value, base: &Url, depth: u8) -> Option<Vec<ChapterRef>> {
    if depth > 8 {
        return None;
    }
    let Value::Object(map) = val else {
        return None;
    };
    for (k, v) in map {
        if matches!(
            k.to_ascii_lowercase().as_str(),
            "chapters" | "chapterlist" | "episodes"
        ) && let Some(arr) = v.as_array()
        {
            let mut refs = Vec::new();
            for item in arr {
                let Some(obj) = item.as_object() else {
                    continue;
                };
                let url_raw = obj
                    .get("url")
                    .or_else(|| obj.get("href"))
                    .or_else(|| obj.get("link"))
                    .and_then(Value::as_str);
                let Some(url) = url_raw.and_then(|u| abs_url(base, u)) else {
                    continue;
                };
                let name = obj
                    .get("name")
                    .or_else(|| obj.get("title"))
                    .and_then(Value::as_str)
                    .map(clean_text)
                    .filter(|s| !s.is_empty())
                    .unwrap_or_else(|| "Chapter".to_owned());
                let number =
                    extract_chapter_number(&name).or_else(|| extract_chapter_number(url.path()));
                refs.push(ChapterRef::simple(url, name, number));
            }
            if !refs.is_empty() {
                refs.sort_by(|a, b| match (a.number, b.number) {
                    (Some(na), Some(nb)) => na.total_cmp(&nb),
                    _ => std::cmp::Ordering::Equal,
                });
                return Some(refs);
            }
        }
        if let Some(nested) = find_chapters_array(v, base, depth + 1) {
            return Some(nested);
        }
    }
    None
}

fn find_first_string_key(val: &Value, keys: &[&str], depth: u8) -> Option<String> {
    if depth > 6 {
        return None;
    }
    let Value::Object(map) = val else {
        return None;
    };
    for key in keys {
        if let Some(s) = map.get(*key).and_then(Value::as_str) {
            let clean = clean_text(s);
            if !clean.is_empty() {
                return Some(clean);
            }
        }
    }
    for v in map.values() {
        if let Some(found) = find_first_string_key(v, keys, depth + 1) {
            return Some(found);
        }
    }
    None
}

/// Discovered image array inside an arbitrary JSON response (used by Tier 0 API replay
/// and Tier 3 XHR/Fetch JSON interception to synthesize `api_template`).
#[derive(Debug, Clone)]
pub struct JsonImageDiscovery {
    /// RFC 6901 JSON Pointer locating the winning image array (e.g. `"/data/pages"`).
    pub pointer: String,
    /// Object field key used when items are objects (e.g. `"url"` or `"src"`), or `None` for strings.
    pub url_field: Option<String>,
    /// Resolved, validated chapter page images preserving order.
    pub pages: Vec<crate::model::PageImage>,
    /// `true` when items carry client-side tile/cipher metadata indicating raw URLs are scrambled
    /// and require browser `<canvas>` rendering rather than direct pure-HTTP image replay.
    pub requires_canvas_render: bool,
}

#[derive(Debug, Clone)]
struct JsonCandidateArray {
    pointer: String,
    url_field: Option<String>,
    candidates: Vec<RawImageCandidate>,
    requires_canvas_render: bool,
    quality_rank: u8,
}

/// Discovers the richest image array inside an arbitrary JSON value along with its RFC 6901
/// pointer so callers can replay the endpoint directly via `api_template`.
#[must_use]
pub fn discover_images_in_json(
    val: &Value,
    page_url: &Url,
    base: &Url,
    explicit_pointer: Option<&str>,
    explicit_url_field: Option<&str>,
) -> Option<JsonImageDiscovery> {
    if let Some(ptr) = explicit_pointer
        && let Some(target) = val.pointer(ptr)
        && let Some((cands, field, scrambled)) =
            collect_image_candidates_with_field(target, ptr, page_url, explicit_url_field, 0)
    {
        let resolved = resolve_page_images(cands, base);
        if !resolved.pages.is_empty() {
            return Some(JsonImageDiscovery {
                pointer: ptr.to_owned(),
                url_field: field,
                pages: resolved.pages,
                requires_canvas_render: scrambled,
            });
        }
    }

    let mut best: Option<JsonCandidateArray> = None;
    walk_json_for_images(val, String::new(), page_url, 0, &mut best);
    let winner = best?;
    let resolved = resolve_page_images(winner.candidates, base);
    if resolved.pages.is_empty() {
        return None;
    }
    Some(JsonImageDiscovery {
        pointer: winner.pointer,
        url_field: winner.url_field,
        pages: resolved.pages,
        requires_canvas_render: winner.requires_canvas_render,
    })
}

/// Extracts an ordered chapter list from an arbitrary JSON payload (with optional explicit pointer).
#[must_use]
pub fn extract_chapters_from_json_value(
    val: &Value,
    base: &Url,
    explicit_pointer: Option<&str>,
) -> Option<Vec<ChapterRef>> {
    if let Some(ptr) = explicit_pointer
        && let Some(arr) = val.pointer(ptr).and_then(Value::as_array)
    {
        let parsed = parse_chapter_array_items(arr, base);
        if !parsed.is_empty() {
            return Some(parsed);
        }
    }
    find_chapters_array(val, base, 0)
}

fn walk_json_for_images(
    val: &Value,
    path: String,
    page_url: &Url,
    depth: u8,
    best: &mut Option<JsonCandidateArray>,
) {
    if depth > 10 {
        return;
    }
    match val {
        Value::Array(_) => {
            if let Some((cands, field, scrambled)) =
                collect_image_candidates_with_field(val, &path, page_url, None, depth)
            {
                let page_ptr = is_likely_page_collection_pointer(&path);
                let media_hits = cands
                    .iter()
                    .filter(|c| has_media_path_signal(&c.raw_url))
                    .count();
                let explicit_img_field = field
                    .as_deref()
                    .is_some_and(|f| !matches!(f, "url" | "path"));
                let quality_rank = if page_ptr && (media_hits > 0 || explicit_img_field) {
                    3
                } else if media_hits * 2 >= cands.len() || explicit_img_field || page_ptr {
                    2
                } else {
                    1
                };
                let dominates = best.as_ref().is_none_or(|b| {
                    (quality_rank, cands.len()) > (b.quality_rank, b.candidates.len())
                });
                if dominates {
                    *best = Some(JsonCandidateArray {
                        pointer: path,
                        url_field: field,
                        candidates: cands,
                        requires_canvas_render: scrambled,
                        quality_rank,
                    });
                }
            }
        }
        Value::Object(map) => {
            for (k, v) in map {
                if is_non_image_collection_key(k) {
                    continue;
                }
                let escaped = k.replace('~', "~0").replace('/', "~1");
                let child_path = format!("{path}/{escaped}");
                walk_json_for_images(v, child_path, page_url, depth + 1, best);
            }
        }
        _ => {}
    }
}

fn collect_image_candidates_with_field(
    val: &Value,
    pointer: &str,
    page_url: &Url,
    explicit_url_field: Option<&str>,
    depth: u8,
) -> Option<(Vec<RawImageCandidate>, Option<String>, bool)> {
    if depth > 12 {
        return None;
    }
    let arr = val.as_array()?;
    if arr.is_empty() {
        return None;
    }

    let mut out = Vec::with_capacity(arr.len());
    let mut detected_field: Option<String> = explicit_url_field.map(str::to_owned);
    let mut requires_canvas_render = false;
    for item in arr {
        match item {
            Value::String(s) if looks_like_candidate_url_or_path(s) => {
                if url_indicates_client_scramble(s) {
                    requires_canvas_render = true;
                }
                out.push(RawImageCandidate {
                    raw_url: s.clone(),
                    fallbacks: Vec::new(),
                    referer: page_url.clone(),
                    origin: CandidateOrigin::StructuredJson,
                });
            }
            Value::Object(map) => {
                let mut primary: Option<(&str, &str)> = None;
                if let Some(k) = explicit_url_field
                    && let Some(v) = map.get(k).and_then(Value::as_str)
                {
                    primary = Some((k, v));
                }
                if primary.is_none() {
                    primary = [
                        "image",
                        "imageUrl",
                        "image_url",
                        "img",
                        "imgUrl",
                        "img_url",
                        "src",
                        "contentUrl",
                        "primaryUrl",
                        "file",
                        "url",
                        "path",
                    ]
                    .iter()
                    .find_map(|key| map.get(*key).and_then(Value::as_str).map(|v| (*key, v)));
                }
                if let Some((key, p)) = primary
                    && looks_like_candidate_url_or_path(p)
                    && (!matches!(key, "url" | "path") || !looks_like_non_image_route(p))
                {
                    if detected_field.is_none() {
                        detected_field = Some(key.to_owned());
                    }
                    if url_indicates_client_scramble(p) || object_indicates_client_scramble(map) {
                        requires_canvas_render = true;
                    }
                    let mut fallbacks = Vec::new();
                    for fb_key in ["fallback", "fallbackUrl", "backup", "cdn"] {
                        if let Some(fb) = map.get(fb_key).and_then(Value::as_str)
                            && looks_like_candidate_url_or_path(fb)
                        {
                            fallbacks.push(fb.to_owned());
                        }
                    }
                    out.push(RawImageCandidate {
                        raw_url: p.to_owned(),
                        fallbacks,
                        referer: page_url.clone(),
                        origin: CandidateOrigin::StructuredJson,
                    });
                }
            }
            _ => {}
        }
    }

    if out.is_empty() {
        return None;
    }

    // Guard against incidental link arrays where every item only matched generic `"url"` / `"path"`
    // without an image/page collection key, explicit image field, or media path/extension signal.
    if explicit_url_field.is_none()
        && matches!(detected_field.as_deref(), Some("url" | "path"))
        && !is_likely_page_collection_pointer(pointer)
        && !out.iter().any(|c| has_media_path_signal(&c.raw_url))
    {
        return None;
    }

    Some((out, detected_field, requires_canvas_render))
}

fn parse_chapter_array_items(arr: &[Value], base: &Url) -> Vec<ChapterRef> {
    let mut refs = Vec::new();
    for item in arr {
        let Some(obj) = item.as_object() else {
            continue;
        };
        let url_raw = obj
            .get("url")
            .or_else(|| obj.get("href"))
            .or_else(|| obj.get("link"))
            .and_then(Value::as_str);
        let Some(url) = url_raw.and_then(|u| abs_url(base, u)) else {
            continue;
        };
        let name = obj
            .get("name")
            .or_else(|| obj.get("title"))
            .and_then(Value::as_str)
            .map(clean_text)
            .filter(|s| !s.is_empty())
            .unwrap_or_else(|| "Chapter".to_owned());
        let number = extract_chapter_number(&name).or_else(|| extract_chapter_number(url.path()));
        refs.push(ChapterRef::simple(url, name, number));
    }
    if !refs.is_empty() {
        refs.sort_by(|a, b| match (a.number, b.number) {
            (Some(na), Some(nb)) => na.total_cmp(&nb),
            _ => std::cmp::Ordering::Equal,
        });
    }
    refs
}

/// Slices a balanced JSON object (`{...}`) or array (`[...]`) starting from the first `open`
/// byte after leading whitespace while respecting string literals and backslash escapes.
fn slice_balanced_json(input: &str, open: u8, close: u8) -> Option<&str> {
    let trimmed = input.trim_start();
    let bytes = trimmed.as_bytes();
    if bytes.first().copied() != Some(open) {
        return None;
    }
    let mut depth = 0_usize;
    let mut in_string = false;
    let mut escape = false;

    for (idx, &b) in bytes.iter().enumerate() {
        if escape {
            escape = false;
            continue;
        }
        if in_string {
            if b == b'\\' {
                escape = true;
            } else if b == b'"' {
                in_string = false;
            }
            continue;
        }
        if b == b'"' {
            in_string = true;
        } else if b == open {
            depth += 1;
        } else if b == close {
            depth = depth.saturating_sub(1);
            if depth == 0 {
                return trimmed.get(..=idx);
            }
        }
    }
    None
}
