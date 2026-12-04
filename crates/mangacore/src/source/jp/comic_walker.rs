//! Official `KadoComi` / `ComicWalker` (`comic-walker.com`) adapter.
//!
//! Supports `/detail/<id>` series pages and `/detail/<id>/episodes/<ep_id>` chapter viewer pages,
//! `__NEXT_DATA__` / JSON extraction, `Free`/`WaitFree`/`Locked` access states, age rating
//! normalization, and `XorMask` (`drmHash`) or `TilePermutation` descrambling.

use async_trait::async_trait;
use scraper::Html;
use serde_json::Value;
use url::Url;

use crate::descramble::parse_comici_tile_order;
use crate::diagnostics::ExtractionStrategyKind;
use crate::error::ScrapeError;
use crate::http::HttpClient;
use crate::model::{Chapter, ChapterRef, DescrambleSpec, Manga, PageImage, Resolved, SiteId};
use crate::parse::dom::abs_url;
use crate::recognize::UrlKind;
use crate::source::jp::{
    classify_jp_access_state, extract_episode_number_jp, extract_jp_catalog_page,
    extract_og_description, extract_og_image, extract_og_title, extract_script_json_by_id,
    finalize_chapter_order, find_matching_chapter_ref, host_in_domains, jp_image_headers,
    json_bool, json_str, json_u64, normalize_jp_age_rating, path_segments, paywall_error,
    portal_by_id,
};
use crate::source::{AdapterAuthSupport, AdapterMetadata, Source};

const DOMAINS: &[&str] = &["comic-walker.com", "www.comic-walker.com"];

/// Dedicated source adapter for `KadoComi` / `ComicWalker` (`comic-walker.com`).
#[derive(Debug, Default, Clone, Copy)]
pub struct ComicWalkerSource;

/// Classifies a `KadoComi` / `ComicWalker` URL into its semantic [`UrlKind`].
#[must_use]
pub fn classify_url(url: &Url) -> UrlKind {
    let segs = path_segments(url);
    match segs.as_slice() {
        [] => UrlKind::WebsiteHome,
        ["detail", id, "episodes", ep, ..] if !id.is_empty() && !ep.is_empty() => {
            UrlKind::ChapterPage
        }
        ["viewer", ep, ..] if !ep.is_empty() => UrlKind::ChapterPage,
        ["detail", id, ..] if !id.is_empty() => UrlKind::MangaDetail,
        ["search", ..] => UrlKind::SearchPage,
        _ => UrlKind::CatalogPage,
    }
}

/// Parses a `KadoComi` `/detail/<id>` HTML page (with embedded `__NEXT_DATA__`) into [`Manga`].
///
/// # Errors
///
/// Returns [`ScrapeError::NotRecognized`] if required series metadata is absent.
pub fn parse_series_html(html: &str, page_url: &Url) -> Result<Manga, ScrapeError> {
    let doc = Html::parse_document(html);
    let next = extract_script_json_by_id(&doc, "__NEXT_DATA__").ok_or_else(|| {
        ScrapeError::NotRecognized {
            url: page_url.clone(),
            reason: "missing_kadocomi_next_data",
        }
    })?;

    let work = next
        .pointer("/props/pageProps/dehydratedState/queries/0/state/data/work")
        .or_else(|| next.pointer("/props/pageProps/work"))
        .or_else(|| next.get("work"))
        .unwrap_or(&next);

    let title = json_str(work, &["title", "name"])
        .map(str::to_owned)
        .or_else(|| extract_og_title(&doc))
        .ok_or_else(|| ScrapeError::NotRecognized {
            url: page_url.clone(),
            reason: "missing_kadocomi_series_title",
        })?;

    let work_code = json_str(work, &["code", "id"]).map(str::to_owned);
    let cover = json_str(work, &["coverUrl", "thumbnail", "imageUrl"])
        .and_then(|s| abs_url(page_url, s))
        .or_else(|| extract_og_image(&doc, page_url));

    let episodes_arr = next
        .pointer("/props/pageProps/dehydratedState/queries/0/state/data/firstEpisodes/result")
        .or_else(|| next.pointer("/props/pageProps/episodes"))
        .or_else(|| work.get("episodes"))
        .and_then(Value::as_array);
    let chapters = finalize_chapter_order(parse_kadocomi_episodes(
        episodes_arr,
        page_url,
        work_code.as_deref(),
    ));

    let mut manga = Manga::minimal(
        page_url.clone(),
        SiteId::known("comic_walker"),
        title.clone(),
        cover,
        chapters,
    );
    manga.source_id = work_code.map(|c| format!("comic_walker:{c}"));
    manga.description = json_str(work, &["summary", "description"])
        .map(str::to_owned)
        .or_else(|| extract_og_description(&doc));
    if let Some(authors) = work.get("authors").and_then(Value::as_array) {
        manga.authors = authors
            .iter()
            .filter_map(|a| a.as_str().or_else(|| json_str(a, &["name"])))
            .map(str::to_owned)
            .collect();
    }
    let raw_rating = json_str(work, &["ageRating", "rating"])
        .or_else(|| json_bool(work, &["isAdult"]).filter(|&b| b).map(|_| "18+"));
    manga.age_rating = normalize_jp_age_rating(raw_rating, &manga.tags, &title);
    manga.language = Some("ja".to_owned());
    manga.available_languages = vec!["ja".to_owned()];
    manga.scanlation_group = Some("KadoComi".to_owned());
    Ok(manga)
}

