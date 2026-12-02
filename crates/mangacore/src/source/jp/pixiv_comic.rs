//! Official `pixiv Comic` (`comic.pixiv.net`) adapter.
//!
//! Routes homepage (`/`), updates, weekly rankings, category/magazine/tag feeds, search,
//! `/works/<work_id>` series pages, and `/viewer/stories/<story_id>` viewer pages directly
//! through `pixiv Comic`'s public JSON API endpoints with standard headers
//! (`X-Requested-With: pixivcomic`, `Referer`, `Origin`, `Accept: application/json`).
//! Supports `Free`/`WaitFree`/`Locked` episode states, age rating normalization, and
//! seeded/grid `TilePermutation` descrambling.

use async_trait::async_trait;
use serde_json::Value;
use url::Url;

use crate::descramble::{parse_comici_tile_order, seeded_tile_order};
use crate::diagnostics::ExtractionStrategyKind;
use crate::error::ScrapeError;
use crate::http::HttpClient;
use crate::model::{
    CatalogEntry, CatalogPage, Chapter, ChapterAccessState, ChapterRef, DescrambleSpec, Manga,
    NavLink, PageImage, PaginationInfo, Resolved, SiteId,
};
use crate::parse::dom::abs_url;
use crate::parse::filters::SiteFilterSchema;
use crate::recognize::UrlKind;
use crate::source::jp::{
    classify_jp_access_state, extract_episode_number_jp, finalize_chapter_order, host_in_domains,
    jp_image_headers, json_bool, json_str, json_u64, normalize_jp_age_rating, path_segments,
    paywall_error, portal_by_id,
};
use crate::source::{AdapterAuthSupport, AdapterMetadata, Source};

const DOMAINS: &[&str] = &["comic.pixiv.net"];
const API_ORIGIN: &str = "https://comic.pixiv.net";
const API_REFERER: &str = "https://comic.pixiv.net/";
/// Default weekly ranking category label ("Overall" / all categories).
const DEFAULT_RANKING_LABEL: &str = "総合";

/// Dedicated source adapter for `pixiv Comic` (`comic.pixiv.net`).
#[derive(Debug, Default, Clone, Copy)]
pub struct PixivComicSource;

/// Classifies a `pixiv Comic` URL into its semantic [`UrlKind`].
#[must_use]
pub fn classify_url(url: &Url) -> UrlKind {
    let segs = path_segments(url);
    match segs.as_slice() {
        [] => UrlKind::WebsiteHome,
        ["works", id, ..] if !id.is_empty() => UrlKind::MangaDetail,
        ["viewer", "stories", id, ..] if !id.is_empty() => UrlKind::ChapterPage,
        ["search", ..] => UrlKind::SearchPage,
        _ => UrlKind::CatalogPage,
    }
}

/// Extracts the work ID from `/works/<work_id>`.
#[must_use]
pub fn extract_work_id(url: &Url) -> Option<String> {
    let segs = path_segments(url);
    match segs.as_slice() {
        ["works", id, ..] if !id.is_empty() => Some((*id).to_owned()),
        _ => None,
    }
}

/// Extracts the story ID from `/viewer/stories/<story_id>`.
#[must_use]
pub fn extract_story_id(url: &Url) -> Option<String> {
    let segs = path_segments(url);
    match segs.as_slice() {
        ["viewer", "stories", id, ..] if !id.is_empty() => Some((*id).to_owned()),
        _ => None,
    }
}

/// Extracts the search keyword from `/search?q=...`, `/search?word=...`, or `/search/<keyword>`.
#[must_use]
pub fn extract_search_query(url: &Url) -> Option<String> {
    if let Some(q) = url
        .query_pairs()
        .find(|(k, _)| matches!(k.as_ref(), "q" | "word" | "keyword" | "query"))
        .map(|(_, v)| v.trim().to_owned())
        .filter(|s| !s.is_empty())
    {
        return Some(q);
    }
    let segs = path_segments(url);
    match segs.as_slice() {
        ["search", kw, ..] if !kw.is_empty() => Some(percent_decode_lossy(kw)),
        _ => None,
    }
}

fn extract_page_number(url: &Url) -> u32 {
    url.query_pairs()
        .find(|(k, _)| k == "page")
        .and_then(|(_, v)| v.trim().parse::<u32>().ok())
        .filter(|&n| n >= 1)
        .unwrap_or(1)
}

fn percent_encode_component(raw: &str) -> String {
    use std::fmt::Write as _;

    let mut out = String::with_capacity(raw.len() * 2);
    for byte in raw.bytes() {
        if byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_' | b'.' | b'~') {
            out.push(char::from(byte));
        } else {
            let _ = write!(&mut out, "%{byte:02X}");
        }
    }
    out
}

