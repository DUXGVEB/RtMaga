//! Official Japanese free manga platform adapters (26 platforms across `GigaViewer`, `Comici+`,
//! and 10 standalone official web portals).
//!
//! All portal descriptors carry generic root domain URLs only — never specific copyrighted works,
//! series titles, or work/episode IDs.

pub mod alphapolis;
pub mod comic_walker;
pub mod comici;
pub mod gangan_online;
pub mod ganma;
pub mod gigaviewer;
pub mod magapoke;
pub mod mangaplus;
pub mod mangaz;
pub mod niconico;
pub mod pixiv_comic;
pub mod urasunday;

#[cfg(test)]
mod tests;

use std::collections::BTreeMap;
use std::sync::LazyLock;

use regex::Regex;
use scraper::{Html, Selector};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use url::Url;

use crate::diagnostics::SourceErrorCode;
use crate::error::{ClassifiedFailureDetail, ScrapeError};
use crate::http::DEFAULT_USER_AGENT;
use crate::model::{
    CatalogEntry, CatalogPage, ChapterAccessState, ChapterRef, NavLink, PaginationInfo, SiteId,
};
use crate::parse::chapters::extract_chapter_number;
use crate::parse::dom::{abs_url, clean_text};
use crate::parse::filters::SiteFilterSchema;
use crate::recognize::UrlKind;
use crate::source::Source;

static JP_EPISODE_NUM_RE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?i)(?:第\s*|ep\.?\s*|episode\s*|ch\.?\s*|chapter\s*|#\s*)(\d+(?:\.\d+)?)")
        .expect("static JP episode regex is valid")
});

static LINK_SEL: LazyLock<Selector> =
    LazyLock::new(|| Selector::parse("a[href]").expect("static link selector is valid"));

static IMG_SEL: LazyLock<Selector> =
    LazyLock::new(|| Selector::parse("img").expect("static img selector is valid"));

