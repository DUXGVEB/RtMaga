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
    get_learned_meta_strategy, is_reset_error_text, record_meta_strategy,
};
use crate::url_manga::{
    CHAPTER_LABELS, FETCH_JSON_IN_WEBVIEW, MIN_PAGE_COUNT, NEXT_LABELS, PAGE_LABELS, PREV_LABELS,
    UA, UrlMangaError, WebViewBridge, check_access_block, detect_image_extension,
    extract_layer_html, extract_layer_linked, extract_layer_raw, fetch_bytes, fetch_html,
    fetch_html_with_url, fetch_web_preview_with_ua, file_stem_prefix, is_junk_url,
    is_promo_card_size, is_protected_canvas_html, resolve_relative_url, select_image_groups,
    strip_tracking_query, validate_url,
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
            || s.contains("ตอนที่")
            || (s.starts_with('m') && s.len() >= 4 && s[1..].chars().all(|c| c.is_ascii_digit()))
            || (s.starts_with("ch")
                && s.contains('-')
                && s[2..].chars().next().is_some_and(|c| c.is_ascii_digit()))
    }) {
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

pub fn match_chapter_number(s: &str) -> Option<(usize, usize, f64)> {
    let norm = normalize_fullwidth_digits(s);
    let (a, b) = chapter_number_regex();
    let g = a.captures(&norm).or_else(|| b.captures(&norm))?.get(1)?;
    let val_str = g.as_str().replace([',', '_', '-'], ".");
    let val: f64 = val_str.parse().ok()?;
    if val > 50_000.0 {
        return None;
    }
    if norm.len() == s.len() {
        Some((g.start(), g.end(), val))
    } else {
        Some((0, 0, val))
    }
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

pub fn extract_cover_candidates(d: &Html, base_url_obj: &Url) -> Vec<String> {
    let sel = Selector::parse(r#"meta[property="og:image"], meta[property="og:image:secure_url"], meta[name="twitter:image"], meta[name="twitter:image:src"], meta[itemprop="image"], link[rel="image_src"]"#).unwrap();
    let mut out: Vec<String> = d
        .select(&sel)
        .filter_map(|e| {
            resolve_relative_url(
                base_url_obj,
                e.value().attr("content").or(e.value().attr("href"))?,
            )
        })
        .filter(|u| !is_junk_url(u, true))
        .collect();
    let img_sel = Selector::parse(
        r#"img[class*="cover" i], img[id*="cover" i], img[class*="poster" i], img[class*="thumb" i], img[itemprop="image"]"#,
    )
    .unwrap();
    for e in d.select(&img_sel) {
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
    let any_img = Selector::parse("img").unwrap();
    for e in d.select(&any_img) {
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
        )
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

fn derive_parent_series_url(base_url_obj: &Url) -> Option<String> {
    let raw_segs: Vec<&str> = base_url_obj
        .path()
        .split('/')
        .filter(|s| !s.is_empty())
        .collect();
    if raw_segs.len() < 2 {
        return None;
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

#[expect(
    clippy::too_many_lines,
    reason = "layered series URL inference across breadcrumbs, headings, prefixes, and viewer links"
)]
pub fn extract_parent_series_url(d: &Html, base_url_obj: &Url) -> Option<String> {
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
    let a_sel = Selector::parse("a[href]").unwrap();
    if let Some((ref qk, ref qv)) = series_q_id {
        for e in d.select(&a_sel) {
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
    let br = Selector::parse(
        r#"[class*="breadcrumb" i] a[href], [id*="breadcrumb" i] a[href], nav[aria-label*="breadcrumb" i] a[href]"#,
    )
    .unwrap();
    if let Some(found) = d
        .select(&br)
        .filter_map(|e| resolve_relative_url(base_url_obj, e.value().attr("href")?))
        .filter(|u| ok(u))
        .last()
    {
        return Some(found);
    }

    let re = Regex::new(r#""(?:item|@id)"\s*:\s*"(https?:[^"]+)""#).unwrap();
    let ld = Selector::parse(r#"script[type="application/ld+json"]"#).unwrap();
    if let Some(found) = d
        .select(&ld)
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

    let head_sel = Selector::parse(
        r#"h1 a[href], h2 a[href], [class*="chapter-title" i] a[href], [class*="series" i] a[href], [class*="manga-title" i] a[href], [class*="work" i] a[href]"#,
    )
    .unwrap();
    if let Some(found) = d
        .select(&head_sel)
        .filter(|e| !is_chrome_ancestor(*e))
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
    let mut chrome_series_match: Option<String> = None;
    for e in d.select(&a_sel) {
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
            if looks_series {
                if !in_chrome && series_pattern_match.is_none() {
                    series_pattern_match = Some(u_str);
                } else if in_chrome && chrome_series_match.is_none() {
                    chrome_series_match = Some(u_str);
                }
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
    if let Some(found) = chrome_series_match {
        return Some(found);
    }
    let work_re = Regex::new(r#"/works/(\d+)"#).unwrap();
    if is_viewer_or_chapter_url(base_url_obj)
        && let Some(og_img) = extract_cover_candidates(d, base_url_obj).first()
        && let Some(cap) = work_re.captures(og_img)
        && let Some(u) = resolve_relative_url(base_url_obj, &format!("/works/{}", &cap[1]))
        && ok(&u)
    {
        return Some(u);
    }
    None
}

pub fn extract_page_metadata(h: &str, base_url_obj: &Url) -> Meta {
    let mut m = extract_nav_metadata(h, base_url_obj);
    let d = Html::parse_document(h);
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
    let chap = chapter_number_from_doc(&d).or_else(|| {
        extract_chapter_number_str(&percent_decode_str(base_url_obj.path()).decode_utf8_lossy())
    });
    let o = chapter_from_option(&d, base_url_obj);
    let nav_element =
        |next_candidate: bool| match select_nav_href(&d, base_url_obj, next_candidate, chap) {
            Some((s, u)) if s >= 5 => Some(u),
            y => extract_option_chapters(&o, chap, next_candidate).or(y.map(|x| x.1)),
        };
    Meta {
        series_title: series_title(&d),
        chap,
        prev_link: nav_element(false),
        next_link: nav_element(true),
        cover_data: extract_cover_candidates(&d, base_url_obj),
        parent_series_url: extract_parent_series_url(&d, base_url_obj),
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

pub async fn download_cover_image(
    c: &Client,
    u: &str,
    rf: &str,
    preview_pages: &[String],
    cancel: &CancellationToken,
) -> Option<(Vec<u8>, &'static str)> {
    let p = Url::parse(u).ok()?;
    if preview_pages
        .iter()
        .any(|t| Url::parse(t).is_ok_and(|x| x.path() == p.path()))
    {
        return None;
    }
    let b = fetch_bytes(c, u, rf, cancel).await?;
    let e = detect_image_extension(&b)?;
    imagesize::blob_size(&b)
        .map_or(true, |s| s.width >= 100 && s.height >= 100)
        .then_some((b, e))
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
        Regex::new(r"(?i)^(?:đọc truyện tranh|đọc truyện|doc truyen tranh|doc truyen|truyện tranh|อ่านมังงะ\s*เรื่อง|อ่านมังงะ|อ่านการ์ตูน|read)\s+").unwrap()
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
    let sel = Selector::parse(
        r#"[class*="breadcrumb" i] a, [id*="breadcrumb" i] a, nav[aria-label*="breadcrumb" i] a"#,
    )
    .unwrap();
    d.select(&sel)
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
    let mut raw_tags = Vec::new();
    let ld_sel = Selector::parse(r#"script[type="application/ld+json"]"#).unwrap();
    for el in d.select(&ld_sel) {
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
    let meta_sel =
        Selector::parse(r#"meta[name="keywords" i], meta[property="article:tag" i]"#).unwrap();
    for el in d.select(&meta_sel) {
        if let Some(content) = el.value().attr("content") {
            raw_tags.extend(content.split([',', '、', ';']).map(str::to_owned));
        }
    }
    let tag_sel = Selector::parse(
        r#"a[rel~="tag" i], [class*="genre" i] a, [id*="genre" i] a, [class*="tag" i] a, [id*="tag" i] a, [class*="category" i] a, [id*="category" i] a, a[class*="genre" i], a[class*="tag" i], a[class*="category" i]"#,
    )
    .unwrap();
    for el in d.select(&tag_sel) {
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
        "thể loại",
        "ยกเลิกการตอบ",
        "อ่านตอนล่าสุด",
    ]
    .iter()
    .any(|w| low == *w || (low.starts_with(w) && extract_chapter_number_str(&low).is_none()))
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

#[expect(
    clippy::too_many_lines,
    reason = "extracts and deduplicates chapter links while filtering sibling series cards and prioritizing real labels"
)]
pub fn extract_chapter_list_preferred(
    d: &Html,
    base_url_obj: &Url,
    preferred_chap: Option<&Url>,
) -> Vec<FoundChapter> {
    let series_shape = (!is_viewer_or_chapter_url(base_url_obj))
        .then(|| chapter_url_signature(base_url_obj, Some(1.0)));
    let preferred_shape = preferred_chap.map(|u| chapter_url_signature(u, Some(1.0)));
    let sel =
        Selector::parse("a[href], a[data-href], a[data-hreflink], a[data-url], [data-chapter-url]")
            .unwrap();
    let mut groups: BTreeMap<String, Vec<(bool, FoundChapter)>> = BTreeMap::new();
    let mut unnumbered: BTreeMap<String, Vec<(bool, String, String)>> = BTreeMap::new();
    for e in d.select(&sel) {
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
            if looks_special && !text.is_empty() {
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
        if is_viewer_or_chapter_url(&u)
            && chap_num_in_path.is_none()
            && (n - 1.0).abs() < f64::EPSILON
        {
            continue;
        }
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
                let assigned = if ["预告", "預告", "序章", "序幕", "prologue"]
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

pub async fn walk_chapter_links(
    c: &Client,
    start_url: &Url,
    start_html: &str,
    cancel: &CancellationToken,
) -> Vec<FoundChapter> {
    let mut visited = HashSet::new();
    visited.insert(start_url.as_str().trim_end_matches('/').to_owned());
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
    let mut backward = Vec::new();
    let mut cur_url = start_meta.prev_link;
    let mut hops = 0_usize;
    while let Some(u_str) = cur_url.take() {
        if cancel.is_cancelled()
            || hops >= 250
            || started.elapsed() > std::time::Duration::from_secs(20)
        {
            break;
        }
        let norm = u_str.trim_end_matches('/').to_owned();
        if !visited.insert(norm) {
            break;
        }
        hops += 1;
        let Ok(u) = Url::parse(&u_str) else { break };
        let Ok(h) = fetch_html(c, u.as_str(), start_url.as_str(), cancel).await else {
            break;
        };
        let mut m = extract_nav_metadata(&h, &u);
        if m.prev_link.is_none() {
            m.prev_link = extract_neighbor_chapters(c, &u, false, cancel).await;
        }
        backward.push(FoundChapter {
            url: u_str,
            display_name: m
                .chap
                .map_or_else(|| m.series_title.clone(), |n| format!("Chapter {n}")),
            chapter_num: m.chap,
        });
        cur_url = m.prev_link;
    }
    backward.reverse();

    let mut forward = Vec::new();
    let mut cur_url = start_meta.next_link;
    let mut hops = 0_usize;
    while let Some(u_str) = cur_url.take() {
        if cancel.is_cancelled()
            || hops >= 250
            || started.elapsed() > std::time::Duration::from_secs(20)
        {
            break;
        }
        let norm = u_str.trim_end_matches('/').to_owned();
        if !visited.insert(norm) {
            break;
        }
        hops += 1;
        let Ok(u) = Url::parse(&u_str) else { break };
        let Ok(h) = fetch_html(c, u.as_str(), start_url.as_str(), cancel).await else {
            break;
        };
        let mut m = extract_nav_metadata(&h, &u);
        if m.next_link.is_none() {
            m.next_link = extract_neighbor_chapters(c, &u, true, cancel).await;
        }
        forward.push(FoundChapter {
            url: u_str,
            display_name: m
                .chap
                .map_or_else(|| m.series_title.clone(), |n| format!("Chapter {n}")),
            chapter_num: m.chap,
        });
        cur_url = m.next_link;
    }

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
        let mut ok = true;
        let mut sampled_dims: Vec<(usize, usize)> = Vec::new();
        for u in [&g[0], &g[g.len() / 2]] {
            if cancel.is_cancelled() {
                return None;
            }
            let page = match fetch_bytes(c, u, rf, cancel).await {
                Some(b) if detect_image_extension(&b).is_some() => imagesize::blob_size(&b)
                    .is_ok_and(|s| {
                        if s.width >= 300 && s.height >= 300 {
                            sampled_dims.push((s.width, s.height));
                            true
                        } else {
                            false
                        }
                    }),
                _ => false,
            };
            if !page {
                ok = false;
                break;
            }
        }
        if ok
            && !sampled_dims.is_empty()
            && sampled_dims.iter().all(|&(w, h)| is_promo_card_size(w, h))
        {
            ok = false;
        }
        if ok {
            return Some(g);
        }
    }
    None
}

fn is_chapter_key_hint(key: &str) -> bool {
    let low = key.to_ascii_lowercase();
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
    "viewerUrl",
    "viewer_url",
    "episodeUrl",
    "episode_url",
    "chapterUrl",
    "chapter_url",
    "readUrl",
    "read_url",
    "path",
    "uri",
];

const JSON_CHAPTER_FALLBACK_REF_KEYS: &[&str] = &[
    "chapter_slug",
    "chapterSlug",
    "slug",
    "episodeId",
    "episode_id",
    "chapterId",
    "chapter_id",
    "storyId",
    "story_id",
    "cid",
    "id",
];

const JSON_CHAPTER_TITLE_KEYS: &[&str] = &[
    "title",
    "name",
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
];

const JSON_CHAPTER_NUM_KEYS: &[&str] = &[
    "chapterNumber",
    "chapter_number",
    "chapterNum",
    "chapter_num",
    "episodeNumber",
    "episode_number",
    "episodeNum",
    "episode_num",
    "number",
    "chapter",
    "chap",
    "episode",
    "ep",
    "seq",
    "order",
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

fn parse_chapter_array_from_json(
    arr: &[Value],
    parent_key: &str,
    base: &Url,
    current_chap: Option<&Url>,
) -> Option<(usize, Vec<FoundChapter>)> {
    if arr.is_empty() || arr.len() > 5000 {
        return None;
    }
    let mut out = Vec::new();
    let parent_hint = is_chapter_key_hint(parent_key);
    let mut key_hint_hits = 0_usize;
    for item in arr {
        let Some(obj) = item.as_object() else {
            continue;
        };
        let obj_has_hint = obj.keys().any(|k| is_chapter_key_hint(k));
        if obj_has_hint {
            key_hint_hits += 1;
        }
        let title = extract_json_str(obj, JSON_CHAPTER_TITLE_KEYS).unwrap_or_default();
        let explicit_num = extract_json_f64(obj, JSON_CHAPTER_NUM_KEYS)
            .or_else(|| extract_chapter_number_str(&title));
        let explicit_ref = extract_json_str(obj, JSON_CHAPTER_EXPLICIT_URL_KEYS);
        let resolved = if let Some(ref raw_ref) = explicit_ref {
            synthesize_chapter_url_from_id(base, current_chap, raw_ref)
        } else if let Some(n) = explicit_num {
            let num_token = format_chapter_num_token(n);
            let num_in_template = current_chap
                .and_then(|u| u.path().split('/').rfind(|s| !s.is_empty()))
                .and_then(match_chapter_number)
                .is_some();
            if num_in_template {
                synthesize_chapter_url_from_id(base, current_chap, &num_token)
            } else {
                extract_json_str(obj, JSON_CHAPTER_FALLBACK_REF_KEYS)
                    .and_then(|r| synthesize_chapter_url_from_id(base, current_chap, &r))
                    .or_else(|| synthesize_chapter_url_from_id(base, current_chap, &num_token))
            }
        } else {
            extract_json_str(obj, JSON_CHAPTER_FALLBACK_REF_KEYS)
                .and_then(|r| synthesize_chapter_url_from_id(base, current_chap, &r))
        };
        let Some(resolved) = resolved else {
            continue;
        };
        let num = explicit_num.or_else(|| extract_chapter_number_str(&resolved));
        let Some(n) = num else {
            continue;
        };
        if !(parent_hint
            || obj_has_hint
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
    static STATE_RE: OnceLock<Regex> = OnceLock::new();
    let state_re = STATE_RE.get_or_init(|| {
        Regex::new(
            r#"(?:window\.[A-Za-z0-9_$]*STATE[A-Za-z0-9_$]*|window\.__NUXT__|window\.__APOLLO_STATE__|__INITIAL_DATA__|__PRELOADED_STATE__|data\s*:\s*)\s*=?"#,
        )
        .unwrap()
    });
    let doc = Html::parse_document(html);
    let mut best: Option<(usize, Vec<FoundChapter>)> = None;
    let json_sel = Selector::parse(
        r#"script[type="application/json" i], script#__NEXT_DATA__, script#__NUXT_DATA__, script[data-sveltekit-fetched]"#,
    )
    .unwrap();
    for el in doc.select(&json_sel) {
        let raw = el.text().collect::<String>();
        let trimmed = raw.trim();
        if trimmed.len() < 16 {
            continue;
        }
        if let Ok(val) = serde_json::from_str::<Value>(trimmed) {
            walk_json_for_chapters(&val, "root", 0, base, current_chap, &mut best);
        }
    }
    let script_sel = Selector::parse("script:not([src])").unwrap();
    for el in doc.select(&script_sel) {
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

fn next_pagination_url(api_url: &str, val: &Value) -> Option<String> {
    let parsed_api = Url::parse(api_url).ok()?;
    let obj = val.as_object()?;
    for key in [
        "next",
        "nextUrl",
        "next_url",
        "nextPageUrl",
        "next_page_url",
    ] {
        if let Some(next_str) = obj.get(key).and_then(Value::as_str).map(str::trim)
            && !next_str.is_empty()
            && let Some(joined) = resolve_relative_url(&parsed_api, next_str)
            && joined != api_url
        {
            return Some(joined);
        }
    }
    for key in ["nextCursor", "next_cursor", "cursor", "after"] {
        if let Some(cur) = obj.get(key).and_then(Value::as_str).map(str::trim)
            && !cur.is_empty()
        {
            let mut next_u = parsed_api.clone();
            let pairs: Vec<(String, String)> = next_u
                .query_pairs()
                .filter(|(k, _)| k != "cursor" && k != "after")
                .map(|(k, v)| (k.into_owned(), v.into_owned()))
                .collect();
            let mut ser = url::form_urlencoded::Serializer::new(String::new());
            for (k, v) in pairs {
                ser.append_pair(&k, &v);
            }
            ser.append_pair("cursor", cur);
            next_u.set_query(Some(&ser.finish()));
            if next_u.as_str() != api_url {
                return Some(next_u.to_string());
            }
        }
    }
    let has_more = obj
        .get("hasMore")
        .or_else(|| obj.get("has_more"))
        .or_else(|| obj.get("hasNext"))
        .or_else(|| obj.get("has_next"))
        .and_then(Value::as_bool);
    let page_num = obj
        .get("page")
        .or_else(|| obj.get("currentPage"))
        .or_else(|| obj.get("current_page"))
        .and_then(Value::as_u64);
    let total_pages = obj
        .get("totalPages")
        .or_else(|| obj.get("total_pages"))
        .or_else(|| obj.get("lastPage"))
        .and_then(Value::as_u64);
    if let Some(p) = page_num
        && (has_more == Some(true) || total_pages.is_some_and(|tp| p < tp))
    {
        let mut next_u = parsed_api;
        let pairs: Vec<(String, String)> = next_u
            .query_pairs()
            .filter(|(k, _)| k != "page")
            .map(|(k, v)| (k.into_owned(), v.into_owned()))
            .collect();
        let mut ser = url::form_urlencoded::Serializer::new(String::new());
        for (k, v) in pairs {
            ser.append_pair(&k, &v);
        }
        ser.append_pair("page", &(p + 1).to_string());
        next_u.set_query(Some(&ser.finish()));
        return Some(next_u.to_string());
    }
    if let (Some(off), Some(lim), Some(best_score)) = (
        obj.get("offset").and_then(Value::as_u64),
        obj.get("limit").and_then(Value::as_u64),
        obj.get("total").and_then(Value::as_u64),
    ) && lim > 0
        && off + lim < best_score
    {
        let mut next_u = parsed_api;
        let pairs: Vec<(String, String)> = next_u
            .query_pairs()
            .filter(|(k, _)| k != "offset")
            .map(|(k, v)| (k.into_owned(), v.into_owned()))
            .collect();
        let mut ser = url::form_urlencoded::Serializer::new(String::new());
        for (k, v) in pairs {
            ser.append_pair(&k, &v);
        }
        ser.append_pair("offset", &(off + lim).to_string());
        next_u.set_query(Some(&ser.finish()));
        return Some(next_u.to_string());
    }
    None
}

pub fn extract_chapters_from_captured_json(
    captured_json: &str,
    base: &Url,
    current_chap: Option<&Url>,
) -> (Vec<FoundChapter>, Option<(String, Value)>) {
    let Ok(entries) = serde_json::from_str::<Vec<Value>>(captured_json) else {
        return (Vec::new(), None);
    };
    let mut best: Option<(usize, Vec<FoundChapter>, String, Value)> = None;
    for entry in entries {
        let Some(body) = entry.get("body").and_then(Value::as_str) else {
            continue;
        };
        let req_url = entry
            .get("url")
            .and_then(Value::as_str)
            .unwrap_or_default()
            .to_owned();
        let Ok(val) = serde_json::from_str::<Value>(body) else {
            continue;
        };
        let mut cand: Option<(usize, Vec<FoundChapter>)> = None;
        walk_json_for_chapters(&val, "api", 0, base, current_chap, &mut cand);
        if let Some((score, list)) = cand
            && best.as_ref().is_none_or(|(s, _, _, _)| score > *s)
        {
            best = Some((score, list, req_url, val));
        }
    }
    match best {
        Some((_, list, url_str, val)) => (list, Some((url_str, val))),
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
    for _ in 0..8 {
        if ctx.cancel.is_cancelled() {
            break;
        }
        let Some(next_url) = next_opt.take() else {
            break;
        };
        if !seen_pages.insert(next_url.clone()) {
            break;
        }
        let body_opt = if let Ok(text) =
            fetch_html(ctx.client, &next_url, ctx.base.as_str(), ctx.cancel).await
        {
            Some(text)
        } else if ctx.web.available() {
            if tab_opt.is_none() {
                tab_opt = ctx
                    .web
                    .open(ctx.base.as_str(), ctx.ua, ctx.cancel)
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
    for src_url in xml_sources {
        if cancel.is_cancelled() {
            break;
        }
        let Ok(Ok(xml)) = tokio::time::timeout(
            std::time::Duration::from_secs(4),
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
    let mut misses = 0_usize;
    let mut step = 1_u32;
    while step <= 10 && misses < 3 {
        if cancel.is_cancelled() {
            break;
        }
        let target_n = cur_n.saturating_add(step);
        let target_f = f64::from(target_n);
        let mut u = base_url_obj.clone();
        u.set_path(&format!("{}{:0width$}{}", &p[..a], target_n, &p[b..]));
        let ok = match tokio::time::timeout(
            std::time::Duration::from_secs(4),
            fetch_html(c, u.as_str(), base_url_obj.as_str(), cancel),
        )
        .await
        {
            Ok(Ok(h)) => {
                let d = Html::parse_document(&h);
                let td = extract_series_title(&d, &u);
                !is_bad_series_title(&td)
                    && (chapter_number_from_doc(&d) == Some(target_f)
                        || !select_image_groups(extract_layer_html(&h, &u), None, false).is_empty())
            }
            _ => false,
        };
        if ok {
            misses = 0;
            found.push(FoundChapter {
                url: u.to_string(),
                display_name: format!("Chapter {target_n}"),
                chapter_num: Some(target_f),
            });
        } else {
            misses += 1;
        }
        step += 1;
    }
    if cur_n > 1 {
        let mut b_misses = 0_usize;
        let mut b_step = 1_u32;
        while b_step <= 3 && b_misses < 3 && cur_n > b_step {
            if cancel.is_cancelled() {
                break;
            }
            let target_n = cur_n - b_step;
            let target_f = f64::from(target_n);
            let mut u = base_url_obj.clone();
            u.set_path(&format!("{}{:0width$}{}", &p[..a], target_n, &p[b..]));
            let ok = match tokio::time::timeout(
                std::time::Duration::from_secs(4),
                fetch_html(c, u.as_str(), base_url_obj.as_str(), cancel),
            )
            .await
            {
                Ok(Ok(h)) => {
                    let d = Html::parse_document(&h);
                    let td = extract_series_title(&d, &u);
                    !is_bad_series_title(&td)
                        && (chapter_number_from_doc(&d) == Some(target_f)
                            || !select_image_groups(extract_layer_html(&h, &u), None, false)
                                .is_empty())
                }
                _ => false,
            };
            if ok {
                b_misses = 0;
                found.push(FoundChapter {
                    url: u.to_string(),
                    display_name: format!("Chapter {target_n}"),
                    chapter_num: Some(target_f),
                });
            } else {
                b_misses += 1;
            }
            b_step += 1;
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

fn html_has_chapter_load_more(html: &str) -> bool {
    let low = html.to_ascii_lowercase();
    let has_chapter_block = low.contains("chapter_list")
        || low.contains("chapter-list")
        || low.contains("list-chapter")
        || low.contains("list_chapter");
    if !has_chapter_block {
        return false;
    }
    [
        "view-more",
        "load-more",
        "show-more",
        "more-chapter",
        "btn-more-chapter",
        "load_more",
    ]
    .iter()
    .any(|k| low.contains(k))
}

fn chapters_look_truncated(chapters: &[FoundChapter], html: &str) -> bool {
    if chapters.is_empty() {
        return false;
    }
    chapter_list_first_gap(chapters).is_some()
        || (chapters.len() <= 25 && html_has_chapter_load_more(html))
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
        std::time::Duration::from_secs(6),
        fetch_html(c, start_url.as_str(), start_url.as_str(), cancel),
    )
    .await
    else {
        return out;
    };
    let mut cur_url = extract_nav_metadata(&first_html, start_url).next_link;
    let started = std::time::Instant::now();
    for _ in 0..max_hops {
        if cancel.is_cancelled() || started.elapsed() > std::time::Duration::from_secs(12) {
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
            std::time::Duration::from_secs(5),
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

    let script_urls = candidate_app_script_urls(series_html, series_url);
    let mut script_bodies = Vec::with_capacity(script_urls.len());
    for su in script_urls {
        if cancel.is_cancelled() {
            break;
        }
        if let Ok(Ok(body)) = tokio::time::timeout(
            std::time::Duration::from_secs(5),
            fetch_html(c, &su, series_url.as_str(), cancel),
        )
        .await
        {
            script_bodies.push(body);
        }
    }

    if let Some(ajax_url) = discover_ajax_chapter_list_url(series_html, &script_bodies, series_url)
        && let Ok(Ok(json_body)) = tokio::time::timeout(
            std::time::Duration::from_secs(6),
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

fn find_html_series_pagination_base(html: &str, series_url: &Url) -> Option<(String, u32)> {
    let doc = Html::parse_document(html);
    let sel = Selector::parse("a[href]").unwrap();
    let series_path = series_url.path().trim_end_matches('/');
    let id_pairs: Vec<(String, String)> = series_url
        .query_pairs()
        .filter(|(k, _)| !matches!(k.as_ref(), "page" | "p"))
        .map(|(k, v)| (k.into_owned(), v.into_owned()))
        .collect();
    let mut best_key: Option<String> = None;
    let mut max_seen = 0_u32;
    for el in doc.select(&sel) {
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

async fn fetch_paginated_series_chapters(
    c: &Client,
    series_url: &Url,
    first_html: &str,
    initial: Vec<FoundChapter>,
    preferred_chap: Option<&Url>,
    cancel: &CancellationToken,
) -> Vec<FoundChapter> {
    let Some((page_key, _)) = find_html_series_pagination_base(first_html, series_url) else {
        return initial;
    };
    let mut all = initial;
    let base_pairs: Vec<(String, String)> = series_url
        .query_pairs()
        .filter(|(k, _)| k.as_ref() != page_key.as_str())
        .map(|(k, v)| (k.into_owned(), v.into_owned()))
        .collect();
    let started = std::time::Instant::now();
    for page_num in 2..=25_u32 {
        if cancel.is_cancelled() || started.elapsed() > std::time::Duration::from_secs(15) {
            break;
        }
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
        let Ok(Ok(h)) = tokio::time::timeout(
            std::time::Duration::from_secs(5),
            fetch_html(c, next_u.as_str(), series_url.as_str(), cancel),
        )
        .await
        else {
            break;
        };
        let page_chaps =
            extract_chapter_list_preferred(&Html::parse_document(&h), &next_u, preferred_chap);
        if page_chaps.is_empty() {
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
            break;
        }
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

#[expect(
    clippy::too_many_lines,
    reason = "layered 6-tier metadata pipeline with host strategy learning and clearance routing"
)]
pub async fn fetch_series_info_with_runtime(
    c: &Client,
    raw_url: &str,
    web: &dyn WebViewBridge,
    cancel: &CancellationToken,
    allow_local: bool,
    runtime_root: Option<&Path>,
) -> Result<SeriesInfo, UrlMangaError> {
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
    let mut active_html = if active_clearance.is_some() && web.available() {
        match fetch_web_preview_with_ua(base_url_obj.as_str(), web, cancel, effective_ua, false)
            .await
        {
            Ok(Some(preview_res)) if !preview_res.dom.is_empty() => {
                if !preview_res.captured_json.is_empty() {
                    captured_json_blobs.push(preview_res.captured_json);
                }
                if let Some(ref fu) = preview_res.final_url
                    && let Ok(mut parsed_fu) = Url::parse(fu)
                    && validate_url(&parsed_fu, allow_local).is_ok()
                {
                    parsed_fu.set_fragment(None);
                    strip_tracking_query(&mut parsed_fu);
                    base_url_obj = parsed_fu;
                }
                if let Some(gate) = check_access_block(&preview_res.dom, &base_url_obj) {
                    return Err(gate);
                }
                preview_res.dom
            }
            Err(e @ UrlMangaError::Challenge { .. }) => {
                if let Some(root) = runtime_root {
                    clear_host_clearance(root, &initial_host);
                }
                return Err(e);
            }
            Err(e) => return Err(e),
            _ => {
                return Err(UrlMangaError::Network(format!(
                    "webview failed for {base_url_obj}"
                )));
            }
        }
    } else {
        match fetch_html_with_url(c, base_url_obj.as_str(), base_url_obj.as_str(), cancel).await {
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
                if let UrlMangaError::Network(ref msg) = net_err
                    && is_reset_error_text(msg)
                {
                    return Err(net_err);
                }
                if let Some(preview_res) = fetch_web_preview_with_ua(
                    base_url_obj.as_str(),
                    web,
                    cancel,
                    effective_ua,
                    false,
                )
                .await?
                    && !preview_res.dom.is_empty()
                {
                    if !preview_res.captured_json.is_empty() {
                        captured_json_blobs.push(preview_res.captured_json);
                    }
                    if let Some(ref fu) = preview_res.final_url
                        && let Ok(mut parsed_fu) = Url::parse(fu)
                        && validate_url(&parsed_fu, allow_local).is_ok()
                    {
                        parsed_fu.set_fragment(None);
                        strip_tracking_query(&mut parsed_fu);
                        base_url_obj = parsed_fu;
                    }
                    if let Some(gate) = check_access_block(&preview_res.dom, &base_url_obj) {
                        return Err(gate);
                    }
                    preview_res.dom
                } else {
                    return Err(net_err);
                }
            }
        }
    };

    let mut viewer_hint = is_viewer_or_chapter_url(&base_url_obj);
    let (initial_chaps, initial_series_hint) = {
        let initial_doc = Html::parse_document(&active_html);
        let chaps = extract_chapter_list(&initial_doc, &base_url_obj);
        let series_hint =
            viewer_hint && extract_parent_series_url(&initial_doc, &base_url_obj).is_some();
        (chaps, series_hint)
    };
    let has_inline_pages =
        !select_image_groups(extract_layer_html(&active_html, &base_url_obj), None, false)
            .is_empty()
            || !select_image_groups(extract_layer_raw(&active_html, &base_url_obj), None, false)
                .is_empty();
    let mut preview_pages = if initial_series_hint
        || (initial_chaps.len() >= MIN_PAGE_COUNT && !has_inline_pages && !viewer_hint)
    {
        None
    } else {
        is_chapter_document(c, &active_html, &base_url_obj, cancel).await
    };
    let mut is_chapter_doc = preview_pages.is_some() || initial_series_hint;
    if !is_chapter_doc
        && (initial_chaps.is_empty() || (viewer_hint && initial_chaps.len() < MIN_PAGE_COUNT))
        && let Some(preview_res) = fetch_web_preview_with_ua(
            base_url_obj.as_str(),
            web,
            cancel,
            effective_ua,
            learned_layer == Some(4),
        )
        .await?
    {
        if !preview_res.captured_json.is_empty() {
            captured_json_blobs.push(preview_res.captured_json);
        }
        if let Some(ref fu) = preview_res.final_url
            && let Ok(mut parsed_fu) = Url::parse(fu)
            && validate_url(&parsed_fu, allow_local).is_ok()
        {
            parsed_fu.set_fragment(None);
            strip_tracking_query(&mut parsed_fu);
            base_url_obj = parsed_fu;
            viewer_hint = is_viewer_or_chapter_url(&base_url_obj);
        }
        if !preview_res.dom.is_empty() {
            if let Some(gate) = check_access_block(&preview_res.dom, &base_url_obj) {
                return Err(gate);
            }
            active_html = preview_res.dom;
        }
        is_chapter_doc = preview_res.is_chapter_doc;
        preview_pages = Some(preview_res.preview_pages);
    }
    if !is_chapter_doc && viewer_hint {
        let doc = Html::parse_document(&active_html);
        if extract_parent_series_url(&doc, &base_url_obj).is_some()
            || chapter_number_from_doc(&doc).is_some()
            || !chapter_from_option(&doc, &base_url_obj).is_empty()
        {
            is_chapter_doc = true;
        }
    }
    let preview_pages = preview_pages.unwrap_or_default();
    let host = base_url_obj.host_str().unwrap_or("").to_owned();

    if is_chapter_doc {
        let (
            series_url_opt,
            mut title,
            mut tags,
            mut cover_candidates,
            mut synopsis,
            mut display_name,
            mut alt_name_item,
            cur_chap_num,
        ) = {
            let doc = Html::parse_document(&active_html);
            let t = extract_series_title(&doc, &base_url_obj);
            let m = extract_page_metadata(&active_html, &base_url_obj);
            let tg = if m.meta_tags.is_empty() {
                extract_page_tags(&doc, &t, &host)
            } else {
                m.meta_tags.clone()
            };
            (
                extract_parent_series_url(&doc, &base_url_obj),
                t,
                tg,
                extract_cover_candidates(&doc, &base_url_obj),
                m.synopsis,
                m.display_name,
                m.alt_titles_list,
                m.chap,
            )
        };
        let mut series_url = base_url_obj.to_string();
        let mut found_chapters = Vec::new();
        let mut winning_layer: Option<u8> = None;

        if let Some(ref su) = series_url_opt
            && let Ok(series_parsed_url) = Url::parse(su)
        {
            let mut series_html_opt = if active_clearance.is_some() && web.available() {
                None
            } else {
                fetch_html(c, su, base_url_obj.as_str(), cancel).await.ok()
            };
            let mut parsed_chaps = series_html_opt
                .as_deref()
                .map(|h| {
                    extract_chapter_list_preferred(
                        &Html::parse_document(h),
                        &series_parsed_url,
                        Some(&base_url_obj),
                    )
                })
                .unwrap_or_default();
            if !parsed_chaps.is_empty()
                && active_clearance.is_none()
                && let Some(ref series_html_ref) = series_html_opt
            {
                parsed_chaps = fetch_paginated_series_chapters(
                    c,
                    &series_parsed_url,
                    series_html_ref,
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
            }
            if parsed_chaps.len() < 2
                && let Some(ref series_html_ref) = series_html_opt
            {
                let from_json = extract_chapters_from_embedded_json(
                    series_html_ref,
                    &series_parsed_url,
                    Some(&base_url_obj),
                );
                if from_json.len() > parsed_chaps.len() {
                    parsed_chaps = from_json;
                    winning_layer = Some(2);
                }
            }
            if parsed_chaps.len() < 2
                && web.available()
                && let Ok(Some(preview_series_res)) =
                    fetch_web_preview_with_ua(su, web, cancel, effective_ua, true).await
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
                        paginate_captured_json_chapters(&pctx, &seed_u, &seed_v, cap_chaps).await
                    } else {
                        cap_chaps
                    };
                    if cap_chaps.len() > parsed_chaps.len() {
                        parsed_chaps = cap_chaps;
                        winning_layer = Some(3);
                    }
                }
                let rendered_chaps = extract_chapter_list_preferred(
                    &Html::parse_document(&preview_series_res.dom),
                    &series_parsed_url,
                    Some(&base_url_obj),
                );
                if rendered_chaps.len() > parsed_chaps.len() {
                    parsed_chaps = rendered_chaps;
                    winning_layer = Some(4);
                }
                if parsed_chaps.len() < 2 {
                    let from_rendered_json = extract_chapters_from_embedded_json(
                        &preview_series_res.dom,
                        &series_parsed_url,
                        Some(&base_url_obj),
                    );
                    if from_rendered_json.len() > parsed_chaps.len() {
                        parsed_chaps = from_rendered_json;
                        winning_layer = Some(2);
                    }
                }
                if !parsed_chaps.is_empty() || series_html_opt.is_none() {
                    series_html_opt = Some(preview_series_res.dom);
                }
            }
            if let Some(series_html) = series_html_opt {
                let series_doc = Html::parse_document(&series_html);
                let series_doc_title = extract_series_title(&series_doc, &series_parsed_url);
                if !is_bad_series_title(&series_doc_title) && series_doc_title != host {
                    series_url = su.clone();
                    title = series_doc_title;
                    let sm = extract_page_metadata(&series_html, &series_parsed_url);
                    let series_tags = if sm.meta_tags.is_empty() {
                        extract_page_tags(&series_doc, &title, &host)
                    } else {
                        sm.meta_tags.clone()
                    };
                    if !series_tags.is_empty() {
                        tags = series_tags;
                    }
                    if !sm.synopsis.is_empty() {
                        synopsis = sm.synopsis;
                    }
                    if !sm.display_name.is_empty() {
                        display_name = sm.display_name;
                    }
                    alt_name_item.extend(sm.alt_titles_list);
                    let mut series_cover_list =
                        extract_cover_candidates(&series_doc, &series_parsed_url);
                    series_cover_list.extend(cover_candidates);
                    cover_candidates = series_cover_list;
                    found_chapters = parsed_chaps;
                    if !found_chapters.is_empty() && winning_layer.is_none() {
                        winning_layer = Some(1);
                    }
                }
            }
        }
        if found_chapters.len() < 2 {
            let from_json = extract_chapters_from_embedded_json(
                &active_html,
                &base_url_obj,
                Some(&base_url_obj),
            );
            if from_json.len() > found_chapters.len() {
                found_chapters = from_json;
                winning_layer = Some(2);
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
        if found_chapters.len() < 2 {
            let walked = walk_chapter_links(c, &base_url_obj, &active_html, cancel).await;
            if walked.len() > found_chapters.len() {
                found_chapters = walked;
                winning_layer = Some(5);
            }
        }
        if found_chapters.len() < 2 {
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
        if found_chapters.len() < 2 && active_clearance.is_none() {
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
        let mut cover_data =
            download_first_cover(c, &cover_candidates, &series_url, &preview_pages, cancel).await;
        if cover_data.is_none() {
            if let Some(first_pg) = preview_pages.first() {
                cover_data = download_first_cover(
                    c,
                    std::slice::from_ref(first_pg),
                    base_url_obj.as_str(),
                    &[],
                    cancel,
                )
                .await;
            } else if web.available()
                && let Ok(Some(preview_cover_res)) = fetch_web_preview_with_ua(
                    base_url_obj.as_str(),
                    web,
                    cancel,
                    effective_ua,
                    false,
                )
                .await
                && let Some(first_pg) = preview_cover_res.preview_pages.first()
            {
                cover_data = download_first_cover(
                    c,
                    std::slice::from_ref(first_pg),
                    base_url_obj.as_str(),
                    &[],
                    cancel,
                )
                .await;
            }
        }
        return Ok(SeriesInfo {
            url: series_url,
            series_title: title,
            tags,
            synopsis,
            display_name,
            alt_titles_list: alt_name_item,
            cover_data: cover_data.as_ref().map(|(_, b)| b.clone()),
            cover_image_url: cover_data.map(|(u, _)| u),
            found_chapters,
            start_chapter_url: Some(base_url_obj.to_string()),
            metadata_missing: !found_real_list,
        });
    }

    let (title, tags, cover_candidates, mut found_chapters, synopsis, display_name, alt_name_item) = {
        let doc = Html::parse_document(&active_html);
        let t = extract_series_title(&doc, &base_url_obj);
        let m = extract_page_metadata(&active_html, &base_url_obj);
        let tg = if m.meta_tags.is_empty() {
            extract_page_tags(&doc, &t, &host)
        } else {
            m.meta_tags.clone()
        };
        (
            t,
            tg,
            extract_cover_candidates(&doc, &base_url_obj),
            extract_chapter_list(&doc, &base_url_obj),
            m.synopsis,
            m.display_name,
            m.alt_titles_list,
        )
    };
    if !found_chapters.is_empty() && active_clearance.is_none() {
        found_chapters = fetch_paginated_series_chapters(
            c,
            &base_url_obj,
            &active_html,
            found_chapters,
            None,
            cancel,
        )
        .await;
        found_chapters =
            expand_truncated_chapters(c, &base_url_obj, &active_html, found_chapters, None, cancel)
                .await;
    }
    if found_chapters.is_empty() {
        found_chapters = extract_chapters_from_embedded_json(&active_html, &base_url_obj, None);
    }
    if found_chapters.is_empty() {
        for blob in &captured_json_blobs {
            let (cap_chaps, _) = extract_chapters_from_captured_json(blob, &base_url_obj, None);
            if !cap_chaps.is_empty() {
                found_chapters = cap_chaps;
                break;
            }
        }
    }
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
    let cover_data =
        download_first_cover(c, &cover_candidates, base_url_obj.as_str(), &[], cancel).await;
    Ok(SeriesInfo {
        url: base_url_obj.to_string(),
        series_title: title,
        tags,
        synopsis,
        display_name,
        alt_titles_list: alt_name_item,
        cover_data: cover_data.as_ref().map(|(_, b)| b.clone()),
        cover_image_url: cover_data.map(|(u, _)| u),
        found_chapters,
        start_chapter_url: None,
        metadata_missing: false,
    })
}

async fn download_first_cover(
    c: &Client,
    cands: &[String],
    rf: &str,
    preview_pages: &[String],
    cancel: &CancellationToken,
) -> Option<(String, (Vec<u8>, &'static str))> {
    let started = std::time::Instant::now();
    for u in cands.iter().take(6) {
        if cancel.is_cancelled() || started.elapsed() > std::time::Duration::from_secs(12) {
            return None;
        }
        if let Some(rest) = u.strip_prefix("http://") {
            let https_u = format!("https://{rest}");
            if let Ok(Some(b)) = tokio::time::timeout(
                std::time::Duration::from_secs(5),
                download_cover_image(c, &https_u, rf, preview_pages, cancel),
            )
            .await
            {
                return Some((https_u, b));
            }
        }
        if let Ok(Some(b)) = tokio::time::timeout(
            std::time::Duration::from_secs(5),
            download_cover_image(c, u, rf, preview_pages, cancel),
        )
        .await
        {
            return Some((u.clone(), b));
        }
    }
    None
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
        Regex::new(r"(?i)^(?:đọc truyện tranh|đọc truyện|doc truyen tranh|doc truyen|truyện tranh|read|manga)\s+|\s+(?:online|raw|manga)$").unwrap()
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
        if r.chars().count() > 120 {
            continue;
        }
        for x in r
            .split(|c: char| ";,/|·、，；".contains(c))
            .map(|x| x.trim().to_string())
            .filter(|x| x.chars().count() >= 2)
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
}
