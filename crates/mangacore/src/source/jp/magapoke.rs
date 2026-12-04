//! Official `Magazine Pocket` / `Magapoke` (`pocket.shonenmagazine.com`) adapter.
//!
//! Supports `/title/<id>`, `/title/<id>/episode/<ep_id>`, `/episode/<ep_id>`, 4×4 seeded
//! `TilePermutation` descrambling, `GigaViewer` fallback HTML, `Free`/`WaitFree`/`Locked`
//! ticket/point states, and age rating normalization.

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
    extract_og_description, extract_og_image, extract_og_title, extract_script_json_by_id,
    finalize_chapter_order, find_matching_chapter_ref, gigaviewer, host_in_domains,
    jp_image_headers, json_bool, json_str, json_u64, normalize_jp_age_rating, path_segments,
    paywall_error, portal_by_id,
};
use crate::source::{AdapterAuthSupport, AdapterMetadata, Source};

const DOMAINS: &[&str] = &["pocket.shonenmagazine.com"];

/// Dedicated source adapter for `Magazine Pocket` / `Magapoke` (`pocket.shonenmagazine.com`).
#[derive(Debug, Default, Clone, Copy)]
pub struct MagapokeSource;

/// Classifies a `Magapoke` URL into its semantic [`UrlKind`].
#[must_use]
pub fn classify_url(url: &Url) -> UrlKind {
    let segs = path_segments(url);
    match segs.as_slice() {
        [] => UrlKind::WebsiteHome,
        ["title", id, "episode", ep, ..] if !id.is_empty() && !ep.is_empty() => {
            UrlKind::ChapterPage
        }
        ["episode", ep, ..] if !ep.is_empty() => UrlKind::ChapterPage,
        ["title" | "series", id, ..] if !id.is_empty() => UrlKind::MangaDetail,
        ["search", ..] => UrlKind::SearchPage,
        _ => UrlKind::CatalogPage,
    }
}

/// Parses a `Magapoke` title page JSON (`__NEXT_DATA__` or API payload) into [`Manga`].
///
/// # Errors
///
/// Returns [`ScrapeError::NotRecognized`] if title metadata is absent.
pub fn parse_title_json(json_text: &str, page_url: &Url) -> Result<Manga, ScrapeError> {
    let val: Value = serde_json::from_str(json_text).map_err(|e| ScrapeError::ApiFailure {
        service: "magapoke".to_owned(),
        url: page_url.as_str().to_owned(),
        status: None,
        detail: format!("invalid Magapoke title JSON: {e}"),
    })?;

    let root = val
        .pointer("/props/pageProps/titleData")
        .or_else(|| val.pointer("/props/pageProps/title"))
        .or_else(|| val.get("title_data"))
        .unwrap_or(&val);

    let title = json_str(root, &["title_name", "title", "name"])
        .ok_or_else(|| ScrapeError::NotRecognized {
            url: page_url.clone(),
            reason: "missing_magapoke_title",
        })?
        .to_owned();
    let title_id = json_u64(root, &["title_id", "id"])
        .map(|n| n.to_string())
        .or_else(|| json_str(root, &["title_id", "id"]).map(str::to_owned));
    let cover = json_str(root, &["thumbnail_image_url", "cover_url", "image_url"])
        .and_then(|s| abs_url(page_url, s));

    let episodes = root
        .get("episode_list")
        .or_else(|| root.get("episodes"))
        .or_else(|| val.pointer("/props/pageProps/episodes"))
        .and_then(Value::as_array);
    let chapters = finalize_chapter_order(parse_magapoke_episodes(
        episodes,
        page_url,
        title_id.as_deref(),
    ));

    let mut manga = Manga::minimal(
        page_url.clone(),
        SiteId::known("magapoke"),
        title.clone(),
        cover,
        chapters,
    );
    manga.source_id = title_id.map(|id| format!("magapoke:{id}"));
    manga.description = json_str(root, &["introduction", "description"]).map(str::to_owned);
    if let Some(author) = json_str(root, &["author_text", "author"]) {
        manga.authors = vec![author.to_owned()];
    }
    let raw_rating = json_str(root, &["age_rating", "rating"])
        .or_else(|| json_bool(root, &["is_adult"]).filter(|&b| b).map(|_| "18+"));
    manga.age_rating = normalize_jp_age_rating(raw_rating, &manga.tags, &title);
    manga.language = Some("ja".to_owned());
    manga.available_languages = vec!["ja".to_owned()];
    manga.scanlation_group = Some("Magazine Pocket".to_owned());
    Ok(manga)
}