static OG_TITLE_SEL: LazyLock<Selector> = LazyLock::new(|| {
    Selector::parse(r#"meta[property="og:title"], meta[name="twitter:title"]"#)
        .expect("static meta title selector is valid")
});

static OG_IMAGE_SEL: LazyLock<Selector> = LazyLock::new(|| {
    Selector::parse(r#"meta[property="og:image"], meta[name="twitter:image"]"#)
        .expect("static meta image selector is valid")
});

static OG_DESC_SEL: LazyLock<Selector> = LazyLock::new(|| {
    Selector::parse(r#"meta[property="og:description"], meta[name="description"]"#)
        .expect("static meta desc selector is valid")
});

static REL_PREV_SEL: LazyLock<Selector> = LazyLock::new(|| {
    Selector::parse(r#"link[rel="prev"][href], a[rel="prev"][href]"#)
        .expect("static rel prev selector is valid")
});

static REL_NEXT_SEL: LazyLock<Selector> = LazyLock::new(|| {
    Selector::parse(r#"link[rel="next"][href], a[rel="next"][href]"#)
        .expect("static rel next selector is valid")
});

/// Internal engine classification for built-in Japanese official manga portals.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
#[non_exhaustive]
pub enum JpPortalEngine {
    /// Shared `GigaViewer` / Hatena platform (11 domains).
    GigaViewer,
    /// Shared `Comici+` platform (5 domains).
    Comici,
    /// Dedicated standalone official portal (10 domains).
    Standalone,
}

/// Read-only descriptor for an official Japanese free manga portal (generic root URL only).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct JpPortalInfo {
    /// Stable adapter identifier (matches [`Source::id`]).
    pub id: &'static str,
    /// Display name (English / international).
    pub name: &'static str,
    /// Native Japanese portal title.
    pub native_name: &'static str,
    /// Generic root domain URL (never a work or episode URL).
    pub base_url: &'static str,
    /// Accepted hostnames (apex and `www.` variants where applicable).
    pub domains: &'static [&'static str],
    /// Underlying engine family.
    pub engine: JpPortalEngine,
    /// ISO language code (`"ja"`).
    pub language: &'static str,
    /// Optional generic search URL template containing `{query}`.
    pub search_template: Option<&'static str>,
}

/// Complete catalog of all 26 official Japanese free manga platforms (generic root domains only).
pub const JP_PORTAL_CATALOG: &[JpPortalInfo] = &[
    // --- GigaViewer / Hatena (11 domains) ---
    JpPortalInfo {
        id: "shonenjumpplus",
        name: "Shonen Jump+",
        native_name: "少年ジャンプ+",
        base_url: "https://shonenjumpplus.com",
        domains: &["shonenjumpplus.com", "www.shonenjumpplus.com"],
        engine: JpPortalEngine::GigaViewer,
        language: "ja",
        search_template: Some("https://shonenjumpplus.com/search?q={query}"),
    },
    JpPortalInfo {
        id: "tonarinoyj",
        name: "Tonari no Young Jump",
        native_name: "となりのヤングジャンプ",
        base_url: "https://tonarinoyj.jp",
        domains: &["tonarinoyj.jp", "www.tonarinoyj.jp"],
        engine: JpPortalEngine::GigaViewer,
        language: "ja",
        search_template: Some("https://tonarinoyj.jp/search?q={query}"),
    },
    JpPortalInfo {
        id: "comic_days",
        name: "Comic DAYS",
        native_name: "コミックDAYS",
        base_url: "https://comic-days.com",
        domains: &["comic-days.com", "www.comic-days.com"],
        engine: JpPortalEngine::GigaViewer,
        language: "ja",
        search_template: Some("https://comic-days.com/search?q={query}"),
    },
    JpPortalInfo {
        id: "sunday_webry",
        name: "Sunday Webry",
        native_name: "サンデーうぇぶり",
        base_url: "https://www.sunday-webry.com",
        domains: &["www.sunday-webry.com", "sunday-webry.com"],
        engine: JpPortalEngine::GigaViewer,
        language: "ja",
        search_template: Some("https://www.sunday-webry.com/search?q={query}"),
    },
    JpPortalInfo {
        id: "kuragebunch",
        name: "Kurage Bunch",
        native_name: "くらげバンチ",
        base_url: "https://kuragebunch.com",
        domains: &["kuragebunch.com", "www.kuragebunch.com"],
        engine: JpPortalEngine::GigaViewer,
        language: "ja",
        search_template: Some("https://kuragebunch.com/search?q={query}"),
    },
    JpPortalInfo {
        id: "comic_zenon",
        name: "Comic Zenon",
        native_name: "ゼノン編集部",
        base_url: "https://comic-zenon.com",
        domains: &["comic-zenon.com", "www.comic-zenon.com"],
        engine: JpPortalEngine::GigaViewer,
        language: "ja",
        search_template: Some("https://comic-zenon.com/search?q={query}"),
    },
    JpPortalInfo {
        id: "comic_gardo",
        name: "Comic Gardo",
        native_name: "コミックガルド",
        base_url: "https://comic-gardo.com",
        domains: &["comic-gardo.com", "www.comic-gardo.com"],
        engine: JpPortalEngine::GigaViewer,
        language: "ja",
        search_template: Some("https://comic-gardo.com/search?q={query}"),
    },
    JpPortalInfo {
        id: "comic_earthstar",
        name: "Comic Earth Star",
        native_name: "コミック アース・スター",
        base_url: "https://comic-earthstar.com",
        domains: &["comic-earthstar.com", "www.comic-earthstar.com"],
        engine: JpPortalEngine::GigaViewer,
        language: "ja",
        search_template: Some("https://comic-earthstar.com/search?q={query}"),
    },
    JpPortalInfo {
        id: "comic_action",
        name: "Web Action",
        native_name: "webアクション",
        base_url: "https://comic-action.com",
        domains: &["comic-action.com", "www.comic-action.com"],
        engine: JpPortalEngine::GigaViewer,
        language: "ja",
        search_template: Some("https://comic-action.com/search?q={query}"),
    },
    JpPortalInfo {
        id: "magcomi",
        name: "MAGCOMI",
        native_name: "マグコミ",
        base_url: "https://magcomi.com",
        domains: &["magcomi.com", "www.magcomi.com"],
        engine: JpPortalEngine::GigaViewer,
        language: "ja",
        search_template: Some("https://magcomi.com/search?q={query}"),
    },
    JpPortalInfo {
        id: "ichicomi",
        name: "Ichicomi",
        native_name: "イチコミ",
        base_url: "https://ichicomi.com",
        domains: &["ichicomi.com", "www.ichicomi.com"],
        engine: JpPortalEngine::GigaViewer,
        language: "ja",
        search_template: Some("https://ichicomi.com/search?q={query}"),
    },
    // --- Comici+ (5 domains) ---
    JpPortalInfo {
        id: "championcross",
        name: "Champion Cross",
        native_name: "チャンピオンクロス",
        base_url: "https://championcross.jp",
        domains: &["championcross.jp", "www.championcross.jp"],
        engine: JpPortalEngine::Comici,
        language: "ja",
        search_template: Some("https://championcross.jp/search?keyword={query}"),
    },
    JpPortalInfo {
        id: "youngchampion",
        name: "Young Champion Web",
        native_name: "ヤンチャンWeb",
        base_url: "https://youngchampion.jp",
        domains: &["youngchampion.jp", "www.youngchampion.jp"],
        engine: JpPortalEngine::Comici,
        language: "ja",
        search_template: Some("https://youngchampion.jp/search?keyword={query}"),
    },
    JpPortalInfo {
        id: "younganimal",
        name: "Young Animal Web",
        native_name: "ヤングアニマルWeb",
        base_url: "https://younganimal.com",
        domains: &["younganimal.com", "www.younganimal.com"],
        engine: JpPortalEngine::Comici,
        language: "ja",
        search_template: Some("https://younganimal.com/search?keyword={query}"),
    },
    JpPortalInfo {
        id: "takecomic",
        name: "Takecomic",
        native_name: "竹コミ！",
        base_url: "https://takecomic.jp",
        domains: &["takecomic.jp", "www.takecomic.jp"],
        engine: JpPortalEngine::Comici,
        language: "ja",
        search_template: Some("https://takecomic.jp/search?keyword={query}"),
    },
    JpPortalInfo {
        id: "comic_growl",
        name: "Comic Growl",
        native_name: "コミックグロウル",
        base_url: "https://comic-growl.com",
        domains: &["comic-growl.com", "www.comic-growl.com"],
        engine: JpPortalEngine::Comici,
        language: "ja",
        search_template: Some("https://comic-growl.com/search?keyword={query}"),
    },
    // --- Standalone Official Portals (10 domains) ---
    JpPortalInfo {
        id: "pixiv_comic",
        name: "pixiv Comic",
        native_name: "pixivコミック",
        base_url: "https://comic.pixiv.net",
        domains: &["comic.pixiv.net"],
        engine: JpPortalEngine::Standalone,
        language: "ja",
        search_template: Some("https://comic.pixiv.net/search?q={query}"),
    },
    JpPortalInfo {
        id: "comic_walker",
        name: "KadoComi (ComicWalker)",
        native_name: "カドコミ",
        base_url: "https://comic-walker.com",
        domains: &["comic-walker.com", "www.comic-walker.com"],
        engine: JpPortalEngine::Standalone,
        language: "ja",
        search_template: Some("https://comic-walker.com/search?keyword={query}"),
    },
    JpPortalInfo {
        id: "niconico_manga",
        name: "Niconico Manga",
        native_name: "ニコニコ漫画",
        base_url: "https://manga.nicovideo.jp",
        domains: &[
            "manga.nicovideo.jp",
            "sp.manga.nicovideo.jp",
            "seiga.nicovideo.jp",
        ],
        engine: JpPortalEngine::Standalone,
        language: "ja",
        search_template: Some("https://manga.nicovideo.jp/search?q={query}"),
    },
    JpPortalInfo {
        id: "magapoke",
        name: "Magazine Pocket",
        native_name: "マガポケ",
        base_url: "https://pocket.shonenmagazine.com",
        domains: &["pocket.shonenmagazine.com"],
        engine: JpPortalEngine::Standalone,
        language: "ja",
        search_template: Some("https://pocket.shonenmagazine.com/search?q={query}"),
    },
    JpPortalInfo {
        id: "gangan_online",
        name: "Gangan Online",
        native_name: "ガンガンONLINE",
        base_url: "https://www.ganganonline.com",
        domains: &["www.ganganonline.com", "ganganonline.com"],
        engine: JpPortalEngine::Standalone,
        language: "ja",
        search_template: Some("https://www.ganganonline.com/search?keyword={query}"),
    },
    JpPortalInfo {
        id: "urasunday",
        name: "Ura Sunday",
        native_name: "裏サンデー",
        base_url: "https://urasunday.com",
        domains: &["urasunday.com", "www.urasunday.com"],
        engine: JpPortalEngine::Standalone,
        language: "ja",
        search_template: Some("https://urasunday.com/search?q={query}"),
    },
    JpPortalInfo {
        id: "alphapolis",
        name: "AlphaPolis Official",
        native_name: "アルファポリス公式漫画",
        base_url: "https://www.alphapolis.co.jp/manga/official",
        domains: &["www.alphapolis.co.jp", "alphapolis.co.jp"],
        engine: JpPortalEngine::Standalone,
        language: "ja",
        search_template: Some("https://www.alphapolis.co.jp/manga/official?query={query}"),
    },
    JpPortalInfo {
        id: "ganma",
        name: "GANMA!",
        native_name: "ガンマ",
        base_url: "https://ganma.jp",
        domains: &["ganma.jp", "www.ganma.jp"],
        engine: JpPortalEngine::Standalone,
        language: "ja",
        search_template: Some("https://ganma.jp/web/search?word={query}"),
    },
    JpPortalInfo {
        id: "mangaz",
        name: "Manga Library Z",
        native_name: "マンガ図書館Z",
        base_url: "https://www.mangaz.com",
        domains: &["www.mangaz.com", "mangaz.com"],
        engine: JpPortalEngine::Standalone,
        language: "ja",
        search_template: Some("https://www.mangaz.com/title/index?text={query}"),
    },
    JpPortalInfo {
        id: "mangaplus",
        name: "MANGA Plus",
        native_name: "MANGA Plus by SHUEISHA",
        base_url: "https://mangaplus.shueisha.co.jp",
        domains: &[
            "mangaplus.shueisha.co.jp",
            "www.mangaplus.shueisha.co.jp",
            "jumpg-webapi.tokyo-cdn.com",
        ],
        engine: JpPortalEngine::Standalone,
        language: "ja",
        search_template: Some("https://mangaplus.shueisha.co.jp/manga_list/all"),
    },
];

/// Returns the static catalog of all 26 official Japanese free manga platforms.
#[must_use]
pub const fn jp_portal_catalog() -> &'static [JpPortalInfo] {
    JP_PORTAL_CATALOG
}

/// Finds the [`JpPortalInfo`] entry for a built-in JP adapter ID.
#[must_use]
pub fn portal_by_id(id: &str) -> Option<&'static JpPortalInfo> {
    JP_PORTAL_CATALOG.iter().find(|p| p.id == id)
}

/// Returns all 26 built-in Japanese official manga platform [`Source`] adapters.
#[must_use]
pub fn jp_adapters() -> Vec<Box<dyn Source>> {
    let mut adapters: Vec<Box<dyn Source>> = Vec::with_capacity(JP_PORTAL_CATALOG.len());
    for portal in JP_PORTAL_CATALOG {
        match portal.engine {
            JpPortalEngine::GigaViewer => {
                adapters.push(Box::new(gigaviewer::GigaViewerSource::new(portal)));
            }
            JpPortalEngine::Comici => {
                adapters.push(Box::new(comici::ComiciSource::new(portal)));
            }
            JpPortalEngine::Standalone => {}
        }
    }
    adapters.push(Box::new(pixiv_comic::PixivComicSource));
    adapters.push(Box::new(comic_walker::ComicWalkerSource));
    adapters.push(Box::new(niconico::NiconicoMangaSource));
    adapters.push(Box::new(magapoke::MagapokeSource));
    adapters.push(Box::new(gangan_online::GanganOnlineSource));
    adapters.push(Box::new(urasunday::UraSundaySource));
    adapters.push(Box::new(alphapolis::AlphaPolisSource));
    adapters.push(Box::new(ganma::GanmaSource));
    adapters.push(Box::new(mangaz::MangaZSource));
    adapters.push(Box::new(mangaplus::MangaPlusSource));
    adapters
}

/// Matches a lowercase hostname (and optional path) to a built-in JP adapter ID.
#[must_use]
pub fn match_jp_adapter_id(host_lower: &str, path: Option<&str>) -> Option<&'static str> {
    if host_lower == "seiga.nicovideo.jp" {
        if let Some(p) = path
            && !p.starts_with("/manga")
        {
            return None;
        }
        return Some("niconico_manga");
    }
    if matches!(host_lower, "www.alphapolis.co.jp" | "alphapolis.co.jp") {
        if let Some(p) = path
            && !p.is_empty()
            && p != "/"
            && !p.starts_with("/manga/official")
        {
            return None;
        }
        return Some("alphapolis");
    }
    for portal in JP_PORTAL_CATALOG {
        if portal.domains.contains(&host_lower) {
            return Some(portal.id);
        }
    }
    None
}

