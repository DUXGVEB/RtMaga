//! Domain models shared across adapters, parsers, and the desktop backend.

use std::collections::BTreeMap;
use std::fmt;

use serde::{Deserialize, Serialize};
use url::Url;

use crate::parse::filters::SiteFilterSchema;
use crate::recognize::UrlKind;

/// Identifies which source produced a [`Manga`], [`Chapter`], or [`CatalogPage`].
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(tag = "kind", content = "value", rename_all = "snake_case")]
#[non_exhaustive]
pub enum SiteId {
    /// A registered custom site adapter identifier.
    Known(String),
    /// The generic heuristic parser, tagged with the normalized hostname.
    Generic(String),
}

impl SiteId {
    /// Creates a [`SiteId::Known`] identifier.
    pub fn known(name: impl Into<String>) -> Self {
        Self::Known(name.into())
    }

    /// Creates a [`SiteId::Generic`] identifier for `host`.
    pub fn generic(host: impl Into<String>) -> Self {
        Self::Generic(host.into())
    }

    /// Returns a compact storage representation such as `"<adapter>"` or `"generic:example.com"`.
    pub fn as_storage_key(&self) -> String {
        match self {
            Self::Known(id) => id.clone(),
            Self::Generic(host) => format!("generic:{host}"),
        }
    }
}

impl fmt::Display for SiteId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Known(id) => f.write_str(id),
            Self::Generic(host) => f.write_str(host),
        }
    }
}

/// Indicates whether a chapter can be read freely, unlocks on a wait-for-free schedule,
/// or requires a paid unlock or subscription on the upstream publisher.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
#[non_exhaustive]
pub enum ChapterAccessState {
    /// Freely readable without a timer, ticket, or payment.
    #[default]
    Free,
    /// Temporarily gated behind a wait-for-free countdown or free daily ticket.
    WaitFree,
    /// Locked behind a paywall, coin purchase, rental, or subscription.
    Locked,
}

impl ChapterAccessState {
    /// Returns the canonical snake-case string representation stored in SQLite and JSON.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Free => "free",
            Self::WaitFree => "wait_free",
            Self::Locked => "locked",
        }
    }

    /// Parses a stored or external string into a [`ChapterAccessState`], defaulting to
    /// [`Self::Free`] for unknown or empty values to preserve backward compatibility.
    #[must_use]
    pub fn from_storage_str(raw: &str) -> Self {
        match raw.trim().to_ascii_lowercase().as_str() {
            "wait_free" | "wait-free" | "waitfree" => Self::WaitFree,
            "locked" | "paid" | "paywall" | "vip" => Self::Locked,
            _ => Self::Free,
        }
    }

    /// Returns `true` when this chapter is gated behind a paywall or wait-for-free lock.
    #[must_use]
    pub const fn is_restricted(self) -> bool {
        matches!(self, Self::WaitFree | Self::Locked)
    }
}

