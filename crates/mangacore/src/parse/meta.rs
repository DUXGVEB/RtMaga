//! Metadata extraction (series title, cover image, creators, tags, status, and favicon hints)
//! from arbitrary manga and gallery HTML pages.

use std::collections::HashSet;
use std::sync::LazyLock;

use regex::Regex;
use scraper::{Html, Selector};
use url::Url;

use crate::parse::dom::{abs_url, clean_text, image_candidates, strip_site_suffix};

const MAX_META_LIST_ITEMS: usize = 64;

static OG_TITLE_SEL: LazyLock<Selector> = LazyLock::new(|| {
    Selector::parse(r#"meta[property="og:title"], meta[name="twitter:title"]"#)
        .expect("static selector is valid")
});
static H1_SEL: LazyLock<Selector> =
    LazyLock::new(|| Selector::parse("h1").expect("static selector is valid"));
static TITLE_SEL: LazyLock<Selector> =
    LazyLock::new(|| Selector::parse("title").expect("static selector is valid"));
static OG_IMAGE_SEL: LazyLock<Selector> = LazyLock::new(|| {
    Selector::parse(r#"meta[property="og:image"], meta[name="twitter:image"]"#)
        .expect("static selector is valid")
});
static COVER_IMG_SEL: LazyLock<Selector> = LazyLock::new(|| {
    Selector::parse(
        ".book_avatar img, .detail-info img, .cover img, .summary_image img, #cover img, .gallery-cover img, .thumb img, [itemprop='image']",
    )
    .expect("static selector is valid")
});
static DESC_BODY_SEL: LazyLock<Selector> = LazyLock::new(|| {
    Selector::parse(
        ".summary__content, .description-summary .summary__content, .manga-excerpt, .entry-content[itemprop='description'], #summary, [itemprop='description'], .story-detail-info .detail",
    )
    .expect("static selector is valid")
});
static DESC_META_SEL: LazyLock<Selector> = LazyLock::new(|| {
    Selector::parse("meta[property='og:description'], meta[name='description']")
        .expect("static selector is valid")
});
static GENRE_SEL: LazyLock<Selector> = LazyLock::new(|| {
    Selector::parse(
        ".genres-content a, .mgen a, .seriestugenre a, .post-content_item a[href*='genre'], a[href*='/genre/'], a[href*='/genres/'], a[href*='/the-loai/'], a[href*='/category/']",
    )
    .expect("static selector is valid")
});
static TAG_SEL: LazyLock<Selector> = LazyLock::new(|| {
    Selector::parse(
        ".tag-links a, a[href*='/tag/'], a[href*='/tags/'], a[rel='tag'], .tag-container .tags a .name, .tag-container a.tag .name, .tag-container a.tag, a[href*='/parody/'], a[href*='/character/']",
    )
    .expect("static selector is valid")
});
static AUTHOR_SEL: LazyLock<Selector> = LazyLock::new(|| {
    Selector::parse(
        ".author-content a, a[href*='/author/'], a[href*='/tac-gia/'], [itemprop='author']",
    )
    .expect("static selector is valid")
});
static ARTIST_SEL: LazyLock<Selector> = LazyLock::new(|| {
    Selector::parse(
        ".artist-content a, a[href*='/artist/'], a[href*='/group/'], a[href*='/circle/']",
    )
    .expect("static selector is valid")
});
static STATUS_SEL: LazyLock<Selector> = LazyLock::new(|| {
    Selector::parse(".post-status .summary-content, .tsinfo .imptdt, .detail-info .status")
        .expect("static selector is valid")
});
static ICON_LINK_SEL: LazyLock<Selector> = LazyLock::new(|| {
    Selector::parse(
        "link[rel='icon'], link[rel='shortcut icon'], link[rel='apple-touch-icon'], link[rel='apple-touch-icon-precomposed']",
    )
    .expect("static selector is valid")
});
static RATING_META_SEL: LazyLock<Selector> = LazyLock::new(|| {
    Selector::parse("meta[name='rating'], meta[property='rating']")
        .expect("static selector is valid")
});
static TRAILING_COUNT_RE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"\s*\(\s*[\d,.]+\s*[KkMm]?\s*\)\s*$").expect("static regex is valid")
});