/// Classifies a Japanese portal URL into `(adapter_id, display_name, UrlKind)` before fetching.
#[must_use]
pub fn classify_jp_url(url: &Url) -> Option<(&'static str, &'static str, UrlKind)> {
    let host = url.host_str()?.to_ascii_lowercase();
    let adapter_id = match_jp_adapter_id(&host, Some(url.path()))?;
    let portal = portal_by_id(adapter_id)?;
    let kind = match portal.engine {
        JpPortalEngine::GigaViewer => gigaviewer::classify_url(url),
        JpPortalEngine::Comici => comici::classify_url(url),
        JpPortalEngine::Standalone => match adapter_id {
            "pixiv_comic" => pixiv_comic::classify_url(url),
            "comic_walker" => comic_walker::classify_url(url),
            "niconico_manga" => niconico::classify_url(url),
            "magapoke" => magapoke::classify_url(url),
            "gangan_online" => gangan_online::classify_url(url),
            "urasunday" => urasunday::classify_url(url),
            "alphapolis" => alphapolis::classify_url(url),
            "ganma" => ganma::classify_url(url),
            "mangaz" => mangaz::classify_url(url),
            "mangaplus" => mangaplus::classify_url(url),
            _ => UrlKind::UnsupportedUrl,
        },
    };
    Some((portal.id, portal.name, kind))
}

