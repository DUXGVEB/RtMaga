#![expect(
    clippy::many_single_char_names,
    clippy::double_ended_iterator_last,
    clippy::as_conversions,
    clippy::fn_params_excessive_bools,
    clippy::unwrap_used,
    reason = "url_manga port preserving main.rs structure"
)]

use std::collections::{BTreeMap, HashSet};
use std::path::Path;
use std::sync::OnceLock;

use percent_encoding::percent_decode_str;
use regex::Regex;
use reqwest::Client;
use scraper::{ElementRef, Html, Selector};
use serde_json::Value;
use url::Url;

use crate::http::CancellationToken;
use crate::recognize::{UrlKind, classify_normalized_url};
use crate::url_manga::failure::{
    clear_host_clearance, detect_challenge_markers, get_active_clearance,
    get_learned_meta_strategy, host_from_url, record_meta_strategy,
};
use crate::url_manga::{
    CHAPTER_LABELS, FETCH_JSON_IN_WEBVIEW, MIN_PAGE_COUNT, NEXT_LABELS, PAGE_LABELS, PREV_LABELS,
    UA, UrlMangaError, WebViewBridge, check_access_block_for_request, detect_image_extension,
    extract_layer_html, extract_layer_linked, extract_layer_raw, fetch_bytes, fetch_html,
    fetch_html_with_url, fetch_series_web_preview, fetch_web_preview_with_ua, file_stem_prefix,
    is_junk_url, is_promo_card_size, is_protected_canvas_html, resolve_relative_url,
    select_image_groups, strip_tracking_query, validate_url,
};

#[derive(Default, Debug, Clone)]
pub struct Meta {
    pub series_title: String,
    pub chap: Option<f64>,
    pub prev_link: Option<String>,
    pub next_link: Option<String>,
    pub cover_data: Vec<String>,
    pub parent_series_url: Option<String>,
    pub display_name: Vec<String>,
    pub alt_titles_list: Vec<String>,
    pub meta_tags: Vec<String>,
    pub synopsis: String,
}

impl Meta {
    pub fn merge_page_meta(&mut self, o: Meta) {
        if self.series_title.is_empty() {
            self.series_title = o.series_title;
        }
        self.chap = self.chap.or(o.chap);
        self.prev_link = self.prev_link.take().or(o.prev_link);
        self.next_link = self.next_link.take().or(o.next_link);
        self.cover_data.extend(o.cover_data);
        self.parent_series_url = self.parent_series_url.take().or(o.parent_series_url);
        self.display_name.extend(o.display_name);
        self.alt_titles_list.extend(o.alt_titles_list);
        if self.meta_tags.is_empty() {
            self.meta_tags = o.meta_tags;
        }
        if self.synopsis.is_empty() {
            self.synopsis = o.synopsis;
        }
    }
}

#[derive(Debug, Clone)]
pub struct FoundChapter {
    pub url: String,
    pub display_name: String,
    pub chapter_num: Option<f64>,
}

#[derive(Debug, Clone)]
pub struct SeriesInfo {
    pub url: String,
    pub series_title: String,
    pub tags: Vec<String>,
    pub synopsis: String,
    pub display_name: Vec<String>,
    pub alt_titles_list: Vec<String>,
    pub cover_data: Option<(Vec<u8>, &'static str)>,
    pub cover_image_url: Option<String>,
    pub found_chapters: Vec<FoundChapter>,
    pub start_chapter_url: Option<String>,
    pub metadata_missing: bool,
    pub used_webview: bool,
}

fn chapter_number_regex() -> &'static (Regex, Regex) {
    static R: OnceLock<(Regex, Regex)> = OnceLock::new();
    R.get_or_init(|| {
        (
            Regex::new(r"(?i)(?:\b(?:chapters?|chaps?|chương|chuong|episodes?|tập|tap|capítulo|capitulo|chapitre|kapitel|глава|ch|ep)|第|#|ตอนที่|ตอน)[\s._:#/-]*(\d+(?:[.,_-]\d{1,2})?)(?:\b|_)").unwrap(),
            Regex::new(r"(\d+(?:\.\d+)?)\s*[話话章回화]").unwrap(),
        )
    })
}

pub fn is_listing_url(u: &Url) -> bool {
    let host_low = u.host_str().unwrap_or("").to_ascii_lowercase();
    let (_, _, kind) = classify_normalized_url(u, &host_low);
    matches!(
        kind,
        UrlKind::WebsiteHome | UrlKind::CatalogPage | UrlKind::SearchPage
    )
}

fn is_short_chapter_leaf(seg: &str) -> bool {
    let Some(rest) = seg.strip_prefix('c') else {
        return false;
    };
    if rest.is_empty() || rest.len() > 8 {
        return false;
    }
    let mut parts = rest.split(['.', '_', '-']);
    let Some(major) = parts.next() else {
        return false;
    };
    if major.is_empty() || major.len() > 4 || !major.chars().all(|c| c.is_ascii_digit()) {
        return false;
    }
    match (parts.next(), parts.next()) {
        (None, _) => true,
        (Some(minor), None) => {
            !minor.is_empty() && minor.len() <= 2 && minor.chars().all(|c| c.is_ascii_digit())
        }
        _ => false,
    }
}

fn has_embedded_chapter_marker(seg: &str) -> bool {
    const MARKERS: &[&str] = &[
        "-chap-",
        "-chapter-",
        "-chuong-",
        "-ep-",
        "_chap_",
        "_chapter_",
        "_chuong_",
    ];
    for marker in MARKERS {
        let mut search = seg;
        while let Some(idx) = search.find(marker) {
            let after = &search[idx + marker.len()..];
            if after.chars().next().is_some_and(|c| c.is_ascii_digit()) {
                return true;
            }
            search = after;
        }
    }
    false
}

pub fn is_viewer_or_chapter_url(u: &Url) -> bool {
    let host_low = u.host_str().unwrap_or("").to_ascii_lowercase();
    let (_, _, kind) = classify_normalized_url(u, &host_low);
    if kind == UrlKind::ChapterPage {
        return true;
    }
    let path_low = percent_decode_str(u.path())
        .decode_utf8_lossy()
        .to_ascii_lowercase();
    let segs: Vec<&str> = path_low.split('/').filter(|s| !s.is_empty()).collect();
    if segs.iter().any(|s| {
        if s.starts_with("chapterlist")
            || s.starts_with("chapter-list")
            || s.starts_with("chapter_list")
        {
            return false;
        }
        matches!(
            *s,
            "viewer"
                | "reader"
                | "read"
                | "stories"
                | "episode"
                | "episodes"
                | "chapter"
                | "issue"
                | "ep_view"
                | "comicview"
                | "comic-next"
        ) || (*s == "chapters" && segs.len() >= 2)
            || s.starts_with("ch-")
            || s.starts_with("chap-")
            || s.starts_with("chapter-")
            || s.starts_with("chuong-")
            || s.starts_with("ep-")
            || has_embedded_chapter_marker(s)
            || s.contains("ตอนที่")
            || (s.starts_with('m') && s.len() >= 4 && s[1..].chars().all(|c| c.is_ascii_digit()))
            || (s.starts_with("ch")
                && s.contains('-')
                && s[2..].chars().next().is_some_and(|c| c.is_ascii_digit()))
    }) {
        return true;
    }
    if let Some(last) = segs.last()
        && is_short_chapter_leaf(last)
        && (segs.len() >= 3 || (segs.len() == 2 && !SERIES_CONTAINER_SEGMENTS.contains(&segs[0])))
    {
        return true;
    }
    if segs.len() == 2
        && segs[0].chars().all(|c| c.is_ascii_digit())
        && (segs[1].ends_with(".html") || segs[1].ends_with(".htm"))
        && segs[1]
            .split('.')
            .next()
            .is_some_and(|n| !n.is_empty() && n.chars().all(|c| c.is_ascii_digit()))
    {
        return true;
    }
    u.query_pairs().any(|(k, v)| {
        let clean_label = k.to_ascii_lowercase();
        !v.trim().is_empty()
            && matches!(
                clean_label.as_str(),
                "episode_no" | "ep" | "chapter" | "chap" | "chuong" | "cid" | "no" | "idx"
            )
    })
}

fn normalize_fullwidth_digits(s: &str) -> String {
    s.chars()
        .map(|c| match c {
            '０'..='９' => {
                char::from_u32(u32::from(c) - u32::from('０') + u32::from('0')).unwrap_or(c)
            }
            '．' => '.',
            _ => c,
        })
        .collect()
}

fn parse_cjk_numeral_token(raw: &str) -> Option<u32> {
    let mut total: u32 = 0;
    let mut current: u32 = 0;
    let mut saw_any = false;
    for ch in raw.chars() {
        let digit = match ch {
            '零' | '〇' => Some(0),
            '一' | '壱' => Some(1),
            '二' | '弐' | '两' | '兩' => Some(2),
            '三' => Some(3),
            '四' => Some(4),
            '五' => Some(5),
            '六' => Some(6),
            '七' => Some(7),
            '八' => Some(8),
            '九' => Some(9),
            _ => None,
        };
        if let Some(d) = digit {
            current = d;
            saw_any = true;
            continue;
        }
        let unit = match ch {
            '十' => Some(10_u32),
            '百' => Some(100_u32),
            '千' => Some(1000_u32),
            _ => None,
        };
        if let Some(u) = unit {
            let mult = if current == 0 { 1 } else { current };
            total = total.checked_add(mult.checked_mul(u)?)?;
            current = 0;
            saw_any = true;
            continue;
        }
        return None;
    }
    if !saw_any {
        return None;
    }
    let val = total.checked_add(current)?;
    (val > 0 && val <= 50_000).then_some(val)
}

fn cjk_chapter_regex() -> &'static Regex {
    static R: OnceLock<Regex> = OnceLock::new();
    R.get_or_init(|| {
        Regex::new(r"第?\s*([零〇一壱二弐两兩三四五六七八九十百千]{1,7})\s*[話话章回卷巻话話]")
            .unwrap()
    })
}

fn jp_alt_chapter_regex() -> &'static Regex {
    static R: OnceLock<Regex> = OnceLock::new();
    R.get_or_init(|| {
        Regex::new(r"(?:(?:その|其の|其ノ)\s*([0-9]+|[零〇一壱二弐两兩三四五六七八九十百千]{1,7})|(?:^|[\s\[\(【（])#\s*([0-9]{1,5}(?:\.[0-9]+)?)\b)")
            .unwrap()
    })
}

fn parse_circled_number(s: &str) -> Option<f64> {
    for ch in s.chars() {
        let code = u32::from(ch);
        if (0x2460..=0x2473).contains(&code) {
            return Some(f64::from(code - 0x2460 + 1));
        }
    }
    None
}

pub fn match_chapter_number(s: &str) -> Option<(usize, usize, f64)> {
    let norm = normalize_fullwidth_digits(s);
    let (a, b) = chapter_number_regex();
    if let Some(g) = a
        .captures(&norm)
        .or_else(|| b.captures(&norm))
        .and_then(|c| c.get(1))
    {
        let val_str = g.as_str().replace([',', '_', '-'], ".");
        if let Ok(val) = val_str.parse::<f64>()
            && val <= 50_000.0
        {
            return if norm.len() == s.len() {
                Some((g.start(), g.end(), val))
            } else {
                Some((0, 0, val))
            };
        }
    }
    if let Some(caps) = cjk_chapter_regex().captures(&norm)
        && let Some(token) = caps.get(1).map(|m| m.as_str())
        && let Some(val) = parse_cjk_numeral_token(token)
    {
        return Some((0, 0, f64::from(val)));
    }
    if let Some(caps) = jp_alt_chapter_regex().captures(&norm) {
        if let Some(tok) = caps.get(1).map(|m| m.as_str()) {
            if let Ok(val) = tok.parse::<f64>()
                && val <= 50_000.0
            {
                return Some((0, 0, val));
            }
            if let Some(val) = parse_cjk_numeral_token(tok) {
                return Some((0, 0, f64::from(val)));
            }
        }
        if let Some(tok) = caps.get(2).map(|m| m.as_str())
            && let Ok(val) = tok.parse::<f64>()
            && val <= 50_000.0
        {
            return Some((0, 0, val));
        }
    }
    if let Some(val) = parse_circled_number(&norm) {
        return Some((0, 0, val));
    }
    None
}

pub fn extract_chapter_number_str(s: &str) -> Option<f64> {
    match_chapter_number(s).map(|x| x.2)
}

pub fn element_plain_text(d: &Html, s: &str) -> String {
    d.select(&Selector::parse(s).unwrap())
        .next()
        .map(|e| e.text().collect::<String>().trim().to_string())
        .unwrap_or_default()
}

pub fn series_title(d: &Html) -> String {
    let og = Selector::parse(r#"meta[property="og:title"]"#).unwrap();
    d.select(&og)
        .next()
        .and_then(|e| e.value().attr("content"))
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| element_plain_text(d, "title"))
}

pub fn chapter_number_from_doc(d: &Html) -> Option<f64> {
    [
        element_plain_text(d, "option[selected]"),
        element_plain_text(d, "h1"),
        series_title(d),
        element_plain_text(d, "title"),
    ]
    .iter()
    .find_map(|s| extract_chapter_number_str(s))
}

pub fn chapter_from_option(d: &Html, base_url_obj: &Url) -> Vec<(f64, String)> {
    d.select(&Selector::parse("option[value]").unwrap())
        .filter_map(|e| {
            let v = e.value().attr("value")?.trim();
            if !(v.starts_with("http")
                || v.contains('/')
                || v.contains(".htm")
                || v.contains(".php"))
            {
                return None;
            }
            Some((
                extract_chapter_number_str(&e.text().collect::<String>())?,
                resolve_relative_url(base_url_obj, v)?,
            ))
        })
        .collect()
}

pub fn extract_option_chapters(
    o: &[(f64, String)],
    current_chap_num: Option<f64>,
    next_candidate: bool,
) -> Option<String> {
    let h = current_chap_num?;
    if o.len() < 3 {
        return None;
    }
    let it = o
        .iter()
        .filter(|x| if next_candidate { x.0 > h } else { x.0 < h });
    let result_list = if next_candidate {
        it.min_by(|a, b| a.0.total_cmp(&b.0))
    } else {
        it.max_by(|a, b| a.0.total_cmp(&b.0))
    };
    result_list.map(|x| x.1.clone())
}

pub fn select_nav_href(
    d: &Html,
    base_url_obj: &Url,
    next_candidate: bool,
    current_chap_num: Option<f64>,
) -> Option<(i32, String)> {
    let (word_token, wait_pair, rel) = if next_candidate {
        (NEXT_LABELS, PREV_LABELS, "next")
    } else {
        (PREV_LABELS, NEXT_LABELS, "prev")
    };
    let sel = Selector::parse("a[href], link[rel][href], [data-href], [data-url]").unwrap();
    let img = Selector::parse("img").unwrap();
    let mut best_score: Option<(i32, String)> = None;
    for e in d.select(&sel) {
        let v = e.value();
        let Some(u) = v
            .attr("href")
            .or(v.attr("data-href"))
            .or(v.attr("data-url"))
            .and_then(|u| resolve_relative_url(base_url_obj, u))
        else {
            continue;
        };
        let Ok(p) = Url::parse(&u) else { continue };
        if file_stem_prefix(&p) != file_stem_prefix(base_url_obj)
            || (p.path() == base_url_obj.path() && p.query() == base_url_obj.query())
        {
            continue;
        }
        let chapter_word = e
            .text()
            .collect::<String>()
            .split_whitespace()
            .collect::<Vec<_>>()
            .join(" ");
        let alt = e
            .select(&img)
            .filter_map(|i| i.value().attr("alt"))
            .collect::<Vec<_>>()
            .join(" ");
        let display_label = format!(
            "{} {} {} {}",
            if chapter_word.chars().count() <= 60 {
                chapter_word.as_str()
            } else {
                ""
            },
            v.attr("title").unwrap_or(""),
            v.attr("aria-label").unwrap_or(""),
            alt
        )
        .to_lowercase();
        let r = v.attr("rel").unwrap_or("").to_lowercase();
        let n = format!(
            "{} {} {} {}",
            display_label,
            v.attr("class").unwrap_or(""),
            v.attr("id").unwrap_or(""),
            r
        )
        .to_lowercase();
        if !word_token.iter().any(|k| n.contains(k)) || wait_pair.iter().any(|k| n.contains(k)) {
            continue;
        }
        let ch = CHAPTER_LABELS.iter().any(|k| n.contains(k));
        if !ch && PAGE_LABELS.iter().any(|k| display_label.contains(k)) {
            continue;
        }
        let m = extract_chapter_number_str(&n).or_else(|| {
            extract_chapter_number_str(&percent_decode_str(p.path()).decode_utf8_lossy())
        });
        if let (Some(a), Some(b)) = (current_chap_num, m)
            && ((next_candidate && b <= a) || (!next_candidate && b >= a))
        {
            continue;
        }
        let shared_prefix = base_url_obj
            .path_segments()
            .into_iter()
            .flatten()
            .zip(p.path_segments().into_iter().flatten())
            .take_while(|(a, b)| a == b)
            .count()
            .min(3);
        let s = 1
            + 10 * i32::from(r.contains(rel))
            + 4 * i32::from(ch)
            + i32::try_from(shared_prefix).unwrap_or(0);
        if best_score.as_ref().is_none_or(|t| s > t.0) {
            best_score = Some((s, u));
        }
    }
    best_score
}

fn walk_json_for_cover_urls(val: &Value, depth: usize, base: &Url, out: &mut Vec<String>) {
    if depth > 6 || out.len() >= 4 {
        return;
    }
    match val {
        Value::Object(map) => {
            for (k, v) in map {
                if is_non_chapter_json_key(k) {
                    continue;
                }
                let low = k.to_ascii_lowercase();
                let is_cover_key = matches!(
                    low.as_str(),
                    "poster"
                        | "cover"
                        | "cover_url"
                        | "coverurl"
                        | "cover_image"
                        | "coverimage"
                        | "thumbnail_url"
                        | "thumbnailurl"
                );
                if is_cover_key {
                    match v {
                        Value::String(s) => {
                            if let Some(u) = resolve_relative_url(base, s.trim())
                                && !is_junk_url(&u, true)
                                && !out.contains(&u)
                            {
                                out.push(u);
                            }
                        }
                        Value::Object(inner) => {
                            for sub_k in ["large", "original", "full", "medium", "url", "src"] {
                                if let Some(s) = inner.get(sub_k).and_then(Value::as_str)
                                    && let Some(u) = resolve_relative_url(base, s.trim())
                                    && !is_junk_url(&u, true)
                                    && !out.contains(&u)
                                {
                                    out.push(u);
                                    break;
                                }
                            }
                        }
                        _ => {}
                    }
                } else if matches!(v, Value::Object(_) | Value::Array(_)) {
                    walk_json_for_cover_urls(v, depth + 1, base, out);
                }
            }
        }
        Value::Array(arr) => {
            for item in arr.iter().take(4) {
                walk_json_for_cover_urls(item, depth + 1, base, out);
            }
        }
        _ => {}
    }
}

fn extract_embedded_json_cover_urls(d: &Html, base_url_obj: &Url) -> Vec<String> {
    static JSON_SEL: OnceLock<Selector> = OnceLock::new();
    let mut out = Vec::new();
    let json_sel = JSON_SEL.get_or_init(|| {
        Selector::parse(
            r#"script[type="application/json" i], script#__NEXT_DATA__, script#__NUXT_DATA__"#,
        )
        .unwrap()
    });
    for el in d.select(json_sel) {
        let raw = el.text().collect::<String>();
        let trimmed = raw.trim();
        if trimmed.len() < 16 || trimmed.len() > 1_000_000 {
            continue;
        }
        if let Ok(val) = serde_json::from_str::<Value>(trimmed) {
            walk_json_for_cover_urls(&val, 0, base_url_obj, &mut out);
        }
        if out.len() >= 4 {
            break;
        }
    }
    out
}

pub fn extract_cover_candidates_from_html(html: &str, base_url_obj: &Url) -> Vec<String> {
    let doc = Html::parse_document(html);
    extract_cover_candidates(&doc, base_url_obj)
}