fn percent_decode_lossy(raw: &str) -> String {
    let bytes = raw.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%'
            && i + 2 < bytes.len()
            && let Ok(hex) = std::str::from_utf8(&bytes[i + 1..i + 3])
            && let Ok(val) = u8::from_str_radix(hex, 16)
        {
            out.push(val);
            i += 3;
            continue;
        }
        if bytes[i] == b'+' {
            out.push(b' ');
        } else {
            out.push(bytes[i]);
        }
        i += 1;
    }
    String::from_utf8_lossy(&out).trim().to_owned()
}

fn api_headers(referer: &str) -> [(&'static str, &str); 4] {
    [
        ("Accept", "application/json"),
        ("X-Requested-With", "pixivcomic"),
        ("Referer", referer),
        ("Origin", API_ORIGIN),
    ]
}

fn pixiv_api_error_message(val: &Value) -> Option<&str> {
    val.pointer("/error/user_message")
        .or_else(|| val.pointer("/error/display_content/title"))
        .or_else(|| val.pointer("/error/system_message"))
        .or_else(|| val.pointer("/error/message"))
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
}

fn build_pixiv_categories(page_url: &Url) -> Vec<NavLink> {
    let home = Url::parse(API_REFERER).unwrap_or_else(|_| page_url.clone());
    let rankings =
        Url::parse("https://comic.pixiv.net/rankings").unwrap_or_else(|_| page_url.clone());
    let updates =
        Url::parse("https://comic.pixiv.net/updates").unwrap_or_else(|_| page_url.clone());
    vec![
        NavLink {
            label: "pixiv Comic".to_owned(),
            url: home,
            kind: UrlKind::WebsiteHome,
        },
        NavLink {
            label: "Recent Updates".to_owned(),
            url: updates,
            kind: UrlKind::CatalogPage,
        },
        NavLink {
            label: "Weekly Rankings".to_owned(),
            url: rankings,
            kind: UrlKind::CatalogPage,
        },
    ]
}

fn extract_work_cover(work: &Value, page_url: &Url) -> Option<Url> {
    work.pointer("/image/main_big")
        .or_else(|| work.pointer("/image/main"))
        .or_else(|| work.pointer("/image/thumbnail"))
        .and_then(Value::as_str)
        .or_else(|| {
            json_str(
                work,
                &[
                    "main_image_url",
                    "thumbnail_image_url",
                    "thumbnail",
                    "cover_url",
                ],
            )
        })
        .and_then(|s| abs_url(page_url, s))
}

fn parse_catalog_work_item(item: &Value, page_url: &Url) -> Option<CatalogEntry> {
    let work = item
        .get("official_work")
        .or_else(|| item.get("work"))
        .unwrap_or(item);
    let id = json_u64(work, &["id"])
        .map(|n| n.to_string())
        .or_else(|| json_str(work, &["id"]).map(str::to_owned))?;
    let title = json_str(work, &["name", "title"])?.to_owned();
    let url = abs_url(page_url, &format!("/works/{id}"))?;
    let cover = extract_work_cover(work, page_url);

    let mut genres = Vec::new();
    if let Some(cats) = work.get("categories").and_then(Value::as_array) {
        for cat in cats {
            if let Some(name) = cat.as_str().or_else(|| json_str(cat, &["name"])) {
                genres.push(name.to_owned());
            }
        }
    }
    if genres.is_empty()
        && let Some(tags) = work.get("tags").and_then(Value::as_array)
    {
        for tag in tags.iter().take(6) {
            if let Some(name) = tag.as_str().or_else(|| json_str(tag, &["name"])) {
                genres.push(name.to_owned());
            }
        }
    }

    let latest_chapter = work
        .pointer("/stories/0/story/short_name")
        .or_else(|| work.pointer("/stories/0/story/name"))
        .or_else(|| work.pointer("/first_episode/numbering_title"))
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_owned);

    let chapter_count =
        json_u64(work, &["stories_count", "episodes_count"]).and_then(|n| u32::try_from(n).ok());
    let updated_at = json_u64(work, &["last_story_read_start_at", "updated_at"])
        .map(|ts| ts.to_string())
        .or_else(|| json_str(work, &["last_story_read_start_at", "updated_at"]).map(str::to_owned));

    Some(CatalogEntry {
        url,
        title,
        alt_titles: Vec::new(),
        cover,
        latest_chapter,
        status: None,
        genres,
        source_id: Some(format!("pixiv_comic:{id}")),
        chapter_count,
        updated_at,
    })
}

fn page_url_with_number(base: &Url, page_num: u32) -> Url {
    let mut next = base.clone();
    let existing: Vec<(String, String)> = next
        .query_pairs()
        .filter(|(k, _)| k != "page")
        .map(|(k, v)| (k.into_owned(), v.into_owned()))
        .collect();
    {
        let mut pairs = next.query_pairs_mut();
        pairs.clear();
        for (k, v) in existing {
            pairs.append_pair(&k, &v);
        }
        if page_num > 1 {
            pairs.append_pair("page", &page_num.to_string());
        }
    }
    next
}