/// Checks whether `url`'s lowercase hostname matches any entry in `domains`.
#[must_use]
pub(crate) fn host_in_domains(url: &Url, domains: &[&str]) -> bool {
    url.host_str()
        .is_some_and(|h| domains.contains(&h.to_ascii_lowercase().as_str()))
}

/// Splits non-empty URL path segments into a collected vector.
#[must_use]
pub(crate) fn path_segments(url: &Url) -> Vec<&str> {
    url.path_segments()
        .map(|segs| segs.filter(|s| !s.is_empty()).collect())
        .unwrap_or_default()
}

/// Normalizes Japanese publisher age-rating signals into `"safe"`, `"suggestive"`, or `"18+"`.
#[must_use]
pub fn normalize_jp_age_rating(raw: Option<&str>, tags: &[String], title: &str) -> Option<String> {
    if let Some(val) = raw.map(str::trim).filter(|s| !s.is_empty()) {
        let lower = val.to_ascii_lowercase();
        if lower.contains("18")
            || lower.contains("adult")
            || lower.contains("mature")
            || lower.contains("erotica")
            || lower.contains("nsfw")
            || val.contains("成人")
            || val.contains("18禁")
            || val.contains("アダルト")
        {
            return Some("18+".to_owned());
        }
        if lower.contains("15")
            || lower.contains("16")
            || lower.contains("teen")
            || lower.contains("suggestive")
            || lower.contains("ecchi")
            || val.contains("セクシー")
            || val.contains("青年")
        {
            return Some("suggestive".to_owned());
        }
        if lower.contains("all")
            || lower.contains("safe")
            || lower.contains("general")
            || val.contains("全年齢")
            || val.contains("一般")
        {
            return Some("safe".to_owned());
        }
    }

    let combined = format!("{} {}", title, tags.join(" "));
    let lower = combined.to_ascii_lowercase();
    if lower.contains("r-18")
        || lower.contains("r18")
        || combined.contains("18禁")
        || combined.contains("成人向")
        || combined.contains("アダルト")
    {
        return Some("18+".to_owned());
    }
    if lower.contains("r-15") || lower.contains("r15") || combined.contains("セクシー") {
        return Some("suggestive".to_owned());
    }
    None
}

