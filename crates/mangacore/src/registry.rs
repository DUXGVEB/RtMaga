//! Unified domain-agnostic [`Registry`] delegating all resolution, chapter extraction,
//! streaming canvas fallback, and interactive auth flows to [`AdaptiveSourceEngine`].

use std::sync::Arc;

use url::Url;

use crate::adaptive::AdaptiveSourceEngine;
use crate::diagnostics::SourceDiagnosticReport;
use crate::error::ScrapeError;
use crate::http::{CancellationToken, HttpClient, RequestPriority};
use crate::model::{Chapter, Resolved};
use crate::profile::{InMemoryProfileStore, ProfileStore};
use crate::recognize::RecognitionDiagnostic;
use crate::tier3::{
    InteractiveSessionMode, NoopTier3Backend, NullPageSink, Tier3BrowserBackend, Tier3PageSink,
};

/// Complete output from [`Registry::resolve_with_diagnostics_full`], optionally carrying an
/// already-parsed [`Chapter`] when a direct chapter URL was resolved to avoid double fetching.
#[derive(Debug, Clone)]
pub struct ResolveFullOutput {
    /// Resolved manga, chapter pointer, or catalog page.
    pub resolved: Resolved,
    /// Structured recognition & extraction diagnostic report.
    pub diagnostic: RecognitionDiagnostic,
    /// Pre-parsed chapter payload extracted during resolution, if available.
    pub parsed_chapter: Option<Chapter>,
}

/// Controls whether the engine may launch Tier 3 ephemeral browser fallback when static Tiers 0–2 fail.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
#[non_exhaustive]
pub enum HeadlessPolicy {
    /// Fall back to Tier 3 ephemeral Android `WebView` on JS/Canvas pages.
    #[default]
    Enabled,
    /// Pure Rust HTTP only (Tiers 0–2); used for background update checks.
    Disabled,
}

/// Central facade coordinating the domain-agnostic [`AdaptiveSourceEngine`].
#[derive(Debug, Clone)]
pub struct Registry {
    engine: AdaptiveSourceEngine,
}

impl Registry {
    /// Creates a [`Registry`] with a default [`HttpClient`], in-memory [`ProfileStore`], and
    /// default platform Tier 3 backend.
    ///
    /// # Errors
    ///
    /// Returns [`ScrapeError::Network`] if the underlying [`HttpClient`] fails to initialize.
    pub fn new() -> Result<Self, ScrapeError> {
        let http = HttpClient::new()?;
        Ok(Self::with_http(http))
    }

    /// Creates a [`Registry`] using `http` with an in-memory [`ProfileStore`] and default
    /// platform Tier 3 backend.
    #[must_use]
    pub fn with_http(http: HttpClient) -> Self {
        let profiles: Arc<dyn ProfileStore> = Arc::new(InMemoryProfileStore::new());
        let tier3 = default_tier3_backend();
        Self::with_adaptive(http, profiles, tier3)
    }

    /// Creates a [`Registry`] backed by custom [`ProfileStore`] (e.g. SQLite) and
    /// [`Tier3BrowserBackend`] (e.g. PC CDP or Android Offscreen `WebView`).
    #[must_use]
    pub fn with_adaptive(
        http: HttpClient,
        profiles: Arc<dyn ProfileStore>,
        tier3: Arc<dyn Tier3BrowserBackend>,
    ) -> Self {
        Self {
            engine: AdaptiveSourceEngine::new(http, profiles, tier3),
        }
    }

    /// Returns a reference to the shared [`HttpClient`].
    #[must_use]
    pub fn http(&self) -> &HttpClient {
        self.engine.http()
    }

    /// Returns a reference to the active [`ProfileStore`].
    #[must_use]
    pub fn profiles(&self) -> &Arc<dyn ProfileStore> {
        self.engine.profiles()
    }

    /// Resolves any user-pasted homepage, catalog, search, series, or chapter link and returns
    /// both the [`Resolved`] entity and a structured [`RecognitionDiagnostic`].
    ///
    /// # Errors
    ///
    /// Returns `Box<(ScrapeError, RecognitionDiagnostic)>` detailing the failed stage and evidence.
    pub async fn resolve_with_diagnostics(
        &self,
        raw_url: &str,
        headless_policy: HeadlessPolicy,
    ) -> Result<(Resolved, RecognitionDiagnostic), Box<(ScrapeError, RecognitionDiagnostic)>> {
        self.resolve_with_diagnostics_full(raw_url, headless_policy, RequestPriority::Foreground)
            .await
            .map(|out| (out.resolved, out.diagnostic))
    }

