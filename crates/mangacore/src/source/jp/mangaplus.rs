//! Official `MANGA Plus by SHUEISHA` (`mangaplus.shueisha.co.jp`) adapter.
//!
//! Supports `/titles/<id>` series pages and `/viewer/<id>` chapter pages via both JSON
//! (`?format=json`) and zero-dependency protobuf wire-format decoding, extracting
//! `Free`/`WaitFree`/`Locked` ticket & subscription states, `age_rating`, and repeating
//! `XorMask` (`encryptionKey`) page descrambling specs.

use async_trait::async_trait;
use serde_json::Value;
use url::Url;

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
    extract_episode_number_jp, finalize_chapter_order, host_in_domains, jp_image_headers,
    json_bool, json_str, json_u64, normalize_jp_age_rating, path_segments, paywall_error,
};
use crate::source::{AdapterAuthSupport, AdapterMetadata, Source};

const DOMAINS: &[&str] = &[
    "mangaplus.shueisha.co.jp",
    "www.mangaplus.shueisha.co.jp",
    "jumpg-webapi.tokyo-cdn.com",
];

const API_BASE: &str = "https://jumpg-webapi.tokyo-cdn.com/api";

/// Dedicated source adapter for `MANGA Plus by SHUEISHA` (`mangaplus.shueisha.co.jp`).
#[derive(Debug, Default, Clone, Copy)]
pub struct MangaPlusSource;

/// Classifies a `MANGA Plus` URL into its semantic [`UrlKind`].
#[must_use]
pub fn classify_url(url: &Url) -> UrlKind {
    let segs = path_segments(url);
    match segs.as_slice() {
        [] => UrlKind::WebsiteHome,
        ["titles", id, ..] if id.bytes().all(|b| b.is_ascii_digit()) && !id.is_empty() => {
            UrlKind::MangaDetail
        }
        ["viewer", id, ..] if id.bytes().all(|b| b.is_ascii_digit()) && !id.is_empty() => {
            UrlKind::ChapterPage
        }
        _ => UrlKind::CatalogPage,
    }
}

/// Extracts numeric title ID from `/titles/<id>`.
#[must_use]
pub fn extract_title_id(url: &Url) -> Option<String> {
    let segs = path_segments(url);
    match segs.as_slice() {
        ["titles", id, ..] if !id.is_empty() && id.bytes().all(|b| b.is_ascii_digit()) => {
            Some((*id).to_owned())
        }
        _ => None,
    }
}

/// Extracts numeric chapter ID from `/viewer/<id>`.
#[must_use]
pub fn extract_chapter_id(url: &Url) -> Option<String> {
    let segs = path_segments(url);
    match segs.as_slice() {
        ["viewer", id, ..] if !id.is_empty() && id.bytes().all(|b| b.is_ascii_digit()) => {
            Some((*id).to_owned())
        }
        _ => None,
    }
}