fn parse_kadocomi_episodes(
    arr: Option<&Vec<Value>>,
    page_url: &Url,
    work_code: Option<&str>,
) -> Vec<ChapterRef> {
    let Some(items) = arr else {
        return Vec::new();
    };
    let mut out = Vec::new();
    for ep in items {
        let ep_id = json_str(ep, &["id", "code"]);
        let ep_url = json_str(ep, &["url", "viewerUrl"])
            .and_then(|s| abs_url(page_url, s))
            .or_else(|| {
                let eid = ep_id?;
                match work_code {
                    Some(w) => abs_url(page_url, &format!("/detail/{w}/episodes/{eid}")),
                    None => abs_url(page_url, &format!("/viewer/{eid}")),
                }
            });
        let Some(url) = ep_url else {
            continue;
        };
        let name = json_str(ep, &["title", "subTitle", "name"])
            .unwrap_or("Episode")
            .to_owned();
        let is_free = json_bool(ep, &["isFree", "isActive"]);
        let is_wait_free = json_bool(ep, &["isWaitFree", "waitFree", "hasFreeTicket"]);
        let point = json_u64(ep, &["point", "price"]);
        let status = json_str(ep, &["serviceStatus", "accessStatus", "status"]);
        let wait_free_at =
            json_str(ep, &["waitFreeAt", "wait_free_at", "freeAt"]).map(str::to_owned);

        let mut ch = ChapterRef::simple(url, name.clone(), extract_episode_number_jp(&name));
        ch.source_id = ep_id.map(|id| format!("comic_walker:{id}"));
        ch.access_state = classify_jp_access_state(is_free, is_wait_free, point, status);
        ch.wait_free_at = wait_free_at;
        ch.published_at = json_str(ep, &["updateDate", "publishedAt"]).map(str::to_owned);
        ch.language = Some("ja".to_owned());
        ch.scanlation_group = Some("KadoComi".to_owned());
        out.push(ch);
    }
    out
}