    /// Resolves any link with explicit [`RequestPriority`], returning any pre-parsed [`Chapter`].
    ///
    /// # Errors
    ///
    /// Returns `Box<(ScrapeError, RecognitionDiagnostic)>` on failure.
    pub async fn resolve_with_diagnostics_full(
        &self,
        raw_url: &str,
        headless_policy: HeadlessPolicy,
        priority: RequestPriority,
    ) -> Result<ResolveFullOutput, Box<(ScrapeError, RecognitionDiagnostic)>> {
        self.resolve_with_diagnostics_full_and_cancel(raw_url, headless_policy, priority, None)
            .await
    }

    /// Resolves any link with explicit [`RequestPriority`] and cooperative [`CancellationToken`],
    /// returning any pre-parsed [`Chapter`].
    ///
    /// # Errors
    ///
    /// Returns `Box<(ScrapeError, RecognitionDiagnostic)>` on failure or cancellation.
    pub async fn resolve_with_diagnostics_full_and_cancel(
        &self,
        raw_url: &str,
        headless_policy: HeadlessPolicy,
        priority: RequestPriority,
        cancel: Option<CancellationToken>,
    ) -> Result<ResolveFullOutput, Box<(ScrapeError, RecognitionDiagnostic)>> {
        Box::pin(self.engine.resolve_with_diagnostics_full_and_cancel(
            raw_url,
            headless_policy,
            priority,
            cancel,
        ))
        .await
    }

    /// Resolves any link with cooperative cancellation and a [`Tier3PageSink`] so direct chapter
    /// links resolved via Tier 3 `<canvas>` extraction persist streamed pages to local cache.
    ///
    /// # Errors
    ///
    /// Returns `Box<(ScrapeError, RecognitionDiagnostic)>` on failure or cancellation.
    pub async fn resolve_with_diagnostics_full_cancel_and_sink(
        &self,
        raw_url: &str,
        headless_policy: HeadlessPolicy,
        priority: RequestPriority,
        cancel: Option<CancellationToken>,
        page_sink: Arc<dyn Tier3PageSink>,
    ) -> Result<ResolveFullOutput, Box<(ScrapeError, RecognitionDiagnostic)>> {
        Box::pin(self.engine.resolve_with_diagnostics_full_cancel_and_sink(
            raw_url,
            headless_policy,
            priority,
            cancel,
            page_sink,
        ))
        .await
    }

    /// Resolves any user-pasted series, chapter, or catalog link.
    ///
    /// # Errors
    ///
    /// Returns [`ScrapeError`] on validation, transport, access, or extraction failure.
    pub async fn resolve(
        &self,
        raw_url: &str,
        headless_policy: HeadlessPolicy,
    ) -> Result<Resolved, ScrapeError> {
        self.resolve_with_priority(raw_url, headless_policy, RequestPriority::Foreground)
            .await
    }

    /// Resolves a link at an explicit [`RequestPriority`] (e.g. `Background` for update checks).
    ///
    /// # Errors
    ///
    /// Returns [`ScrapeError`] on validation, transport, access, or extraction failure.
    pub async fn resolve_with_priority(
        &self,
        raw_url: &str,
        headless_policy: HeadlessPolicy,
        priority: RequestPriority,
    ) -> Result<Resolved, ScrapeError> {
        self.resolve_with_diagnostics_full(raw_url, headless_policy, priority)
            .await
            .map(|out| out.resolved)
            .map_err(|boxed| boxed.0)
    }

    /// Fetches ordered images and neighbor navigation for a chapter URL with diagnostics.
    ///
    /// # Errors
    ///
    /// Returns `Box<(ScrapeError, SourceDiagnosticReport)>` on failure.
    pub async fn chapter_with_diagnostics(
        &self,
        url: &Url,
        headless_policy: HeadlessPolicy,
    ) -> Result<(Chapter, SourceDiagnosticReport), Box<(ScrapeError, SourceDiagnosticReport)>> {
        self.chapter_with_diagnostics_and_priority(
            url,
            headless_policy,
            RequestPriority::Foreground,
        )
        .await
    }

