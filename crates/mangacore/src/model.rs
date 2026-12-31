use std::collections::BTreeMap;
use std::fmt;

use serde::{Deserialize, Serialize};
use url::Url;

use crate::parse::filters::SiteFilterSchema;
use crate::recognize::UrlKind;

#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(tag = "kind", content = "value", rename_all = "snake_case")]
#[non_exhaustive]
pub enum SiteId {
    Known(String),
    Generic(String),
}

impl SiteId {
    pub fn known(name: impl Into<String>) -> Self {
        Self::Known(name.into())
    }

    pub fn generic(host: impl Into<String>) -> Self {
        Self::Generic(host.into())
    }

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

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
#[non_exhaustive]
pub enum ChapterAccessState {
    #[default]
    Free,
    WaitFree,
    Locked,
}

impl ChapterAccessState {
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Free => "free",
            Self::WaitFree => "wait_free",
            Self::Locked => "locked",
        }
    }

    #[must_use]
    pub fn from_storage_str(raw: &str) -> Self {
        match raw.trim().to_ascii_lowercase().as_str() {
            "wait_free" | "wait-free" | "waitfree" => Self::WaitFree,
            "locked" | "paid" | "paywall" | "vip" => Self::Locked,
            _ => Self::Free,
        }
    }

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

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Manga {
    pub url: Url,
    pub site: SiteId,
    pub title: String,
    pub cover: Option<Url>,
    pub chapters: Vec<ChapterRef>,
    #[serde(default)]
    pub source_id: Option<String>,
    #[serde(default)]
    pub canonical_url: Option<Url>,
    #[serde(default)]
    pub alt_titles: Vec<String>,
    #[serde(default)]
    pub original_title: Option<String>,
    #[serde(default)]
    pub authors: Vec<String>,
    #[serde(default)]
    pub artists: Vec<String>,
    #[serde(default)]
    pub description: Option<String>,
    #[serde(default)]
    pub genres: Vec<String>,
    #[serde(default)]
    pub tags: Vec<String>,
    #[serde(default)]
    pub status: Option<String>,
    #[serde(default)]
    pub translation_status: Option<String>,
    #[serde(default)]
    pub language: Option<String>,
    #[serde(default)]
    pub available_languages: Vec<String>,
    #[serde(default)]
    pub chapter_count: Option<u32>,
    #[serde(default)]
    pub age_rating: Option<String>,
    #[serde(default)]
    pub scanlation_group: Option<String>,
}

impl Manga {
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

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ChapterRef {
    pub url: Url,
    pub name: String,
    pub number: Option<f32>,
    #[serde(default)]
    pub volume: Option<String>,
    #[serde(default)]
    pub published_at: Option<String>,
    #[serde(default)]
    pub language: Option<String>,
    #[serde(default)]
    pub source_id: Option<String>,
    #[serde(default)]
    pub access_state: ChapterAccessState,
    #[serde(default)]
    pub scanlation_group: Option<String>,
    #[serde(default)]
    pub wait_free_at: Option<String>,
}

impl ChapterRef {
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

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
#[non_exhaustive]
pub enum PageCaptureKind {
    #[default]
    DirectUrl,
    CanvasWebp,
    ElementScreenshot,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PageImage {
    pub url: Url,
    pub fallbacks: Vec<Url>,
    pub referer: Url,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub headers: BTreeMap<String, String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub width: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub height: Option<u32>,
    #[serde(default)]
    pub capture_kind: PageCaptureKind,
}

impl PageImage {
    #[must_use]
    pub fn simple(url: Url, fallbacks: Vec<Url>, referer: Url) -> Self {
        Self {
            url,
            fallbacks,
            referer,
            headers: BTreeMap::new(),
            width: None,
            height: None,
            capture_kind: PageCaptureKind::DirectUrl,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Chapter {
    pub url: Url,
    pub name: String,
    pub images: Vec<PageImage>,
    pub prev: Option<Url>,
    pub next: Option<Url>,
    pub manga_url: Option<Url>,
    #[serde(default)]
    pub is_partial: bool,
    #[serde(default)]
    pub has_signed_urls: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CatalogEntry {
    pub url: Url,
    pub title: String,
    #[serde(default)]
    pub alt_titles: Vec<String>,
    pub cover: Option<Url>,
    pub latest_chapter: Option<String>,
    pub status: Option<String>,
    #[serde(default)]
    pub genres: Vec<String>,
    pub source_id: Option<String>,
    #[serde(default)]
    pub chapter_count: Option<u32>,
    #[serde(default)]
    pub updated_at: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct NavLink {
    pub label: String,
    pub url: Url,
    pub kind: UrlKind,
}

#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PaginationInfo {
    pub current_page: u32,
    pub total_pages: Option<u32>,
    pub prev_url: Option<Url>,
    pub next_url: Option<Url>,
    #[serde(default)]
    pub page_url_template: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CatalogPage {
    pub url: Url,
    pub site: SiteId,
    pub site_name: String,
    pub title: String,
    pub url_kind: UrlKind,
    pub query: Option<String>,
    pub search_url_template: Option<String>,
    pub entries: Vec<CatalogEntry>,
    pub categories: Vec<NavLink>,
    pub pagination: PaginationInfo,
    #[serde(default)]
    pub filter_schema: SiteFilterSchema,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[non_exhaustive]
pub enum Resolved {
    Manga(Box<Manga>),
    Chapter {
        manga: Box<Manga>,
        at: Box<ChapterRef>,
    },
    Catalog(Box<CatalogPage>),
}

impl Resolved {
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
    fn page_image_ignores_legacy_unknown_fields_and_round_trips_headers() {
        use super::PageImage;

        let legacy_page_json = r#"{
            "url": "https://cdn.example.com/pages/1.jpg",
            "fallbacks": [],
            "referer": "https://example.com/episode/900001",
            "descramble": { "kind": "xor_mask", "key_hex": "0011" }
        }"#;
        let legacy: PageImage =
            serde_json::from_str(legacy_page_json).expect("legacy PageImage must deserialize");
        assert!(
            legacy.headers.is_empty(),
            "missing headers field must default to empty map"
        );

        let mut modern = PageImage::simple(
            Url::parse("https://cdn.example.com/pages/2.jpg").expect("valid synthetic url"),
            Vec::new(),
            Url::parse("https://example.com/episode/900001").expect("valid synthetic referer"),
        );
        modern
            .headers
            .insert("X-Requested-With".to_owned(), "synthetic-client".to_owned());

        let encoded = serde_json::to_string(&modern).expect("modern PageImage serializes");
        let decoded: PageImage =
            serde_json::from_str(&encoded).expect("modern PageImage deserializes");
        assert_eq!(decoded, modern, "modern PageImage must round-trip cleanly");
    }
}