/// Extracts the most likely manga title using `h1`, `og:title`, then `<title>`.
pub fn extract_title(doc: &Html) -> Option<String> {
    if let Some(h1) = doc.select(&H1_SEL).next() {
        let text = clean_text(&h1.text().collect::<String>());
        if !text.is_empty() {
            return Some(text);
        }
    }

    if let Some(meta) = doc.select(&OG_TITLE_SEL).next()
        && let Some(content) = meta.value().attr("content")
    {
        let text = strip_site_suffix(content);
        if !text.is_empty() {
            return Some(text);
        }
    }

    if let Some(title) = doc.select(&TITLE_SEL).next() {
        let text = strip_site_suffix(&title.text().collect::<String>());
        if !text.is_empty() {
            return Some(text);
        }
    }

    None
}

/// Extracts the most likely series cover image URL from dedicated cover containers or `og:image`.
pub fn extract_cover(doc: &Html, base: &Url) -> Option<Url> {
    if let Some(el) = doc.select(&COVER_IMG_SEL).next() {
        if let Some(url) = image_candidates(el, base).into_iter().next() {
            return Some(url);
        }
        if let Some(content) = el.value().attr("content")
            && let Some(url) = abs_url(base, content)
        {
            return Some(url);
        }
    }

    for meta in doc.select(&OG_IMAGE_SEL) {
        if let Some(content) = meta.value().attr("content")
            && let Some(url) = abs_url(base, content)
        {
            return Some(url);
        }
    }

    None
}

/// Extracts the series synopsis from dedicated summary containers or `<meta>` description tags.
pub fn extract_description(doc: &Html) -> Option<String> {
    if let Some(body) = doc
        .select(&DESC_BODY_SEL)
        .map(|el| clean_text(&el.text().collect::<String>()))
        .find(|s| s.chars().count() >= 8)
    {
        return Some(body);
    }
    doc.select(&DESC_META_SEL)
        .find_map(|m| m.value().attr("content").map(clean_text))
        .filter(|s| !s.is_empty())
}

/// Extracts deduplicated `(genres, tags)` from manga and gallery tag containers.
pub fn extract_tags_and_genres(doc: &Html) -> (Vec<String>, Vec<String>) {
    let mut seen = HashSet::new();
    let mut genres = Vec::new();
    for el in doc.select(&GENRE_SEL) {
        let raw = el.text().collect::<String>();
        if let Some(clean) = clean_tag_label(&raw) {
            let key = clean.to_lowercase();
            if seen.insert(key) {
                genres.push(clean);
                if genres.len() >= MAX_META_LIST_ITEMS {
                    break;
                }
            }
        }
    }

    let mut tags = Vec::new();
    for el in doc.select(&TAG_SEL) {
        let raw = el.text().collect::<String>();
        if let Some(clean) = clean_tag_label(&raw) {
            let key = clean.to_lowercase();
            if seen.insert(key) {
                tags.push(clean);
                if tags.len() >= MAX_META_LIST_ITEMS {
                    break;
                }
            }
        }
    }

    (genres, tags)
}

/// Extracts deduplicated `(authors, artists)` creator names from common manga/gallery selectors.
pub fn extract_creators(doc: &Html) -> (Vec<String>, Vec<String>) {
    let mut authors = Vec::new();
    let mut seen_authors = HashSet::new();
    for el in doc.select(&AUTHOR_SEL) {
        let raw = el.text().collect::<String>();
        if let Some(clean) = clean_tag_label(&raw)
            && seen_authors.insert(clean.to_ascii_lowercase())
        {
            authors.push(clean);
            if authors.len() >= 16 {
                break;
            }
        }
    }

    let mut artists = Vec::new();
    let mut seen_artists = HashSet::new();
    for el in doc.select(&ARTIST_SEL) {
        let raw = el.text().collect::<String>();
        if let Some(clean) = clean_tag_label(&raw)
            && seen_artists.insert(clean.to_ascii_lowercase())
        {
            artists.push(clean);
            if artists.len() >= 16 {
                break;
            }
        }
    }

    (authors, artists)
}

