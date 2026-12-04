//! Dedicated `MangaDex` adapter backed by the documented `MangaDex` REST API v5.
//!
//! All `mangadex.org` URLs are translated directly to `https://api.mangadex.org` requests before
//! any HTML fetch is attempted. This avoids client-side SPA limitations and bypasses ISP-level
//! SNI/TLS blocks that affect the `mangadex.org` web frontend while `api.mangadex.org` remains
//! accessible.

use std::collections::{BTreeSet, HashMap};

use async_trait::async_trait;
use serde::Deserialize;
use url::Url;

use crate::error::ScrapeError;
use crate::http::HttpClient;
use crate::model::{
    CatalogEntry, CatalogPage, Chapter, ChapterAccessState, ChapterRef, Manga, NavLink, PageImage,
    PaginationInfo, Resolved, SiteId,
};
use crate::parse::filters::{
    CatalogFilterQuery, FilterAxis, FilterAxisKind, FilterOptionItem, FilterTagOption,
    SiteFilterSchema, UnhandledFilterMask,
};
use crate::recognize::UrlKind;
use crate::source::Source;

/// Official `MangaDex` REST API v5 origin.
pub const API_BASE: &str = "https://api.mangadex.org";

/// Official `MangaDex` cover image CDN origin.
pub const UPLOADS_BASE: &str = "https://uploads.mangadex.org";

/// User-Agent sent to `MangaDex` API endpoints per API documentation guidelines.
const MANGADEX_USER_AGENT: &str = concat!(
    "RtMaga/",
    env!("CARGO_PKG_VERSION"),
    " (+https://github.com/DUXGVEB/Rt-Maga)"
);

/// Page size for catalog and search listings.
const CATALOG_LIMIT: u32 = 24;

/// Maximum chapter feed pages fetched per manga detail request (`500 * 40 = 20_000` chapters).
const MAX_FEED_PAGES: u32 = 40;

/// Bounded concurrency for multi-page `MangaDex` chapter feed fetches so upstream rate limits
/// (`~5 req/s`) are respected even on very long multilingual series.
const FEED_PAGE_CONCURRENCY: usize = 4;

/// Dedicated source adapter for `MangaDex` (`mangadex.org` and `api.mangadex.org`).
#[derive(Debug, Default, Clone, Copy)]
pub struct MangaDexSource;

/// Returns `true` if `host_lower` belongs to `MangaDex`.
#[must_use]
pub fn is_mangadex_host(host_lower: &str) -> bool {
    matches!(
        host_lower,
        "mangadex.org" | "www.mangadex.org" | "api.mangadex.org"
    )
}

/// Upgrades known resized thumbnail cover URLs (e.g. `.256.jpg` / `.512.jpg`) to their
/// true full-resolution original artwork URL.
#[must_use]
pub fn upgrade_original_cover_url(raw: &str) -> Option<String> {
    let mut parsed = Url::parse(raw).ok()?;
    let host = parsed.host_str()?.to_ascii_lowercase();
    if host == "uploads.mangadex.org" && parsed.path().starts_with("/covers/") {
        let path = parsed.path().to_owned();
        if let Some(stripped) = path
            .strip_suffix(".256.jpg")
            .or_else(|| path.strip_suffix(".512.jpg"))
        {
            parsed.set_path(stripped);
            return Some(parsed.into());
        }
    }
    None
}

/// Classifies a `MangaDex` URL into its semantic [`UrlKind`], returning `None` for other sites.
#[must_use]
pub fn classify_url(url: &Url) -> Option<UrlKind> {
    let host = url.host_str()?.to_ascii_lowercase();
    if host == "uploads.mangadex.org" {
        return Some(UrlKind::ImageUrl);
    }
    if !is_mangadex_host(&host) {
        return None;
    }

    let segments: Vec<&str> = url
        .path_segments()
        .map(|s| s.filter(|p| !p.is_empty()).collect())
        .unwrap_or_default();

    if host == "api.mangadex.org" {
        return Some(match segments.as_slice() {
            ["manga", id, ..] if is_uuid(id) => UrlKind::MangaDetail,
            ["chapter", id, ..] | ["at-home", "server", id, ..] if is_uuid(id) => {
                UrlKind::ChapterPage
            }
            ["manga"] => {
                if query_param(url, "title").is_some() {
                    UrlKind::SearchPage
                } else {
                    UrlKind::CatalogPage
                }
            }
            _ => UrlKind::ApiEndpoint,
        });
    }

    if query_param(url, "q").is_some() || query_param(url, "title").is_some() {
        return Some(UrlKind::SearchPage);
    }

    Some(match segments.as_slice() {
        [] => UrlKind::WebsiteHome,
        ["title" | "manga", id, ..] if is_uuid(id) => UrlKind::MangaDetail,
        ["chapter", id, ..] if is_uuid(id) => UrlKind::ChapterPage,
        ["search"] => UrlKind::SearchPage,
        ["titles" | "tag" | "group" | "author" | "list", ..] => UrlKind::CatalogPage,
        _ => UrlKind::UnsupportedUrl,
    })
}

/// Validates a canonical hyphenated UUID (36 ASCII characters: `8-4-4-4-12`).
#[must_use]
pub fn is_uuid(s: &str) -> bool {
    if s.len() != 36 {
        return false;
    }
    let bytes = s.as_bytes();
    for (idx, &b) in bytes.iter().enumerate() {
        if matches!(idx, 8 | 13 | 18 | 23) {
            if b != b'-' {
                return false;
            }
        } else if !b.is_ascii_hexdigit() {
            return false;
        }
    }
    true
}

fn query_param(url: &Url, key: &str) -> Option<String> {
    url.query_pairs()
        .find(|(k, _)| k.eq_ignore_ascii_case(key))
        .map(|(_, v)| v.trim().to_owned())
        .filter(|v| !v.is_empty())
}

fn page_number_from_url(url: &Url) -> u32 {
    if let Some(p) = query_param(url, "page").and_then(|v| v.parse::<u32>().ok()) {
        return p.max(1);
    }
    if let Some(offset) = query_param(url, "offset").and_then(|v| v.parse::<u32>().ok()) {
        return (offset / CATALOG_LIMIT) + 1;
    }
    1
}

fn extract_manga_uuid(url: &Url) -> Option<String> {
    let segs: Vec<&str> = url.path_segments()?.filter(|s| !s.is_empty()).collect();
    match segs.as_slice() {
        ["title" | "manga", id, ..] if is_uuid(id) => Some((*id).to_ascii_lowercase()),
        _ => None,
    }
}

fn extract_chapter_uuid(url: &Url) -> Option<String> {
    let segs: Vec<&str> = url.path_segments()?.filter(|s| !s.is_empty()).collect();
    match segs.as_slice() {
        ["chapter", id, ..] | ["at-home", "server", id, ..] if is_uuid(id) => {
            Some((*id).to_ascii_lowercase())
        }
        _ => None,
    }
}

fn extract_tag_uuid(url: &Url) -> Option<String> {
    let segs: Vec<&str> = url.path_segments()?.filter(|s| !s.is_empty()).collect();
    match segs.as_slice() {
        ["tag", id, ..] if is_uuid(id) => Some((*id).to_ascii_lowercase()),
        _ => None,
    }
}

fn canonical_manga_url(id: &str) -> Result<Url, ScrapeError> {
    Url::parse(&format!("https://mangadex.org/title/{id}"))
        .map_err(|e| ScrapeError::InvalidUrl(e.to_string()))
}

fn canonical_chapter_url(id: &str) -> Result<Url, ScrapeError> {
    Url::parse(&format!("https://mangadex.org/chapter/{id}"))
        .map_err(|e| ScrapeError::InvalidUrl(e.to_string()))
}

#[derive(Debug, Deserialize)]
struct MdResponse<T> {
    result: String,
    data: T,
    #[serde(default)]
    total: Option<u32>,
    #[serde(default)]
    limit: Option<u32>,
    #[serde(default)]
    offset: Option<u32>,
}

#[derive(Debug, Deserialize)]
struct MdEntity<A> {
    id: String,
    #[serde(default)]
    attributes: A,
    #[serde(default)]
    relationships: Vec<MdRelationship>,
}