/// Parses a `MANGA Plus` JSON `title_detailV3` response into [`Manga`].
///
/// # Errors
///
/// Returns [`ScrapeError::ApiFailure`] if the JSON cannot be parsed or lacks `titleDetailView`.
pub fn parse_title_detail_json(json_text: &str, page_url: &Url) -> Result<Manga, ScrapeError> {
    let val: Value = serde_json::from_str(json_text).map_err(|e| ScrapeError::ApiFailure {
        service: "mangaplus".to_owned(),
        url: page_url.as_str().to_owned(),
        status: None,
        detail: format!("invalid MANGA Plus title JSON: {e}"),
    })?;

    let detail = val
        .pointer("/success/titleDetailView")
        .or_else(|| val.get("titleDetailView"))
        .unwrap_or(&val);
    let title_obj = detail.get("title").unwrap_or(detail);

    let name = json_str(title_obj, &["name", "title"])
        .ok_or_else(|| ScrapeError::NotRecognized {
            url: page_url.clone(),
            reason: "missing_mangaplus_title_name",
        })?
        .to_owned();
    let title_id = json_u64(title_obj, &["titleId", "id"])
        .map(|n| n.to_string())
        .or_else(|| extract_title_id(page_url));
    let cover = json_str(title_obj, &["portraitImageUrl", "landscapeImageUrl"])
        .and_then(|s| abs_url(page_url, s));

    let mut chapters = Vec::new();
    collect_chapter_list(
        detail.get("firstChapterList").and_then(Value::as_array),
        ChapterAccessState::Free,
        page_url,
        &mut chapters,
    );
    if let Some(groups) = detail.get("chapterListGroup").and_then(Value::as_array) {
        for group in groups {
            collect_chapter_list(
                group.get("firstChapterList").and_then(Value::as_array),
                ChapterAccessState::Free,
                page_url,
                &mut chapters,
            );
            collect_chapter_list(
                group.get("midChapterList").and_then(Value::as_array),
                ChapterAccessState::WaitFree,
                page_url,
                &mut chapters,
            );
            collect_chapter_list(
                group.get("lastChapterList").and_then(Value::as_array),
                ChapterAccessState::Free,
                page_url,
                &mut chapters,
            );
        }
    }
    collect_chapter_list(
        detail.get("lastChapterList").and_then(Value::as_array),
        ChapterAccessState::Free,
        page_url,
        &mut chapters,
    );
    let chapters = finalize_chapter_order(chapters);

    let mut manga = Manga::minimal(
        page_url.clone(),
        SiteId::known("mangaplus"),
        name.clone(),
        cover,
        chapters,
    );
    manga.source_id = title_id.map(|id| format!("mangaplus:{id}"));
    manga.description = json_str(detail, &["overview"]).map(str::to_owned);
    if let Some(author) = json_str(title_obj, &["author"]) {
        manga.authors = vec![author.to_owned()];
    }
    let raw_rating = json_str(detail, &["rating"])
        .or_else(|| {
            detail
                .pointer("/titleLabels/rating")
                .and_then(Value::as_str)
        })
        .or_else(|| json_str(title_obj, &["rating"]));
    manga.age_rating = normalize_jp_age_rating(raw_rating, &manga.tags, &name);
    let lang = json_str(title_obj, &["language"]).map_or_else(
        || "ja".to_owned(),
        |l| l.to_ascii_lowercase().chars().take(2).collect(),
    );
    manga.language = Some(lang.clone());
    manga.available_languages = vec![lang];
    manga.scanlation_group = Some("MANGA Plus".to_owned());
    Ok(manga)
}

fn collect_chapter_list(
    arr: Option<&Vec<Value>>,
    default_state: ChapterAccessState,
    page_url: &Url,
    out: &mut Vec<ChapterRef>,
) {
    let Some(items) = arr else {
        return;
    };
    for ch in items {
        let Some(cid) = json_u64(ch, &["chapterId", "id"]) else {
            continue;
        };
        let Some(url) = abs_url(page_url, &format!("/viewer/{cid}")) else {
            continue;
        };
        let num_label = json_str(ch, &["name"]).unwrap_or("");
        let sub = json_str(ch, &["subTitle"]).unwrap_or("");
        let display = match (num_label.is_empty(), sub.is_empty()) {
            (false, false) => format!("{num_label}: {sub}"),
            (false, true) => num_label.to_owned(),
            (true, false) => sub.to_owned(),
            (true, true) => format!("Chapter {cid}"),
        };

        let is_locked = json_bool(ch, &["isLocked", "isSubscriptionOnly"]).unwrap_or(false)
            || json_str(ch, &["accessType"]).is_some_and(|s| {
                s.eq_ignore_ascii_case("locked") || s.eq_ignore_ascii_case("subscription")
            });
        let is_ticket = json_bool(ch, &["isTicket", "isFreeTicket", "isWaitFree"]).unwrap_or(false)
            || json_str(ch, &["accessType"]).is_some_and(|s| {
                s.eq_ignore_ascii_case("ticket") || s.eq_ignore_ascii_case("wait_free")
            });

        let access_state = if is_locked {
            ChapterAccessState::Locked
        } else if is_ticket {
            ChapterAccessState::WaitFree
        } else {
            default_state
        };

        let wait_free_at = json_str(ch, &["waitFreeAt", "freeAt"])
            .map(str::to_owned)
            .or_else(|| {
                (access_state == ChapterAccessState::WaitFree)
                    .then(|| json_u64(ch, &["startTimeStamp"]).map(|ts| ts.to_string()))
                    .flatten()
            });

        let mut cref =
            ChapterRef::simple(url, display.clone(), extract_episode_number_jp(&display));
        cref.source_id = Some(format!("mangaplus:{cid}"));
        cref.access_state = access_state;
        cref.wait_free_at = wait_free_at;
        cref.published_at = json_u64(ch, &["startTimeStamp"]).map(|ts| ts.to_string());
        cref.scanlation_group = Some("MANGA Plus".to_owned());
        out.push(cref);
    }
}