impl fmt::Display for ChapterAccessState {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

/// Summary of a manga series, its metadata, and its chapter listing.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Manga {
    /// Canonical URL of the manga detail page.
    pub url: Url,
    /// Source adapter that resolved this manga.
    pub site: SiteId,
    /// Display title of the series.
    pub title: String,
    /// Optional cover image URL.
    pub cover: Option<Url>,
    /// Chapters ordered from oldest (lowest number) to newest (highest number).
    pub chapters: Vec<ChapterRef>,
    /// Stable source-specific identifier (e.g. `"<adapter>:<id>"`).
    #[serde(default)]
    pub source_id: Option<String>,
    /// Canonical manga URL reported by the website or API when different from `url`.
    #[serde(default)]
    pub canonical_url: Option<Url>,
    /// Alternative or localized titles reported by the source.
    #[serde(default)]
    pub alt_titles: Vec<String>,
    /// Original-language title when explicitly provided.
    #[serde(default)]
    pub original_title: Option<String>,
    /// Author names when provided by the source.
    #[serde(default)]
    pub authors: Vec<String>,
    /// Artist names when provided by the source.
    #[serde(default)]
    pub artists: Vec<String>,
    /// Series synopsis or description when provided.
    #[serde(default)]
    pub description: Option<String>,
    /// Genre labels reported by the source.
    #[serde(default)]
    pub genres: Vec<String>,
    /// Additional content/theme tags reported by the source.
    #[serde(default)]
    pub tags: Vec<String>,
    /// Publication status (e.g. `"ongoing"`, `"completed"`, `"hiatus"`).
    #[serde(default)]
    pub status: Option<String>,
    /// Translation status when explicitly reported.
    #[serde(default)]
    pub translation_status: Option<String>,
    /// Primary content/translation language code (e.g. `"vi"`, `"en"`).
    #[serde(default)]
    pub language: Option<String>,
    /// Available translated chapter language codes (especially for multi-language APIs).
    #[serde(default)]
    pub available_languages: Vec<String>,
    /// Total reported chapter count when known.
    #[serde(default)]
    pub chapter_count: Option<u32>,
    /// Content age rating reported by the source (e.g. `"safe"`, `"suggestive"`, `"18+"`).
    #[serde(default)]
    pub age_rating: Option<String>,
    /// Primary scanlation group or publisher/imprint credited for the series when reported.
    #[serde(default)]
    pub scanlation_group: Option<String>,
}

impl Manga {
    /// Constructs a [`Manga`] with core required fields and empty optional metadata.
    #[must_use]
    pub fn minimal(
        url: Url,
        site: SiteId,
        title: String,
        cover: Option<Url>,
        chapters: Vec<ChapterRef>,
    ) -> Self {
        let count = u32::try_from(chapters.len()).ok();
        Self {
            canonical_url: Some(url.clone()),
            url,
            site,
            title,
            cover,
            chapters,
            source_id: None,
            alt_titles: Vec::new(),
            original_title: None,
            authors: Vec::new(),
            artists: Vec::new(),
            description: None,
            genres: Vec::new(),
            tags: Vec::new(),
            status: None,
            translation_status: None,
            language: None,
            available_languages: Vec::new(),
            chapter_count: count,
            age_rating: None,
            scanlation_group: None,
        }
    }
}

/// Lightweight chapter entry listed on a manga detail page.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ChapterRef {
    /// Full URL of the chapter reading page.
    pub url: Url,
    /// Human-readable chapter label (e.g. `"Chapter 45"`).
    pub name: String,
    /// Parsed chapter number when present (supports fractional chapters like `12.5`).
    pub number: Option<f32>,
    /// Optional volume label when provided (e.g. `"3"`).
    #[serde(default)]
    pub volume: Option<String>,
    /// Optional release date or timestamp string as reported by the source.
    #[serde(default)]
    pub published_at: Option<String>,
    /// Optional chapter translation language code (e.g. `"vi"`, `"en"`).
    #[serde(default)]
    pub language: Option<String>,
    /// Optional source-specific chapter identifier (e.g. an upstream chapter UUID or ID).
    #[serde(default)]
    pub source_id: Option<String>,
    /// Whether this chapter is freely readable, wait-for-free, or paywall-locked.
    #[serde(default)]
    pub access_state: ChapterAccessState,
    /// Optional scanlation group or publisher label credited for this chapter.
    #[serde(default)]
    pub scanlation_group: Option<String>,
    /// Optional timestamp or human-readable hint indicating when a `wait_free` chapter unlocks.
    #[serde(default)]
    pub wait_free_at: Option<String>,
}

impl ChapterRef {
    /// Constructs a [`ChapterRef`] with core required fields and `None` for optional metadata.
    #[must_use]
    pub fn simple(url: Url, name: String, number: Option<f32>) -> Self {
        Self {
            url,
            name,
            number,
            volume: None,
            published_at: None,
            language: None,
            source_id: None,
            access_state: ChapterAccessState::Free,
            scanlation_group: None,
            wait_free_at: None,
        }
    }
}

