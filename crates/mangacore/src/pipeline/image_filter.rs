use std::collections::{HashMap, HashSet};
use std::sync::LazyLock;

use regex::Regex;
use scraper::{Html, Selector};
use serde::{Deserialize, Serialize};
use url::Url;

use crate::diagnostics::redact_url_for_diagnostics;

static NUMBER_SEQ_RE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(\d+)(?:\.[a-zA-Z0-9]+)?$").expect("valid number regex"));
static META_OG_IMG_SEL: LazyLock<Selector> = LazyLock::new(|| {
    Selector::parse(
        r#"meta[property="og:image"], meta[name="twitter:image"], meta[property="twitter:image"]"#,
    )
    .expect("valid meta selector")
});
static CHAPTER_ANCHOR_SEL: LazyLock<Selector> =
    LazyLock::new(|| Selector::parse("a[href]").expect("valid anchor selector"));

const JUNK_FILTER_TOKENS: &[&str] = &[
    "banner",
    "logo",
    "avatar",
    "ads",
    "advert",
    "adserver",
    "icon",
    "favicon",
    "sprite",
    "emoji",
    "sticker",
    "stickers",
    "emoticon",
    "emoticons",
    "emote",
    "emotes",
    "smiley",
    "smilies",
    "reaction",
    "reactions",
    "meme",
    "memes",
    "comment",
    "comments",
    "cmt",
    "disqus",
    "giscus",
    "utterances",
    "tenor",
    "giphy",
    "klipy",
    "binhluan",
    "sticon",
    "stamp",
    "stamps",
    "sponsor",
    "promo",
    "qrcode",
    "placeholder",
    "loading",
    "loader",
    "spinner",
    "blank",
    "spacer",
    "pixel",
    "badge",
    "button",
    "watermark",
    "gravatar",
    "hero",
    "thumb",
    "thumbnail",
    "texture",
    "appcode",
    "footer",
    "header",
    "newsletter",
    "smoketile",
    "background",
    "bgtile",
    "pageheader",
    "masthead",
];