/// Parses a `MANGA Plus` JSON `manga_viewer` response into [`Chapter`] with repeating `XorMask`
/// (`encryptionKey`) page descrambling specs.
///
/// # Errors
///
/// Returns [`ScrapeError`] with `PaywallOrSubscriptionRequired` for ticket/subscription-locked
/// chapters or [`ScrapeError::MissingImages`] if zero manga pages exist.
pub fn parse_manga_viewer_json(json_text: &str, chapter_url: &Url) -> Result<Chapter, ScrapeError> {
    let val: Value = serde_json::from_str(json_text).map_err(|e| ScrapeError::ApiFailure {
        service: "mangaplus".to_owned(),
        url: chapter_url.as_str().to_owned(),
        status: None,
        detail: format!("invalid MANGA Plus viewer JSON: {e}"),
    })?;

    if let Some(err_obj) = val.get("error") {
        let msg = json_str(err_obj, &["body", "subject", "message"])
            .unwrap_or("MANGA Plus chapter requires ticket or subscription");
        return Err(paywall_error(chapter_url, msg));
    }

    let viewer = val
        .pointer("/success/mangaViewer")
        .or_else(|| val.get("mangaViewer"))
        .unwrap_or(&val);

    let headers = jp_image_headers(chapter_url, &[]);
    let mut images = Vec::new();
    if let Some(pages) = viewer.get("pages").and_then(Value::as_array) {
        for page in pages {
            let mp = page.get("mangaPage").unwrap_or(page);
            let Some(raw_url) = json_str(mp, &["imageUrl"]) else {
                continue;
            };
            let Some(img_url) = abs_url(chapter_url, raw_url) else {
                continue;
            };
            let descramble = json_str(mp, &["encryptionKey"]).map(|hex| DescrambleSpec::XorMask {
                key_hex: hex.to_owned(),
            });
            images.push(PageImage {
                url: img_url,
                fallbacks: Vec::new(),
                referer: chapter_url.clone(),
                descramble,
                headers: headers.clone(),
            });
        }
    }

    if images.is_empty() {
        return Err(ScrapeError::MissingImages {
            url: chapter_url.clone(),
        });
    }

    let name = json_str(viewer, &["chapterName", "titleName"])
        .unwrap_or("Chapter")
        .to_owned();
    let prev = json_u64(viewer, &["prevChapterId"])
        .filter(|&id| id > 0)
        .and_then(|id| abs_url(chapter_url, &format!("/viewer/{id}")));
    let next = json_u64(viewer, &["nextChapterId"])
        .filter(|&id| id > 0)
        .and_then(|id| abs_url(chapter_url, &format!("/viewer/{id}")));
    let manga_url = json_u64(viewer, &["titleId"])
        .filter(|&id| id > 0)
        .and_then(|id| abs_url(chapter_url, &format!("/titles/{id}")));

    Ok(Chapter {
        url: chapter_url.clone(),
        name,
        images,
        prev,
        next,
        manga_url,
    })
}