/// Parses a `pixiv Comic` public catalog, updates, ranking, or search JSON response into
/// [`CatalogPage`].
///
/// # Errors
///
/// Returns [`ScrapeError::ApiFailure`] if the JSON is malformed or contains an upstream error
/// payload, or [`ScrapeError::NotRecognized`] if a non-search listing yields zero entries.
pub fn parse_catalog_json(
    json_text: &str,
    page_url: &Url,
    url_kind: UrlKind,
) -> Result<CatalogPage, ScrapeError> {
    let val: Value = serde_json::from_str(json_text).map_err(|e| ScrapeError::ApiFailure {
        service: "pixiv_comic".to_owned(),
        url: page_url.as_str().to_owned(),
        status: None,
        detail: format!("invalid pixiv Comic catalog JSON: {e}"),
    })?;

    if let Some(msg) = pixiv_api_error_message(&val) {
        return Err(ScrapeError::ApiFailure {
            service: "pixiv_comic".to_owned(),
            url: page_url.as_str().to_owned(),
            status: None,
            detail: msg.to_owned(),
        });
    }

    let list = val
        .pointer("/data/official_works")
        .or_else(|| val.pointer("/data/recent_updated_official_works"))
        .or_else(|| val.pointer("/data/ranking"))
        .or_else(|| val.pointer("/data/rankings"))
        .or_else(|| val.pointer("/data/works"))
        .or_else(|| val.pointer("/data/items"))
        .or_else(|| val.get("official_works"))
        .or_else(|| val.get("works"))
        .and_then(Value::as_array);

    let mut entries = Vec::new();
    let mut seen = std::collections::HashSet::new();
    if let Some(items) = list {
        for item in items {
            if let Some(entry) = parse_catalog_work_item(item, page_url)
                && seen.insert(entry.url.as_str().to_owned())
            {
                entries.push(entry);
            }
        }
    }

    if entries.is_empty() && url_kind != UrlKind::SearchPage {
        return Err(ScrapeError::NotRecognized {
            url: page_url.clone(),
            reason: "empty_pixiv_comic_catalog",
        });
    }

    let portal = portal_by_id("pixiv_comic");
    let site_name = portal.map_or("pixiv Comic", |p| p.name);
    let search_url_template = portal
        .and_then(|p| p.search_template)
        .or(Some("https://comic.pixiv.net/search?q={query}"))
        .map(str::to_owned);
    let current_page = extract_page_number(page_url);
    let prev_url = (current_page > 1).then(|| page_url_with_number(page_url, current_page - 1));
    let next_page_num = val
        .pointer("/data/next_page_number")
        .and_then(Value::as_u64)
        .and_then(|n| u32::try_from(n).ok())
        .filter(|&n| n > current_page);
    let has_next_url = val
        .pointer("/data/next_url")
        .and_then(Value::as_str)
        .map(str::trim)
        .is_some_and(|s| !s.is_empty());
    let next_url = next_page_num
        .map(|n| page_url_with_number(page_url, n))
        .or_else(|| has_next_url.then(|| page_url_with_number(page_url, current_page + 1)));

    let query = extract_search_query(page_url);
    let title = match url_kind {
        UrlKind::SearchPage => match query.as_deref() {
            Some(q) => format!("{site_name} — {q}"),
            None => format!("{site_name} Search"),
        },
        UrlKind::CatalogPage => {
            let segs = path_segments(page_url);
            match segs.as_slice() {
                ["rankings" | "ranking", ..] => format!("{site_name} — Weekly Rankings"),
                ["updates" | "recent_updates", ..] => format!("{site_name} — Recent Updates"),
                _ => site_name.to_owned(),
            }
        }
        _ => site_name.to_owned(),
    };

    Ok(CatalogPage {
        url: page_url.clone(),
        site: SiteId::known("pixiv_comic"),
        site_name: site_name.to_owned(),
        title,
        url_kind,
        query,
        search_url_template,
        entries,
        categories: build_pixiv_categories(page_url),
        pagination: PaginationInfo {
            current_page,
            total_pages: None,
            prev_url,
            next_url,
            page_url_template: None,
        },
        filter_schema: SiteFilterSchema::default(),
    })
}