    /// Fetches ordered images and neighbor navigation for a chapter URL at explicit priority.
    ///
    /// # Errors
    ///
    /// Returns `Box<(ScrapeError, SourceDiagnosticReport)>` on failure.
    pub async fn chapter_with_diagnostics_and_priority(
        &self,
        url: &Url,
        headless_policy: HeadlessPolicy,
        priority: RequestPriority,
    ) -> Result<(Chapter, SourceDiagnosticReport), Box<(ScrapeError, SourceDiagnosticReport)>> {
        self.chapter_with_diagnostics_and_cancel(url, headless_policy, priority, None)
            .await
    }

    /// Fetches chapter images with priority and cooperative cancellation.
    ///
    /// # Errors
    ///
    /// Returns `Box<(ScrapeError, SourceDiagnosticReport)>` on failure or cancellation.
    pub async fn chapter_with_diagnostics_and_cancel(
        &self,
        url: &Url,
        headless_policy: HeadlessPolicy,
        priority: RequestPriority,
        cancel: Option<CancellationToken>,
    ) -> Result<(Chapter, SourceDiagnosticReport), Box<(ScrapeError, SourceDiagnosticReport)>> {
        Box::pin(self.engine.chapter_with_diagnostics_and_stream(
            url,
            headless_policy,
            priority,
            cancel,
            Arc::new(NullPageSink),
        ))
        .await
    }

    /// Fetches chapter images while progressively streaming Tier 3 Canvas WebP pages to `page_sink`.
    ///
    /// # Errors
    ///
    /// Returns `Box<(ScrapeError, SourceDiagnosticReport)>` on failure or cancellation.
    pub async fn chapter_with_stream(
        &self,
        url: &Url,
        headless_policy: HeadlessPolicy,
        priority: RequestPriority,
        cancel: Option<CancellationToken>,
        page_sink: Arc<dyn Tier3PageSink>,
    ) -> Result<(Chapter, SourceDiagnosticReport), Box<(ScrapeError, SourceDiagnosticReport)>> {
        Box::pin(self.engine.chapter_with_diagnostics_and_stream(
            url,
            headless_policy,
            priority,
            cancel,
            page_sink,
        ))
        .await
    }

    /// Fetches ordered images and neighbor navigation for a specific chapter URL.
    ///
    /// # Errors
    ///
    /// Returns [`ScrapeError`] if all enabled tiers fail.
    pub async fn chapter(
        &self,
        url: &Url,
        headless_policy: HeadlessPolicy,
    ) -> Result<Chapter, ScrapeError> {
        self.chapter_with_diagnostics(url, headless_policy)
            .await
            .map(|(ch, _)| ch)
            .map_err(|boxed| boxed.0)
    }

    /// Opens a visible browser window so the user can manually complete a bot-verification check.
    ///
    /// # Errors
    ///
    /// Returns [`ScrapeError::Headless`] if the browser runtime is unavailable or fails.
    pub async fn open_manual_verification(&self, url: &Url) -> Result<(), ScrapeError> {
        self.engine
            .open_interactive(url, InteractiveSessionMode::ManualVerification)
            .await
    }

    /// Opens an interactive visible browser window so the user can sign in with an ordinary account.
    ///
    /// # Errors
    ///
    /// Returns [`ScrapeError::Headless`] if the browser runtime is unavailable or login times out.
    pub async fn open_user_login_session(&self, url: &Url) -> Result<(), ScrapeError> {
        self.engine
            .open_interactive(url, InteractiveSessionMode::UserAuthentication)
            .await
    }

    /// Gracefully shuts down any pooled Tier 3 browser process on app exit.
    pub async fn shutdown_tier3(&self) {
        self.engine.shutdown_tier3().await;
    }
}

/// Returns the default Tier 3 browser backend (no-op; Android injects `AndroidWebViewBackend`).
#[must_use]
pub fn default_tier3_backend() -> Arc<dyn Tier3BrowserBackend> {
    Arc::new(NoopTier3Backend)
}
