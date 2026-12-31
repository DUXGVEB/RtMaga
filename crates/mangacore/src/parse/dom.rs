use std::sync::LazyLock;

use regex::Regex;
use scraper::{ElementRef, Html, Selector};
use url::Url;

const IMAGE_ATTRS: &[&str] = &[
    "data-original",
    "data-src",
    "data-lazy-src",
    "data-cdn",
    "data-url",
    "data-sv1",
    "data-sv2",
    "data-fb",
    "src",
];

const AD_HOST_LABELS: &[&str] = &[
    "adservice",
    "ads",
    "adserver",
    "popads",
    "tracker",
    "analytics",
];

const IGNORED_DIR_SEGMENTS: &[&str] = &[
    "ads", "advert", "adverts", "adserver", "banners", "avatars", "icons", "emojis", "stickers",
];

const IGNORED_GIF_FILENAME_FRAGMENTS: &[&str] = &[
    "spacer",
    "transparent",
    "clear.",
    "dot.",
    "grey.",
    "gray.",
    "preload",
    "lazy",
    "loading",
    "loader",
    "spinner",
    "blank",
    "pixel",
    "1x1",
];

const IGNORED_FILENAME_FRAGMENTS: &[&str] = &[
    "favicon",
    "logo.",
    "logo-",
    "logo_",
    "avatar.",
    "avatar-",
    "avatar_",
    "icon.",
    "icon-",
    "icon_",
    "emoji",
    "sticker",
    "banner.",
    "banner-",
    "banner_",
    "loading.",
    "loader.",
    "placeholder",
    "spinner",
    "blank.",
    "pixel.",
    "1x1.",
];

static NUMBER_SEGMENT_RE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"\d+(?:[.-]\d+)*").expect("static regex is valid"));

static BASE_HREF_SEL: LazyLock<Selector> =
    LazyLock::new(|| Selector::parse("base[href]").expect("static selector is valid"));
static CARD_IMG_SEL: LazyLock<Selector> =
    LazyLock::new(|| Selector::parse("img").expect("static selector is valid"));
static CSS_BG_URL_RE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r#"(?i)url\(\s*['"]?([^'")\s]+)['"]?\s*\)"#).expect("static regex is valid")
});

fn contains_ascii_icase(haystack: &str, needle_lower: &[u8]) -> bool {
    let h = haystack.as_bytes();
    if needle_lower.is_empty() || h.len() < needle_lower.len() {
        return false;
    }
    h.windows(needle_lower.len())
        .any(|w| w.eq_ignore_ascii_case(needle_lower))
}

fn extract_bg_cover_url(el: ElementRef<'_>, base: &Url) -> Option<Url> {
    let style = el.value().attr("style")?;
    if !contains_ascii_icase(style, b"background") || !contains_ascii_icase(style, b"url(") {
        return None;
    }
    let cap = CSS_BG_URL_RE.captures(style)?;
    let url = abs_url(base, cap.get(1)?.as_str())?;
    (!is_ignored_image_url(&url)).then_some(url)
}

pub fn extract_card_cover(card: ElementRef<'_>, base: &Url) -> Option<Url> {
    if !card.children().any(|c| c.value().is_element()) {
        return extract_bg_cover_url(card, base);
    }

    let mut source_url: Option<Url> = None;
    let mut noscripts: Vec<ElementRef<'_>> = Vec::new();
    let mut bg_url: Option<Url> = extract_bg_cover_url(card, base);

    for el in card.descendants().skip(1).filter_map(ElementRef::wrap) {
        match el.value().name() {
            "img" => {
                if let Some(url) = image_candidates(el, base)
                    .into_iter()
                    .find(|u| !is_ignored_image_url(u))
                {
                    return Some(url);
                }
            }
            "source" if source_url.is_none() => {
                if let Some(srcset) = el
                    .value()
                    .attr("srcset")
                    .or_else(|| el.value().attr("data-srcset"))
                    && let Some(best) = parse_srcset_largest(srcset)
                    && let Some(url) = abs_url(base, best)
                    && !is_ignored_image_url(&url)
                {
                    source_url = Some(url);
                }
            }
            "noscript" => {
                noscripts.push(el);
            }
            _ => {}
        }
        if bg_url.is_none() {
            bg_url = extract_bg_cover_url(el, base);
        }
    }

    if let Some(url) = source_url {
        return Some(url);
    }
    for ns in noscripts {
        let raw = ns.text().collect::<String>();
        if !raw.contains('<') {
            continue;
        }
        let frag = Html::parse_fragment(&raw);
        for img in frag.select(&CARD_IMG_SEL) {
            if let Some(url) = image_candidates(img, base)
                .into_iter()
                .find(|u| !is_ignored_image_url(u))
            {
                return Some(url);
            }
        }
    }
    bg_url
}