fn parse_magapoke_episodes(
    arr: Option<&Vec<Value>>,
    page_url: &Url,
    title_id: Option<&str>,
) -> Vec<ChapterRef> {
    let Some(items) = arr else {
        return Vec::new();
    };
    let mut out = Vec::new();
    for ep in items {
        let ep_id = json_u64(ep, &["episode_id", "id"])
            .map(|n| n.to_string())
            .or_else(|| json_str(ep, &["episode_id", "id"]).map(str::to_owned));
        let ep_url = json_str(ep, &["url", "viewer_url"])
            .and_then(|u| abs_url(page_url, u))
            .or_else(|| {
                let eid = ep_id.as_deref()?;
                match title_id {
                    Some(tid) => abs_url(page_url, &format!("/title/{tid}/episode/{eid}")),
                    None => abs_url(page_url, &format!("/episode/{eid}")),
                }
            });
        let Some(url) = ep_url else {
            continue;
        };
        let name = json_str(ep, &["episode_name", "title", "name"])
            .unwrap_or("Episode")
            .to_owned();
        let is_free = json_bool(ep, &["is_free", "free"]);
        let is_wait_free = json_bool(ep, &["is_ticket", "is_wait_free", "ticket_free"]);
        let point = json_u64(ep, &["point", "price"]);
        let label = json_str(ep, &["badge", "status", "access_type"]);
        let wait_free_at =
            json_str(ep, &["wait_free_at", "next_ticket_at", "free_at"]).map(str::to_owned);

        let mut ch = ChapterRef::simple(url, name.clone(), extract_episode_number_jp(&name));
        ch.source_id = ep_id.map(|id| format!("magapoke:{id}"));
        ch.access_state = classify_jp_access_state(is_free, is_wait_free, point, label);
        ch.wait_free_at = wait_free_at;
        ch.published_at = json_str(ep, &["start_time", "published_at"]).map(str::to_owned);
        ch.language = Some("ja".to_owned());
        ch.scanlation_group = Some("Magazine Pocket".to_owned());
        out.push(ch);
    }
    out
}

fn parse_grid_dim(val: &Value, keys: &[&str], fallback: u32) -> u32 {
    json_u64(val, keys)
        .and_then(|n| u32::try_from(n).ok())
        .filter(|&n| n > 0 && n <= 32)
        .unwrap_or(fallback)
}

fn build_magapoke_descramble(
    page: &Value,
    default_cols: u32,
    default_rows: u32,
    default_seed: Option<u64>,
) -> Option<DescrambleSpec> {
    let cols = parse_grid_dim(
        page,
        &["cols", "divide_num", "scramble_cols", "grid_cols"],
        default_cols,
    );
    let rows = parse_grid_dim(
        page,
        &["rows", "divide_num", "scramble_rows", "grid_rows"],
        default_rows,
    );
    let page_seed = json_u64(page, &["scramble_seed", "seed"]).or(default_seed);
    json_str(page, &["scramble", "order"])
        .and_then(|s| parse_comici_tile_order(s, cols, rows))
        .map(|order| DescrambleSpec::TilePermutation {
            cols,
            rows,
            order,
            tile_width: None,
            tile_height: None,
        })
        .or_else(|| {
            page_seed.map(|seed| DescrambleSpec::TilePermutation {
                cols,
                rows,
                order: seeded_tile_order(seed, cols, rows),
                tile_width: None,
                tile_height: None,
            })
        })
}

