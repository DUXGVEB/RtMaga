//! Shared `Comici+` web manga engine adapter covering all 5 official Japanese portals
//! (`championcross.jp`, `youngchampion.jp`, `younganimal.com`, `takecomic.jp`, `comic-growl.com`).
//!
//! Supports `/series/<hex_id>`, `/episodes/<hex_id>`, viewer `contentsInfo` JSON parsing,
//! coordinate-permutation `TilePermutation` descrambling, chapter access states, and age rating.

use std::sync::LazyLock;

use async_trait::async_trait;
use scraper::{Html, Selector};
use serde_json::Value;
use url::Url;

use crate::descramble::parse_comici_tile_order;
use crate::diagnostics::ExtractionStrategyKind;
use crate::error::ScrapeError;
use crate::http::HttpClient;
use crate::model::{Chapter, ChapterRef, DescrambleSpec, Manga, PageImage, Resolved, SiteId};
use crate::parse::dom::{abs_url, clean_text};
use crate::recognize::UrlKind;
use crate::source::jp::{
    JpPortalInfo, classify_jp_access_state, extract_episode_number_jp, extract_jp_catalog_page,
    extract_og_description, extract_og_image, extract_og_title, extract_script_json_by_id,
    finalize_chapter_order, host_in_domains, jp_image_headers, json_bool, json_str, json_u64,
    normalize_jp_age_rating, origin_string, path_segments, paywall_error,
};
use crate::source::{AdapterAuthSupport, AdapterMetadata, Source};

static VIEWER_EL_SEL: LazyLock<Selector> = LazyLock::new(|| {
    Selector::parse("#comici-viewer, [comici-viewer-id], [data-comici-viewer-id]")
        .expect("static Comici+ viewer selector is valid")
});

static EPISODE_LINK_SEL: LazyLock<Selector> = LazyLock::new(|| {
    Selector::parse("a[href*='/episodes/'], .series-ep-list-item")
        .expect("static Comici+ episode selector is valid")
});

static LINK_SEL: LazyLock<Selector> =
    LazyLock::new(|| Selector::parse("a[href]").expect("static link selector is valid"));

/// Source adapter parameterized for any of the 5 official `Comici+` Japanese portals.
#[derive(Debug, Clone, Copy)]
pub struct ComiciSource {
    portal: &'static JpPortalInfo,
}

impl ComiciSource {
    /// Creates a [`ComiciSource`] bound to `portal`.
    #[must_use]
    pub const fn new(portal: &'static JpPortalInfo) -> Self {
        Self { portal }
    }
}

/// Classifies a `Comici+` URL into its semantic [`UrlKind`].
#[must_use]
pub fn classify_url(url: &Url) -> UrlKind {
    let segs = path_segments(url);
    match segs.as_slice() {
        [] => UrlKind::WebsiteHome,
        ["series", id, ..] if is_hex_or_slug(id) => UrlKind::MangaDetail,
        ["episodes", id, ..] if is_hex_or_slug(id) => UrlKind::ChapterPage,
        ["search", ..] => UrlKind::SearchPage,
        _ => UrlKind::CatalogPage,
    }
}

fn is_hex_or_slug(s: &str) -> bool {
    !s.is_empty()
        && s.bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
}

/// Extracted `Comici+` viewer attributes needed to query `/book/contentsInfo`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ComiciViewerBootstrap {
    /// Viewer episode hex identifier (`comici-viewer-id`).
    pub viewer_id: String,
    /// Optional member identifier (`data-member-jwt` / `comici-member-id`, defaults to `"0"`).
    pub member_id: String,
    /// Optional total page count declared on the viewer element.
    pub page_count: Option<u32>,
    /// Episode title discovered from HTML metadata.
    pub title: String,
    /// Optional parent series URL.
    pub series_url: Option<Url>,
}