#[derive(Debug, Deserialize)]
struct MdRelationship {
    #[serde(rename = "type")]
    rel_type: String,
    id: String,
    #[serde(default)]
    attributes: Option<serde_json::Value>,
}

#[derive(Debug, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
struct MdMangaAttrs {
    #[serde(default)]
    title: HashMap<String, String>,
    #[serde(default)]
    alt_titles: Vec<HashMap<String, String>>,
    #[serde(default)]
    description: HashMap<String, String>,
    #[serde(default)]
    status: Option<String>,
    #[serde(default)]
    last_chapter: Option<String>,
    #[serde(default)]
    updated_at: Option<String>,
    #[serde(default)]
    original_language: Option<String>,
    #[serde(default)]
    content_rating: Option<String>,
    #[serde(default)]
    available_translated_languages: Vec<Option<String>>,
    #[serde(default)]
    tags: Vec<MdTag>,
}

#[derive(Debug, Deserialize)]
struct MdTag {
    #[serde(default)]
    attributes: MdTagAttrs,
}

#[derive(Debug, Default, Deserialize)]
struct MdTagAttrs {
    #[serde(default)]
    name: HashMap<String, String>,
    #[serde(default)]
    group: Option<String>,
}

#[derive(Debug, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
struct MdChapterAttrs {
    #[serde(default)]
    volume: Option<String>,
    #[serde(default)]
    chapter: Option<String>,
    #[serde(default)]
    title: Option<String>,
    #[serde(default)]
    translated_language: Option<String>,
    #[serde(default)]
    publish_at: Option<String>,
    #[serde(default)]
    external_url: Option<String>,
    #[serde(default)]
    pages: u32,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct MdAtHomeResponse {
    result: String,
    base_url: String,
    chapter: MdAtHomeChapter,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct MdAtHomeChapter {
    hash: String,
    #[serde(default)]
    data: Vec<String>,
    #[serde(default)]
    data_saver: Vec<String>,
}

fn pick_localized(map: &HashMap<String, String>, preferred: &[&str]) -> Option<String> {
    for lang in preferred {
        if let Some(val) = map.get(*lang).map(|s| s.trim()).filter(|s| !s.is_empty()) {
            return Some(val.to_owned());
        }
    }
    let mut keys: Vec<&String> = map.keys().collect();
    keys.sort();
    for key in keys {
        if let Some(val) = map.get(key).map(|s| s.trim()).filter(|s| !s.is_empty()) {
            return Some(val.to_owned());
        }
    }
    None
}

fn extract_cover_url(
    manga_id: &str,
    relationships: &[MdRelationship],
    size_suffix: &str,
) -> Option<Url> {
    let filename = relationships.iter().find_map(|rel| {
        if rel.rel_type != "cover_art" {
            return None;
        }
        rel.attributes
            .as_ref()?
            .get("fileName")?
            .as_str()
            .map(str::trim)
            .filter(|s| !s.is_empty())
    })?;
    Url::parse(&format!(
        "{UPLOADS_BASE}/covers/{manga_id}/{filename}{size_suffix}"
    ))
    .ok()
}

fn extract_rel_names(relationships: &[MdRelationship], rel_type: &str) -> Vec<String> {
    let mut out = Vec::new();
    for rel in relationships {
        if rel.rel_type != rel_type {
            continue;
        }
        if let Some(name) = rel
            .attributes
            .as_ref()
            .and_then(|a| a.get("name"))
            .and_then(|v| v.as_str())
            .map(str::trim)
            .filter(|s| !s.is_empty())
            && !out
                .iter()
                .any(|existing: &String| existing.eq_ignore_ascii_case(name))
        {
            out.push(name.to_owned());
        }
    }
    out
}

fn split_genres_and_tags(tags: &[MdTag]) -> (Vec<String>, Vec<String>) {
    let mut genres = Vec::new();
    let mut other_tags = Vec::new();
    for tag in tags {
        let Some(raw_name) = pick_localized(&tag.attributes.name, &["en", "vi"]) else {
            continue;
        };
        let Some(name) = crate::parse::meta::sanitize_tag_label(&raw_name) else {
            continue;
        };
        if tag.attributes.group.as_deref() == Some("genre") {
            if !genres.contains(&name) {
                genres.push(name);
            }
        } else if !other_tags.contains(&name) {
            other_tags.push(name);
        }
    }
    (genres, other_tags)
}

fn collect_alt_titles(
    alt_maps: &[HashMap<String, String>],
    primary: &str,
    orig_lang: Option<&str>,
) -> (Vec<String>, Option<String>) {
    let mut alts = Vec::new();
    let mut original_title = None;
    for map in alt_maps {
        if original_title.is_none()
            && let Some(ol) = orig_lang
            && let Some(val) = map.get(ol).map(|s| s.trim()).filter(|s| !s.is_empty())
        {
            original_title = Some(val.to_owned());
        }
        let mut keys: Vec<&String> = map.keys().collect();
        keys.sort();
        for key in keys {
            if let Some(val) = map.get(key).map(|s| s.trim()).filter(|s| !s.is_empty())
                && !val.eq_ignore_ascii_case(primary)
                && !alts.iter().any(|a: &String| a.eq_ignore_ascii_case(val))
                && alts.len() < 12
            {
                alts.push(val.to_owned());
            }
        }
    }
    (alts, original_title)
}

/// Parses a `MangaDex` `/manga/{id}` JSON response into a [`Manga`] (with empty chapters until feed is merged).
///
/// # Errors
///
/// Returns [`ScrapeError::ApiFailure`] if the JSON structure or `result` field is invalid.
pub fn parse_manga_detail_json(body: &str, request_url: &Url) -> Result<Manga, ScrapeError> {
    let resp: MdResponse<MdEntity<MdMangaAttrs>> =
        serde_json::from_str(body).map_err(|e| ScrapeError::ApiFailure {
            service: "mangadex".to_owned(),
            url: request_url.as_str().to_owned(),
            status: None,
            detail: format!("invalid manga detail json: {e}"),
        })?;

    if resp.result != "ok" {
        return Err(ScrapeError::ApiFailure {
            service: "mangadex".to_owned(),
            url: request_url.as_str().to_owned(),
            status: None,
            detail: format!("unexpected MangaDex result status '{}'", resp.result),
        });
    }

    let entity = resp.data;
    let id = entity.id;
    let url = canonical_manga_url(&id)?;
    let title = pick_localized(&entity.attributes.title, &["en", "vi", "ja-ro", "ja"]).ok_or_else(
        || ScrapeError::MissingMetadata {
            url: url.as_str().to_owned(),
            detail: "MangaDex manga payload contained no title".to_owned(),
        },
    )?;

    let (alt_titles, original_title) = collect_alt_titles(
        &entity.attributes.alt_titles,
        &title,
        entity.attributes.original_language.as_deref(),
    );
    let description = pick_localized(&entity.attributes.description, &["vi", "en", "ja"]);
    let cover = extract_cover_url(&id, &entity.relationships, ".512.jpg");
    let authors = extract_rel_names(&entity.relationships, "author");
    let artists = extract_rel_names(&entity.relationships, "artist");
    let (genres, tags) = split_genres_and_tags(&entity.attributes.tags);
    let mut available_languages: Vec<String> = entity
        .attributes
        .available_translated_languages
        .into_iter()
        .flatten()
        .filter(|s| !s.trim().is_empty())
        .collect::<BTreeSet<_>>()
        .into_iter()
        .collect();
    available_languages.sort();

    let age_rating = normalize_mangadex_content_rating(entity.attributes.content_rating.as_deref());

    Ok(Manga {
        canonical_url: Some(url.clone()),
        url,
        site: SiteId::known("mangadex"),
        title,
        cover,
        chapters: Vec::new(),
        source_id: Some(format!("mangadex:{id}")),
        alt_titles,
        original_title,
        authors,
        artists,
        description,
        genres,
        tags,
        status: entity.attributes.status,
        translation_status: None,
        language: entity.attributes.original_language,
        available_languages,
        chapter_count: None,
        age_rating,
        scanlation_group: None,
    })
}

/// Parses a `MangaDex` `/manga/{id}/feed` JSON response into `(chapters, total_reported)`.
///
/// # Errors
///
/// Returns [`ScrapeError::ApiFailure`] if the JSON structure is malformed.
pub fn parse_chapter_feed_json(
    body: &str,
    request_url: &Url,
) -> Result<(Vec<ChapterRef>, u32), ScrapeError> {
    let resp: MdResponse<Vec<MdEntity<MdChapterAttrs>>> =
        serde_json::from_str(body).map_err(|e| ScrapeError::ApiFailure {
            service: "mangadex".to_owned(),
            url: request_url.as_str().to_owned(),
            status: None,
            detail: format!("invalid chapter feed json: {e}"),
        })?;

    if resp.result != "ok" {
        return Err(ScrapeError::ApiFailure {
            service: "mangadex".to_owned(),
            url: request_url.as_str().to_owned(),
            status: None,
            detail: format!("unexpected MangaDex feed result '{}'", resp.result),
        });
    }

    let mut chapters = Vec::new();
    for item in resp.data {
        // Skip chapters hosted only on external paywalled websites with 0 readable MangaDex pages.
        if item.attributes.external_url.is_some() && item.attributes.pages == 0 {
            continue;
        }
        let Ok(ch_url) = canonical_chapter_url(&item.id) else {
            continue;
        };
        let num_str = item.attributes.chapter.as_deref().map(str::trim);
        let number = num_str.and_then(|s| s.parse::<f32>().ok());
        let title_part = item
            .attributes
            .title
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty());

        let base_label = match (num_str.filter(|s| !s.is_empty()), title_part) {
            (Some(n), Some(t)) => format!("Chapter {n} - {t}"),
            (Some(n), None) => format!("Chapter {n}"),
            (None, Some(t)) => t.to_owned(),
            (None, None) => "Oneshot".to_owned(),
        };

        let groups = extract_rel_names(&item.relationships, "scanlation_group");
        let scanlation_group = (!groups.is_empty()).then(|| groups.join(", "));

        chapters.push(ChapterRef {
            url: ch_url,
            name: base_label,
            number,
            volume: item.attributes.volume.filter(|v| !v.trim().is_empty()),
            published_at: item
                .attributes
                .publish_at
                .map(|ts| ts.chars().take(10).collect()),
            language: item
                .attributes
                .translated_language
                .filter(|l| !l.trim().is_empty()),
            source_id: Some(format!("mangadex:{}", item.id)),
            access_state: ChapterAccessState::Free,
            scanlation_group,
            wait_free_at: None,
        });
    }

    let total = resp
        .total
        .unwrap_or_else(|| u32::try_from(chapters.len()).unwrap_or(u32::MAX));
    Ok((chapters, total))
}

fn map_mangadex_catalog_entry(item: MdEntity<MdMangaAttrs>) -> Option<CatalogEntry> {
    let detail_url = canonical_manga_url(&item.id).ok()?;
    let title = pick_localized(&item.attributes.title, &["en", "vi", "ja-ro", "ja"])?;
    let (alt_titles, _) = collect_alt_titles(
        &item.attributes.alt_titles,
        &title,
        item.attributes.original_language.as_deref(),
    );
    let cover = extract_cover_url(&item.id, &item.relationships, ".256.jpg");
    let (mut genres, other_tags) = split_genres_and_tags(&item.attributes.tags);
    for tag in other_tags {
        if !genres.iter().any(|g| g.eq_ignore_ascii_case(&tag)) {
            genres.push(tag);
        }
    }
    let raw_last_ch = item
        .attributes
        .last_chapter
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty());
    let latest_chapter = raw_last_ch.map(|c| format!("Ch. {c}"));
    let chapter_count = parse_mangadex_last_chapter(raw_last_ch);
    let updated_at = item
        .attributes
        .updated_at
        .as_deref()
        .map(str::trim)
        .filter(|s| s.len() >= 10)
        .map(|s| s.chars().take(10).collect());
    Some(CatalogEntry {
        url: detail_url,
        title,
        alt_titles,
        cover,
        latest_chapter,
        status: item.attributes.status,
        genres,
        source_id: Some(format!("mangadex:{}", item.id)),
        chapter_count,
        updated_at,
    })
}