/// Normalizes Japanese chapter access labels, point prices, and ticket flags into
/// [`ChapterAccessState`].
#[must_use]
pub fn classify_jp_access_state(
    is_free: Option<bool>,
    is_wait_free: Option<bool>,
    price_points: Option<u64>,
    label: Option<&str>,
) -> ChapterAccessState {
    if is_wait_free == Some(true) {
        return ChapterAccessState::WaitFree;
    }
    if let Some(raw) = label.map(str::trim).filter(|s| !s.is_empty()) {
        let lower = raw.to_ascii_lowercase();
        if lower.contains("wait_free")
            || lower.contains("wait-free")
            || lower.contains("waitfree")
            || lower.contains("ticket")
            || lower.contains("rental")
            || raw.contains("待てば無料")
            || raw.contains("毎日無料")
            || raw.contains("チャージ")
            || raw.contains("チケット")
            || raw.contains("¥0")
            || raw.contains("0円")
            || raw.contains("ライフ")
        {
            return ChapterAccessState::WaitFree;
        }
        if lower.contains("locked")
            || lower.contains("paid")
            || lower.contains("paywall")
            || lower.contains("premium")
            || lower.contains("coin")
            || lower.contains("point")
            || lower.contains("private")
            || raw.contains("有料")
            || raw.contains("ポイント")
            || raw.contains("コイン")
            || raw.contains("購入")
            || raw.contains("先読み")
            || raw.contains("限定")
        {
            return ChapterAccessState::Locked;
        }
        if lower == "free" || raw.contains("無料") {
            return ChapterAccessState::Free;
        }
    }
    if is_free == Some(true) {
        return ChapterAccessState::Free;
    }
    if price_points.is_some_and(|p| p > 0) || is_free == Some(false) {
        return ChapterAccessState::Locked;
    }
    ChapterAccessState::Free
}

/// Parses a chapter/episode number from Japanese or English chapter labels (e.g. `第12話`, `第3.5話`).
#[must_use]
pub fn extract_episode_number_jp(label: &str) -> Option<f32> {
    if let Some(caps) = JP_EPISODE_NUM_RE.captures(label)
        && let Ok(num) = caps[1].parse::<f32>()
    {
        return Some(num);
    }
    extract_chapter_number(label)
}

/// CDN / API host suffixes mapped to their canonical Japanese official portal `Referer` URL.
const JP_CDN_REFERER_RULES: &[(&str, &str)] = &[
    ("tokyo-cdn.com", "https://mangaplus.shueisha.co.jp/"),
    ("pximg.net", "https://comic.pixiv.net/"),
    ("pixiv.net", "https://comic.pixiv.net/"),
    ("nicomanga.jp", "https://manga.nicovideo.jp/"),
    ("nicovideo.jp", "https://manga.nicovideo.jp/"),
    ("st-hatena.com", "https://shonenjumpplus.com/"),
    ("hatena.ne.jp", "https://shonenjumpplus.com/"),
    ("comici.jp", "https://championcross.jp/"),
    ("shonenmagazine.com", "https://pocket.shonenmagazine.com/"),
    ("ganganonline.com", "https://www.ganganonline.com/"),
    ("alphapolis.co.jp", "https://www.alphapolis.co.jp/"),
    ("comic-walker.com", "https://comic-walker.com/"),
    ("urasunday.com", "https://urasunday.com/"),
    ("ganma.jp", "https://ganma.jp/"),
    ("mangaz.com", "https://www.mangaz.com/"),
];

fn host_matches_suffix(host_lower: &str, suffix: &str) -> bool {
    host_lower == suffix
        || (host_lower.len() > suffix.len()
            && host_lower.ends_with(suffix)
            && host_lower.as_bytes()[host_lower.len() - suffix.len() - 1] == b'.')
}

/// Returns the canonical `Referer` URL for any of the 26 built-in Japanese official manga
/// portals or their image/API CDN subdomains.
#[must_use]
pub fn jp_portal_default_referer(host_lower: &str) -> Option<&'static str> {
    let trimmed = host_lower.trim();
    if trimmed.is_empty() {
        return None;
    }
    for portal in JP_PORTAL_CATALOG {
        for &domain in portal.domains {
            let apex = domain.strip_prefix("www.").unwrap_or(domain);
            if host_matches_suffix(trimmed, apex) {
                return Some(portal.base_url);
            }
        }
    }
    for &(suffix, referer) in JP_CDN_REFERER_RULES {
        if host_matches_suffix(trimmed, suffix) {
            return Some(referer);
        }
    }
    None
}

/// Returns `true` when `host_lower` belongs to any of the 26 Japanese official manga portals
/// or their known image/API CDNs (subject to conservative upstream concurrency caps).
#[must_use]
pub fn is_jp_portal_or_cdn_host(host_lower: &str) -> bool {
    jp_portal_default_referer(host_lower).is_some()
}

/// Returns platform-required non-Referer/non-UA headers for a Japanese portal host when missing.
#[must_use]
pub fn jp_portal_required_headers(host_lower: &str) -> &'static [(&'static str, &'static str)] {
    let trimmed = host_lower.trim();
    if host_matches_suffix(trimmed, "comic.pixiv.net") || host_matches_suffix(trimmed, "pximg.net")
    {
        return &[("X-Requested-With", "pixivcomic")];
    }
    if host_matches_suffix(trimmed, "ganma.jp") {
        return &[("X-From", "https://ganma.jp/web")];
    }
    &[]
}

fn has_header_case_insensitive(map: &BTreeMap<String, String>, name: &str) -> bool {
    map.keys().any(|k| k.eq_ignore_ascii_case(name))
}