/// Extracts `Comici+` viewer bootstrap parameters from an episode HTML page.
#[must_use]
pub fn extract_viewer_bootstrap(html: &str, page_url: &Url) -> Option<ComiciViewerBootstrap> {
    let doc = Html::parse_document(html);
    let viewer_el = doc.select(&VIEWER_EL_SEL).next();
    let viewer_id = viewer_el
        .and_then(|el| {
            el.value()
                .attr("comici-viewer-id")
                .or_else(|| el.value().attr("data-comici-viewer-id"))
        })
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_owned)
        .or_else(|| {
            let segs = path_segments(page_url);
            match segs.as_slice() {
                ["episodes", id, ..] => Some((*id).to_owned()),
                _ => None,
            }
        })?;

    let member_id = viewer_el
        .and_then(|el| {
            el.value()
                .attr("comici-member-id")
                .or_else(|| el.value().attr("data-comici-member-id"))
        })
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or("0")
        .to_owned();

    let page_count = viewer_el
        .and_then(|el| el.value().attr("data-page-count"))
        .and_then(|s| s.parse::<u32>().ok());

    let series_url = doc.select(&LINK_SEL).find_map(|a| {
        let href = a.value().attr("href")?;
        href.contains("/series/").then(|| abs_url(page_url, href))?
    });

    let title = extract_og_title(&doc).unwrap_or_else(|| "Episode".to_owned());

    Some(ComiciViewerBootstrap {
        viewer_id,
        member_id,
        page_count,
        title,
        series_url,
    })
}