/// Lightweight zero-dependency protobuf wire-format decoder for `MANGA Plus` `Response.success.mangaViewer`
/// binary payloads (`field 1` = `SuccessResult`, `field 10` = `MangaViewer`, `field 1` = repeated `Page`,
/// `Page.field 1` = `MangaPage { field 1: image_url, field 5: encryption_key }`).
///
/// # Errors
///
/// Returns [`ScrapeError::CorruptedData`] on truncated wire input or [`ScrapeError::MissingImages`]
/// if zero `MangaPage` entries are decoded.
pub fn parse_manga_viewer_protobuf(raw: &[u8], chapter_url: &Url) -> Result<Chapter, ScrapeError> {
    let headers = jp_image_headers(chapter_url, &[]);
    let mut images = Vec::new();
    let mut chapter_name = "Chapter".to_owned();
    let mut title_id: Option<u64> = None;

    for (field_no, wire) in ProtoWireIter::new(raw) {
        if field_no == 1
            && let ProtoWireValue::Bytes(success_bytes) = wire
        {
            for (s_field, s_val) in ProtoWireIter::new(success_bytes) {
                if s_field == 10
                    && let ProtoWireValue::Bytes(viewer_bytes) = s_val
                {
                    decode_viewer_msg(
                        viewer_bytes,
                        chapter_url,
                        &headers,
                        &mut images,
                        &mut chapter_name,
                        &mut title_id,
                    );
                }
            }
        }
    }

    if images.is_empty() {
        return Err(ScrapeError::MissingImages {
            url: chapter_url.clone(),
        });
    }

    let manga_url = title_id
        .filter(|&id| id > 0)
        .and_then(|id| abs_url(chapter_url, &format!("/titles/{id}")));

    Ok(Chapter {
        url: chapter_url.clone(),
        name: chapter_name,
        images,
        prev: None,
        next: None,
        manga_url,
    })
}

fn decode_viewer_msg(
    viewer_bytes: &[u8],
    chapter_url: &Url,
    headers: &std::collections::BTreeMap<String, String>,
    images: &mut Vec<PageImage>,
    chapter_name: &mut String,
    title_id: &mut Option<u64>,
) {
    for (v_field, v_val) in ProtoWireIter::new(viewer_bytes) {
        match (v_field, v_val) {
            (1, ProtoWireValue::Bytes(page_bytes)) => {
                for (p_field, p_val) in ProtoWireIter::new(page_bytes) {
                    if p_field == 1
                        && let ProtoWireValue::Bytes(mp_bytes) = p_val
                        && let Some(img) = decode_manga_page_msg(mp_bytes, chapter_url, headers)
                    {
                        images.push(img);
                    }
                }
            }
            (5, ProtoWireValue::Bytes(name_bytes)) => {
                if let Ok(s) = std::str::from_utf8(name_bytes)
                    && !s.trim().is_empty()
                {
                    s.trim().clone_into(chapter_name);
                }
            }
            (7, ProtoWireValue::Varint(tid)) => {
                *title_id = Some(tid);
            }
            _ => {}
        }
    }
}

fn decode_manga_page_msg(
    mp_bytes: &[u8],
    chapter_url: &Url,
    headers: &std::collections::BTreeMap<String, String>,
) -> Option<PageImage> {
    let mut url_str: Option<String> = None;
    let mut enc_key: Option<String> = None;
    for (f, v) in ProtoWireIter::new(mp_bytes) {
        if let ProtoWireValue::Bytes(b) = v
            && let Ok(s) = std::str::from_utf8(b)
        {
            if f == 1 && !s.trim().is_empty() {
                url_str = Some(s.trim().to_owned());
            } else if f == 5 && !s.trim().is_empty() {
                enc_key = Some(s.trim().to_owned());
            }
        }
    }
    let img_url = abs_url(chapter_url, &url_str?)?;
    Some(PageImage {
        url: img_url,
        fallbacks: Vec::new(),
        referer: chapter_url.clone(),
        descramble: enc_key.map(|key_hex| DescrambleSpec::XorMask { key_hex }),
        headers: headers.clone(),
    })
}

enum ProtoWireValue<'a> {
    Varint(u64),
    Bytes(&'a [u8]),
    Skipped,
}

struct ProtoWireIter<'a> {
    buf: &'a [u8],
    pos: usize,
}

impl<'a> ProtoWireIter<'a> {
    const fn new(buf: &'a [u8]) -> Self {
        Self { buf, pos: 0 }
    }

    fn read_varint(&mut self) -> Option<u64> {
        let mut out = 0_u64;
        let mut shift = 0_u32;
        while self.pos < self.buf.len() && shift < 64 {
            let b = self.buf[self.pos];
            self.pos += 1;
            out |= u64::from(b & 0x7F) << shift;
            if b & 0x80 == 0 {
                return Some(out);
            }
            shift += 7;
        }
        None
    }
}