/// Builds per-page custom HTTP headers required by a Japanese image CDN without overwriting any
/// explicit adapter-supplied `User-Agent`, `Referer`, or `Origin` header.
#[must_use]
pub(crate) fn jp_image_headers(referer: &Url, extra: &[(&str, &str)]) -> BTreeMap<String, String> {
    let mut map = BTreeMap::new();
    for &(k, v) in extra {
        let key = k.trim();
        let val = v.trim();
        if !key.is_empty() && !val.is_empty() {
            map.insert(key.to_owned(), val.to_owned());
        }
    }
    if !has_header_case_insensitive(&map, "user-agent") {
        map.insert("User-Agent".to_owned(), DEFAULT_USER_AGENT.to_owned());
    }
    if !has_header_case_insensitive(&map, "origin")
        && let Some(origin) = origin_string(referer)
    {
        map.insert("Origin".to_owned(), origin);
    }
    if let Some(host) = referer.host_str() {
        let lower = host.to_ascii_lowercase();
        for &(k, v) in jp_portal_required_headers(&lower) {
            if !has_header_case_insensitive(&map, k) {
                map.insert(k.to_owned(), v.to_owned());
            }
        }
    }
    map
}

/// Extracts `scheme://host[:port]` origin from `url`.
#[must_use]
pub(crate) fn origin_string(url: &Url) -> Option<String> {
    let host = url.host_str()?;
    Some(match url.port() {
        Some(port) => format!("{}://{host}:{port}", url.scheme()),
        None => format!("{}://{host}", url.scheme()),
    })
}

/// Unescapes standard HTML character references used inside `data-*` JSON attributes.
#[must_use]
pub(crate) fn unescape_html_entities(raw: &str) -> String {
    raw.replace("&quot;", "\"")
        .replace("&#34;", "\"")
        .replace("&#39;", "'")
        .replace("&#x27;", "'")
        .replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&amp;", "&")
}

/// Extracts and parses a `<script id="<script_id>">` JSON body or `data-value` attribute.
#[must_use]
pub(crate) fn extract_script_json_by_id(doc: &Html, script_id: &str) -> Option<Value> {
    let sel_str = format!("script#{script_id}");
    let sel = Selector::parse(&sel_str).ok()?;
    let el = doc.select(&sel).next()?;
    if let Some(attr) = el
        .value()
        .attr("data-value")
        .or_else(|| el.value().attr("data-json"))
    {
        let decoded = unescape_html_entities(attr);
        if let Ok(val) = serde_json::from_str::<Value>(&decoded) {
            return Some(val);
        }
    }
    let body = el.text().collect::<String>();
    let trimmed = body.trim();
    if trimmed.is_empty() {
        return None;
    }
    serde_json::from_str::<Value>(trimmed).ok()
}

/// Extracts `og:title` / `<title>` from an HTML document.
#[must_use]
pub(crate) fn extract_og_title(doc: &Html) -> Option<String> {
    if let Some(content) = doc
        .select(&OG_TITLE_SEL)
        .filter_map(|el| el.value().attr("content"))
        .map(clean_text)
        .find(|s| !s.is_empty())
    {
        return Some(content);
    }
    let title_sel = Selector::parse("title").ok()?;
    doc.select(&title_sel)
        .next()
        .map(|el| clean_text(&el.text().collect::<String>()))
        .filter(|s| !s.is_empty())
}

/// Extracts `og:image` absolute URL from an HTML document.
#[must_use]
pub(crate) fn extract_og_image(doc: &Html, base: &Url) -> Option<Url> {
    doc.select(&OG_IMAGE_SEL)
        .filter_map(|el| el.value().attr("content"))
        .find_map(|raw| abs_url(base, raw))
}

/// Extracts `og:description` / `meta[name="description"]` from an HTML document.
#[must_use]
pub(crate) fn extract_og_description(doc: &Html) -> Option<String> {
    doc.select(&OG_DESC_SEL)
        .filter_map(|el| el.value().attr("content"))
        .map(clean_text)
        .find(|s| !s.is_empty())
}

/// Builds a structured `PaywallOrSubscriptionRequired` error so `services/reader.rs` surfaces
/// `RtMaga`'s structured Chapter Access UI instead of a broken-image error.
#[must_use]
pub(crate) fn paywall_error(url: &Url, detail: impl Into<String>) -> ScrapeError {
    let detail_str = detail.into();
    ScrapeError::classified(ClassifiedFailureDetail {
        code: SourceErrorCode::PaywallOrSubscriptionRequired,
        url: url.as_str().to_owned(),
        host: url.host_str().map(str::to_owned),
        status: Some(402),
        stage: "jp_adapter_chapter_access".to_owned(),
        detail: detail_str,
        evidence: vec!["jp_chapter_access_restricted".to_owned()],
    })
}