pub fn is_placeholder_card_title(raw: &str) -> bool {
    const PLACEHOLDERS: &[&str] = &[
        "cover image",
        "cover",
        "cover art",
        "manga cover",
        "comic cover",
        "book cover",
        "series cover",
        "thumbnail",
        "thumb",
        "poster",
        "image",
        "img",
        "photo",
        "picture",
        "placeholder",
        "loading",
        "no image",
        "ảnh bìa",
        "anh bia",
        "bìa truyện",
        "bia truyen",
        "bìa",
        "表紙",
        "書影",
        "カバー",
        "カバー画像",
        "サムネイル",
        "표지",
        "封面",
    ];
    let cleaned = clean_text(raw);
    if cleaned.is_empty() {
        return true;
    }
    let lower = cleaned.to_lowercase();
    if [
        "/image/",
        "/images/",
        "/img/",
        "/banner/",
        "/banners/",
        "/static/",
        "/assets/",
        "http://",
        "https://",
    ]
    .iter()
    .any(|prefix| lower.starts_with(prefix))
    {
        return true;
    }
    PLACEHOLDERS.contains(&lower.as_str())
}

pub fn clean_cover_alt_title(raw: &str) -> String {
    const SUFFIXES: &[&str] = &[
        " 書影",
        "書影",
        " の表紙",
        "の表紙",
        " 表紙",
        "表紙",
        " カバー画像",
        " カバー",
        " サムネイル",
        " cover image",
        " thumbnail",
    ];
    let mut s = clean_text(raw);
    for suf in SUFFIXES {
        let trimmed = if suf.is_ascii() {
            let low = s.to_ascii_lowercase();
            low.ends_with(suf)
                .then(|| s[..s.len() - suf.len()].trim_end())
        } else {
            s.strip_suffix(suf).map(str::trim_end)
        };
        if let Some(head) = trimmed
            && head.chars().count() >= 2
        {
            s = head.to_owned();
            break;
        }
    }
    s
}

pub fn effective_base_url(doc: &Html, page_url: &Url) -> Url {
    doc.select(&BASE_HREF_SEL)
        .next()
        .and_then(|el| el.value().attr("href"))
        .and_then(|href| page_url.join(href.trim()).ok())
        .unwrap_or_else(|| page_url.clone())
}

pub fn abs_url(base: &Url, raw: &str) -> Option<Url> {
    let trimmed = raw.trim();
    if trimmed.is_empty()
        || trimmed.starts_with("javascript:")
        || trimmed.starts_with("data:")
        || trimmed.starts_with("mailto:")
        || trimmed.starts_with('#')
    {
        return None;
    }
    let mut resolved = if trimmed.starts_with("//") {
        Url::parse(&format!("{}:{trimmed}", base.scheme())).ok()?
    } else {
        base.join(trimmed).ok()?
    };
    if resolved.scheme() == "http" || resolved.scheme() == "https" {
        resolved.set_fragment(None);
        Some(resolved)
    } else {
        None
    }
}

pub fn image_candidates(el: ElementRef<'_>, base: &Url) -> Vec<Url> {
    let mut urls = Vec::new();

    for attr in IMAGE_ATTRS {
        if let Some(val) = el.value().attr(attr)
            && let Some(url) = abs_url(base, val)
            && !urls.contains(&url)
        {
            urls.push(url);
        }
    }

    if let Some(srcset) = el
        .value()
        .attr("srcset")
        .or_else(|| el.value().attr("data-srcset"))
        && let Some(best) = parse_srcset_largest(srcset)
        && let Some(url) = abs_url(base, best)
        && !urls.contains(&url)
    {
        urls.push(url);
    }

    urls
}

pub fn parse_srcset_largest(srcset: &str) -> Option<&str> {
    let mut best: Option<(&str, f32)> = None;
    for part in srcset.split(',') {
        let mut tokens = part.split_whitespace();
        let Some(url) = tokens.next() else {
            continue;
        };
        let weight = tokens
            .next()
            .and_then(|desc| {
                desc.strip_suffix('w')
                    .or_else(|| desc.strip_suffix('x'))
                    .and_then(|n| n.parse::<f32>().ok())
            })
            .unwrap_or(1.0);
        if best.is_none_or(|(_, w)| weight > w) {
            best = Some((url, weight));
        }
    }
    best.map(|(url, _)| url)
}