/// Extracts normalized publication status (`"ongoing"`, `"completed"`, `"hiatus"`) when present.
pub fn extract_status(doc: &Html) -> Option<String> {
    for el in doc.select(&STATUS_SEL) {
        let text = crate::encoding::normalize_nfkc_for_matching(&clean_text(
            &el.text().collect::<String>(),
        ))
        .to_lowercase();
        if text.contains("completed")
            || text.contains("hoàn thành")
            || text.contains("full")
            || text.contains("完結")
            || text.contains("完结")
            || text.contains("已完结")
            || text.contains("완결")
            || text.contains("заверш")
        {
            return Some("completed".to_owned());
        }
        if text.contains("ongoing")
            || text.contains("đang tiến hành")
            || text.contains("đang cập nhật")
            || text.contains("連載中")
            || text.contains("连载")
            || text.contains("연재중")
            || text.contains("онгоинг")
        {
            return Some("ongoing".to_owned());
        }
        if text.contains("hiatus")
            || text.contains("tạm ngưng")
            || text.contains("休載")
            || text.contains("暂停")
            || text.contains("휴재")
        {
            return Some("hiatus".to_owned());
        }
    }
    None
}

/// Extracts ordered icon URL candidates from HTML `<link rel="icon">` tags plus origin defaults.
pub fn extract_favicon_candidates(doc: &Html, base: &Url) -> Vec<Url> {
    let mut out = Vec::new();
    for el in doc.select(&ICON_LINK_SEL) {
        if let Some(href) = el.value().attr("href")
            && let Some(url) = abs_url(base, href)
            && !out.contains(&url)
        {
            out.push(url);
        }
    }
    if let Ok(origin) = Url::parse(&format!(
        "{}://{}{}",
        base.scheme(),
        base.host_str().unwrap_or(""),
        base.port().map_or_else(String::new, |p| format!(":{p}"))
    )) {
        for suffix in [
            "/favicon.ico",
            "/apple-touch-icon.png",
            "/apple-touch-icon-precomposed.png",
        ] {
            if let Ok(u) = origin.join(suffix)
                && !out.contains(&u)
            {
                out.push(u);
            }
        }
    }
    out
}

/// Detects adult / 18+ content solely from structure, metadata ratings, URL paths, and tags
/// without hardcoding any third-party adult site domain names.
#[must_use]
pub fn detect_adult_signals(url: &Url, html: &str, genres: &[String], tags: &[String]) -> bool {
    const ADULT_TOKENS: &[&str] = &[
        "18+",
        "r18",
        "r-18",
        "adult",
        "mature",
        "hentai",
        "doujinshi",
        "ecchi",
        "smut",
        "erotica",
        "uncensored",
        "adult webtoon",
        "adult-webtoon",
        "manhwa 18",
        "manhwa-18",
        "manhwa 18+",
        "manga 18+",
        "webtoon 18+",
        "truyện 18+",
        "truyen 18+",
        "người lớn",
        "nguoi lon",
        "nsfw",
        "sexual content",
        "yaoi",
        "yuri",
        "bara",
        "ahegao",
        "futanari",
    ];

    for label in genres.iter().chain(tags.iter()) {
        let low = label.trim().to_lowercase();
        if low.is_empty() || low == "young adult" {
            continue;
        }
        if ADULT_TOKENS
            .iter()
            .any(|tok| matches_adult_token(&low, tok))
        {
            return true;
        }
    }

    let path_low = url.path().to_ascii_lowercase();
    if [
        "/hentai",
        "/doujinshi",
        "/18+",
        "/r18",
        "/adult",
        "/nsfw",
        "/manhwa-18",
    ]
    .iter()
    .any(|seg| path_low.contains(seg))
    {
        return true;
    }

    let lower_html = html.to_ascii_lowercase();
    if lower_html.contains("wpmanga-adault")
        || lower_html.contains("rta-5042-1996-1400-1577-rta")
        || lower_html.contains("age-verification")
        || lower_html.contains("over18")
        || lower_html.contains("nsfw-warning")
    {
        return true;
    }

    let doc = Html::parse_document(html);
    for meta in doc.select(&RATING_META_SEL) {
        if let Some(content) = meta.value().attr("content") {
            let c = content.trim().to_ascii_lowercase();
            if c.contains("adult") || c.contains("mature") || c.contains("18") || c.contains("rta")
            {
                return true;
            }
        }
    }

    false
}