/// Parses a `pixiv Comic` `/api/app/works/{work_id}/episodes/v2` JSON response into an ordered
/// list of [`ChapterRef`].
///
/// # Errors
///
/// Returns [`ScrapeError::ApiFailure`] if the JSON is malformed or reports an API error.
pub fn parse_episodes_json(
    json_text: &str,
    page_url: &Url,
) -> Result<Vec<ChapterRef>, ScrapeError> {
    let val: Value = serde_json::from_str(json_text).map_err(|e| ScrapeError::ApiFailure {
        service: "pixiv_comic".to_owned(),
        url: page_url.as_str().to_owned(),
        status: None,
        detail: format!("invalid pixiv Comic episodes JSON: {e}"),
    })?;

    if let Some(msg) = pixiv_api_error_message(&val) {
        return Err(ScrapeError::ApiFailure {
            service: "pixiv_comic".to_owned(),
            url: page_url.as_str().to_owned(),
            status: None,
            detail: msg.to_owned(),
        });
    }

    let items = val
        .pointer("/data/episodes")
        .or_else(|| val.pointer("/data/stories"))
        .or_else(|| val.get("episodes"))
        .or_else(|| val.get("stories"))
        .and_then(Value::as_array);

    Ok(finalize_chapter_order(parse_story_list(items, page_url)))
}

/// Parses a `pixiv Comic` work JSON response into [`Manga`].
///
/// # Errors
///
/// Returns [`ScrapeError::ApiFailure`] if the JSON cannot be parsed or lacks work details.
pub fn parse_work_json(json_text: &str, page_url: &Url) -> Result<Manga, ScrapeError> {
    let val: Value = serde_json::from_str(json_text).map_err(|e| ScrapeError::ApiFailure {
        service: "pixiv_comic".to_owned(),
        url: page_url.as_str().to_owned(),
        status: None,
        detail: format!("invalid pixiv Comic work JSON: {e}"),
    })?;

    if let Some(msg) = pixiv_api_error_message(&val) {
        return Err(ScrapeError::ApiFailure {
            service: "pixiv_comic".to_owned(),
            url: page_url.as_str().to_owned(),
            status: None,
            detail: msg.to_owned(),
        });
    }

    let root = val
        .pointer("/data/official_work")
        .or_else(|| val.pointer("/data/work"))
        .or_else(|| val.get("official_work"))
        .unwrap_or(&val);

    let title = json_str(root, &["name", "title"])
        .ok_or_else(|| ScrapeError::NotRecognized {
            url: page_url.clone(),
            reason: "missing_pixiv_comic_title",
        })?
        .to_owned();
    let work_id = json_u64(root, &["id"])
        .map(|n| n.to_string())
        .or_else(|| json_str(root, &["id"]).map(str::to_owned));
    let cover = extract_work_cover(root, page_url);

    let stories = val
        .pointer("/data/official_work/stories")
        .or_else(|| val.pointer("/data/stories"))
        .or_else(|| val.pointer("/data/episodes"))
        .or_else(|| root.get("stories"))
        .or_else(|| root.get("episodes"))
        .and_then(Value::as_array);
    let mut parsed_chapters = parse_story_list(stories, page_url);
    if parsed_chapters.is_empty()
        && let Some(first_ep) = root.get("first_episode")
        && let Some(ch) = parse_single_story_item(first_ep, page_url)
    {
        parsed_chapters.push(ch);
    }
    let chapters = finalize_chapter_order(parsed_chapters);

    let mut manga = Manga::minimal(
        page_url.clone(),
        SiteId::known("pixiv_comic"),
        title.clone(),
        cover,
        chapters,
    );
    manga.source_id = work_id.map(|id| format!("pixiv_comic:{id}"));
    manga.description = json_str(root, &["description", "story"]).map(str::to_owned);
    if let Some(author) = json_str(root, &["author"]) {
        manga.authors = vec![author.to_owned()];
    }
    if let Some(tags) = root.get("tags").and_then(Value::as_array) {
        manga.tags = tags
            .iter()
            .filter_map(|t| t.as_str().or_else(|| json_str(t, &["name"])))
            .map(str::to_owned)
            .collect();
    }
    if let Some(cats) = root.get("categories").and_then(Value::as_array) {
        for cat in cats {
            if let Some(name) = cat.as_str().or_else(|| json_str(cat, &["name"]))
                && !manga.tags.iter().any(|t| t == name)
            {
                manga.tags.push(name.to_owned());
            }
        }
    }
    let raw_rating = json_str(root, &["age_rating", "rating"]).or_else(|| {
        json_bool(root, &["is_adult", "is_r18"])
            .filter(|&b| b)
            .map(|_| "18+")
    });
    manga.age_rating = normalize_jp_age_rating(raw_rating, &manga.tags, &title);
    manga.language = Some("ja".to_owned());
    manga.available_languages = vec!["ja".to_owned()];
    manga.scanlation_group = root
        .pointer("/magazine/name")
        .or_else(|| val.pointer("/data/magazine/name"))
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map_or_else(|| Some("pixiv Comic".to_owned()), |m| Some(m.to_owned()));
    Ok(manga)
}

