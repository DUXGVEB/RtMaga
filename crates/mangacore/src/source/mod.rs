//! Domain-agnostic source trait and universal extraction entry points.

pub mod generic;

use async_trait::async_trait;
use url::Url;

use crate::diagnostics::ExtractionStrategyKind;
use crate::error::ScrapeError;
use crate::http::HttpClient;
use crate::model::{CatalogPage, Chapter, Resolved};

/// Returns the rotating-mirror family key for `host` if recognized.
#[must_use]
pub fn mirror_family_key(host: &str) -> Option<&'static str> {
    if crate::is_truyenqq_host(host) {
        Some("family:truyenqq")
    } else {
        None
    }
}

/// Opaque outcome returned by dedicated adapter URL resolution dispatch.
#[derive(Debug)]
pub struct DedicatedResolveOutcome {
    /// Opaque adapter identifier for diagnostics, traces, and errors.
    pub adapter_id: &'static str,
    /// Resolution result produced by the adapter.
    pub result: Result<Resolved, ScrapeError>,
    /// Extraction confidence level.
    pub confidence: f32,
}

/// Opaque outcome returned by dedicated adapter chapter fetch dispatch.
#[derive(Debug)]
pub struct DedicatedChapterOutcome {
    /// Opaque adapter identifier for diagnostics, traces, and errors.
    pub adapter_id: &'static str,
    /// Chapter fetch result produced by the adapter.
    pub result: Result<Chapter, ScrapeError>,
    /// Extraction confidence level.
    pub confidence: f32,
}

/// Attempts URL resolution through registered dedicated site adapters, if any.
///
/// Returns an opaque [`DedicatedResolveOutcome`] containing `adapter_id` for diagnostics/traces/errors.
#[expect(
    clippy::unused_async,
    reason = "async interface for potential dedicated adapter dispatch"
)]
pub async fn try_resolve_dedicated_adapter(
    http: &HttpClient,
    url: &Url,
) -> Option<DedicatedResolveOutcome> {
    let _ = (http, url);
    None
}

/// Attempts chapter fetching through registered dedicated site adapters, if any.
///
/// Returns an opaque [`DedicatedChapterOutcome`] containing `adapter_id` for diagnostics/traces/errors.
#[expect(
    clippy::unused_async,
    reason = "async interface for potential dedicated adapter dispatch"
)]
pub async fn try_fetch_chapter_dedicated_adapter(
    http: &HttpClient,
    url: &Url,
) -> Option<DedicatedChapterOutcome> {
    let _ = (http, url);
    None
}

/// Attempts catalog browsing through registered dedicated site adapters, if any.
#[expect(
    clippy::unused_async,
    reason = "async interface for potential dedicated adapter dispatch"
)]
pub async fn try_browse_catalog_dedicated_adapter(
    http: &HttpClient,
    base_url: &Url,
    query: Option<&str>,
    page: u32,
) -> Option<Result<CatalogPage, ScrapeError>> {
    let _ = (http, base_url, query, page);
    None
}

/// Authentication requirement profile declared by a source engine.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
#[non_exhaustive]
pub enum AdapterAuthSupport {
    /// Content is generally public without an account.
    #[default]
    PublicOnly,
    /// Public content works anonymously, and browser session cookies unlock member pages.
    OptionalUserSession,
    /// Source normally expects an authenticated user session.
    AccountRequired,
}

/// Versioned metadata describing a source extraction engine.
#[derive(Debug, Clone)]
pub struct AdapterMetadata {
    /// Stable identifier (matches [`Source::id`]).
    pub id: &'static str,
    /// Human-readable display name.
    pub name: &'static str,
    /// Independent semantic version.
    pub version: &'static str,
    /// Supported domain patterns (`["*"]` for the universal adaptive engine).
    pub domains: &'static [&'static str],
    /// Authentication capability declared by the source.
    pub auth_support: AdapterAuthSupport,
    /// Extraction strategies used by this engine.
    pub strategies: &'static [ExtractionStrategyKind],
    /// Transparent diagnostic notes on technical limitations (DRM, JS-only, etc.).
    pub known_limitations: &'static [&'static str],
}

/// Domain-agnostic source contract capable of resolving manga/chapter URLs and fetching images.
#[async_trait]
pub trait Source: Send + Sync + std::fmt::Debug {
    /// Short stable identifier for this source (e.g. `"adaptive"`).
    fn id(&self) -> &'static str;

    /// Returns versioned capabilities and limitation metadata.
    fn metadata(&self) -> AdapterMetadata {
        AdapterMetadata {
            id: self.id(),
            name: self.id(),
            version: "3.0.0",
            domains: &["*"],
            auth_support: AdapterAuthSupport::OptionalUserSession,
            strategies: &[
                ExtractionStrategyKind::StructuredDataAndApi,
                ExtractionStrategyKind::NativeHtml,
                ExtractionStrategyKind::BrowserRendering,
            ],
            known_limitations: &[],
        }
    }

    /// Returns `true` if this source handles `url`.
    fn matches(&self, url: &Url) -> bool;

    /// Resolves either a manga detail page, direct chapter page, or catalog listing.
    ///
    /// # Errors
    ///
    /// Returns a [`ScrapeError`] if fetching or parsing fails.
    async fn resolve(&self, http: &HttpClient, url: &Url) -> Result<Resolved, ScrapeError>;

    /// Fetches ordered page images and prev/next navigation for a chapter URL.
    ///
    /// # Errors
    ///
    /// Returns a [`ScrapeError`] if fetching or parsing fails.
    async fn chapter(&self, http: &HttpClient, url: &Url) -> Result<Chapter, ScrapeError>;
}
