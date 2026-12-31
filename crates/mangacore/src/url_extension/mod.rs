pub mod classify;
pub mod parsers;

use serde::{Deserialize, Serialize};
use thiserror::Error;
use url::Url;

pub use classify::{
    classify_source_bar_url, discover_index_urls_from_html, github_repo_probe_urls,
    repo_probe_urls, rewrite_code_host_to_raw, sibling_index_probe_urls,
    unwrap_embedded_extension_url,
};
pub use parsers::{deduplicate_extracted_sources, parse_extension_bytes};

pub(crate) fn has_ext_ci(path: &str, allowed: &[&str]) -> bool {
    std::path::Path::new(path)
        .extension()
        .and_then(std::ffi::OsStr::to_str)
        .is_some_and(|ext| allowed.iter().any(|a| ext.eq_ignore_ascii_case(a)))
}

pub const MAX_INDEX_BYTES: usize = 16 * 1024 * 1024;
pub const MAX_DECOMPRESSED_INDEX_BYTES: usize = 32 * 1024 * 1024;
pub const MAX_SINGLE_TEXT_FILE_BYTES: usize = 256 * 1024;
pub const MAX_AMBIGUOUS_PROBE_BYTES: usize = 2 * 1024 * 1024;
pub const MAX_SUB_INDEX_HOPS: usize = 8;
pub const MAX_REPO_PROBE_CANDIDATES: usize = 16;
pub const MAX_EXTRACTED_SOURCES: usize = 2_500;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
#[non_exhaustive]
pub enum UrlRouteDecision {
    DirectContent,
    ExtensionIndexDirect,
    ExtensionRepoPage,
    UnsupportedBinaryPackage,
    RegularSourceSite,
    AmbiguousWeb,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
#[non_exhaustive]
pub enum ExtensionFormatKind {
    ProtoBinaryIndex,
    NestedSourcesJson,
    FlatSourceJson,
    CatalogObjectJson,
    MetaRepoJson,
    SingleTextManifest,
}

impl ExtensionFormatKind {
    #[must_use]
    pub const fn as_storage_str(self) -> &'static str {
        match self {
            Self::ProtoBinaryIndex => "proto_binary_index",
            Self::NestedSourcesJson => "nested_sources_json",
            Self::FlatSourceJson => "flat_source_json",
            Self::CatalogObjectJson => "catalog_object_json",
            Self::MetaRepoJson => "meta_repo_json",
            Self::SingleTextManifest => "single_text_manifest",
        }
    }

    #[must_use]
    pub fn from_storage_str(raw: &str) -> Self {
        match raw.trim() {
            "proto_binary_index" => Self::ProtoBinaryIndex,
            "nested_sources_json" => Self::NestedSourcesJson,
            "flat_source_json" => Self::FlatSourceJson,
            "catalog_object_json" => Self::CatalogObjectJson,
            "meta_repo_json" => Self::MetaRepoJson,
            _ => Self::SingleTextManifest,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ExtractedExtensionSource {
    pub base_url: String,
    pub display_name: String,
    pub host: String,
    pub lang: String,
    pub is_nsfw: bool,
    pub icon_url: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub enum ParsedExtensionPayload {
    Sources {
        repo_name: Option<String>,
        format_kind: ExtensionFormatKind,
        sources: Vec<ExtractedExtensionSource>,
    },
    SubIndexUrls {
        repo_name: Option<String>,
        urls: Vec<String>,
    },
    NoExternalUrlsInIndex {
        repo_name: Option<String>,
        entry_count: usize,
    },
}

#[derive(Debug, Error, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub enum UrlExtensionError {
    #[error("invalid URL: {0}")]
    InvalidUrl(String),
    #[error("direct binary package URLs are not supported; provide a repository index URL instead")]
    UnsupportedBinaryPackage,
    #[error("extension index exceeds maximum allowed size")]
    PayloadTooLarge,
    #[error("failed to decompress extension index: {0}")]
    DecompressionFailed(String),
    #[error("invalid or unsupported extension index: {0}")]
    MalformedIndex(String),
    #[error("index lists {entry_count} packages with no external website URLs")]
    NoExternalUrls { entry_count: usize },
    #[error("no extension index link found at this URL")]
    NoIndexDiscovered,
}

pub fn infer_repo_label_from_url(url: &Url) -> String {
    let host = url.host_str().unwrap_or("extension-index");
    let segments: Vec<&str> = url
        .path_segments()
        .map(|it| it.filter(|s| !s.is_empty()).collect())
        .unwrap_or_default();
    if (host.eq_ignore_ascii_case("github.com")
        || host.eq_ignore_ascii_case("gitlab.com")
        || host.eq_ignore_ascii_case("raw.githubusercontent.com"))
        && segments.len() >= 2
    {
        return format!("{}/{}", segments[0], segments[1]);
    }
    if let Some(first) = segments.first()
        && !first.contains('.')
    {
        return format!("{host}/{first}");
    }
    host.to_owned()
}