fn classify_pixiv_episode_state(
    readable: Option<bool>,
    wait_free: Option<bool>,
    is_purchased: Option<bool>,
    state: Option<&str>,
    sales_type: Option<&str>,
    label: Option<&str>,
) -> ChapterAccessState {
    if is_purchased == Some(true) {
        return ChapterAccessState::Free;
    }
    if let Some(st) = state.map(|s| s.trim().to_ascii_lowercase()) {
        match st.as_str() {
            "readable" | "free" => return ChapterAccessState::Free,
            "wait_free" | "wait-free" | "ticket" => return ChapterAccessState::WaitFree,
            "not_readable" | "locked" | "paid" | "private" | "closed" | "expired" => {
                return ChapterAccessState::Locked;
            }
            _ => {}
        }
    }
    if let Some(st) = sales_type.map(|s| s.trim().to_ascii_lowercase()) {
        if st == "wait_free" {
            return ChapterAccessState::WaitFree;
        }
        if matches!(st.as_str(), "paid" | "coin" | "rental") && readable != Some(true) {
            return ChapterAccessState::Locked;
        }
    }
    classify_jp_access_state(readable, wait_free, None, label.or(state).or(sales_type))
}

fn parse_single_story_item(item: &Value, page_url: &Url) -> Option<ChapterRef> {
    let story = item
        .get("episode")
        .or_else(|| item.get("story"))
        .unwrap_or(item);
    let story_id = json_u64(story, &["id"])
        .map(|n| n.to_string())
        .or_else(|| json_str(story, &["id"]).map(str::to_owned))?;

    let url = json_str(story, &["viewer_path", "url"])
        .and_then(|p| abs_url(page_url, p))
        .or_else(|| abs_url(page_url, &format!("/viewer/stories/{story_id}")))?;

    let primary_title =
        json_str(story, &["numbering_title", "short_name", "name", "title"]).unwrap_or("Episode");
    let sub_title = json_str(story, &["sub_title"]).unwrap_or("");
    let name = if sub_title.is_empty() || primary_title.contains(sub_title) {
        primary_title.to_owned()
    } else {
        format!("{primary_title} {sub_title}")
    };

    let readable = json_bool(item, &["readable"]).or_else(|| json_bool(story, &["readable"]));
    let wait_free = json_bool(item, &["is_wait_free", "wait_free"])
        .or_else(|| json_bool(story, &["is_wait_free", "wait_free"]));
    let is_purchased =
        json_bool(story, &["is_purchased"]).or_else(|| json_bool(item, &["is_purchased"]));
    let state = json_str(item, &["state"]).or_else(|| json_str(story, &["state"]));
    let sales_type = json_str(story, &["sales_type"]).or_else(|| json_str(item, &["sales_type"]));
    let label = json_str(item, &["message", "access_label", "status"])
        .or_else(|| json_str(story, &["message", "status"]));
    let wait_free_at = json_str(item, &["wait_free_at", "free_at"])
        .or_else(|| json_str(story, &["wait_free_at", "free_at"]))
        .map(str::to_owned);
    let published_at = json_str(story, &["read_start_at", "published_at"])
        .map(str::to_owned)
        .or_else(|| json_u64(story, &["read_start_at", "published_at"]).map(|ts| ts.to_string()));

    let mut ch = ChapterRef::simple(url, name.clone(), extract_episode_number_jp(&name));
    ch.source_id = Some(format!("pixiv_comic:{story_id}"));
    ch.access_state =
        classify_pixiv_episode_state(readable, wait_free, is_purchased, state, sales_type, label);
    ch.wait_free_at = wait_free_at;
    ch.published_at = published_at;
    ch.language = Some("ja".to_owned());
    ch.scanlation_group = Some("pixiv Comic".to_owned());
    Some(ch)
}

fn parse_story_list(stories: Option<&Vec<Value>>, page_url: &Url) -> Vec<ChapterRef> {
    let Some(list) = stories else {
        return Vec::new();
    };
    list.iter()
        .filter_map(|item| parse_single_story_item(item, page_url))
        .collect()
}