/// Parses a `KadoComi` episode viewer JSON (`manuscripts[]`) into [`Chapter`] with `XorMask`
/// (`drmHash`) or `TilePermutation` descrambling specs.
///
/// # Errors
///
/// Returns [`ScrapeError`] with `PaywallOrSubscriptionRequired` for locked episodes or
/// [`ScrapeError::MissingImages`] if zero manuscripts exist.
pub fn parse_viewer_json(json_text: &str, episode_url: &Url) -> Result<Chapter, ScrapeError> {
    let val: Value = serde_json::from_str(json_text).map_err(|e| ScrapeError::ApiFailure {
        service: "comic_walker".to_owned(),
        url: episode_url.as_str().to_owned(),
        status: None,
        detail: format!("invalid KadoComi viewer JSON: {e}"),
    })?;

    let root = val
        .pointer("/props/pageProps/episode")
        .or_else(|| val.get("episode"))
        .unwrap_or(&val);
    let access_state = classify_jp_access_state(
        json_bool(root, &["isFree", "isActive"]),
        json_bool(root, &["isWaitFree", "waitFree"]),
        json_u64(root, &["point", "price"]),
        json_str(root, &["serviceStatus", "status"]),
    );

    let manuscripts = root
        .get("manuscripts")
        .or_else(|| val.get("manuscripts"))
        .or_else(|| val.pointer("/data/manuscripts"))
        .and_then(Value::as_array);
    let headers = jp_image_headers(episode_url, &[]);

    let mut images = Vec::new();
    if let Some(items) = manuscripts {
        for item in items {
            let Some(raw_url) = json_str(item, &["drmImageUrl", "imageUrl", "url"]) else {
                continue;
            };
            let Some(img_url) = abs_url(episode_url, raw_url) else {
                continue;
            };
            let drm_mode = json_str(item, &["drmMode"]).unwrap_or("");
            let descramble = if drm_mode.eq_ignore_ascii_case("xor") {
                json_str(item, &["drmHash", "xorKey"]).map(|k| DescrambleSpec::XorMask {
                    key_hex: k.to_owned(),
                })
            } else if let Some(scramble) = json_str(item, &["scramble", "tileOrder"]) {
                let cols = json_u64(item, &["cols"])
                    .and_then(|n| u32::try_from(n).ok())
                    .filter(|&n| n > 0)
                    .unwrap_or(4);
                let rows = json_u64(item, &["rows"])
                    .and_then(|n| u32::try_from(n).ok())
                    .filter(|&n| n > 0)
                    .unwrap_or(4);
                parse_comici_tile_order(scramble, cols, rows).map(|order| {
                    DescrambleSpec::TilePermutation {
                        cols,
                        rows,
                        order,
                        tile_width: None,
                        tile_height: None,
                    }
                })
            } else {
                None
            };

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
                "KadoComi episode requires wait-for-free unlock or coins",
            ));
        }
        return Err(ScrapeError::MissingImages {
            url: episode_url.clone(),
        });
    }

    Ok(Chapter {
        url: episode_url.clone(),
        name: json_str(root, &["title", "name"])
            .unwrap_or("Episode")
            .to_owned(),
        images,
        prev: json_str(root, &["prevEpisodeUrl"]).and_then(|u| abs_url(episode_url, u)),
        next: json_str(root, &["nextEpisodeUrl"]).and_then(|u| abs_url(episode_url, u)),
        manga_url: json_str(root, &["workUrl"]).and_then(|u| abs_url(episode_url, u)),
    })
}

async fn resolve_chapter_page(
    http: &HttpClient,
    html: &str,
    final_url: &Url,
) -> Result<Resolved, ScrapeError> {
    let (title, og_img, series_url) = {
        let doc = Html::parse_document(html);
        let next = extract_script_json_by_id(&doc, "__NEXT_DATA__").ok_or_else(|| {
            ScrapeError::NotRecognized {
                url: final_url.clone(),
                reason: "missing_kadocomi_episode_data",
            }
        })?;
        let title = next
            .pointer("/props/pageProps/episode/title")
            .and_then(Value::as_str)
            .map(str::to_owned)
            .or_else(|| extract_og_title(&doc))
            .unwrap_or_else(|| "Episode".to_owned());
        let og_img = extract_og_image(&doc, final_url);
        let segs = path_segments(final_url);
        let series_url = next
            .pointer("/props/pageProps/episode/workUrl")
            .and_then(Value::as_str)
            .and_then(|u| abs_url(final_url, u))
            .or_else(|| {
                next.pointer("/props/pageProps/work/code")
                    .or_else(|| next.pointer("/props/pageProps/episode/workCode"))
                    .and_then(Value::as_str)
                    .and_then(|c| abs_url(final_url, &format!("/detail/{c}")))
            })
            .or_else(|| match segs.as_slice() {
                ["detail", id, "episodes", ..] if !id.is_empty() => {
                    abs_url(final_url, &format!("/detail/{id}"))
                }
                _ => None,
            });
        (title, og_img, series_url)
    };
    let ch_ref = ChapterRef::simple(
        final_url.clone(),
        title.clone(),
        extract_episode_number_jp(&title),
    );
    if let Some(ref s_url) = series_url
        && let Ok(series_page) = http.fetch_html(s_url).await
        && let Ok(manga) = parse_series_html(&series_page.html, &series_page.final_url)
    {
        let at = find_matching_chapter_ref(&manga.chapters, final_url, ch_ref);
        return Ok(Resolved::Chapter {
            manga: Box::new(manga),
            at: Box::new(at),
        });
    }
    let mut manga = Manga::minimal(
        series_url.unwrap_or_else(|| final_url.clone()),
        SiteId::known("comic_walker"),
        title,
        og_img,
        vec![ch_ref.clone()],
    );
    manga.language = Some("ja".to_owned());
    Ok(Resolved::Chapter {
        manga: Box::new(manga),
        at: Box::new(ch_ref),
    })
}