/// Parses a `MangaDex` `/manga` collection JSON response into a [`CatalogPage`].
///
/// # Errors
///
/// Returns [`ScrapeError::ApiFailure`] if the JSON payload is invalid.
pub fn parse_catalog_json(
    body: &str,
    submitted_url: &Url,
    url_kind: UrlKind,
    query: Option<String>,
) -> Result<CatalogPage, ScrapeError> {
    let resp: MdResponse<Vec<MdEntity<MdMangaAttrs>>> =
        serde_json::from_str(body).map_err(|e| ScrapeError::ApiFailure {
            service: "mangadex".to_owned(),
            url: submitted_url.as_str().to_owned(),
            status: None,
            detail: format!("invalid catalog json: {e}"),
        })?;

    if resp.result != "ok" {
        return Err(ScrapeError::ApiFailure {
            service: "mangadex".to_owned(),
            url: submitted_url.as_str().to_owned(),
            status: None,
            detail: format!("unexpected MangaDex catalog result '{}'", resp.result),
        });
    }

    let entries: Vec<CatalogEntry> = resp
        .data
        .into_iter()
        .filter_map(map_mangadex_catalog_entry)
        .collect();

    let limit = resp.limit.unwrap_or(CATALOG_LIMIT).max(1);
    let offset = resp.offset.unwrap_or(0);
    let current_page = (offset / limit) + 1;
    let total_pages = resp.total.map(|tot| tot.div_ceil(limit).max(1));

    let prev_url = if current_page > 1 {
        build_browse_page_url(submitted_url, current_page - 1, query.as_deref())
    } else {
        None
    };
    let next_url = if total_pages.is_none_or(|tp| current_page < tp) && !entries.is_empty() {
        build_browse_page_url(submitted_url, current_page + 1, query.as_deref())
    } else {
        None
    };
    let page_url_template = build_browse_page_url(submitted_url, 2, query.as_deref())
        .and_then(|u| crate::parse::pagination::template_from_numbered_url(&u));

    let page_title = match &query {
        Some(q) => format!("MangaDex Search: {q}"),
        None if url_kind == UrlKind::WebsiteHome => "MangaDex — Latest Updates".to_owned(),
        None => "MangaDex Catalog".to_owned(),
    };

    Ok(CatalogPage {
        url: submitted_url.clone(),
        site: SiteId::known("mangadex"),
        site_name: "MangaDex".to_owned(),
        title: page_title,
        url_kind,
        query,
        search_url_template: Some("https://mangadex.org/search?q={query}".to_owned()),
        entries,
        categories: mangadex_categories(),
        pagination: PaginationInfo {
            current_page,
            total_pages,
            prev_url,
            next_url,
            page_url_template,
        },
        filter_schema: mangadex_filter_schema(),
    })
}

fn parse_mangadex_last_chapter(raw: Option<&str>) -> Option<u32> {
    let n = raw?.parse::<f32>().ok()?;
    if !n.is_finite() || n < 0.0 {
        return None;
    }
    #[expect(
        clippy::as_conversions,
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        reason = "clamped finite non-negative MangaDex lastChapter number"
    )]
    Some(n.floor().min(f32::from(u16::MAX)) as u32)
}

fn build_browse_page_url(base: &Url, page: u32, query: Option<&str>) -> Option<Url> {
    let mut url = if let Some(q) = query {
        let mut u = Url::parse("https://mangadex.org/search").ok()?;
        u.query_pairs_mut().append_pair("q", q);
        u
    } else if base
        .host_str()
        .is_some_and(|h| h.eq_ignore_ascii_case("api.mangadex.org"))
    {
        Url::parse("https://mangadex.org/titles/latest").ok()?
    } else {
        let mut u = base.clone();
        let kept: Vec<(String, String)> = u
            .query_pairs()
            .filter(|(k, _)| k != "page" && k != "offset")
            .map(|(k, v)| (k.into_owned(), v.into_owned()))
            .collect();
        u.query_pairs_mut().clear().extend_pairs(kept);
        u
    };
    if page > 1 {
        url.query_pairs_mut().append_pair("page", &page.to_string());
    }
    Some(url)
}