/// Parses a `pixiv Comic` story viewer JSON response into [`Chapter`] with optional grid/seeded
/// `TilePermutation` descrambling metadata.
///
/// # Errors
///
/// Returns [`ScrapeError`] with `PaywallOrSubscriptionRequired` for locked stories,
/// [`ScrapeError::ApiFailure`] for upstream API error payloads, or [`ScrapeError::MissingImages`]
/// when zero pages exist.
pub fn parse_story_viewer_json(json_text: &str, story_url: &Url) -> Result<Chapter, ScrapeError> {
    let val: Value = serde_json::from_str(json_text).map_err(|e| ScrapeError::ApiFailure {
        service: "pixiv_comic".to_owned(),
        url: story_url.as_str().to_owned(),
        status: None,
        detail: format!("invalid pixiv Comic viewer JSON: {e}"),
    })?;

    if let Some(msg) = pixiv_api_error_message(&val) {
        let lower = msg.to_ascii_lowercase();
        if lower.contains("wait")
            || lower.contains("purchase")
            || lower.contains("coin")
            || msg.contains("購入")
            || msg.contains("有料")
            || msg.contains("待てば無料")
        {
            return Err(paywall_error(story_url, msg));
        }
        return Err(ScrapeError::ApiFailure {
            service: "pixiv_comic".to_owned(),
            url: story_url.as_str().to_owned(),
            status: None,
            detail: msg.to_owned(),
        });
    }

    let story = val
        .pointer("/data/reading_episode")
        .or_else(|| val.pointer("/data/episode"))
        .or_else(|| val.pointer("/data/story"))
        .or_else(|| val.get("story"))
        .unwrap_or(&val);

    let readable = json_bool(story, &["readable", "is_readable"]);
    let access_label = json_str(story, &["message", "status", "access_state", "state"]);
    let access_state = classify_jp_access_state(readable, None, None, access_label);

    let pages_arr = story
        .get("pages")
        .or_else(|| val.pointer("/data/pages"))
        .and_then(Value::as_array);
    let headers = jp_image_headers(story_url, &[("X-Requested-With", "pixivcomic")]);

    let mut images = Vec::new();
    if let Some(pages) = pages_arr {
        for raw_page in pages {
            let page = raw_page.get("page").unwrap_or(raw_page);
            let Some(raw_url) = json_str(page, &["url", "image_url", "src"]) else {
                continue;
            };
            let Some(img_url) = abs_url(story_url, raw_url) else {
                continue;
            };
            let descramble = build_pixiv_descramble(page);
            images.push(PageImage {
                url: img_url,
                fallbacks: Vec::new(),
                referer: story_url.clone(),
                descramble,
                headers: headers.clone(),
            });
        }
    }

    if images.is_empty() {
        if access_state.is_restricted() {
            return Err(paywall_error(
                story_url,
                "pixiv Comic story requires wait-for-free unlock or purchase",
            ));
        }
        return Err(ScrapeError::MissingImages {
            url: story_url.clone(),
        });
    }

    let name = json_str(story, &["title", "name", "numbering_title"])
        .unwrap_or("Story")
        .to_owned();
    let prev = json_u64(story, &["prev_story_id", "prev_episode_id"])
        .and_then(|id| abs_url(story_url, &format!("/viewer/stories/{id}")));
    let next = json_u64(story, &["next_story_id", "next_episode_id"])
        .and_then(|id| abs_url(story_url, &format!("/viewer/stories/{id}")));
    let manga_url =
        json_u64(story, &["work_id"]).and_then(|id| abs_url(story_url, &format!("/works/{id}")));

    Ok(Chapter {
        url: story_url.clone(),
        name,
        images,
        prev,
        next,
        manga_url,
    })
}

fn build_pixiv_descramble(page: &Value) -> Option<DescrambleSpec> {
    let cols = json_u64(page, &["grid_cols", "gridsize"])
        .and_then(|n| u32::try_from(n).ok())
        .filter(|&n| n > 0)
        .unwrap_or(4);
    let rows = json_u64(page, &["grid_rows", "gridsize"])
        .and_then(|n| u32::try_from(n).ok())
        .filter(|&n| n > 0)
        .unwrap_or(4);
    let tile_width = json_u64(page, &["tile_width"]).and_then(|n| u32::try_from(n).ok());
    let tile_height = json_u64(page, &["tile_height"]).and_then(|n| u32::try_from(n).ok());

    if let Some(order_str) = json_str(page, &["scramble", "tile_order"])
        && let Some(order) = parse_comici_tile_order(order_str, cols, rows)
    {
        return Some(DescrambleSpec::TilePermutation {
            cols,
            rows,
            order,
            tile_width,
            tile_height,
        });
    }
    if let Some(seed) = json_u64(page, &["scramble_seed", "seed"]) {
        let order = seeded_tile_order(seed, cols, rows);
        if !order.is_empty() {
            return Some(DescrambleSpec::TilePermutation {
                cols,
                rows,
                order,
                tile_width,
                tile_height,
            });
        }
    }
    None
}

