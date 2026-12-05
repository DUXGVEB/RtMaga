//! Domain-agnostic source trait and universal extraction entry points.

pub mod generic;
#[cfg(feature = "headless")]
pub mod headless;

use async_trait::async_trait;
use url::Url;

use crate::diagnostics::ExtractionStrategyKind;
use crate::error::ScrapeError;
use crate::http::HttpClient;
use crate::model::{Chapter, Resolved};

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