fn mangadex_categories() -> Vec<NavLink> {
    [
        (
            "Latest Updates",
            "https://mangadex.org/titles/latest",
            UrlKind::CatalogPage,
        ),
        (
            "Popular",
            "https://mangadex.org/titles?order=followedCount",
            UrlKind::CatalogPage,
        ),
        (
            "Top Rated",
            "https://mangadex.org/titles?order=rating",
            UrlKind::CatalogPage,
        ),
        (
            "Recently Added",
            "https://mangadex.org/titles/recent",
            UrlKind::CatalogPage,
        ),
    ]
    .into_iter()
    .filter_map(|(label, href, kind)| {
        Some(NavLink {
            label: label.to_owned(),
            url: Url::parse(href).ok()?,
            kind,
        })
    })
    .collect()
}

/// Parses a `MangaDex` `/at-home/server/{chapterId}` response into ordered [`PageImage`] entries.
///
/// # Errors
///
/// Returns [`ScrapeError::ApiFailure`] or [`ScrapeError::MissingImages`] on invalid/empty payloads.
pub fn parse_at_home_json(
    body: &str,
    chapter_url: &Url,
    request_url: &Url,
) -> Result<Vec<PageImage>, ScrapeError> {
    let resp: MdAtHomeResponse =
        serde_json::from_str(body).map_err(|e| ScrapeError::ApiFailure {
            service: "mangadex".to_owned(),
            url: request_url.as_str().to_owned(),
            status: None,
            detail: format!("invalid at-home server json: {e}"),
        })?;

    if resp.result != "ok" {
        return Err(ScrapeError::ApiFailure {
            service: "mangadex".to_owned(),
            url: request_url.as_str().to_owned(),
            status: None,
            detail: format!("at-home server returned result '{}'", resp.result),
        });
    }

    let base = resp.base_url.trim_end_matches('/');
    let hash = resp.chapter.hash.trim();
    if base.is_empty() || hash.is_empty() {
        return Err(ScrapeError::MissingImages {
            url: chapter_url.clone(),
        });
    }

    let referer = Url::parse("https://mangadex.org/").unwrap_or_else(|_| chapter_url.clone());
    let mut images = Vec::new();
    let (files, primary_mode) = if resp.chapter.data.is_empty() {
        (&resp.chapter.data_saver, "data-saver")
    } else {
        (&resp.chapter.data, "data")
    };

    for (idx, file) in files.iter().enumerate() {
        let Ok(primary_url) = Url::parse(&format!("{base}/{primary_mode}/{hash}/{file}")) else {
            continue;
        };
        let mut fallbacks = Vec::new();
        if primary_mode == "data"
            && let Some(saver_file) = resp.chapter.data_saver.get(idx)
            && let Ok(fb) = Url::parse(&format!("{base}/data-saver/{hash}/{saver_file}"))
        {
            fallbacks.push(fb);
        }
        images.push(PageImage::simple(primary_url, fallbacks, referer.clone()));
    }

    if images.is_empty() {
        return Err(ScrapeError::MissingImages {
            url: chapter_url.clone(),
        });
    }
    Ok(images)
}

fn normalize_mangadex_content_rating(raw: Option<&str>) -> Option<String> {
    let trimmed = raw?.trim().to_ascii_lowercase();
    if trimmed.is_empty() {
        return None;
    }
    Some(if trimmed == "pornographic" {
        "18+".to_owned()
    } else {
        trimmed
    })
}

fn cmp_opt_str_last(a: Option<&str>, b: Option<&str>) -> std::cmp::Ordering {
    match (a, b) {
        (Some(sa), Some(sb)) => sa.cmp(sb),
        (Some(_), None) => std::cmp::Ordering::Less,
        (None, Some(_)) => std::cmp::Ordering::Greater,
        (None, None) => std::cmp::Ordering::Equal,
    }
}

/// Sorts `MangaDex` chapters in stable ascending reading order: numeric chapter ascending,
/// then `published_at` ascending, then language and canonical URL as deterministic tiebreakers.
pub fn sort_mangadex_chapters(chapters: &mut [ChapterRef]) {
    chapters.sort_by(|a, b| match (a.number, b.number) {
        (Some(na), Some(nb)) => na
            .partial_cmp(&nb)
            .unwrap_or(std::cmp::Ordering::Equal)
            .then_with(|| cmp_opt_str_last(a.published_at.as_deref(), b.published_at.as_deref()))
            .then_with(|| a.language.cmp(&b.language))
            .then_with(|| a.url.as_str().cmp(b.url.as_str())),
        (Some(_), None) => std::cmp::Ordering::Less,
        (None, Some(_)) => std::cmp::Ordering::Greater,
        (None, None) => cmp_opt_str_last(a.published_at.as_deref(), b.published_at.as_deref())
            .then_with(|| a.language.cmp(&b.language))
            .then_with(|| a.url.as_str().cmp(b.url.as_str())),
    });
}

/// Extracts `(prev_chapter_url, next_chapter_url)` adjacent to `current_ch_id` from a `MangaDex`
/// `/manga/{id}/aggregate` JSON payload.
#[must_use]
pub fn parse_aggregate_neighbors(body: &str, current_ch_id: &str) -> (Option<Url>, Option<Url>) {
    let Ok(val) = serde_json::from_str::<serde_json::Value>(body) else {
        return (None, None);
    };
    if val.get("result").and_then(serde_json::Value::as_str) != Some("ok") {
        return (None, None);
    }
    let Some(volumes) = val.get("volumes") else {
        return (None, None);
    };

    let mut entries: Vec<(Option<f32>, String, String, Vec<String>)> = Vec::new();
    let collect_chapters =
        |chapters_val: &serde_json::Value,
         out: &mut Vec<(Option<f32>, String, String, Vec<String>)>| {
            let iter: Vec<&serde_json::Value> = match chapters_val {
                serde_json::Value::Object(map) => map.values().collect(),
                serde_json::Value::Array(arr) => arr.iter().collect(),
                _ => Vec::new(),
            };
            for ch in iter {
                let Some(id) = ch.get("id").and_then(serde_json::Value::as_str) else {
                    continue;
                };
                if !is_uuid(id) {
                    continue;
                }
                let ch_label = ch
                    .get("chapter")
                    .and_then(serde_json::Value::as_str)
                    .unwrap_or("")
                    .trim()
                    .to_owned();
                let ch_num = ch_label.parse::<f32>().ok().filter(|n| n.is_finite());
                let others: Vec<String> = ch
                    .get("others")
                    .and_then(serde_json::Value::as_array)
                    .map(|arr| {
                        arr.iter()
                            .filter_map(serde_json::Value::as_str)
                            .map(str::to_ascii_lowercase)
                            .collect()
                    })
                    .unwrap_or_default();
                out.push((ch_num, ch_label, id.to_ascii_lowercase(), others));
            }
        };

    match volumes {
        serde_json::Value::Object(vmap) => {
            for vol in vmap.values() {
                if let Some(ch_val) = vol.get("chapters") {
                    collect_chapters(ch_val, &mut entries);
                }
            }
        }
        serde_json::Value::Array(varr) => {
            for vol in varr {
                if let Some(ch_val) = vol.get("chapters") {
                    collect_chapters(ch_val, &mut entries);
                }
            }
        }
        _ => return (None, None),
    }

    entries.sort_by(|a, b| match (a.0, b.0) {
        (Some(na), Some(nb)) => na
            .partial_cmp(&nb)
            .unwrap_or(std::cmp::Ordering::Equal)
            .then_with(|| a.1.cmp(&b.1))
            .then_with(|| a.2.cmp(&b.2)),
        (Some(_), None) => std::cmp::Ordering::Less,
        (None, Some(_)) => std::cmp::Ordering::Greater,
        (None, None) => a.1.cmp(&b.1).then_with(|| a.2.cmp(&b.2)),
    });

    let target = current_ch_id.to_ascii_lowercase();
    let Some(idx) = entries
        .iter()
        .position(|(_, _, id, others)| id == &target || others.iter().any(|o| o == &target))
    else {
        return (None, None);
    };

    let prev = idx
        .checked_sub(1)
        .and_then(|i| entries.get(i))
        .and_then(|(_, _, id, _)| canonical_chapter_url(id).ok());
    let next = entries
        .get(idx + 1)
        .and_then(|(_, _, id, _)| canonical_chapter_url(id).ok());
    (prev, next)
}