/// Parses a `Magapoke` episode viewer JSON payload into [`Chapter`] with seeded
/// `TilePermutation` descrambling metadata (reading `cols`/`rows` with 4×4 fallback).
///
/// # Errors
///
/// Returns [`ScrapeError`] with `PaywallOrSubscriptionRequired` for locked/ticket episodes or
/// [`ScrapeError::MissingImages`] when zero pages exist.
pub fn parse_episode_viewer_json(
    json_text: &str,
    episode_url: &Url,
) -> Result<Chapter, ScrapeError> {
    let val: Value = serde_json::from_str(json_text).map_err(|e| ScrapeError::ApiFailure {
        service: "magapoke".to_owned(),
        url: episode_url.as_str().to_owned(),
        status: None,
        detail: format!("invalid Magapoke episode viewer JSON: {e}"),
    })?;

    let root = val
        .pointer("/props/pageProps/episode")
        .or_else(|| val.get("episode"))
        .unwrap_or(&val);

    let access_state = classify_jp_access_state(
        json_bool(root, &["is_free", "free"]),
        json_bool(root, &["is_ticket", "is_wait_free"]),
        json_u64(root, &["point", "price"]),
        json_str(root, &["status", "access_type"]),
    );

    let default_seed = json_u64(root, &["scramble_seed", "seed"]);
    let default_cols = parse_grid_dim(
        root,
        &["cols", "divide_num", "scramble_cols", "grid_cols"],
        4,
    );
    let default_rows = parse_grid_dim(
        root,
        &["rows", "divide_num", "scramble_rows", "grid_rows"],
        4,
    );
    let pages = root
        .get("page_list")
        .or_else(|| root.get("pages"))
        .and_then(Value::as_array);
    let headers = jp_image_headers(episode_url, &[]);

    let mut images = Vec::new();
    if let Some(items) = pages {
        for page in items {
            let raw_url = page
                .as_str()
                .or_else(|| json_str(page, &["url", "image_url", "src"]));
            let Some(url_str) = raw_url else {
                continue;
            };
            let Some(img_url) = abs_url(episode_url, url_str) else {
                continue;
            };
            let descramble =
                build_magapoke_descramble(page, default_cols, default_rows, default_seed);
            images.push(PageImage {
                url: img_url,
                fallbacks: Vec::new(),
                referer: episode_url.clone(),
                descramble,
                headers: headers.clone(),
            });
        }
    }

    if images.is_empty() {
        if access_state.is_restricted() {
            return Err(paywall_error(
                episode_url,
                "Magazine Pocket episode requires ticket or point unlock",
            ));
        }
        return Err(ScrapeError::MissingImages {
            url: episode_url.clone(),
        });
    }

    let segs = path_segments(episode_url);
    let manga_url = json_str(root, &["title_url"])
        .and_then(|u| abs_url(episode_url, u))
        .or_else(|| match segs.as_slice() {
            ["title", id, ..] if !id.is_empty() => abs_url(episode_url, &format!("/title/{id}")),
            _ => None,
        });

    Ok(Chapter {
        url: episode_url.clone(),
        name: json_str(root, &["episode_name", "title", "name"])
            .unwrap_or("Episode")
            .to_owned(),
        images,
        prev: json_str(root, &["prev_episode_url"]).and_then(|u| abs_url(episode_url, u)),
        next: json_str(root, &["next_episode_url"]).and_then(|u| abs_url(episode_url, u)),
        manga_url,
    })
}

async fn resolve_magapoke_chapter_with_parent(
    http: &HttpClient,
    ch: Chapter,
    final_url: &Url,
    og_img: Option<Url>,
    og_desc: Option<String>,
) -> Resolved {
    let ch_ref = ChapterRef::simple(
        final_url.clone(),
        ch.name.clone(),
        extract_episode_number_jp(&ch.name),
    );
    if let Some(ref series_url) = ch.manga_url
        && let Ok(series_page) = http.fetch_html(series_url).await
    {
        let series_next = {
            let sdoc = Html::parse_document(&series_page.html);
            extract_script_json_by_id(&sdoc, "__NEXT_DATA__")
        };
        if let Some(snext) = series_next
            && let Ok(manga) = parse_title_json(&snext.to_string(), &series_page.final_url)
        {
            let at = find_matching_chapter_ref(&manga.chapters, final_url, ch_ref);
            return Resolved::Chapter {
                manga: Box::new(manga),
                at: Box::new(at),
            };
        }
    }
    let mut manga = Manga::minimal(
        ch.manga_url.unwrap_or_else(|| final_url.clone()),
        SiteId::known("magapoke"),
        ch.name,
        og_img,
        vec![ch_ref.clone()],
    );
    manga.description = og_desc;
    manga.language = Some("ja".to_owned());
    Resolved::Chapter {
        manga: Box::new(manga),
        at: Box::new(ch_ref),
    }
}