pub fn is_ignored_image_url(url: &Url) -> bool {
    let ext = std::path::Path::new(url.path())
        .extension()
        .and_then(std::ffi::OsStr::to_str)
        .unwrap_or("");
    if ext.eq_ignore_ascii_case("svg") || ext.eq_ignore_ascii_case("ico") {
        return true;
    }
    if let Some(host) = url.host_str() {
        let lower_host = host.to_ascii_lowercase();
        if lower_host
            .split('.')
            .any(|label| AD_HOST_LABELS.contains(&label))
        {
            return true;
        }
    }
    let segments: Vec<String> = url
        .path_segments()
        .map(|it| {
            it.filter(|s| !s.is_empty())
                .map(str::to_ascii_lowercase)
                .collect()
        })
        .unwrap_or_default();

    let Some((filename, dirs)) = segments.split_last() else {
        return false;
    };

    if ext.eq_ignore_ascii_case("gif")
        && IGNORED_GIF_FILENAME_FRAGMENTS
            .iter()
            .any(|frag| filename.contains(frag))
    {
        return true;
    }

    if dirs
        .iter()
        .any(|dir| IGNORED_DIR_SEGMENTS.contains(&dir.as_str()))
    {
        return true;
    }

    IGNORED_FILENAME_FRAGMENTS
        .iter()
        .any(|frag| filename.contains(frag))
}

pub fn is_declared_too_small(el: ElementRef<'_>, min_px: u32) -> bool {
    for attr in ["width", "height"] {
        if let Some(raw) = el.value().attr(attr)
            && let Ok(px) = raw.trim().trim_end_matches("px").parse::<u32>()
            && px > 0
            && px < min_px
        {
            return true;
        }
    }
    false
}

pub fn is_inside_chrome(el: ElementRef<'_>) -> bool {
    for anc in el.ancestors().filter_map(ElementRef::wrap) {
        let name = anc.value().name();
        if matches!(name, "header" | "nav" | "footer" | "aside") {
            return true;
        }
    }
    false
}

pub fn clean_text(raw: &str) -> String {
    raw.split_whitespace().collect::<Vec<_>>().join(" ")
}

pub fn url_pattern_key(url: &Url) -> String {
    let host = url.host_str().unwrap_or("");
    let normalized_path = NUMBER_SEGMENT_RE.replace_all(url.path(), "{n}");
    format!("{host}{normalized_path}")
}

pub fn strip_site_suffix(title: &str) -> String {
    let cleaned = clean_text(title);
    for sep in [" | ", " - ", " — ", " :: "] {
        if let Some((head, _)) = cleaned.split_once(sep) {
            let trimmed = head.trim();
            if trimmed.chars().count() >= 2 {
                return trimmed.to_owned();
            }
        }
    }
    cleaned
}

pub(crate) fn warmup_dom_statics() {
    let _ = (
        &*NUMBER_SEGMENT_RE,
        &*BASE_HREF_SEL,
        &*CARD_IMG_SEL,
        &*CSS_BG_URL_RE,
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn allows_gif_manga_pages_and_ad_hash_shard_paths_while_filtering_spacers() {
        assert!(!is_ignored_image_url(
            &Url::parse("https://cdn.example.com/ch1/001.gif").unwrap()
        ));
        assert!(!is_ignored_image_url(
            &Url::parse("https://cdn.example.com/images/ad/page01.webp").unwrap()
        ));
        assert!(is_ignored_image_url(
            &Url::parse("https://cdn.example.com/static/spacer.gif").unwrap()
        ));
        assert!(is_ignored_image_url(
            &Url::parse("https://cdn.example.com/ads/banner.jpg").unwrap()
        ));
        assert!(!is_ignored_image_url(
            &Url::parse("https://uploads.reader.example/covers/111/a.jpg").unwrap()
        ));
        assert!(is_ignored_image_url(
            &Url::parse("https://ads.reader.example/promo/a.jpg").unwrap()
        ));
    }

    #[test]
    fn extract_card_cover_falls_back_to_noscript_and_strips_cover_alt_suffix() {
        let html = r#"<div class="card">
            <a href="/works/100">
                <img alt="Sample Title 書影" src="data:image/gif;base64,R0lGODlhAQABAIAAAAAAAP///yH5BAEAAAAALAAAAAABAAEAAAIBRAA7" data-nimg="responsive">
                <noscript><img src="https://cdn.example.com/covers/100.jpg" srcset="https://cdn.example.com/covers/100_2x.jpg 2x"></noscript>
            </a>
        </div>"#;
        let doc = Html::parse_document(html);
        let sel = Selector::parse(".card").unwrap();
        let card = doc.select(&sel).next().unwrap();
        let base = Url::parse("https://reader.example.com/").unwrap();
        let cover = extract_card_cover(card, &base).expect("noscript cover must resolve");
        assert_eq!(cover.as_str(), "https://cdn.example.com/covers/100.jpg");
        assert_eq!(clean_cover_alt_title("Sample Title 書影"), "Sample Title");
        assert_eq!(clean_cover_alt_title("Hero Story 表紙"), "Hero Story");
        assert_eq!(clean_cover_alt_title("書影"), "書影");
    }
}