impl PixivComicSource {
    /// Fetches a `pixiv Comic` homepage, recent-updates, weekly-ranking, category, magazine, or
    /// tag catalog page via public JSON API endpoints.
    ///
    /// # Errors
    ///
    /// Returns [`ScrapeError`] on transport, API, or empty catalog failures.
    pub async fn fetch_catalog(
        &self,
        http: &HttpClient,
        url: &Url,
        kind: UrlKind,
    ) -> Result<CatalogPage, ScrapeError> {
        let segs = path_segments(url);
        let page_num = extract_page_number(url);
        let headers = api_headers(API_REFERER);

        let candidates: Vec<String> = match segs.as_slice() {
            ["rankings" | "ranking", ..] => {
                let label = url
                    .query_pairs()
                    .find(|(k, _)| matches!(k.as_ref(), "label" | "category"))
                    .map(|(_, v)| v.into_owned())
                    .filter(|s| !s.trim().is_empty())
                    .unwrap_or_else(|| DEFAULT_RANKING_LABEL.to_owned());
                let enc = percent_encode_component(&label);
                vec![
                    format!("{API_ORIGIN}/api/app/rankings/weekly/v3?label={enc}"),
                    format!("{API_ORIGIN}/api/app/rankings/popularity?label={enc}"),
                    format!("{API_ORIGIN}/api/app/works/recent_updates/v2?page={page_num}"),
                ]
            }
            ["categories", name, ..] if !name.is_empty() => {
                let enc = percent_encode_component(&percent_decode_lossy(name));
                vec![
                    format!("{API_ORIGIN}/api/app/categories/{enc}/works?page={page_num}"),
                    format!("{API_ORIGIN}/api/app/works/recent_updates/v2?page={page_num}"),
                ]
            }
            ["magazines", id, ..] if !id.is_empty() => {
                vec![
                    format!("{API_ORIGIN}/api/app/magazines/v2/{id}/works?page={page_num}"),
                    format!("{API_ORIGIN}/api/app/works/recent_updates/v2?page={page_num}"),
                ]
            }
            ["tags", tag, ..] if !tag.is_empty() => {
                let enc = percent_encode_component(&percent_decode_lossy(tag));
                vec![
                    format!("{API_ORIGIN}/api/app/tags/{enc}/works/v2?page={page_num}"),
                    format!("{API_ORIGIN}/api/app/works/recent_updates/v2?page={page_num}"),
                ]
            }
            _ => vec![
                format!("{API_ORIGIN}/api/app/works/recent_updates/v2?page={page_num}"),
                format!("{API_ORIGIN}/api/app/top/v8"),
            ],
        };

        let mut last_err: Option<ScrapeError> = None;
        for raw_api in candidates {
            let api_url =
                Url::parse(&raw_api).map_err(|e| ScrapeError::InvalidUrl(e.to_string()))?;
            match http
                .fetch_text_with_headers(&api_url, &headers, "pixiv_comic")
                .await
            {
                Ok(resp) => match parse_catalog_json(&resp.html, url, kind) {
                    Ok(cat) => return Ok(cat),
                    Err(err) => last_err = Some(err),
                },
                Err(err) => {
                    if matches!(
                        err,
                        ScrapeError::Cancelled | ScrapeError::RateLimited { .. }
                    ) {
                        return Err(err);
                    }
                    last_err = Some(err);
                }
            }
        }

        Err(last_err.unwrap_or_else(|| ScrapeError::ApiFailure {
            service: "pixiv_comic".to_owned(),
            url: url.as_str().to_owned(),
            status: None,
            detail: "pixiv Comic catalog API returned no usable works".to_owned(),
        }))
    }

    /// Searches `pixiv Comic` works via the public search v2 JSON API.
    ///
    /// # Errors
    ///
    /// Returns [`ScrapeError`] on transport or API schema failures.
    pub async fn search(
        &self,
        http: &HttpClient,
        query: Option<&str>,
        page_url: &Url,
    ) -> Result<CatalogPage, ScrapeError> {
        let page_num = extract_page_number(page_url);
        let raw_api = match query.map(str::trim).filter(|s| !s.is_empty()) {
            Some(kw) => {
                let enc = percent_encode_component(kw);
                if page_num > 1 {
                    format!("{API_ORIGIN}/api/app/works/search/v2/{enc}?page={page_num}")
                } else {
                    format!("{API_ORIGIN}/api/app/works/search/v2/{enc}")
                }
            }
            None => format!("{API_ORIGIN}/api/app/works/search/v2"),
        };
        let api_url = Url::parse(&raw_api).map_err(|e| ScrapeError::InvalidUrl(e.to_string()))?;
        let headers = api_headers(API_REFERER);
        let resp = http
            .fetch_text_with_headers(&api_url, &headers, "pixiv_comic")
            .await?;
        parse_catalog_json(&resp.html, page_url, UrlKind::SearchPage)
    }