/// Metadata-driven image descrambling instructions attached to a [`PageImage`].
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
#[non_exhaustive]
pub enum DescrambleSpec {
    /// Block-matrix transpose grid used by `GigaViewer` / Hatena web viewers, leaving right and
    /// bottom remainder strips outside `cols * cell_w` / `rows * cell_h` intact.
    GigaViewerGrid {
        /// Number of tile columns in the scrambled grid (typically `4`).
        cols: u32,
        /// Number of tile rows in the scrambled grid (typically `4`).
        rows: u32,
        /// Grid divisor used for block sizing (typically `4`).
        divide_num: u32,
        /// Pixel alignment multiple per block (typically `8` to match JPEG MCUs).
        multiple: u32,
    },
    /// Tile-permutation grid used by `Comici+`, `Magapoke`, `pixiv Comic`, and `MangaZ`.
    ///
    /// `order[dst_idx] = src_idx` maps each row-major destination tile index (`0..cols*rows`) to
    /// its source tile index in the scrambled image. When `tile_width` or `tile_height` is `None`
    /// or `Some(0)`, dimensions default to `image_width / cols` and `image_height / rows`.
    TilePermutation {
        /// Number of tile columns.
        cols: u32,
        /// Number of tile rows.
        rows: u32,
        /// Row-major destination-to-source tile permutation of length `cols * rows`.
        order: Vec<usize>,
        /// Optional explicit tile width in pixels.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        tile_width: Option<u32>,
        /// Optional explicit tile height in pixels.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        tile_height: Option<u32>,
    },
    /// Repeating byte-level XOR mask used by `KadoComi`, `MANGA Plus`, and `Niconico Seiga`.
    XorMask {
        /// Hexadecimal key string (even number of ASCII hex digits, optional `0x` prefix).
        key_hex: String,
    },
}

/// Capture mechanism used to obtain a [`PageImage`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
#[non_exhaustive]
pub enum PageCaptureKind {
    /// Direct image URL fetched over HTTP(S).
    #[default]
    DirectUrl,
    /// Rendered `<canvas>` extracted via WebP `toBlob` in Tier 3 `WebView`.
    CanvasWebp,
    /// Fallback element bitmap screenshot cropped in L9 `WebView` (lower fidelity).
    ElementScreenshot,
}

/// A single image page within a chapter, including fallback mirrors, required `Referer`, optional
/// metadata-driven descrambling instructions, and optional extra HTTP headers.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PageImage {
    /// Primary image URL.
    pub url: Url,
    /// Backup mirror URLs (such as `data-cdn`) tried if `url` fails.
    pub fallbacks: Vec<Url>,
    /// `Referer` header value required by hotlink-protected CDNs.
    pub referer: Url,
    /// Optional metadata-driven tile or XOR descrambling specification.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub descramble: Option<DescrambleSpec>,
    /// Optional extra HTTP request headers required by the image host.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub headers: BTreeMap<String, String>,
    /// Optional verified pixel width from Range header probe or DOM metadata.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub width: Option<u32>,
    /// Optional verified pixel height from Range header probe or DOM metadata.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub height: Option<u32>,
    /// How this page was captured (`direct_url`, `canvas_webp`, or `element_screenshot`).
    #[serde(default)]
    pub capture_kind: PageCaptureKind,
}

impl PageImage {
    /// Constructs a plain [`PageImage`] with no descrambling instructions or extra headers.
    #[must_use]
    pub fn simple(url: Url, fallbacks: Vec<Url>, referer: Url) -> Self {
        Self {
            url,
            fallbacks,
            referer,
            descramble: None,
            headers: BTreeMap::new(),
            width: None,
            height: None,
            capture_kind: PageCaptureKind::DirectUrl,
        }
    }
}