impl<'a> Iterator for ProtoWireIter<'a> {
    type Item = (u32, ProtoWireValue<'a>);

    fn next(&mut self) -> Option<Self::Item> {
        if self.pos >= self.buf.len() {
            return None;
        }
        let tag = self.read_varint()?;
        let field_no = u32::try_from(tag >> 3).ok()?;
        let wire_type = tag & 0x07;
        match wire_type {
            0 => Some((field_no, ProtoWireValue::Varint(self.read_varint()?))),
            1 => {
                self.pos = self.pos.checked_add(8)?;
                (self.pos <= self.buf.len()).then_some((field_no, ProtoWireValue::Skipped))
            }
            2 => {
                let len = usize::try_from(self.read_varint()?).ok()?;
                let end = self.pos.checked_add(len)?;
                let slice = self.buf.get(self.pos..end)?;
                self.pos = end;
                Some((field_no, ProtoWireValue::Bytes(slice)))
            }
            5 => {
                self.pos = self.pos.checked_add(4)?;
                (self.pos <= self.buf.len()).then_some((field_no, ProtoWireValue::Skipped))
            }
            _ => None,
        }
    }
}

/// Parses a `MANGA Plus` JSON `all_titlesV2` / `home_v3` catalog response into [`CatalogPage`].
///
/// # Errors
///
/// Returns [`ScrapeError::ApiFailure`] on invalid JSON.
pub fn parse_catalog_json(json_text: &str, page_url: &Url) -> Result<CatalogPage, ScrapeError> {
    let val: Value = serde_json::from_str(json_text).map_err(|e| ScrapeError::ApiFailure {
        service: "mangaplus".to_owned(),
        url: page_url.as_str().to_owned(),
        status: None,
        detail: format!("invalid MANGA Plus catalog JSON: {e}"),
    })?;

    let mut entries = Vec::new();
    let titles = val
        .pointer("/success/allTitlesViewV2/allTitlesGroup")
        .and_then(Value::as_array);
    if let Some(groups) = titles {
        for grp in groups {
            if let Some(list) = grp.get("titles").and_then(Value::as_array) {
                for t in list {
                    let Some(id) = json_u64(t, &["titleId", "id"]) else {
                        continue;
                    };
                    let Some(title) = json_str(t, &["name", "title"]) else {
                        continue;
                    };
                    let Some(url) = abs_url(page_url, &format!("/titles/{id}")) else {
                        continue;
                    };
                    let cover =
                        json_str(t, &["portraitImageUrl"]).and_then(|s| abs_url(page_url, s));
                    entries.push(CatalogEntry {
                        url,
                        title: title.to_owned(),
                        alt_titles: Vec::new(),
                        cover,
                        latest_chapter: None,
                        status: None,
                        genres: Vec::new(),
                        source_id: Some(format!("mangaplus:{id}")),
                        chapter_count: None,
                        updated_at: None,
                    });
                    if entries.len() >= 60 {
                        break;
                    }
                }
            }
        }
    }

    Ok(CatalogPage {
        url: page_url.clone(),
        site: SiteId::known("mangaplus"),
        site_name: "MANGA Plus".to_owned(),
        title: "MANGA Plus".to_owned(),
        url_kind: UrlKind::CatalogPage,
        query: None,
        search_url_template: Some("https://mangaplus.shueisha.co.jp/manga_list/all".to_owned()),
        entries,
        categories: vec![NavLink {
            label: "MANGA Plus".to_owned(),
            url: Url::parse("https://mangaplus.shueisha.co.jp")
                .unwrap_or_else(|_| page_url.clone()),
            kind: UrlKind::WebsiteHome,
        }],
        pagination: PaginationInfo {
            current_page: 1,
            total_pages: None,
            prev_url: None,
            next_url: None,
            page_url_template: None,
        },
        filter_schema: SiteFilterSchema::default(),
    })
}

#[async_trait]
impl Source for MangaPlusSource {
    fn id(&self) -> &'static str {
        "mangaplus"
    }