struct ChapterMetaExt {
    parent_id: Option<String>,
    name: String,
    number: Option<f32>,
    translated_lang: Option<String>,
}

fn parse_chapter_meta_ext(body: &str, request_url: &Url) -> Result<ChapterMetaExt, ScrapeError> {
    let resp: MdResponse<MdEntity<MdChapterAttrs>> =
        serde_json::from_str(body).map_err(|e| ScrapeError::ApiFailure {
            service: "mangadex".to_owned(),
            url: request_url.as_str().to_owned(),
            status: None,
            detail: format!("invalid chapter metadata json: {e}"),
        })?;

    let parent_id = resp
        .data
        .relationships
        .iter()
        .find(|r| r.rel_type == "manga")
        .map(|r| r.id.clone());

    let num_str = resp.data.attributes.chapter.as_deref().map(str::trim);
    let number = num_str.and_then(|s| s.parse::<f32>().ok());
    let title = resp
        .data
        .attributes
        .title
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty());
    let name = match (num_str.filter(|s| !s.is_empty()), title) {
        (Some(n), Some(t)) => format!("Chapter {n} - {t}"),
        (Some(n), None) => format!("Chapter {n}"),
        (None, Some(t)) => t.to_owned(),
        (None, None) => "Chapter".to_owned(),
    };
    let translated_lang = resp
        .data
        .attributes
        .translated_language
        .filter(|l| !l.trim().is_empty());
    Ok(ChapterMetaExt {
        parent_id,
        name,
        number,
        translated_lang,
    })
}

/// Extracts `(parent_manga_uuid, chapter_label, chapter_number)` from a `MangaDex`
/// `/chapter/{id}?includes[]=manga` JSON response.
///
/// # Errors
///
/// Returns [`ScrapeError::ApiFailure`] if the JSON structure is malformed.
pub fn parse_chapter_meta_json(
    body: &str,
    request_url: &Url,
) -> Result<(Option<String>, String, Option<f32>), ScrapeError> {
    let meta = parse_chapter_meta_ext(body, request_url)?;
    Ok((meta.parent_id, meta.name, meta.number))
}

impl MangaDexSource {
    fn build_feed_url(id: &str, offset: u32) -> Result<Url, ScrapeError> {
        let mut feed_url = Url::parse(&format!("{API_BASE}/manga/{id}/feed"))
            .map_err(|e| ScrapeError::InvalidUrl(e.to_string()))?;
        feed_url
            .query_pairs_mut()
            .append_pair("limit", "500")
            .append_pair("offset", &offset.to_string())
            .append_pair("includes[]", "scanlation_group")
            .append_pair("order[volume]", "asc")
            .append_pair("order[chapter]", "asc")
            .append_pair("contentRating[]", "safe")
            .append_pair("contentRating[]", "suggestive")
            .append_pair("contentRating[]", "erotica")
            .append_pair("contentRating[]", "pornographic")
            .append_pair("includeEmptyPages", "0");
        Ok(feed_url)
    }

    async fn fetch_manga_by_id(&self, http: &HttpClient, id: &str) -> Result<Manga, ScrapeError> {
        let mut detail_url = Url::parse(&format!("{API_BASE}/manga/{id}"))
            .map_err(|e| ScrapeError::InvalidUrl(e.to_string()))?;
        detail_url
            .query_pairs_mut()
            .append_pair("includes[]", "cover_art")
            .append_pair("includes[]", "author")
            .append_pair("includes[]", "artist");
        let first_feed_url = Self::build_feed_url(id, 0)?;

        // Fetch manga metadata and the first 500 chapters in parallel (saves 1 full RTT).
        let (detail_resp, first_feed_resp) = tokio::try_join!(
            http.fetch_json(&detail_url, "mangadex", Some(MANGADEX_USER_AGENT)),
            http.fetch_json(&first_feed_url, "mangadex", Some(MANGADEX_USER_AGENT)),
        )?;

        let mut manga = parse_manga_detail_json(&detail_resp.html, &detail_url)?;
        let (first_batch, total) = parse_chapter_feed_json(&first_feed_resp.html, &first_feed_url)?;
        let first_empty = first_batch.is_empty();
        let mut all_chapters = first_batch;

        if !first_empty && total > 500 {
            let pages_needed = total.div_ceil(500).min(MAX_FEED_PAGES);
            let sem = std::sync::Arc::new(tokio::sync::Semaphore::new(FEED_PAGE_CONCURRENCY));
            let mut set = tokio::task::JoinSet::new();
            for page_idx in 1..pages_needed {
                let offset = page_idx * 500;
                let feed_url = Self::build_feed_url(id, offset)?;
                let http_clone = http.clone();
                let sem_clone = std::sync::Arc::clone(&sem);
                set.spawn(async move {
                    let Ok(_permit) = sem_clone.acquire_owned().await else {
                        return (offset, Err(ScrapeError::Cancelled));
                    };
                    let res = match http_clone
                        .fetch_json(&feed_url, "mangadex", Some(MANGADEX_USER_AGENT))
                        .await
                    {
                        Ok(resp) => {
                            parse_chapter_feed_json(&resp.html, &feed_url).map(|(batch, _)| batch)
                        }
                        Err(err) => Err(err),
                    };
                    (offset, res)
                });
            }

            let mut retry_offsets = Vec::new();
            while let Some(res) = set.join_next().await {
                match res {
                    Ok((_, Ok(batch))) => all_chapters.extend(batch),
                    Ok((_, Err(ScrapeError::Cancelled))) => {
                        set.abort_all();
                        return Err(ScrapeError::Cancelled);
                    }
                    Ok((offset, Err(_))) => retry_offsets.push(offset),
                    Err(join_err) => {
                        set.abort_all();
                        return Err(ScrapeError::ApiFailure {
                            service: "mangadex".to_owned(),
                            url: first_feed_url.as_str().to_owned(),
                            status: None,
                            detail: format!("MangaDex chapter feed task failed: {join_err}"),
                        });
                    }
                }
            }

            retry_offsets.sort_unstable();
            for offset in retry_offsets {
                let feed_url = Self::build_feed_url(id, offset)?;
                let resp = http
                    .fetch_json(&feed_url, "mangadex", Some(MANGADEX_USER_AGENT))
                    .await?;
                let (batch, _) = parse_chapter_feed_json(&resp.html, &feed_url)?;
                all_chapters.extend(batch);
            }
        }

        // Preserve stable reading order (numeric chapter ascending, then published_at).
        sort_mangadex_chapters(&mut all_chapters);

        manga.chapter_count = u32::try_from(all_chapters.len()).ok();
        manga.chapters = all_chapters;
        Ok(manga)
    }