    /// Fetches series metadata (`/api/app/works/v5/{work_id}`) and full chapter listings
    /// (`/api/app/works/{work_id}/episodes/v2`).
    ///
    /// # Errors
    ///
    /// Returns [`ScrapeError`] on transport, API, or missing work metadata failures.
    pub async fn fetch_manga(
        &self,
        http: &HttpClient,
        work_id: &str,
        page_url: &Url,
    ) -> Result<Manga, ScrapeError> {
        let api_url = Url::parse(&format!("{API_ORIGIN}/api/app/works/v5/{work_id}"))
            .map_err(|e| ScrapeError::InvalidUrl(e.to_string()))?;
        let headers = api_headers(API_REFERER);
        let resp = http
            .fetch_text_with_headers(&api_url, &headers, "pixiv_comic")
            .await?;
        let mut manga = parse_work_json(&resp.html, page_url)?;
        if let Ok(episodes) = self.fetch_chapters(http, work_id, page_url).await
            && !episodes.is_empty()
        {
            manga.chapters = episodes;
        }
        Ok(manga)
    }

    /// Fetches the chapter/episode list for `work_id` via `/api/app/works/{work_id}/episodes/v2`.
    ///
    /// # Errors
    ///
    /// Returns [`ScrapeError`] on transport or API error.
    pub async fn fetch_chapters(
        &self,
        http: &HttpClient,
        work_id: &str,
        page_url: &Url,
    ) -> Result<Vec<ChapterRef>, ScrapeError> {
        let api_url = Url::parse(&format!(
            "{API_ORIGIN}/api/app/works/{work_id}/episodes/v2?order=desc"
        ))
        .map_err(|e| ScrapeError::InvalidUrl(e.to_string()))?;
        let headers = api_headers(page_url.as_str());
        let resp = http
            .fetch_text_with_headers(&api_url, &headers, "pixiv_comic")
            .await?;
        parse_episodes_json(&resp.html, page_url)
    }

    /// Fetches page images and descramble specs for a single episode via
    /// `/api/app/episodes/{story_id}/read_v4`.
    ///
    /// # Errors
    ///
    /// Returns [`ScrapeError`] on paywall/lock, API failure, or missing pages.
    pub async fn fetch_pages(
        &self,
        http: &HttpClient,
        story_id: &str,
        story_url: &Url,
    ) -> Result<Chapter, ScrapeError> {
        let api_url = Url::parse(&format!("{API_ORIGIN}/api/app/episodes/{story_id}/read_v4"))
            .map_err(|e| ScrapeError::InvalidUrl(e.to_string()))?;
        let headers = api_headers(story_url.as_str());
        let resp = http
            .fetch_text_with_headers(&api_url, &headers, "pixiv_comic")
            .await?;
        parse_story_viewer_json(&resp.html, story_url)
    }
}

#[async_trait]
impl Source for PixivComicSource {
    fn id(&self) -> &'static str {
        "pixiv_comic"
    }

    fn metadata(&self) -> AdapterMetadata {
        AdapterMetadata {
            id: "pixiv_comic",
            name: "pixiv Comic",
            version: "1.1.0",
            domains: DOMAINS,
            auth_support: AdapterAuthSupport::OptionalUserSession,
            strategies: &[
                ExtractionStrategyKind::SiteAdapter,
                ExtractionStrategyKind::StructuredDataAndApi,
            ],
            known_limitations: &[
                "Uses public pixiv Comic JSON API with X-Requested-With: pixivcomic header",
            ],
        }
    }

    fn matches(&self, url: &Url) -> bool {
        host_in_domains(url, DOMAINS)
    }

    async fn resolve(&self, http: &HttpClient, url: &Url) -> Result<Resolved, ScrapeError> {
        let kind = classify_url(url);

        if let Some(work_id) = extract_work_id(url) {
            let manga = self.fetch_manga(http, &work_id, url).await?;
            return Ok(Resolved::Manga(Box::new(manga)));
        }

        if kind == UrlKind::ChapterPage {
            let chapter = self.chapter(http, url).await?;
            let ch_ref = ChapterRef::simple(
                url.clone(),
                chapter.name.clone(),
                extract_episode_number_jp(&chapter.name),
            );
            let mut manga = Manga::minimal(
                chapter.manga_url.unwrap_or_else(|| url.clone()),
                SiteId::known("pixiv_comic"),
                chapter.name,
                None,
                vec![ch_ref.clone()],
            );
            manga.language = Some("ja".to_owned());
            return Ok(Resolved::Chapter {
                manga: Box::new(manga),
                at: Box::new(ch_ref),
            });
        }

        if kind == UrlKind::SearchPage {
            let query = extract_search_query(url);
            let cat = self.search(http, query.as_deref(), url).await?;
            return Ok(Resolved::Catalog(Box::new(cat)));
        }

        let cat = self.fetch_catalog(http, url, kind).await?;
        Ok(Resolved::Catalog(Box::new(cat)))
    }

    async fn chapter(&self, http: &HttpClient, url: &Url) -> Result<Chapter, ScrapeError> {
        let story_id = extract_story_id(url).ok_or_else(|| ScrapeError::NotRecognized {
            url: url.clone(),
            reason: "missing_pixiv_comic_story_id",
        })?;
        self.fetch_pages(http, &story_id, url).await
    }
}