#[async_trait]
impl Source for ComicWalkerSource {
    fn id(&self) -> &'static str {
        "comic_walker"
    }

    fn metadata(&self) -> AdapterMetadata {
        AdapterMetadata {
            id: "comic_walker",
            name: "KadoComi (ComicWalker)",
            version: "1.0.0",
            domains: DOMAINS,
            auth_support: AdapterAuthSupport::OptionalUserSession,
            strategies: &[
                ExtractionStrategyKind::SiteAdapter,
                ExtractionStrategyKind::StructuredDataAndApi,
            ],
            known_limitations: &["Supports KadoComi XOR key and tile descrambling"],
        }
    }

    fn matches(&self, url: &Url) -> bool {
        host_in_domains(url, DOMAINS)
    }

    async fn resolve(&self, http: &HttpClient, url: &Url) -> Result<Resolved, ScrapeError> {
        let kind = classify_url(url);
        let page = http.fetch_html(url).await?;
        match kind {
            UrlKind::MangaDetail => {
                let manga = parse_series_html(&page.html, &page.final_url)?;
                Ok(Resolved::Manga(Box::new(manga)))
            }
            UrlKind::ChapterPage => resolve_chapter_page(http, &page.html, &page.final_url).await,
            _ => {
                let doc = Html::parse_document(&page.html);
                let portal = portal_by_id("comic_walker").expect("comic_walker portal registered");
                let mut cat = extract_jp_catalog_page(&doc, &page.final_url, portal, kind, |p| {
                    p.starts_with("/detail/")
                });
                if cat.entries.is_empty()
                    && let Some(next) = extract_script_json_by_id(&doc, "__NEXT_DATA__")
                {
                    cat.entries = crate::source::jp::extract_jp_catalog_entries_from_json(
                        &next,
                        &page.final_url,
                        "comic_walker",
                        &["workCode", "code"],
                        &["title", "name"],
                        &[
                            "coverUrl",
                            "bookCover",
                            "originalThumbnail",
                            "thumbnail",
                            "imageUrl",
                        ],
                        |id| format!("/detail/{id}"),
                    );
                }
                if cat.entries.is_empty() && kind != UrlKind::SearchPage {
                    return Err(ScrapeError::NotRecognized {
                        url: page.final_url,
                        reason: "empty_kadocomi_catalog",
                    });
                }
                Ok(Resolved::Catalog(Box::new(cat)))
            }
        }
    }

    async fn chapter(&self, http: &HttpClient, url: &Url) -> Result<Chapter, ScrapeError> {
        let page = http.fetch_html(url).await?;
        let next = {
            let doc = Html::parse_document(&page.html);
            extract_script_json_by_id(&doc, "__NEXT_DATA__")
        };
        if let Some(next) = next {
            let serialized = next.to_string();
            if let Ok(ch) = parse_viewer_json(&serialized, &page.final_url) {
                return Ok(ch);
            }
            if let Some(ep_id) = next
                .pointer("/props/pageProps/episode/id")
                .and_then(Value::as_str)
            {
                let api_url = Url::parse(&format!(
                    "https://comic-walker.com/api/contents/details/episode?episodeId={ep_id}"
                ))
                .map_err(|e| ScrapeError::InvalidUrl(e.to_string()))?;
                let resp = http
                    .fetch_text_with_headers(
                        &api_url,
                        &[
                            ("Accept", "application/json"),
                            ("Referer", page.final_url.as_str()),
                        ],
                        "comic_walker",
                    )
                    .await?;
                return parse_viewer_json(&resp.html, &page.final_url);
            }
        }
        Err(ScrapeError::NotRecognized {
            url: page.final_url,
            reason: "missing_kadocomi_viewer_payload",
        })
    }
}