    pub(crate) fn build_catalog_api_url(url: &Url) -> Result<(Url, Option<String>), ScrapeError> {
        let page = page_number_from_url(url);
        let offset = page.saturating_sub(1).saturating_mul(CATALOG_LIMIT);
        let query = query_param(url, "q").or_else(|| query_param(url, "title"));
        let tag_id = extract_tag_uuid(url);
        let order_param = query_param(url, "order");

        let mut api_url = Url::parse(&format!("{API_BASE}/manga"))
            .map_err(|e| ScrapeError::InvalidUrl(e.to_string()))?;
        {
            let mut pairs = api_url.query_pairs_mut();
            pairs.append_pair("limit", &CATALOG_LIMIT.to_string());
            pairs.append_pair("offset", &offset.to_string());
            pairs.append_pair("includes[]", "cover_art");
            pairs.append_pair("hasAvailableChapters", "true");

            let mut explicit_ratings = BTreeSet::new();
            for (k, v) in url.query_pairs() {
                if matches!(k.as_ref(), "contentRating[]" | "contentRating") {
                    let norm = v.trim().to_ascii_lowercase();
                    if matches!(
                        norm.as_str(),
                        "safe" | "suggestive" | "erotica" | "pornographic"
                    ) {
                        explicit_ratings.insert(norm);
                    }
                }
            }
            if explicit_ratings.is_empty() {
                pairs.append_pair("contentRating[]", "safe");
                pairs.append_pair("contentRating[]", "suggestive");
                pairs.append_pair("contentRating[]", "erotica");
            } else {
                for rating in explicit_ratings {
                    pairs.append_pair("contentRating[]", &rating);
                }
            }

            if let Some(q) = query.as_deref() {
                pairs.append_pair("title", q);
                match order_param.as_deref() {
                    Some("followedCount") => pairs.append_pair("order[followedCount]", "desc"),
                    Some("rating") => pairs.append_pair("order[rating]", "desc"),
                    Some("createdAt") => pairs.append_pair("order[createdAt]", "desc"),
                    Some("latestUploadedChapter") => {
                        pairs.append_pair("order[latestUploadedChapter]", "desc")
                    }
                    _ => pairs.append_pair("order[relevance]", "desc"),
                };
            } else if order_param.as_deref() == Some("createdAt") || url.path().contains("/recent")
            {
                pairs.append_pair("order[createdAt]", "desc");
            } else if order_param.as_deref() == Some("followedCount") {
                pairs.append_pair("order[followedCount]", "desc");
            } else if order_param.as_deref() == Some("rating") {
                pairs.append_pair("order[rating]", "desc");
            } else {
                pairs.append_pair("order[latestUploadedChapter]", "desc");
            }

            let mut seen_inc = BTreeSet::new();
            let mut seen_exc = BTreeSet::new();
            if let Some(tid) = tag_id.as_deref()
                && seen_inc.insert(tid.to_ascii_lowercase())
            {
                pairs.append_pair("includedTags[]", tid);
            }
            for (k, v) in url.query_pairs() {
                let val = v.trim();
                if val.is_empty() {
                    continue;
                }
                match k.as_ref() {
                    "includedTags[]" | "includedTags" => {
                        if let Some(uuid) = resolve_mangadex_tag_uuid(val)
                            && seen_inc.insert(uuid.to_ascii_lowercase())
                        {
                            pairs.append_pair("includedTags[]", &uuid);
                        }
                    }
                    "excludedTags[]" | "excludedTags" => {
                        if let Some(uuid) = resolve_mangadex_tag_uuid(val)
                            && seen_exc.insert(uuid.to_ascii_lowercase())
                        {
                            pairs.append_pair("excludedTags[]", &uuid);
                        }
                    }
                    "status[]" | "status" => {
                        pairs.append_pair("status[]", val);
                    }
                    "publicationDemographic[]" | "publicationDemographic" => {
                        pairs.append_pair("publicationDemographic[]", val);
                    }
                    "updatedAtSince" => {
                        pairs.append_pair("updatedAtSince", val);
                    }
                    _ => {}
                }
            }
        }
        Ok((api_url, query))
    }

    async fn fetch_catalog(
        &self,
        http: &HttpClient,
        url: &Url,
        url_kind: UrlKind,
    ) -> Result<CatalogPage, ScrapeError> {
        let (api_url, query) = Self::build_catalog_api_url(url)?;
        let resp = http
            .fetch_json(&api_url, "mangadex", Some(MANGADEX_USER_AGENT))
            .await?;
        parse_catalog_json(&resp.html, url, url_kind, query)
    }
}

#[async_trait]
impl Source for MangaDexSource {
    fn id(&self) -> &'static str {
        "mangadex"
    }

    fn metadata(&self) -> crate::source::AdapterMetadata {
        crate::source::AdapterMetadata {
            id: "mangadex",
            name: "MangaDex",
            version: "1.2.0",
            domains: &["mangadex.org", "api.mangadex.org"],
            auth_support: crate::source::AdapterAuthSupport::PublicOnly,
            strategies: &[
                crate::ExtractionStrategyKind::SiteAdapter,
                crate::ExtractionStrategyKind::StructuredDataAndApi,
            ],
            known_limitations: &[
                "Chapters linked externally (externalUrl) open on publisher websites instead of MangaDex@Home.",
            ],
        }
    }

    fn matches(&self, url: &Url) -> bool {
        url.host_str()
            .is_some_and(|h| is_mangadex_host(&h.to_ascii_lowercase()))
    }

    async fn resolve(&self, http: &HttpClient, url: &Url) -> Result<Resolved, ScrapeError> {
        let kind = classify_url(url).unwrap_or(UrlKind::UnsupportedUrl);
        match kind {
            UrlKind::WebsiteHome | UrlKind::CatalogPage | UrlKind::SearchPage => {
                let catalog = self.fetch_catalog(http, url, kind).await?;
                Ok(Resolved::Catalog(Box::new(catalog)))
            }
            UrlKind::MangaDetail => {
                let id = extract_manga_uuid(url).ok_or_else(|| ScrapeError::NotRecognized {
                    url: url.clone(),
                    reason: "MangaDex manga URL is missing a valid UUID",
                })?;
                let manga = self.fetch_manga_by_id(http, &id).await?;
                Ok(Resolved::Manga(Box::new(manga)))
            }
            UrlKind::ChapterPage => {
                let ch_id =
                    extract_chapter_uuid(url).ok_or_else(|| ScrapeError::NotRecognized {
                        url: url.clone(),
                        reason: "MangaDex chapter URL is missing a valid UUID",
                    })?;
                let meta_url = Url::parse(&format!("{API_BASE}/chapter/{ch_id}?includes[]=manga"))
                    .map_err(|e| ScrapeError::InvalidUrl(e.to_string()))?;
                let meta_resp = http
                    .fetch_json(&meta_url, "mangadex", Some(MANGADEX_USER_AGENT))
                    .await?;
                let (parent_id, ch_name, ch_num) =
                    parse_chapter_meta_json(&meta_resp.html, &meta_url)?;
                let canon_ch_url = canonical_chapter_url(&ch_id)?;

                if let Some(pid) = parent_id {
                    let manga = self.fetch_manga_by_id(http, &pid).await?;
                    let at = manga
                        .chapters
                        .iter()
                        .find(|c| c.url == canon_ch_url)
                        .cloned()
                        .unwrap_or_else(|| ChapterRef {
                            url: canon_ch_url,
                            name: ch_name,
                            number: ch_num,
                            volume: None,
                            published_at: None,
                            language: None,
                            source_id: Some(format!("mangadex:{ch_id}")),
                            access_state: ChapterAccessState::Free,
                            scanlation_group: None,
                            wait_free_at: None,
                        });
                    return Ok(Resolved::Chapter {
                        manga: Box::new(manga),
                        at: Box::new(at),
                    });
                }

                let ch_ref = ChapterRef::simple(canon_ch_url.clone(), ch_name.clone(), ch_num);
                let fallback = Manga::minimal(
                    canon_ch_url,
                    SiteId::known("mangadex"),
                    ch_name,
                    None,
                    vec![ch_ref.clone()],
                );
                Ok(Resolved::Chapter {
                    manga: Box::new(fallback),
                    at: Box::new(ch_ref),
                })
            }
            _ => Err(ScrapeError::NotRecognized {
                url: url.clone(),
                reason: "unsupported MangaDex page path",
            }),
        }
    }

    async fn chapter(&self, http: &HttpClient, url: &Url) -> Result<Chapter, ScrapeError> {
        let ch_id = extract_chapter_uuid(url).ok_or_else(|| ScrapeError::NotRecognized {
            url: url.clone(),
            reason: "MangaDex chapter URL is missing a valid UUID",
        })?;
        let canon_ch_url = canonical_chapter_url(&ch_id)?;
        let at_home_url = Url::parse(&format!("{API_BASE}/at-home/server/{ch_id}"))
            .map_err(|e| ScrapeError::InvalidUrl(e.to_string()))?;
        let meta_url = Url::parse(&format!("{API_BASE}/chapter/{ch_id}?includes[]=manga")).ok();

        // Request at-home image list and optional chapter metadata concurrently (0 extra RTT).
        let (at_home_res, meta_res) = tokio::join!(
            http.fetch_json(&at_home_url, "mangadex", Some(MANGADEX_USER_AGENT)),
            async {
                if let Some(ref u) = meta_url {
                    Some((
                        u.clone(),
                        http.fetch_json(u, "mangadex", Some(MANGADEX_USER_AGENT))
                            .await,
                    ))
                } else {
                    None
                }
            }
        );

        let at_home_resp = at_home_res?;
        let images = parse_at_home_json(&at_home_resp.html, &canon_ch_url, &at_home_url)?;

        let mut name = "Chapter".to_owned();
        let mut manga_url = None;
        let mut parent_id_opt = None;
        let mut translated_lang = None;
        if let Some((ref m_url, Ok(meta_resp))) = meta_res
            && let Ok(meta) = parse_chapter_meta_ext(&meta_resp.html, m_url)
        {
            name = meta.name;
            translated_lang = meta.translated_lang;
            if let Some(pid) = meta.parent_id {
                manga_url = canonical_manga_url(&pid).ok();
                parent_id_opt = Some(pid);
            }
        }

        let (mut prev, mut next) = (None, None);
        if let Some(ref pid) = parent_id_opt
            && let Ok(mut agg_url) = Url::parse(&format!("{API_BASE}/manga/{pid}/aggregate"))
        {
            if let Some(ref lang) = translated_lang {
                agg_url
                    .query_pairs_mut()
                    .append_pair("translatedLanguage[]", lang);
            }
            match http
                .fetch_json(&agg_url, "mangadex", Some(MANGADEX_USER_AGENT))
                .await
            {
                Ok(agg_resp) => {
                    let (p, n) = parse_aggregate_neighbors(&agg_resp.html, &ch_id);
                    prev = p;
                    next = n;
                }
                Err(ScrapeError::Cancelled) => return Err(ScrapeError::Cancelled),
                Err(_) => {}
            }
        }

        Ok(Chapter {
            url: canon_ch_url,
            name,
            images,
            prev,
            next,
            manga_url,
        })
    }
}