/// Extracts generic catalog cards matching a path prefix predicate from a JP portal listing page.
#[must_use]
pub(crate) fn extract_jp_catalog_page(
    doc: &Html,
    page_url: &Url,
    portal: &JpPortalInfo,
    url_kind: UrlKind,
    matches_series_path: impl Fn(&str) -> bool,
) -> CatalogPage {
    let mut entries: Vec<CatalogEntry> = Vec::new();
    let mut seen = std::collections::HashSet::new();

    for a in doc.select(&LINK_SEL) {
        let Some(href) = a.value().attr("href") else {
            continue;
        };
        let Some(target) = abs_url(page_url, href) else {
            continue;
        };
        if !matches_series_path(target.path()) {
            continue;
        }
        let key = target.as_str().trim_end_matches('/').to_owned();
        if !seen.insert(key) {
            continue;
        }

        let img = a.select(&IMG_SEL).next();
        let cover = img.and_then(|el| {
            el.value()
                .attr("data-src")
                .or_else(|| el.value().attr("data-original"))
                .or_else(|| el.value().attr("data-lazy-src"))
                .or_else(|| el.value().attr("src"))
                .and_then(|s| abs_url(page_url, s))
        });
        let img_alt = img
            .and_then(|el| el.value().attr("alt"))
            .map(clean_text)
            .filter(|s| !s.is_empty());
        let text = clean_text(&a.text().collect::<String>());
        let title = if !text.is_empty() {
            text
        } else if let Some(alt) = img_alt {
            alt
        } else {
            continue;
        };

        entries.push(CatalogEntry {
            url: target,
            title,
            alt_titles: Vec::new(),
            cover,
            latest_chapter: None,
            status: None,
            genres: Vec::new(),
            source_id: None,
            chapter_count: None,
            updated_at: None,
        });
        if entries.len() >= 60 {
            break;
        }
    }

    let query = page_url
        .query_pairs()
        .find(|(k, _)| matches!(k.as_ref(), "q" | "keyword" | "word" | "text" | "query"))
        .map(|(_, v)| v.trim().to_owned())
        .filter(|s| !s.is_empty());

    CatalogPage {
        url: page_url.clone(),
        site: SiteId::known(portal.id),
        site_name: portal.name.to_owned(),
        title: extract_og_title(doc).unwrap_or_else(|| portal.name.to_owned()),
        url_kind,
        query,
        search_url_template: portal.search_template.map(str::to_owned),
        entries,
        categories: vec![NavLink {
            label: portal.name.to_owned(),
            url: Url::parse(portal.base_url).unwrap_or_else(|_| page_url.clone()),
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
    }
}

/// Recursively harvests catalog entries from an embedded JSON state blob (such as Next.js
/// `__NEXT_DATA__`) when static HTML lacks direct series anchor links on CSR JP portals.
#[must_use]
pub(crate) fn extract_jp_catalog_entries_from_json(
    val: &Value,
    page_url: &Url,
    portal_id: &str,
    id_keys: &[&str],
    title_keys: &[&str],
    cover_keys: &[&str],
    build_path: impl Fn(&str) -> String,
) -> Vec<CatalogEntry> {
    struct WalkCtx<'a, F> {
        page_url: &'a Url,
        portal_id: &'a str,
        id_keys: &'a [&'a str],
        title_keys: &'a [&'a str],
        cover_keys: &'a [&'a str],
        build_path: F,
        seen: std::collections::HashSet<String>,
        out: Vec<CatalogEntry>,
    }

    impl<F: Fn(&str) -> String> WalkCtx<'_, F> {
        fn visit(&mut self, node: &Value, depth: usize) {
            if depth > 12 || self.out.len() >= 60 {
                return;
            }
            match node {
                Value::Array(arr) => {
                    for item in arr {
                        self.visit(item, depth + 1);
                        if self.out.len() >= 60 {
                            break;
                        }
                    }
                }
                Value::Object(map) => {
                    let id_opt = json_str(node, self.id_keys)
                        .map(str::to_owned)
                        .or_else(|| json_u64(node, self.id_keys).map(|n| n.to_string()));
                    if let (Some(id), Some(title)) = (id_opt, json_str(node, self.title_keys)) {
                        let path = (self.build_path)(&id);
                        if let Some(target) = abs_url(self.page_url, &path) {
                            let key = target.as_str().trim_end_matches('/').to_owned();
                            if self.seen.insert(key) {
                                let cover = json_str(node, self.cover_keys)
                                    .and_then(|s| abs_url(self.page_url, s));
                                self.out.push(CatalogEntry {
                                    url: target,
                                    title: title.to_owned(),
                                    alt_titles: Vec::new(),
                                    cover,
                                    latest_chapter: None,
                                    status: None,
                                    genres: Vec::new(),
                                    source_id: Some(format!("{}:{id}", self.portal_id)),
                                    chapter_count: None,
                                    updated_at: None,
                                });
                            }
                        }
                    }
                    for child in map.values() {
                        if matches!(child, Value::Object(_) | Value::Array(_)) {
                            self.visit(child, depth + 1);
                            if self.out.len() >= 60 {
                                break;
                            }
                        }
                    }
                }
                _ => {}
            }
        }
    }

    let mut ctx = WalkCtx {
        page_url,
        portal_id,
        id_keys,
        title_keys,
        cover_keys,
        build_path,
        seen: std::collections::HashSet::new(),
        out: Vec::new(),
    };
    ctx.visit(val, 0);
    ctx.out
}

/// Ensures chapter lists are ordered oldest -> newest with deduplicated URLs.
pub(crate) fn finalize_chapter_order(mut chapters: Vec<ChapterRef>) -> Vec<ChapterRef> {
    let mut seen = std::collections::HashSet::new();
    chapters.retain(|c| seen.insert(c.url.as_str().trim_end_matches('/').to_owned()));
    if chapters.len() >= 2
        && let (Some(first), Some(last)) = (
            chapters.first().and_then(|c| c.number),
            chapters.last().and_then(|c| c.number),
        )
        && first > last
    {
        chapters.reverse();
    }
    chapters
}

/// Reads a string field from a JSON object, trying multiple candidate key names.
#[must_use]
pub(crate) fn json_str<'a>(val: &'a Value, keys: &[&str]) -> Option<&'a str> {
    for &key in keys {
        if let Some(s) = val.get(key).and_then(Value::as_str) {
            let trimmed = s.trim();
            if !trimmed.is_empty() {
                return Some(trimmed);
            }
        }
    }
    None
}

