//! Official `pixiv Comic` (`comic.pixiv.net`) adapter.
//!
//! Supports `/works/<work_id>` series pages, `/viewer/stories/<story_id>` chapter viewer pages,
//! required `X-Requested-With: pixivcomic` / `Referer` headers, `Free`/`WaitFree`/`Locked`
//! episode states, age rating normalization, and seeded/grid `TilePermutation` descrambling.

use async_trait::async_trait;
use scraper::Html;
use serde_json::Value;
use url::Url;

use crate::descramble::{parse_comici_tile_order, seeded_tile_order};
use crate::diagnostics::ExtractionStrategyKind;
use crate::error::ScrapeError;
use crate::http::HttpClient;
use crate::model::{Chapter, ChapterRef, DescrambleSpec, Manga, PageImage, Resolved, SiteId};
use crate::parse::dom::abs_url;
use crate::recognize::UrlKind;
use crate::source::jp::{
    classify_jp_access_state, extract_episode_number_jp, extract_jp_catalog_page,
    extract_script_json_by_id, finalize_chapter_order, host_in_domains, jp_image_headers,
    json_bool, json_str, json_u64, normalize_jp_age_rating, path_segments, paywall_error,
    portal_by_id,
};
use crate::source::{AdapterAuthSupport, AdapterMetadata, Source};

const DOMAINS: &[&str] = &["comic.pixiv.net"];
const API_REFERER: &str = "https://comic.pixiv.net/";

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
    let cover = root
        .pointer("/image/main_big")
        .or_else(|| root.pointer("/image/main"))
        .and_then(Value::as_str)
        .or_else(|| json_str(root, &["thumbnail", "cover_url"]))
        .and_then(|s| abs_url(page_url, s));

    let stories = val
        .pointer("/data/official_work/stories")
        .or_else(|| val.pointer("/data/stories"))
        .or_else(|| root.get("stories"))
        .and_then(Value::as_array);
    let chapters = finalize_chapter_order(parse_story_list(stories, page_url));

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
    let raw_rating = json_str(root, &["age_rating", "rating"]).or_else(|| {
        json_bool(root, &["is_adult", "is_r18"])
            .filter(|&b| b)
            .map(|_| "18+")
    });
    manga.age_rating = normalize_jp_age_rating(raw_rating, &manga.tags, &title);
    manga.language = Some("ja".to_owned());
    manga.available_languages = vec!["ja".to_owned()];
    manga.scanlation_group = Some("pixiv Comic".to_owned());
    Ok(manga)
}

fn parse_story_list(stories: Option<&Vec<Value>>, page_url: &Url) -> Vec<ChapterRef> {
    let Some(list) = stories else {
        return Vec::new();
    };
    let mut out = Vec::new();
    for item in list {
        let story = item.get("story").unwrap_or(item);
        let id = json_u64(story, &["id"])
            .map(|n| n.to_string())
            .or_else(|| json_str(story, &["id"]).map(str::to_owned));
        let Some(story_id) = id else {
            continue;
        };
        let Some(url) = abs_url(page_url, &format!("/viewer/stories/{story_id}")) else {
            continue;
        };
        let name = json_str(story, &["short_name", "name", "numbering_title"])
            .unwrap_or("Episode")
            .to_owned();
        let readable = json_bool(item, &["readable"]).or_else(|| json_bool(story, &["readable"]));
        let wait_free = json_bool(item, &["is_wait_free", "wait_free"])
            .or_else(|| json_bool(story, &["is_wait_free"]));
        let label = json_str(item, &["message", "access_label", "status"])
            .or_else(|| json_str(story, &["status"]));
        let wait_free_at = json_str(item, &["wait_free_at", "free_at"])
            .or_else(|| json_str(story, &["wait_free_at"]))
            .map(str::to_owned);

        let mut ch = ChapterRef::simple(url, name.clone(), extract_episode_number_jp(&name));
        ch.source_id = Some(format!("pixiv_comic:{story_id}"));
        ch.access_state = classify_jp_access_state(readable, wait_free, None, label);
        ch.wait_free_at = wait_free_at;
        ch.published_at = json_str(story, &["read_start_at", "published_at"]).map(str::to_owned);
        ch.language = Some("ja".to_owned());
        ch.scanlation_group = Some("pixiv Comic".to_owned());
        out.push(ch);
    }
    out
}