fn matches_adult_token(label_lower: &str, token: &str) -> bool {
    if label_lower == token {
        return true;
    }
    let mut start = 0_usize;
    while let Some(rel) = label_lower[start..].find(token) {
        let idx = start + rel;
        let end = idx + token.len();
        let left_ok = idx == 0
            || !label_lower[..idx]
                .chars()
                .next_back()
                .is_some_and(char::is_alphanumeric);
        let right_ok = end == label_lower.len()
            || !label_lower[end..]
                .chars()
                .next()
                .is_some_and(char::is_alphanumeric);
        if left_ok && right_ok {
            return true;
        }
        start = end;
    }
    false
}

static TAG_URL_RE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?i)(?:https?://|www\.|//|\bt\.me/|\bbit\.ly/|\btinyurl\.com/|\bdiscord\.gg/)")
        .expect("tag url regex is valid")
});

static TAG_DOMAIN_RE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(
        r"(?i)(?:^|[\s/(\[\{-])[a-z0-9](?:[a-z0-9-]{0,61}[a-z0-9])?\.(?:com|net|org|vip|bet|club|win|top|xyz|io|vn|cc|tv|me|pro|site|live|online|app|link|click|gg|fun|icu|pw|ru|info|biz|co|us|uk|asia|store|shop|world|mobi|la|to|mx|sh|de|fr|jp|kr|cn|tw|hk|in|id|ph|th)(?:$|[\s/)\]\},:;!?])",
    )
    .expect("tag domain regex is valid")
});

static TAG_PHONE_RE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(?:\+?\d[\s.-]?){9,13}").expect("tag phone regex is valid"));

const TAG_SPAM_KEYWORDS: &[&str] = &[
    "nha cai",
    "nhà cái",
    "ca cuoc",
    "cá cược",
    "casino",
    "xoc dia",
    "xóc đĩa",
    "tai xiu",
    "tài xỉu",
    "lo de",
    "lô đề",
    "no hu",
    "nổ hũ",
    "ban ca",
    "bắn cá",
    "khuyen mai",
    "khuyến mãi",
    "nap rut",
    "nạp rút",
    "keo nha cai",
    "kèo nhà cái",
    "soi keo",
    "soi kèo",
    "co bac",
    "cờ bạc",
    "da ga",
    "đá gà",
    "game bai",
    "game bài",
    "dang ky nhan",
    "đăng ký nhận",
    "telegram",
    "zalo",
    "hotline",
    "cskh",
];

/// Sanitizes a single scraped genre or tag label, rejecting URLs, bare domain names, phone
/// numbers, placeholder labels, and gambling/ad spam injected into third-party manga sites.
#[must_use]
pub fn sanitize_tag_label(raw: &str) -> Option<String> {
    let stripped = TRAILING_COUNT_RE.replace(raw.trim(), "");
    let cleaned = crate::encoding::normalize_nfc_display(&clean_text(&stripped));
    let char_len = cleaned.chars().count();
    let has_cjk = cleaned.chars().any(is_cjk_or_kana_or_hangul);
    let min_len = if has_cjk { 1 } else { 2 };
    if !(min_len..=48).contains(&char_len) {
        return None;
    }
    if cleaned.starts_with('@') || cleaned.contains("://") {
        return None;
    }
    if cleaned
        .chars()
        .all(|c| c.is_ascii_digit() || c == ',' || c == '.')
    {
        return None;
    }
    if TAG_URL_RE.is_match(&cleaned)
        || TAG_DOMAIN_RE.is_match(&cleaned)
        || TAG_PHONE_RE.is_match(&cleaned)
    {
        return None;
    }
    let low = cleaned.to_lowercase();
    if matches!(
        low.as_str(),
        "all" | "more" | "view all" | "updating" | "unknown" | "n/a" | "..."
    ) {
        return None;
    }
    if TAG_SPAM_KEYWORDS.iter().any(|kw| low.contains(kw)) {
        return None;
    }
    Some(cleaned)
}