const COVER_HINT_TOKENS: &[&str] = &[
    "cover",
    "thumbnail",
    "thumb",
    "poster",
    "book-cover",
    "series-cover",
    "manga-cover",
];

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
#[non_exhaustive]
pub enum CandidateSourceKind {
    Img,
    Picture,
    BackgroundImage,
    DataSrc,
    Srcset,
    Noscript,
    EmbeddedJson,
    HiddenApi,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub enum ContainerScope {
    MainContent,
    OutsideMain,
    Unknown,
}

#[derive(Debug, Clone, PartialEq)]
pub struct VisualImageCandidate {
    pub url: String,
    pub top: Option<f64>,
    pub left: Option<f64>,
    pub width: Option<u32>,
    pub height: Option<u32>,
    pub scope: ContainerScope,
    pub alt: String,
    pub class_name: String,
    pub element_id: String,
    pub dom_index: usize,
    pub source_kind: CandidateSourceKind,
    pub requires_in_page_fetch: bool,
}

impl VisualImageCandidate {
    #[must_use]
    pub fn from_url(url: String, dom_index: usize, source_kind: CandidateSourceKind) -> Self {
        Self {
            url,
            top: None,
            left: None,
            width: None,
            height: None,
            scope: ContainerScope::Unknown,
            alt: String::new(),
            class_name: String::new(),
            element_id: String::new(),
            dom_index,
            source_kind,
            requires_in_page_fetch: false,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub enum CoverCheckOutcome {
    ValidChapterPages,
    CoverOnly { reason: String },
    SeriesOverviewPage { reason: String },
}

#[derive(Debug, Clone, Default)]
pub struct PageMetadataHints {
    pub meta_image_urls: Vec<String>,
    pub is_series_overview: bool,
}

#[must_use]
pub fn extract_page_metadata_hints(html: &str, base_url: &Url) -> PageMetadataHints {
    let doc = Html::parse_document(html);
    let mut meta_image_urls = Vec::new();
    for el in doc.select(&META_OG_IMG_SEL) {
        if let Some(raw) = el.value().attr("content") {
            let trimmed = raw.trim();
            if let Ok(resolved) = base_url.join(trimmed) {
                meta_image_urls.push(normalize_compare_url(resolved.as_str()));
            } else if !trimmed.is_empty() {
                meta_image_urls.push(normalize_compare_url(trimmed));
            }
        }
    }
    let is_series_overview = detect_series_overview_page(&doc, base_url);
    PageMetadataHints {
        meta_image_urls,
        is_series_overview,
    }
}

fn detect_series_overview_page(doc: &Html, base_url: &Url) -> bool {
    let path_low = base_url.path().to_ascii_lowercase();
    let is_plural_list = path_low.contains("/chapters/")
        || path_low.ends_with("/chapters")
        || path_low.contains("/episodes/")
        || path_low.ends_with("/episodes");
    let looks_chapter_url = !is_plural_list
        && (path_low.contains("/chapter/")
            || path_low.contains("/chapter-")
            || path_low.contains("/chap")
            || path_low.contains("/ch-")
            || path_low.contains("/ch/")
            || path_low.contains("/episode/")
            || path_low.contains("/episode-")
            || path_low.contains("/ep-")
            || path_low.contains("/read/"));
    if looks_chapter_url {
        return false;
    }
    let mut chapter_link_count = 0usize;
    let mut seen_hrefs = HashSet::new();
    for a in doc.select(&CHAPTER_ANCHOR_SEL) {
        let Some(href) = a.value().attr("href") else {
            continue;
        };
        let href_low = href.trim().to_ascii_lowercase();
        if href_low.is_empty() || href_low.starts_with('#') || href_low.starts_with("javascript:") {
            continue;
        }
        let text_low = a.text().collect::<String>().trim().to_ascii_lowercase();
        let is_chap_link = href_low.contains("chapter")
            || href_low.contains("chap")
            || href_low.contains("episode")
            || text_low.starts_with("chapter ")
            || text_low.starts_with("ch.")
            || text_low.starts_with("ep.");
        if is_chap_link && seen_hrefs.insert(href_low) {
            chapter_link_count += 1;
            if chapter_link_count >= 5 {
                return true;
            }
        }
    }
    false
}

#[must_use]
pub fn filter_and_order_candidates(
    candidates: Vec<VisualImageCandidate>,
) -> Vec<VisualImageCandidate> {
    if candidates.is_empty() {
        return Vec::new();
    }
    let mut url_freq: HashMap<String, usize> = HashMap::new();
    for c in &candidates {
        *url_freq.entry(normalize_compare_url(&c.url)).or_insert(0) += 1;
    }

    let main_valid_count = candidates
        .iter()
        .filter(|c| c.scope == ContainerScope::MainContent && !is_hard_rejected(c, &url_freq))
        .count();

    let mut static_dirs: HashSet<String> = HashSet::new();
    let mut static_count = 0usize;
    for c in &candidates {
        if !is_hard_rejected(c, &url_freq) && !is_gif_candidate_url(&c.url) {
            static_count += 1;
            if let Some(dir) = url_parent_dir(&c.url) {
                static_dirs.insert(dir);
            }
        }
    }

    let mut kept = Vec::new();
    let mut seen_urls = HashSet::new();
    for cand in candidates {
        if is_hard_rejected(&cand, &url_freq) {
            continue;
        }
        if static_count >= 3 && is_gif_candidate_url(&cand.url) {
            let same_dir = url_parent_dir(&cand.url).is_some_and(|dir| static_dirs.contains(&dir));
            let small_gif =
                matches!((cand.width, cand.height), (Some(w), Some(h)) if w <= 520 && h <= 520);
            if !same_dir || small_gif {
                continue;
            }
        }
        if main_valid_count >= 2 && cand.scope == ContainerScope::OutsideMain {
            continue;
        }
        if is_borderline_candidate(&cand) {
            tracing::debug!(
                target_url = %redact_url_for_diagnostics(&cand.url),
                width = ?cand.width,
                height = ?cand.height,
                "keeping borderline image candidate"
            );
        }
        let norm = normalize_compare_url(&cand.url);
        if seen_urls.insert(norm) {
            kept.push(cand);
        }
    }

    order_candidates(&mut kept);
    kept
}

fn is_gif_candidate_url(raw: &str) -> bool {
    if let Ok(parsed) = Url::parse(raw) {
        return parsed.path().to_ascii_lowercase().ends_with(".gif");
    }
    raw.split(['?', '#'])
        .next()
        .is_some_and(|p| p.to_ascii_lowercase().ends_with(".gif"))
}

fn url_parent_dir(raw: &str) -> Option<String> {
    let parsed = Url::parse(raw).ok()?;
    let host = parsed.host_str()?;
    let parent = parsed.path().rsplit_once('/').map_or("", |x| x.0);
    Some(format!("{host}{parent}"))
}

fn is_hard_rejected(cand: &VisualImageCandidate, url_freq: &HashMap<String, usize>) -> bool {
    let url_low = cand.url.trim().to_ascii_lowercase();
    if url_low.is_empty()
        || url_low.starts_with("data:image/svg")
        || url_low.starts_with("data:image/gif;base64,r0lgodlh")
        || url_low.starts_with("javascript:")
    {
        return true;
    }
    if url_freq
        .get(&normalize_compare_url(&cand.url))
        .copied()
        .unwrap_or(0)
        >= 3
    {
        return true;
    }
    if has_junk_token(&url_low)
        || has_junk_token(&cand.class_name.to_ascii_lowercase())
        || has_junk_token(&cand.alt.to_ascii_lowercase())
        || has_junk_token(&cand.element_id.to_ascii_lowercase())
    {
        return true;
    }
    if let (Some(w), Some(h)) = (cand.width, cand.height) {
        if w <= 1 || h <= 1 || (w < 80 && h < 80) {
            return true;
        }
        if w < 100 && h < 100 {
            return true;
        }
        let wf = f64::from(w);
        let hf = f64::from(h);
        if wf / hf > 6.0 && h < 180 {
            return true;
        }
        if hf / wf > 20.0 && w < 80 {
            return true;
        }
    }
    false
}

fn is_borderline_candidate(cand: &VisualImageCandidate) -> bool {
    if let (Some(w), Some(h)) = (cand.width, cand.height) {
        return w < 240 || h < 240;
    }
    false
}

fn has_junk_token(text: &str) -> bool {
    if text.is_empty() {
        return false;
    }
    for token in text.split(|c: char| !c.is_ascii_alphanumeric()) {
        if token.is_empty() {
            continue;
        }
        if JUNK_FILTER_TOKENS.contains(&token) {
            return true;
        }
    }
    false
}

fn order_candidates(list: &mut [VisualImageCandidate]) {
    let has_visual = list.iter().all(|c| c.top.is_some());
    if has_visual {
        list.sort_by(|a, b| {
            let ta = a.top.unwrap_or(0.0);
            let tb = b.top.unwrap_or(0.0);
            ta.total_cmp(&tb).then_with(|| {
                let la = a.left.unwrap_or(0.0);
                let lb = b.left.unwrap_or(0.0);
                la.total_cmp(&lb)
            })
        });
        return;
    }
    let extracted_nums: Vec<Option<u64>> =
        list.iter().map(|c| extract_url_number(&c.url)).collect();
    let numeric_count = extracted_nums.iter().filter(|n| n.is_some()).count();
    let unique_nums: HashSet<u64> = extracted_nums.iter().flatten().copied().collect();
    if list.len() >= 2 && numeric_count == list.len() && unique_nums.len() == list.len() {
        list.sort_by_key(|c| extract_url_number(&c.url).unwrap_or(u64::MAX));
    } else {
        list.sort_by_key(|c| c.dom_index);
    }
}

fn extract_url_number(raw: &str) -> Option<u64> {
    let path = Url::parse(raw)
        .ok()
        .map_or_else(|| raw.to_owned(), |u| u.path().to_owned());
    let last_seg = path.rsplit('/').next()?;
    let caps = NUMBER_SEQ_RE.captures(last_seg)?;
    caps.get(1)?.as_str().parse::<u64>().ok()
}

#[must_use]
pub fn evaluate_cover_only(
    candidates: &[VisualImageCandidate],
    decoded_dims: &[(u32, u32)],
    hints: &PageMetadataHints,
    chapter_url: &Url,
) -> CoverCheckOutcome {
    if candidates.is_empty() {
        return CoverCheckOutcome::CoverOnly {
            reason: "no decoded chapter pages".to_owned(),
        };
    }
    if hints.is_series_overview && candidates.len() <= 2 {
        tracing::warn!(
            target_url = %redact_url_for_diagnostics(chapter_url.as_str()),
            "url appears to be a series overview page rather than chapter content"
        );
        return CoverCheckOutcome::SeriesOverviewPage {
            reason: "series overview page detected with cover image only".to_owned(),
        };
    }
    if candidates.len() > 2 {
        let mut strong_cover_hits = 0usize;
        for cand in candidates {
            let norm_url = normalize_compare_url(&cand.url);
            let matches_meta = hints
                .meta_image_urls
                .iter()
                .any(|m| !m.is_empty() && *m == norm_url);
            let low_path = Url::parse(&cand.url).map_or_else(
                |_| cand.url.to_ascii_lowercase(),
                |u| u.path().to_ascii_lowercase(),
            );
            let has_cover_dir = low_path.split('/').any(|seg| {
                matches!(
                    seg,
                    "covers"
                        | "cover"
                        | "posters"
                        | "poster"
                        | "thumbs"
                        | "thumb"
                        | "thumbnails"
                        | "thumbnail"
                        | "book-covers"
                        | "series-covers"
                        | "manga-covers"
                )
            });
            if matches_meta || has_cover_dir {
                strong_cover_hits += 1;
            }
        }
        if strong_cover_hits > 0 && strong_cover_hits * 5 >= candidates.len() * 3 {
            return CoverCheckOutcome::CoverOnly {
                reason: "only cover or poster images detected across candidate set".to_owned(),
            };
        }
        return CoverCheckOutcome::ValidChapterPages;
    }

    let mut cover_signals = 0usize;
    for (idx, cand) in candidates.iter().enumerate() {
        let norm_url = normalize_compare_url(&cand.url);
        let matches_meta = hints
            .meta_image_urls
            .iter()
            .any(|m| !m.is_empty() && *m == norm_url);
        let hint_text = format!(
            "{} {} {} {}",
            cand.url, cand.class_name, cand.element_id, cand.alt
        )
        .to_ascii_lowercase();
        let has_cover_token = COVER_HINT_TOKENS.iter().any(|t| hint_text.contains(t));
        let dims = decoded_dims
            .get(idx)
            .copied()
            .or_else(|| cand.width.zip(cand.height));
        let portrait_cover = dims.is_some_and(|(w, h)| {
            if w == 0 || h == 0 {
                return false;
            }
            let ratio = f64::from(w) / f64::from(h);
            (0.55..=0.85).contains(&ratio) && w <= 700 && h <= 1050
        });
        let wide_banner = dims.is_some_and(|(w, h)| h > 0 && (f64::from(w) / f64::from(h)) >= 2.2);
        let bg_tile = cand.source_kind == CandidateSourceKind::BackgroundImage
            && dims.is_some_and(|(w, h)| w == h);
        if matches_meta
            || has_cover_token
            || wide_banner
            || bg_tile
            || (candidates.len() == 1 && portrait_cover)
        {
            cover_signals += 1;
        }
    }

    if cover_signals == candidates.len() {
        return CoverCheckOutcome::CoverOnly {
            reason: "only cover or thumbnail images detected".to_owned(),
        };
    }
    CoverCheckOutcome::ValidChapterPages
}

#[must_use]
pub fn normalize_compare_url(raw: &str) -> String {
    let trimmed = raw.trim();
    if let Ok(mut parsed) = Url::parse(trimmed) {
        parsed.set_fragment(None);
        return parsed.as_str().trim_end_matches('/').to_owned();
    }
    trimmed.trim_end_matches('/').to_owned()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn filter_sorts_by_visual_top_then_left_not_dom_order() {
        let mut a = VisualImageCandidate::from_url(
            "https://cdn.example/page-2.jpg".to_owned(),
            0,
            CandidateSourceKind::Img,
        );
        a.top = Some(1200.0);
        a.left = Some(0.0);
        a.width = Some(800);
        a.height = Some(1200);
        a.scope = ContainerScope::MainContent;

        let mut b = VisualImageCandidate::from_url(
            "https://cdn.example/page-1.jpg".to_owned(),
            1,
            CandidateSourceKind::Img,
        );
        b.top = Some(100.0);
        b.left = Some(0.0);
        b.width = Some(800);
        b.height = Some(1200);
        b.scope = ContainerScope::MainContent;

        let mut banner = VisualImageCandidate::from_url(
            "https://cdn.example/banner-ad.jpg".to_owned(),
            2,
            CandidateSourceKind::Img,
        );
        banner.top = Some(10.0);
        banner.left = Some(0.0);
        banner.width = Some(728);
        banner.height = Some(90);
        banner.class_name = "top-banner".to_owned();

        let filtered = filter_and_order_candidates(vec![a, b, banner]);
        assert_eq!(filtered.len(), 2, "banner must be removed");
        assert_eq!(
            filtered[0].url, "https://cdn.example/page-1.jpg",
            "top=100 first"
        );
        assert_eq!(
            filtered[1].url, "https://cdn.example/page-2.jpg",
            "top=1200 second"
        );
    }

    #[test]
    fn cover_only_and_series_overview_are_rejected() {
        let overview_url = Url::parse("https://reader.example/series/hero").expect("url");
        let overview_html = r#"<html><head><meta property="og:image" content="https://cdn.example/cover.jpg"></head><body>
            <a href="/series/hero/chapter-1">Chapter 1</a>
            <a href="/series/hero/chapter-2">Chapter 2</a>
            <a href="/series/hero/chapter-3">Chapter 3</a>
            <a href="/series/hero/chapter-4">Chapter 4</a>
            <a href="/series/hero/chapter-5">Chapter 5</a>
        </body></html>"#;
        let hints = extract_page_metadata_hints(overview_html, &overview_url);
        let cover = VisualImageCandidate::from_url(
            "https://cdn.example/cover.jpg".to_owned(),
            0,
            CandidateSourceKind::Img,
        );
        assert!(
            matches!(
                evaluate_cover_only(&[cover], &[(400, 600)], &hints, &overview_url),
                CoverCheckOutcome::SeriesOverviewPage { .. }
            ),
            "series overview with 1 cover must be rejected"
        );
    }

    #[test]
    fn comment_and_reaction_gifs_are_filtered_from_chapter_pages() {
        let mut candidates = Vec::new();
        for idx in 1u32..=4 {
            let mut page = VisualImageCandidate::from_url(
                format!("https://cdn.example/ch1/{idx:03}.jpg"),
                usize::try_from(idx).unwrap_or(0),
                CandidateSourceKind::Img,
            );
            page.top = Some(f64::from(idx * 1000));
            page.width = Some(800);
            page.height = Some(1200);
            page.scope = ContainerScope::MainContent;
            candidates.push(page);
        }

        let mut tenor = VisualImageCandidate::from_url(
            "https://media.tenor.example/abc/laugh.gif".to_owned(),
            10,
            CandidateSourceKind::Img,
        );
        tenor.top = Some(5000.0);
        tenor.width = Some(480);
        tenor.height = Some(360);
        candidates.push(tenor);

        let mut sticker = VisualImageCandidate::from_url(
            "https://cdn.example/stickers/clap.gif".to_owned(),
            11,
            CandidateSourceKind::Img,
        );
        sticker.top = Some(5200.0);
        sticker.width = Some(320);
        sticker.height = Some(320);
        candidates.push(sticker);

        let mut stray_gif = VisualImageCandidate::from_url(
            "https://other.example/uploads/anim.gif".to_owned(),
            12,
            CandidateSourceKind::Img,
        );
        stray_gif.top = Some(5400.0);
        stray_gif.width = Some(498);
        stray_gif.height = Some(498);
        candidates.push(stray_gif);

        let filtered = filter_and_order_candidates(candidates);
        assert_eq!(filtered.len(), 4);
        assert!(filtered.iter().all(|c| {
            !std::path::Path::new(&c.url)
                .extension()
                .is_some_and(|ext| ext.eq_ignore_ascii_case("gif"))
        }));
    }

    #[test]
    fn multi_cover_json_blob_with_logo_is_rejected_as_cover_only() {
        let chap_url =
            Url::parse("https://reader.example/title/abc-demo/1001-chapter-1").expect("url");
        let html = r#"<html><head><meta property="og:image" content="https://reader.example/assets/uploads/site.png"></head><body></body></html>"#;
        let hints = extract_page_metadata_hints(html, &chap_url);
        let mut cands = vec![VisualImageCandidate::from_url(
            "https://reader.example/assets/uploads/site.png".to_owned(),
            0,
            CandidateSourceKind::EmbeddedJson,
        )];
        for i in 1..=7 {
            cands.push(VisualImageCandidate::from_url(
                format!("https://reader.example/images/covers/0{i}/aa/hash{i}.jpg"),
                i,
                CandidateSourceKind::EmbeddedJson,
            ));
        }
        assert!(
            matches!(
                evaluate_cover_only(&cands, &[], &hints, &chap_url),
                CoverCheckOutcome::CoverOnly { .. }
            ),
            "cover/poster blob with og logo must be rejected as CoverOnly"
        );
        let real_pages: Vec<VisualImageCandidate> = (1..=6)
            .map(|i| {
                VisualImageCandidate::from_url(
                    format!("https://cdn.example/chapters/1001/{i:03}.webp"),
                    i,
                    CandidateSourceKind::Img,
                )
            })
            .collect();
        assert!(
            matches!(
                evaluate_cover_only(&real_pages, &[], &hints, &chap_url),
                CoverCheckOutcome::ValidChapterPages
            ),
            "real chapter pages must pass"
        );
    }
}