/// Builds the official `MangaDex` REST API v5 filter schema (UUID tags + status/demographic/sort axes).
#[must_use]
pub fn mangadex_filter_schema() -> SiteFilterSchema {
    let tags = MANGADEX_DEFAULT_TAGS
        .iter()
        .map(|(id, label)| FilterTagOption {
            id: (*id).to_owned(),
            label: (*label).to_owned(),
            url: Some(format!("https://mangadex.org/tag/{id}")),
        })
        .collect();

    let extra_axes = vec![
        FilterAxis {
            key: "status[]".to_owned(),
            label: "Status".to_owned(),
            kind: FilterAxisKind::MultiSelect,
            options: vec![
                FilterOptionItem {
                    value: String::new(),
                    label: "All".to_owned(),
                },
                FilterOptionItem {
                    value: "ongoing".to_owned(),
                    label: "Ongoing".to_owned(),
                },
                FilterOptionItem {
                    value: "completed".to_owned(),
                    label: "Completed".to_owned(),
                },
                FilterOptionItem {
                    value: "hiatus".to_owned(),
                    label: "Hiatus".to_owned(),
                },
                FilterOptionItem {
                    value: "cancelled".to_owned(),
                    label: "Cancelled".to_owned(),
                },
            ],
        },
        FilterAxis {
            key: "publicationDemographic[]".to_owned(),
            label: "Demographic".to_owned(),
            kind: FilterAxisKind::MultiSelect,
            options: vec![
                FilterOptionItem {
                    value: String::new(),
                    label: "All".to_owned(),
                },
                FilterOptionItem {
                    value: "shounen".to_owned(),
                    label: "Shounen".to_owned(),
                },
                FilterOptionItem {
                    value: "seinen".to_owned(),
                    label: "Seinen".to_owned(),
                },
                FilterOptionItem {
                    value: "shoujo".to_owned(),
                    label: "Shoujo".to_owned(),
                },
                FilterOptionItem {
                    value: "josei".to_owned(),
                    label: "Josei".to_owned(),
                },
            ],
        },
        FilterAxis {
            key: "order".to_owned(),
            label: "Sort".to_owned(),
            kind: FilterAxisKind::SingleSelect,
            options: vec![
                FilterOptionItem {
                    value: "latestUploadedChapter".to_owned(),
                    label: "Latest Updates".to_owned(),
                },
                FilterOptionItem {
                    value: "followedCount".to_owned(),
                    label: "Most Popular".to_owned(),
                },
                FilterOptionItem {
                    value: "rating".to_owned(),
                    label: "Top Rated".to_owned(),
                },
                FilterOptionItem {
                    value: "createdAt".to_owned(),
                    label: "Recently Added".to_owned(),
                },
            ],
        },
        mangadex_content_rating_axis(),
    ];

    SiteFilterSchema {
        filter_endpoint: Some("https://mangadex.org/titles".to_owned()),
        include_tag_param: Some("includedTags[]".to_owned()),
        exclude_tag_param: Some("excludedTags[]".to_owned()),
        comma_joined_tags: false,
        min_chapters_param: None,
        keyword_param: Some("q".to_owned()),
        tags,
        extra_axes,
    }
}

fn mangadex_content_rating_axis() -> FilterAxis {
    FilterAxis {
        key: "contentRating[]".to_owned(),
        label: "Content Rating".to_owned(),
        kind: FilterAxisKind::MultiSelect,
        options: vec![
            FilterOptionItem {
                value: String::new(),
                label: "Default (SFW–Erotica)".to_owned(),
            },
            FilterOptionItem {
                value: "safe".to_owned(),
                label: "Safe".to_owned(),
            },
            FilterOptionItem {
                value: "suggestive".to_owned(),
                label: "Suggestive".to_owned(),
            },
            FilterOptionItem {
                value: "erotica".to_owned(),
                label: "Erotica".to_owned(),
            },
            FilterOptionItem {
                value: "pornographic".to_owned(),
                label: "18+ (Pornographic)".to_owned(),
            },
        ],
    }
}

fn resolve_mangadex_tag_uuid(raw: &str) -> Option<String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return None;
    }
    if is_uuid(trimmed) {
        return Some(trimmed.to_ascii_lowercase());
    }
    let target = crate::parse::filters::normalize_tag_token(trimmed);
    if target.is_empty() {
        return None;
    }
    MANGADEX_DEFAULT_TAGS.iter().find_map(|(uuid, label)| {
        (crate::parse::filters::normalize_tag_token(label) == target).then(|| (*uuid).to_owned())
    })
}

fn format_utc_iso_since_hours(hours_ago: u64) -> String {
    let now_secs = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs();
    let target_secs = now_secs.saturating_sub(hours_ago.saturating_mul(3_600));
    let days = i64::try_from(target_secs / 86_400).unwrap_or(0);
    let rem = target_secs % 86_400;
    let hh = rem / 3_600;
    let mm = (rem % 3_600) / 60;
    let ss = rem % 60;

    // Howard Hinnant's civil-from-days formula (1970-01-01 = day 0).
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1_460 + doe / 36_524 - doe / 146_096) / 365;
    let mut y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = mp + if mp < 10 { 3 } else { -9 };
    if m <= 2 {
        y += 1;
    }
    format!("{y:04}-{m:02}-{d:02}T{hh:02}:{mm:02}:{ss:02}")
}

pub(crate) fn build_mangadex_filtered_url(
    clean_q: Option<&str>,
    filters: &CatalogFilterQuery,
    page_num: u32,
) -> Result<(Url, UnhandledFilterMask), ScrapeError> {
    let mut u = Url::parse("https://mangadex.org/titles")
        .map_err(|e| ScrapeError::InvalidUrl(e.to_string()))?;
    let mut unresolved_inc = false;
    let mut unresolved_exc = false;
    let pushed_updated_since = filters.updated_within.max_hours();
    {
        let mut qp = u.query_pairs_mut();
        if let Some(q) = clean_q {
            qp.append_pair("q", q);
        }
        let mut seen_inc = BTreeSet::new();
        for inc in &filters.include_tags {
            if let Some(uuid) = resolve_mangadex_tag_uuid(inc) {
                if seen_inc.insert(uuid.clone()) {
                    qp.append_pair("includedTags[]", &uuid);
                }
            } else {
                unresolved_inc = true;
            }
        }
        let mut seen_exc = BTreeSet::new();
        for exc in &filters.exclude_tags {
            if let Some(uuid) = resolve_mangadex_tag_uuid(exc) {
                if seen_exc.insert(uuid.clone()) {
                    qp.append_pair("excludedTags[]", &uuid);
                }
            } else {
                unresolved_exc = true;
            }
        }
        for (k, vals) in &filters.extra {
            for v in vals {
                let trimmed = v.trim();
                if !trimmed.is_empty()
                    && !trimmed.eq_ignore_ascii_case("all")
                    && !trimmed.eq_ignore_ascii_case("any")
                {
                    qp.append_pair(k, trimmed);
                }
            }
        }
        if let Some(hours) = pushed_updated_since {
            qp.append_pair("updatedAtSince", &format_utc_iso_since_hours(hours));
        }
        if page_num > 1 {
            qp.append_pair("page", &page_num.to_string());
        }
    }
    let unhandled = UnhandledFilterMask {
        include_tags: unresolved_inc,
        exclude_tags: unresolved_exc,
        min_chapters: filters.min_chapters.unwrap_or(0) > 0,
        updated_within: false,
    };
    Ok((u, unhandled))
}