/// Filters and deduplicates a slice of scraped genres or tags using [`sanitize_tag_label`].
#[must_use]
pub fn sanitize_tag_list(raw: &[String]) -> Vec<String> {
    let mut seen = HashSet::with_capacity(raw.len());
    let mut out = Vec::with_capacity(raw.len());
    for item in raw {
        if let Some(clean) = sanitize_tag_label(item)
            && seen.insert(clean.to_lowercase())
        {
            out.push(clean);
        }
    }
    out
}

fn clean_tag_label(raw: &str) -> Option<String> {
    sanitize_tag_label(raw)
}

fn is_cjk_or_kana_or_hangul(ch: char) -> bool {
    matches!(
        u32::from(ch),
        0x3040..=0x30FF | 0x3400..=0x4DBF | 0x4E00..=0x9FFF | 0xAC00..=0xD7AF
    )
}

#[cfg(test)]
mod tests {
    use super::{sanitize_tag_label, sanitize_tag_list};

    #[test]
    fn sanitize_tag_label_rejects_urls_domains_and_gambling_spam() {
        assert_eq!(sanitize_tag_label("https://example-bet.vip/promo"), None);
        assert_eq!(sanitize_tag_label("http://spam.com"), None);
        assert_eq!(sanitize_tag_label("www.nhacai88.bet"), None);
        assert_eq!(sanitize_tag_label("kubet88.vip"), None);
        assert_eq!(sanitize_tag_label("Nhà cái uy tín"), None);
        assert_eq!(sanitize_tag_label("Tài xỉu nổ hũ"), None);
        assert_eq!(sanitize_tag_label("t.me/spamchannel"), None);
        assert_eq!(sanitize_tag_label("@spamhandle"), None);
        assert_eq!(sanitize_tag_label("0987.654.321"), None);
    }

    #[test]
    fn sanitize_tag_label_preserves_legitimate_genres_and_deduplicates() {
        assert_eq!(sanitize_tag_label("Action"), Some("Action".to_owned()));
        assert_eq!(
            sanitize_tag_label("Chuyển Sinh (123)"),
            Some("Chuyển Sinh".to_owned())
        );
        assert_eq!(sanitize_tag_label("18+"), Some("18+".to_owned()));
        assert_eq!(
            sanitize_tag_label("Slice of Life"),
            Some("Slice of Life".to_owned())
        );

        let cleaned = sanitize_tag_list(&[
            "Action".to_owned(),
            "https://junk.bet".to_owned(),
            "action".to_owned(),
            "Romance".to_owned(),
            "casino online".to_owned(),
        ]);
        assert_eq!(cleaned, vec!["Action", "Romance"]);
    }

    #[test]
    fn detect_adult_signals_avoids_yao_and_young_adult_false_positives() {
        let url = url::Url::parse("https://example.com/manga/xiaoyao").unwrap();
        assert!(!super::detect_adult_signals(
            &url,
            "<html><body><h1>Xiaoyao</h1></body></html>",
            &["Xiaoyao".to_owned(), "Young Adult".to_owned()],
            &["Yao Guai".to_owned()],
        ));
        assert!(super::detect_adult_signals(
            &url,
            "<html><body></body></html>",
            &["Yaoi".to_owned()],
            &[],
        ));
    }
}