/// Reads a `u64` field from a JSON object (supporting integer or numeric string values).
#[must_use]
pub(crate) fn json_u64(val: &Value, keys: &[&str]) -> Option<u64> {
    for &key in keys {
        if let Some(v) = val.get(key) {
            if let Some(n) = v.as_u64() {
                return Some(n);
            }
            if let Some(s) = v.as_str()
                && let Ok(n) = s.trim().parse::<u64>()
            {
                return Some(n);
            }
        }
    }
    None
}

/// Reads a `bool` field from a JSON object.
#[must_use]
pub(crate) fn json_bool(val: &Value, keys: &[&str]) -> Option<bool> {
    for &key in keys {
        if let Some(b) = val.get(key).and_then(Value::as_bool) {
            return Some(b);
        }
    }
    None
}

fn normalized_url_key(url: &Url) -> String {
    url.as_str().trim_end_matches('/').to_owned()
}

/// Extracts `(prev, next)` chapter navigation URLs from HTML `<link rel="prev|next">` or anchor
/// controls whose path satisfies `is_chapter_path`.
#[must_use]
pub(crate) fn extract_prev_next_from_doc(
    doc: &Html,
    page_url: &Url,
    is_chapter_path: impl Fn(&str) -> bool,
) -> (Option<Url>, Option<Url>) {
    let cur_key = normalized_url_key(page_url);
    let mut prev = doc
        .select(&REL_PREV_SEL)
        .filter_map(|el| el.value().attr("href"))
        .find_map(|href| abs_url(page_url, href))
        .filter(|u| normalized_url_key(u) != cur_key && is_chapter_path(u.path()));
    let mut next = doc
        .select(&REL_NEXT_SEL)
        .filter_map(|el| el.value().attr("href"))
        .find_map(|href| abs_url(page_url, href))
        .filter(|u| normalized_url_key(u) != cur_key && is_chapter_path(u.path()));

    if prev.is_some() && next.is_some() {
        return (prev, next);
    }

    for a in doc.select(&LINK_SEL) {
        let Some(href) = a.value().attr("href") else {
            continue;
        };
        let Some(target) = abs_url(page_url, href) else {
            continue;
        };
        if normalized_url_key(&target) == cur_key || !is_chapter_path(target.path()) {
            continue;
        }
        let cls = a.value().attr("class").unwrap_or("").to_ascii_lowercase();
        let id = a.value().attr("id").unwrap_or("").to_ascii_lowercase();
        let rel = a.value().attr("rel").unwrap_or("").to_ascii_lowercase();
        let aria = a.value().attr("aria-label").unwrap_or("");
        let text = clean_text(&a.text().collect::<String>());
        let combined_ascii = format!("{cls} {id} {rel} {}", text.to_ascii_lowercase());

        if prev.is_none()
            && (combined_ascii.contains("prev")
                || aria.contains("前")
                || text.contains("前の話")
                || text.contains("前の巻")
                || text.contains("前へ"))
        {
            prev = Some(target);
        } else if next.is_none()
            && (combined_ascii.contains("next")
                || aria.contains("次")
                || text.contains("次の話")
                || text.contains("次の巻")
                || text.contains("次へ"))
        {
            next = Some(target);
        }

        if prev.is_some() && next.is_some() {
            break;
        }
    }

    (prev, next)
}

/// Extracts `(prev, next)` chapter URLs from common JSON field names.
#[must_use]
pub(crate) fn extract_prev_next_from_json(
    val: &Value,
    page_url: &Url,
) -> (Option<Url>, Option<Url>) {
    let cur_key = normalized_url_key(page_url);
    let prev = json_str(
        val,
        &[
            "prevUrl",
            "prev_url",
            "prevEpisodeUrl",
            "prev_episode_url",
            "prevVolumeUrl",
            "prevChapterUrl",
            "prev",
        ],
    )
    .and_then(|u| abs_url(page_url, u))
    .filter(|u| normalized_url_key(u) != cur_key);
    let next = json_str(
        val,
        &[
            "nextUrl",
            "next_url",
            "nextEpisodeUrl",
            "next_episode_url",
            "nextVolumeUrl",
            "nextChapterUrl",
            "next",
        ],
    )
    .and_then(|u| abs_url(page_url, u))
    .filter(|u| normalized_url_key(u) != cur_key);
    (prev, next)
}

/// Finds `(prev, next)` chapter URLs adjacent to `current_url` inside an ordered chapter list.
#[must_use]
pub(crate) fn find_prev_next_in_chapters(
    chapters: &[ChapterRef],
    current_url: &Url,
) -> (Option<Url>, Option<Url>) {
    let cur_key = normalized_url_key(current_url);
    let Some(idx) = chapters
        .iter()
        .position(|c| normalized_url_key(&c.url) == cur_key)
    else {
        return (None, None);
    };
    let prev = idx
        .checked_sub(1)
        .and_then(|i| chapters.get(i))
        .map(|c| c.url.clone());
    let next = chapters.get(idx + 1).map(|c| c.url.clone());
    (prev, next)
}

/// Returns the matching [`ChapterRef`] from `manga.chapters` when resolving a direct chapter URL,
/// falling back to `fallback` if not listed.
#[must_use]
pub(crate) fn find_matching_chapter_ref(
    chapters: &[ChapterRef],
    chapter_url: &Url,
    fallback: ChapterRef,
) -> ChapterRef {
    let cur_key = normalized_url_key(chapter_url);
    chapters
        .iter()
        .find(|c| normalized_url_key(&c.url) == cur_key)
        .cloned()
        .unwrap_or(fallback)
}