/// Parses a `Comici+` `/book/contentsInfo` JSON response into ordered [`PageImage`] entries with
/// `TilePermutation` descrambling specifications.
///
/// # Errors
///
/// Returns [`ScrapeError`] with `PaywallOrSubscriptionRequired` if the API reports a locked/paid
/// episode, or [`ScrapeError::MissingImages`] if zero pages are returned.
pub fn parse_viewer_contents_json(
    json_text: &str,
    episode_url: &Url,
    portal: &JpPortalInfo,
) -> Result<Chapter, ScrapeError> {
    let val: Value = serde_json::from_str(json_text).map_err(|e| ScrapeError::ApiFailure {
        service: portal.id.to_owned(),
        url: episode_url.as_str().to_owned(),
        status: None,
        detail: format!("invalid Comici+ contentsInfo JSON: {e}"),
    })?;

    let code = json_u64(&val, &["code"]);
    let message = json_str(&val, &["message", "error"]);
    let is_locked = code.is_some_and(|c| c != 1000 && c != 200 && c != 0)
        || message.is_some_and(|m| {
            let state = classify_jp_access_state(None, None, None, Some(m));
            state.is_restricted()
        });

    let result_arr = val.get("result").and_then(Value::as_array);
    let headers = jp_image_headers(episode_url, &[]);
    let mut images = Vec::new();

    if let Some(items) = result_arr {
        for item in items {
            let Some(raw_url) = json_str(item, &["imageUrl", "url", "src"]) else {
                continue;
            };
            let Some(img_url) = abs_url(episode_url, raw_url) else {
                continue;
            };
            let cols = json_u64(item, &["cols", "divideX"])
                .and_then(|n| u32::try_from(n).ok())
                .filter(|&n| n > 0)
                .unwrap_or(4);
            let rows = json_u64(item, &["rows", "divideY"])
                .and_then(|n| u32::try_from(n).ok())
                .filter(|&n| n > 0)
                .unwrap_or(4);
            let tile_w = json_u64(item, &["tileWidth"]).and_then(|n| u32::try_from(n).ok());
            let tile_h = json_u64(item, &["tileHeight"]).and_then(|n| u32::try_from(n).ok());

            let descramble = json_str(item, &["scramble", "scrambleOrder"])
                .and_then(|s| parse_comici_tile_order(s, cols, rows))
                .or_else(|| {
                    item.get("scramble")
                        .and_then(Value::as_array)
                        .and_then(|arr| {
                            let nums: Option<Vec<usize>> = arr
                                .iter()
                                .map(|v| v.as_u64().and_then(|n| usize::try_from(n).ok()))
                                .collect();
                            nums.filter(|v| {
                                usize::try_from(cols)
                                    .ok()
                                    .and_then(|c| {
                                        usize::try_from(rows).ok().and_then(|r| c.checked_mul(r))
                                    })
                                    .is_some_and(|total| v.len() == total)
                            })
                        })
                })
                .map(|order| DescrambleSpec::TilePermutation {
                    cols,
                    rows,
                    order,
                    tile_width: tile_w,
                    tile_height: tile_h,
                });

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
        if is_locked {
            return Err(paywall_error(
                episode_url,
                message.unwrap_or("Comici+ episode requires purchase or wait-for-free unlock"),
            ));
        }
        return Err(ScrapeError::MissingImages {
            url: episode_url.clone(),
        });
    }

    let name = json_str(&val, &["title", "episodeTitle"])
        .unwrap_or("Episode")
        .to_owned();
    let prev = json_str(&val, &["prevEpisodeUrl"]).and_then(|u| abs_url(episode_url, u));
    let next = json_str(&val, &["nextEpisodeUrl"]).and_then(|u| abs_url(episode_url, u));
    let manga_url = json_str(&val, &["seriesUrl"]).and_then(|u| abs_url(episode_url, u));

    Ok(Chapter {
        url: episode_url.clone(),
        name,
        images,
        prev,
        next,
        manga_url,
    })
}

/// Parses a `Comici+` series HTML page (`/series/<hex_id>`) into [`Manga`].
///
/// # Errors
///
/// Returns [`ScrapeError::NotRecognized`] if the page lacks series title or episodes.
pub fn parse_series_html(
    html: &str,
    page_url: &Url,
    portal: &JpPortalInfo,
) -> Result<Manga, ScrapeError> {
    let doc = Html::parse_document(html);
    let embedded = extract_script_json_by_id(&doc, "__NEXT_DATA__")
        .or_else(|| extract_script_json_by_id(&doc, "series-json"));

    let title = embedded
        .as_ref()
        .and_then(|v| {
            json_str(v, &["title", "name"]).or_else(|| {
                v.pointer("/props/pageProps/series/title")
                    .and_then(Value::as_str)
            })
        })
        .map(str::to_owned)
        .or_else(|| extract_og_title(&doc))
        .ok_or_else(|| ScrapeError::NotRecognized {
            url: page_url.clone(),
            reason: "missing_comici_series_title",
        })?;

    let mut chapters = embedded
        .as_ref()
        .map(|v| parse_episodes_from_json(v, page_url, portal))
        .unwrap_or_default();
    if chapters.is_empty() {
        chapters = parse_episodes_from_html(&doc, page_url, portal);
    }
    let chapters = finalize_chapter_order(chapters);
    if chapters.is_empty() {
        return Err(ScrapeError::NotRecognized {
            url: page_url.clone(),
            reason: "missing_comici_series_episodes",
        });
    }

    let cover = embedded
        .as_ref()
        .and_then(|v| {
            json_str(v, &["thumbnail", "coverUrl", "imageUrl"]).or_else(|| {
                v.pointer("/props/pageProps/series/thumbnailUrl")
                    .and_then(Value::as_str)
            })
        })
        .and_then(|s| abs_url(page_url, s))
        .or_else(|| extract_og_image(&doc, page_url));

    let raw_rating = embedded.as_ref().and_then(|v| {
        json_str(v, &["ageRating", "rating"])
            .or_else(|| json_bool(v, &["isAdult"]).filter(|&b| b).map(|_| "18+"))
    });

    let mut manga = Manga::minimal(
        page_url.clone(),
        SiteId::known(portal.id),
        title.clone(),
        cover,
        chapters,
    );
    manga.description = extract_og_description(&doc);
    manga.language = Some("ja".to_owned());
    manga.available_languages = vec!["ja".to_owned()];
    manga.scanlation_group = Some(portal.name.to_owned());
    manga.age_rating = normalize_jp_age_rating(raw_rating, &manga.tags, &title);
    Ok(manga)
}

fn parse_episodes_from_json(val: &Value, page_url: &Url, portal: &JpPortalInfo) -> Vec<ChapterRef> {
    let items = val
        .get("episodes")
        .or_else(|| val.pointer("/props/pageProps/episodes"))
        .or_else(|| val.pointer("/props/pageProps/series/episodes"))
        .and_then(Value::as_array);
    let Some(list) = items else {
        return Vec::new();
    };
    let mut out = Vec::new();
    for ep in list {
        let ep_url = json_str(ep, &["url", "viewerUrl"])
            .and_then(|u| abs_url(page_url, u))
            .or_else(|| {
                json_str(ep, &["id", "episodeId", "viewerId"])
                    .and_then(|id| abs_url(page_url, &format!("/episodes/{id}")))
            });
        let Some(url) = ep_url else {
            continue;
        };
        let name = json_str(ep, &["title", "name"])
            .unwrap_or("Episode")
            .to_owned();
        let is_free = json_bool(ep, &["isFree", "free"]);
        let is_wait_free = json_bool(ep, &["isWaitFree", "waitFree", "isFreeTicket"]);
        let point = json_u64(ep, &["point", "price"]);
        let label = json_str(ep, &["status", "accessType", "badge"]);
        let wait_free_at =
            json_str(ep, &["waitFreeAt", "wait_free_at", "freeAt"]).map(str::to_owned);

        let mut ch = ChapterRef::simple(url, name.clone(), extract_episode_number_jp(&name));
        ch.access_state = classify_jp_access_state(is_free, is_wait_free, point, label);
        ch.wait_free_at = wait_free_at;
        ch.published_at = json_str(ep, &["publishedAt", "releaseDate"]).map(str::to_owned);
        ch.language = Some("ja".to_owned());
        ch.scanlation_group = Some(portal.name.to_owned());
        out.push(ch);
    }
    out
}

fn parse_episodes_from_html(doc: &Html, base_url: &Url, portal: &JpPortalInfo) -> Vec<ChapterRef> {
    let mut out = Vec::new();
    for el in doc.select(&EPISODE_LINK_SEL) {
        let anchor = if el.value().name() == "a" {
            Some(el)
        } else {
            el.select(&LINK_SEL).next()
        };
        let Some(a) = anchor else {
            continue;
        };
        let Some(href) = a.value().attr("href") else {
            continue;
        };
        if !href.contains("/episodes/") {
            continue;
        }
        let Some(url) = abs_url(base_url, href) else {
            continue;
        };
        let name = clean_text(&el.text().collect::<String>());
        let label = el
            .value()
            .attr("data-access")
            .or_else(|| el.value().attr("class"));
        let is_free = el
            .value()
            .attr("data-is-free")
            .map(|v| v == "true" || v == "1");
        let is_wait_free = el
            .value()
            .attr("data-wait-free")
            .map(|v| v == "true" || v == "1");
        let point = el
            .value()
            .attr("data-point")
            .and_then(|s| s.parse::<u64>().ok());
        let wait_free_at = el
            .value()
            .attr("data-wait-free-at")
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(str::to_owned);

        let clean_name = if name.is_empty() {
            "Episode".to_owned()
        } else {
            name
        };
        let mut ch = ChapterRef::simple(
            url,
            clean_name.clone(),
            extract_episode_number_jp(&clean_name),
        );
        ch.access_state = classify_jp_access_state(is_free, is_wait_free, point, label);
        ch.wait_free_at = wait_free_at;
        ch.language = Some("ja".to_owned());
        ch.scanlation_group = Some(portal.name.to_owned());
        out.push(ch);
    }
    out
}

#[async_trait]
impl Source for ComiciSource {
    fn id(&self) -> &'static str {
        self.portal.id
    }

    fn metadata(&self) -> AdapterMetadata {
        AdapterMetadata {
            id: self.portal.id,
            name: self.portal.name,
            version: "1.0.0",
            domains: self.portal.domains,
            auth_support: AdapterAuthSupport::OptionalUserSession,
            strategies: &[
                ExtractionStrategyKind::SiteAdapter,
                ExtractionStrategyKind::StructuredDataAndApi,
            ],
            known_limitations: &[
                "Tile-scrambled pages require Comici+ contentsInfo permutation metadata",
            ],
        }
    }

    fn matches(&self, url: &Url) -> bool {
        host_in_domains(url, self.portal.domains)
    }

    async fn resolve(&self, http: &HttpClient, url: &Url) -> Result<Resolved, ScrapeError> {
        let kind = classify_url(url);
        let page = http.fetch_html(url).await?;
        match kind {
            UrlKind::MangaDetail => {
                let manga = parse_series_html(&page.html, &page.final_url, self.portal)?;
                Ok(Resolved::Manga(Box::new(manga)))
            }
            UrlKind::ChapterPage => {
                let boot =
                    extract_viewer_bootstrap(&page.html, &page.final_url).ok_or_else(|| {
                        ScrapeError::NotRecognized {
                            url: page.final_url.clone(),
                            reason: "missing_comici_viewer_bootstrap",
                        }
                    })?;
                let ch_ref = ChapterRef::simple(
                    page.final_url.clone(),
                    boot.title.clone(),
                    extract_episode_number_jp(&boot.title),
                );
                if let Some(series_url) = boot.series_url
                    && let Ok(parent_page) = http.fetch_html(&series_url).await
                    && let Ok(manga) =
                        parse_series_html(&parent_page.html, &parent_page.final_url, self.portal)
                {
                    let matched = manga
                        .chapters
                        .iter()
                        .find(|c| c.url == page.final_url)
                        .cloned()
                        .unwrap_or(ch_ref);
                    return Ok(Resolved::Chapter {
                        manga: Box::new(manga),
                        at: Box::new(matched),
                    });
                }
                let mut manga = Manga::minimal(
                    page.final_url.clone(),
                    SiteId::known(self.portal.id),
                    boot.title,
                    None,
                    vec![ch_ref.clone()],
                );
                manga.language = Some("ja".to_owned());
                manga.scanlation_group = Some(self.portal.name.to_owned());
                Ok(Resolved::Chapter {
                    manga: Box::new(manga),
                    at: Box::new(ch_ref),
                })
            }
            _ => {
                let doc = Html::parse_document(&page.html);
                let mut cat =
                    extract_jp_catalog_page(&doc, &page.final_url, self.portal, kind, |p| {
                        p.starts_with("/series/") || p.starts_with("/episodes/")
                    });
                if cat.entries.is_empty()
                    && let Some(next) = extract_script_json_by_id(&doc, "__NEXT_DATA__")
                {
                    cat.entries = crate::source::jp::extract_jp_catalog_entries_from_json(
                        &next,
                        &page.final_url,
                        self.portal.id,
                        &["seriesHash", "seriesId", "id"],
                        &["title", "name"],
                        &["thumbnailUrl", "thumbnail", "coverUrl", "imageUrl"],
                        |id| format!("/series/{id}"),
                    );
                }
                if cat.entries.is_empty() && kind != UrlKind::SearchPage {
                    return Err(ScrapeError::NotRecognized {
                        url: page.final_url,
                        reason: "empty_comici_catalog",
                    });
                }
                Ok(Resolved::Catalog(Box::new(cat)))
            }
        }
    }

    async fn chapter(&self, http: &HttpClient, url: &Url) -> Result<Chapter, ScrapeError> {
        let page = http.fetch_html(url).await?;
        let boot = extract_viewer_bootstrap(&page.html, &page.final_url).ok_or_else(|| {
            ScrapeError::NotRecognized {
                url: page.final_url.clone(),
                reason: "missing_comici_viewer_bootstrap",
            }
        })?;
        let origin =
            origin_string(&page.final_url).unwrap_or_else(|| self.portal.base_url.to_owned());
        let page_to = boot.page_count.unwrap_or(100);
        let api_url = Url::parse(&format!(
            "{origin}/book/contentsInfo?user-id={}&comici-viewer-id={}&page-from=0&page-to={page_to}",
            boot.member_id, boot.viewer_id
        ))
        .map_err(|e| ScrapeError::InvalidUrl(e.to_string()))?;

        let api_resp = http
            .fetch_text_with_headers(
                &api_url,
                &[
                    ("Accept", "application/json"),
                    ("Referer", page.final_url.as_str()),
                ],
                self.portal.id,
            )
            .await?;

        let mut chapter = parse_viewer_contents_json(&api_resp.html, &page.final_url, self.portal)?;
        if chapter.name == "Episode" && !boot.title.is_empty() {
            chapter.name = boot.title;
        }
        if chapter.manga_url.is_none() {
            chapter.manga_url = boot.series_url;
        }
        Ok(chapter)
    }
}