/// Fully resolved reading chapter with ordered page images and neighbor navigation.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Chapter {
    /// Canonical URL of this chapter page.
    pub url: Url,
    /// Human-readable chapter title.
    pub name: String,
    /// Ordered list of manga page images.
    pub images: Vec<PageImage>,
    /// URL of the previous chapter, if available.
    pub prev: Option<Url>,
    /// URL of the next chapter, if available.
    pub next: Option<Url>,
    /// URL of the parent manga detail page, if discovered.
    pub manga_url: Option<Url>,
    /// `true` when extraction fell back to the best partial candidate set because no layer met full pass criteria.
    #[serde(default)]
    pub is_partial: bool,
    /// `true` when page image URLs carry expiring signatures/tokens (disables URL template learning).
    #[serde(default)]
    pub has_signed_urls: bool,
}

/// A single manga entry extracted from a website homepage, catalog, category, or search page.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CatalogEntry {
    /// Normalized URL pointing to this manga's detail page.
    pub url: Url,
    /// Display title of the manga.
    pub title: String,
    /// Alternative titles if exposed in the listing.
    #[serde(default)]
    pub alt_titles: Vec<String>,
    /// Optional cover thumbnail URL.
    pub cover: Option<Url>,
    /// Optional latest chapter label displayed on the card.
    pub latest_chapter: Option<String>,
    /// Optional publication status label.
    pub status: Option<String>,
    /// Optional genre/tag labels shown on the listing card.
    #[serde(default)]
    pub genres: Vec<String>,
    /// Optional source-specific manga ID for duplicate prevention.
    pub source_id: Option<String>,
    /// Optional parsed total/latest chapter count exposed on the listing card.
    #[serde(default)]
    pub chapter_count: Option<u32>,
    /// Optional relative or formatted last-update label exposed on the listing card.
    #[serde(default)]
    pub updated_at: Option<String>,
}

/// Discoverable navigation or category shortcut extracted from a website homepage or catalog.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct NavLink {
    /// Human-readable label (e.g. `"Latest Updates"`, `"Action"`).
    pub label: String,
    /// Absolute URL of the category or listing.
    pub url: Url,
    /// Semantic type of the linked page.
    pub kind: UrlKind,
}

/// Pagination metadata extracted from a catalog or search page.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PaginationInfo {
    /// Current 1-based page number.
    pub current_page: u32,
    /// Total pages if reported by the site or API.
    pub total_pages: Option<u32>,
    /// URL of the previous page, if available.
    pub prev_url: Option<Url>,
    /// URL of the next page, if available.
    pub next_url: Option<Url>,
    /// Optional `{page}` URL template allowing direct jump to any page number.
    #[serde(default)]
    pub page_url_template: Option<String>,
}

/// Resolved website homepage, catalog directory, category listing, or search results page.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CatalogPage {
    /// Canonical or final URL of the listing page.
    pub url: Url,
    /// Source adapter that produced this catalog.
    pub site: SiteId,
    /// Human-readable site or adapter display name.
    pub site_name: String,
    /// Title of this listing (e.g. `"Latest Manga"`, `"Search: dragon"`).
    pub title: String,
    /// Whether this listing came from a homepage, catalog, or search page.
    pub url_kind: UrlKind,
    /// Active search query, if this is a search results page.
    pub query: Option<String>,
    /// Optional URL template with `{query}` placeholder for in-app catalog search.
    pub search_url_template: Option<String>,
    /// Validated manga entries extracted from the page.
    pub entries: Vec<CatalogEntry>,
    /// Navigation/category links available on this site.
    pub categories: Vec<NavLink>,
    /// Pagination links and page indices.
    pub pagination: PaginationInfo,
    /// Site-specific multi-tag and dynamic filter schema discovered for this website.
    #[serde(default)]
    pub filter_schema: SiteFilterSchema,
}