/// Parses a `pixiv Comic` story viewer JSON response into [`Chapter`] with optional grid/seeded
/// `TilePermutation` descrambling metadata.
///
/// # Errors
///
/// Returns [`ScrapeError`] with `PaywallOrSubscriptionRequired` for locked stories or
/// [`ScrapeError::MissingImages`] when zero pages exist.
pub fn parse_story_viewer_json(json_text: &str, story_url: &Url) -> Result<Chapter, ScrapeError> {
    let val: Value = serde_json::from_str(json_text).map_err(|e| ScrapeError::ApiFailure {
        service: "pixiv_comic".to_owned(),
        url: story_url.as_str().to_owned(),
        status: None,
        detail: format!("invalid pixiv Comic viewer JSON: {e}"),
    })?;

    let story = val
        .pointer("/data/reading_episode")
        .or_else(|| val.pointer("/data/story"))
        .or_else(|| val.get("story"))
        .unwrap_or(&val);

    let readable = json_bool(story, &["readable", "is_readable"]);
    let access_label = json_str(story, &["message", "status", "access_state"]);
    let access_state = classify_jp_access_state(readable, None, None, access_label);

    let pages_arr = story
        .get("pages")
        .or_else(|| val.pointer("/data/pages"))
        .and_then(Value::as_array);
    let headers = jp_image_headers(story_url, &[("X-Requested-With", "pixivcomic")]);

    let mut images = Vec::new();
    if let Some(pages) = pages_arr {
        for page in pages {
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
    let prev = json_u64(story, &["prev_story_id"])
        .and_then(|id| abs_url(story_url, &format!("/viewer/stories/{id}")));
    let next = json_u64(story, &["next_story_id"])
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

#[async_trait]
impl Source for PixivComicSource {
    fn id(&self) -> &'static str {
        "pixiv_comic"
    }

    fn metadata(&self) -> AdapterMetadata {
        AdapterMetadata {
            id: "pixiv_comic",
            name: "pixiv Comic",
            version: "1.0.0",
            domains: DOMAINS,
            auth_support: AdapterAuthSupport::OptionalUserSession,
            strategies: &[
                ExtractionStrategyKind::SiteAdapter,
                ExtractionStrategyKind::StructuredDataAndApi,
            ],
            known_limitations: &["Requires X-Requested-With: pixivcomic header on API calls"],
        }
    }

    fn matches(&self, url: &Url) -> bool {
        host_in_domains(url, DOMAINS)
    }

    async fn resolve(&self, http: &HttpClient, url: &Url) -> Result<Resolved, ScrapeError> {
        let kind = classify_url(url);
        if let Some(work_id) = extract_work_id(url) {
            let api_url = Url::parse(&format!(
                "https://comic.pixiv.net/api/app/works/v5/{work_id}"
            ))
            .map_err(|e| ScrapeError::InvalidUrl(e.to_string()))?;
            let resp = http
                .fetch_text_with_headers(
                    &api_url,
                    &[
                        ("Accept", "application/json"),
                        ("X-Requested-With", "pixivcomic"),
                        ("Referer", API_REFERER),
                    ],
                    "pixiv_comic",
                )
                .await?;
            let manga = parse_work_json(&resp.html, url)?;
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

        let page = http.fetch_html(url).await?;
        let doc = Html::parse_document(&page.html);
        if let Some(next_data) = extract_script_json_by_id(&doc, "__NEXT_DATA__")
            && let Ok(manga) = parse_work_json(&next_data.to_string(), &page.final_url)
        {
            return Ok(Resolved::Manga(Box::new(manga)));
        }
        let portal = portal_by_id("pixiv_comic").expect("pixiv_comic portal registered");
        let cat = extract_jp_catalog_page(&doc, &page.final_url, portal, kind, |p| {
            p.starts_with("/works/")
        });
        if cat.entries.is_empty() {
            return Err(ScrapeError::NotRecognized {
                url: page.final_url,
                reason: "empty_pixiv_comic_catalog",
            });
        }
        Ok(Resolved::Catalog(Box::new(cat)))
    }

    async fn chapter(&self, http: &HttpClient, url: &Url) -> Result<Chapter, ScrapeError> {
        let story_id = extract_story_id(url).ok_or_else(|| ScrapeError::NotRecognized {
            url: url.clone(),
            reason: "missing_pixiv_comic_story_id",
        })?;
        let api_url = Url::parse(&format!(
            "https://comic.pixiv.net/api/app/episodes/{story_id}/read_v4"
        ))
        .map_err(|e| ScrapeError::InvalidUrl(e.to_string()))?;
        let resp = http
            .fetch_text_with_headers(
                &api_url,
                &[
                    ("Accept", "application/json"),
                    ("X-Requested-With", "pixivcomic"),
                    ("Referer", url.as_str()),
                ],
                "pixiv_comic",
            )
            .await?;
        parse_story_viewer_json(&resp.html, url)
    }
}