    fn metadata(&self) -> AdapterMetadata {
        AdapterMetadata {
            id: "mangaplus",
            name: "MANGA Plus",
            version: "1.0.0",
            domains: DOMAINS,
            auth_support: AdapterAuthSupport::PublicOnly,
            strategies: &[
                ExtractionStrategyKind::SiteAdapter,
                ExtractionStrategyKind::StructuredDataAndApi,
            ],
            known_limitations: &[
                "Supports JSON and protobuf wire decoding with XOR encryptionKey descrambling",
            ],
        }
    }

    fn matches(&self, url: &Url) -> bool {
        host_in_domains(url, DOMAINS)
    }

    async fn resolve(&self, http: &HttpClient, url: &Url) -> Result<Resolved, ScrapeError> {
        if let Some(title_id) = extract_title_id(url) {
            let api_url = Url::parse(&format!(
                "{API_BASE}/title_detailV3?title_id={title_id}&format=json"
            ))
            .map_err(|e| ScrapeError::InvalidUrl(e.to_string()))?;
            let resp = http
                .fetch_text_with_headers(
                    &api_url,
                    &[
                        ("Accept", "application/json"),
                        ("Referer", "https://mangaplus.shueisha.co.jp/"),
                    ],
                    "mangaplus",
                )
                .await?;
            let manga = parse_title_detail_json(&resp.html, url)?;
            return Ok(Resolved::Manga(Box::new(manga)));
        }

        if extract_chapter_id(url).is_some() {
            let chapter = self.chapter(http, url).await?;
            let ch_ref = ChapterRef::simple(
                url.clone(),
                chapter.name.clone(),
                extract_episode_number_jp(&chapter.name),
            );
            let mut manga = Manga::minimal(
                chapter.manga_url.unwrap_or_else(|| url.clone()),
                SiteId::known("mangaplus"),
                chapter.name,
                None,
                vec![ch_ref.clone()],
            );
            manga.scanlation_group = Some("MANGA Plus".to_owned());
            return Ok(Resolved::Chapter {
                manga: Box::new(manga),
                at: Box::new(ch_ref),
            });
        }

        let api_url = Url::parse(&format!("{API_BASE}/title_list/allV2?format=json"))
            .map_err(|e| ScrapeError::InvalidUrl(e.to_string()))?;
        let resp = http
            .fetch_text_with_headers(
                &api_url,
                &[
                    ("Accept", "application/json"),
                    ("Referer", "https://mangaplus.shueisha.co.jp/"),
                ],
                "mangaplus",
            )
            .await?;
        let mut cat = parse_catalog_json(&resp.html, url)?;
        if let Some(q) = url
            .query_pairs()
            .find(|(k, _)| matches!(k.as_ref(), "q" | "keyword" | "query"))
            .map(|(_, v)| v.trim().to_owned())
            .filter(|s| !s.is_empty())
        {
            let q_lower = q.to_ascii_lowercase();
            cat.entries
                .retain(|e| e.title.to_ascii_lowercase().contains(&q_lower));
            cat.url_kind = UrlKind::SearchPage;
            cat.query = Some(q);
        }
        Ok(Resolved::Catalog(Box::new(cat)))
    }

    async fn chapter(&self, http: &HttpClient, url: &Url) -> Result<Chapter, ScrapeError> {
        let cid = extract_chapter_id(url).ok_or_else(|| ScrapeError::NotRecognized {
            url: url.clone(),
            reason: "missing_mangaplus_chapter_id",
        })?;
        let json_api = Url::parse(&format!(
            "{API_BASE}/manga_viewer?chapter_id={cid}&split=yes&img_quality=high&format=json"
        ))
        .map_err(|e| ScrapeError::InvalidUrl(e.to_string()))?;

        if let Ok(resp) = http
            .fetch_text_with_headers(
                &json_api,
                &[("Accept", "application/json"), ("Referer", url.as_str())],
                "mangaplus",
            )
            .await
        {
            return parse_manga_viewer_json(&resp.html, url);
        }

        let pb_api = Url::parse(&format!(
            "{API_BASE}/manga_viewer?chapter_id={cid}&split=yes&img_quality=high"
        ))
        .map_err(|e| ScrapeError::InvalidUrl(e.to_string()))?;
        let raw = http
            .fetch_api_bytes(&pb_api, &[("Referer", url.as_str())], "mangaplus")
            .await?;
        parse_manga_viewer_protobuf(&raw.bytes, url)
    }
}