/// Result of resolving an arbitrary user-supplied link.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[non_exhaustive]
pub enum Resolved {
    /// The user submitted a manga detail page URL.
    Manga(Box<Manga>),
    /// The user submitted a direct chapter URL; includes the parent manga and target chapter.
    Chapter {
        /// Parent manga series containing this chapter.
        manga: Box<Manga>,
        /// The chapter referenced by the submitted link.
        at: Box<ChapterRef>,
    },
    /// The user submitted a website homepage, catalog, category, or search results URL.
    Catalog(Box<CatalogPage>),
}

impl Resolved {
    /// Returns a reference to the resolved [`Manga`], if this result represents a manga or chapter.
    pub fn as_manga(&self) -> Option<&Manga> {
        match self {
            Self::Manga(manga) | Self::Chapter { manga, .. } => Some(manga.as_ref()),
            Self::Catalog(_) => None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{ChapterAccessState, ChapterRef, Manga, SiteId};
    use url::Url;

    #[test]
    fn chapter_access_state_defaults_and_serializes_snake_case() {
        assert_eq!(
            ChapterAccessState::default(),
            ChapterAccessState::Free,
            "ChapterAccessState default must be Free"
        );
        assert_eq!(
            serde_json::to_string(&ChapterAccessState::Free).expect("serialize Free"),
            "\"free\"",
            "Free must serialize as snake_case"
        );
        assert_eq!(
            serde_json::to_string(&ChapterAccessState::WaitFree).expect("serialize WaitFree"),
            "\"wait_free\"",
            "WaitFree must serialize as snake_case"
        );
        assert_eq!(
            serde_json::to_string(&ChapterAccessState::Locked).expect("serialize Locked"),
            "\"locked\"",
            "Locked must serialize as snake_case"
        );

        let parsed_wait: ChapterAccessState =
            serde_json::from_str("\"wait_free\"").expect("deserialize wait_free");
        let parsed_locked: ChapterAccessState =
            serde_json::from_str("\"locked\"").expect("deserialize locked");
        assert_eq!(
            parsed_wait,
            ChapterAccessState::WaitFree,
            "wait_free should round-trip"
        );
        assert_eq!(
            parsed_locked,
            ChapterAccessState::Locked,
            "locked should round-trip"
        );
        assert!(
            !ChapterAccessState::Free.is_restricted(),
            "Free should not be restricted"
        );
        assert!(
            ChapterAccessState::WaitFree.is_restricted(),
            "WaitFree should be restricted"
        );
        assert!(
            ChapterAccessState::Locked.is_restricted(),
            "Locked should be restricted"
        );
    }

    #[test]
    fn chapter_access_state_storage_parsing_is_backward_compatible() {
        assert_eq!(
            ChapterAccessState::from_storage_str("free"),
            ChapterAccessState::Free,
            "free maps to Free"
        );
        assert_eq!(
            ChapterAccessState::from_storage_str("WAIT_FREE"),
            ChapterAccessState::WaitFree,
            "WAIT_FREE maps to WaitFree"
        );
        assert_eq!(
            ChapterAccessState::from_storage_str("wait-free"),
            ChapterAccessState::WaitFree,
            "wait-free alias maps to WaitFree"
        );
        assert_eq!(
            ChapterAccessState::from_storage_str("locked"),
            ChapterAccessState::Locked,
            "locked maps to Locked"
        );
        assert_eq!(
            ChapterAccessState::from_storage_str(""),
            ChapterAccessState::Free,
            "empty value falls back to Free"
        );
        assert_eq!(
            ChapterAccessState::from_storage_str("unknown_future_mode"),
            ChapterAccessState::Free,
            "unknown value falls back to Free"
        );
    }

    #[test]
    fn chapter_ref_and_manga_deserialize_with_default_access_and_metadata() {
        let legacy_chapter_json = r#"{
            "url": "https://example.com/ch-1",
            "name": "Chapter 1",
            "number": 1.0
        }"#;
        let chapter: ChapterRef =
            serde_json::from_str(legacy_chapter_json).expect("deserialize legacy ChapterRef");
        assert_eq!(
            chapter.access_state,
            ChapterAccessState::Free,
            "missing access_state must default to Free"
        );
        assert_eq!(
            chapter.scanlation_group, None,
            "missing scanlation_group must default to None"
        );
        assert_eq!(
            chapter.wait_free_at, None,
            "missing wait_free_at must default to None"
        );

        let full_chapter_json = r#"{
            "url": "https://example.com/ch-2",
            "name": "Chapter 2",
            "number": 2.0,
            "access_state": "wait_free",
            "scanlation_group": "Example Scans",
            "wait_free_at": "2026-12-02T00:00:00Z"
        }"#;
        let full_chapter: ChapterRef =
            serde_json::from_str(full_chapter_json).expect("deserialize full ChapterRef");
        assert_eq!(
            full_chapter.access_state,
            ChapterAccessState::WaitFree,
            "wait_free should deserialize on ChapterRef"
        );
        assert_eq!(
            full_chapter.scanlation_group.as_deref(),
            Some("Example Scans"),
            "scanlation_group should deserialize on ChapterRef"
        );
        assert_eq!(
            full_chapter.wait_free_at.as_deref(),
            Some("2026-12-02T00:00:00Z"),
            "wait_free_at should deserialize on ChapterRef"
        );

        let minimal = Manga::minimal(
            Url::parse("https://example.com/series/1").expect("valid test url"),
            SiteId::generic("example.com"),
            "Demo".to_owned(),
            None,
            vec![chapter],
        );
        assert_eq!(
            minimal.age_rating, None,
            "Manga::minimal age_rating must default to None"
        );
        assert_eq!(
            minimal.scanlation_group, None,
            "Manga::minimal scanlation_group must default to None"
        );

        let legacy_manga_json = r#"{
            "url": "https://example.com/series/1",
            "site": { "kind": "generic", "value": "example.com" },
            "title": "Demo",
            "cover": null,
            "chapters": []
        }"#;
        let legacy_manga: Manga =
            serde_json::from_str(legacy_manga_json).expect("deserialize legacy Manga");
        assert_eq!(
            legacy_manga.age_rating, None,
            "missing Manga.age_rating must default to None"
        );
        assert_eq!(
            legacy_manga.scanlation_group, None,
            "missing Manga.scanlation_group must default to None"
        );
    }

    #[test]
    fn page_image_and_descramble_spec_are_backward_compatible() {
        use super::{DescrambleSpec, PageImage};

        let legacy_page_json = r#"{
            "url": "https://cdn.example.com/pages/1.jpg",
            "fallbacks": [],
            "referer": "https://example.com/episode/900001"
        }"#;
        let legacy: PageImage =
            serde_json::from_str(legacy_page_json).expect("legacy PageImage must deserialize");
        assert_eq!(
            legacy.descramble, None,
            "missing descramble field must default to None"
        );
        assert!(
            legacy.headers.is_empty(),
            "missing headers field must default to empty map"
        );

        let mut modern = PageImage::simple(
            Url::parse("https://cdn.example.com/pages/2.jpg").expect("valid synthetic url"),
            Vec::new(),
            Url::parse("https://example.com/episode/900001").expect("valid synthetic referer"),
        );
        modern.descramble = Some(DescrambleSpec::GigaViewerGrid {
            cols: 4,
            rows: 4,
            divide_num: 4,
            multiple: 8,
        });
        modern
            .headers
            .insert("X-Requested-With".to_owned(), "synthetic-client".to_owned());

        let encoded = serde_json::to_string(&modern).expect("modern PageImage serializes");
        let decoded: PageImage =
            serde_json::from_str(&encoded).expect("modern PageImage deserializes");
        assert_eq!(decoded, modern, "modern PageImage must round-trip cleanly");
    }
}