fn collect_meta_and_json_cover_candidates(d: &Html, base_url_obj: &Url) -> Vec<String> {
    static META_COVER_SEL: OnceLock<Selector> = OnceLock::new();
    let sel = META_COVER_SEL.get_or_init(|| {
        Selector::parse(r#"meta[property="og:image"], meta[property="og:image:secure_url"], meta[name="twitter:image"], meta[name="twitter:image:src"], meta[itemprop="image"], link[rel="image_src"]"#).unwrap()
    });
    let meta_covers: Vec<String> = d
        .select(sel)
        .filter_map(|e| {
            resolve_relative_url(
                base_url_obj,
                e.value().attr("content").or(e.value().attr("href"))?,
            )
        })
        .filter(|u| !is_junk_url(u, true))
        .collect();
    let json_covers = extract_embedded_json_cover_urls(d, base_url_obj);
    let mut out = Vec::new();
    for u in &meta_covers {
        let low = u.to_ascii_lowercase();
        if (low.contains("cover") || low.contains("poster")) && !out.contains(u) {
            out.push(u.clone());
        }
    }
    for u in json_covers {
        if !out.contains(&u) {
            out.push(u);
        }
    }
    for u in meta_covers {
        if !out.contains(&u) {
            out.push(u);
        }
    }
    out
}

pub fn extract_cover_candidates(d: &Html, base_url_obj: &Url) -> Vec<String> {
    static IMG_COVER_SEL: OnceLock<Selector> = OnceLock::new();
    static ANY_IMG_SEL: OnceLock<Selector> = OnceLock::new();
    let mut out = collect_meta_and_json_cover_candidates(d, base_url_obj);
    let img_sel = IMG_COVER_SEL.get_or_init(|| {
        Selector::parse(
            r#"img[class*="cover" i], img[id*="cover" i], img[class*="poster" i], img[class*="thumb" i], img[itemprop="image"]"#,
        )
        .unwrap()
    });
    for e in d.select(img_sel) {
        if is_chrome_ancestor(e) {
            continue;
        }
        let v = e.value();
        if let Some(raw) = v
            .attr("data-src")
            .or(v.attr("data-original"))
            .or(v.attr("src"))
            && let Some(u) = resolve_relative_url(base_url_obj, raw)
            && !is_junk_url(&u, true)
            && !out.contains(&u)
        {
            out.push(u);
        }
    }
    let page_title = extract_series_title(d, base_url_obj).to_lowercase();
    let any_img = ANY_IMG_SEL.get_or_init(|| Selector::parse("img").unwrap());
    for e in d.select(any_img) {
        if is_chrome_ancestor(e) || is_promo_or_sidebar_ancestor(e) {
            continue;
        }
        let v = e.value();
        let cls = v.attr("class").unwrap_or("").to_ascii_lowercase();
        if ["avatar", "logo", "icon", "gift", "qr", "banner_detail_bg"]
            .iter()
            .any(|k| cls.contains(k))
        {
            continue;
        }
        let Some(raw) = v
            .attr("data-src")
            .or(v.attr("data-original"))
            .or(v.attr("src"))
        else {
            continue;
        };
        let Some(u) = resolve_relative_url(base_url_obj, raw) else {
            continue;
        };
        if is_junk_url(&u, true) || out.contains(&u) {
            continue;
        }
        let low_u = u.to_ascii_lowercase();
        let alt_low = v.attr("alt").unwrap_or("").trim().to_lowercase();
        let in_info_box = e.ancestors().take(5).filter_map(ElementRef::wrap).any(|a| {
            ["class", "id"].iter().any(|k| {
                a.value().attr(k).is_some_and(|s| {
                    let sl = s.to_ascii_lowercase();
                    [
                        "cover", "poster", "detail", "info", "summary", "hero", "book",
                    ]
                    .iter()
                    .any(|w| sl.contains(w))
                })
            })
        });
        let looks_cover = low_u.contains("cover")
            || low_u.contains("poster")
            || in_info_box
            || (!page_title.is_empty()
                && page_title.chars().count() >= 2
                && !alt_low.is_empty()
                && (alt_low.contains(&page_title) || page_title.contains(&alt_low)));
        if looks_cover {
            out.push(u);
            if out.len() >= 8 {
                break;
            }
        }
    }
    out
}

fn is_date_archive_path(segs: &[&str]) -> bool {
    if segs.is_empty() || segs.len() > 3 {
        return false;
    }
    let first_year = segs[0].len() == 4
        && segs[0].chars().all(|c| c.is_ascii_digit())
        && segs[0]
            .parse::<u16>()
            .is_ok_and(|y| (1990..=2100).contains(&y));
    first_year
        && segs[1..]
            .iter()
            .all(|s| (1..=2).contains(&s.len()) && s.chars().all(|c| c.is_ascii_digit()))
}

fn is_non_series_segment(seg: &str) -> bool {
    let low = seg.to_ascii_lowercase();
    low.contains("javascript")
        || matches!(
            low.as_str(),
            "tag"
                | "tags"
                | "genre"
                | "genres"
                | "category"
                | "categories"
                | "related"
                | "ranking"
                | "rankings"
                | "search"
                | "tim-kiem"
                | "tim-truyen"
                | "the-loai"
                | "danh-sach"
                | "auth"
                | "oauth"
                | "login"
                | "signin"
                | "signup"
                | "register"
                | "logout"
                | "mypage"
                | "account"
                | "author"
                | "authors"
                | "artist"
                | "artists"
                | "publisher"
                | "magazine"
                | "notice"
                | "news"
                | "help"
                | "faq"
                | "terms"
                | "privacy"
                | "comment"
                | "comments"
                | "monday"
                | "tuesday"
                | "wednesday"
                | "thursday"
                | "friday"
                | "saturday"
                | "sunday"
                | "daily"
                | "weekly"
                | "monthly"
                | "feed"
                | "latest"
                | "updates"
                | "follows"
                | "recent"
                | "drafts"
                | "popular"
                | "trending"
                | "random"
                | "browse"
                | "explore"
                | "library"
                | "bookmarks"
                | "bookmark"
                | "history"
                | "lists"
                | "settings"
                | "profile"
                | "user"
                | "users"
                | "group"
                | "groups"
                | "community"
                | "forum"
                | "forums"
                | "favorites"
                | "favourites"
                | "reading-list"
                | "advanced-search"
        )
}

const SERIES_CONTAINER_SEGMENTS: &[&str] = &[
    "works",
    "work",
    "title",
    "titles",
    "detail",
    "comic",
    "comics",
    "manga",
    "series",
    "content",
    "topic",
    "topics",
    "truyen-tranh",
    "truyen",
    "doc-truyen",
];

pub fn is_likely_series_page_url(u: &Url) -> bool {
    if is_viewer_or_chapter_url(u) || is_listing_url(u) {
        return false;
    }
    let p = u.path().trim_end_matches('/');
    let segs: Vec<&str> = p.split('/').filter(|s| !s.is_empty()).collect();
    if segs.len() < 2 || segs.len() > 3 || segs.iter().any(|s| is_non_series_segment(s)) {
        return false;
    }
    let decoded = percent_decode_str(p).decode_utf8_lossy();
    if extract_chapter_number_str(&decoded).is_some() {
        return false;
    }
    let s0 = segs[0].to_ascii_lowercase();
    if segs.len() == 2 {
        return SERIES_CONTAINER_SEGMENTS.contains(&s0.as_str()) && !segs[1].is_empty();
    }
    let s1 = segs[1].to_ascii_lowercase();
    let is_prefix = matches!(
        s0.as_str(),
        "ja" | "en" | "zh" | "ko" | "vi" | "th" | "ru" | "web" | "mobile" | "m"
    );
    is_prefix && SERIES_CONTAINER_SEGMENTS.contains(&s1.as_str()) && !segs[2].is_empty()
}

fn is_valid_series_candidate(u: &Url, base_url_obj: &Url) -> bool {
    if file_stem_prefix(u) != file_stem_prefix(base_url_obj) {
        return false;
    }
    let raw_s = u.as_str();
    if raw_s.contains("{{")
        || raw_s.contains("{=")
        || raw_s.contains("%7B")
        || raw_s.contains("%7b")
    {
        return false;
    }
    let p = u.path().trim_end_matches('/');
    let gp = base_url_obj.path().trim_end_matches('/');
    if p.is_empty() || p == gp {
        return false;
    }
    let segs: Vec<&str> = p.split('/').filter(|s| !s.is_empty()).collect();
    if is_date_archive_path(&segs) {
        return false;
    }
    if segs.len() == 1
        && matches!(
            segs[0].to_ascii_lowercase().as_str(),
            "doc-truyen" | "doc" | "read" | "viewer" | "reader" | "comic" | "comics" | "manga"
        )
    {
        return false;
    }
    if segs.iter().any(|s| is_non_series_segment(s)) {
        return false;
    }
    if is_listing_url(u) || is_viewer_or_chapter_url(u) {
        return false;
    }
    let decoded = percent_decode_str(p).decode_utf8_lossy();
    if extract_chapter_number_str(&decoded).is_some() {
        return false;
    }
    let host_low = u.host_str().unwrap_or("").to_ascii_lowercase();
    let (_, _, kind) = classify_normalized_url(u, &host_low);
    !matches!(
        kind,
        UrlKind::LoginPage
            | UrlKind::VerificationPage
            | UrlKind::ApiEndpoint
            | UrlKind::ImageUrl
            | UrlKind::PaywallPage
    )
}

fn strip_embedded_chapter_suffix(raw_seg: &str) -> Option<String> {
    const MARKERS: &[&str] = &[
        "-chap-",
        "-chapter-",
        "-chuong-",
        "-ep-",
        "_chap_",
        "_chapter_",
        "_chuong_",
    ];
    let low = raw_seg.to_ascii_lowercase();
    if low.len() != raw_seg.len() {
        return None;
    }
    let mut best_idx: Option<usize> = None;
    for marker in MARKERS {
        let mut offset = 0_usize;
        while let Some(pos) = low[offset..].find(marker) {
            let abs = offset + pos;
            let after = &low[abs + marker.len()..];
            if after.chars().next().is_some_and(|c| c.is_ascii_digit())
                && best_idx.is_none_or(|b| abs > b)
            {
                best_idx = Some(abs);
            }
            offset = abs + marker.len();
        }
    }
    let cut = best_idx?;
    (cut >= 3 && raw_seg.is_char_boundary(cut)).then(|| raw_seg[..cut].to_owned())
}

fn derive_parent_series_url(base_url_obj: &Url) -> Option<String> {
    let raw_segs: Vec<&str> = base_url_obj
        .path()
        .split('/')
        .filter(|s| !s.is_empty())
        .collect();
    if raw_segs.len() < 2 {
        return None;
    }
    if let Some(stripped_last) = strip_embedded_chapter_suffix(raw_segs[raw_segs.len() - 1]) {
        let mut segs: Vec<&str> = raw_segs[..raw_segs.len() - 1].to_vec();
        segs.push(&stripped_last);
        let mut candidate = base_url_obj.clone();
        candidate.set_query(None);
        candidate.set_fragment(None);
        candidate.set_path(&format!("/{}", segs.join("/")));
        if is_valid_series_candidate(&candidate, base_url_obj) {
            return Some(candidate.to_string());
        }
    }
    let last = percent_decode_str(raw_segs[raw_segs.len() - 1])
        .decode_utf8_lossy()
        .to_ascii_lowercase();
    let prev = percent_decode_str(raw_segs[raw_segs.len() - 2])
        .decode_utf8_lossy()
        .to_ascii_lowercase();
    let trim_count = if raw_segs.len() >= 3
        && matches!(
            prev.as_str(),
            "chapters" | "chapter" | "episodes" | "episode" | "ep" | "ch" | "chap" | "chuong"
        ) {
        2
    } else if extract_chapter_number_str(&last).is_some()
        || last.starts_with("chap")
        || last.starts_with("chuong")
        || last.starts_with("episode")
        || last.starts_with("ep")
        || is_short_chapter_leaf(&last)
        || last.contains("ตอนที่")
    {
        1
    } else {
        return None;
    };
    let parent_segs = &raw_segs[..raw_segs.len() - trim_count];
    if parent_segs.is_empty() {
        return None;
    }
    let mut candidate = base_url_obj.clone();
    candidate.set_query(None);
    candidate.set_fragment(None);
    candidate.set_path(&format!("/{}", parent_segs.join("/")));
    is_valid_series_candidate(&candidate, base_url_obj).then(|| candidate.to_string())
}

fn extract_viewer_embedded_work_url(
    d: &Html,
    base_url_obj: &Url,
    ok: &impl Fn(&String) -> bool,
) -> Option<String> {
    static WORK_PATH_RE: OnceLock<Regex> = OnceLock::new();
    static WORK_ID_JSON_RE: OnceLock<Regex> = OnceLock::new();
    if !is_viewer_or_chapter_url(base_url_obj) {
        return None;
    }
    let work_re = WORK_PATH_RE.get_or_init(|| Regex::new(r#"/works/(\d+)"#).unwrap());
    if let Some(og_img) = extract_cover_candidates(d, base_url_obj).first()
        && let Some(cap) = work_re.captures(og_img)
        && let Some(u) = resolve_relative_url(base_url_obj, &format!("/works/{}", &cap[1]))
        && ok(&u)
    {
        return Some(u);
    }
    let work_id_re = WORK_ID_JSON_RE.get_or_init(|| {
        Regex::new(r#""(?:workId|work_id|officialWorkId|official_work_id)"\s*:\s*"?(\d{1,12})"?"#)
            .unwrap()
    });
    let next_sel =
        Selector::parse(r#"script#__NEXT_DATA__, script[type="application/json"]"#).ok()?;
    for el in d.select(&next_sel) {
        let text: String = el.text().collect();
        if let Some(cap) = work_id_re.captures(&text)
            && let Some(u) = resolve_relative_url(base_url_obj, &format!("/works/{}", &cap[1]))
            && ok(&u)
        {
            return Some(u);
        }
    }
    None
}

#[expect(
    clippy::too_many_lines,
    reason = "layered series URL inference across breadcrumbs, headings, prefixes, and viewer links"
)]
pub fn extract_parent_series_url(d: &Html, base_url_obj: &Url) -> Option<String> {
    static A_SEL: OnceLock<Selector> = OnceLock::new();
    static BR_SEL: OnceLock<Selector> = OnceLock::new();
    static LD_SEL: OnceLock<Selector> = OnceLock::new();
    static LD_ITEM_RE: OnceLock<Regex> = OnceLock::new();
    static HEAD_SEL: OnceLock<Selector> = OnceLock::new();
    if is_likely_series_page_url(base_url_obj) {
        return None;
    }
    let ok = |u: &String| Url::parse(u).is_ok_and(|p| is_valid_series_candidate(&p, base_url_obj));
    let series_q_id: Option<(String, String)> = base_url_obj.query_pairs().find_map(|(k, v)| {
        let clean_label = k.to_ascii_lowercase();
        let vt = v.trim();
        (!vt.is_empty()
            && matches!(
                clean_label.as_str(),
                "title_no" | "titleid" | "comic_id" | "comicid" | "manga_id" | "mangaid"
            ))
        .then(|| (clean_label, vt.to_owned()))
    });
    let a_sel = A_SEL.get_or_init(|| Selector::parse("a[href]").unwrap());
    if let Some((ref qk, ref qv)) = series_q_id {
        for e in d.select(a_sel) {
            let Some(u_str) = e
                .value()
                .attr("href")
                .and_then(|h| resolve_relative_url(base_url_obj, h))
            else {
                continue;
            };
            let Ok(p) = Url::parse(&u_str) else {
                continue;
            };
            if !is_valid_series_candidate(&p, base_url_obj) {
                continue;
            }
            let same_id = p
                .query_pairs()
                .any(|(k, v)| k.eq_ignore_ascii_case(qk) && v.trim() == qv.as_str());
            if same_id {
                return Some(u_str);
            }
        }
    }
    let br = BR_SEL.get_or_init(|| {
        Selector::parse(
            r#"[class*="breadcrumb" i] a[href], [id*="breadcrumb" i] a[href], nav[aria-label*="breadcrumb" i] a[href]"#,
        )
        .unwrap()
    });
    if let Some(found) = d
        .select(br)
        .filter_map(|e| resolve_relative_url(base_url_obj, e.value().attr("href")?))
        .filter(|u| ok(u))
        .last()
    {
        return Some(found);
    }

    let re =
        LD_ITEM_RE.get_or_init(|| Regex::new(r#""(?:item|@id)"\s*:\s*"(https?:[^"]+)""#).unwrap());
    let ld =
        LD_SEL.get_or_init(|| Selector::parse(r#"script[type="application/ld+json"]"#).unwrap());
    if let Some(found) = d
        .select(ld)
        .map(|e| e.text().collect::<String>())
        .filter(|t| t.contains("BreadcrumbList"))
        .flat_map(|t| {
            re.captures_iter(&t)
                .filter_map(|c| resolve_relative_url(base_url_obj, &c[1]))
                .collect::<Vec<_>>()
        })
        .filter(|u| ok(u))
        .last()
    {
        return Some(found);
    }

    if let Some(found) = extract_viewer_embedded_work_url(d, base_url_obj, &ok) {
        return Some(found);
    }

    let head_sel = HEAD_SEL.get_or_init(|| {
        Selector::parse(
            r#"h1 a[href], h2 a[href], [class*="chapter-title" i] a[href], [class*="series" i] a[href], [class*="manga-title" i] a[href], [class*="work" i] a[href]"#,
        )
        .unwrap()
    });
    if let Some(found) = d
        .select(head_sel)
        .filter(|e| !is_chrome_ancestor(*e) && !is_promo_or_sidebar_ancestor(*e))
        .filter_map(|e| resolve_relative_url(base_url_obj, e.value().attr("href")?))
        .find(|u| ok(u))
    {
        return Some(found);
    }

    let base_path_str = base_url_obj.path().trim_end_matches('/');
    let base_segments: Vec<&str> = base_path_str.split('/').filter(|s| !s.is_empty()).collect();
    let base_is_m_chap = base_segments.len() == 1
        && base_segments[0].starts_with('m')
        && base_segments[0].len() >= 4
        && base_segments[0][1..].chars().all(|c| c.is_ascii_digit());
    let mut prefix_match: Option<(usize, String)> = None;
    let mut toc_match: Option<String> = None;
    let mut series_pattern_match: Option<String> = None;
    for e in d.select(a_sel) {
        let in_chrome = is_chrome_ancestor(e);
        let Some(u_str) = e
            .value()
            .attr("href")
            .and_then(|h| resolve_relative_url(base_url_obj, h))
        else {
            continue;
        };
        let Ok(p) = Url::parse(&u_str) else {
            continue;
        };
        if !is_valid_series_candidate(&p, base_url_obj) {
            continue;
        }
        let cand_path = p.path().trim_end_matches('/');
        let label = format!(
            "{} {}",
            visible_element_text(e),
            e.value().attr("title").unwrap_or("")
        )
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .to_lowercase();
        let is_toc_link = [
            "目录",
            "目錄",
            "返回目录",
            "回到目录",
            "返回目錄",
            "回到目錄",
            "目次",
            "一覧",
            "목록",
            "chapter list",
            "all chapters",
            "danh sách chương",
            "mục lục",
        ]
        .iter()
        .any(|k| label == *k || (label.chars().count() <= 16 && label.contains(k)));
        if is_toc_link && toc_match.is_none() {
            toc_match = Some(u_str.clone());
        }
        if !in_chrome
            && base_path_str.starts_with(cand_path)
            && base_path_str.as_bytes().get(cand_path.len()) == Some(&b'/')
        {
            let depth = cand_path.split('/').filter(|s| !s.is_empty()).count();
            if prefix_match.as_ref().is_none_or(|(d, _)| depth > *d) {
                prefix_match = Some((depth, u_str));
            }
        } else {
            let segs: Vec<&str> = cand_path.split('/').filter(|s| !s.is_empty()).collect();
            let s0 = segs
                .first()
                .map(|s| s.to_ascii_lowercase())
                .unwrap_or_default();
            let s1 = segs
                .get(1)
                .map(|s| s.to_ascii_lowercase())
                .unwrap_or_default();
            let looks_series = (segs.len() >= 2
                && matches!(
                    s0.as_str(),
                    "works"
                        | "work"
                        | "title"
                        | "titles"
                        | "detail"
                        | "comic"
                        | "comics"
                        | "manga"
                        | "series"
                        | "content"
                        | "topic"
                        | "topics"
                        | "truyen-tranh"
                        | "truyen"
                        | "doc-truyen"
                ))
                || (segs.len() >= 3
                    && matches!(s0.as_str(), "web" | "mobile" | "m")
                    && matches!(
                        s1.as_str(),
                        "topic" | "topics" | "comic" | "comics" | "manga" | "series" | "detail"
                    ))
                || (segs.len() == 1
                    && (s0.starts_with("chapterlist")
                        || s0.starts_with("manhua-")
                        || s0.starts_with("comic-")
                        || (base_is_m_chap
                            && s0.len() >= 4
                            && s0.chars().all(|c| c.is_ascii_alphanumeric())
                            && s0.chars().any(|c| c.is_ascii_digit())
                            && s0.chars().any(|c| c.is_ascii_alphabetic()))))
                || (segs.len() >= 2
                    && segs.last().is_some_and(|l| l.eq_ignore_ascii_case("list"))
                    && segs[..segs.len() - 1]
                        .iter()
                        .any(|s| s.chars().all(|c| c.is_ascii_digit()) && !s.is_empty()));
            if looks_series
                && !in_chrome
                && !is_promo_or_sidebar_ancestor(e)
                && series_pattern_match.is_none()
            {
                series_pattern_match = Some(u_str);
            }
        }
    }
    if let Some((_, best)) = prefix_match {
        return Some(best);
    }
    if let Some(found) = toc_match {
        return Some(found);
    }
    if let Some(parent) = derive_parent_series_url(base_url_obj) {
        return Some(parent);
    }
    if let Some(found) = series_pattern_match {
        return Some(found);
    }
    None
}

struct SeriesMetaFields {
    tags: Vec<String>,
    synopsis: String,
    display_name: Vec<String>,
    alt_titles_list: Vec<String>,
}

fn extract_series_metadata_from_doc(
    d: &Html,
    base_url_obj: &Url,
    resolved_title: &str,
    host: &str,
) -> SeriesMetaFields {
    let html_tags = extract_html_tags(d, base_url_obj);
    let tags = if html_tags.is_empty() {
        extract_page_tags(d, resolved_title, host)
    } else {
        html_tags
    };
    SeriesMetaFields {
        tags,
        synopsis: extract_html_synopsis(d),
        display_name: title_search_candidates(d),
        alt_titles_list: alt_titles_list(d),
    }
}

pub fn extract_page_metadata(h: &str, base_url_obj: &Url) -> Meta {
    let d = Html::parse_document(h);
    let mut m = extract_nav_metadata_from_doc(&d, base_url_obj);
    m.display_name = title_search_candidates(&d);
    m.alt_titles_list = alt_titles_list(&d);
    m.meta_tags = {
        let t = extract_html_tags(&d, base_url_obj);
        if t.is_empty() {
            extract_page_tags(
                &d,
                &extract_series_title(&d, base_url_obj),
                base_url_obj.host_str().unwrap_or(""),
            )
        } else {
            t
        }
    };
    m.synopsis = extract_html_synopsis(&d);
    m
}

pub fn extract_nav_metadata(h: &str, base_url_obj: &Url) -> Meta {
    let d = Html::parse_document(h);
    extract_nav_metadata_from_doc(&d, base_url_obj)
}

fn extract_nav_metadata_from_doc(d: &Html, base_url_obj: &Url) -> Meta {
    let chap = chapter_number_from_doc(d).or_else(|| {
        extract_chapter_number_str(&percent_decode_str(base_url_obj.path()).decode_utf8_lossy())
    });
    let o = chapter_from_option(d, base_url_obj);
    let nav_element =
        |next_candidate: bool| match select_nav_href(d, base_url_obj, next_candidate, chap) {
            Some((s, u)) if s >= 5 => Some(u),
            y => extract_option_chapters(&o, chap, next_candidate).or(y.map(|x| x.1)),
        };
    Meta {
        series_title: series_title(d),
        chap,
        prev_link: nav_element(false),
        next_link: nav_element(true),
        cover_data: extract_cover_candidates(d, base_url_obj),
        parent_series_url: extract_parent_series_url(d, base_url_obj),
        ..Meta::default()
    }
}

pub async fn extract_neighbor_chapters(
    c: &Client,
    base_url_obj: &Url,
    next_candidate: bool,
    cancel: &CancellationToken,
) -> Option<String> {
    let p = percent_decode_str(base_url_obj.path())
        .decode_utf8_lossy()
        .into_owned();
    let (a, b, _) = match_chapter_number(&p)?;
    let chapter_num: u64 = p[a..b].parse().ok()?;
    let candidate_chap = if next_candidate {
        chapter_num + 1
    } else {
        chapter_num.checked_sub(1)?
    };
    let mut u = base_url_obj.clone();
    u.set_path(&format!(
        "{}{:0w$}{}",
        &p[..a],
        candidate_chap,
        &p[b..],
        w = b - a
    ));
    let t = fetch_html(c, u.as_str(), base_url_obj.as_str(), cancel)
        .await
        .ok()?;
    #[expect(
        clippy::cast_precision_loss,
        reason = "chapter number comparison mirrors main.rs f64"
    )]
    let candidate_f64 = candidate_chap as f64;
    (chapter_number_from_doc(&Html::parse_document(&t)) == Some(candidate_f64))
        .then(|| u.to_string())
}

fn is_pure_chapter_label(s: &str) -> bool {
    let trimmed = s.trim();
    if trimmed.is_empty() {
        return false;
    }
    if trimmed.chars().all(|c| c.is_ascii_digit() || c == '.') {
        return true;
    }
    let norm = normalize_fullwidth_digits(trimmed);
    let (a, b) = chapter_number_regex();
    let step1 = a.replace_all(&norm, "");
    let stripped = b.replace_all(&step1, "");
    let rem: String = stripped.chars().filter(|c| c.is_alphanumeric()).collect();
    extract_chapter_number_str(&norm).is_some() && rem.chars().count() < 2
}

fn visible_element_text(el: ElementRef<'_>) -> String {
    let mut buf = String::new();
    for node in el.descendants() {
        if let Some(t) = node.value().as_text() {
            let mut hidden = false;
            let mut cur = node.parent();
            while let Some(p) = cur {
                if let Some(pe) = ElementRef::wrap(p)
                    && matches!(pe.value().name(), "script" | "style" | "noscript")
                {
                    hidden = true;
                    break;
                }
                if p.id() == el.id() {
                    break;
                }
                cur = p.parent();
            }
            if !hidden {
                buf.push_str(t);
            }
        }
    }
    buf
}

fn is_bad_series_title(s: &str) -> bool {
    let low = s.trim().to_ascii_lowercase();
    low.chars().count() < 2
        || is_pure_chapter_label(s)
        || [
            "server error",
            "not found",
            "404",
            "404 not found",
            "page not found",
            "file or directory not found",
            "file or directory not found.",
            "403 forbidden",
            "access denied",
            "just a moment",
            "登录",
            "login",
            "sign in",
            "目录",
            "目錄",
            "目次",
            "อ่าน",
            "อ่านการ์ตูน",
            "error",
        ]
        .iter()
        .any(|w| low == *w)
}

fn clean_series_title(raw: &str) -> String {
    static LEAD_BRACKET: OnceLock<Regex> = OnceLock::new();
    static LEAD_NOISE: OnceLock<Regex> = OnceLock::new();
    static TRAIL_NOISE: OnceLock<Regex> = OnceLock::new();
    let mut s = raw
        .replace('｜', " | ")
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ");
    let lead_b = LEAD_BRACKET
        .get_or_init(|| Regex::new(r"^\s*[\[【(（][^\]】)）]{1,24}[\]】)）]\s*").unwrap());
    if let Some(m) = lead_b.find(&s)
        && extract_chapter_number_str(m.as_str()).is_some()
        && s[m.end()..].trim().chars().count() >= 2
    {
        s = s[m.end()..].trim().to_owned();
    }
    for sep in [" | ", " / ", " :: ", " — ", " – ", " - "] {
        let parts: Vec<&str> = s
            .split(sep)
            .map(str::trim)
            .filter(|p| !p.is_empty())
            .collect();
        if parts.len() >= 2
            && let Some(good) = parts.iter().find(|p| !is_bad_series_title(p))
        {
            s = (*good).to_owned();
        }
    }
    let under_parts: Vec<&str> = s
        .split('_')
        .map(str::trim)
        .filter(|p| !p.is_empty())
        .collect();
    if under_parts.len() >= 3 {
        if let Some(good) = under_parts.iter().find(|p| !is_bad_series_title(p)) {
            s = (*good).to_owned();
        }
    } else if let Some((head, tail)) = s.split_once('_')
        && extract_chapter_number_str(tail).is_some()
        && head.trim().chars().count() >= 2
    {
        s = head.trim().to_owned();
    }
    let norm = normalize_fullwidth_digits(&s);
    if let Some(m) = chapter_number_regex().0.find(&norm)
        && norm.len() == s.len()
    {
        let before = split_title_segments(&s[..m.start()]);
        let after = split_title_segments(&s[m.end()..]);
        if before.chars().count() >= 2 {
            s = before;
        } else if after.chars().count() >= 2 {
            s = after;
        }
    } else if let Some(m) = chapter_number_regex().1.find(&norm)
        && norm.len() == s.len()
    {
        let before = split_title_segments(&s[..m.start()]);
        if before.chars().count() >= 2 {
            s = before;
        }
    }
    let ln = LEAD_NOISE.get_or_init(|| {
        Regex::new(r"(?i)^(?:đọc truyện tranh|đọc truyện|doc truyen tranh|doc truyen|truyện tranh|truyen tranh|truyện|truyen|อ่านมังงะ\s*เรื่อง|อ่านมังงะ|อ่านการ์ตูน|read)\s+").unwrap()
    });
    let tn = TRAIL_NOISE.get_or_init(|| {
        Regex::new(r"(?i)\s*(?:แปลไทย|ฟรี|online|raw|manga|漫画|漫畫|만화)\s*$").unwrap()
    });
    let cleaned = split_title_segments(&tn.replace_all(&ln.replace_all(&s, ""), ""));
    if cleaned.chars().count() >= 2 {
        cleaned
    } else {
        s.trim().to_owned()
    }
}

fn meta_prop(d: &Html, prop: &str) -> Option<String> {
    let sel = Selector::parse(&format!(r#"meta[property="{prop}" i]"#)).ok()?;
    d.select(&sel)
        .find_map(|e| e.value().attr("content"))
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_owned)
}

fn breadcrumb_labels(d: &Html) -> Vec<String> {
    static BR_LABEL_SEL: OnceLock<Selector> = OnceLock::new();
    let sel = BR_LABEL_SEL.get_or_init(|| {
        Selector::parse(
            r#"[class*="breadcrumb" i] a, [id*="breadcrumb" i] a, nav[aria-label*="breadcrumb" i] a"#,
        )
        .unwrap()
    });
    d.select(sel)
        .map(|el| {
            visible_element_text(el)
                .split_whitespace()
                .collect::<Vec<_>>()
                .join(" ")
        })
        .filter(|s| s.chars().count() >= 2 && !is_bad_series_title(s))
        .collect()
}

fn pick_title_segment_matching_anchors(raw: &str, anchors: &[String]) -> Option<String> {
    let norm = raw
        .replace('｜', " | ")
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ");
    for sep in [" | ", " — ", " – ", " - ", " / ", " :: ", "_", "-"] {
        let parts: Vec<&str> = norm
            .split(sep)
            .map(str::trim)
            .filter(|p| !p.is_empty())
            .collect();
        if parts.len() < 2 {
            continue;
        }
        for part in &parts {
            let clean = clean_series_title(part);
            if is_bad_series_title(&clean) {
                continue;
            }
            let low = clean.to_lowercase();
            if anchors.iter().any(|a| {
                let al = a.to_lowercase();
                al == low || al.contains(&low) || low.contains(&al)
            }) {
                return Some(clean);
            }
        }
    }
    None
}

pub fn extract_series_title(d: &Html, base_url_obj: &Url) -> String {
    let mut anchors = breadcrumb_labels(d);
    let h1_sel = Selector::parse("h1").unwrap();
    let mut h1_candidates = Vec::new();
    for el in d.select(&h1_sel) {
        if is_chrome_ancestor(el) || menu(&el) {
            continue;
        }
        let raw_h1 = visible_element_text(el);
        let c = clean_series_title(&raw_h1);
        if !is_bad_series_title(&c) {
            anchors.push(c.clone());
            h1_candidates.push(c);
        }
    }
    let ld_sel = Selector::parse(r#"script[type="application/ld+json"]"#).unwrap();
    for el in d.select(&ld_sel) {
        let raw = el.text().collect::<String>();
        if let Ok(val) = serde_json::from_str::<Value>(&raw) {
            for item in json_ld_items(&val) {
                let ty = item.get("@type").and_then(Value::as_str).unwrap_or("");
                if matches!(
                    ty,
                    "Book" | "ComicSeries" | "CreativeWorkSeries" | "Article" | "WebPage"
                ) && let Some(name) = item.get("name").and_then(Value::as_str)
                {
                    if let Some(matched) = pick_title_segment_matching_anchors(name, &anchors) {
                        return matched;
                    }
                    let c = clean_series_title(name);
                    if !is_bad_series_title(&c) {
                        return c;
                    }
                }
            }
        }
    }
    if let Some(og) = meta_prop(d, "og:title") {
        if let Some(matched) = pick_title_segment_matching_anchors(&og, &anchors) {
            return matched;
        }
        let c = clean_series_title(&og);
        if !is_bad_series_title(&c) {
            return c;
        }
    }
    if let Some(first_h1) = h1_candidates.into_iter().next() {
        return first_h1;
    }
    let raw_doc_title = element_plain_text(d, "title");
    if let Some(matched) = pick_title_segment_matching_anchors(&raw_doc_title, &anchors) {
        return matched;
    }
    let td = clean_series_title(&series_title(d));
    if !is_bad_series_title(&td) {
        return td;
    }
    let raw_title = clean_series_title(&raw_doc_title);
    if !is_bad_series_title(&raw_title) {
        return raw_title;
    }
    base_url_obj.host_str().unwrap_or("Manga").to_owned()
}

fn json_ld_items(val: &Value) -> Vec<&Value> {
    let mut out = Vec::new();
    match val {
        Value::Object(map) => {
            out.push(val);
            if let Some(graph) = map.get("@graph").and_then(Value::as_array) {
                for item in graph {
                    out.push(item);
                }
            }
        }
        Value::Array(arr) => {
            for item in arr {
                out.push(item);
            }
        }
        _ => {}
    }
    out
}

fn is_noise_tag(meta_tags: &str, title: &str, host: &str) -> bool {
    let low = meta_tags.to_lowercase();
    if meta_tags.chars().count() < 2 || meta_tags.chars().count() > 40 {
        return true;
    }
    if meta_tags
        .chars()
        .all(|c| c.is_ascii_digit() || c.is_whitespace())
    {
        return true;
    }
    if extract_chapter_number_str(meta_tags).is_some() {
        return true;
    }
    if low.starts_with("http://") || low.starts_with("https://") {
        return true;
    }
    if !title.is_empty() && low == title.to_lowercase() {
        return true;
    }
    if !host.is_empty() && low.contains(&host.to_lowercase()) {
        return true;
    }
    [
        "home",
        "manga",
        "comic",
        "read online",
        "trang chủ",
        "đọc truyện",
        "thể loại",
        "danh sách",
        "tất cả",
        "首页",
        "全部",
        "分类",
        "漫画",
        "ホーム",
        "すべて",
        "一覧",
        "ジャンル",
        "タグ",
    ]
    .contains(&low.as_str())
}

fn normalize_tag_candidate(raw: &str) -> String {
    let mut s = raw
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .trim_start_matches('#')
        .trim()
        .to_owned();
    if let Some(idx) = s.rfind(['(', '[']) {
        let tail = s[idx..].trim();
        if tail.chars().any(|c| c.is_ascii_digit()) {
            s = s[..idx].trim().to_owned();
        }
    }
    s
}

fn is_chrome_ancestor(el: ElementRef<'_>) -> bool {
    let mut cur = el.parent();
    while let Some(node) = cur {
        if let Some(elem) = ElementRef::wrap(node)
            && matches!(elem.value().name(), "header" | "nav" | "footer")
        {
            return true;
        }
        cur = node.parent();
    }
    false
}

pub fn extract_page_tags(d: &Html, resolved_series_title: &str, host: &str) -> Vec<String> {
    static LD_SEL: OnceLock<Selector> = OnceLock::new();
    static META_SEL: OnceLock<Selector> = OnceLock::new();
    static TAG_SEL: OnceLock<Selector> = OnceLock::new();
    let mut raw_tags = Vec::new();
    let ld_sel =
        LD_SEL.get_or_init(|| Selector::parse(r#"script[type="application/ld+json"]"#).unwrap());
    for el in d.select(ld_sel) {
        if let Ok(val) = serde_json::from_str::<Value>(&el.text().collect::<String>()) {
            for item in json_ld_items(&val) {
                for key in ["genre", "keywords", "about"] {
                    match item.get(key) {
                        Some(Value::String(s)) => {
                            raw_tags.extend(
                                s.split([',', '、', ';', '，', '；', '|'])
                                    .map(str::to_owned),
                            );
                        }
                        Some(Value::Array(arr)) => {
                            for v in arr {
                                if let Some(s) = v.as_str() {
                                    raw_tags.extend(
                                        s.split([',', '、', ';', '，', '；', '|'])
                                            .map(str::to_owned),
                                    );
                                } else if let Some(s) = v.get("name").and_then(Value::as_str) {
                                    raw_tags.extend(
                                        s.split([',', '、', ';', '，', '；', '|'])
                                            .map(str::to_owned),
                                    );
                                }
                            }
                        }
                        _ => {}
                    }
                }
            }
        }
    }
    let meta_sel = META_SEL.get_or_init(|| {
        Selector::parse(r#"meta[name="keywords" i], meta[property="article:tag" i]"#).unwrap()
    });
    for el in d.select(meta_sel) {
        if let Some(content) = el.value().attr("content") {
            raw_tags.extend(content.split([',', '、', ';']).map(str::to_owned));
        }
    }
    let tag_sel = TAG_SEL.get_or_init(|| {
        Selector::parse(
            r#"a[rel~="tag" i], [class*="genre" i] a, [id*="genre" i] a, [class*="tag" i] a, [id*="tag" i] a, [class*="category" i] a, [id*="category" i] a, a[class*="genre" i], a[class*="tag" i], a[class*="category" i]"#,
        )
        .unwrap()
    });
    for el in d.select(tag_sel) {
        if is_chrome_ancestor(el) {
            continue;
        }
        let text = el.text().collect::<String>();
        raw_tags.extend(
            text.split([',', '、', ';', '，', '；', '|'])
                .map(str::to_owned),
        );
    }
    let mut seen = HashSet::new();
    let mut out = Vec::new();
    for raw in raw_tags {
        let norm = normalize_tag_candidate(&raw);
        if is_noise_tag(&norm, resolved_series_title, host) {
            continue;
        }
        if seen.insert(norm.to_lowercase()) {
            out.push(norm);
            if out.len() >= 24 {
                break;
            }
        }
    }
    out
}

fn chapter_url_signature(u: &Url, fallback_num: Option<f64>) -> String {
    let path = percent_decode_str(u.path()).decode_utf8_lossy();
    let has_chap_query = u.query_pairs().any(|(k, v)| {
        !v.trim().is_empty()
            && matches!(
                k.to_ascii_lowercase().as_str(),
                "episode_no" | "ep" | "chapter" | "chap" | "chuong" | "cid" | "no"
            )
    });
    let series_q: String = if has_chap_query {
        let mut pairs: Vec<String> = u
            .query_pairs()
            .filter_map(|(k, v)| {
                let clean_label = k.to_ascii_lowercase();
                matches!(
                    clean_label.as_str(),
                    "title_no" | "titleid" | "comic_id" | "comicid" | "manga_id" | "mangaid"
                )
                .then(|| format!("{clean_label}={}", v.trim()))
            })
            .collect();
        pairs.sort();
        if pairs.is_empty() {
            String::new()
        } else {
            format!("?{}", pairs.join("&"))
        }
    } else {
        String::new()
    };
    let templated = if has_chap_query {
        let segs: Vec<&str> = path.split('/').filter(|s| !s.is_empty()).collect();
        if segs.len() >= 2
            && matches!(
                segs[segs.len() - 1].to_ascii_lowercase().as_str(),
                "viewer" | "detail" | "read" | "reader"
            )
        {
            let mut out = segs;
            let idx = out.len() - 2;
            out[idx] = "{slug}";
            format!("/{}", out.join("/"))
        } else if let Some((a, b, _)) = match_chapter_number(&path)
            && a < b
        {
            format!("{}{{n}}{}", &path[..a], &path[b..])
        } else {
            path.into_owned()
        }
    } else if let Some((a, b, _)) = match_chapter_number(&path)
        && a < b
    {
        let raw_sig = format!("{}{{n}}{}", &path[..a], &path[b..]);
        Regex::new(r"\d+(?:[.,_-]\d{1,2})?")
            .unwrap()
            .replace_all(&raw_sig, "{n}")
            .into_owned()
    } else if fallback_num.is_some() {
        Regex::new(r"\d+(?:[.,_-]\d{1,2})?")
            .unwrap()
            .replace_all(&path, "{n}")
            .into_owned()
    } else {
        path.into_owned()
    };
    format!("{}{}{}", u.host_str().unwrap_or(""), templated, series_q)
}

fn is_cta_or_noise_chapter_text(s: &str) -> bool {
    let low = s.trim().to_lowercase();
    [
        "đọc từ đầu",
        "đọc mới nhất",
        "đọc tập mới",
        "đọc ngay",
        "read first",
        "read latest",
        "start reading",
        "开始阅读",
        "開始閱讀",
        "阅读第一话",
        "查看第一话",
        "开始看",
        "next chapter",
        "prev chapter",
        "previous chapter",
        "下一集",
        "上一集",
        "下一话",
        "上一话",
        "次の話を読む",
        "前の話を読む",
        "1話から",
        "1話から読む",
        "第1話を読む",
        "第1話を無料で読む",
        "1話を無料で読む",
        "最初から読む",
        "はじめから読む",
        "最新話を読む",
        "無料試し読み",
        "試し読み",
        "thể loại",
        "ยกเลิกการตอบ",
        "อ่านตอนล่าสุด",
    ]
    .iter()
    .any(|w| {
        low == *w
            || (matches!(
                *w,
                "第1話を読む"
                    | "第1話を無料で読む"
                    | "1話を無料で読む"
                    | "1話から読む"
                    | "最初から読む"
                    | "はじめから読む"
                    | "最新話を読む"
                    | "無料試し読み"
                    | "試し読み"
            ) && low.contains(w))
            || (low.starts_with(w) && extract_chapter_number_str(&low).is_none())
    })
}

fn is_promo_or_sidebar_ancestor(el: ElementRef<'_>) -> bool {
    let mut cur = el.parent();
    while let Some(node) = cur {
        if let Some(elem) = ElementRef::wrap(node) {
            let v = elem.value();
            if matches!(v.name(), "header" | "footer" | "aside") {
                return true;
            }
            for attr in ["class", "id"] {
                if let Some(val) = v.attr(attr) {
                    let low = val.to_ascii_lowercase();
                    if [
                        "recommend",
                        "related",
                        "sidebar",
                        "comment",
                        "reply",
                        "popular",
                        "ranking",
                        "other-manga",
                        "more-comic",
                        "suggest",
                    ]
                    .iter()
                    .any(|w| low.contains(w))
                    {
                        return true;
                    }
                }
            }
        }
        cur = node.parent();
    }
    false
}

fn is_other_series_card_ancestor(el: ElementRef<'_>, base_url_obj: &Url) -> bool {
    if is_viewer_or_chapter_url(base_url_obj) {
        return false;
    }
    let title_link_sel =
        Selector::parse(r#"h2 a[href], h3 a[href], h4 a[href], [class*="title" i] a[href]"#)
            .unwrap();
    let any_a_sel = Selector::parse("a[href]").unwrap();
    let base_path_str = base_url_obj.path().trim_end_matches('/');
    let mut cur = el.parent();
    for _ in 0..4 {
        let Some(node) = cur else {
            break;
        };
        if let Some(elem) = ElementRef::wrap(node)
            && matches!(elem.value().name(), "li" | "div" | "article" | "dd")
            && elem.select(&any_a_sel).count() <= 8
        {
            for link in elem.select(&title_link_sel) {
                if link.id() == el.id() {
                    continue;
                }
                let Some(href) = link.value().attr("href") else {
                    continue;
                };
                let Some(u_str) = resolve_relative_url(base_url_obj, href) else {
                    continue;
                };
                let Ok(cand) = Url::parse(&u_str) else {
                    continue;
                };
                if cand.path().trim_end_matches('/') != base_path_str
                    && is_valid_series_candidate(&cand, base_url_obj)
                {
                    return true;
                }
            }
        }
        cur = node.parent();
    }
    false
}

fn is_series_card_badge_text(text: &str) -> bool {
    let low = text.to_lowercase();
    low.contains("話無料")
        || low.contains("話(完)")
        || low.contains("화(완)")
        || low.contains("話公開")
        || low.contains("無料増量")
        || low.contains("기다리면 무료")
}

pub fn extract_chapter_list(d: &Html, base_url_obj: &Url) -> Vec<FoundChapter> {
    extract_chapter_list_preferred(d, base_url_obj, None)
}

pub fn extract_chapter_list_from_html(html: &str, base_url: &Url) -> Vec<FoundChapter> {
    let dom_chaps = extract_chapter_list_preferred(&Html::parse_document(html), base_url, None);
    let json_chaps = extract_chapters_from_embedded_json(html, base_url, None);
    merge_richer_chapters(dom_chaps, json_chaps, base_url)
}

#[expect(
    clippy::too_many_lines,
    reason = "extracts and deduplicates chapter links while filtering sibling series cards and prioritizing real labels"
)]
pub fn extract_chapter_list_preferred(
    d: &Html,
    base_url_obj: &Url,
    preferred_chap: Option<&Url>,
) -> Vec<FoundChapter> {
    static CHAP_SEL: OnceLock<Selector> = OnceLock::new();
    let series_shape = (!is_viewer_or_chapter_url(base_url_obj))
        .then(|| chapter_url_signature(base_url_obj, Some(1.0)));
    let preferred_shape = preferred_chap.map(|u| chapter_url_signature(u, Some(1.0)));
    let sel = CHAP_SEL.get_or_init(|| {
        Selector::parse("a[href], a[data-href], a[data-hreflink], a[data-url], [data-chapter-url]")
            .unwrap()
    });
    let mut groups: BTreeMap<String, Vec<(bool, FoundChapter)>> = BTreeMap::new();
    let mut unnumbered: BTreeMap<String, Vec<(bool, String, String)>> = BTreeMap::new();
    for e in d.select(sel) {
        if is_promo_or_sidebar_ancestor(e) || is_other_series_card_ancestor(e, base_url_obj) {
            continue;
        }
        let v = e.value();
        let Some(href) = v
            .attr("href")
            .map(str::trim)
            .filter(|s| {
                !s.is_empty()
                    && !s.starts_with('#')
                    && !s.to_ascii_lowercase().starts_with("javascript:")
            })
            .or_else(|| v.attr("data-hreflink").map(str::trim))
            .or_else(|| v.attr("data-href").map(str::trim))
            .or_else(|| v.attr("data-url").map(str::trim))
            .or_else(|| v.attr("data-chapter-url").map(str::trim))
            .filter(|s| !s.is_empty())
        else {
            continue;
        };
        let Some(u_str) = resolve_relative_url(base_url_obj, href) else {
            continue;
        };
        let Ok(u) = Url::parse(&u_str) else {
            continue;
        };
        if file_stem_prefix(&u) != file_stem_prefix(base_url_obj)
            || (u.path() == base_url_obj.path() && u.query() == base_url_obj.query())
        {
            continue;
        }
        if u.path().split('/').any(|s| {
            matches!(
                s.to_ascii_lowercase().as_str(),
                "auth" | "oauth" | "login" | "signin" | "signup" | "register" | "logout"
            )
        }) {
            continue;
        }
        let mut text = visible_element_text(e)
            .split_whitespace()
            .collect::<Vec<_>>()
            .join(" ");
        if (text.is_empty() || extract_chapter_number_str(&text).is_none())
            && let Some(ttl) = v.attr("title").map(str::trim).filter(|s| !s.is_empty())
            && (text.is_empty() || extract_chapter_number_str(ttl).is_some())
        {
            text = ttl.split_whitespace().collect::<Vec<_>>().join(" ");
        }
        let decoded_path = percent_decode_str(u.path()).decode_utf8_lossy();
        if is_series_card_badge_text(&text) && extract_chapter_number_str(&decoded_path).is_none() {
            continue;
        }
        if is_cta_or_noise_chapter_text(&text)
            && extract_chapter_number_str(&decoded_path).is_none()
        {
            continue;
        }
        let num = extract_chapter_number_str(&text)
            .or_else(|| extract_chapter_number_str(&decoded_path))
            .or_else(|| u.query().and_then(extract_chapter_number_str));
        let Some(n) = num else {
            let low_t = text.to_lowercase();
            let looks_special = [
                "完结",
                "完結",
                "最终话",
                "最終話",
                "大结局",
                "大結局",
                "番外",
                "特别篇",
                "特別篇",
                "预告",
                "預告",
                "序章",
                "序幕",
                "prologue",
                "epilogue",
                "extra",
                "special",
                "final",
                "oneshot",
            ]
            .iter()
            .any(|k| low_t.contains(k));
            let is_viewer_ep = is_viewer_or_chapter_url(&u)
                && !text.is_empty()
                && text.chars().count() <= 120
                && !is_chrome_ancestor(e);
            if (looks_special && !text.is_empty()) || is_viewer_ep {
                let key = chapter_url_signature(&u, Some(1.0));
                unnumbered
                    .entry(key)
                    .or_default()
                    .push((!is_chrome_ancestor(e), u_str, text));
            }
            continue;
        };
        let chap_num_in_path = extract_chapter_number_str(&decoded_path);
        let key = chapter_url_signature(&u, Some(n));
        if series_shape.as_deref() == Some(key.as_str())
            && !is_viewer_or_chapter_url(&u)
            && chap_num_in_path.is_none()
        {
            continue;
        }
        let display_name = if text.is_empty() || is_cta_or_noise_chapter_text(&text) {
            format!("Chapter {n}")
        } else {
            text
        };
        groups.entry(key).or_default().push((
            !is_chrome_ancestor(e),
            FoundChapter {
                url: u_str,
                display_name,
                chapter_num: Some(n),
            },
        ));
    }

    for (key, extras) in unnumbered {
        if let Some(slot_items) = groups.get_mut(&key) {
            let mut max_n = slot_items
                .iter()
                .filter_map(|(_, ch)| ch.chapter_num)
                .fold(0.0_f64, f64::max);
            for (ok_area, u_str, text) in extras {
                let norm = u_str.trim_end_matches('/');
                if slot_items
                    .iter()
                    .any(|(_, ch)| ch.url.trim_end_matches('/') == norm)
                {
                    continue;
                }
                let low = text.to_lowercase();
                let assigned = if ["预告", "預告", "序章", "序幕", "prologue", "プロローグ"]
                    .iter()
                    .any(|k| low.contains(k))
                {
                    0.0
                } else {
                    max_n += 1.0;
                    max_n
                };
                slot_items.push((
                    ok_area,
                    FoundChapter {
                        url: u_str,
                        display_name: text,
                        chapter_num: Some(assigned),
                    },
                ));
            }
        } else if extras.len() >= 3 {
            let mut seen_u = HashSet::new();
            let mut seq = 0.0_f64;
            let mut created = Vec::new();
            for (ok_area, u_str, text) in extras {
                let norm = u_str.trim_end_matches('/').to_owned();
                if !seen_u.insert(norm) {
                    continue;
                }
                seq += 1.0;
                created.push((
                    ok_area,
                    FoundChapter {
                        url: u_str,
                        display_name: text,
                        chapter_num: Some(seq),
                    },
                ));
            }
            if created.len() >= 3 {
                groups.insert(key, created);
            }
        }
    }

    let mut best_anchors: Vec<FoundChapter> = groups
        .into_iter()
        .map(|(key, items)| {
            let mut by_url: BTreeMap<String, (usize, bool, FoundChapter)> = BTreeMap::new();
            let mut order = 0_usize;
            for (ok_area, item) in items {
                let norm = item.url.trim_end_matches('/').to_owned();
                let new_has_num = extract_chapter_number_str(&item.display_name).is_some()
                    && !item.display_name.starts_with("Chapter ")
                    && !is_cta_or_noise_chapter_text(&item.display_name);
                if let Some(slot) = by_url.get_mut(&norm) {
                    let old_generic = slot.2.display_name.starts_with("Chapter ")
                        || is_cta_or_noise_chapter_text(&slot.2.display_name);
                    if old_generic && new_has_num {
                        slot.2.display_name = item.display_name;
                    }
                    if ok_area {
                        slot.1 = true;
                    }
                } else {
                    by_url.insert(norm, (order, ok_area, item));
                    order += 1;
                }
            }
            let mut entries: Vec<(usize, bool, FoundChapter)> = by_url.into_values().collect();
            entries.sort_by_key(|x| x.0);
            let non_chrome = entries.iter().filter(|x| x.1).count();
            let matches_pref = preferred_shape.as_deref() == Some(key.as_str());
            let list: Vec<FoundChapter> = entries.into_iter().map(|x| x.2).collect();
            (matches_pref, non_chrome, list)
        })
        .max_by_key(|(matches_pref, non_chrome, list)| (*matches_pref, *non_chrome, list.len()))
        .map(|(_, _, list)| list)
        .unwrap_or_default();

    let opt_list: Vec<FoundChapter> = {
        let mut seen = HashSet::new();
        chapter_from_option(d, base_url_obj)
            .into_iter()
            .filter_map(|(n, u)| {
                seen.insert(u.trim_end_matches('/').to_owned())
                    .then(|| FoundChapter {
                        url: u,
                        display_name: format!("Chapter {n}"),
                        chapter_num: Some(n),
                    })
            })
            .collect()
    };

    if opt_list.len() > best_anchors.len() {
        best_anchors = opt_list;
    }
    best_anchors.sort_by(|a, b| match (a.chapter_num, b.chapter_num) {
        (Some(x), Some(y)) => x.total_cmp(&y),
        _ => std::cmp::Ordering::Equal,
    });
    best_anchors
}

async fn walk_chapter_direction(
    c: &Client,
    start_url: &Url,
    first_link: Option<String>,
    forward: bool,
    started: std::time::Instant,
    cancel: &CancellationToken,
) -> Vec<FoundChapter> {
    let mut visited = HashSet::new();
    visited.insert(start_url.as_str().trim_end_matches('/').to_owned());
    let mut collected = Vec::new();
    let mut cur_url = first_link;
    let mut hops = 0_usize;
    while let Some(u_str) = cur_url.take() {
        if cancel.is_cancelled()
            || hops >= 120
            || started.elapsed() > std::time::Duration::from_secs(7)
        {
            break;
        }
        let norm = u_str.trim_end_matches('/').to_owned();
        if !visited.insert(norm) {
            break;
        }
        hops += 1;
        let Ok(u) = Url::parse(&u_str) else { break };
        let Ok(Ok(h)) = tokio::time::timeout(
            std::time::Duration::from_secs(3),
            fetch_html(c, u.as_str(), start_url.as_str(), cancel),
        )
        .await
        else {
            break;
        };
        let mut m = extract_nav_metadata(&h, &u);
        let next_step = if forward {
            if m.next_link.is_none() {
                m.next_link = extract_neighbor_chapters(c, &u, true, cancel).await;
            }
            m.next_link
        } else {
            if m.prev_link.is_none() {
                m.prev_link = extract_neighbor_chapters(c, &u, false, cancel).await;
            }
            m.prev_link
        };
        collected.push(FoundChapter {
            url: u_str,
            display_name: m
                .chap
                .map_or_else(|| m.series_title.clone(), |n| format!("Chapter {n}")),
            chapter_num: m.chap,
        });
        cur_url = next_step;
    }
    if !forward {
        collected.reverse();
    }
    collected
}

pub async fn walk_chapter_links(
    c: &Client,
    start_url: &Url,
    start_html: &str,
    cancel: &CancellationToken,
) -> Vec<FoundChapter> {
    let start_meta = extract_nav_metadata(start_html, start_url);
    let start_item = FoundChapter {
        url: start_url.to_string(),
        display_name: start_meta.chap.map_or_else(
            || start_meta.series_title.clone(),
            |n| format!("Chapter {n}"),
        ),
        chapter_num: start_meta.chap,
    };

    let started = std::time::Instant::now();
    let (backward, forward) = tokio::join!(
        walk_chapter_direction(c, start_url, start_meta.prev_link, false, started, cancel),
        walk_chapter_direction(c, start_url, start_meta.next_link, true, started, cancel),
    );

    let mut all = backward;
    all.push(start_item);
    all.extend(forward);
    all
}

fn is_spa_shell(html: &str) -> bool {
    crate::url_manga::is_spa_shell_html(html)
}

async fn is_chapter_document(
    c: &Client,
    html: &str,
    base_url_obj: &Url,
    cancel: &CancellationToken,
) -> Option<Vec<String>> {
    let current_chap_num = {
        let d = Html::parse_document(html);
        chapter_number_from_doc(&d).or_else(|| {
            extract_chapter_number_str(&percent_decode_str(base_url_obj.path()).decode_utf8_lossy())
        })
    };
    let max_k = if is_spa_shell(html) { 2_usize } else { 3_usize };
    for k in 0..max_k {
        let raw = match k {
            0 => extract_layer_html(html, base_url_obj),
            1 => extract_layer_raw(html, base_url_obj),
            _ => extract_layer_linked(c, html, base_url_obj, cancel).await,
        };
        if let Some(g) = has_valid_image_group(
            c,
            select_image_groups(raw, current_chap_num, false),
            base_url_obj.as_str(),
            cancel,
        )
        .await
        {
            return Some(g);
        }
    }
    None
}

async fn probe_sample_image_dims(
    c: &Client,
    u: &str,
    rf: &str,
    cancel: &CancellationToken,
) -> Option<(usize, usize)> {
    if cancel.is_cancelled() {
        return None;
    }
    let b = tokio::time::timeout(
        std::time::Duration::from_millis(2_500),
        fetch_bytes(c, u, rf, cancel),
    )
    .await
    .ok()
    .flatten()?;
    detect_image_extension(&b)?;
    imagesize::blob_size(&b)
        .ok()
        .filter(|s| s.width >= 300 && s.height >= 300)
        .map(|s| (s.width, s.height))
}

async fn has_valid_image_group(
    c: &Client,
    groups: Vec<Vec<String>>,
    rf: &str,
    cancel: &CancellationToken,
) -> Option<Vec<String>> {
    for g in groups {
        if g.len() < MIN_PAGE_COUNT {
            continue;
        }
        if cancel.is_cancelled() {
            return None;
        }
        let (first, mid) = tokio::join!(
            probe_sample_image_dims(c, &g[0], rf, cancel),
            probe_sample_image_dims(c, &g[g.len() / 2], rf, cancel),
        );
        let (Some(d1), Some(d2)) = (first, mid) else {
            continue;
        };
        let sampled_dims = [d1, d2];
        let ok = !sampled_dims.iter().all(|&(w, h)| is_promo_card_size(w, h));
        if ok {
            return Some(g);
        }
    }
    None
}

fn is_non_chapter_json_key(key: &str) -> bool {
    let low = key.to_ascii_lowercase();
    [
        "recommend",
        "related",
        "similar",
        "suggest",
        "collection",
        "popular",
        "trending",
        "ranking",
        "author_work",
        "other_manga",
        "more_like",
        "sidebar",
        "comment",
        "review",
        "genre",
        "tag",
        "group",
        "creator",
        "user",
        "banner",
        "promo",
        "route",
        "magazine",
        "categor",
        "product",
        "variant",
        "bookshelf",
        "wishlist",
        "campaign",
        "checklist",
        "recent_update",
        "personalized",
        "following",
        "search_result",
    ]
    .iter()
    .any(|k| low.contains(k))
}

fn is_non_chapter_array_key(key: &str) -> bool {
    let low = key.to_ascii_lowercase();
    matches!(
        low.as_str(),
        "works"
            | "official_works"
            | "recommended_works"
            | "related_works"
            | "series"
            | "series_list"
            | "mangas"
            | "manga_list"
            | "comics"
            | "comic_list"
            | "titles"
            | "magazines"
            | "products"
            | "variants"
            | "banners"
            | "categories"
    )
}

fn is_chapter_key_hint(key: &str) -> bool {
    let low = key.to_ascii_lowercase();
    if [
        "latestchapter",
        "latest_chapter",
        "finalchapter",
        "final_chapter",
        "haschapters",
        "has_chapters",
        "chaptercount",
        "chapter_count",
        "chapterscount",
        "chapters_count",
        "firstchapterurl",
        "first_chapter_url",
        "latestchapterurl",
        "latest_chapter_url",
        "chapterupdated",
        "chapter_updated",
        "latestvolume",
        "latest_volume",
        "finalvolume",
        "final_volume",
        "last_story",
        "laststory",
        "first_story",
        "firststory",
        "latest_story",
        "lateststory",
        "latest_episode",
        "latestepisode",
        "stories_count",
        "storiescount",
        "episodes_count",
        "episodescount",
        "read_start_at",
        "updated_at",
        "created_at",
    ]
    .iter()
    .any(|k| low.contains(k))
    {
        return false;
    }
    [
        "chapter",
        "chap",
        "episode",
        "ep",
        "volume",
        "vol",
        "story",
        "stories",
        "issue",
        "章",
        "話",
        "话",
        "화",
        "chương",
        "chuong",
        "ตอน",
    ]
    .iter()
    .any(|k| low.contains(k) || key.contains(k))
}

fn extract_json_str(obj: &serde_json::Map<String, Value>, keys: &[&str]) -> Option<String> {
    for k in keys {
        if let Some(v) = obj.get(*k) {
            if let Some(s) = v.as_str() {
                let t = s.trim();
                if !t.is_empty() {
                    return Some(t.to_owned());
                }
            } else if let Some(n) = v.as_i64() {
                return Some(n.to_string());
            } else if let Some(n) = v.as_u64() {
                return Some(n.to_string());
            }
        }
    }
    None
}

fn extract_json_f64(obj: &serde_json::Map<String, Value>, keys: &[&str]) -> Option<f64> {
    for k in keys {
        if let Some(v) = obj.get(*k) {
            if let Some(f) = v.as_f64()
                && f.is_finite()
                && (0.0..=50_000.0).contains(&f)
            {
                return Some(f);
            }
            if let Some(s) = v.as_str() {
                if let Ok(f) = s.trim().parse::<f64>()
                    && f.is_finite()
                    && (0.0..=50_000.0).contains(&f)
                {
                    return Some(f);
                }
                if let Some(n) = extract_chapter_number_str(s) {
                    return Some(n);
                }
            }
        }
    }
    None
}

fn synthesize_chapter_url_from_id(
    base: &Url,
    current_chap: Option<&Url>,
    id_or_slug: &str,
) -> Option<String> {
    let raw = id_or_slug.trim();
    if raw.is_empty() {
        return None;
    }
    if raw.starts_with("http://") || raw.starts_with("https://") || raw.starts_with('/') {
        let joined = resolve_relative_url(base, raw)?;
        let parsed = Url::parse(&joined).ok()?;
        return (file_stem_prefix(&parsed) == file_stem_prefix(base)).then_some(joined);
    }
    let anchor = current_chap.unwrap_or(base);
    let segs: Vec<&str> = anchor.path().split('/').filter(|s| !s.is_empty()).collect();
    if segs.is_empty() {
        return None;
    }
    let last = *segs.last()?;
    let mut candidate = anchor.clone();
    candidate.set_fragment(None);
    if let Some((a, b, _)) = match_chapter_number(last)
        && raw.chars().all(|c| c.is_ascii_digit() || c == '.')
    {
        let replaced_last = format!("{}{}{}", &last[..a], raw, &last[b..]);
        let mut new_segs: Vec<String> = segs[..segs.len() - 1]
            .iter()
            .map(|s| (*s).to_owned())
            .collect();
        new_segs.push(replaced_last);
        candidate.set_path(&format!("/{}", new_segs.join("/")));
        return Some(candidate.to_string());
    }
    let last_looks_id = last
        .chars()
        .all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.'))
        && (last.chars().any(|c| c.is_ascii_digit()) || last.len() >= 6);
    if last_looks_id && !raw.contains('/') && !raw.contains(' ') {
        let mut new_segs: Vec<String> = segs[..segs.len() - 1]
            .iter()
            .map(|s| (*s).to_owned())
            .collect();
        new_segs.push(raw.to_owned());
        candidate.set_path(&format!("/{}", new_segs.join("/")));
        return Some(candidate.to_string());
    }
    None
}

const JSON_CHAPTER_EXPLICIT_URL_KEYS: &[&str] = &[
    "url",
    "href",
    "link",
    "permalink",
    "viewerUrl",
    "viewer_url",
    "viewerUri",
    "viewer_uri",
    "viewerPath",
    "viewer_path",
    "episodeUrl",
    "episode_url",
    "episodeUri",
    "episode_uri",
    "episodePath",
    "episode_path",
    "chapterUrl",
    "chapter_url",
    "chapterPath",
    "chapter_path",
    "storyUrl",
    "story_url",
    "storyPath",
    "story_path",
    "readUrl",
    "read_url",
    "readPath",
    "read_path",
    "canonicalUri",
    "canonical_uri",
    "path",
    "uri",
];

const JSON_CHAPTER_WRAPPER_KEYS: &[&str] = &[
    "episode",
    "chapter",
    "story",
    "readable_product",
    "readableProduct",
    "node",
    "attributes",
    "item",
];

fn unwrap_chapter_item_obj(
    obj: &serde_json::Map<String, Value>,
) -> Option<&serde_json::Map<String, Value>> {
    let has_direct_url_or_title = extract_json_str(obj, JSON_CHAPTER_EXPLICIT_URL_KEYS).is_some()
        || extract_json_str(obj, JSON_CHAPTER_TITLE_KEYS).is_some();
    if !has_direct_url_or_title {
        for wk in JSON_CHAPTER_WRAPPER_KEYS {
            if let Some(inner) = obj.get(*wk).and_then(Value::as_object) {
                return Some(inner);
            }
        }
        if let Some(state) = obj
            .get("state")
            .or_else(|| obj.get("status"))
            .and_then(Value::as_str)
            && matches!(
                state.to_ascii_lowercase().as_str(),
                "not_publishing" | "unpublished" | "unavailable" | "deleted"
            )
        {
            return None;
        }
    }
    Some(obj)
}

fn looks_like_series_card_obj(obj: &serde_json::Map<String, Value>) -> bool {
    const SERIES_CARD_KEYS: &[&str] = &[
        "author",
        "authors",
        "artist",
        "like_count",
        "likeCount",
        "is_new_work",
        "isNewWork",
        "stories_count",
        "storiesCount",
        "episodes_count",
        "episodesCount",
        "chapters_count",
        "chaptersCount",
        "last_story_read_start_at",
        "lastStoryReadStartAt",
        "synopsis",
        "genres",
        "tags",
    ];
    SERIES_CARD_KEYS.iter().any(|k| obj.contains_key(*k))
}

const JSON_CHAPTER_FALLBACK_REF_KEYS: &[&str] = &[
    "chapter_slug",
    "chapterSlug",
    "slug",
    "readable_product_id",
    "readableProductId",
    "episodeId",
    "episode_id",
    "chapterId",
    "chapter_id",
    "storyId",
    "story_id",
    "uuid",
    "cid",
    "id",
];

const JSON_CHAPTER_TITLE_KEYS: &[&str] = &[
    "title",
    "name",
    "numbering_title",
    "numberingTitle",
    "displayTitle",
    "display_title",
    "episodeTitle",
    "episode_title",
    "episodeName",
    "episode_name",
    "chapterTitle",
    "chapter_title",
    "chapterName",
    "chapter_name",
    "label",
    "subject",
    "subtitle",
    "subTitle",
    "sub_title",
];

const JSON_CHAPTER_NUM_KEYS: &[&str] = &[
    "chapterNumber",
    "chapter_number",
    "chapterNum",
    "chapter_num",
    "chapterNo",
    "chapter_no",
    "episodeNumber",
    "episode_number",
    "episodeNum",
    "episode_num",
    "episodeNo",
    "episode_no",
    "storyNumber",
    "story_number",
    "storyNo",
    "story_no",
    "number",
    "chapter",
    "chap",
    "episode",
    "ep",
    "seq",
    "order",
    "sortOrder",
    "sort_order",
    "index",
    "no",
    "num",
    "volume",
];

fn format_chapter_num_token(n: f64) -> String {
    if n.fract().abs() < 1e-6 {
        format!("{:.0}", n.round())
    } else {
        let s = format!("{n:.4}");
        s.trim_end_matches('0').trim_end_matches('.').to_owned()
    }
}

#[expect(
    clippy::too_many_lines,
    reason = "parses chapter arrays from diverse JSON shapes including opaque IDs and unnumbered Japanese titles"
)]
fn parse_chapter_array_from_json(
    arr: &[Value],
    parent_key: &str,
    base: &Url,
    current_chap: Option<&Url>,
) -> Option<(usize, Vec<FoundChapter>)> {
    if arr.is_empty() || arr.len() > 5000 || is_non_chapter_array_key(parent_key) {
        return None;
    }
    let series_shape =
        (!is_viewer_or_chapter_url(base)).then(|| chapter_url_signature(base, Some(1.0)));
    let mut out = Vec::new();
    let parent_hint = is_chapter_key_hint(parent_key);
    let mut key_hint_hits = 0_usize;
    let mut fallback_seq = 0_u32;
    for item in arr {
        let Some(raw_obj) = item.as_object() else {
            continue;
        };
        let Some(obj) = unwrap_chapter_item_obj(raw_obj) else {
            continue;
        };
        let obj_has_hint = obj.keys().any(|k| is_chapter_key_hint(k))
            || raw_obj.keys().any(|k| is_chapter_key_hint(k));
        if obj_has_hint {
            key_hint_hits += 1;
        }
        let title = extract_json_str(obj, JSON_CHAPTER_TITLE_KEYS).unwrap_or_default();
        let explicit_num = extract_json_f64(obj, JSON_CHAPTER_NUM_KEYS)
            .or_else(|| extract_chapter_number_str(&title));
        let explicit_ref = extract_json_str(obj, JSON_CHAPTER_EXPLICIT_URL_KEYS);
        if explicit_ref.is_none() && looks_like_series_card_obj(obj) {
            continue;
        }
        let template_last = current_chap
            .unwrap_or(base)
            .path()
            .split('/')
            .rfind(|s| !s.is_empty());
        let template_is_opaque_id = template_last.is_some_and(|seg| {
            let pure_long_digits = seg.len() >= 5 && seg.chars().all(|c| c.is_ascii_digit());
            let non_num_id = match_chapter_number(seg).is_none()
                && seg.len() >= 6
                && seg
                    .chars()
                    .all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_'))
                && seg.chars().any(|c| c.is_ascii_digit());
            pure_long_digits || non_num_id
        });
        let resolved = if let Some(ref raw_ref) = explicit_ref {
            synthesize_chapter_url_from_id(base, current_chap, raw_ref)
        } else if let Some(n) = explicit_num {
            let num_token = format_chapter_num_token(n);
            let num_in_template =
                !template_is_opaque_id && template_last.and_then(match_chapter_number).is_some();
            if num_in_template {
                synthesize_chapter_url_from_id(base, current_chap, &num_token)
            } else {
                let by_fallback = extract_json_str(obj, JSON_CHAPTER_FALLBACK_REF_KEYS)
                    .filter(|r| {
                        !template_is_opaque_id
                            || r.starts_with('/')
                            || r.starts_with("http://")
                            || r.starts_with("https://")
                            || r.len() >= 5
                    })
                    .and_then(|r| synthesize_chapter_url_from_id(base, current_chap, &r));
                if by_fallback.is_some() || template_is_opaque_id {
                    by_fallback
                } else {
                    synthesize_chapter_url_from_id(base, current_chap, &num_token)
                }
            }
        } else {
            extract_json_str(obj, JSON_CHAPTER_FALLBACK_REF_KEYS)
                .filter(|r| {
                    !template_is_opaque_id
                        || r.starts_with('/')
                        || r.starts_with("http://")
                        || r.starts_with("https://")
                        || r.len() >= 5
                })
                .and_then(|r| synthesize_chapter_url_from_id(base, current_chap, &r))
        };
        let Some(resolved) = resolved else {
            continue;
        };
        let parsed_resolved = Url::parse(&resolved).ok();
        let resolved_is_viewer = parsed_resolved
            .as_ref()
            .is_some_and(is_viewer_or_chapter_url);
        let num = explicit_num
            .or_else(|| extract_chapter_number_str(&resolved))
            .or_else(|| {
                if (parent_hint || obj_has_hint || resolved_is_viewer)
                    && !title.is_empty()
                    && !is_cta_or_noise_chapter_text(&title)
                {
                    fallback_seq = fallback_seq.saturating_add(1);
                    Some(f64::from(fallback_seq))
                } else {
                    None
                }
            });
        let Some(n) = num else {
            continue;
        };
        if let (Some(s_shape), Some(parsed_u)) = (series_shape.as_deref(), parsed_resolved.as_ref())
        {
            let decoded_p = percent_decode_str(parsed_u.path()).decode_utf8_lossy();
            if !resolved_is_viewer
                && extract_chapter_number_str(&decoded_p).is_none()
                && chapter_url_signature(parsed_u, Some(n)) == s_shape
            {
                continue;
            }
        }
        if !(parent_hint
            || obj_has_hint
            || resolved_is_viewer
            || extract_chapter_number_str(&title).is_some()
            || extract_chapter_number_str(&resolved).is_some())
        {
            continue;
        }
        let label = if title.is_empty() || is_cta_or_noise_chapter_text(&title) {
            format!("Chapter {n}")
        } else {
            title
        };
        out.push(FoundChapter {
            url: resolved,
            display_name: label,
            chapter_num: Some(n),
        });
    }
    let validated = validate_and_normalize_chapters(out, base);
    if validated.is_empty() {
        return None;
    }
    let score = validated.len() * 10 + usize::from(parent_hint) * 25 + key_hint_hits.min(20);
    Some((score, validated))
}

fn walk_json_for_chapters(
    val: &Value,
    parent_key: &str,
    depth: usize,
    base: &Url,
    current_chap: Option<&Url>,
    best: &mut Option<(usize, Vec<FoundChapter>)>,
) {
    if depth > 14 {
        return;
    }
    match val {
        Value::Array(arr) => {
            if let Some(cand) = parse_chapter_array_from_json(arr, parent_key, base, current_chap)
                && best.as_ref().is_none_or(|(s, _)| cand.0 > *s)
            {
                *best = Some(cand);
            }
            for item in arr.iter().take(64) {
                walk_json_for_chapters(item, parent_key, depth + 1, base, current_chap, best);
            }
        }
        Value::Object(map) => {
            for (k, v) in map {
                if is_non_chapter_json_key(k) {
                    continue;
                }
                walk_json_for_chapters(v, k, depth + 1, base, current_chap, best);
            }
        }
        _ => {}
    }
}

fn extract_balanced_json_after(src: &str, start: usize) -> Option<&str> {
    let bytes = src.as_bytes();
    let mut i = start;
    while i < bytes.len() && bytes[i].is_ascii_whitespace() {
        i += 1;
    }
    if i >= bytes.len() || (bytes[i] != b'{' && bytes[i] != b'[') {
        return None;
    }
    let open = bytes[i];
    let close = if open == b'{' { b'}' } else { b']' };
    let begin = i;
    let mut depth = 0_i32;
    let mut in_str = false;
    let mut esc = false;
    while i < bytes.len() {
        let b = bytes[i];
        if in_str {
            if esc {
                esc = false;
            } else if b == b'\\' {
                esc = true;
            } else if b == b'"' {
                in_str = false;
            }
        } else if b == b'"' {
            in_str = true;
        } else if b == open {
            depth += 1;
        } else if b == close {
            depth -= 1;
            if depth == 0 {
                return Some(&src[begin..=i]);
            }
        }
        i += 1;
    }
    None
}

pub fn extract_chapters_from_embedded_json(
    html: &str,
    base: &Url,
    current_chap: Option<&Url>,
) -> Vec<FoundChapter> {
    let doc = Html::parse_document(html);
    extract_chapters_from_embedded_json_doc(&doc, base, current_chap)
}

fn extract_chapters_from_embedded_json_doc(
    doc: &Html,
    base: &Url,
    current_chap: Option<&Url>,
) -> Vec<FoundChapter> {
    static STATE_RE: OnceLock<Regex> = OnceLock::new();
    static JSON_SEL: OnceLock<Selector> = OnceLock::new();
    static SCRIPT_SEL: OnceLock<Selector> = OnceLock::new();
    let state_re = STATE_RE.get_or_init(|| {
        Regex::new(
            r#"(?:window\.[A-Za-z0-9_$]*STATE[A-Za-z0-9_$]*|window\.__NUXT__|window\.__APOLLO_STATE__|__INITIAL_DATA__|__PRELOADED_STATE__|data\s*:\s*)\s*=?"#,
        )
        .unwrap()
    });
    let mut best: Option<(usize, Vec<FoundChapter>)> = None;
    let json_sel = JSON_SEL.get_or_init(|| {
        Selector::parse(
            r#"script[type="application/json" i], script[type="text/json" i][data-value], script#__NEXT_DATA__, script#__NUXT_DATA__, script[data-sveltekit-fetched]"#,
        )
        .unwrap()
    });
    for el in doc.select(json_sel) {
        let raw = el
            .value()
            .attr("data-value")
            .map_or_else(|| el.text().collect::<String>(), str::to_owned);
        let trimmed = raw.trim();
        if trimmed.len() < 16 {
            continue;
        }
        if let Ok(val) = serde_json::from_str::<Value>(trimmed) {
            walk_json_for_chapters(&val, "root", 0, base, current_chap, &mut best);
        }
    }
    let script_sel = SCRIPT_SEL.get_or_init(|| Selector::parse("script:not([src])").unwrap());
    for el in doc.select(script_sel) {
        let raw = el.text().collect::<String>();
        if raw.len() < 32 || raw.len() > 2_000_000 {
            continue;
        }
        for m in state_re.find_iter(&raw) {
            if let Some(blob) = extract_balanced_json_after(&raw, m.end())
                && let Ok(val) = serde_json::from_str::<Value>(blob)
            {
                walk_json_for_chapters(&val, "state", 0, base, current_chap, &mut best);
            }
        }
    }
    best.map(|(_, list)| list).unwrap_or_default()
}

fn replace_query_param(base: &Url, remove_keys: &[&str], key: &str, val: &str) -> String {
    let mut next_u = base.clone();
    let pairs: Vec<(String, String)> = next_u
        .query_pairs()
        .filter(|(k, _)| !remove_keys.contains(&k.as_ref()))
        .map(|(k, v)| (k.into_owned(), v.into_owned()))
        .collect();
    let mut ser = url::form_urlencoded::Serializer::new(String::new());
    for (k, v) in pairs {
        ser.append_pair(&k, &v);
    }
    ser.append_pair(key, val);
    next_u.set_query(Some(&ser.finish()));
    next_u.to_string()
}

fn next_pagination_url_in_obj(
    api_url: &str,
    parsed_api: &Url,
    obj: &serde_json::Map<String, Value>,
) -> Option<String> {
    for key in [
        "next",
        "nextUrl",
        "next_url",
        "nextPageUrl",
        "next_page_url",
    ] {
        if let Some(next_str) = obj.get(key).and_then(Value::as_str).map(str::trim)
            && !next_str.is_empty()
            && let Some(joined) = resolve_relative_url(parsed_api, next_str)
            && joined != api_url
        {
            return Some(joined);
        }
    }
    let has_more = obj
        .get("hasMore")
        .or_else(|| obj.get("has_more"))
        .or_else(|| obj.get("hasNext"))
        .or_else(|| obj.get("has_next"))
        .or_else(|| obj.get("hasNextPage"))
        .or_else(|| obj.get("has_next_page"))
        .and_then(Value::as_bool);
    for key in [
        "nextCursor",
        "next_cursor",
        "endCursor",
        "end_cursor",
        "cursor",
        "after",
    ] {
        if matches!(key, "endCursor" | "end_cursor") && has_more == Some(false) {
            continue;
        }
        if let Some(cur) = obj.get(key).and_then(Value::as_str).map(str::trim)
            && !cur.is_empty()
        {
            let next_str = replace_query_param(parsed_api, &["cursor", "after"], "cursor", cur);
            if next_str != api_url {
                return Some(next_str);
            }
        }
    }
    if let Some(next_off) = obj
        .get("nextOffset")
        .or_else(|| obj.get("next_offset"))
        .and_then(Value::as_u64)
    {
        let next_str =
            replace_query_param(parsed_api, &["offset"], "offset", &next_off.to_string());
        if next_str != api_url {
            return Some(next_str);
        }
    }
    let page_num = obj
        .get("page")
        .or_else(|| obj.get("currentPage"))
        .or_else(|| obj.get("current_page"))
        .and_then(Value::as_u64);
    let total_pages = obj
        .get("totalPages")
        .or_else(|| obj.get("total_pages"))
        .or_else(|| obj.get("lastPage"))
        .or_else(|| obj.get("last_page"))
        .and_then(Value::as_u64);
    if let Some(p) = page_num
        && (has_more == Some(true) || total_pages.is_some_and(|tp| p < tp))
    {
        return Some(replace_query_param(
            parsed_api,
            &["page"],
            "page",
            &(p + 1).to_string(),
        ));
    }
    let total_val = obj
        .get("total")
        .or_else(|| obj.get("totalCount"))
        .or_else(|| obj.get("total_count"))
        .or_else(|| obj.get("count"))
        .and_then(Value::as_u64);
    if let (Some(off), Some(lim), Some(total)) = (
        obj.get("offset").and_then(Value::as_u64),
        obj.get("limit").and_then(Value::as_u64),
        total_val,
    ) && lim > 0
        && off + lim < total
    {
        return Some(replace_query_param(
            parsed_api,
            &["offset"],
            "offset",
            &(off + lim).to_string(),
        ));
    }
    None
}

fn next_pagination_url(api_url: &str, val: &Value) -> Option<String> {
    const WRAPPER_KEYS: &[&str] = &[
        "data",
        "body",
        "meta",
        "pagination",
        "pageInfo",
        "page_info",
        "paging",
        "result",
        "links",
    ];
    let parsed_api = Url::parse(api_url).ok()?;
    let obj = val.as_object()?;
    if let Some(found) = next_pagination_url_in_obj(api_url, &parsed_api, obj) {
        return Some(found);
    }
    for key in WRAPPER_KEYS {
        if let Some(child) = obj.get(*key).and_then(Value::as_object) {
            if let Some(found) = next_pagination_url_in_obj(api_url, &parsed_api, child) {
                return Some(found);
            }
            for sub_key in WRAPPER_KEYS {
                if let Some(grandchild) = child.get(*sub_key).and_then(Value::as_object)
                    && let Some(found) =
                        next_pagination_url_in_obj(api_url, &parsed_api, grandchild)
                {
                    return Some(found);
                }
            }
        }
    }
    None
}

fn normalized_api_group_key(req_url: &str) -> String {
    if let Ok(u) = Url::parse(req_url) {
        format!(
            "{}://{}{}",
            u.scheme(),
            u.host_str().unwrap_or_default(),
            u.path().trim_end_matches('/')
        )
    } else {
        req_url.to_owned()
    }
}

fn series_identity_tokens(base: &Url) -> (Option<(String, String)>, Vec<String>) {
    let mut tokens = Vec::new();
    let mut container_num_id: Option<(String, String)> = None;
    let segs: Vec<&str> = base.path().split('/').filter(|s| !s.is_empty()).collect();
    for pair in segs.windows(2) {
        let c = pair[0].to_ascii_lowercase();
        if SERIES_CONTAINER_SEGMENTS.contains(&c.as_str())
            && !pair[1].is_empty()
            && pair[1].bytes().all(|b| b.is_ascii_digit())
        {
            container_num_id = Some((c, pair[1].to_owned()));
        }
    }
    if let Some(last) = segs.iter().rev().find(|s| {
        let low = s.to_ascii_lowercase();
        !SERIES_CONTAINER_SEGMENTS.contains(&low.as_str())
            && !matches!(low.as_str(), "chapters" | "episodes" | "list" | "viewer")
    }) {
        let clean = last.trim().to_ascii_lowercase();
        if clean.len() >= 2 {
            tokens.push(clean.clone());
        }
        if let Some((head, _)) = clean.split_once('-')
            && head.len() >= 3
            && head.bytes().any(|b| b.is_ascii_digit())
            && !tokens.iter().any(|t| t == head)
        {
            tokens.push(head.to_owned());
        }
    }
    for (k, v) in base.query_pairs() {
        let kl = k.to_ascii_lowercase();
        let vt = v.trim();
        if matches!(
            kl.as_str(),
            "title_no" | "titleid" | "work_id" | "comic_id" | "manga_id" | "series_id" | "id"
        ) && !vt.is_empty()
            && !tokens.iter().any(|t| t.eq_ignore_ascii_case(vt))
        {
            tokens.push(vt.to_ascii_lowercase());
        }
    }
    (container_num_id, tokens)
}

fn api_url_matches_token(req_url: &str, token: &str) -> bool {
    if token.is_empty() {
        return false;
    }
    let low = req_url.to_ascii_lowercase();
    let bytes = low.as_bytes();
    let t_bytes = token.as_bytes();
    let mut start = 0;
    while let Some(pos) = low[start..].find(token) {
        let idx = start + pos;
        let before_ok = idx == 0 || matches!(bytes[idx - 1], b'/' | b'=' | b'?' | b'&' | b'-');
        let after_idx = idx + t_bytes.len();
        let after_ok = after_idx == bytes.len()
            || matches!(bytes[after_idx], b'/' | b'?' | b'&' | b'.' | b'-');
        if before_ok && after_ok {
            return true;
        }
        start = idx + 1;
    }
    false
}

fn api_url_targets_different_work(req_url: &str, expected: &(String, String)) -> bool {
    let Ok(u) = Url::parse(req_url) else {
        return false;
    };
    let segs: Vec<&str> = u.path().split('/').filter(|s| !s.is_empty()).collect();
    for pair in segs.windows(2) {
        if pair[0].eq_ignore_ascii_case(&expected.0)
            && !pair[1].is_empty()
            && pair[1].bytes().all(|b| b.is_ascii_digit())
            && pair[1] != expected.1
        {
            return true;
        }
    }
    false
}

fn api_url_looks_non_series_feed(req_url: &str) -> bool {
    let low = req_url.to_ascii_lowercase();
    if [
        "recommend",
        "related",
        "ranking",
        "popular",
        "pickup",
        "banner",
        "similar",
        "also_read",
        "new_arrivals",
        "trending",
        "/magazines/",
        "/categories/",
        "/tags/",
        "/genres/",
        "/search",
        "/recent_updates",
        "/followings/",
        "/personalized",
        "/checklist",
        "/store/",
        "/products",
        "/variants",
        "/bookshelf",
        "/wishlist",
        "/feedback",
        "/comments",
        "/reviews",
    ]
    .iter()
    .any(|k| low.contains(k))
    {
        return true;
    }
    if let Ok(u) = Url::parse(req_url) {
        let segs: Vec<&str> = u.path().split('/').filter(|s| !s.is_empty()).collect();
        let tail = segs
            .iter()
            .rev()
            .find(|s| {
                !(s.len() >= 2
                    && (s.starts_with('v') || s.starts_with('V'))
                    && s[1..].bytes().all(|b| b.is_ascii_digit()))
            })
            .map(|s| s.to_ascii_lowercase());
        if let Some(t) = tail
            && matches!(
                t.as_str(),
                "works" | "titles" | "mangas" | "comics" | "series"
            )
        {
            return true;
        }
    }
    false
}

struct CapturedChapterGroup {
    score: usize,
    series_match: bool,
    items: Vec<FoundChapter>,
    last_seed: Option<(String, Value)>,
    paginatable_seed: Option<(String, Value)>,
}

struct BestCapturedChapters {
    score: usize,
    items: Vec<FoundChapter>,
    seed: Option<(String, Value)>,
}

pub fn extract_chapters_from_captured_json(
    captured_json: &str,
    base: &Url,
    current_chap: Option<&Url>,
) -> (Vec<FoundChapter>, Option<(String, Value)>) {
    let Ok(entries) = serde_json::from_str::<Vec<Value>>(captured_json) else {
        return (Vec::new(), None);
    };
    let (expected_work, id_tokens) = series_identity_tokens(base);
    let mut groups: BTreeMap<String, CapturedChapterGroup> = BTreeMap::new();
    for entry in entries {
        let Some(body) = entry.get("body").and_then(Value::as_str) else {
            continue;
        };
        let req_url = entry
            .get("url")
            .and_then(Value::as_str)
            .unwrap_or_default()
            .to_owned();
        if api_url_looks_non_series_feed(&req_url) {
            continue;
        }
        if let Some(ref exp) = expected_work
            && api_url_targets_different_work(&req_url, exp)
        {
            continue;
        }
        let Ok(val) = serde_json::from_str::<Value>(body) else {
            continue;
        };
        let mut cand: Option<(usize, Vec<FoundChapter>)> = None;
        walk_json_for_chapters(&val, "api", 0, base, current_chap, &mut cand);
        let Some((score, list)) = cand else {
            continue;
        };
        let key = normalized_api_group_key(&req_url);
        let has_next = next_pagination_url(&req_url, &val).is_some();
        let matches_series = id_tokens.iter().any(|t| api_url_matches_token(&req_url, t));
        let slot = groups.entry(key).or_insert_with(|| CapturedChapterGroup {
            score: 0,
            series_match: false,
            items: Vec::new(),
            last_seed: None,
            paginatable_seed: None,
        });
        slot.score = slot.score.max(score);
        slot.series_match |= matches_series;
        slot.items.extend(list);
        slot.last_seed = Some((req_url.clone(), val.clone()));
        if has_next {
            slot.paginatable_seed = Some((req_url, val));
        }
    }
    let any_series_match = groups.values().any(|g| g.series_match);
    let mut best: Option<BestCapturedChapters> = None;
    for (_, group) in groups {
        if any_series_match && !group.series_match {
            continue;
        }
        let merged = validate_and_normalize_chapters(group.items, base);
        if merged.is_empty() {
            continue;
        }
        let affinity_bonus = if group.series_match { 500 } else { 0 };
        let total_score = merged.len().min(60) * 10 + group.score.min(45) + affinity_bonus;
        let seed = group.paginatable_seed.or(group.last_seed);
        if best.as_ref().is_none_or(|b| total_score > b.score) {
            best = Some(BestCapturedChapters {
                score: total_score,
                items: merged,
                seed,
            });
        }
    }
    match best {
        Some(b) => (b.items, b.seed),
        None => (Vec::new(), None),
    }
}

struct PaginationCtx<'a> {
    client: &'a Client,
    web: &'a dyn WebViewBridge,
    base: &'a Url,
    current_chap: Option<&'a Url>,
    ua: &'a str,
    cancel: &'a CancellationToken,
}

async fn paginate_captured_json_chapters(
    ctx: &PaginationCtx<'_>,
    seed_url: &str,
    seed_val: &Value,
    initial: Vec<FoundChapter>,
) -> Vec<FoundChapter> {
    let mut all = initial;
    let mut seen_pages = HashSet::new();
    seen_pages.insert(seed_url.to_owned());
    let mut next_opt = next_pagination_url(seed_url, seed_val);
    let mut tab_opt = None;
    let started = std::time::Instant::now();
    for _ in 0..10 {
        if ctx.cancel.is_cancelled() || started.elapsed() > std::time::Duration::from_secs(7) {
            break;
        }
        let Some(next_url) = next_opt.take() else {
            break;
        };
        if !seen_pages.insert(next_url.clone()) {
            break;
        }
        let body_opt = if let Ok(Ok(text)) = tokio::time::timeout(
            std::time::Duration::from_secs(3),
            fetch_html(ctx.client, &next_url, ctx.base.as_str(), ctx.cancel),
        )
        .await
        {
            Some(text)
        } else if ctx.web.available() {
            if tab_opt.is_none() {
                tab_opt = ctx
                    .web
                    .open_lightweight(ctx.base.as_str(), ctx.ua, ctx.cancel)
                    .await
                    .ok();
            }
            if let Some(ref tab) = tab_opt {
                let js = FETCH_JSON_IN_WEBVIEW.replace(
                    "@U",
                    &serde_json::to_string(&next_url).unwrap_or_else(|_| "\"\"".to_owned()),
                );
                tab.eval_str(&js, ctx.cancel)
                    .await
                    .ok()
                    .filter(|s| !s.is_empty())
            } else {
                None
            }
        } else {
            None
        };
        let Some(body) = body_opt else {
            break;
        };
        let Ok(val) = serde_json::from_str::<Value>(&body) else {
            break;
        };
        let mut page_best: Option<(usize, Vec<FoundChapter>)> = None;
        walk_json_for_chapters(&val, "api", 0, ctx.base, ctx.current_chap, &mut page_best);
        let Some((_, page_chaps)) = page_best else {
            break;
        };
        let before = all.len();
        all.extend(page_chaps);
        all = validate_and_normalize_chapters(all, ctx.base);
        if all.len() == before {
            break;
        }
        next_opt = next_pagination_url(&next_url, &val);
    }
    if let Some(tab) = tab_opt {
        tab.close().await;
    }
    validate_and_normalize_chapters(all, ctx.base)
}

async fn extract_chapters_from_rel_feed_sitemap(
    c: &Client,
    html: &str,
    base: &Url,
    series_prefix: &str,
    cancel: &CancellationToken,
) -> Vec<FoundChapter> {
    let mut found = Vec::new();
    let (rel_links, feed_urls) = {
        let doc = Html::parse_document(html);
        let rel_sel =
            Selector::parse(r#"link[rel="prev" i][href], link[rel="next" i][href], a[rel="prev" i][href], a[rel="next" i][href]"#).unwrap();
        let rels: Vec<String> = doc
            .select(&rel_sel)
            .filter_map(|e| {
                e.value()
                    .attr("href")
                    .and_then(|h| resolve_relative_url(base, h))
            })
            .collect();
        let feed_sel = Selector::parse(
            r#"link[rel="alternate" i][type*="rss" i][href], link[rel="alternate" i][type*="atom" i][href]"#,
        )
        .unwrap();
        let feeds: Vec<String> = doc
            .select(&feed_sel)
            .filter_map(|e| {
                e.value()
                    .attr("href")
                    .and_then(|h| resolve_relative_url(base, h))
            })
            .take(2)
            .collect();
        (rels, feeds)
    };
    for u in rel_links {
        if let Ok(parsed) = Url::parse(&u)
            && file_stem_prefix(&parsed) == file_stem_prefix(base)
            && let Some(n) =
                extract_chapter_number_str(&percent_decode_str(parsed.path()).decode_utf8_lossy())
        {
            found.push(FoundChapter {
                url: u,
                display_name: format!("Chapter {n}"),
                chapter_num: Some(n),
            });
        }
    }
    let link_re = Regex::new(r#"<loc>\s*(https?://[^<\s]+)\s*</loc>|<link[^>]*href="([^"]+)"|<link>\s*(https?://[^<\s]+)\s*</link>"#).unwrap();
    let mut xml_sources = feed_urls;
    if let Some(sm) = resolve_relative_url(base, "/sitemap.xml") {
        xml_sources.push(sm);
    }
    for src_url in xml_sources.into_iter().take(2) {
        if cancel.is_cancelled() {
            break;
        }
        let Ok(Ok(xml)) = tokio::time::timeout(
            std::time::Duration::from_millis(2_500),
            fetch_html(c, &src_url, base.as_str(), cancel),
        )
        .await
        else {
            continue;
        };
        for cap in link_re.captures_iter(&xml) {
            let raw_u = cap
                .get(1)
                .or_else(|| cap.get(2))
                .or_else(|| cap.get(3))
                .map_or("", |m| m.as_str());
            let Some(u_str) = resolve_relative_url(base, raw_u) else {
                continue;
            };
            let Ok(parsed) = Url::parse(&u_str) else {
                continue;
            };
            if file_stem_prefix(&parsed) != file_stem_prefix(base) {
                continue;
            }
            if !series_prefix.is_empty() && !parsed.path().starts_with(series_prefix) {
                continue;
            }
            let decoded = percent_decode_str(parsed.path()).decode_utf8_lossy();
            if let Some(n) = extract_chapter_number_str(&decoded) {
                found.push(FoundChapter {
                    url: u_str,
                    display_name: format!("Chapter {n}"),
                    chapter_num: Some(n),
                });
            }
        }
        let valid = validate_and_normalize_chapters(found.clone(), base);
        if valid.len() >= 2 {
            return valid;
        }
    }
    validate_and_normalize_chapters(found, base)
}

async fn probe_chapters_by_url_number(
    c: &Client,
    base_url_obj: &Url,
    cancel: &CancellationToken,
) -> Vec<FoundChapter> {
    let p = percent_decode_str(base_url_obj.path())
        .decode_utf8_lossy()
        .into_owned();
    let Some((a, b, cur_f)) = match_chapter_number(&p) else {
        return Vec::new();
    };
    let Ok(cur_n) = p[a..b].parse::<u32>() else {
        return Vec::new();
    };
    let width = b - a;
    let mut found = vec![FoundChapter {
        url: base_url_obj.to_string(),
        display_name: format!("Chapter {cur_f}"),
        chapter_num: Some(cur_f),
    }];
    let mut targets: Vec<(u32, Url)> = Vec::new();
    for step in 1..=6_u32 {
        let target_n = cur_n.saturating_add(step);
        let mut u = base_url_obj.clone();
        u.set_path(&format!("{}{:0width$}{}", &p[..a], target_n, &p[b..]));
        targets.push((target_n, u));
    }
    for b_step in 1..=2_u32 {
        if cur_n > b_step {
            let target_n = cur_n - b_step;
            let mut u = base_url_obj.clone();
            u.set_path(&format!("{}{:0width$}{}", &p[..a], target_n, &p[b..]));
            targets.push((target_n, u));
        }
    }
    let sem = std::sync::Arc::new(tokio::sync::Semaphore::new(4));
    let mut set = tokio::task::JoinSet::new();
    for (target_n, u) in targets {
        let sem_c = std::sync::Arc::clone(&sem);
        let c_ref = c.clone();
        let rf = base_url_obj.as_str().to_owned();
        let tok = cancel.clone();
        set.spawn(async move {
            let Ok(_permit) = sem_c.acquire().await else {
                return None;
            };
            if tok.is_cancelled() {
                return None;
            }
            let target_f = f64::from(target_n);
            let h = tokio::time::timeout(
                std::time::Duration::from_millis(2_000),
                fetch_html(&c_ref, u.as_str(), &rf, &tok),
            )
            .await
            .ok()?
            .ok()?;
            let d = Html::parse_document(&h);
            let td = extract_series_title(&d, &u);
            let ok = !is_bad_series_title(&td)
                && (chapter_number_from_doc(&d) == Some(target_f)
                    || !select_image_groups(extract_layer_html(&h, &u), None, false).is_empty());
            ok.then(|| FoundChapter {
                url: u.to_string(),
                display_name: format!("Chapter {target_n}"),
                chapter_num: Some(target_f),
            })
        });
    }
    let deadline = tokio::time::sleep(std::time::Duration::from_secs(4));
    tokio::pin!(deadline);
    loop {
        tokio::select! {
            biased;
            () = cancel.cancelled() => {
                set.abort_all();
                break;
            }
            () = &mut deadline => {
                set.abort_all();
                break;
            }
            res = set.join_next() => match res {
                Some(Ok(Some(ch))) => found.push(ch),
                Some(_) => {}
                None => break,
            }
        }
    }
    validate_and_normalize_chapters(found, base_url_obj)
}

pub fn validate_and_normalize_chapters(items: Vec<FoundChapter>, base: &Url) -> Vec<FoundChapter> {
    let mut by_url: BTreeMap<String, FoundChapter> = BTreeMap::new();
    let mut seen_num = HashSet::new();
    for item in items {
        let Ok(u) = Url::parse(&item.url) else {
            continue;
        };
        if file_stem_prefix(&u) != file_stem_prefix(base) {
            continue;
        }
        let Some(n) = item.chapter_num else {
            continue;
        };
        if !n.is_finite() || n < 0.0 || n > 50_000.0 {
            continue;
        }
        let norm = item.url.trim_end_matches('/').to_owned();
        if let Some(existing) = by_url.get_mut(&norm) {
            if existing.display_name.starts_with("Chapter ")
                && !item.display_name.starts_with("Chapter ")
            {
                existing.display_name = item.display_name;
            }
        } else {
            by_url.insert(norm, item);
        }
    }
    let mut out: Vec<FoundChapter> = by_url.into_values().collect();
    out.sort_by(|a, b| match (a.chapter_num, b.chapter_num) {
        (Some(x), Some(y)) => x.total_cmp(&y),
        _ => std::cmp::Ordering::Equal,
    });
    out.retain(|c| {
        let key = c.chapter_num.map_or(0_u64, f64::to_bits);
        seen_num.insert((key, c.url.trim_end_matches('/').to_owned()))
    });
    out
}

fn chapter_list_first_gap(chapters: &[FoundChapter]) -> Option<(usize, f64)> {
    for i in 0..chapters.len().saturating_sub(1) {
        if let (Some(a), Some(b)) = (chapters[i].chapter_num, chapters[i + 1].chapter_num) {
            let diff = b.floor() - a.floor();
            if diff >= 2.0 {
                return Some((i, diff));
            }
        }
    }
    None
}

fn merge_richer_chapters(
    current: Vec<FoundChapter>,
    candidate: Vec<FoundChapter>,
    base: &Url,
) -> Vec<FoundChapter> {
    if candidate.is_empty() {
        return current;
    }
    let norm_cand = validate_and_normalize_chapters(candidate, base);
    if norm_cand.is_empty() {
        return current;
    }
    if current.is_empty() {
        return norm_cand;
    }
    let same_shape = current
        .first()
        .and_then(|c| {
            Url::parse(&c.url)
                .ok()
                .map(|u| chapter_url_signature(&u, c.chapter_num))
        })
        .is_some_and(|sig| {
            norm_cand.first().and_then(|c| {
                Url::parse(&c.url)
                    .ok()
                    .map(|u| chapter_url_signature(&u, c.chapter_num))
            }) == Some(sig)
        });
    if same_shape {
        let mut combined = current;
        combined.extend(norm_cand);
        return validate_and_normalize_chapters(combined, base);
    }
    if norm_cand.len() > current.len() {
        norm_cand
    } else {
        current
    }
}

pub(crate) fn html_has_chapter_load_more(html: &str) -> bool {
    if detect_dom_chapter_pagination(html).is_some() {
        return false;
    }
    let low = html.to_ascii_lowercase();
    let has_chapter_block = low.contains("chapter_list")
        || low.contains("chapter-list")
        || low.contains("list-chapter")
        || low.contains("list_chapter");
    if has_chapter_block
        && [
            "view-more",
            "load-more",
            "show-more",
            "more-chapter",
            "btn-more-chapter",
            "load_more",
        ]
        .iter()
        .any(|k| low.contains(k))
    {
        return true;
    }
    [
        "show more chapters",
        "load more chapters",
        "view all chapters",
        "see all chapters",
        "more chapters",
        "more episodes",
        "all episodes",
        "all chapters",
        "xem thêm chương",
        "tất cả chương",
        "もっと見る",
        "すべて見る",
        "全て見る",
        "話一覧",
        "더보기",
        "전체보기",
    ]
    .iter()
    .any(|k| low.contains(k) || html.contains(k))
}

fn chapters_look_truncated(chapters: &[FoundChapter], html: &str) -> bool {
    if chapters.is_empty() {
        return false;
    }
    if chapters.len() <= 25 && html_has_chapter_load_more(html) {
        return true;
    }
    chapter_list_first_gap(chapters).is_some_and(|(_, diff)| diff >= 3.0 || chapters.len() < 15)
}

fn extract_js_page_vars(html: &str, base: &Url) -> (Option<String>, Option<String>) {
    let slug_re = Regex::new(
        r#"(?i)\b(?:comicSlug|mangaSlug|seriesSlug|comic_slug|manga_slug)\s*[:=]\s*['"]([A-Za-z0-9._-]{2,200})['"]"#,
    )
    .unwrap();
    let id_re = Regex::new(
        r#"(?i)\b(?:comicId|mangaId|seriesId|comic_id|manga_id)\s*[:=]\s*['"]?(\d{1,12})['"]?"#,
    )
    .unwrap();
    let slug = slug_re
        .captures(html)
        .and_then(|c| c.get(1))
        .map(|m| m.as_str().to_owned())
        .or_else(|| {
            base.path()
                .split('/')
                .rfind(|s| !s.is_empty())
                .map(str::to_owned)
        });
    let id = id_re
        .captures(html)
        .and_then(|c| c.get(1))
        .map(|m| m.as_str().to_owned());
    (slug, id)
}

fn candidate_app_script_urls(html: &str, base: &Url) -> Vec<String> {
    let doc = Html::parse_document(html);
    let sel = Selector::parse("script[src]").unwrap();
    let skip_tokens = [
        "jquery",
        "analytics",
        "gtag",
        "cloudflare",
        "beacon",
        "ads",
        "aclib",
        "emoji",
        "comment",
        "report",
        "editor",
        "carousel",
        "fingerprint",
        "auth",
        "rating",
        "toast",
        "widget",
        "bootstrap",
        "swiper",
        "lazyload",
    ];
    let prefer_tokens = [
        "main", "app", "script", "comic", "manga", "chapter", "detail", "site", "bundle",
    ];
    let mut urls = Vec::new();
    let mut seen = HashSet::new();
    for el in doc.select(&sel) {
        let Some(src) = el.value().attr("src").map(str::trim) else {
            continue;
        };
        let Some(resolved) = resolve_relative_url(base, src) else {
            continue;
        };
        let Ok(parsed) = Url::parse(&resolved) else {
            continue;
        };
        if file_stem_prefix(&parsed) != file_stem_prefix(base) {
            continue;
        }
        let low = parsed.path().to_ascii_lowercase();
        if !low.ends_with(".js") || skip_tokens.iter().any(|k| low.contains(k)) {
            continue;
        }
        if !prefer_tokens.iter().any(|k| low.contains(k)) {
            continue;
        }
        if seen.insert(resolved.clone()) {
            urls.push(resolved);
            if urls.len() >= 3 {
                break;
            }
        }
    }
    urls
}

fn discover_ajax_chapter_list_url(html: &str, scripts: &[String], base: &Url) -> Option<String> {
    let (slug, comic_id) = extract_js_page_vars(html, base);
    let endpoint_re = Regex::new(
        r#"(?i)url\s*:\s*['"]([^'"]*(?:ChapterList|chapter[-_]?list|getChapters?|listChapters?)[^'"]*)['"]"#,
    )
    .unwrap();
    let param_re = Regex::new(
        r#"(?i)['"]?(slug|comicSlug|mangaSlug|comicId|comic_id|mangaId|manga_id|id)['"]?\s*:\s*([A-Za-z0-9_$.]+)"#,
    )
    .unwrap();

    for source in std::iter::once(html).chain(scripts.iter().map(String::as_str)) {
        for cap in endpoint_re.captures_iter(source) {
            let Some(raw_path) = cap.get(1) else {
                continue;
            };
            let Some(resolved) = resolve_relative_url(base, raw_path.as_str().trim()) else {
                continue;
            };
            let Ok(mut endpoint) = Url::parse(&resolved) else {
                continue;
            };
            if file_stem_prefix(&endpoint) != file_stem_prefix(base) {
                continue;
            }
            let tail_end = (raw_path.end() + 260).min(source.len());
            let mut tail_end_char = tail_end;
            while tail_end_char > raw_path.end() && !source.is_char_boundary(tail_end_char) {
                tail_end_char -= 1;
            }
            let snippet = &source[raw_path.end()..tail_end_char];
            let mut added_param = false;
            if let Some(pcap) = param_re.captures(snippet) {
                let key = &pcap[1];
                let val_expr = pcap[2].to_ascii_lowercase();
                let value_opt =
                    if key.to_ascii_lowercase().contains("slug") || val_expr.contains("slug") {
                        slug.as_deref()
                    } else {
                        comic_id.as_deref().or(slug.as_deref())
                    };
                if let Some(val) = value_opt {
                    endpoint.query_pairs_mut().append_pair(key, val);
                    added_param = true;
                }
            }
            if !added_param {
                if let Some(ref s) = slug {
                    endpoint.query_pairs_mut().append_pair("slug", s);
                } else if let Some(ref id) = comic_id {
                    endpoint.query_pairs_mut().append_pair("comicId", id);
                } else {
                    continue;
                }
            }
            return Some(endpoint.to_string());
        }
    }
    None
}

async fn walk_chapter_gap_links(
    c: &Client,
    start_url: &Url,
    stop_num: f64,
    max_hops: usize,
    cancel: &CancellationToken,
) -> Vec<FoundChapter> {
    let mut out = Vec::new();
    let mut visited = HashSet::new();
    visited.insert(start_url.as_str().trim_end_matches('/').to_owned());
    let Ok(Ok(first_html)) = tokio::time::timeout(
        std::time::Duration::from_secs(3),
        fetch_html(c, start_url.as_str(), start_url.as_str(), cancel),
    )
    .await
    else {
        return out;
    };
    let mut cur_url = extract_nav_metadata(&first_html, start_url).next_link;
    let started = std::time::Instant::now();
    for _ in 0..max_hops {
        if cancel.is_cancelled() || started.elapsed() > std::time::Duration::from_secs(5) {
            break;
        }
        let Some(u_str) = cur_url.take() else {
            break;
        };
        let norm = u_str.trim_end_matches('/').to_owned();
        if !visited.insert(norm) {
            break;
        }
        let Ok(u) = Url::parse(&u_str) else {
            break;
        };
        let Ok(Ok(h)) = tokio::time::timeout(
            std::time::Duration::from_secs(3),
            fetch_html(c, u.as_str(), start_url.as_str(), cancel),
        )
        .await
        else {
            break;
        };
        let m = extract_nav_metadata(&h, &u);
        let chap_num = m.chap.or_else(|| extract_chapter_number_str(u.path()));
        if let Some(n) = chap_num {
            out.push(FoundChapter {
                url: u_str,
                display_name: format!("Chapter {}", format_chapter_num_token(n)),
                chapter_num: Some(n),
            });
            if n >= stop_num {
                break;
            }
        }
        cur_url = m.next_link;
    }
    out
}

async fn expand_truncated_chapters(
    c: &Client,
    series_url: &Url,
    series_html: &str,
    mut current: Vec<FoundChapter>,
    preferred_chap: Option<&Url>,
    cancel: &CancellationToken,
) -> Vec<FoundChapter> {
    if !chapters_look_truncated(&current, series_html) {
        return current;
    }
    let sample_chap = preferred_chap
        .cloned()
        .or_else(|| current.last().and_then(|ch| Url::parse(&ch.url).ok()))
        .or_else(|| current.first().and_then(|ch| Url::parse(&ch.url).ok()));

    let mut ajax_url = discover_ajax_chapter_list_url(series_html, &[], series_url);
    if ajax_url.is_none() {
        let script_urls = candidate_app_script_urls(series_html, series_url);
        let mut script_set = tokio::task::JoinSet::new();
        for su in script_urls {
            let c_ref = c.clone();
            let rf = series_url.as_str().to_owned();
            let tok = cancel.clone();
            script_set.spawn(async move {
                tokio::time::timeout(
                    std::time::Duration::from_millis(2_500),
                    fetch_html(&c_ref, &su, &rf, &tok),
                )
                .await
                .ok()
                .and_then(Result::ok)
            });
        }
        while let Some(joined) = script_set.join_next().await {
            if let Ok(Some(body)) = joined
                && let Some(found) =
                    discover_ajax_chapter_list_url(series_html, &[body], series_url)
            {
                ajax_url = Some(found);
                script_set.abort_all();
                break;
            }
        }
    }

    if let Some(ajax_url) = ajax_url
        && let Ok(Ok(json_body)) = tokio::time::timeout(
            std::time::Duration::from_secs(3),
            fetch_html(c, &ajax_url, series_url.as_str(), cancel),
        )
        .await
        && let Ok(val) = serde_json::from_str::<Value>(&json_body)
    {
        let mut cand: Option<(usize, Vec<FoundChapter>)> = None;
        walk_json_for_chapters(&val, "api", 0, series_url, sample_chap.as_ref(), &mut cand);
        if let Some((_, ajax_chaps)) = cand
            && ajax_chaps.len() > current.len()
        {
            current.extend(ajax_chaps);
            current = validate_and_normalize_chapters(current, series_url);
        }
    }

    if let Some((gap_idx, gap_size)) = chapter_list_first_gap(&current)
        && (gap_size >= 3.0 || current.len() < 15)
        && gap_size <= 25.0
        && let (Some(before), Some(after)) = (current.get(gap_idx), current.get(gap_idx + 1))
        && let (Ok(start_u), Some(stop_n)) = (Url::parse(&before.url), after.chapter_num)
    {
        let max_hops = format!("{:.0}", gap_size.ceil().clamp(1.0, 40.0))
            .parse::<usize>()
            .unwrap_or(10)
            .saturating_add(10);
        let filled = walk_chapter_gap_links(c, &start_u, stop_n, max_hops, cancel).await;
        if !filled.is_empty() {
            current.extend(filled);
            current = validate_and_normalize_chapters(current, series_url);
        }
    }

    current
}

fn find_html_series_pagination_base_doc(doc: &Html, series_url: &Url) -> Option<(String, u32)> {
    static A_SEL: OnceLock<Selector> = OnceLock::new();
    let sel = A_SEL.get_or_init(|| Selector::parse("a[href]").unwrap());
    let series_path = series_url.path().trim_end_matches('/');
    let id_pairs: Vec<(String, String)> = series_url
        .query_pairs()
        .filter(|(k, _)| !matches!(k.as_ref(), "page" | "p"))
        .map(|(k, v)| (k.into_owned(), v.into_owned()))
        .collect();
    let mut best_key: Option<String> = None;
    let mut max_seen = 0_u32;
    for el in doc.select(sel) {
        let Some(href) = el.value().attr("href") else {
            continue;
        };
        let Some(u_str) = resolve_relative_url(series_url, href) else {
            continue;
        };
        let Ok(u) = Url::parse(&u_str) else {
            continue;
        };
        if file_stem_prefix(&u) != file_stem_prefix(series_url)
            || u.path().trim_end_matches('/') != series_path
        {
            continue;
        }
        let ids_match = id_pairs.iter().all(|(k, v)| {
            u.query_pairs()
                .any(|(uk, uv)| uk.as_ref() == k.as_str() && uv.as_ref() == v.as_str())
        });
        if !ids_match {
            continue;
        }
        for (k, v) in u.query_pairs() {
            if matches!(k.as_ref(), "page" | "p")
                && let Ok(n) = v.parse::<u32>()
                && (2..=200).contains(&n)
            {
                if best_key.is_none() {
                    best_key = Some(k.into_owned());
                }
                if n > max_seen {
                    max_seen = n;
                }
            }
        }
    }
    best_key.map(|k| (k, max_seen))
}

pub(crate) fn find_html_series_pagination_base(
    html: &str,
    series_url: &Url,
) -> Option<(String, u32)> {
    let doc = Html::parse_document(html);
    find_html_series_pagination_base_doc(&doc, series_url)
}

pub fn detect_dom_chapter_pagination(html: &str) -> Option<(usize, Option<usize>)> {
    static SHOWING_RE: OnceLock<Regex> = OnceLock::new();
    static NAV_SEL: OnceLock<Selector> = OnceLock::new();
    static ITEM_SEL: OnceLock<Selector> = OnceLock::new();
    let showing_re = SHOWING_RE.get_or_init(|| {
        Regex::new(
            r"(?i)(?:showing|displaying)\s+(\d{1,4})\s*(?:to|-|–)\s*(\d{1,4})\s+of\s+(\d{1,5})\s+(?:items?|chapters?|episodes?|entries|results?)",
        )
        .unwrap()
    });
    let doc = Html::parse_document(html);
    let mut max_page = 0_usize;
    let mut expected_total: Option<usize> = None;
    let nav_sel = NAV_SEL.get_or_init(|| {
        Selector::parse(
            r#"nav[aria-label*="pagin" i], [role="navigation"][aria-label*="pagin" i], [class*="pagin" i], [class*="pager" i], [class*="page-nav" i]"#,
        )
        .unwrap()
    });
    let item_sel =
        ITEM_SEL.get_or_init(|| Selector::parse("button, a, [role='button'], li, span").unwrap());
    for nav in doc.select(nav_sel) {
        if is_promo_or_sidebar_ancestor(nav) {
            continue;
        }
        for el in nav.select(item_sel) {
            let txt = el.text().collect::<String>();
            let trimmed = txt.trim();
            if let Ok(n) = trimmed.parse::<usize>()
                && (2..=50).contains(&n)
            {
                max_page = max_page.max(n);
            }
        }
    }
    if let Some(cap) = showing_re.captures(html)
        && let (Ok(start), Ok(end), Ok(total)) = (
            cap[1].parse::<usize>(),
            cap[2].parse::<usize>(),
            cap[3].parse::<usize>(),
        )
        && end >= start
        && total > end
    {
        let per_page = end - start + 1;
        let pages = total.div_ceil(per_page).min(50);
        max_page = max_page.max(pages);
        expected_total = Some(total);
    }
    (max_page >= 2).then_some((max_page, expected_total))
}

struct WebSeriesPaginationCtx<'a> {
    web: &'a dyn WebViewBridge,
    series_url: &'a Url,
    preferred_chap: Option<&'a Url>,
    ua: &'a str,
    cancel: &'a CancellationToken,
}

async fn fetch_paginated_series_web_chapters(
    ctx: &WebSeriesPaginationCtx<'_>,
    first_dom: &str,
    initial: Vec<FoundChapter>,
) -> Vec<FoundChapter> {
    let Some((max_pages, expected_total)) = detect_dom_chapter_pagination(first_dom) else {
        return initial;
    };
    if expected_total.is_some_and(|exp| initial.len() >= exp)
        || (initial.len() < 5 && expected_total.is_none_or(|exp| exp <= initial.len()))
    {
        return initial;
    }
    if !ctx.web.available() {
        return initial;
    }
    let mut all = initial;
    let cap_pages = max_pages.min(4);
    let started = std::time::Instant::now();
    for page_num in 2..=cap_pages {
        if ctx.cancel.is_cancelled() || started.elapsed() > std::time::Duration::from_secs(10) {
            break;
        }
        if expected_total.is_some_and(|exp| all.len() >= exp) {
            break;
        }
        let next_u = replace_query_param(ctx.series_url, &["page"], "page", &page_num.to_string());
        let Ok(Some(page_res)) =
            fetch_series_web_preview(&next_u, ctx.web, ctx.cancel, ctx.ua).await
        else {
            break;
        };
        if page_res.dom.is_empty() {
            break;
        }
        let before_len = all.len();
        let cur_sample = ctx
            .preferred_chap
            .cloned()
            .or_else(|| all.first().and_then(|ch| Url::parse(&ch.url).ok()));
        if !page_res.captured_json.is_empty() {
            let (cap_chaps, _) = extract_chapters_from_captured_json(
                &page_res.captured_json,
                ctx.series_url,
                cur_sample.as_ref(),
            );
            all = merge_richer_chapters(all, cap_chaps, ctx.series_url);
        }
        let dom_chaps = extract_chapter_list_preferred(
            &Html::parse_document(&page_res.dom),
            ctx.series_url,
            cur_sample.as_ref(),
        );
        let page_dom_len = dom_chaps.len();
        all = merge_richer_chapters(all, dom_chaps, ctx.series_url);
        let embedded_chaps =
            extract_chapters_from_embedded_json(&page_res.dom, ctx.series_url, cur_sample.as_ref());
        all = merge_richer_chapters(all, embedded_chaps, ctx.series_url);
        tracing::info!(
            page_num,
            page_dom_chapters = page_dom_len,
            merged_total = all.len(),
            "paginated series web chapter page fetched"
        );
        if all.len() <= before_len {
            break;
        }
    }
    all
}

async fn fetch_paginated_series_chapters_with_base(
    c: &Client,
    series_url: &Url,
    pagination_base: Option<(String, u32)>,
    initial: Vec<FoundChapter>,
    preferred_chap: Option<&Url>,
    cancel: &CancellationToken,
) -> Vec<FoundChapter> {
    let Some((page_key, max_seen)) = pagination_base else {
        return initial;
    };
    let mut all = initial;
    let base_pairs: Vec<(String, String)> = series_url
        .query_pairs()
        .filter(|(k, _)| k.as_ref() != page_key.as_str())
        .map(|(k, v)| (k.into_owned(), v.into_owned()))
        .collect();
    let max_page = max_seen.clamp(2, 20);
    let started = std::time::Instant::now();
    let mut page_cursor = 2_u32;
    while page_cursor <= max_page {
        if cancel.is_cancelled() || started.elapsed() > std::time::Duration::from_secs(6) {
            break;
        }
        let batch_end = page_cursor.saturating_add(3).min(max_page);
        let mut set = tokio::task::JoinSet::new();
        for page_num in page_cursor..=batch_end {
            let mut next_u = series_url.clone();
            let encoded_query = {
                let mut ser = url::form_urlencoded::Serializer::new(String::new());
                for (k, v) in &base_pairs {
                    ser.append_pair(k, v);
                }
                ser.append_pair(&page_key, &page_num.to_string());
                ser.finish()
            };
            next_u.set_query(Some(&encoded_query));
            let c_ref = c.clone();
            let rf = series_url.as_str().to_owned();
            let tok = cancel.clone();
            set.spawn(async move {
                let html_opt = tokio::time::timeout(
                    std::time::Duration::from_secs(3),
                    fetch_html(&c_ref, next_u.as_str(), &rf, &tok),
                )
                .await
                .ok()
                .and_then(Result::ok);
                (page_num, next_u, html_opt)
            });
        }
        let mut batch_res: Vec<(u32, Url, Option<String>)> = Vec::new();
        while let Some(joined) = set.join_next().await {
            if let Ok(item) = joined {
                batch_res.push(item);
            }
        }
        batch_res.sort_by_key(|(n, _, _)| *n);
        let mut hit_end = false;
        for (_, next_u, html_opt) in batch_res {
            let Some(h) = html_opt else {
                hit_end = true;
                break;
            };
            let page_chaps =
                extract_chapter_list_preferred(&Html::parse_document(&h), &next_u, preferred_chap);
            if page_chaps.is_empty() {
                hit_end = true;
                break;
            }
            let before_urls: HashSet<String> = all
                .iter()
                .map(|ch| ch.url.trim_end_matches('/').to_owned())
                .collect();
            let added_new = page_chaps
                .iter()
                .any(|ch| !before_urls.contains(ch.url.trim_end_matches('/')));
            let improved_title = page_chaps.iter().any(|ch| {
                let norm = ch.url.trim_end_matches('/');
                !ch.display_name.starts_with("Chapter ")
                    && all.iter().any(|old| {
                        old.url.trim_end_matches('/') == norm
                            && old.display_name.starts_with("Chapter ")
                    })
            });
            all.extend(page_chaps);
            all = validate_and_normalize_chapters(all, series_url);
            if !added_new && !improved_title {
                hit_end = true;
                break;
            }
        }
        if hit_end {
            break;
        }
        page_cursor = batch_end.saturating_add(1);
    }
    all
}

pub async fn fetch_series_info(
    c: &Client,
    raw_url: &str,
    web: &dyn WebViewBridge,
    cancel: &CancellationToken,
    allow_local: bool,
) -> Result<SeriesInfo, UrlMangaError> {
    fetch_series_info_with_runtime(c, raw_url, web, cancel, allow_local, None).await
}

pub async fn fetch_series_info_with_runtime(
    c: &Client,
    raw_url: &str,
    web: &dyn WebViewBridge,
    cancel: &CancellationToken,
    allow_local: bool,
    runtime_root: Option<&Path>,
) -> Result<SeriesInfo, UrlMangaError> {
    crate::url_manga::run_with_hard_deadline(
        cancel,
        std::time::Duration::from_secs(crate::url_manga::URL_MANGA_HARD_TIMEOUT_SECS),
        "series fetch",
        |scoped_cancel| async move {
            fetch_series_info_with_runtime_inner(
                c,
                raw_url,
                web,
                &scoped_cancel,
                allow_local,
                runtime_root,
            )
            .await
        },
    )
    .await
}

type BoxedHtmlFetchFuture<'a> = std::pin::Pin<
    Box<dyn std::future::Future<Output = Result<(String, Url), UrlMangaError>> + Send + 'a>,
>;

#[expect(
    clippy::too_many_lines,
    reason = "layered 6-tier metadata pipeline with host strategy learning and clearance routing"
)]
async fn fetch_series_info_with_runtime_inner(
    c: &Client,
    raw_url: &str,
    web: &dyn WebViewBridge,
    cancel: &CancellationToken,
    allow_local: bool,
    runtime_root: Option<&Path>,
) -> Result<SeriesInfo, UrlMangaError> {
    if crate::url_gate_manga::gate(raw_url) == 0 {
        return Err(UrlMangaError::InvalidUrl(
            crate::url_gate_manga::BLOCKED_MESSAGE.to_owned(),
        ));
    }
    let mut base_url_obj =
        Url::parse(raw_url.trim()).map_err(|e| UrlMangaError::InvalidUrl(e.to_string()))?;
    base_url_obj.set_fragment(None);
    strip_tracking_query(&mut base_url_obj);
    validate_url(&base_url_obj, allow_local)?;
    if is_listing_url(&base_url_obj) {
        return Err(UrlMangaError::CatalogPage(base_url_obj.to_string()));
    }

    let initial_host = base_url_obj.host_str().unwrap_or("").to_ascii_lowercase();
    let active_clearance = runtime_root
        .and_then(|root| {
            (!initial_host.is_empty()).then(|| get_active_clearance(root, &initial_host))
        })
        .flatten();
    let effective_ua = active_clearance
        .as_ref()
        .map_or(UA, |cl| cl.user_agent.as_str());
    let learned_layer = runtime_root
        .and_then(|root| {
            (!initial_host.is_empty()).then(|| get_learned_meta_strategy(root, &initial_host))
        })
        .flatten();

    let mut captured_json_blobs: Vec<String> = Vec::new();
    let mut initial_web_preview: Option<bool> = None;
    let mut ran_expanded_web_preview = false;
    let mut used_webview = false;
    let mut initial_http_transport_failed = false;
    let mut init_http_ms = 0_u128;
    let mut series_http_ms = 0_u128;
    let mut web_ms = 0_u128;
    let mut expand_ms = 0_u128;
    let mut in_flight_parent: Option<(String, BoxedHtmlFetchFuture<'_>)> = None;
    let mut prefetched_parent: Option<(String, String)> = None;
    let mut active_html = if active_clearance.is_some() && web.available() {
        match fetch_web_preview_with_ua(base_url_obj.as_str(), web, cancel, effective_ua, false)
            .await
        {
            Ok(Some(preview_res)) if !preview_res.dom.is_empty() => {
                used_webview = true;
                if !preview_res.captured_json.is_empty() {
                    captured_json_blobs.push(preview_res.captured_json);
                }
                let initial_req_url = base_url_obj.clone();
                let mut raw_final_url = base_url_obj.clone();
                if let Some(ref fu) = preview_res.final_url
                    && let Ok(mut parsed_fu) = Url::parse(fu)
                    && validate_url(&parsed_fu, allow_local).is_ok()
                {
                    raw_final_url = parsed_fu.clone();
                    parsed_fu.set_fragment(None);
                    strip_tracking_query(&mut parsed_fu);
                    base_url_obj = parsed_fu;
                }
                if let Some(gate) = check_access_block_for_request(
                    None,
                    None,
                    &initial_req_url,
                    &raw_final_url,
                    &preview_res.dom,
                ) {
                    return Err(gate);
                }
                initial_web_preview = Some(preview_res.is_chapter_doc);
                preview_res.dom
            }
            Err(UrlMangaError::Challenge {
                url,
                status,
                markers,
            }) => {
                if let Some(root) = runtime_root {
                    clear_host_clearance(root, &initial_host);
                    let redirected_host = host_from_url(&url);
                    if !redirected_host.is_empty() && redirected_host != initial_host {
                        clear_host_clearance(root, &redirected_host);
                    }
                }
                return Err(UrlMangaError::Challenge {
                    url,
                    status,
                    markers,
                });
            }
            Err(e) => return Err(e),
            _ => {
                return Err(UrlMangaError::Network(format!(
                    "webview failed for {base_url_obj}"
                )));
            }
        }
    } else {
        let init_t0 = std::time::Instant::now();
        let initial_http_timeout = if web.available() {
            std::time::Duration::from_secs(6)
        } else {
            std::time::Duration::from_secs(12)
        };
        let spec_parent_opt = is_viewer_or_chapter_url(&base_url_obj)
            .then(|| derive_parent_series_url(&base_url_obj))
            .flatten()
            .filter(|su| Url::parse(su).is_ok_and(|p| validate_url(&p, allow_local).is_ok()));

        let http_res = if let Some(spec_parent_url) = spec_parent_opt {
            let u_chap = base_url_obj.to_string();
            let mut chap_fut = Box::pin(async move {
                match tokio::time::timeout(
                    initial_http_timeout,
                    fetch_html_with_url(c, &u_chap, &u_chap, cancel),
                )
                .await
                {
                    Ok(r) => r,
                    Err(_) => Err(UrlMangaError::Network(
                        "initial series http fetch timed out".to_owned(),
                    )),
                }
            });
            let u_spec = spec_parent_url.clone();
            let rf_spec = base_url_obj.to_string();
            let mut spec_fut: BoxedHtmlFetchFuture<'_> = Box::pin(async move {
                match tokio::time::timeout(
                    initial_http_timeout,
                    fetch_html_with_url(c, &u_spec, &rf_spec, cancel),
                )
                .await
                {
                    Ok(r) => r,
                    Err(_) => Err(UrlMangaError::Network(
                        "speculative parent series http fetch timed out".to_owned(),
                    )),
                }
            });
            tokio::select! {
                biased;
                spec_res = &mut spec_fut => {
                    let spec_elapsed = init_t0.elapsed().as_millis();
                    if let Ok((s_html, mut s_final_url)) = spec_res
                        && validate_url(&s_final_url, allow_local).is_ok()
                    {
                            s_final_url.set_fragment(None);
                            strip_tracking_query(&mut s_final_url);
                            let s_host = s_final_url.host_str().unwrap_or("").to_owned();
                            let base_norm = base_url_obj.as_str().trim_end_matches('/');
                            let cur_chap_num = extract_chapter_number_str(
                                &percent_decode_str(base_url_obj.path()).decode_utf8_lossy(),
                            );
                            let parsed_fast = {
                                let sdoc = Html::parse_document(&s_html);
                                let st = extract_series_title(&sdoc, &s_final_url);
                                let chs = extract_chapter_list_preferred(
                                    &sdoc,
                                    &s_final_url,
                                    Some(&base_url_obj),
                                );
                                let has_target = chs.iter().any(|ch| {
                                    ch.url.trim_end_matches('/') == base_norm
                                        || (cur_chap_num.is_some()
                                            && ch.chapter_num == cur_chap_num)
                                });
                                let valid_fast = !is_bad_series_title(&st)
                                    && st != s_host
                                    && (chs.len() >= 2 || has_target);
                                valid_fast.then(|| {
                                    let pag =
                                        find_html_series_pagination_base_doc(&sdoc, &s_final_url);
                                    let fj = extract_chapters_from_embedded_json_doc(
                                        &sdoc,
                                        &s_final_url,
                                        Some(&base_url_obj),
                                    );
                                    let sm = extract_series_metadata_from_doc(
                                        &sdoc,
                                        &s_final_url,
                                        &st,
                                        &s_host,
                                    );
                                    let covers = extract_cover_candidates(&sdoc, &s_final_url);
                                    (st, chs, pag, fj, sm, covers)
                                })
                            };
                            if let Some((
                                s_title,
                                mut parsed_chaps,
                                s_pag_base,
                                from_json_static,
                                sm,
                                covers,
                            )) = parsed_fast
                            {
                                drop(chap_fut);
                                series_http_ms = spec_elapsed;
                                let e_t0 = std::time::Instant::now();
                                parsed_chaps = fetch_paginated_series_chapters_with_base(
                                    c,
                                    &s_final_url,
                                    s_pag_base,
                                    parsed_chaps,
                                    Some(&base_url_obj),
                                    cancel,
                                )
                                .await;
                                parsed_chaps = expand_truncated_chapters(
                                    c,
                                    &s_final_url,
                                    &s_html,
                                    parsed_chaps,
                                    Some(&base_url_obj),
                                    cancel,
                                )
                                .await;
                                expand_ms = e_t0.elapsed().as_millis();
                                let mut winning_layer: Option<u8> = Some(1);
                                if !from_json_static.is_empty() {
                                    let prev_len = parsed_chaps.len();
                                    parsed_chaps = merge_richer_chapters(
                                        parsed_chaps,
                                        from_json_static,
                                        &s_final_url,
                                    );
                                    if parsed_chaps.len() > prev_len {
                                        winning_layer = Some(2);
                                    }
                                }
                                let needs_series_web = parsed_chaps.len() <= 25
                                    && (chapters_look_truncated(&parsed_chaps, &s_html)
                                        || (crate::url_manga::is_spa_shell_html(&s_html)
                                            && parsed_chaps.len() <= 12));
                                if needs_series_web && web.available() {
                                    let w_t0 = std::time::Instant::now();
                                    let preview_opt = fetch_series_web_preview(
                                        s_final_url.as_str(),
                                        web,
                                        cancel,
                                        effective_ua,
                                    )
                                    .await;
                                    web_ms = w_t0.elapsed().as_millis();
                                    if let Ok(Some(preview_series_res)) = preview_opt
                                        && !preview_series_res.dom.is_empty()
                                    {
                                        used_webview = true;
                                        let rendered_chaps = {
                                            let rdoc =
                                                Html::parse_document(&preview_series_res.dom);
                                            extract_chapter_list_preferred(
                                                &rdoc,
                                                &s_final_url,
                                                Some(&base_url_obj),
                                            )
                                        };
                                        let prev_len = parsed_chaps.len();
                                        parsed_chaps = merge_richer_chapters(
                                            parsed_chaps,
                                            rendered_chaps,
                                            &s_final_url,
                                        );
                                        if parsed_chaps.len() > prev_len {
                                            winning_layer = Some(4);
                                        }
                                    }
                                }
                                parsed_chaps =
                                    validate_and_normalize_chapters(parsed_chaps, &base_url_obj);
                                if let (Some(root), Some(layer)) = (runtime_root, winning_layer)
                                    && !s_host.is_empty()
                                    && !parsed_chaps.is_empty()
                                {
                                    record_meta_strategy(root, &s_host, layer);
                                }
                                let has_current = parsed_chaps.iter().any(|ch| {
                                    ch.url.trim_end_matches('/') == base_norm
                                        || (cur_chap_num.is_some()
                                            && ch.chapter_num == cur_chap_num)
                                });
                                if !has_current {
                                    let label = cur_chap_num.map_or_else(
                                        || "Chapter 1".to_owned(),
                                        |n| format!("Chapter {n}"),
                                    );
                                    parsed_chaps.push(FoundChapter {
                                        url: base_url_obj.to_string(),
                                        display_name: label,
                                        chapter_num: cur_chap_num.or(Some(1.0)),
                                    });
                                    parsed_chaps.sort_by(|a, b| {
                                        match (a.chapter_num, b.chapter_num) {
                                            (Some(x), Some(y)) => x.total_cmp(&y),
                                            _ => std::cmp::Ordering::Equal,
                                        }
                                    });
                                }
                                tracing::info!(
                                    init_http_ms,
                                    series_http_ms,
                                    expand_ms,
                                    web_ms,
                                    chapters = parsed_chaps.len(),
                                    used_webview,
                                    speculative_parent = true,
                                    "fetch_series_info timings"
                                );
                                return Ok(SeriesInfo {
                                    url: s_final_url.to_string(),
                                    series_title: s_title,
                                    tags: sm.tags,
                                    synopsis: sm.synopsis,
                                    display_name: sm.display_name,
                                    alt_titles_list: sm.alt_titles_list,
                                    cover_data: None,
                                    cover_image_url: covers.into_iter().next(),
                                    found_chapters: parsed_chaps,
                                    start_chapter_url: Some(base_url_obj.to_string()),
                                    metadata_missing: false,
                                    used_webview,
                                });
                            }
                            prefetched_parent = Some((spec_parent_url, s_html));
                    }
                    chap_fut.await
                }
                chap_res = &mut chap_fut => {
                    if chap_res.is_ok() {
                        in_flight_parent = Some((spec_parent_url, spec_fut));
                    }
                    chap_res
                }
            }
        } else {
            match tokio::time::timeout(
                initial_http_timeout,
                fetch_html_with_url(c, base_url_obj.as_str(), base_url_obj.as_str(), cancel),
            )
            .await
            {
                Ok(r) => r,
                Err(_) => Err(UrlMangaError::Network(
                    "initial series http fetch timed out".to_owned(),
                )),
            }
        };
        init_http_ms = init_t0.elapsed().as_millis();
        match http_res {
            Ok((h, mut fu)) => {
                if validate_url(&fu, allow_local).is_ok() {
                    fu.set_fragment(None);
                    strip_tracking_query(&mut fu);
                    base_url_obj = fu;
                }
                h
            }
            Err(
                e @ (UrlMangaError::LoginRequired(_)
                | UrlMangaError::PaidContent(_)
                | UrlMangaError::ProtectedContent(_)
                | UrlMangaError::Challenge { .. }
                | UrlMangaError::CanvasProtected { .. }
                | UrlMangaError::Cancelled
                | UrlMangaError::InvalidUrl(_)),
            ) => return Err(e),
            Err(net_err) => {
                if !web.available() {
                    return Err(net_err);
                }
                initial_http_transport_failed = true;
                let w_t0 = std::time::Instant::now();
                let is_likely_series = !is_viewer_or_chapter_url(&base_url_obj)
                    && is_likely_series_page_url(&base_url_obj);
                let web_res = if is_likely_series {
                    ran_expanded_web_preview = true;
                    fetch_series_web_preview(base_url_obj.as_str(), web, cancel, effective_ua).await
                } else {
                    fetch_web_preview_with_ua(
                        base_url_obj.as_str(),
                        web,
                        cancel,
                        effective_ua,
                        false,
                    )
                    .await
                };
                web_ms = web_ms.saturating_add(w_t0.elapsed().as_millis());
                match web_res {
                    Ok(Some(preview_res)) if !preview_res.dom.is_empty() => {
                        used_webview = true;
                        if !preview_res.captured_json.is_empty() {
                            captured_json_blobs.push(preview_res.captured_json);
                        }
                        let initial_req_url = base_url_obj.clone();
                        let mut raw_final_url = base_url_obj.clone();
                        if let Some(ref fu) = preview_res.final_url
                            && let Ok(mut parsed_fu) = Url::parse(fu)
                            && validate_url(&parsed_fu, allow_local).is_ok()
                        {
                            raw_final_url = parsed_fu.clone();
                            parsed_fu.set_fragment(None);
                            strip_tracking_query(&mut parsed_fu);
                            base_url_obj = parsed_fu;
                        }
                        if let Some(gate) = check_access_block_for_request(
                            None,
                            None,
                            &initial_req_url,
                            &raw_final_url,
                            &preview_res.dom,
                        ) {
                            return Err(gate);
                        }
                        preview_res.dom
                    }
                    Err(
                        e @ (UrlMangaError::LoginRequired(_)
                        | UrlMangaError::PaidContent(_)
                        | UrlMangaError::ProtectedContent(_)
                        | UrlMangaError::Challenge { .. }
                        | UrlMangaError::CanvasProtected { .. }
                        | UrlMangaError::Cancelled),
                    ) => return Err(e),
                    _ => return Err(net_err),
                }
            }
        }
    };

    let mut viewer_hint = is_viewer_or_chapter_url(&base_url_obj);
    let initial_host_now = base_url_obj.host_str().unwrap_or("").to_owned();
    let (
        initial_parent_url,
        initial_chaps,
        initial_chap_num,
        initial_has_opt_chaps,
        mut initial_series_snapshot,
    ) = {
        let initial_doc = Html::parse_document(&active_html);
        if viewer_hint {
            let parent = extract_parent_series_url(&initial_doc, &base_url_obj);
            let chap_num = chapter_number_from_doc(&initial_doc);
            let has_opt = !chapter_from_option(&initial_doc, &base_url_obj).is_empty();
            (parent, Vec::new(), chap_num, has_opt, None)
        } else {
            let chaps = extract_chapter_list(&initial_doc, &base_url_obj);
            let snap = (!chaps.is_empty()).then(|| {
                let t = extract_series_title(&initial_doc, &base_url_obj);
                let sm = extract_series_metadata_from_doc(
                    &initial_doc,
                    &base_url_obj,
                    &t,
                    &initial_host_now,
                );
                let covers = extract_cover_candidates(&initial_doc, &base_url_obj);
                let pag_base = find_html_series_pagination_base_doc(&initial_doc, &base_url_obj);
                let sample = chaps.first().and_then(|ch| Url::parse(&ch.url).ok());
                let from_json = extract_chapters_from_embedded_json_doc(
                    &initial_doc,
                    &base_url_obj,
                    sample.as_ref(),
                );
                (t, sm, covers, pag_base, from_json)
            });
            (None, chaps, None, false, snap)
        }
    };
    let initial_series_hint = initial_parent_url.is_some();
    let mut is_chapter_doc = if let Some(web_is_chap) = initial_web_preview {
        web_is_chap || initial_series_hint
    } else if !viewer_hint && is_likely_series_page_url(&base_url_obj) {
        false
    } else {
        let has_inline_pages =
            !select_image_groups(extract_layer_html(&active_html, &base_url_obj), None, false)
                .is_empty()
                || !select_image_groups(
                    extract_layer_raw(&active_html, &base_url_obj),
                    None,
                    false,
                )
                .is_empty();
        let pages = if initial_series_hint
            || (initial_chaps.len() >= MIN_PAGE_COUNT && !has_inline_pages && !viewer_hint)
        {
            None
        } else {
            is_chapter_document(c, &active_html, &base_url_obj, cancel).await
        };
        pages.is_some() || initial_series_hint
    };
    let mut active_doc_dirty = false;
    if !used_webview
        && !is_chapter_doc
        && (initial_chaps.is_empty() || (viewer_hint && initial_chaps.len() < MIN_PAGE_COUNT))
        && web.available()
    {
        let w_t0 = std::time::Instant::now();
        let preview_opt = if !viewer_hint && is_likely_series_page_url(&base_url_obj) {
            ran_expanded_web_preview = true;
            fetch_series_web_preview(base_url_obj.as_str(), web, cancel, effective_ua).await?
        } else {
            if !viewer_hint || learned_layer == Some(4) {
                ran_expanded_web_preview = true;
            }
            fetch_web_preview_with_ua(
                base_url_obj.as_str(),
                web,
                cancel,
                effective_ua,
                !viewer_hint || learned_layer == Some(4),
            )
            .await?
        };
        web_ms = web_ms.saturating_add(w_t0.elapsed().as_millis());
        if let Some(preview_res) = preview_opt {
            used_webview = true;
            if !preview_res.captured_json.is_empty() {
                captured_json_blobs.push(preview_res.captured_json);
            }
            let initial_req_url = base_url_obj.clone();
            let mut raw_final_url = base_url_obj.clone();
            if let Some(ref fu) = preview_res.final_url
                && let Ok(mut parsed_fu) = Url::parse(fu)
                && validate_url(&parsed_fu, allow_local).is_ok()
            {
                raw_final_url = parsed_fu.clone();
                parsed_fu.set_fragment(None);
                strip_tracking_query(&mut parsed_fu);
                base_url_obj = parsed_fu;
                viewer_hint = is_viewer_or_chapter_url(&base_url_obj);
            }
            if !preview_res.dom.is_empty() {
                if let Some(gate) = check_access_block_for_request(
                    None,
                    None,
                    &initial_req_url,
                    &raw_final_url,
                    &preview_res.dom,
                ) {
                    return Err(gate);
                }
                active_html = preview_res.dom;
                active_doc_dirty = true;
                initial_series_snapshot = None;
            }
            is_chapter_doc = preview_res.is_chapter_doc;
        }
    }
    if is_chapter_doc && !viewer_hint {
        let looks_series = is_likely_series_page_url(&base_url_obj);
        let rendered_doc_chaps = if looks_series {
            Vec::new()
        } else if !active_doc_dirty && !initial_chaps.is_empty() {
            initial_chaps.clone()
        } else {
            extract_chapter_list(&Html::parse_document(&active_html), &base_url_obj)
        };
        if looks_series || rendered_doc_chaps.len() >= 2 {
            is_chapter_doc = false;
        }
    }
    if !is_chapter_doc && viewer_hint {
        let confirmed_chapter = if active_doc_dirty {
            let doc = Html::parse_document(&active_html);
            extract_parent_series_url(&doc, &base_url_obj).is_some()
                || chapter_number_from_doc(&doc).is_some()
                || !chapter_from_option(&doc, &base_url_obj).is_empty()
        } else {
            initial_parent_url.is_some() || initial_chap_num.is_some() || initial_has_opt_chaps
        };
        if confirmed_chapter {
            is_chapter_doc = true;
        }
    }
    let host = base_url_obj.host_str().unwrap_or("").to_owned();

    if is_chapter_doc {
        let (series_url_opt, cur_chap_num) = if active_doc_dirty {
            let doc = Html::parse_document(&active_html);
            let parent = extract_parent_series_url(&doc, &base_url_obj);
            let chap_n = chapter_number_from_doc(&doc).or_else(|| {
                extract_chapter_number_str(
                    &percent_decode_str(base_url_obj.path()).decode_utf8_lossy(),
                )
            });
            (parent, chap_n)
        } else {
            let chap_n = initial_chap_num.or_else(|| {
                extract_chapter_number_str(
                    &percent_decode_str(base_url_obj.path()).decode_utf8_lossy(),
                )
            });
            (initial_parent_url.clone(), chap_n)
        };
        let mut series_url = base_url_obj.to_string();
        let mut title = String::new();
        let mut tags = Vec::new();
        let mut cover_candidates = Vec::new();
        let mut synopsis = String::new();
        let mut display_name = Vec::new();
        let mut alt_name_item = Vec::new();
        let mut got_series_meta = false;
        let mut found_chapters = Vec::new();
        let mut winning_layer: Option<u8> = None;

        if let Some(ref su) = series_url_opt
            && let Ok(series_parsed_url) = Url::parse(su)
        {
            let same_host_blocked = initial_http_transport_failed
                && file_stem_prefix(&series_parsed_url) == file_stem_prefix(&base_url_obj);
            let s_t0 = std::time::Instant::now();
            let su_norm = su.trim_end_matches('/');
            let series_html_opt = if let Some((pref_u, pref_html)) = prefetched_parent.take()
                && pref_u.trim_end_matches('/') == su_norm
            {
                Some(pref_html)
            } else if let Some((flight_u, flight_fut)) = in_flight_parent.take() {
                if flight_u.trim_end_matches('/') == su_norm
                    && active_clearance.is_none()
                    && !same_host_blocked
                {
                    flight_fut.await.ok().map(|(h, _)| h)
                } else {
                    drop(flight_fut);
                    if (active_clearance.is_some() || same_host_blocked) && web.available() {
                        None
                    } else {
                        fetch_html(c, su, base_url_obj.as_str(), cancel).await.ok()
                    }
                }
            } else if (active_clearance.is_some() || same_host_blocked) && web.available() {
                None
            } else {
                fetch_html(c, su, base_url_obj.as_str(), cancel).await.ok()
            };
            series_http_ms = s_t0.elapsed().as_millis();
            let (mut parsed_chaps, series_pag_base, from_json_static, mut series_meta_opt) =
                if let Some(ref h) = series_html_opt {
                    let sdoc = Html::parse_document(h);
                    let chs = extract_chapter_list_preferred(
                        &sdoc,
                        &series_parsed_url,
                        Some(&base_url_obj),
                    );
                    let pag = find_html_series_pagination_base_doc(&sdoc, &series_parsed_url);
                    let fj = extract_chapters_from_embedded_json_doc(
                        &sdoc,
                        &series_parsed_url,
                        Some(&base_url_obj),
                    );
                    let st = extract_series_title(&sdoc, &series_parsed_url);
                    let meta = (!is_bad_series_title(&st) && st != host).then(|| {
                        let sm =
                            extract_series_metadata_from_doc(&sdoc, &series_parsed_url, &st, &host);
                        let covers = extract_cover_candidates(&sdoc, &series_parsed_url);
                        (st, sm, covers)
                    });
                    (chs, pag, fj, meta)
                } else {
                    (Vec::new(), None, Vec::new(), None)
                };
            if !parsed_chaps.is_empty()
                && active_clearance.is_none()
                && let Some(ref series_html_ref) = series_html_opt
            {
                let e_t0 = std::time::Instant::now();
                parsed_chaps = fetch_paginated_series_chapters_with_base(
                    c,
                    &series_parsed_url,
                    series_pag_base,
                    parsed_chaps,
                    Some(&base_url_obj),
                    cancel,
                )
                .await;
                parsed_chaps = expand_truncated_chapters(
                    c,
                    &series_parsed_url,
                    series_html_ref,
                    parsed_chaps,
                    Some(&base_url_obj),
                    cancel,
                )
                .await;
                expand_ms = expand_ms.saturating_add(e_t0.elapsed().as_millis());
            }
            if !from_json_static.is_empty() {
                let prev_len = parsed_chaps.len();
                parsed_chaps =
                    merge_richer_chapters(parsed_chaps, from_json_static, &series_parsed_url);
                if parsed_chaps.len() > prev_len {
                    winning_layer = Some(2);
                }
            }
            let needs_series_web = parsed_chaps.is_empty()
                || series_html_opt.as_deref().is_some_and(|h| {
                    (parsed_chaps.len() <= 25 && chapters_look_truncated(&parsed_chaps, h))
                        || (crate::url_manga::is_spa_shell_html(h) && parsed_chaps.len() <= 12)
                });
            if needs_series_web && web.available() {
                let w_t0 = std::time::Instant::now();
                let preview_opt = fetch_series_web_preview(su, web, cancel, effective_ua).await;
                web_ms = web_ms.saturating_add(w_t0.elapsed().as_millis());
                if let Ok(Some(preview_series_res)) = preview_opt
                    && !preview_series_res.dom.is_empty()
                {
                    if !preview_series_res.captured_json.is_empty() {
                        let (cap_chaps, seed) = extract_chapters_from_captured_json(
                            &preview_series_res.captured_json,
                            &series_parsed_url,
                            Some(&base_url_obj),
                        );
                        let cap_chaps = if let Some((seed_u, seed_v)) = seed
                            && !cap_chaps.is_empty()
                        {
                            let pctx = PaginationCtx {
                                client: c,
                                web,
                                base: &series_parsed_url,
                                current_chap: Some(&base_url_obj),
                                ua: effective_ua,
                                cancel,
                            };
                            paginate_captured_json_chapters(&pctx, &seed_u, &seed_v, cap_chaps)
                                .await
                        } else {
                            cap_chaps
                        };
                        let prev_len = parsed_chaps.len();
                        parsed_chaps =
                            merge_richer_chapters(parsed_chaps, cap_chaps, &series_parsed_url);
                        if parsed_chaps.len() > prev_len {
                            winning_layer = Some(3);
                        }
                    }
                    let (rendered_chaps, from_rendered_json, rendered_meta) = {
                        let rendered_doc = Html::parse_document(&preview_series_res.dom);
                        let rch = extract_chapter_list_preferred(
                            &rendered_doc,
                            &series_parsed_url,
                            Some(&base_url_obj),
                        );
                        let rfj = extract_chapters_from_embedded_json_doc(
                            &rendered_doc,
                            &series_parsed_url,
                            Some(&base_url_obj),
                        );
                        let st = extract_series_title(&rendered_doc, &series_parsed_url);
                        let rmeta = (!is_bad_series_title(&st) && st != host).then(|| {
                            let sm = extract_series_metadata_from_doc(
                                &rendered_doc,
                                &series_parsed_url,
                                &st,
                                &host,
                            );
                            let covers =
                                extract_cover_candidates(&rendered_doc, &series_parsed_url);
                            (st, sm, covers)
                        });
                        (rch, rfj, rmeta)
                    };
                    used_webview = true;
                    let prev_len = parsed_chaps.len();
                    parsed_chaps =
                        merge_richer_chapters(parsed_chaps, rendered_chaps, &series_parsed_url);
                    if parsed_chaps.len() > prev_len {
                        winning_layer = Some(4);
                    }
                    let prev_len = parsed_chaps.len();
                    parsed_chaps =
                        merge_richer_chapters(parsed_chaps, from_rendered_json, &series_parsed_url);
                    if parsed_chaps.len() > prev_len {
                        winning_layer = Some(2);
                    }
                    let wp_ctx = WebSeriesPaginationCtx {
                        web,
                        series_url: &series_parsed_url,
                        preferred_chap: Some(&base_url_obj),
                        ua: effective_ua,
                        cancel,
                    };
                    let before_web_pag = parsed_chaps.len();
                    let detected_pag = detect_dom_chapter_pagination(&preview_series_res.dom);
                    parsed_chaps = fetch_paginated_series_web_chapters(
                        &wp_ctx,
                        &preview_series_res.dom,
                        parsed_chaps,
                    )
                    .await;
                    if parsed_chaps.len() > before_web_pag {
                        winning_layer = Some(4);
                    }
                    tracing::info!(
                        dom_len = preview_series_res.dom.len(),
                        cap_json_len = preview_series_res.captured_json.len(),
                        detected_pages = detected_pag.map_or(0, |p| p.0),
                        expected_total = detected_pag.and_then(|p| p.1).unwrap_or(0),
                        rendered_chapters = before_web_pag,
                        paginated_chapters = parsed_chaps.len(),
                        "chapter-origin series chapter discovery summary"
                    );
                    if (!parsed_chaps.is_empty() || series_meta_opt.is_none())
                        && rendered_meta.is_some()
                    {
                        series_meta_opt = rendered_meta;
                    }
                }
            }
            if let Some((series_doc_title, sm, series_covers)) = series_meta_opt {
                series_url = su.clone();
                title = series_doc_title;
                tags = sm.tags;
                synopsis = sm.synopsis;
                display_name = sm.display_name;
                alt_name_item = sm.alt_titles_list;
                cover_candidates = series_covers;
                found_chapters = parsed_chaps;
                got_series_meta = true;
                if !found_chapters.is_empty() && winning_layer.is_none() {
                    winning_layer = Some(1);
                }
            }
        }
        if !got_series_meta || cover_candidates.is_empty() || found_chapters.len() < 2 {
            let doc = Html::parse_document(&active_html);
            if !got_series_meta {
                title = extract_series_title(&doc, &base_url_obj);
                let cm = extract_series_metadata_from_doc(&doc, &base_url_obj, &title, &host);
                tags = cm.tags;
                synopsis = cm.synopsis;
                display_name = cm.display_name;
                alt_name_item = cm.alt_titles_list;
                cover_candidates = extract_cover_candidates(&doc, &base_url_obj);
            } else if cover_candidates.is_empty() {
                cover_candidates = extract_cover_candidates(&doc, &base_url_obj);
            }
            if found_chapters.len() < 2 {
                let from_json = extract_chapters_from_embedded_json_doc(
                    &doc,
                    &base_url_obj,
                    Some(&base_url_obj),
                );
                if from_json.len() > found_chapters.len() {
                    found_chapters = from_json;
                    winning_layer = Some(2);
                }
            }
        }
        if found_chapters.len() < 2 {
            for blob in &captured_json_blobs {
                let (cap_chaps, seed) =
                    extract_chapters_from_captured_json(blob, &base_url_obj, Some(&base_url_obj));
                let cap_chaps = if let Some((seed_u, seed_v)) = seed
                    && !cap_chaps.is_empty()
                {
                    let pctx = PaginationCtx {
                        client: c,
                        web,
                        base: &base_url_obj,
                        current_chap: Some(&base_url_obj),
                        ua: effective_ua,
                        cancel,
                    };
                    paginate_captured_json_chapters(&pctx, &seed_u, &seed_v, cap_chaps).await
                } else {
                    cap_chaps
                };
                if cap_chaps.len() > found_chapters.len() {
                    found_chapters = cap_chaps;
                    winning_layer = Some(3);
                }
            }
        }
        if found_chapters.len() < 2 {
            let from_cur = extract_chapter_list(&Html::parse_document(&active_html), &base_url_obj);
            if from_cur.len() > found_chapters.len() {
                found_chapters = from_cur;
                winning_layer = Some(4);
            }
        }
        if found_chapters.len() < 2
            && web.available()
            && captured_json_blobs.is_empty()
            && let Ok(Some(preview_cur_res)) =
                fetch_web_preview_with_ua(base_url_obj.as_str(), web, cancel, effective_ua, true)
                    .await
        {
            if !preview_cur_res.captured_json.is_empty() {
                let (cap_chaps, seed) = extract_chapters_from_captured_json(
                    &preview_cur_res.captured_json,
                    &base_url_obj,
                    Some(&base_url_obj),
                );
                let cap_chaps = if let Some((seed_u, seed_v)) = seed
                    && !cap_chaps.is_empty()
                {
                    let pctx = PaginationCtx {
                        client: c,
                        web,
                        base: &base_url_obj,
                        current_chap: Some(&base_url_obj),
                        ua: effective_ua,
                        cancel,
                    };
                    paginate_captured_json_chapters(&pctx, &seed_u, &seed_v, cap_chaps).await
                } else {
                    cap_chaps
                };
                if cap_chaps.len() > found_chapters.len() {
                    found_chapters = cap_chaps;
                    winning_layer = Some(3);
                }
            }
            if found_chapters.len() < 2 && !preview_cur_res.dom.is_empty() {
                let dom_chaps = extract_chapter_list(
                    &Html::parse_document(&preview_cur_res.dom),
                    &base_url_obj,
                );
                if dom_chaps.len() > found_chapters.len() {
                    found_chapters = dom_chaps;
                    winning_layer = Some(4);
                }
            }
        }
        if found_chapters.len() < 2 && !initial_http_transport_failed {
            let walked = walk_chapter_links(c, &base_url_obj, &active_html, cancel).await;
            if walked.len() > found_chapters.len() {
                found_chapters = walked;
                winning_layer = Some(5);
            }
        }
        if found_chapters.len() < 2 && !initial_http_transport_failed {
            let prefix = Url::parse(&series_url)
                .ok()
                .map(|u| u.path().trim_end_matches('/').to_owned())
                .filter(|p| p.len() > 1)
                .unwrap_or_default();
            let from_rel = extract_chapters_from_rel_feed_sitemap(
                c,
                &active_html,
                &base_url_obj,
                &prefix,
                cancel,
            )
            .await;
            if from_rel.len() > found_chapters.len() {
                found_chapters = from_rel;
                winning_layer = Some(5);
            }
        }
        if found_chapters.len() < 2 && active_clearance.is_none() && !initial_http_transport_failed
        {
            let probed = probe_chapters_by_url_number(c, &base_url_obj, cancel).await;
            if probed.len() > found_chapters.len() {
                found_chapters = probed;
                winning_layer = Some(6);
            }
        }
        found_chapters = validate_and_normalize_chapters(found_chapters, &base_url_obj);
        if let (Some(root), Some(layer)) = (runtime_root, winning_layer)
            && !host.is_empty()
            && !found_chapters.is_empty()
        {
            record_meta_strategy(root, &host, layer);
        }
        let found_real_list = found_chapters.len() >= 2
            || (found_chapters.len() == 1 && series_url != base_url_obj.as_str());
        let base_norm = base_url_obj.as_str().trim_end_matches('/');
        let has_current = found_chapters.iter().any(|ch| {
            ch.url.trim_end_matches('/') == base_norm
                || (cur_chap_num.is_some() && ch.chapter_num == cur_chap_num)
        });
        if !has_current {
            let label =
                cur_chap_num.map_or_else(|| "Chapter 1".to_owned(), |n| format!("Chapter {n}"));
            found_chapters.push(FoundChapter {
                url: base_url_obj.to_string(),
                display_name: label,
                chapter_num: cur_chap_num.or(Some(1.0)),
            });
            found_chapters.sort_by(|a, b| match (a.chapter_num, b.chapter_num) {
                (Some(x), Some(y)) => x.total_cmp(&y),
                _ => std::cmp::Ordering::Equal,
            });
        }
        tracing::info!(
            init_http_ms,
            series_http_ms,
            expand_ms,
            web_ms,
            chapters = found_chapters.len(),
            used_webview,
            "fetch_series_info timings"
        );
        return Ok(SeriesInfo {
            url: series_url,
            series_title: title,
            tags,
            synopsis,
            display_name,
            alt_titles_list: alt_name_item,
            cover_data: None,
            cover_image_url: cover_candidates.into_iter().next(),
            found_chapters,
            start_chapter_url: Some(base_url_obj.to_string()),
            metadata_missing: !found_real_list,
            used_webview,
        });
    }

    drop(in_flight_parent);

    let (
        title,
        tags,
        cover_candidates,
        mut found_chapters,
        synopsis,
        display_name,
        alt_name_item,
        series_pag_base,
        from_json,
    ) = if let Some((t, sm, covers, pag_base, fj)) = initial_series_snapshot {
        (
            t,
            sm.tags,
            covers,
            initial_chaps,
            sm.synopsis,
            sm.display_name,
            sm.alt_titles_list,
            pag_base,
            fj,
        )
    } else {
        let doc = Html::parse_document(&active_html);
        let t = extract_series_title(&doc, &base_url_obj);
        let sm = extract_series_metadata_from_doc(&doc, &base_url_obj, &t, &host);
        let chaps = if !used_webview && !initial_chaps.is_empty() {
            initial_chaps
        } else {
            extract_chapter_list(&doc, &base_url_obj)
        };
        let covers = extract_cover_candidates(&doc, &base_url_obj);
        let pag_base = find_html_series_pagination_base_doc(&doc, &base_url_obj);
        let sample = chaps.first().and_then(|ch| Url::parse(&ch.url).ok());
        let fj = extract_chapters_from_embedded_json_doc(&doc, &base_url_obj, sample.as_ref());
        (
            t,
            sm.tags,
            covers,
            chaps,
            sm.synopsis,
            sm.display_name,
            sm.alt_titles_list,
            pag_base,
            fj,
        )
    };
    if !found_chapters.is_empty() && active_clearance.is_none() {
        let e_t0 = std::time::Instant::now();
        found_chapters = fetch_paginated_series_chapters_with_base(
            c,
            &base_url_obj,
            series_pag_base,
            found_chapters,
            None,
            cancel,
        )
        .await;
        found_chapters =
            expand_truncated_chapters(c, &base_url_obj, &active_html, found_chapters, None, cancel)
                .await;
        expand_ms = expand_ms.saturating_add(e_t0.elapsed().as_millis());
    }
    let dom_initial_count = found_chapters.len();
    let sample_chap = found_chapters
        .first()
        .and_then(|ch| Url::parse(&ch.url).ok());
    let embedded_json_count = from_json.len();
    found_chapters = merge_richer_chapters(found_chapters, from_json, &base_url_obj);
    let mut captured_json_count = 0_usize;
    let mut expanded_dom_count = 0_usize;
    for blob in &captured_json_blobs {
        let cur_sample = sample_chap.clone().or_else(|| {
            found_chapters
                .first()
                .and_then(|ch| Url::parse(&ch.url).ok())
        });
        let (cap_chaps, seed) =
            extract_chapters_from_captured_json(blob, &base_url_obj, cur_sample.as_ref());
        let cap_chaps = if let Some((seed_u, seed_v)) = seed
            && !cap_chaps.is_empty()
        {
            let pctx = PaginationCtx {
                client: c,
                web,
                base: &base_url_obj,
                current_chap: cur_sample.as_ref(),
                ua: effective_ua,
                cancel,
            };
            paginate_captured_json_chapters(&pctx, &seed_u, &seed_v, cap_chaps).await
        } else {
            cap_chaps
        };
        captured_json_count = captured_json_count.max(cap_chaps.len());
        found_chapters = merge_richer_chapters(found_chapters, cap_chaps, &base_url_obj);
    }
    let is_spa_html = crate::url_manga::is_spa_shell_html(&active_html);
    let needs_expand_web = !ran_expanded_web_preview
        && !used_webview
        && (found_chapters.is_empty()
            || (found_chapters.len() <= 25
                && chapters_look_truncated(&found_chapters, &active_html))
            || (is_spa_html && found_chapters.len() <= 12));
    if needs_expand_web
        && web.available()
        && let Ok(Some(expanded_res)) =
            fetch_series_web_preview(base_url_obj.as_str(), web, cancel, effective_ua).await
        && !expanded_res.dom.is_empty()
    {
        let dom_chaps =
            extract_chapter_list(&Html::parse_document(&expanded_res.dom), &base_url_obj);
        used_webview = true;
        expanded_dom_count = dom_chaps.len();
        found_chapters = merge_richer_chapters(found_chapters, dom_chaps, &base_url_obj);
        let cur_sample = found_chapters
            .first()
            .and_then(|ch| Url::parse(&ch.url).ok())
            .or(sample_chap);
        if !expanded_res.captured_json.is_empty() {
            let (cap_chaps, seed) = extract_chapters_from_captured_json(
                &expanded_res.captured_json,
                &base_url_obj,
                cur_sample.as_ref(),
            );
            let cap_chaps = if let Some((seed_u, seed_v)) = seed
                && !cap_chaps.is_empty()
            {
                let pctx = PaginationCtx {
                    client: c,
                    web,
                    base: &base_url_obj,
                    current_chap: cur_sample.as_ref(),
                    ua: effective_ua,
                    cancel,
                };
                paginate_captured_json_chapters(&pctx, &seed_u, &seed_v, cap_chaps).await
            } else {
                cap_chaps
            };
            captured_json_count = captured_json_count.max(cap_chaps.len());
            found_chapters = merge_richer_chapters(found_chapters, cap_chaps, &base_url_obj);
        }
        let embedded_chaps = extract_chapters_from_embedded_json(
            &expanded_res.dom,
            &base_url_obj,
            cur_sample.as_ref(),
        );
        found_chapters = merge_richer_chapters(found_chapters, embedded_chaps, &base_url_obj);
        let wp_ctx = WebSeriesPaginationCtx {
            web,
            series_url: &base_url_obj,
            preferred_chap: cur_sample.as_ref(),
            ua: effective_ua,
            cancel,
        };
        found_chapters =
            fetch_paginated_series_web_chapters(&wp_ctx, &expanded_res.dom, found_chapters).await;
        expanded_dom_count = expanded_dom_count.max(found_chapters.len());
    } else if ran_expanded_web_preview && web.available() {
        let cur_sample = found_chapters
            .first()
            .and_then(|ch| Url::parse(&ch.url).ok())
            .or(sample_chap);
        let wp_ctx = WebSeriesPaginationCtx {
            web,
            series_url: &base_url_obj,
            preferred_chap: cur_sample.as_ref(),
            ua: effective_ua,
            cancel,
        };
        found_chapters =
            fetch_paginated_series_web_chapters(&wp_ctx, &active_html, found_chapters).await;
    }
    tracing::info!(
        init_http_ms,
        series_http_ms,
        expand_ms,
        web_ms,
        dom_initial = dom_initial_count,
        embedded_json = embedded_json_count,
        captured_json = captured_json_count,
        expanded_dom = expanded_dom_count,
        final_chapters = found_chapters.len(),
        used_webview,
        "series chapter discovery summary"
    );
    if found_chapters.is_empty() {
        let markers = detect_challenge_markers(None, None, &active_html, false);
        if !markers.is_empty() {
            return Err(UrlMangaError::Challenge {
                url: base_url_obj.to_string(),
                status: None,
                markers,
            });
        }
        if is_protected_canvas_html(&active_html) {
            return Err(UrlMangaError::ProtectedContent(base_url_obj.to_string()));
        }
        return Err(UrlMangaError::NoChapters(base_url_obj.to_string()));
    }
    Ok(SeriesInfo {
        url: base_url_obj.to_string(),
        series_title: title,
        tags,
        synopsis,
        display_name,
        alt_titles_list: alt_name_item,
        cover_data: None,
        cover_image_url: cover_candidates.into_iter().next(),
        found_chapters,
        start_chapter_url: None,
        metadata_missing: false,
        used_webview,
    })
}

fn discover_same_domain_chapter_page_urls(
    html: &str,
    current_url: &Url,
    series_url: &Url,
    visited: &HashSet<String>,
) -> Vec<Url> {
    let doc = Html::parse_document(html);
    let Ok(sel) = Selector::parse("a[href]") else {
        return Vec::new();
    };
    let mut out = Vec::new();
    let mut queued = HashSet::new();
    for a in doc.select(&sel) {
        let Some(href) = a.value().attr("href").map(str::trim) else {
            continue;
        };
        if href.is_empty()
            || href.starts_with('#')
            || href.to_ascii_lowercase().starts_with("javascript:")
        {
            continue;
        }
        let Some(resolved_str) = resolve_relative_url(current_url, href) else {
            continue;
        };
        let Ok(parsed) = Url::parse(&resolved_str) else {
            continue;
        };
        if !crate::engine_tune::is_same_domain_url(&parsed, series_url) {
            continue;
        }
        let text = a.text().collect::<Vec<_>>().join(" ");
        if crate::engine_tune::is_login_or_paid_chapter_link(&parsed, &text) {
            continue;
        }
        let rel_next = a
            .value()
            .attr("rel")
            .is_some_and(|r| r.to_ascii_lowercase().contains("next"));
        let query_has_page = parsed.query_pairs().any(|(k, v)| {
            matches!(
                k.to_ascii_lowercase().as_str(),
                "page" | "p" | "pg" | "cpage"
            ) && v.parse::<u32>().is_ok_and(|n| n >= 2)
        });
        let path_has_page = parsed.path().to_ascii_lowercase().contains("/page/");
        if !rel_next && !query_has_page && !path_has_page {
            continue;
        }
        let norm = parsed.as_str().trim_end_matches('/').to_ascii_lowercase();
        if !visited.contains(&norm) && queued.insert(norm) {
            out.push(parsed);
        }
    }
    out
}

pub async fn collect_expanded_chapters_static(
    c: &Client,
    series_url: &Url,
    first_html: &str,
    baseline: &[FoundChapter],
    level: i8,
    cancel: &CancellationToken,
) -> Vec<FoundChapter> {
    if level <= 0 || cancel.is_cancelled() {
        return Vec::new();
    }
    let abs_lvl = usize::from(level.clamp(1, 40).unsigned_abs());
    let max_extra_pages = abs_lvl.div_ceil(4).clamp(1, 11);
    let mut seen_urls: HashSet<String> = baseline
        .iter()
        .map(|ch| ch.url.trim_end_matches('/').to_ascii_lowercase())
        .collect();
    let mut visited_pages: HashSet<String> = HashSet::new();
    visited_pages.insert(
        series_url
            .as_str()
            .trim_end_matches('/')
            .to_ascii_lowercase(),
    );

    let mut queue: std::collections::VecDeque<Url> =
        discover_same_domain_chapter_page_urls(first_html, series_url, series_url, &visited_pages)
            .into_iter()
            .collect();
    let mut extras = Vec::new();
    let started = std::time::Instant::now();
    let mut fetched = 0usize;

    while let Some(next_u) = queue.pop_front() {
        if cancel.is_cancelled()
            || fetched >= max_extra_pages
            || started.elapsed() > std::time::Duration::from_secs(20)
        {
            break;
        }
        let norm_page = next_u.as_str().trim_end_matches('/').to_ascii_lowercase();
        if !visited_pages.insert(norm_page) {
            continue;
        }
        fetched += 1;
        let Ok(Ok(page_html)) = tokio::time::timeout(
            std::time::Duration::from_secs(5),
            fetch_html(c, next_u.as_str(), series_url.as_str(), cancel),
        )
        .await
        else {
            break;
        };
        let doc = Html::parse_document(&page_html);
        let page_chaps = extract_chapter_list_preferred(&doc, &next_u, None);
        let mut added_here = 0usize;
        for ch in page_chaps {
            let Ok(parsed) = Url::parse(&ch.url) else {
                continue;
            };
            if !crate::engine_tune::is_same_domain_url(&parsed, series_url)
                || crate::engine_tune::is_login_or_paid_chapter_link(&parsed, &ch.display_name)
            {
                continue;
            }
            let key = ch.url.trim_end_matches('/').to_ascii_lowercase();
            if seen_urls.insert(key) {
                extras.push(ch);
                added_here += 1;
            }
        }
        if added_here == 0 {
            break;
        }
        for more in
            discover_same_domain_chapter_page_urls(&page_html, &next_u, series_url, &visited_pages)
        {
            queue.push_back(more);
        }
    }
    extras
}

fn filter_safe_same_domain_chapters(
    chapters: Vec<FoundChapter>,
    series_url: &Url,
) -> Vec<FoundChapter> {
    chapters
        .into_iter()
        .filter(|ch| {
            Url::parse(&ch.url).is_ok_and(|parsed| {
                crate::engine_tune::is_same_domain_url(&parsed, series_url)
                    && !crate::engine_tune::is_login_or_paid_chapter_link(&parsed, &ch.display_name)
            })
        })
        .collect()
}

async fn paginate_webview_chapter_pages(
    series_url: &Url,
    first_dom: &str,
    web: &dyn WebViewBridge,
    ua: &str,
    max_extra_pages: usize,
    cancel: &CancellationToken,
    mut extras: Vec<FoundChapter>,
) -> Vec<FoundChapter> {
    let mut visited: HashSet<String> = HashSet::new();
    visited.insert(
        series_url
            .as_str()
            .trim_end_matches('/')
            .to_ascii_lowercase(),
    );
    let mut queue: std::collections::VecDeque<Url> =
        discover_same_domain_chapter_page_urls(first_dom, series_url, series_url, &visited)
            .into_iter()
            .collect();
    let mut fetched = 0usize;
    while let Some(next_u) = queue.pop_front() {
        if cancel.is_cancelled() || fetched >= max_extra_pages {
            break;
        }
        let norm = next_u.as_str().trim_end_matches('/').to_ascii_lowercase();
        if !visited.insert(norm) {
            continue;
        }
        fetched += 1;
        let Ok(Some(page_res)) = fetch_series_web_preview(next_u.as_str(), web, cancel, ua).await
        else {
            break;
        };
        if page_res.dom.is_empty() {
            break;
        }
        let before_len = extras.len();
        let page_chaps =
            extract_chapter_list_preferred(&Html::parse_document(&page_res.dom), series_url, None);
        extras = merge_richer_chapters(extras, page_chaps, series_url);
        if !page_res.captured_json.is_empty() {
            let (c2, _) =
                extract_chapters_from_captured_json(&page_res.captured_json, series_url, None);
            extras = merge_richer_chapters(extras, c2, series_url);
        }
        if extras.len() <= before_len {
            break;
        }
        for more in
            discover_same_domain_chapter_page_urls(&page_res.dom, &next_u, series_url, &visited)
        {
            queue.push_back(more);
        }
    }
    extras
}

fn merge_captured_json_with_seed(
    raw_cap: &str,
    series_url: &Url,
    target: Vec<FoundChapter>,
    cap_seed: &mut Option<(String, serde_json::Value)>,
    cap_seed_chaps: &mut Vec<FoundChapter>,
) -> Vec<FoundChapter> {
    if raw_cap.is_empty() {
        return target;
    }
    let (cap_chaps, seed) = extract_chapters_from_captured_json(raw_cap, series_url, None);
    if let Some(s) = seed
        && !cap_chaps.is_empty()
    {
        *cap_seed = Some(s);
        cap_seed_chaps.clone_from(&cap_chaps);
    }
    merge_richer_chapters(target, cap_chaps, series_url)
}

pub async fn collect_expanded_chapters_webview(
    client: Option<&Client>,
    series_url: &Url,
    web: &dyn WebViewBridge,
    ua: &str,
    level: i8,
    cancel: &CancellationToken,
) -> Result<(String, Vec<FoundChapter>, Vec<FoundChapter>), UrlMangaError> {
    if cancel.is_cancelled() {
        return Err(UrlMangaError::Cancelled);
    }
    let tab = web
        .open(series_url.as_str(), ua, cancel)
        .await
        .map_err(UrlMangaError::Network)?;
    let _ = tab
        .eval_async(crate::url_manga::WAIT_SERIES_SPA, cancel)
        .await;
    let origin_dom = tab.html(cancel).await.unwrap_or_default();
    let origin_cap = tab
        .eval_str(crate::url_manga::COLLECT_CAPTURED_JSON, cancel)
        .await
        .unwrap_or_default();
    let challenge =
        crate::url_manga::failure::detect_challenge_markers(None, None, &origin_dom, false);
    if !challenge.is_empty() {
        tab.close().await;
        return Err(UrlMangaError::Challenge {
            url: series_url.to_string(),
            status: None,
            markers: challenge,
        });
    }
    let mut cap_seed: Option<(String, serde_json::Value)> = None;
    let mut cap_seed_chaps: Vec<FoundChapter> = Vec::new();
    let origin = merge_captured_json_with_seed(
        &origin_cap,
        series_url,
        extract_chapter_list_preferred(&Html::parse_document(&origin_dom), series_url, None),
        &mut cap_seed,
        &mut cap_seed_chaps,
    );
    let origin = filter_safe_same_domain_chapters(origin, series_url);

    let mut active_dom = origin_dom;
    let mut extras = Vec::new();
    if level > 0 && !cancel.is_cancelled() {
        let abs_lvl = usize::from(level.clamp(1, 40).unsigned_abs());
        let max_clicks = abs_lvl.div_ceil(4).clamp(1, 10);
        let click_js = crate::engine_tune::build_chapter_expand_click_js(max_clicks);
        let _ = tab.eval_async(&click_js, cancel).await;
        let post_dom = tab.html(cancel).await.unwrap_or_default();
        let post_cap = tab
            .eval_str(crate::url_manga::COLLECT_CAPTURED_JSON, cancel)
            .await
            .unwrap_or_default();
        if !post_dom.is_empty() {
            let post_chaps =
                extract_chapter_list_preferred(&Html::parse_document(&post_dom), series_url, None);
            extras = merge_richer_chapters(extras, post_chaps, series_url);
            active_dom = post_dom;
        }
        extras = merge_captured_json_with_seed(
            &post_cap,
            series_url,
            extras,
            &mut cap_seed,
            &mut cap_seed_chaps,
        );
    }
    tab.close().await;
    if cancel.is_cancelled() {
        return Err(UrlMangaError::Cancelled);
    }
    if level > 0
        && !cancel.is_cancelled()
        && let (Some(c), Some((seed_u, seed_v))) = (client, cap_seed)
        && !cap_seed_chaps.is_empty()
    {
        let pctx = PaginationCtx {
            client: c,
            web,
            base: series_url,
            current_chap: None,
            ua,
            cancel,
        };
        let paginated =
            paginate_captured_json_chapters(&pctx, &seed_u, &seed_v, cap_seed_chaps).await;
        extras = merge_richer_chapters(extras, paginated, series_url);
    }
    if level > 0 && !cancel.is_cancelled() {
        let abs_lvl = usize::from(level.clamp(1, 40).unsigned_abs());
        let max_extra_pages = abs_lvl.div_ceil(5).clamp(1, 8);
        extras = paginate_webview_chapter_pages(
            series_url,
            &active_dom,
            web,
            ua,
            max_extra_pages,
            cancel,
            extras,
        )
        .await;
    }
    extras = filter_safe_same_domain_chapters(extras, series_url);
    Ok((active_dom, origin, extras))
}

fn split_title_segments(s: &str) -> String {
    s.trim_matches(|c: char| c.is_whitespace() || "-|–—:·•»«".contains(c))
        .to_string()
}

pub fn sanitize_title_text(s: &str) -> Vec<String> {
    static R: OnceLock<Regex> = OnceLock::new();
    let c = match chapter_number_regex().0.find(s) {
        Some(m) if !split_title_segments(&s[..m.start()]).is_empty() => {
            split_title_segments(&s[..m.start()])
        }
        Some(m) => split_title_segments(&s[m.end()..]),
        None => split_title_segments(s),
    };
    let a = split_title_segments(
        c.split(" | ")
            .next()
            .unwrap_or("")
            .split(" – ")
            .next()
            .unwrap_or("")
            .split(" — ")
            .next()
            .unwrap_or(""),
    );
    let b = split_title_segments(a.split(" - ").next().unwrap_or(""));
    let r = R.get_or_init(|| {
        Regex::new(r"(?i)^(?:đọc truyện tranh|đọc truyện|doc truyen tranh|doc truyen|truyện tranh|truyen tranh|truyện|truyen|read|manga)\s+|\s+(?:online|raw|manga)$").unwrap()
    });
    [b, a]
        .into_iter()
        .map(|x| split_title_segments(&r.replace_all(&x, "")))
        .filter(|x| x.chars().count() >= 2)
        .collect()
}

pub fn title_search_candidates(d: &Html) -> Vec<String> {
    let og = d
        .select(&Selector::parse(r#"meta[property="og:title"]"#).unwrap())
        .next()
        .and_then(|e| e.value().attr("content"))
        .unwrap_or("")
        .to_string();
    let mut result_list: Vec<String> = Vec::new();
    for t in [
        element_plain_text(d, "h1"),
        og,
        element_plain_text(d, "title"),
    ]
    .iter()
    .flat_map(|s| sanitize_title_text(s))
    {
        if !result_list
            .iter()
            .any(|x| x.to_lowercase() == t.to_lowercase())
        {
            result_list.push(t);
        }
    }
    result_list
}

pub fn alt_titles_list(d: &Html) -> Vec<String> {
    static R: OnceLock<Regex> = OnceLock::new();
    let re = R.get_or_init(|| {
        Regex::new(r"(?i)^\s*(?:tên khác|ten khac|tên gọi khác|other names?|alternative(?: titles?| names?)?|also known as|別名|別称|别名|又名|다른 이름)\s*[:：]?\s*").unwrap()
    });
    let sel = Selector::parse("li, p, div, span, td, dd, tr").unwrap();
    let compact_name = |e: ElementRef<'_>| {
        e.text()
            .collect::<Vec<_>>()
            .join(" ")
            .split_whitespace()
            .collect::<Vec<_>>()
            .join(" ")
    };
    let mut result_list: Vec<String> = Vec::new();
    for e in d.select(&sel) {
        let t = compact_name(e);
        let Some(m) = re.find(&t) else { continue };
        let mut r = t[m.end()..].to_string();
        if r.is_empty() {
            r = e
                .next_siblings()
                .find_map(ElementRef::wrap)
                .map(compact_name)
                .unwrap_or_default();
        }
        if r.chars().count() > 480 {
            continue;
        }
        for x in r
            .split(|c: char| ";,/|·、，；".contains(c))
            .map(|x| x.trim().to_string())
            .filter(|x| x.chars().count() >= 2 && x.chars().count() <= 200)
        {
            if !result_list
                .iter()
                .any(|y| y.to_lowercase() == x.to_lowercase())
            {
                result_list.push(x);
            }
        }
    }
    result_list.truncate(6);
    result_list
}

fn menu(e: &ElementRef<'_>) -> bool {
    let v = e.value();
    matches!(v.name(), "nav" | "header" | "footer" | "aside")
        || ["class", "id"].iter().any(|k| {
            v.attr(k).is_some_and(|s| {
                let s = s.to_lowercase();
                [
                    "menu",
                    "nav",
                    "sidebar",
                    "footer",
                    "widget",
                    "dropdown",
                    "breadcrumb",
                ]
                .iter()
                .any(|w| s.contains(w))
            })
        })
}

pub fn extract_html_tags(d: &Html, base_url_obj: &Url) -> Vec<String> {
    let ld = Selector::parse(r#"script[type="application/ld+json"]"#).unwrap();
    let ld_genre = Regex::new(r#""genre"\s*:\s*(\[[^\]]*\]|"[^"]*")"#).unwrap();
    let chapter_str = Regex::new(r#""([^"]+)""#).unwrap();
    for e in d.select(&ld) {
        let t = e.text().collect::<String>();
        if let Some(c) = ld_genre.captures(&t) {
            let mut seen = HashSet::new();
            let v: Vec<String> = chapter_str
                .captures_iter(&c[1])
                .flat_map(|x| {
                    x[1].split([',', ';', '、', '，', '；', '|'])
                        .map(|s| s.trim().to_owned())
                        .collect::<Vec<_>>()
                })
                .filter(|s| !s.is_empty() && seen.insert(s.to_lowercase()))
                .collect();
            if !v.is_empty() {
                return v;
            }
        }
    }
    let re = Regex::new(
        r"(?i)[/?&=](?:genres?|the-?loai|tags?|categor(?:y|ies)|danh-?muc|themes?)(?:[/=.]|$)",
    )
    .unwrap();
    let mut group_image_urls: Vec<(String, Vec<String>)> = Vec::new();
    for e in d.select(&Selector::parse("a[href]").unwrap()) {
        let Some(p) = e
            .value()
            .attr("href")
            .and_then(|h| resolve_relative_url(base_url_obj, h))
            .and_then(|u| Url::parse(&u).ok())
        else {
            continue;
        };
        if !re.is_match(
            &percent_decode_str(&format!("{}?{}", p.path(), p.query().unwrap_or("")))
                .decode_utf8_lossy(),
        ) || e.ancestors().filter_map(ElementRef::wrap).any(|x| menu(&x))
        {
            continue;
        }
        let t = e.text().collect::<String>().trim().to_string();
        if t.is_empty() || t.chars().count() > 30 {
            continue;
        }
        let id = format!("{:?}", e.parent().map(|x| x.id()));
        match group_image_urls.iter().position(|g| g.0 == id) {
            Some(i) => group_image_urls[i].1.push(t),
            None => group_image_urls.push((id, vec![t])),
        }
    }
    group_image_urls
        .into_iter()
        .next()
        .map(|g| g.1)
        .unwrap_or_default()
}

fn clean_synopsis_text(raw: &str) -> String {
    let decoded = raw
        .replace("&amp;", "&")
        .replace("&#34;", "\"")
        .replace("&quot;", "\"")
        .replace("&#39;", "'")
        .replace("&apos;", "'")
        .replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&nbsp;", " ");
    let mut out = String::with_capacity(decoded.len());
    let mut in_tag = false;
    for ch in decoded.chars() {
        match ch {
            '<' => {
                in_tag = true;
                out.push(' ');
            }
            '>' => {
                in_tag = false;
                out.push(' ');
            }
            _ if !in_tag => out.push(ch),
            _ => {}
        }
    }
    out.split_whitespace().collect::<Vec<_>>().join(" ")
}

pub fn extract_html_synopsis(d: &Html) -> String {
    let sel = Selector::parse(r#"[class*="summary" i], [class*="synopsis" i], [class*="description" i], [class*="gioi-thieu" i], [class*="tom-tat" i], [id*="summary" i], [id*="synopsis" i], [id*="description" i]"#).unwrap();
    d.select(&sel)
        .map(|e| clean_synopsis_text(&e.text().collect::<Vec<_>>().join(" ")))
        .find(|t| (40..=2000).contains(&t.chars().count()))
        .or_else(|| {
            let m = Selector::parse(r#"meta[property="og:description"], meta[name="description"]"#)
                .unwrap();
            d.select(&m)
                .filter_map(|e| e.value().attr("content"))
                .map(clean_synopsis_text)
                .find(|t| t.chars().count() >= 40)
        })
        .unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn page_metadata() {
        assert_eq!(
            sanitize_title_text("Foo Series Chapter 12 - Site")[0],
            "Foo Series"
        );
        assert_eq!(
            sanitize_title_text("Foo Series - Read Online | Site")[0],
            "Foo Series"
        );
        let g = Url::parse("http://a.com/s/foo").unwrap();
        let d = Html::parse_document(
            r#"<html><body><nav><a href="/the-loai/romance">Romance</a></nav><ul><li><label>Tên khác:</label> Fu Series; Foo</li><li><label>Thể loại:</label><a href="/the-loai/action">Hành động</a><a href="/the-loai/fantasy">Giả tưởng</a></li></ul><div class="summary">Một anh hùng trỗi dậy từ những tàn tro của vương quốc cũ, mang theo thanh gươm cuối cùng.</div></body></html>"#,
        );
        assert_eq!(extract_html_tags(&d, &g), vec!["Hành động", "Giả tưởng"]);
        assert_eq!(alt_titles_list(&d), vec!["Fu Series", "Foo"]);
        assert!(extract_html_synopsis(&d).starts_with("Một anh hùng"));
        let ld = Html::parse_document(
            r#"<script type="application/ld+json">{"@type":"Book","genre":["Action","Drama"]}</script>"#,
        );
        assert_eq!(extract_html_tags(&ld, &g), vec!["Action", "Drama"]);
    }

    #[test]
    fn chapter_numbers() {
        assert_eq!(extract_chapter_number_str("/img/ch12_001.jpg"), Some(12.0));
        assert_eq!(
            extract_chapter_number_str("Foo - Chapter 12.5 | Site"),
            Some(12.5)
        );
        assert_eq!(extract_chapter_number_str("第12話"), Some(12.0));
        assert_eq!(
            extract_chapter_number_str("/truyen/chuong-7-5.html"),
            Some(7.5)
        );
    }

    #[test]
    fn title_layer_strips_site_suffix_using_breadcrumb_and_h1() {
        let u = Url::parse("https://reader.example/series/alpha/chapter-1").unwrap();
        let html = r#"<html><head><title>Star Blade - Chapter 1 | SuperReader</title><meta property="og:title" content="Star Blade - SuperReader"></head><body><nav class="breadcrumb"><a href="/">Home</a><a href="/series/alpha">Star Blade</a></nav><h1>Star Blade</h1></body></html>"#;
        let doc = Html::parse_document(html);
        assert_eq!(extract_series_title(&doc, &u), "Star Blade");
    }

    #[test]
    fn title_cleaning_strips_single_truyen_prefix_and_keeps_long_alt_titles() {
        let u = Url::parse("https://reader.example/series/long-title").unwrap();
        let html = r#"<html><head><title>Truyện Starlight Oath Chronicle</title></head><body><h1>Truyện Starlight Oath Chronicle</h1><ul><li>Tên khác: The Condition For Repaying The Celestial Kingdom Debt Was Living Together With The Strongest Knight; 星光の誓い年代記; Starlight's Oath Chronicle.</li></ul></body></html>"#;
        let doc = Html::parse_document(html);
        assert_eq!(
            extract_series_title(&doc, &u),
            "Starlight Oath Chronicle",
            "leading Truyện prefix must be stripped from series title"
        );
        assert_eq!(
            sanitize_title_text("Truyen Starlight Oath Chronicle")[0],
            "Starlight Oath Chronicle",
            "leading ASCII Truyen prefix must be stripped from search title"
        );
        let alts = alt_titles_list(&doc);
        assert_eq!(
            alts.len(),
            3,
            "alt_titles_list must preserve long (>120 char) alt-title lines, got {alts:?}"
        );
        assert!(
            alts.iter().any(|t| t == "星光の誓い年代記"),
            "native Japanese alt title must survive long alt-title line"
        );
    }

    #[test]
    fn nav_chapters_link_is_not_treated_as_chapter_page() {
        let u = Url::parse("https://reader.example/chapters").unwrap();
        assert!(!is_viewer_or_chapter_url(&u));
        let ch =
            Url::parse("https://reader.example/chapters/2-11202000/demo-chapter-1202").unwrap();
        assert!(is_viewer_or_chapter_url(&ch));

        let series_url = Url::parse("https://reader.example/manga/2/demo-series").unwrap();
        let html_list = r#"<html><body>
            <div id="chapters">
                <a href="/chapters/2-11202000/demo-chapter-1202">Chapter 1202</a>
                <a href="/chapters/2-11201000/demo-chapter-1201">Chapter 1201</a>
                <a href="/chapters/2-11200000/demo-chapter-1200">Chapter 1200</a>
            </div>
        </body></html>"#;
        let doc_list = Html::parse_document(html_list);
        let chaps = extract_chapter_list(&doc_list, &series_url);
        assert_eq!(chaps.len(), 3, "got: {chaps:?}");

        let html = r#"<html><head>
            <meta name="description" content="Gol D. Roger, a &#34;Pirate King,&#34; speaks.&lt;br/&gt;New line here.">
        </head><body></body></html>"#;
        let doc = Html::parse_document(html);
        let syn = extract_html_synopsis(&doc);
        assert!(syn.contains("\"Pirate King,\""), "syn={syn}");
        assert!(!syn.contains("&#34;") && !syn.contains("<br"), "syn={syn}");
    }

    #[test]
    fn embedded_json_extracts_sorted_unique_chapters() {
        let base = Url::parse("https://reader.example/title/42").unwrap();
        let html = r#"<html><head><script id="__NEXT_DATA__" type="application/json">{"props":{"pageProps":{"episodes":[{"episodeNumber":3,"title":"Ep 3","url":"/title/42/ep/3"},{"episodeNumber":1,"title":"Ep 1","url":"/title/42/ep/1"},{"episodeNumber":2,"title":"Ep 2","url":"/title/42/ep/2"},{"episodeNumber":1,"title":"Ep 1 dup","url":"/title/42/ep/1"}]}}}</script></head><body></body></html>"#;
        let list = extract_chapters_from_embedded_json(html, &base, None);
        assert_eq!(list.len(), 3);
        assert_eq!(list[0].chapter_num, Some(1.0));
        assert_eq!(list[1].chapter_num, Some(2.0));
        assert_eq!(list[2].chapter_num, Some(3.0));
    }

    #[test]
    fn captured_json_and_pagination_next_url() {
        let base = Url::parse("https://reader.example/comic/9").unwrap();
        let captured = r#"[{"url":"https://reader.example/api/chapters?page=1","body":"{\"page\":1,\"totalPages\":3,\"chapters\":[{\"id\":\"101\",\"chapterNumber\":1,\"url\":\"/comic/9/ch-1\"},{\"id\":\"102\",\"chapterNumber\":2,\"url\":\"/comic/9/ch-2\"}]}"}]"#;
        let (list, seed) = extract_chapters_from_captured_json(captured, &base, None);
        assert_eq!(list.len(), 2);
        let (seed_url, seed_val) = seed.unwrap();
        let next = next_pagination_url(&seed_url, &seed_val).unwrap();
        assert!(next.contains("page=2"));
    }

    #[test]
    fn extract_html_tags_splits_comma_delimited_ld_json_genre() {
        let base = Url::parse("https://reader.example/series/demo").unwrap();
        let doc = Html::parse_document(
            r#"<html><head><script type="application/ld+json">{"@type":"Article","genre":"Comedy, Romance, School Life, Slice Of Life"}</script></head><body></body></html>"#,
        );
        assert_eq!(
            extract_html_tags(&doc, &base),
            vec!["Comedy", "Romance", "School Life", "Slice Of Life"]
        );
    }

    #[test]
    fn captured_json_reconstructs_urls_from_chapter_num_and_template() {
        let base = Url::parse("https://reader.example/comic/demo-slug").unwrap();
        let sample = Url::parse("https://reader.example/comic/demo-slug/chuong-17").unwrap();
        let captured = r#"[{"url":"https://reader.example/Comic/Services/ComicService.asmx/ChapterList?slug=demo-slug","body":"{\"data\":[{\"comic_id\":99,\"chapter_id\":31,\"chapter_name\":\"Chapter 17\",\"chapter_slug\":\"chapter-17\",\"chapter_num\":17},{\"comic_id\":99,\"chapter_id\":3,\"chapter_name\":\"Chapter 2\",\"chapter_slug\":\"chapter-2\",\"chapter_num\":2},{\"comic_id\":99,\"chapter_id\":2,\"chapter_name\":\"Chapter 1\",\"chapter_slug\":\"chapter-1\",\"chapter_num\":1},{\"comic_id\":99,\"chapter_id\":6,\"chapter_name\":\"Chapter 5.1\",\"chapter_slug\":\"chapter-5-1\",\"chapter_num\":5.1}]}"}]"#;
        let (list, _) = extract_chapters_from_captured_json(captured, &base, Some(&sample));
        assert_eq!(list.len(), 4, "got: {list:?}");
        assert_eq!(
            list[0].url,
            "https://reader.example/comic/demo-slug/chuong-1"
        );
        assert_eq!(
            list[1].url,
            "https://reader.example/comic/demo-slug/chuong-2"
        );
        assert_eq!(
            list[2].url,
            "https://reader.example/comic/demo-slug/chuong-5.1"
        );
        assert_eq!(
            list[3].url,
            "https://reader.example/comic/demo-slug/chuong-17"
        );
    }

    #[test]
    fn truncated_chapter_detection_and_ajax_endpoint_discovery() {
        let base = Url::parse("https://reader.example/comic/demo-slug").unwrap();
        let html = r##"<html><body>
            <ul id="chapter_list"><li><a href="/comic/demo-slug/chuong-7">Chapter 7</a></li></ul>
            <a class="view-more hidden" href="#">More</a>
            <script>gOpts.comicSlug = 'demo-slug'; gOpts.comicId = '28912';</script>
        </body></html>"##;
        let script = r#"function getChapterList(s){$.ajax({url:'/Comic/Services/ComicService.asmx/ChapterList',data:{'slug':s}});}"#.to_owned();
        let chaps = vec![
            FoundChapter {
                url: "https://reader.example/comic/demo-slug/chuong-1".to_owned(),
                display_name: "Chapter 1".to_owned(),
                chapter_num: Some(1.0),
            },
            FoundChapter {
                url: "https://reader.example/comic/demo-slug/chuong-7".to_owned(),
                display_name: "Chapter 7".to_owned(),
                chapter_num: Some(7.0),
            },
        ];
        assert!(chapters_look_truncated(&chaps, html));
        let ajax = discover_ajax_chapter_list_url(html, &[script], &base).expect("ajax url");
        assert_eq!(
            ajax,
            "https://reader.example/Comic/Services/ComicService.asmx/ChapterList?slug=demo-slug"
        );
    }

    #[test]
    fn next_pagination_url_supports_nested_wrappers_and_end_cursor() {
        let nested_next = serde_json::json!({
            "body": {
                "next_url": "/api/v1/series/42/episodes?offset=12&limit=12"
            }
        });
        let u1 = next_pagination_url(
            "https://reader.example/api/v1/series/42/episodes?offset=0&limit=12",
            &nested_next,
        );
        assert_eq!(
            u1.as_deref(),
            Some("https://reader.example/api/v1/series/42/episodes?offset=12&limit=12")
        );

        let nested_page_info = serde_json::json!({
            "data": {
                "pageInfo": {
                    "hasNextPage": true,
                    "endCursor": "cur_24"
                }
            }
        });
        let u2 = next_pagination_url(
            "https://reader.example/api/episodes?limit=12",
            &nested_page_info,
        );
        assert!(
            u2.as_deref().is_some_and(|u| u.contains("cursor=cur_24")),
            "got: {u2:?}"
        );

        let done_page_info = serde_json::json!({
            "data": {
                "pageInfo": {
                    "hasNextPage": false,
                    "endCursor": "cur_end"
                }
            }
        });
        assert!(
            next_pagination_url(
                "https://reader.example/api/episodes?limit=12",
                &done_page_info
            )
            .is_none()
        );
    }

    #[test]
    fn captured_json_merges_multiple_paginated_responses_from_same_endpoint() {
        let base = Url::parse("https://reader.example/series/42").expect("url");
        let p1 = serde_json::json!({
            "body": {
                "next_url": "/api/series/42/stories?page=2",
                "stories": (1..=12).map(|i| serde_json::json!({
                    "id": 1000 + i,
                    "numbering_title": format!("Episode {i}"),
                    "url": format!("/viewer/stories/{}", 1000 + i)
                })).collect::<Vec<_>>()
            }
        });
        let p2 = serde_json::json!({
            "body": {
                "next_url": "/api/series/42/stories?page=3",
                "stories": (13..=24).map(|i| serde_json::json!({
                    "id": 1000 + i,
                    "numbering_title": format!("Episode {i}"),
                    "url": format!("/viewer/stories/{}", 1000 + i)
                })).collect::<Vec<_>>()
            }
        });
        let captured = serde_json::json!([
            {
                "url": "https://reader.example/api/series/42/stories?page=1",
                "body": p1.to_string()
            },
            {
                "url": "https://reader.example/api/series/42/stories?page=2",
                "body": p2.to_string()
            }
        ])
        .to_string();

        let (list, seed) = extract_chapters_from_captured_json(&captured, &base, None);
        assert_eq!(
            list.len(),
            24,
            "expected merged 24 chapters, got {}",
            list.len()
        );
        let (seed_url, seed_val) = seed.expect("pagination seed");
        assert!(
            next_pagination_url(&seed_url, &seed_val)
                .as_deref()
                .is_some_and(|u| u.contains("page=3")),
            "expected seed to advance to page 3"
        );
    }

    #[test]
    fn series_preview_dom_with_four_chapters_merges_full_embedded_json_chapters() {
        let base = Url::parse("https://reader.example/series/alpha").expect("url");
        let mut dom_links = String::new();
        for i in 1..=4 {
            use std::fmt::Write as _;
            let _ = write!(
                dom_links,
                r#"<a href="/viewer/stories/{}">Episode {i}</a>"#,
                5000 + i
            );
        }
        let json_stories: Vec<Value> = (1..=48)
            .map(|i| {
                serde_json::json!({
                    "id": 5000 + i,
                    "numbering_title": format!("Episode {i}"),
                    "url": format!("/viewer/stories/{}", 5000 + i)
                })
            })
            .collect();
        let next_data = serde_json::json!({
            "props": {
                "pageProps": {
                    "stories": json_stories
                }
            }
        });
        let html = format!(
            r#"<html><head><script id="__NEXT_DATA__" type="application/json">{next_data}</script></head><body><h1>Alpha</h1><div class="preview">{dom_links}</div></body></html>"#
        );
        let dom_chaps = extract_chapter_list(&Html::parse_document(&html), &base);
        let json_chaps = extract_chapters_from_embedded_json(&html, &base, None);
        let merged = merge_richer_chapters(dom_chaps, json_chaps, &base);
        assert_eq!(
            merged.len(),
            48,
            "expected 48 chapters, got {}",
            merged.len()
        );
        assert_eq!(merged[0].chapter_num, Some(1.0));
        assert_eq!(merged[47].chapter_num, Some(48.0));
    }

    #[test]
    fn japanese_titled_episodes_sharing_viewer_url_shape_are_all_retained() {
        let base = Url::parse("https://reader.example/works/9901").expect("url");
        let mut links = String::new();
        for i in 1..=4 {
            use std::fmt::Write as _;
            let _ = write!(
                links,
                r#"<a href="/viewer/stories/{}">第{i}話 序章</a>"#,
                20000 + i
            );
        }
        let jp_titles = [
            "夏祭りの夜",
            "放課後の約束",
            "雨上がりの帰り道",
            "秘密のノート",
            "学園祭の準備",
            "屋上の風",
            "夕焼けの駅",
            "冬の朝",
            "新しい季節",
            "卒業写真",
        ];
        for (idx, title) in jp_titles.iter().enumerate() {
            use std::fmt::Write as _;
            let _ = write!(
                links,
                r#"<a href="/viewer/stories/{}">{title}</a>"#,
                20010 + idx
            );
        }
        let html = format!(
            r#"<html><body><h1>Demo Work</h1><section class="episodes">{links}</section></body></html>"#
        );
        let chaps = extract_chapter_list(&Html::parse_document(&html), &base);
        assert_eq!(
            chaps.len(),
            14,
            "expected all 14 episodes (4 numbered + 10 titled), got {}: {chaps:?}",
            chaps.len()
        );
        assert!(
            chaps.iter().any(|c| c.display_name == "夏祭りの夜"),
            "titled Japanese episode must preserve its title"
        );
    }

    #[test]
    fn json_stories_without_numbers_or_explicit_urls_use_sample_template_and_order() {
        let base = Url::parse("https://reader.example/works/9901").expect("url");
        let sample = Url::parse("https://reader.example/viewer/stories/20001").expect("url");
        let stories: Vec<Value> = (0..12)
            .map(|i| {
                serde_json::json!({
                    "id": 20001 + i,
                    "title": format!("エピソード標題{}", char::from_u32(0x3042 + i).unwrap_or('あ'))
                })
            })
            .collect();
        let captured = serde_json::json!([{
            "url": "https://reader.example/api/works/9901/stories",
            "body": serde_json::json!({ "stories": stories }).to_string()
        }])
        .to_string();
        let (list, _) = extract_chapters_from_captured_json(&captured, &base, Some(&sample));
        assert_eq!(
            list.len(),
            12,
            "expected 12 titled JSON stories, got {list:?}"
        );
        assert_eq!(list[0].url, "https://reader.example/viewer/stories/20001");
        assert_eq!(list[11].url, "https://reader.example/viewer/stories/20012");
    }

    #[test]
    fn japanese_alt_chapter_numerals_parse_cleanly() {
        assert_eq!(extract_chapter_number_str("その3 放課後"), Some(3.0));
        assert_eq!(extract_chapter_number_str("其の十二 決戦"), Some(12.0));
        assert_eq!(extract_chapter_number_str("③ 帰り道"), Some(3.0));
        assert_eq!(extract_chapter_number_str("#14 Bonus"), Some(14.0));
    }

    #[test]
    fn embedded_json_ignores_recommended_series_and_sibling_urls() {
        let base = Url::parse("https://reader.example/title/8ab0-alpha-story").expect("url");
        let payload = serde_json::json!({
            "page": "manga",
            "queries": {
                "[\"manga\",\"detail\",\"8ab0\"]": {
                    "id": 100,
                    "title": "Alpha Story",
                    "latestChapter": 50,
                    "poster": {
                        "large": "/images/covers/09/9a/alpha-cover.jpg"
                    }
                },
                "[\"manga\",\"recommended\",\"8ab0\",1]": {
                    "items": [
                        { "id": 201, "title": "Other One", "url": "/title/bb11-other-one", "latestChapter": 12 },
                        { "id": 202, "title": "Other Two", "url": "/title/cc22-other-two", "latestChapter": 8 },
                        { "id": 203, "title": "Other Three", "url": "/title/dd33-other-three", "latestChapter": 19 }
                    ]
                }
            }
        });
        let html = format!(
            r#"<html><head><meta property="og:image" content="/assets/uploads/site-badge.png"><script type="application/json" id="initial-data">{payload}</script></head><body><h1>Alpha Story</h1></body></html>"#
        );
        let chaps = extract_chapters_from_embedded_json(&html, &base, None);
        assert!(
            chaps.is_empty(),
            "recommended sibling series must never be extracted as chapters, got {chaps:?}"
        );
        let covers = extract_cover_candidates(&Html::parse_document(&html), &base);
        assert_eq!(
            covers.first().map(String::as_str),
            Some("https://reader.example/images/covers/09/9a/alpha-cover.jpg"),
            "embedded json series poster must outrank generic site logo og:image"
        );
    }

    #[test]
    fn detect_dom_chapter_pagination_finds_pages_from_nav_and_item_counter() {
        let html = r#"<html><body>
            <section class="chapters">
                <div class="foot">
                    <span>Showing 1 to 20 of 50 items</span>
                    <nav class="npager" aria-label="Pagination">
                        <button aria-current="page">1</button>
                        <button>2</button>
                        <button>3</button>
                    </nav>
                </div>
            </section>
        </body></html>"#;
        assert_eq!(detect_dom_chapter_pagination(html), Some((3, Some(50))));
        assert!(
            !html_has_chapter_load_more(html),
            "paginated chapter list must not be flagged as load-more"
        );
    }

    #[test]
    fn pick_richer_series_dom_preserves_initial_chapters_when_post_expand_collapses() {
        let initial = r#"<html><body>
            <button class="covers-btn">View all covers (4)</button>
            <ul class="chapters">
                <li><a href="/title/alpha/1001-chapter-1">Ch.1</a></li>
                <li><a href="/title/alpha/1002-chapter-2">Ch.2</a></li>
                <li><a href="/title/alpha/1003-chapter-3">Ch.3</a></li>
            </ul>
            <nav aria-label="Pagination"><button>1</button><button>2</button></nav>
        </body></html>"#;
        let collapsed =
            r#"<html><body><div class="covers-gallery"><img src="/c1.jpg"></div></body></html>"#;
        assert!(!html_has_chapter_load_more(initial));
        let chosen = crate::url_manga::pick_richer_series_dom(
            initial.to_owned(),
            collapsed.to_owned(),
            "https://reader.example/title/alpha",
        );
        assert!(
            chosen.contains("1003-chapter-3"),
            "richer initial DOM must win when post-expand DOM collapses"
        );
    }

    #[test]
    fn series_url_does_not_jump_to_recommended_work_link() {
        let base = Url::parse("https://comic.example.jp/works/10410").unwrap();
        let html = r#"<html><body>
            <main>
                <h1>Target Series Title</h1>
                <section class="episodes">
                    <a href="/viewer/stories/50001">Episode 1</a>
                    <a href="/viewer/stories/50002">Episode 2</a>
                </section>
                <aside class="related-works">
                    <div class="work-card"><a href="/works/99999">Recommended Other Work</a></div>
                </aside>
            </main>
        </body></html>"#;
        let doc = Html::parse_document(html);
        assert!(is_likely_series_page_url(&base));
        assert_eq!(extract_parent_series_url(&doc, &base), None);
    }

    #[test]
    fn captured_json_prefers_matching_series_id_over_recommended_or_other_work() {
        let base = Url::parse("https://comic.example.jp/works/10410").unwrap();
        let rec_items: Vec<serde_json::Value> = (1..=20)
            .map(|i| {
                serde_json::json!({
                    "id": 90000 + i,
                    "title": format!("Episode {i}"),
                    "url": format!("/viewer/stories/{}", 90000 + i)
                })
            })
            .collect();
        let other_work_items: Vec<serde_json::Value> = (1..=15)
            .map(|i| {
                serde_json::json!({
                    "id": 80000 + i,
                    "title": format!("Episode {i}"),
                    "url": format!("/viewer/stories/{}", 80000 + i)
                })
            })
            .collect();
        let target_items: Vec<serde_json::Value> = (1..=4)
            .map(|i| {
                serde_json::json!({
                    "id": 50000 + i,
                    "title": format!("Episode {i}"),
                    "url": format!("/viewer/stories/{}", 50000 + i)
                })
            })
            .collect();
        let captured = serde_json::json!([
            {
                "url": "https://comic.example.jp/api/v1/recommendations/stories",
                "body": serde_json::json!({ "stories": rec_items }).to_string()
            },
            {
                "url": "https://comic.example.jp/api/v1/works/99999/stories",
                "body": serde_json::json!({ "stories": other_work_items }).to_string()
            },
            {
                "url": "https://comic.example.jp/api/v1/works/10410/stories",
                "body": serde_json::json!({ "stories": target_items }).to_string()
            }
        ])
        .to_string();
        let (chaps, _) = extract_chapters_from_captured_json(&captured, &base, None);
        assert_eq!(chaps.len(), 4);
        assert!(chaps.iter().all(|c| c.url.contains("/viewer/stories/5000")));
    }

    #[test]
    fn captured_json_unwraps_nested_episodes_and_rejects_recommended_and_magazine_works() {
        let base = Url::parse("https://comic.example.jp/works/10410").unwrap();
        let current_chap = Url::parse("https://comic.example.jp/viewer/stories/259001").unwrap();
        let magazine_works: Vec<serde_json::Value> = (0..25)
            .map(|i| {
                serde_json::json!({
                    "id": 10970 + i,
                    "title": format!("Other Series {i}"),
                    "author": "Author Name",
                    "like_count": 1200 + i,
                    "is_new_work": false,
                    "last_story_read_start_at": 1_787_281_200_000_i64
                })
            })
            .collect();
        let rec_works: Vec<serde_json::Value> = (0..10)
            .map(|i| {
                serde_json::json!({
                    "id": 20400 + i,
                    "title": format!("Recommended Series {i}"),
                    "author": "Other Author",
                    "like_count": 5000 + i,
                    "last_story_read_start_at": 1_787_281_200_000_i64
                })
            })
            .collect();
        let episodes = serde_json::json!([
            {
                "state": "readable",
                "episode": {
                    "id": 259_001,
                    "numbering_title": "第49話",
                    "sub_title": "",
                    "viewer_path": "/viewer/stories/259001",
                    "state": "readable"
                }
            },
            {
                "state": "readable",
                "episode": {
                    "id": 255_015,
                    "numbering_title": "第48話",
                    "sub_title": "",
                    "viewer_path": "/viewer/stories/255015",
                    "state": "readable"
                }
            },
            {
                "state": "not_publishing",
                "message": "第20話〜第47話 掲載期間が終了しました"
            },
            {
                "state": "readable",
                "episode": {
                    "id": 197_876,
                    "numbering_title": "第19話",
                    "sub_title": "",
                    "viewer_path": "/viewer/stories/197876",
                    "state": "readable"
                }
            },
            {
                "state": "readable",
                "episode": {
                    "id": 168_952,
                    "numbering_title": "第1話",
                    "sub_title": "",
                    "viewer_path": "/viewer/stories/168952",
                    "state": "readable"
                }
            }
        ]);
        let captured = serde_json::json!([
            {
                "url": "https://comic.example.jp/api/app/magazines/v2/77/works",
                "body": serde_json::json!({ "data": { "works": magazine_works, "next_url": "/api/app/magazines/v2/77/works?page=2" } }).to_string()
            },
            {
                "url": "https://comic.example.jp/api/app/works/10410/recommended_works",
                "body": serde_json::json!({ "data": { "recommended_works": rec_works } }).to_string()
            },
            {
                "url": "https://comic.example.jp/api/app/works/10410/episodes/v2?order=desc",
                "body": serde_json::json!({ "data": { "episodes": episodes } }).to_string()
            }
        ])
        .to_string();
        let (chaps, _) = extract_chapters_from_captured_json(&captured, &base, Some(&current_chap));
        assert_eq!(chaps.len(), 4);
        assert!(
            chaps
                .iter()
                .any(|c| c.url.ends_with("/viewer/stories/259001"))
        );
        assert!(
            chaps
                .iter()
                .any(|c| c.url.ends_with("/viewer/stories/168952"))
        );
        assert!(chaps.iter().all(|c| !c.url.contains("1097")));
        assert!(chaps.iter().all(|c| !c.url.contains("2040")));
    }

    #[test]
    fn parent_series_url_prefers_embedded_work_id_and_og_image_over_promo_links() {
        let base = Url::parse("https://comic.example.jp/viewer/stories/259001").unwrap();
        let html = r#"<html><head>
            <meta property="og:image" content="https://comic.example.jp/ogimage/works/10410?t=1">
        </head><body>
            <header><a href="/works/9999">Featured Promo</a></header>
            <div class="work-card"><a href="/works/8888">Recommended Work</a></div>
            <script id="__NEXT_DATA__" type="application/json">{"props":{"pageProps":{"id":"259001","workId":"10410"}}}</script>
        </body></html>"#;
        let doc = Html::parse_document(html);
        assert_eq!(
            extract_parent_series_url(&doc, &base).as_deref(),
            Some("https://comic.example.jp/works/10410")
        );
    }

    #[tokio::test]
    async fn fetch_series_info_returns_first_cover_link_without_downloading_cover() {
        use std::sync::Arc;
        use std::sync::atomic::{AtomicUsize, Ordering};
        use tokio::io::{AsyncReadExt, AsyncWriteExt};
        use tokio::net::TcpListener;

        let listener = TcpListener::bind("127.0.0.1:0").await.expect("bind");
        let addr = listener.local_addr().expect("addr");
        let cover_hits = Arc::new(AtomicUsize::new(0));
        let cover_hits_clone = Arc::clone(&cover_hits);
        let base_url = format!("http://{addr}");
        let base_for_srv = base_url.clone();
        let srv = tokio::spawn(async move {
            while let Ok((mut stream, _)) = listener.accept().await {
                let cover_hits_inner = Arc::clone(&cover_hits_clone);
                let b = base_for_srv.clone();
                tokio::spawn(async move {
                    let mut buf = vec![0_u8; 4096];
                    let n = stream.read(&mut buf).await.unwrap_or(0);
                    let req = String::from_utf8_lossy(&buf[..n]);
                    let path = req
                        .lines()
                        .next()
                        .and_then(|l| l.split_whitespace().nth(1))
                        .unwrap_or("/");
                    if path.starts_with("/cover") {
                        cover_hits_inner.fetch_add(1, Ordering::SeqCst);
                        let resp = "HTTP/1.1 200 OK\r\nContent-Type: image/jpeg\r\nContent-Length: 4\r\nConnection: close\r\n\r\nfake";
                        let _ = stream.write_all(resp.as_bytes()).await;
                    } else {
                        let html = format!(
                            r#"<!doctype html><html><head>
                            <title>Orbit Knight</title>
                            <meta property="og:title" content="Orbit Knight">
                            <meta property="og:image" content="{b}/cover-first.jpg">
                            <meta name="twitter:image" content="{b}/cover-second.jpg">
                            </head><body>
                            <h1>Orbit Knight</h1>
                            <div class="chapters">
                              <a href="/manga/orbit-knight/chapter-1">Chapter 1</a>
                              <a href="/manga/orbit-knight/chapter-2">Chapter 2</a>
                              <a href="/manga/orbit-knight/chapter-3">Chapter 3</a>
                            </div>
                            </body></html>"#
                        );
                        let resp = format!(
                            "HTTP/1.1 200 OK\r\nContent-Type: text/html; charset=utf-8\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{html}",
                            html.len()
                        );
                        let _ = stream.write_all(resp.as_bytes()).await;
                    }
                });
            }
        });

        let client = Client::new();
        let series_url = format!("{base_url}/manga/orbit-knight");
        let info = fetch_series_info_with_runtime(
            &client,
            &series_url,
            &crate::url_manga::NoopWebViewBridge,
            &CancellationToken::new(),
            true,
            None,
        )
        .await
        .expect("series parse succeeds");
        srv.abort();

        assert_eq!(info.series_title, "Orbit Knight", "returns title");
        assert_eq!(info.found_chapters.len(), 3, "returns all chapters");
        assert!(
            info.cover_data.is_none(),
            "URL parsing must never download cover bytes"
        );
        assert_eq!(
            info.cover_image_url.as_deref(),
            Some(format!("{base_url}/cover-first.jpg").as_str()),
            "first extract_cover_candidates result is the only URL image"
        );
        assert_eq!(
            cover_hits.load(Ordering::SeqCst),
            0,
            "cover URL must never be requested during URL parsing"
        );
    }
}