#[async_trait]
impl Source for MagapokeSource {
    fn id(&self) -> &'static str {
        "magapoke"
    }

    fn metadata(&self) -> AdapterMetadata {
        AdapterMetadata {
            id: "magapoke",
            name: "Magazine Pocket",
            version: "1.0.0",
            domains: DOMAINS,
            auth_support: AdapterAuthSupport::OptionalUserSession,
            strategies: &[
                ExtractionStrategyKind::SiteAdapter,
                ExtractionStrategyKind::StructuredDataAndApi,
            ],
            known_limitations: &[
                "Supports 4x4 seeded tile descrambling and GigaViewer fallback payloads",
            ],
        }
    }

    fn matches(&self, url: &Url) -> bool {
        host_in_domains(url, DOMAINS)
    }

    async fn resolve(&self, http: &HttpClient, url: &Url) -> Result<Resolved, ScrapeError> {
        let kind = classify_url(url);
        let page = http.fetch_html(url).await?;
        let portal = portal_by_id("magapoke").expect("magapoke portal registered");

        if let Ok(gv) = gigaviewer::parse_episode_html(&page.html, &page.final_url, portal) {
            if kind == UrlKind::ChapterPage {
                let at = gv
                    .manga
                    .chapters
                    .iter()
                    .find(|c| c.url == page.final_url)
                    .cloned()
                    .unwrap_or_else(|| {
                        ChapterRef::simple(
                            page.final_url.clone(),
                            gv.chapter.name.clone(),
                            extract_episode_number_jp(&gv.chapter.name),
                        )
                    });
                return Ok(Resolved::Chapter {
                    manga: Box::new(gv.manga),
                    at: Box::new(at),
                });
            }
            return Ok(Resolved::Manga(Box::new(gv.manga)));
        }

        let (next_opt, og_title, og_img, og_desc, fallback_cat) = {
            let doc = Html::parse_document(&page.html);
            let next_opt = extract_script_json_by_id(&doc, "__NEXT_DATA__");
            let og_title = extract_og_title(&doc);
            let og_img = extract_og_image(&doc, &page.final_url);
            let og_desc = extract_og_description(&doc);
            let mut cat = extract_jp_catalog_page(&doc, &page.final_url, portal, kind, |p| {
                p.starts_with("/title/") || p.starts_with("/episode/")
            });
            if cat.entries.is_empty()
                && let Some(ref next) = next_opt
            {
                cat.entries = crate::source::jp::extract_jp_catalog_entries_from_json(
                    next,
                    &page.final_url,
                    "magapoke",
                    &["title_id", "id"],
                    &["title_name", "title", "name"],
                    &["thumbnail_image_url", "cover_url", "image_url"],
                    |id| format!("/title/{id}"),
                );
            }
            (next_opt, og_title, og_img, og_desc, cat)
        };

        if let Some(next) = next_opt {
            let text = next.to_string();
            if kind == UrlKind::MangaDetail
                && let Ok(manga) = parse_title_json(&text, &page.final_url)
            {
                return Ok(Resolved::Manga(Box::new(manga)));
            }
            if kind == UrlKind::ChapterPage
                && let Ok(ch) = parse_episode_viewer_json(&text, &page.final_url)
            {
                return Ok(resolve_magapoke_chapter_with_parent(
                    http,
                    ch,
                    &page.final_url,
                    og_img,
                    og_desc,
                )
                .await);
            }
        }

        if kind == UrlKind::MangaDetail
            && let Some(title) = og_title
        {
            let mut manga = Manga::minimal(
                page.final_url.clone(),
                SiteId::known("magapoke"),
                title,
                og_img,
                Vec::new(),
            );
            manga.description = og_desc;
            manga.language = Some("ja".to_owned());
            return Ok(Resolved::Manga(Box::new(manga)));
        }

        if fallback_cat.entries.is_empty() && kind != UrlKind::SearchPage {
            return Err(ScrapeError::NotRecognized {
                url: page.final_url,
                reason: "empty_magapoke_catalog",
            });
        }
        Ok(Resolved::Catalog(Box::new(fallback_cat)))
    }

    async fn chapter(&self, http: &HttpClient, url: &Url) -> Result<Chapter, ScrapeError> {
        let page = http.fetch_html(url).await?;
        let portal = portal_by_id("magapoke").expect("magapoke portal registered");
        if let Ok(gv) = gigaviewer::parse_episode_html(&page.html, &page.final_url, portal) {
            if gv.chapter.images.is_empty() && gv.access_state.is_restricted() {
                return Err(paywall_error(
                    &page.final_url,
                    "Magazine Pocket episode requires ticket or point unlock",
                ));
            }
            if !gv.chapter.images.is_empty() {
                return Ok(gv.chapter);
            }
        }

        let doc = Html::parse_document(&page.html);
        if let Some(next) = extract_script_json_by_id(&doc, "__NEXT_DATA__") {
            return parse_episode_viewer_json(&next.to_string(), &page.final_url);
        }

        Err(ScrapeError::NotRecognized {
            url: page.final_url,
            reason: "missing_magapoke_viewer_data",
        })
    }
}