const MANGADEX_DEFAULT_TAGS: &[(&str, &str)] = &[
    ("391b0423-d847-456f-aff0-8b0cfc03066b", "Action"),
    ("87cc87cd-a395-47af-b27a-93258283bbc6", "Adventure"),
    ("4d32cc48-9f00-4cca-9b5a-a839f0764984", "Comedy"),
    ("b9af3a63-f058-46de-a9a0-e0c13906197a", "Drama"),
    ("cdc58593-87dd-415e-bbc0-2ec27bf404cc", "Fantasy"),
    ("33771934-028e-4cb3-8744-691e866a923e", "Historical"),
    ("cdad7e68-1419-41dd-bdce-27753074a640", "Horror"),
    ("ace04997-f6bd-436e-b261-779182193d3d", "Isekai"),
    ("799c202e-7daa-44eb-9cf7-8a3c0441531e", "Martial Arts"),
    ("50880a9d-5440-4732-9afb-8f457127e836", "Mecha"),
    ("ee968100-4191-4968-93d3-f82d72be7e46", "Mystery"),
    ("3b60b75c-a2d7-4860-ab56-05f391bb889c", "Psychological"),
    ("423e2eae-a7a2-4a8b-ac03-a8351462d71d", "Romance"),
    ("caaa44eb-cd40-4177-b930-79d3ef2afe87", "School Life"),
    ("256c8bd9-4904-4360-bf4f-508a76d67183", "Sci-Fi"),
    ("e5301a23-ebd9-49dd-a0cb-2add944c7fe9", "Slice of Life"),
    ("69964a64-2f90-4d33-beeb-f3ed2875eb4c", "Sports"),
    ("eabc5b4c-6aff-42f3-b657-3e90cbd00b75", "Supernatural"),
    ("07251805-a27e-4d59-b488-f0bfbec15168", "Thriller"),
    ("f8f62932-27da-4fe4-8ee1-6779a8c5edba", "Tragedy"),
    ("e197df38-d0e7-43b5-9b09-2842d0c326dd", "Web Comic"),
    ("f5ba408b-0e7a-484d-8d49-4e9125ac96de", "Full Color"),
    ("3e2b8dae-350e-4ab8-a8ce-016e844b9f0d", "Long Strip"),
    ("0bc90acb-ccc1-44ca-a34a-b9f3a73259d0", "Reincarnation"),
];

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mangadex_parses_content_rating_scanlation_group_and_aggregate_neighbors() {
        let req = Url::parse("https://api.mangadex.org/manga/11111111-2222-3333-4444-555555555555")
            .unwrap();
        let detail = r#"{
            "result": "ok",
            "data": {
                "id": "11111111-2222-3333-4444-555555555555",
                "attributes": {
                    "title": {"en": "Synthetic Rating Test"},
                    "contentRating": "pornographic"
                },
                "relationships": []
            }
        }"#;
        let manga = parse_manga_detail_json(detail, &req).unwrap();
        assert_eq!(manga.age_rating.as_deref(), Some("18+"));

        let feed = r#"{
            "result": "ok",
            "total": 2,
            "data": [
                {
                    "id": "aaaaaaaa-2222-3333-4444-555555555555",
                    "attributes": {
                        "chapter": "1",
                        "title": "Late Release",
                        "translatedLanguage": "en",
                        "publishAt": "2026-02-10T00:00:00+00:00",
                        "pages": 10
                    },
                    "relationships": [
                        {"id": "99991111-2222-3333-4444-555555555555", "type": "scanlation_group", "attributes": {"name": "Group Beta"}}
                    ]
                },
                {
                    "id": "bbbbbbbb-2222-3333-4444-555555555555",
                    "attributes": {
                        "chapter": "1",
                        "title": "Early Release",
                        "translatedLanguage": "vi",
                        "publishAt": "2026-01-05T00:00:00+00:00",
                        "pages": 10
                    },
                    "relationships": [
                        {"id": "88881111-2222-3333-4444-555555555555", "type": "scanlation_group", "attributes": {"name": "Group Alpha"}}
                    ]
                }
            ]
        }"#;
        let (mut chapters, _) = parse_chapter_feed_json(feed, &req).unwrap();
        assert_eq!(chapters[0].scanlation_group.as_deref(), Some("Group Beta"));
        assert_eq!(chapters[1].scanlation_group.as_deref(), Some("Group Alpha"));
        // [5.6] Tie-break same chapter number by published_at ascending (2026-01-05 before 2026-02-10).
        sort_mangadex_chapters(&mut chapters);
        assert_eq!(chapters[0].published_at.as_deref(), Some("2026-01-05"));
        assert_eq!(chapters[1].published_at.as_deref(), Some("2026-02-10"));
    }

    #[test]
    fn mangadex_resolves_aggregate_neighbors_and_optin_catalog_ratings() {
        // [4.6] Aggregate neighbors resolve prev/next.
        let agg = r#"{
            "result": "ok",
            "volumes": {
                "1": {
                    "chapters": {
                        "1": {"chapter": "1", "id": "11111111-1111-1111-1111-111111111111", "others": []},
                        "2": {"chapter": "2", "id": "22222222-2222-2222-2222-222222222222", "others": ["22222222-2222-2222-2222-222222222229"]},
                        "3": {"chapter": "3", "id": "33333333-3333-3333-3333-333333333333", "others": []}
                    }
                }
            }
        }"#;
        let (prev, next) = parse_aggregate_neighbors(agg, "22222222-2222-2222-2222-222222222229");
        assert_eq!(
            prev.as_ref().map(Url::as_str),
            Some("https://mangadex.org/chapter/11111111-1111-1111-1111-111111111111")
        );
        assert_eq!(
            next.as_ref().map(Url::as_str),
            Some("https://mangadex.org/chapter/33333333-3333-3333-3333-333333333333")
        );

        // [5.5] Catalog omits pornographic by default and includes it on explicit opt-in.
        let default_url = Url::parse("https://mangadex.org/titles").unwrap();
        let (default_api, _) = MangaDexSource::build_catalog_api_url(&default_url).unwrap();
        let default_ratings: Vec<String> = default_api
            .query_pairs()
            .filter(|(k, _)| k == "contentRating[]")
            .map(|(_, v)| v.into_owned())
            .collect();
        assert!(!default_ratings.contains(&"pornographic".to_owned()));
        assert!(default_ratings.contains(&"safe".to_owned()));

        let optin_url = Url::parse(
            "https://mangadex.org/titles?contentRating[]=safe&contentRating[]=pornographic",
        )
        .unwrap();
        let (optin_api, _) = MangaDexSource::build_catalog_api_url(&optin_url).unwrap();
        let optin_ratings: Vec<String> = optin_api
            .query_pairs()
            .filter(|(k, _)| k == "contentRating[]")
            .map(|(_, v)| v.into_owned())
            .collect();
        assert!(optin_ratings.contains(&"pornographic".to_owned()));
        assert!(optin_ratings.contains(&"safe".to_owned()));

        // [4.7] build_feed_url includes scanlation_group.
        let feed_url =
            MangaDexSource::build_feed_url("11111111-2222-3333-4444-555555555555", 0).unwrap();
        assert!(
            feed_url
                .query_pairs()
                .any(|(k, v)| k == "includes[]" && v == "scanlation_group")
        );
    }
}
