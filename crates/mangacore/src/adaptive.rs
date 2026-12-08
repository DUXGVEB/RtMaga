//! Domain-agnostic Adaptive Source Engine implementing the tiered early-exit cascade:
//! - **Tier 0:** Profile & API fast-path (`host` or `dom_skeleton_hash` mirror inheritance)
//! - **Tier 1:** Single static HTML pass (JSON-LD, `__NEXT_DATA__`, embedded JSON, `<form>` search)
//! - **Tier 2:** Structural DOM scoring (image clusters, hyphen-safe chapters, inferred prev/next)
//! - **Tier 3:** Ephemeral browser fallback (PC CDP / Android Offscreen `WebView`) for JS/SPA XHR
//!   learning and sliding-window streaming Canvas WebP extraction.

use std::collections::BTreeMap;
use std::sync::Arc;
use std::time::{Duration, Instant};

use regex::Regex;
use scraper::Html;
use serde_json::Value;
use sha2::{Digest, Sha256};
use tracing::{debug, info, warn};
use url::Url;

use crate::cms::fetch_madara_chapters_ajax;
use crate::detect::{
    AccessGateKind, PageAnalysis, PageInspectInput, SessionPresence, analyze_html_page,
};
use crate::diagnostics::{
    BrowserFallbackAvailability, ExtractionStrategyKind, SourceDiagnosticReport, SourceErrorCode,
    StrategyAttemptTrace, redact_url_for_diagnostics,
};
use crate::error::{ClassifiedFailureDetail, ScrapeError};
use crate::extract::{
    HtmlMinimumPolicy, discover_images_in_json, extract_chapter_html_adaptive,
    extract_chapter_with_cached_selector, extract_chapters_from_json_value,
    extract_structured_chapter, extract_structured_manga, is_unsupported_api_payload,
};
use crate::http::{CancellationToken, FetchedPage, HttpClient, RequestPriority};
use crate::model::{Chapter, ChapterRef, Manga, PageImage, Resolved, SiteId};
use crate::parse::chapters::{
    derive_chapter_link_selector, extract_chapter_number, extract_chapters_with_selector,
    format_chapter_num,
};
use crate::parse::classify::{PageKind, classify_page};
use crate::parse::dom::{abs_url, clean_text, effective_base_url};
use crate::parse::meta::{
    extract_cover, extract_creators, extract_description, extract_status, extract_tags_and_genres,
    extract_title,
};
use crate::parse::nav::{extract_manga_url_from_chapter, extract_prev_next};
use crate::profile::{
    ApiEndpointTemplate, LearnedApiTemplates, ProfileStore, ProfileStrategy, SiteProfile,
    SkeletonRole, compute_dom_skeleton_hash, current_profile_ts, filter_profile_headers_for_image,
    normalize_host_key, sanitize_safe_headers,
};
use crate::recognize::{
    PreFetchClassification, RecognitionDiagnostic, RecognitionStatus, UrlKind,
    classify_normalized_url, classify_url_pre_fetch, diagnostic_from_error, now_unix_secs,
};
use crate::registry::{HeadlessPolicy, ResolveFullOutput};
use crate::source::generic::{GenericSource, discover_search_template};
use crate::tier3::{
    CapturedXhrJson, InteractiveSessionMode, NullPageSink, TIER3_HARD_TIMEOUT, Tier3BrowserBackend,
    Tier3Mode, Tier3Output, Tier3PageSink, Tier3Request,
};

/// Maximum wall-clock HTTP cold-learn budget before stopping extra sub-request probes (<= 5s).
const COLD_LEARN_HTTP_BUDGET: Duration = Duration::from_secs(4);

/// Minimum Tier 1 structured extraction confidence for immediate early exit.
const TIER1_CONFIDENCE_THRESHOLD: f32 = 0.78;

/// Minimum Tier 2 structural scoring confidence for immediate early exit.
const TIER2_CONFIDENCE_THRESHOLD: f32 = 0.65;

/// Deterministic synthetic URL prefix for Tier 3 canvas WebP pages written directly to disk cache.
pub const CANVAS_CACHE_SCHEME_PREFIX: &str = "rtmaga-canvas://";

fn screen_extended_layer_chapter(
    mut ch: Chapter,
    strategy: ExtractionStrategyKind,
    label: &'static str,
    started_at: Instant,
    report: &mut SourceDiagnosticReport,
) -> Option<Chapter> {
    let screened = crate::pipeline_filter::screen_pages_offline(ch.images, &[], 3);
    if screened.outcome != crate::pipeline_filter::LayerPassOutcome::Passed {
        return None;
    }
    ch.has_signed_urls = screened
        .pages
        .iter()
        .any(|p| crate::url_template::has_expiring_signature(&p.url));
    ch.images = screened.pages;
    report.selected_strategy = Some(strategy);
    record_trace(
        report,
        strategy,
        Some(label),
        "succeeded",
        ch.images.len(),
        ch.images.len(),
        started_at,
    );
    Some(ch)
}

async fn try_extended_http_layers_l2_to_l7(
    http: &HttpClient,
    page: &FetchedPage,
    report: &mut SourceDiagnosticReport,
) -> Option<Chapter> {
    let (base, fallback_title, fallback_manga_url) = {
        let doc = Html::parse_document(&page.html);
        let base = effective_base_url(&doc, &page.final_url);
        let title = extract_title(&doc).unwrap_or_else(|| "Chapter".to_owned());
        let manga_url = extract_manga_url_from_chapter(&doc, &page.final_url, &base);
        (base, title, manga_url)
    };

    let t2 = Instant::now();
    if let Ok(Some(ch)) = tokio::time::timeout(
        Duration::from_secs(5),
        crate::extract::variants::probe_l2_variants(http, page),
    )
    .await
        && let Some(hit) = screen_extended_layer_chapter(
            ch,
            ExtractionStrategyKind::NativeHtml,
            "l2_variants",
            t2,
            report,
        )
    {
        return Some(hit);
    }

    let t4 = Instant::now();
    if let Ok(Some(ch)) = tokio::time::timeout(
        Duration::from_secs(8),
        crate::extract::api_probe::probe_l4_external_js(http, &page.html, &page.final_url),
    )
    .await
        && let Some(hit) = screen_extended_layer_chapter(
            ch,
            ExtractionStrategyKind::StructuredDataAndApi,
            "l4_external_js",
            t4,
            report,
        )
    {
        return Some(hit);
    }

    let t5 = Instant::now();
    if let Ok(l5_pages) = tokio::time::timeout(
        Duration::from_secs(5),
        crate::extract::js_deobfuscate::probe_l5_light_js(&page.html, &page.final_url, &base),
    )
    .await
        && let Some(hit) = screen_extended_layer_chapter(
            Chapter {
                url: page.final_url.clone(),
                name: fallback_title,
                images: l5_pages,
                prev: None,
                next: None,
                manga_url: fallback_manga_url,
                is_partial: false,
                has_signed_urls: false,
            },
            ExtractionStrategyKind::StructuredDataAndApi,
            "l5_light_js",
            t5,
            report,
        )
    {
        return Some(hit);
    }

    let t7 = Instant::now();
    if let Ok(Some(ch)) = tokio::time::timeout(
        Duration::from_secs(8),
        crate::extract::sequence_probe::probe_l7_paginated_reader(
            http,
            &page.html,
            &page.final_url,
            Vec::new(),
        ),
    )
    .await
        && let Some(hit) = screen_extended_layer_chapter(
            ch,
            ExtractionStrategyKind::NativeHtml,
            "l7_paginated_reader",
            t7,
            report,
        )
    {
        return Some(hit);
    }

    None
}

/// Builds the deterministic `rtmaga-canvas://<chapter_sha256>/<page_index>` URI shared by
/// [`Tier3PageSink`] disk writers and signed `cache_only` `img://` tokens.
#[must_use]
pub fn canvas_page_cache_uri(chapter_url: &Url, page_index: usize) -> String {
    let digest = Sha256::digest(chapter_url.as_str().as_bytes());
    let mut hex = String::with_capacity(32);
    for b in digest.iter().take(16) {
        use std::fmt::Write as _;
        let _ = write!(&mut hex, "{b:02x}");
    }
    format!("{CANVAS_CACHE_SCHEME_PREFIX}{hex}/{page_index:04}.webp")
}

/// Unified, zero-hardcoding Adaptive Source Engine shared across Windows and Android.
#[derive(Debug, Clone)]
pub struct AdaptiveSourceEngine {
    http: HttpClient,
    profiles: Arc<dyn ProfileStore>,
    tier3: Arc<dyn Tier3BrowserBackend>,
}

impl AdaptiveSourceEngine {
    /// Creates an [`AdaptiveSourceEngine`] wired to `http`, `profiles`, and `tier3`.
    pub fn new(
        http: HttpClient,
        profiles: Arc<dyn ProfileStore>,
        tier3: Arc<dyn Tier3BrowserBackend>,
    ) -> Self {
        Self {
            http,
            profiles,
            tier3,
        }
    }

    /// Returns a reference to the shared [`HttpClient`].
    #[must_use]
    pub fn http(&self) -> &HttpClient {
        &self.http
    }

    /// Returns a reference to the active [`ProfileStore`].
    #[must_use]
    pub fn profiles(&self) -> &Arc<dyn ProfileStore> {
        &self.profiles
    }

    /// Opens an interactive browser session for manual anti-bot verification or account sign-in.
    ///
    /// # Errors
    ///
    /// Returns [`ScrapeError`] if interactive browser runtime is unavailable or fails.
    pub async fn open_interactive(
        &self,
        url: &Url,
        mode: InteractiveSessionMode,
    ) -> Result<(), ScrapeError> {
        self.tier3.open_interactive(url, mode, &self.http).await
    }

    /// Shuts down any persistent Tier 3 browser runtime cleanly (for example on app exit).
    pub async fn shutdown_tier3(&self) {
        self.tier3.shutdown().await;
    }

    /// Resolves any user-submitted manga detail, chapter, or catalog URL through the Tier 0–3
    /// early-exit cascade while persisting learned [`SiteProfile`] metadata.
    ///
    /// # Errors
    ///
    /// Returns `Box<(ScrapeError, RecognitionDiagnostic)>` with structured failure diagnostics.
    pub async fn resolve_with_diagnostics_full(
        &self,
        raw_url: &str,
        headless_policy: HeadlessPolicy,
        priority: RequestPriority,
    ) -> Result<ResolveFullOutput, Box<(ScrapeError, RecognitionDiagnostic)>> {
        Box::pin(self.resolve_with_diagnostics_full_and_cancel(
            raw_url,
            headless_policy,
            priority,
            None,
        ))
        .await
    }

    /// Resolves any user-submitted URL with cooperative cancellation through the Tier 0–3
    /// early-exit cascade while persisting learned [`SiteProfile`] metadata.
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
        Box::pin(self.resolve_with_diagnostics_full_cancel_and_sink(
            raw_url,
            headless_policy,
            priority,
            cancel,
            Arc::new(NullPageSink),
        ))
        .await
    }

    /// Resolves any user-submitted URL with cooperative cancellation and a [`Tier3PageSink`]
    /// so direct chapter links resolved via Tier 3 `<canvas>` extraction persist their streamed
    /// WebP pages straight into local cache.
    ///
    /// # Errors
    ///
    /// Returns `Box<(ScrapeError, RecognitionDiagnostic)>` on failure or cancellation.
    #[expect(
        clippy::too_many_lines,
        reason = "coordinates Tier 0-3 cascade, L2-L7 fallback, mirror inheritance, and self-healing cooldowns"
    )]
    pub async fn resolve_with_diagnostics_full_cancel_and_sink(
        &self,
        raw_url: &str,
        headless_policy: HeadlessPolicy,
        priority: RequestPriority,
        cancel: Option<CancellationToken>,
        page_sink: Arc<dyn Tier3PageSink>,
    ) -> Result<ResolveFullOutput, Box<(ScrapeError, RecognitionDiagnostic)>> {
        let cancel_tok = cancel.unwrap_or_default();
        let pre = match classify_url_pre_fetch(raw_url) {
            Ok(p) => p,
            Err(diag) => {
                let err = ScrapeError::InvalidUrl(diag.detail.clone());
                return Err(Box::new((err, *diag)));
            }
        };

        let url = pre.normalized_url.clone();
        if pre.url_kind == UrlKind::ImageUrl {
            return Err(image_url_rejected(raw_url, &pre));
        }

        let host = normalize_host_key(url.host_str().unwrap_or("unknown"));
        let now = current_profile_ts();
        let scoped_http = self
            .http
            .with_default_priority(priority)
            .with_cancellation(cancel_tok.clone());
        let mut report =
            SourceDiagnosticReport::start(raw_url.trim(), pre.url_kind, Some(host.clone()));
        report.final_url = Some(redact_url_for_diagnostics(url.as_str()));
        report.detection_confidence = 0.72;

        if cancel_tok.is_cancelled() {
            return Err(finalize_resolve_failure(
                ScrapeError::Cancelled,
                raw_url,
                &url,
                &pre,
                "cancelled",
                report,
            ));
        }

        // Tier 0A: Load existing profile & honor active 429 cooldowns before ANY adapter runs.
        let mut profile = self.profiles.get_by_host(&host).await.ok().flatten();
        if let Some(ref p) = profile {
            scoped_http
                .set_host_concurrency_cap(&host, usize::try_from(p.max_in_flight).unwrap_or(4));
            if let Some(wait_secs) = p.remaining_cooldown_secs(now)
                && p.last_http_status == Some(429)
            {
                let err = ScrapeError::RateLimited {
                    url: url.as_str().to_owned(),
                    retry_after_secs: Some(wait_secs),
                };
                return Err(finalize_resolve_failure(
                    err,
                    raw_url,
                    &url,
                    &pre,
                    "tier0_cooldown",
                    report,
                ));
            }
        }

        if let Some(outcome) =
            crate::source::try_resolve_dedicated_adapter(&scoped_http, &url).await
        {
            let t0 = Instant::now();
            match outcome.result {
                Ok(resolved) => {
                    record_trace(
                        &mut report,
                        ExtractionStrategyKind::StructuredDataAndApi,
                        Some(outcome.adapter_id),
                        "succeeded",
                        1,
                        1,
                        t0,
                    );
                    report.selected_strategy = Some(ExtractionStrategyKind::StructuredDataAndApi);
                    report.extraction_confidence = outcome.confidence;
                    let diag = build_success_diagnostic(
                        raw_url,
                        &resolved,
                        &pre,
                        outcome.adapter_id,
                        report,
                    );
                    return Ok(ResolveFullOutput {
                        resolved,
                        diagnostic: diag,
                        parsed_chapter: None,
                    });
                }
                Err(err) => {
                    if let ScrapeError::RateLimited {
                        retry_after_secs, ..
                    } = &err
                    {
                        let _ = self
                            .profiles
                            .record_failure_cooldown(
                                &host,
                                Some(429),
                                *retry_after_secs,
                                false,
                                now,
                            )
                            .await;
                    }
                    report
                        .evidence
                        .push(format!("{}_fallback: {err}", outcome.adapter_id));
                    // On TLS peer reset (e.g. os error 104) fall through to Tier 3 WebView when enabled.
                    if !matches!(
                        err,
                        ScrapeError::TlsFailure { .. } | ScrapeError::Blocked { .. }
                    ) || headless_policy != HeadlessPolicy::Enabled
                        || !self.tier3.is_available()
                    {
                        report.http_status = status_from_scrape_error(&err);
                        return Err(finalize_resolve_failure(
                            err,
                            raw_url,
                            &url,
                            &pre,
                            outcome.adapter_id,
                            report,
                        ));
                    }
                }
            }
        }

        // Tier 0B: Try cached pure-HTTP API template for manga detail when fresh and URL is not
        // clearly a chapter, home, catalog, or search page.
        if let Some(ref p) = profile
            && !p.stale
            && !matches!(
                pre.url_kind,
                UrlKind::ChapterPage
                    | UrlKind::WebsiteHome
                    | UrlKind::CatalogPage
                    | UrlKind::SearchPage
            )
            && let Some(detail_api) = p.api_template.as_ref().and_then(|a| a.detail.as_ref())
        {
            let t0 = Instant::now();
            match execute_detail_api_template(&scoped_http, &url, detail_api, p).await {
                Ok(manga) if !manga.chapters.is_empty() => {
                    self.profiles.touch_used(&host, now).await;
                    record_trace(
                        &mut report,
                        ExtractionStrategyKind::StructuredDataAndApi,
                        Some("tier0_api"),
                        "succeeded",
                        manga.chapters.len(),
                        manga.chapters.len(),
                        t0,
                    );
                    report.selected_strategy = Some(ExtractionStrategyKind::StructuredDataAndApi);
                    report.extraction_confidence = p.confidence.max(0.90);
                    let resolved = Resolved::Manga(Box::new(manga));
                    let diag = build_success_diagnostic(
                        raw_url,
                        &resolved,
                        &pre,
                        "adaptive_tier0_api",
                        report,
                    );
                    return Ok(ResolveFullOutput {
                        resolved,
                        diagnostic: diag,
                        parsed_chapter: None,
                    });
                }
                Ok(_) => {
                    // Do not mark the host profile stale yet: the pasted URL may be a 0-chapter
                    // preview or an unrecognized catalog/ranking path rather than a broken schema.
                    report
                        .evidence
                        .push("tier0_detail_api_empty_fallback".to_owned());
                }
                Err(ScrapeError::RateLimited {
                    retry_after_secs, ..
                }) => {
                    let _ = self
                        .profiles
                        .record_failure_cooldown(&host, Some(429), retry_after_secs, false, now)
                        .await;
                    let err = ScrapeError::RateLimited {
                        url: url.as_str().to_owned(),
                        retry_after_secs,
                    };
                    return Err(finalize_resolve_failure(
                        err,
                        raw_url,
                        &url,
                        &pre,
                        "tier0_api_429",
                        report,
                    ));
                }
                Err(err) => {
                    report
                        .evidence
                        .push(format!("tier0_detail_api_fallback: {err}"));
                }
            }
        }

        // Single pure-Rust HTTP GET reused across Tier 0 mirror inheritance, Tier 0 CSS, Tier 1, and Tier 2.
        let fetch_start = Instant::now();
        let page = match scoped_http.fetch_html(&url).await {
            Ok(p) => p,
            Err(err) => {
                if let ScrapeError::RateLimited {
                    retry_after_secs, ..
                } = &err
                {
                    let _ = self
                        .profiles
                        .record_failure_cooldown(&host, Some(429), *retry_after_secs, false, now)
                        .await;
                }
                report.http_status = status_from_scrape_error(&err);
                report.evidence.push(err.to_string());
                // Auto-escalate TLS peer reset (`os error 104`), anti-bot blocks, or WAF HTTP 403
                // responses to Tier 3 background WebView/browser using the OS TLS stack when enabled.
                if is_tier3_escalatable_http_error(&err)
                    && headless_policy == HeadlessPolicy::Enabled
                    && self.tier3.is_available()
                    && !cancel_tok.is_cancelled()
                {
                    let fallback_analysis = PageAnalysis {
                        page_kind: pre.url_kind,
                        confidence: 0.4,
                        signals: vec![format!("http_fetch_escalated: {err}")],
                        js_shell_detected: true,
                        canvas_or_scramble_detected: false,
                        access_gate: None,
                        non_json_api_payload: false,
                        metadata: crate::detect::PageMetadataHints::default(),
                    };
                    return self
                        .try_tier3_resolve(
                            &scoped_http,
                            raw_url,
                            &url,
                            &url,
                            &host,
                            "",
                            &pre,
                            &fallback_analysis,
                            profile.as_ref(),
                            false,
                            page_sink,
                            cancel_tok,
                            report,
                        )
                        .await;
                }
                return Err(finalize_resolve_failure(
                    err,
                    raw_url,
                    &url,
                    &pre,
                    "http_fetch",
                    report,
                ));
            }
        };
        record_fetched_page_meta(&page, &mut report);

        if is_unsupported_api_payload(page.content_type.as_deref(), &page.html) {
            let err =
                classified_api_format(&page.final_url, page.content_type.as_deref(), page.status);
            return Err(finalize_resolve_failure(
                err,
                raw_url,
                &page.final_url,
                &pre,
                "api_decoding",
                report,
            ));
        }

        let effective_host = normalize_host_key(page.final_url.host_str().unwrap_or(host.as_str()));

        // Parse document and compute deterministic DOM skeleton hash for mirror lookup.
        // Warm hosts execute Tier 0/1/2 inside this single pass; cold hosts defer extraction until
        // after mirror lookup so an inherited SiteProfile can drive Tier 0 immediately.
        let (analysis, skeleton_hash, discovered_search, mut tier0_or_1_or_2) = {
            let doc = Html::parse_document(&page.html);
            let analysis = inspect_fetched_page_doc(&url, &page, &doc, &scoped_http);
            apply_analysis_to_report(&analysis, &mut report);
            let skeleton_hash = compute_dom_skeleton_hash(&doc);
            let base = effective_base_url(&doc, &page.final_url);
            let discovered_search = discover_search_template(&doc, &base);
            let outcome = if analysis.access_gate.is_some()
                || (profile.is_none() && !skeleton_hash.is_empty())
            {
                None
            } else {
                // Attempt Tier 0 cached CSS selectors first if profile is fresh.
                let mut hit = profile.as_ref().and_then(|p| {
                    if p.stale {
                        None
                    } else {
                        try_tier0_cached_resolve(
                            &page,
                            &doc,
                            p,
                            pre.url_kind,
                            &analysis,
                            &mut report,
                            fetch_start,
                        )
                    }
                });
                if hit.is_none()
                    && profile
                        .as_ref()
                        .is_some_and(|p| !p.stale && has_any_detail_selector(p))
                {
                    report
                        .evidence
                        .push("tier0_cached_selector_empty".to_owned());
                }
                if hit.is_none() {
                    hit = run_tier1_and_tier2_resolve(
                        &page,
                        &doc,
                        &analysis,
                        &mut report,
                        fetch_start,
                    );
                }
                hit
            };
            (analysis, skeleton_hash, discovered_search, outcome)
        };

        // Access gates are terminal and NEVER mark profiles stale.
        if let Some(gate) = analysis.access_gate {
            let err =
                access_gate_error(gate, &page.final_url, Some(page.status), &analysis.signals);
            return Err(finalize_resolve_failure(
                err,
                raw_url,
                &page.final_url,
                &pre,
                "access_gate_detection",
                report,
            ));
        }

        // Mirror auto-inheritance (`a.com -> a.net`) BEFORE Tier 0–2 extraction when host was cold.
        let mut inherited_mirror = false;
        if profile.is_none() && !skeleton_hash.is_empty() {
            let role = match analysis.page_kind {
                UrlKind::ChapterPage => SkeletonRole::Chapter,
                UrlKind::WebsiteHome | UrlKind::CatalogPage | UrlKind::SearchPage => {
                    SkeletonRole::Catalog
                }
                _ => SkeletonRole::Detail,
            };
            if let Ok(Some(donor)) = self
                .profiles
                .find_by_skeleton_hash(&skeleton_hash, role)
                .await
                && donor.host != effective_host
            {
                let cloned = donor.clone_for_mirror(&effective_host, now);
                info!(
                    donor = %donor.host,
                    mirror = %effective_host,
                    "inherited SiteProfile across mirror via dom_skeleton_hash"
                );
                let _ = self.profiles.upsert(&cloned).await;
                scoped_http.set_host_concurrency_cap(
                    &effective_host,
                    usize::try_from(cloned.max_in_flight).unwrap_or(4),
                );
                profile = Some(cloned);
                inherited_mirror = true;
            }
        }

        // If a cold mirror inherited a detail API template, execute Tier 0 pure-HTTP API right away.
        if inherited_mirror
            && let Some(ref p) = profile
            && !p.stale
            && !matches!(
                pre.url_kind,
                UrlKind::ChapterPage
                    | UrlKind::WebsiteHome
                    | UrlKind::CatalogPage
                    | UrlKind::SearchPage
            )
            && !matches!(
                analysis.page_kind,
                UrlKind::ChapterPage
                    | UrlKind::WebsiteHome
                    | UrlKind::CatalogPage
                    | UrlKind::SearchPage
            )
            && let Some(detail_api) = p.api_template.as_ref().and_then(|a| a.detail.as_ref())
        {
            let t0 = Instant::now();
            match execute_detail_api_template(&scoped_http, &page.final_url, detail_api, p).await {
                Ok(manga) if !manga.chapters.is_empty() => {
                    self.profiles.touch_used(&effective_host, now).await;
                    record_trace(
                        &mut report,
                        ExtractionStrategyKind::StructuredDataAndApi,
                        Some("tier0_mirror_api"),
                        "succeeded",
                        manga.chapters.len(),
                        manga.chapters.len(),
                        t0,
                    );
                    report.selected_strategy = Some(ExtractionStrategyKind::StructuredDataAndApi);
                    report.extraction_confidence = p.confidence.max(0.90);
                    let resolved = Resolved::Manga(Box::new(manga));
                    let diag = build_success_diagnostic(
                        raw_url,
                        &resolved,
                        &pre,
                        "adaptive_tier0_mirror_api",
                        report,
                    );
                    return Ok(ResolveFullOutput {
                        resolved,
                        diagnostic: diag,
                        parsed_chapter: None,
                    });
                }
                Err(ScrapeError::RateLimited {
                    retry_after_secs, ..
                }) => {
                    let _ = self
                        .profiles
                        .record_failure_cooldown(
                            &effective_host,
                            Some(429),
                            retry_after_secs,
                            false,
                            now,
                        )
                        .await;
                    let err = ScrapeError::RateLimited {
                        url: page.final_url.as_str().to_owned(),
                        retry_after_secs,
                    };
                    return Err(finalize_resolve_failure(
                        err,
                        raw_url,
                        &page.final_url,
                        &pre,
                        "tier0_mirror_api_429",
                        report,
                    ));
                }
                Ok(_) | Err(_) => {}
            }
        }

        // Complete Tier 0 (using any newly inherited mirror profile) -> Tier 1 -> Tier 2 for cold hosts.
        if tier0_or_1_or_2.is_none() && (inherited_mirror || !skeleton_hash.is_empty()) {
            let doc = Html::parse_document(&page.html);
            let mut hit = profile.as_ref().and_then(|p| {
                if p.stale {
                    None
                } else {
                    try_tier0_cached_resolve(
                        &page,
                        &doc,
                        p,
                        pre.url_kind,
                        &analysis,
                        &mut report,
                        fetch_start,
                    )
                }
            });
            if hit.is_none() {
                hit = run_tier1_and_tier2_resolve(&page, &doc, &analysis, &mut report, fetch_start);
            }
            tier0_or_1_or_2 = hit;
        }

        // Handle Tier 0/1/2 static hit.
        if let Some(static_hit) = tier0_or_1_or_2 {
            let (resolved, strategy, parsed_chapter) = finish_sync_resolve(
                &scoped_http,
                static_hit.outcome,
                profile.as_ref(),
                &url,
                &mut report,
            )
            .await;
            persist_learned_resolve_profile(
                &self.profiles,
                profile.as_ref(),
                &effective_host,
                &skeleton_hash,
                &resolved,
                &static_hit.learned,
                discovered_search,
                now,
            )
            .await;
            report.selected_strategy = Some(strategy);
            report.extraction_confidence = static_hit.learned.confidence;
            let diag = build_success_diagnostic(raw_url, &resolved, &pre, "adaptive", report);
            return Ok(ResolveFullOutput {
                resolved,
                diagnostic: diag,
                parsed_chapter,
            });
        }

        // Extended pure-HTTP chapter layers (L2 variants, L4 external JS, L5 light JS, L7 pagination)
        // when the pasted URL is a direct chapter link that missed static Tiers 0–2.
        if !cancel_tok.is_cancelled()
            && (pre.url_kind == UrlKind::ChapterPage || analysis.page_kind == UrlKind::ChapterPage)
            && let Some(mut ch) =
                try_extended_http_layers_l2_to_l7(&scoped_http, &page, &mut report).await
        {
            if let Some(ref p) = profile {
                apply_profile_headers_to_chapter(&mut ch, p);
            }
            let cached_chapter = ch.clone();
            let resolved = resolve_chapter_with_parent(
                &scoped_http,
                ch,
                &effective_host,
                profile.as_ref(),
                &url,
                &mut report,
            )
            .await;
            report.extraction_confidence = 0.84;
            let diag = build_success_diagnostic(
                raw_url,
                &resolved,
                &pre,
                "adaptive_extended_http",
                report,
            );
            return Ok(ResolveFullOutput {
                resolved,
                diagnostic: diag,
                parsed_chapter: Some(cached_chapter),
            });
        }

        // Bounded cold-learn sub-request (<= 1 Madara AJAX probe within 4s budget) for empty WP shells.
        if fetch_start.elapsed() < COLD_LEARN_HTTP_BUDGET
            && (page.html.contains("wp-manga") || page.html.contains("wp-content/themes/madara"))
        {
            let ajax_chaps =
                fetch_madara_chapters_ajax(&scoped_http, &page.final_url, &page.html).await;
            if !ajax_chaps.is_empty() {
                let manga = build_manga_from_ajax(&page, &effective_host, ajax_chaps);
                let resolved = Resolved::Manga(Box::new(manga));
                let learned = LearnedResolveMeta {
                    strategy: ProfileStrategy::Html,
                    confidence: 0.84,
                    chapter_link_selector: None,
                    chapter_image_container: None,
                    lazy_attrs: Vec::new(),
                    api_template: None,
                };
                persist_learned_resolve_profile(
                    &self.profiles,
                    profile.as_ref(),
                    &effective_host,
                    &skeleton_hash,
                    &resolved,
                    &learned,
                    discovered_search,
                    now,
                )
                .await;
                report.selected_strategy = Some(ExtractionStrategyKind::StructuredDataAndApi);
                report.extraction_confidence = 0.84;
                let diag =
                    build_success_diagnostic(raw_url, &resolved, &pre, "adaptive_ajax", report);
                return Ok(ResolveFullOutput {
                    resolved,
                    diagnostic: diag,
                    parsed_chapter: None,
                });
            }
        }

        // Check static NotAComicPage terminal outcome BEFORE marking an otherwise healthy host
        // profile stale (a random non-comic page on the same domain must never invalidate the host).
        if analysis.page_kind == UrlKind::NotAComicPage
            && !analysis.js_shell_detected
            && !analysis.canvas_or_scramble_detected
            && let Some(early_err) = check_static_terminal_outcome(
                &page,
                &analysis,
                headless_policy,
                raw_url,
                &pre,
                report.clone(),
            )
        {
            return Err(early_err);
        }

        // Mark existing profile stale if it previously succeeded on this host and check max-1 re-learn guard.
        // Skip marking stale on catalog/home/search pages or non-2xx responses where detail/chapter
        // selectors are not expected to match.
        let is_catalog_request = matches!(
            pre.url_kind,
            UrlKind::WebsiteHome | UrlKind::CatalogPage | UrlKind::SearchPage
        ) || matches!(
            analysis.page_kind,
            UrlKind::WebsiteHome | UrlKind::CatalogPage | UrlKind::SearchPage
        );
        let mut is_relearn = false;
        if !is_catalog_request
            && page.status < 400
            && let Some(ref p) = profile
        {
            if !p.stale {
                let _ = self
                    .profiles
                    .mark_stale(&effective_host, "tier0_2_resolve_empty", now)
                    .await;
                is_relearn = true;
            } else if !p.can_attempt_relearn(now) {
                let err = ScrapeError::classified(ClassifiedFailureDetail {
                    code: SourceErrorCode::SourceDetectionFailed,
                    url: redact_url_for_diagnostics(page.final_url.as_str()),
                    host: Some(effective_host),
                    status: Some(page.status),
                    stage: "relearn_cooldown".to_owned(),
                    detail: "site profile stale and re-learn limit reached; open in external browser or retry after cooldown".to_owned(),
                    evidence: analysis.signals,
                });
                return Err(finalize_resolve_failure(
                    err,
                    raw_url,
                    &page.final_url,
                    &pre,
                    "relearn_cooldown",
                    report,
                ));
            } else {
                is_relearn = true;
            }
        }

        // Check static terminal outcomes before escalating to Tier 3.
        if let Some(early_err) = check_static_terminal_outcome(
            &page,
            &analysis,
            headless_policy,
            raw_url,
            &pre,
            report.clone(),
        ) {
            if is_relearn {
                let _ = self
                    .profiles
                    .record_failure_cooldown(&effective_host, Some(page.status), None, true, now)
                    .await;
            }
            return Err(early_err);
        }

        if cancel_tok.is_cancelled() {
            return Err(finalize_resolve_failure(
                ScrapeError::Cancelled,
                raw_url,
                &page.final_url,
                &pre,
                "cancelled",
                report,
            ));
        }

        // Tier 3: Ephemeral Browser Fallback (Android Offscreen WebView).
        self.try_tier3_resolve(
            &scoped_http,
            raw_url,
            &url,
            &page.final_url,
            &effective_host,
            &skeleton_hash,
            &pre,
            &analysis,
            profile.as_ref(),
            is_relearn,
            page_sink,
            cancel_tok,
            report,
        )
        .await
    }

    /// Fetches chapter pages and inferred `prev`/`next` navigation through Tiers 0–3, streaming
    /// canvas WebP pages straight to `page_sink` when Tier 3 Canvas extraction triggers.
    ///
    /// # Errors
    ///
    /// Returns `Box<(ScrapeError, SourceDiagnosticReport)>` on failure or cancellation.
    #[expect(
        clippy::too_many_lines,
        reason = "coordinates Tier 0-3 chapter fast-path, mirror inheritance, XHR learning, and streaming canvas"
    )]
    pub async fn chapter_with_diagnostics_and_stream(
        &self,
        url: &Url,
        headless_policy: HeadlessPolicy,
        priority: RequestPriority,
        cancel: Option<CancellationToken>,
        page_sink: Arc<dyn Tier3PageSink>,
    ) -> Result<(Chapter, SourceDiagnosticReport), Box<(ScrapeError, SourceDiagnosticReport)>> {
        let cancel_tok = cancel.unwrap_or_default();
        let scoped_http = self
            .http
            .with_default_priority(priority)
            .with_cancellation(cancel_tok.clone());
        let host = normalize_host_key(url.host_str().unwrap_or("unknown"));
        let now = current_profile_ts();
        let mut report =
            SourceDiagnosticReport::start(url.as_str(), UrlKind::ChapterPage, Some(host.clone()));
        report.final_url = Some(redact_url_for_diagnostics(url.as_str()));
        report.detection_confidence = 0.85;

        let mut profile = self.profiles.get_by_host(&host).await.ok().flatten();
        if let Some(ref p) = profile {
            scoped_http
                .set_host_concurrency_cap(&host, usize::try_from(p.max_in_flight).unwrap_or(4));
            if let Some(wait_secs) = p.remaining_cooldown_secs(now)
                && p.last_http_status == Some(429)
            {
                let err = ScrapeError::RateLimited {
                    url: url.as_str().to_owned(),
                    retry_after_secs: Some(wait_secs),
                };
                report.apply_failure(
                    SourceErrorCode::RateLimited,
                    "tier0_cooldown",
                    BrowserFallbackAvailability::Available,
                );
                return Err(Box::new((err, report)));
            }
        }

        if let Some(outcome) =
            crate::source::try_fetch_chapter_dedicated_adapter(&scoped_http, url).await
        {
            let t0 = Instant::now();
            match outcome.result {
                Ok(ch) => {
                    report.image_candidates_count = ch.images.len();
                    report.validated_images_count = ch.images.len();
                    report.extraction_confidence = outcome.confidence;
                    report.selected_strategy = Some(ExtractionStrategyKind::StructuredDataAndApi);
                    record_trace(
                        &mut report,
                        ExtractionStrategyKind::StructuredDataAndApi,
                        Some(outcome.adapter_id),
                        "succeeded",
                        ch.images.len(),
                        ch.images.len(),
                        t0,
                    );
                    return Ok((ch, report));
                }
                Err(err) => {
                    if let ScrapeError::RateLimited {
                        retry_after_secs, ..
                    } = &err
                    {
                        let _ = self
                            .profiles
                            .record_failure_cooldown(
                                &host,
                                Some(429),
                                *retry_after_secs,
                                false,
                                now,
                            )
                            .await;
                    }
                    if matches!(
                        err,
                        ScrapeError::TlsFailure { .. } | ScrapeError::Blocked { .. }
                    ) && headless_policy == HeadlessPolicy::Enabled
                        && self.tier3.is_available()
                    {
                        report.evidence.push(format!(
                            "{}_chapter_tier3_escalation: {err}",
                            outcome.adapter_id
                        ));
                        return self
                            .try_tier3_chapter(
                                &scoped_http,
                                url,
                                url,
                                &host,
                                "",
                                None,
                                profile.as_ref(),
                                false,
                                Tier3Mode::XhrOrDom,
                                page_sink,
                                cancel_tok,
                                report,
                            )
                            .await;
                    }
                    report.apply_failure(
                        err.error_code(),
                        outcome.adapter_id,
                        BrowserFallbackAvailability::Available,
                    );
                    return Err(Box::new((err, report)));
                }
            }
        }

        // Tier 0A: Cached pure-HTTP API template fast-path (learned from prior XHR capture).
        if let Some(ref p) = profile
            && !p.stale
            && let Some(pages_api) = p
                .api_template
                .as_ref()
                .and_then(|a| a.chapter_pages.as_ref())
        {
            let t0 = Instant::now();
            match execute_chapter_api_template(&scoped_http, url, pages_api, p).await {
                Ok(ch) if !ch.images.is_empty() => {
                    self.profiles.touch_used(&host, now).await;
                    report.image_candidates_count = ch.images.len();
                    report.validated_images_count = ch.images.len();
                    report.extraction_confidence = p.confidence.max(0.92);
                    report.selected_strategy = Some(ExtractionStrategyKind::StructuredDataAndApi);
                    record_trace(
                        &mut report,
                        ExtractionStrategyKind::StructuredDataAndApi,
                        Some("tier0_api"),
                        "succeeded",
                        ch.images.len(),
                        ch.images.len(),
                        t0,
                    );
                    return Ok((ch, report));
                }
                Ok(_) => {
                    let _ = self
                        .profiles
                        .mark_stale(&host, "tier0_chapter_api_empty", now)
                        .await;
                    if let Some(ref mut prof) = profile {
                        prof.stale = true;
                        prof.stale_reason = Some("tier0_chapter_api_empty".to_owned());
                    }
                }
                Err(ScrapeError::RateLimited {
                    retry_after_secs, ..
                }) => {
                    let _ = self
                        .profiles
                        .record_failure_cooldown(&host, Some(429), retry_after_secs, false, now)
                        .await;
                    let err = ScrapeError::RateLimited {
                        url: url.as_str().to_owned(),
                        retry_after_secs,
                    };
                    report.apply_failure(
                        SourceErrorCode::RateLimited,
                        "tier0_api_429",
                        BrowserFallbackAvailability::Available,
                    );
                    return Err(Box::new((err, report)));
                }
                Err(err) => {
                    report
                        .evidence
                        .push(format!("tier0_chapter_api_fallback: {err}"));
                }
            }
        }

        // Tier 0B: Direct Tier 3 Canvas fast-route when profile already confirmed canvas viewer.
        if let Some(ref p) = profile
            && !p.stale
            && p.strategy == ProfileStrategy::Tier3Canvas
            && p.confidence >= 0.85
            && headless_policy == HeadlessPolicy::Enabled
        {
            return self
                .try_tier3_chapter(
                    &scoped_http,
                    url,
                    url,
                    &host,
                    "",
                    None,
                    Some(p),
                    false,
                    Tier3Mode::CanvasStream,
                    page_sink,
                    cancel_tok,
                    report,
                )
                .await;
        }

        // Single pure-Rust HTTP GET reused across Tier 0 mirror inheritance, Tier 0 CSS, Tier 1, and Tier 2.
        let page = match scoped_http.fetch_html(url).await {
            Ok(p) => p,
            Err(err) => {
                if let ScrapeError::RateLimited {
                    retry_after_secs, ..
                } = &err
                {
                    let _ = self
                        .profiles
                        .record_failure_cooldown(&host, Some(429), *retry_after_secs, false, now)
                        .await;
                }
                if is_tier3_escalatable_http_error(&err)
                    && headless_policy == HeadlessPolicy::Enabled
                    && self.tier3.is_available()
                    && !cancel_tok.is_cancelled()
                {
                    report
                        .evidence
                        .push(format!("chapter_http_tier3_escalation: {err}"));
                    return self
                        .try_tier3_chapter(
                            &scoped_http,
                            url,
                            url,
                            &host,
                            "",
                            None,
                            profile.as_ref(),
                            false,
                            Tier3Mode::XhrOrDom,
                            page_sink,
                            cancel_tok,
                            report,
                        )
                        .await;
                }
                report.http_status = status_from_scrape_error(&err);
                report.evidence.push(err.to_string());
                report.apply_failure(
                    err.error_code(),
                    "chapter_http_fetch",
                    BrowserFallbackAvailability::Available,
                );
                return Err(Box::new((err, report)));
            }
        };
        record_fetched_page_meta(&page, &mut report);

        if is_unsupported_api_payload(page.content_type.as_deref(), &page.html) {
            let err =
                classified_api_format(&page.final_url, page.content_type.as_deref(), page.status);
            report.apply_failure(
                err.error_code(),
                "chapter_api_decoding",
                BrowserFallbackAvailability::Available,
            );
            return Err(Box::new((err, report)));
        }

        let effective_host = normalize_host_key(page.final_url.host_str().unwrap_or(host.as_str()));

        // Parse document -> compute skeleton hash. Warm hosts run Tier 0–2 in one pass; cold hosts
        // check mirror inheritance first so an inherited SiteProfile drives Tier 0 immediately.
        let (analysis, skeleton_hash, mut extracted_opt) = {
            let doc = Html::parse_document(&page.html);
            let analysis = inspect_fetched_page_doc(url, &page, &doc, &scoped_http);
            apply_analysis_to_report(&analysis, &mut report);
            let skeleton_hash = compute_dom_skeleton_hash(&doc);

            let hit = if analysis.access_gate.is_some()
                || (profile.is_none() && !skeleton_hash.is_empty())
            {
                None
            } else {
                let mut res = profile.as_ref().and_then(|p| {
                    if p.stale {
                        None
                    } else {
                        try_tier0_cached_chapter(&page, &doc, p, &mut report)
                    }
                });
                if res.is_none() {
                    res = extract_chapter_tier1_and_tier2(&page, &doc, &analysis, &mut report);
                }
                res
            };
            (analysis, skeleton_hash, hit)
        };

        if let Some(gate) = analysis.access_gate {
            let err =
                access_gate_error(gate, &page.final_url, Some(page.status), &analysis.signals);
            report.apply_failure(
                err.error_code(),
                "chapter_access_gate",
                BrowserFallbackAvailability::Available,
            );
            return Err(Box::new((err, report)));
        }

        // Mirror auto-inheritance (`a.com -> a.net`) BEFORE Tier 0–2 replay via chapter skeleton hash.
        let mut inherited_mirror = false;
        if profile.is_none()
            && !skeleton_hash.is_empty()
            && let Ok(Some(donor)) = self
                .profiles
                .find_by_skeleton_hash(&skeleton_hash, SkeletonRole::Chapter)
                .await
            && donor.host != effective_host
        {
            let cloned = donor.clone_for_mirror(&effective_host, now);
            info!(
                donor = %donor.host,
                mirror = %effective_host,
                "inherited chapter SiteProfile across mirror via dom_skeleton_hash"
            );
            let _ = self.profiles.upsert(&cloned).await;
            scoped_http.set_host_concurrency_cap(
                &effective_host,
                usize::try_from(cloned.max_in_flight).unwrap_or(4),
            );
            profile = Some(cloned);
            inherited_mirror = true;
        }

        // If a cold mirror inherited a chapter API template, execute Tier 0 pure-HTTP API immediately.
        if inherited_mirror
            && let Some(ref p) = profile
            && !p.stale
            && let Some(pages_api) = p
                .api_template
                .as_ref()
                .and_then(|a| a.chapter_pages.as_ref())
        {
            let t0 = Instant::now();
            match execute_chapter_api_template(&scoped_http, &page.final_url, pages_api, p).await {
                Ok(ch) if !ch.images.is_empty() => {
                    self.profiles.touch_used(&effective_host, now).await;
                    report.image_candidates_count = ch.images.len();
                    report.validated_images_count = ch.images.len();
                    report.extraction_confidence = p.confidence.max(0.92);
                    report.selected_strategy = Some(ExtractionStrategyKind::StructuredDataAndApi);
                    record_trace(
                        &mut report,
                        ExtractionStrategyKind::StructuredDataAndApi,
                        Some("tier0_mirror_api"),
                        "succeeded",
                        ch.images.len(),
                        ch.images.len(),
                        t0,
                    );
                    return Ok((ch, report));
                }
                Err(ScrapeError::RateLimited {
                    retry_after_secs, ..
                }) => {
                    let _ = self
                        .profiles
                        .record_failure_cooldown(
                            &effective_host,
                            Some(429),
                            retry_after_secs,
                            false,
                            now,
                        )
                        .await;
                    let err = ScrapeError::RateLimited {
                        url: page.final_url.as_str().to_owned(),
                        retry_after_secs,
                    };
                    report.apply_failure(
                        SourceErrorCode::RateLimited,
                        "tier0_mirror_api_429",
                        BrowserFallbackAvailability::Available,
                    );
                    return Err(Box::new((err, report)));
                }
                Ok(_) | Err(_) => {}
            }
        }

        // Complete Tier 0 (using newly inherited mirror profile) -> Tier 1 -> Tier 2 for cold hosts.
        if extracted_opt.is_none() && (inherited_mirror || !skeleton_hash.is_empty()) {
            let doc = Html::parse_document(&page.html);
            let mut res = profile.as_ref().and_then(|p| {
                if p.stale {
                    None
                } else {
                    try_tier0_cached_chapter(&page, &doc, p, &mut report)
                }
            });
            if res.is_none() {
                res = extract_chapter_tier1_and_tier2(&page, &doc, &analysis, &mut report);
            }
            extracted_opt = res;
        }

        if let Some(hit) = extracted_opt {
            let mut ch = hit.chapter;
            if let Some(ref p) = profile {
                apply_profile_headers_to_chapter(&mut ch, p);
            }
            persist_learned_chapter_profile(
                &self.profiles,
                profile.as_ref(),
                &effective_host,
                &skeleton_hash,
                &hit.learned,
                now,
            )
            .await;
            report.selected_strategy = Some(hit.strategy);
            report.extraction_confidence = hit.learned.confidence;
            return Ok((ch, report));
        }

        if extracted_opt.is_none()
            && let Some(mut ch) =
                try_extended_http_layers_l2_to_l7(&scoped_http, &page, &mut report).await
        {
            if let Some(ref p) = profile {
                apply_profile_headers_to_chapter(&mut ch, p);
            }
            return Ok((ch, report));
        }

        // Mark stale & enforce max-1 re-learn guard before launching Tier 3.
        let mut is_relearn = false;
        if let Some(ref p) = profile {
            if !p.stale {
                let _ = self
                    .profiles
                    .mark_stale(&effective_host, "tier0_2_chapter_empty", now)
                    .await;
                is_relearn = true;
            } else if !p.can_attempt_relearn(now) {
                let err = ScrapeError::classified(ClassifiedFailureDetail {
                    code: SourceErrorCode::ChapterContentNotLoaded,
                    url: redact_url_for_diagnostics(page.final_url.as_str()),
                    host: Some(effective_host),
                    status: Some(page.status),
                    stage: "relearn_cooldown".to_owned(),
                    detail: "chapter extraction failed after re-learn attempt; open in external browser or retry after cooldown".to_owned(),
                    evidence: analysis.signals,
                });
                report.apply_failure(
                    SourceErrorCode::ChapterContentNotLoaded,
                    "relearn_cooldown",
                    BrowserFallbackAvailability::Available,
                );
                return Err(Box::new((err, report)));
            } else {
                is_relearn = true;
            }
        }

        let needs_canvas = analysis.canvas_or_scramble_detected
            || report
                .evidence
                .iter()
                .any(|e| e.starts_with("blob_urls_seen="));

        if headless_policy == HeadlessPolicy::Disabled
            || (analysis.page_kind == UrlKind::NotAComicPage
                && !analysis.js_shell_detected
                && !needs_canvas)
        {
            if is_relearn {
                let _ = self
                    .profiles
                    .record_failure_cooldown(&effective_host, Some(page.status), None, true, now)
                    .await;
            }
            let code = if analysis.js_shell_detected || needs_canvas {
                SourceErrorCode::JavascriptRenderRequired
            } else {
                classify_chapter_failure_code(&analysis, &report)
            };
            let err = ScrapeError::classified(ClassifiedFailureDetail {
                code,
                url: redact_url_for_diagnostics(page.final_url.as_str()),
                host: page.final_url.host_str().map(str::to_owned),
                status: Some(page.status),
                stage: "chapter_static_extraction".to_owned(),
                detail: format!(
                    "chapter images unavailable ({code:?}) at {}",
                    page.final_url
                ),
                evidence: analysis.signals,
            });
            report.apply_failure(
                code,
                "chapter_static_extraction",
                BrowserFallbackAvailability::Available,
            );
            return Err(Box::new((err, report)));
        }

        let mode = if needs_canvas {
            Tier3Mode::CanvasStream
        } else {
            Tier3Mode::XhrOrDom
        };
        self.try_tier3_chapter(
            &scoped_http,
            url,
            &page.final_url,
            &effective_host,
            &skeleton_hash,
            Some(&analysis),
            profile.as_ref(),
            is_relearn,
            mode,
            page_sink,
            cancel_tok,
            report,
        )
        .await
    }

    #[expect(
        clippy::too_many_arguments,
        clippy::too_many_lines,
        clippy::fn_params_excessive_bools,
        reason = "coordinates Tier 3 ephemeral browser fallback for resolve, canvas streaming, XHR API learning, and profile persistence"
    )]
    async fn try_tier3_resolve(
        &self,
        http: &HttpClient,
        raw_url: &str,
        submitted_url: &Url,
        target_url: &Url,
        host: &str,
        initial_skeleton_hash: &str,
        pre: &PreFetchClassification,
        prior_analysis: &PageAnalysis,
        existing_profile: Option<&SiteProfile>,
        is_relearn: bool,
        page_sink: Arc<dyn Tier3PageSink>,
        cancel: CancellationToken,
        mut report: SourceDiagnosticReport,
    ) -> Result<ResolveFullOutput, Box<(ScrapeError, RecognitionDiagnostic)>> {
        let t0 = Instant::now();
        let now = current_profile_ts();
        let strategy_kind = if http.has_session_cookies_for(target_url) {
            ExtractionStrategyKind::AuthenticatedBrowser
        } else {
            ExtractionStrategyKind::BrowserRendering
        };

        let prefer_canvas_mode = (pre.url_kind == UrlKind::ChapterPage
            || prior_analysis.page_kind == UrlKind::ChapterPage
            || prior_analysis.canvas_or_scramble_detected)
            && existing_profile.is_some_and(|p| p.strategy == ProfileStrategy::Tier3Canvas);
        let mode = if prefer_canvas_mode {
            Tier3Mode::CanvasStream
        } else {
            Tier3Mode::XhrOrDom
        };
        let mut req = Tier3Request::new(target_url.clone(), mode);
        req.timeout = Duration::from_secs(35);
        if let Some(p) = existing_profile {
            req.headers.clone_from(&p.headers);
            req.referer = p.resolve_referer(target_url);
            req.canvas_selector
                .clone_from(&p.selectors.chapter_canvas_selector);
        }

        let output = match self.tier3.extract(req, http, page_sink, cancel).await {
            Ok(out) => {
                record_trace(
                    &mut report,
                    strategy_kind,
                    Some("tier3_browser"),
                    if out.canvas_pages_streamed > 0 {
                        "canvas_streamed"
                    } else {
                        "rendered"
                    },
                    out.captured_xhr.len() + out.canvas_pages_streamed,
                    out.canvas_pages_streamed,
                    t0,
                );
                out
            }
            Err(ScrapeError::Cancelled) => {
                return Err(finalize_resolve_failure(
                    ScrapeError::Cancelled,
                    raw_url,
                    target_url,
                    pre,
                    "tier3_browser",
                    report,
                ));
            }
            Err(err) => {
                if is_relearn {
                    let _ = self
                        .profiles
                        .record_failure_cooldown(
                            host,
                            status_from_scrape_error(&err),
                            None,
                            true,
                            now,
                        )
                        .await;
                }
                report.browser_errors.push(err.to_string());
                let mapped = map_tier3_error(err, target_url, prior_analysis, &report);
                return Err(finalize_resolve_failure(
                    mapped,
                    raw_url,
                    target_url,
                    pre,
                    "tier3_browser",
                    report,
                ));
            }
        };

        let final_host = normalize_host_key(output.final_url.host_str().unwrap_or(host));
        let (_, _, final_url_kind) = classify_normalized_url(&output.final_url, &final_host);
        let is_chapter_hint = pre.url_kind == UrlKind::ChapterPage
            || prior_analysis.page_kind == UrlKind::ChapterPage
            || final_url_kind == UrlKind::ChapterPage;

        let xhr_chapter_hit = if is_chapter_hint {
            try_extract_chapter_from_captured_xhr(&output.captured_xhr, &output.final_url)
        } else {
            None
        };

        // 3A-Canvas: Prefer streamed `<canvas>` WebP pages when XHR extraction missed or flagged
        // client-side tile scrambling, so direct chapter links render unscrambled pages immediately.
        let prefer_streamed_canvas = output.canvas_pages_streamed > 0
            && (is_chapter_hint || xhr_chapter_hit.is_none())
            && xhr_chapter_hit
                .as_ref()
                .is_none_or(|hit| hit.requires_canvas_render);
        if prefer_streamed_canvas {
            let mut images = Vec::with_capacity(output.canvas_pages_streamed);
            for idx in 0..output.canvas_pages_streamed {
                let uri_str = canvas_page_cache_uri(submitted_url, idx);
                if let Ok(u) = Url::parse(&uri_str) {
                    images.push(PageImage::simple(u, Vec::new(), output.final_url.clone()));
                }
            }
            let (nav_prev, nav_next, manga_url, title) = if output.rendered_html.is_empty() {
                let json_title = xhr_chapter_hit
                    .as_ref()
                    .filter(|h| h.has_json_title)
                    .map(|h| h.chapter.name.clone());
                (
                    None,
                    None,
                    xhr_chapter_hit
                        .as_ref()
                        .and_then(|h| h.chapter.manga_url.clone()),
                    json_title.unwrap_or_else(|| fallback_chapter_title(&output.final_url)),
                )
            } else {
                let doc = Html::parse_document(&output.rendered_html);
                let base = effective_base_url(&doc, &output.final_url);
                let nav = extract_prev_next(&doc, &output.final_url, &base);
                let m_url = xhr_chapter_hit
                    .as_ref()
                    .and_then(|h| h.chapter.manga_url.clone())
                    .or_else(|| extract_manga_url_from_chapter(&doc, &output.final_url, &base));
                let t = xhr_chapter_hit
                    .as_ref()
                    .filter(|h| h.has_json_title)
                    .map_or_else(
                        || derive_chapter_title_from_doc(&doc, &output.final_url),
                        |h| h.chapter.name.clone(),
                    );
                (nav.prev, nav.next, m_url, t)
            };
            let mut extra_headers = BTreeMap::new();
            if let Some(ua) = output
                .harvested_user_agent
                .as_deref()
                .map(str::trim)
                .filter(|s| !s.is_empty())
            {
                extra_headers.insert("User-Agent".to_owned(), ua.to_owned());
            }
            let learned = LearnedChapterMeta {
                strategy: ProfileStrategy::Tier3Canvas,
                confidence: 0.92,
                container_selector: None,
                canvas_selector: output.canvas_selector_detected.clone(),
                lazy_attrs: Vec::new(),
                api_template: None,
                extra_headers,
            };
            persist_learned_chapter_profile(
                &self.profiles,
                existing_profile,
                &final_host,
                initial_skeleton_hash,
                &learned,
                now,
            )
            .await;
            if output.partial {
                report
                    .evidence
                    .push(format!("canvas_partial_pages={}", images.len()));
            }
            report.image_candidates_count = images.len();
            report.validated_images_count = images.len();
            let ch = Chapter {
                url: output.final_url.clone(),
                name: title,
                images,
                prev: nav_prev,
                next: nav_next,
                manga_url,
                is_partial: output.partial,
                has_signed_urls: false,
            };
            let cached_chapter = ch.clone();
            let resolved = resolve_chapter_with_parent(
                http,
                ch,
                &final_host,
                existing_profile,
                submitted_url,
                &mut report,
            )
            .await;
            report.selected_strategy = Some(strategy_kind);
            report.extraction_confidence = learned.confidence;
            let diag = build_success_diagnostic(
                raw_url,
                &resolved,
                pre,
                "adaptive_tier3_canvas_chapter",
                report,
            );
            return Ok(ResolveFullOutput {
                resolved,
                diagnostic: diag,
                parsed_chapter: Some(cached_chapter),
            });
        }

        // 3A-Chapter: When resolving a direct chapter URL, extract chapter pages from XHR first
        // so reader chapter-dropdown XHRs never misclassify the chapter URL as a Manga detail or
        // poison `api_template.detail` with a chapter URL regex.
        if let Some(hit) = xhr_chapter_hit {
            let mut ch = hit.chapter;
            let api_tmpl_opt = hit.api_template;
            let mut safe_headers = hit.safe_headers;
            if let Some(ua) = output
                .harvested_user_agent
                .as_deref()
                .map(str::trim)
                .filter(|s| !s.is_empty())
            {
                safe_headers
                    .entry("User-Agent".to_owned())
                    .or_insert_with(|| ua.to_owned());
                for img in &mut ch.images {
                    img.headers
                        .entry("User-Agent".to_owned())
                        .or_insert_with(|| ua.to_owned());
                }
            }
            if !output.rendered_html.is_empty() {
                let doc = Html::parse_document(&output.rendered_html);
                let base = effective_base_url(&doc, &output.final_url);
                if !hit.has_json_title {
                    ch.name = derive_chapter_title_from_doc(&doc, &output.final_url);
                }
                if ch.prev.is_none() && ch.next.is_none() {
                    let nav = extract_prev_next(&doc, &output.final_url, &base);
                    ch.prev = nav.prev;
                    ch.next = nav.next;
                }
                if ch.manga_url.is_none() {
                    ch.manga_url = extract_manga_url_from_chapter(&doc, &output.final_url, &base);
                }
            }
            let has_api = api_tmpl_opt.is_some();
            let learned = LearnedChapterMeta {
                strategy: if has_api {
                    ProfileStrategy::Api
                } else {
                    existing_profile.map_or(ProfileStrategy::Html, |p| p.strategy)
                },
                confidence: if has_api { 0.94 } else { 0.86 },
                container_selector: None,
                canvas_selector: None,
                lazy_attrs: Vec::new(),
                api_template: api_tmpl_opt,
                extra_headers: safe_headers,
            };
            persist_learned_chapter_profile(
                &self.profiles,
                existing_profile,
                &final_host,
                initial_skeleton_hash,
                &learned,
                now,
            )
            .await;
            let cached_chapter = ch.clone();
            let resolved = resolve_chapter_with_parent(
                http,
                ch,
                &final_host,
                existing_profile,
                submitted_url,
                &mut report,
            )
            .await;
            report.selected_strategy = Some(ExtractionStrategyKind::StructuredDataAndApi);
            report.extraction_confidence = learned.confidence;
            let diag = build_success_diagnostic(
                raw_url,
                &resolved,
                pre,
                "adaptive_tier3_xhr_chapter",
                report,
            );
            return Ok(ResolveFullOutput {
                resolved,
                diagnostic: diag,
                parsed_chapter: Some(cached_chapter),
            });
        }

        // 3A-Manga: Learn detail API template from intercepted JSON XHR/Fetch payloads
        // (skip on ChapterPage/WebsiteHome/CatalogPage/SearchPage so dropdown or catalog XHRs
        // are never misclassified as a single Manga detail).
        let allow_xhr_manga = !is_chapter_hint
            && !matches!(
                pre.url_kind,
                UrlKind::WebsiteHome | UrlKind::CatalogPage | UrlKind::SearchPage
            )
            && !matches!(
                final_url_kind,
                UrlKind::WebsiteHome | UrlKind::CatalogPage | UrlKind::SearchPage
            )
            && !matches!(
                prior_analysis.page_kind,
                UrlKind::WebsiteHome | UrlKind::CatalogPage | UrlKind::SearchPage
            );
        if allow_xhr_manga
            && let Some((manga, api_tmpl_opt)) = try_extract_manga_from_captured_xhr(
                &output.captured_xhr,
                &output.final_url,
                &output.rendered_html,
            )
        {
            let resolved = Resolved::Manga(Box::new(manga));
            let has_api = api_tmpl_opt.is_some();
            let learned = LearnedResolveMeta {
                strategy: if has_api {
                    ProfileStrategy::Api
                } else {
                    existing_profile.map_or(ProfileStrategy::Html, |p| p.strategy)
                },
                confidence: if has_api { 0.93 } else { 0.86 },
                chapter_link_selector: None,
                chapter_image_container: None,
                lazy_attrs: Vec::new(),
                api_template: api_tmpl_opt.map(|api_tmpl| LearnedApiTemplates {
                    detail: Some(api_tmpl),
                    chapter_pages: existing_profile
                        .and_then(|p| p.api_template.as_ref())
                        .and_then(|a| a.chapter_pages.clone()),
                }),
            };
            persist_learned_resolve_profile(
                &self.profiles,
                existing_profile,
                &final_host,
                initial_skeleton_hash,
                &resolved,
                &learned,
                None,
                now,
            )
            .await;
            report.selected_strategy = Some(ExtractionStrategyKind::StructuredDataAndApi);
            report.extraction_confidence = learned.confidence;
            let diag =
                build_success_diagnostic(raw_url, &resolved, pre, "adaptive_tier3_xhr", report);
            return Ok(ResolveFullOutput {
                resolved,
                diagnostic: diag,
                parsed_chapter: None,
            });
        }

        // 3B: Run Tier 1 + Tier 2 extractors on the rendered DOM snapshot.
        let rendered_page = FetchedPage {
            final_url: output.final_url.clone(),
            html: output.rendered_html,
            status: 200,
            content_type: Some("text/html".to_owned()),
            response_bytes: 0,
            link_headers: Vec::new(),
            detected_encoding: Some("UTF-8".to_owned()),
        };
        record_fetched_page_meta(&rendered_page, &mut report);

        let (analysis, skeleton_hash, discovered_search, outcome_opt) = {
            let doc = Html::parse_document(&rendered_page.html);
            let analysis = inspect_fetched_page_doc(submitted_url, &rendered_page, &doc, http);
            apply_analysis_to_report(&analysis, &mut report);
            let skeleton_hash = compute_dom_skeleton_hash(&doc);
            let base = effective_base_url(&doc, &rendered_page.final_url);
            let search = discover_search_template(&doc, &base);
            let out = if analysis.access_gate.is_some() {
                None
            } else {
                run_tier1_and_tier2_resolve(&rendered_page, &doc, &analysis, &mut report, t0)
            };
            (analysis, skeleton_hash, search, out)
        };

        if let Some(gate) = analysis.access_gate {
            let err = access_gate_error(
                gate,
                &rendered_page.final_url,
                Some(rendered_page.status),
                &analysis.signals,
            );
            return Err(finalize_resolve_failure(
                err,
                raw_url,
                &rendered_page.final_url,
                pre,
                "tier3_access_gate",
                report,
            ));
        }

        if let Some(hit) = outcome_opt {
            let (resolved, _, parsed_chapter) = finish_sync_resolve(
                http,
                hit.outcome,
                existing_profile,
                submitted_url,
                &mut report,
            )
            .await;
            persist_learned_resolve_profile(
                &self.profiles,
                existing_profile,
                &final_host,
                &skeleton_hash,
                &resolved,
                &hit.learned,
                discovered_search,
                now,
            )
            .await;
            report.selected_strategy = Some(strategy_kind);
            report.extraction_confidence = hit.learned.confidence;
            let diag =
                build_success_diagnostic(raw_url, &resolved, pre, "adaptive_tier3_dom", report);
            return Ok(ResolveFullOutput {
                resolved,
                diagnostic: diag,
                parsed_chapter,
            });
        }

        if is_relearn {
            let _ = self
                .profiles
                .record_failure_cooldown(host, Some(rendered_page.status), None, true, now)
                .await;
        }
        let code = classify_unresolved_code(&analysis);
        let err = ScrapeError::classified(ClassifiedFailureDetail {
            code,
            url: redact_url_for_diagnostics(rendered_page.final_url.as_str()),
            host: rendered_page.final_url.host_str().map(str::to_owned),
            status: Some(rendered_page.status),
            stage: "tier3_extraction".to_owned(),
            detail: format!("could not extract comic content after Tier 3 ({code:?})"),
            evidence: analysis.signals,
        });
        Err(finalize_resolve_failure(
            err,
            raw_url,
            &rendered_page.final_url,
            pre,
            "tier3_extraction",
            report,
        ))
    }

    #[expect(
        clippy::too_many_arguments,
        clippy::too_many_lines,
        clippy::fn_params_excessive_bools,
        reason = "coordinates Tier 3 chapter XHR API learning, streaming canvas completion, and DOM fallback"
    )]
    async fn try_tier3_chapter(
        &self,
        http: &HttpClient,
        submitted_url: &Url,
        target_url: &Url,
        host: &str,
        initial_skeleton_hash: &str,
        prior_analysis: Option<&PageAnalysis>,
        existing_profile: Option<&SiteProfile>,
        is_relearn: bool,
        mode: Tier3Mode,
        page_sink: Arc<dyn Tier3PageSink>,
        cancel: CancellationToken,
        mut report: SourceDiagnosticReport,
    ) -> Result<(Chapter, SourceDiagnosticReport), Box<(ScrapeError, SourceDiagnosticReport)>> {
        let t0 = Instant::now();
        let now = current_profile_ts();
        let strategy_kind = if http.has_session_cookies_for(target_url) {
            ExtractionStrategyKind::AuthenticatedBrowser
        } else {
            ExtractionStrategyKind::BrowserRendering
        };

        let mut req = Tier3Request::new(target_url.clone(), mode);
        req.timeout = TIER3_HARD_TIMEOUT;
        if let Some(p) = existing_profile {
            req.headers.clone_from(&p.headers);
            req.referer = p.resolve_referer(target_url);
            req.canvas_selector
                .clone_from(&p.selectors.chapter_canvas_selector);
        }

        let output: Tier3Output = match self.tier3.extract(req, http, page_sink, cancel).await {
            Ok(out) => {
                record_trace(
                    &mut report,
                    strategy_kind,
                    Some("tier3_browser"),
                    if out.canvas_pages_streamed > 0 {
                        "canvas_streamed"
                    } else {
                        "rendered"
                    },
                    out.captured_xhr.len() + out.canvas_pages_streamed,
                    out.canvas_pages_streamed,
                    t0,
                );
                out
            }
            Err(ScrapeError::Cancelled) => {
                report.apply_failure(
                    SourceErrorCode::RequestCancelled,
                    "tier3_chapter",
                    BrowserFallbackAvailability::Available,
                );
                return Err(Box::new((ScrapeError::Cancelled, report)));
            }
            Err(err) => {
                if is_relearn {
                    let _ = self
                        .profiles
                        .record_failure_cooldown(
                            host,
                            status_from_scrape_error(&err),
                            None,
                            true,
                            now,
                        )
                        .await;
                }
                report.browser_errors.push(err.to_string());
                let fallback_analysis = prior_analysis.cloned().unwrap_or_else(empty_analysis);
                let mapped = map_tier3_error(err, target_url, &fallback_analysis, &report);
                report.apply_failure(
                    mapped.error_code(),
                    "tier3_chapter",
                    BrowserFallbackAvailability::Available,
                );
                return Err(Box::new((mapped, report)));
            }
        };

        // 3A: If XHR/Fetch JSON carried unscrambled chapter pages (or no canvas pages were streamed),
        // return them and persist an `api_template` whenever pure-HTTP replay is viable.
        let xhr_hit =
            try_extract_chapter_from_captured_xhr(&output.captured_xhr, &output.final_url);
        if let Some(hit) = xhr_hit
            && !(hit.requires_canvas_render && output.canvas_pages_streamed > 0)
        {
            let mut ch = hit.chapter;
            let api_tmpl_opt = hit.api_template;
            let mut safe_headers = hit.safe_headers;
            if let Some(ua) = output
                .harvested_user_agent
                .as_deref()
                .map(str::trim)
                .filter(|s| !s.is_empty())
            {
                safe_headers
                    .entry("User-Agent".to_owned())
                    .or_insert_with(|| ua.to_owned());
                for img in &mut ch.images {
                    img.headers
                        .entry("User-Agent".to_owned())
                        .or_insert_with(|| ua.to_owned());
                }
            }
            if !output.rendered_html.is_empty() {
                let doc = Html::parse_document(&output.rendered_html);
                let base = effective_base_url(&doc, &output.final_url);
                if !hit.has_json_title {
                    ch.name = derive_chapter_title_from_doc(&doc, &output.final_url);
                }
                if ch.prev.is_none() && ch.next.is_none() {
                    let nav = extract_prev_next(&doc, &output.final_url, &base);
                    ch.prev = nav.prev;
                    ch.next = nav.next;
                }
                if ch.manga_url.is_none() {
                    ch.manga_url = extract_manga_url_from_chapter(&doc, &output.final_url, &base);
                }
            }
            let has_api = api_tmpl_opt.is_some();
            let learned = LearnedChapterMeta {
                strategy: if has_api {
                    ProfileStrategy::Api
                } else {
                    existing_profile.map_or(ProfileStrategy::Html, |p| p.strategy)
                },
                confidence: if has_api { 0.94 } else { 0.86 },
                container_selector: None,
                canvas_selector: None,
                lazy_attrs: Vec::new(),
                api_template: api_tmpl_opt,
                extra_headers: safe_headers,
            };
            persist_learned_chapter_profile(
                &self.profiles,
                existing_profile,
                host,
                initial_skeleton_hash,
                &learned,
                now,
            )
            .await;
            report.image_candidates_count = ch.images.len();
            report.validated_images_count = ch.images.len();
            report.selected_strategy = Some(ExtractionStrategyKind::StructuredDataAndApi);
            report.extraction_confidence = learned.confidence;
            return Ok((ch, report));
        }

        // 3B: Streaming Canvas pages already persisted to disk cache via `Tier3PageSink`.
        // Always key cache URIs off pre-redirect `submitted_url` so they match `Tier3PageSink`.
        if output.canvas_pages_streamed > 0 {
            let mut images = Vec::with_capacity(output.canvas_pages_streamed);
            for idx in 0..output.canvas_pages_streamed {
                let uri_str = canvas_page_cache_uri(submitted_url, idx);
                if let Ok(u) = Url::parse(&uri_str) {
                    images.push(PageImage::simple(u, Vec::new(), output.final_url.clone()));
                }
            }
            let (nav_prev, nav_next, manga_url, title) = if output.rendered_html.is_empty() {
                (None, None, None, fallback_chapter_title(&output.final_url))
            } else {
                let doc = Html::parse_document(&output.rendered_html);
                let base = effective_base_url(&doc, &output.final_url);
                let nav = extract_prev_next(&doc, &output.final_url, &base);
                let m_url = extract_manga_url_from_chapter(&doc, &output.final_url, &base);
                let t = derive_chapter_title_from_doc(&doc, &output.final_url);
                (nav.prev, nav.next, m_url, t)
            };

            let mut extra_headers = BTreeMap::new();
            if let Some(ua) = output
                .harvested_user_agent
                .as_deref()
                .map(str::trim)
                .filter(|s| !s.is_empty())
            {
                extra_headers.insert("User-Agent".to_owned(), ua.to_owned());
            }
            let learned = LearnedChapterMeta {
                strategy: ProfileStrategy::Tier3Canvas,
                confidence: 0.90,
                container_selector: None,
                canvas_selector: output.canvas_selector_detected.clone(),
                lazy_attrs: Vec::new(),
                api_template: None,
                extra_headers,
            };
            persist_learned_chapter_profile(
                &self.profiles,
                existing_profile,
                host,
                initial_skeleton_hash,
                &learned,
                now,
            )
            .await;
            if output.partial {
                report
                    .evidence
                    .push(format!("canvas_partial_pages={}", images.len()));
            }
            report.image_candidates_count = images.len();
            report.validated_images_count = images.len();
            report.selected_strategy = Some(strategy_kind);
            report.extraction_confidence = 0.90;
            return Ok((
                Chapter {
                    url: output.final_url,
                    name: title,
                    images,
                    prev: nav_prev,
                    next: nav_next,
                    manga_url,
                    is_partial: false,
                    has_signed_urls: false,
                },
                report,
            ));
        }

        // 3C: Run Tier 1 + Tier 2 on rendered DOM snapshot.
        let rendered_page = FetchedPage {
            final_url: output.final_url,
            html: output.rendered_html,
            status: 200,
            content_type: Some("text/html".to_owned()),
            response_bytes: 0,
            link_headers: Vec::new(),
            detected_encoding: Some("UTF-8".to_owned()),
        };
        record_fetched_page_meta(&rendered_page, &mut report);

        let (analysis, skeleton_hash, extracted) = {
            let doc = Html::parse_document(&rendered_page.html);
            let analysis = inspect_fetched_page_doc(submitted_url, &rendered_page, &doc, http);
            apply_analysis_to_report(&analysis, &mut report);
            let skeleton_hash = compute_dom_skeleton_hash(&doc);
            let ext = if analysis.access_gate.is_some() {
                None
            } else {
                extract_chapter_tier1_and_tier2(&rendered_page, &doc, &analysis, &mut report)
            };
            (analysis, skeleton_hash, ext)
        };

        if let Some(gate) = analysis.access_gate {
            let err = access_gate_error(
                gate,
                &rendered_page.final_url,
                Some(rendered_page.status),
                &analysis.signals,
            );
            report.apply_failure(
                err.error_code(),
                "tier3_chapter_access_gate",
                BrowserFallbackAvailability::Available,
            );
            return Err(Box::new((err, report)));
        }

        if let Some(hit) = extracted {
            persist_learned_chapter_profile(
                &self.profiles,
                existing_profile,
                host,
                &skeleton_hash,
                &hit.learned,
                now,
            )
            .await;
            report.selected_strategy = Some(strategy_kind);
            report.extraction_confidence = hit.learned.confidence;
            return Ok((hit.chapter, report));
        }

        if is_relearn {
            let _ = self
                .profiles
                .record_failure_cooldown(host, Some(rendered_page.status), None, true, now)
                .await;
        }
        let code = classify_chapter_failure_code(&analysis, &report);
        let err = ScrapeError::classified(ClassifiedFailureDetail {
            code,
            url: redact_url_for_diagnostics(rendered_page.final_url.as_str()),
            host: rendered_page.final_url.host_str().map(str::to_owned),
            status: Some(rendered_page.status),
            stage: "tier3_chapter_extraction".to_owned(),
            detail: format!("chapter content not loaded after Tier 3 ({code:?})"),
            evidence: analysis.signals,
        });
        report.apply_failure(
            code,
            "tier3_chapter_extraction",
            BrowserFallbackAvailability::Available,
        );
        Err(Box::new((err, report)))
    }
}

struct LearnedResolveMeta {
    strategy: ProfileStrategy,
    confidence: f32,
    chapter_link_selector: Option<String>,
    chapter_image_container: Option<String>,
    lazy_attrs: Vec<String>,
    api_template: Option<LearnedApiTemplates>,
}

struct StaticResolveHit {
    outcome: SyncResolveOutcome,
    learned: LearnedResolveMeta,
}

struct LearnedChapterMeta {
    strategy: ProfileStrategy,
    confidence: f32,
    container_selector: Option<String>,
    canvas_selector: Option<String>,
    lazy_attrs: Vec<String>,
    api_template: Option<ApiEndpointTemplate>,
    extra_headers: BTreeMap<String, String>,
}

struct StaticChapterHit {
    chapter: Chapter,
    strategy: ExtractionStrategyKind,
    learned: LearnedChapterMeta,
}

enum SyncResolveOutcome {
    Resolved {
        resolved: Resolved,
        strategy: ExtractionStrategyKind,
    },
    Chapter {
        chapter: Box<Chapter>,
        host: String,
        strategy: ExtractionStrategyKind,
    },
}

fn has_any_detail_selector(p: &SiteProfile) -> bool {
    p.selectors.chapter_link.is_some()
        || p.selectors.chapter_image_item.is_some()
        || p.selectors.chapter_image_container.is_some()
}

fn is_tier3_escalatable_http_error(err: &ScrapeError) -> bool {
    match err {
        ScrapeError::TlsFailure { .. }
        | ScrapeError::Blocked { .. }
        | ScrapeError::AccessRestricted { status: 403, .. } => true,
        ScrapeError::Classified(detail) => {
            detail.code == SourceErrorCode::AccessDenied && detail.status == Some(403)
        }
        _ => false,
    }
}

fn try_tier0_cached_resolve(
    page: &FetchedPage,
    doc: &Html,
    profile: &SiteProfile,
    pre_url_kind: UrlKind,
    analysis: &PageAnalysis,
    report: &mut SourceDiagnosticReport,
    timer: Instant,
) -> Option<StaticResolveHit> {
    let base = effective_base_url(doc, &page.final_url);
    let host = normalize_host_key(page.final_url.host_str().unwrap_or("unknown"));
    let (_, _, final_url_kind) = classify_normalized_url(&page.final_url, &host);

    let is_catalog_page = matches!(
        final_url_kind,
        UrlKind::WebsiteHome | UrlKind::CatalogPage | UrlKind::SearchPage
    ) || matches!(
        analysis.page_kind,
        UrlKind::WebsiteHome | UrlKind::CatalogPage | UrlKind::SearchPage
    );
    if is_catalog_page {
        return None;
    }

    let is_chapter_page = pre_url_kind == UrlKind::ChapterPage
        || final_url_kind == UrlKind::ChapterPage
        || analysis.page_kind == UrlKind::ChapterPage;

    if !is_chapter_page && let Some(ch_sel) = profile.selectors.chapter_link.as_deref() {
        let chapters = extract_chapters_with_selector(doc, &base, ch_sel);
        if !chapters.is_empty() {
            let title = extract_title(doc).unwrap_or_else(|| host.clone());
            let cover = extract_cover(doc, &base);
            let mut manga = Manga::minimal(
                page.final_url.clone(),
                SiteId::generic(host),
                title,
                cover,
                chapters,
            );
            manga.description = extract_description(doc);
            let (genres, tags) = extract_tags_and_genres(doc);
            let (authors, artists) = extract_creators(doc);
            manga.genres = genres;
            manga.tags = tags;
            manga.authors = authors;
            manga.artists = artists;
            manga.status = extract_status(doc);
            record_trace(
                report,
                ExtractionStrategyKind::NativeHtml,
                Some("tier0_cached_selector"),
                "succeeded",
                manga.chapters.len(),
                manga.chapters.len(),
                timer,
            );
            return Some(StaticResolveHit {
                outcome: SyncResolveOutcome::Resolved {
                    resolved: Resolved::Manga(Box::new(manga)),
                    strategy: ExtractionStrategyKind::NativeHtml,
                },
                learned: LearnedResolveMeta {
                    strategy: profile.strategy,
                    confidence: profile.confidence.max(0.90),
                    chapter_link_selector: profile.selectors.chapter_link.clone(),
                    chapter_image_container: profile.selectors.chapter_image_container.clone(),
                    lazy_attrs: profile.lazy_attrs.clone(),
                    api_template: None,
                },
            });
        }
    }

    if analysis.page_kind != UrlKind::MangaDetail
        && let Some(hit) = try_tier0_cached_chapter(page, doc, profile, report)
    {
        return Some(StaticResolveHit {
            outcome: SyncResolveOutcome::Chapter {
                chapter: Box::new(hit.chapter),
                host,
                strategy: hit.strategy,
            },
            learned: LearnedResolveMeta {
                strategy: hit.learned.strategy,
                confidence: hit.learned.confidence,
                chapter_link_selector: None,
                chapter_image_container: hit.learned.container_selector,
                lazy_attrs: hit.learned.lazy_attrs,
                api_template: None,
            },
        });
    }

    None
}

fn try_tier0_cached_chapter(
    page: &FetchedPage,
    doc: &Html,
    profile: &SiteProfile,
    report: &mut SourceDiagnosticReport,
) -> Option<StaticChapterHit> {
    let item_sel = match (
        profile.selectors.chapter_image_container.as_deref(),
        profile.selectors.chapter_image_item.as_deref(),
    ) {
        (Some(container), None) => expand_container_image_selector(container),
        (Some(container), Some(item)) if item == format!("{container} img") => {
            expand_container_image_selector(container)
        }
        (_, Some(item)) => {
            if item.contains("img") || item.contains('[') {
                item.to_owned()
            } else {
                expand_container_image_selector(item)
            }
        }
        (None, None) => return None,
    };
    let t0 = Instant::now();
    let base = effective_base_url(doc, &page.final_url);
    let chapter = extract_chapter_with_cached_selector(
        doc,
        &page.final_url,
        &base,
        &item_sel,
        &profile.lazy_attrs,
    )?;
    let count = chapter.images.len();
    report.image_candidates_count = report.image_candidates_count.max(count);
    report.validated_images_count = count;
    record_trace(
        report,
        ExtractionStrategyKind::NativeHtml,
        Some("tier0_cached_selector"),
        "succeeded",
        count,
        count,
        t0,
    );
    Some(StaticChapterHit {
        chapter,
        strategy: ExtractionStrategyKind::NativeHtml,
        learned: LearnedChapterMeta {
            strategy: ProfileStrategy::Html,
            confidence: profile.confidence.max(0.90),
            container_selector: profile.selectors.chapter_image_container.clone(),
            canvas_selector: None,
            lazy_attrs: profile.lazy_attrs.clone(),
            api_template: None,
            extra_headers: BTreeMap::new(),
        },
    })
}

#[expect(
    clippy::too_many_lines,
    reason = "runs Tier 1 structured and Tier 2 structural HTML classifiers in a single pass"
)]
fn run_tier1_and_tier2_resolve(
    page: &FetchedPage,
    doc: &Html,
    analysis: &PageAnalysis,
    report: &mut SourceDiagnosticReport,
    timer: Instant,
) -> Option<StaticResolveHit> {
    let host = normalize_host_key(page.final_url.host_str().unwrap_or("unknown"));
    let (_, _, url_kind) = classify_normalized_url(&page.final_url, &host);
    let base = effective_base_url(doc, &page.final_url);

    let effective_catalog_kind = if matches!(
        url_kind,
        UrlKind::WebsiteHome | UrlKind::CatalogPage | UrlKind::SearchPage
    ) {
        Some(url_kind)
    } else if matches!(
        analysis.page_kind,
        UrlKind::WebsiteHome | UrlKind::CatalogPage | UrlKind::SearchPage
    ) {
        Some(analysis.page_kind)
    } else {
        None
    };

    if let Some(cat_kind) = effective_catalog_kind
        && let Ok(catalog) =
            GenericSource::parse_catalog_html(&page.html, &page.final_url, cat_kind)
    {
        record_trace(
            report,
            ExtractionStrategyKind::NativeHtml,
            Some("tier2_catalog"),
            "succeeded",
            catalog.entries.len(),
            catalog.entries.len(),
            timer,
        );
        return Some(StaticResolveHit {
            outcome: SyncResolveOutcome::Resolved {
                resolved: Resolved::Catalog(Box::new(catalog)),
                strategy: ExtractionStrategyKind::NativeHtml,
            },
            learned: LearnedResolveMeta {
                strategy: ProfileStrategy::Html,
                confidence: 0.80,
                chapter_link_selector: None,
                chapter_image_container: None,
                lazy_attrs: Vec::new(),
                api_template: None,
            },
        });
    }

    // Tier 1: Structured JSON-LD / __NEXT_DATA__ manga detail fast signal.
    if analysis.page_kind == UrlKind::MangaDetail
        && let Some(structured_manga) = extract_structured_manga(doc, &page.final_url, &base)
    {
        record_trace(
            report,
            ExtractionStrategyKind::StructuredDataAndApi,
            Some("tier1_structured_manga"),
            "succeeded",
            structured_manga.chapters.len(),
            structured_manga.chapters.len(),
            timer,
        );
        return Some(StaticResolveHit {
            outcome: SyncResolveOutcome::Resolved {
                resolved: Resolved::Manga(Box::new(structured_manga)),
                strategy: ExtractionStrategyKind::StructuredDataAndApi,
            },
            learned: LearnedResolveMeta {
                strategy: ProfileStrategy::EmbeddedJson,
                confidence: 0.90,
                chapter_link_selector: None,
                chapter_image_container: None,
                lazy_attrs: Vec::new(),
                api_template: None,
            },
        });
    }

    // Tier 2: Manga detail DOM structural scoring when page clearly looks like detail.
    if analysis.page_kind == UrlKind::MangaDetail
        && let Ok(manga) = GenericSource::parse_manga_html(&page.html, &page.final_url)
    {
        let chapter_link_selector = derive_chapter_link_selector(doc, &base);
        record_trace(
            report,
            ExtractionStrategyKind::NativeHtml,
            Some("tier2_manga_detail"),
            "succeeded",
            manga.chapters.len(),
            manga.chapters.len(),
            timer,
        );
        return Some(StaticResolveHit {
            outcome: SyncResolveOutcome::Resolved {
                resolved: Resolved::Manga(Box::new(manga)),
                strategy: ExtractionStrategyKind::NativeHtml,
            },
            learned: LearnedResolveMeta {
                strategy: ProfileStrategy::Html,
                confidence: 0.85,
                chapter_link_selector,
                chapter_image_container: None,
                lazy_attrs: Vec::new(),
                api_template: None,
            },
        });
    }

    // Tier 1 & Tier 2 chapter extraction.
    if let Some(ch_hit) = extract_chapter_tier1_and_tier2(page, doc, analysis, report) {
        return Some(StaticResolveHit {
            outcome: SyncResolveOutcome::Chapter {
                chapter: Box::new(ch_hit.chapter),
                host,
                strategy: ch_hit.strategy,
            },
            learned: LearnedResolveMeta {
                strategy: ch_hit.learned.strategy,
                confidence: ch_hit.learned.confidence,
                chapter_link_selector: None,
                chapter_image_container: ch_hit.learned.container_selector,
                lazy_attrs: ch_hit.learned.lazy_attrs,
                api_template: None,
            },
        });
    }

    // Fallback Tier 2 manga detail (when URL shape was ambiguous).
    if let Ok(manga) = GenericSource::parse_manga_html(&page.html, &page.final_url) {
        let chapter_link_selector = derive_chapter_link_selector(doc, &base);
        record_trace(
            report,
            ExtractionStrategyKind::NativeHtml,
            Some("tier2_manga_fallback"),
            "succeeded",
            manga.chapters.len(),
            manga.chapters.len(),
            timer,
        );
        return Some(StaticResolveHit {
            outcome: SyncResolveOutcome::Resolved {
                resolved: Resolved::Manga(Box::new(manga)),
                strategy: ExtractionStrategyKind::NativeHtml,
            },
            learned: LearnedResolveMeta {
                strategy: ProfileStrategy::Html,
                confidence: 0.80,
                chapter_link_selector,
                chapter_image_container: None,
                lazy_attrs: Vec::new(),
                api_template: None,
            },
        });
    }

    let kind = classify_page(doc, &page.final_url);
    if kind == PageKind::Unknown
        && let Ok(catalog) =
            GenericSource::parse_catalog_html(&page.html, &page.final_url, UrlKind::CatalogPage)
    {
        record_trace(
            report,
            ExtractionStrategyKind::NativeHtml,
            Some("tier2_catalog_fallback"),
            "succeeded",
            catalog.entries.len(),
            catalog.entries.len(),
            timer,
        );
        return Some(StaticResolveHit {
            outcome: SyncResolveOutcome::Resolved {
                resolved: Resolved::Catalog(Box::new(catalog)),
                strategy: ExtractionStrategyKind::NativeHtml,
            },
            learned: LearnedResolveMeta {
                strategy: ProfileStrategy::Html,
                confidence: 0.72,
                chapter_link_selector: None,
                chapter_image_container: None,
                lazy_attrs: Vec::new(),
                api_template: None,
            },
        });
    }

    None
}

fn extract_chapter_tier1_and_tier2(
    page: &FetchedPage,
    doc: &Html,
    analysis: &PageAnalysis,
    report: &mut SourceDiagnosticReport,
) -> Option<StaticChapterHit> {
    let base = effective_base_url(doc, &page.final_url);

    // Tier 1: Fast static structured signals (ts_reader, Madara preloaded, __NEXT_DATA__, JSON-LD, embedded JSON).
    let t1 = Instant::now();
    if let Some(structured) = extract_structured_chapter(doc, &page.html, &page.final_url, &base)
        && structured.confidence >= TIER1_CONFIDENCE_THRESHOLD
    {
        let validated = structured.chapter.images.len();
        report.image_candidates_count =
            report.image_candidates_count.max(structured.raw_candidates);
        report.validated_images_count = validated;
        record_trace(
            report,
            ExtractionStrategyKind::StructuredDataAndApi,
            Some(structured.source_tag),
            "succeeded",
            structured.raw_candidates,
            validated,
            t1,
        );
        return Some(StaticChapterHit {
            chapter: structured.chapter,
            strategy: ExtractionStrategyKind::StructuredDataAndApi,
            learned: LearnedChapterMeta {
                strategy: ProfileStrategy::EmbeddedJson,
                confidence: structured.confidence,
                container_selector: None,
                canvas_selector: None,
                lazy_attrs: Vec::new(),
                api_template: None,
                extra_headers: BTreeMap::new(),
            },
        });
    }
    record_trace(
        report,
        ExtractionStrategyKind::StructuredDataAndApi,
        None,
        "no_tier1_signal",
        0,
        0,
        t1,
    );

    // Tier 2: Structural DOM image cluster scoring.
    let t2 = Instant::now();
    let policy = if analysis.page_kind == UrlKind::ChapterPage && analysis.confidence >= 0.70 {
        HtmlMinimumPolicy::ConfidentChapterOneOrMore
    } else {
        HtmlMinimumPolicy::StandardThree
    };
    let html_out = extract_chapter_html_adaptive(doc, &page.final_url, &base, policy);
    report.image_candidates_count = report.image_candidates_count.max(html_out.raw_candidates);
    if html_out.blob_urls_seen > 0 {
        report
            .evidence
            .push(format!("blob_urls_seen={}", html_out.blob_urls_seen));
    }
    if let Some(ch) = html_out.chapter {
        let validated = ch.images.len();
        let conf = if validated >= 3 { 0.86 } else { 0.72 };
        if conf >= TIER2_CONFIDENCE_THRESHOLD {
            report.validated_images_count = validated;
            record_trace(
                report,
                ExtractionStrategyKind::NativeHtml,
                Some("tier2_dom_cluster"),
                "succeeded",
                html_out.raw_candidates,
                validated,
                t2,
            );
            return Some(StaticChapterHit {
                chapter: ch,
                strategy: ExtractionStrategyKind::NativeHtml,
                learned: LearnedChapterMeta {
                    strategy: ProfileStrategy::Html,
                    confidence: conf,
                    container_selector: html_out.derived_container_selector,
                    canvas_selector: None,
                    lazy_attrs: html_out.winning_lazy_attrs,
                    api_template: None,
                    extra_headers: BTreeMap::new(),
                },
            });
        }
    }
    record_trace(
        report,
        ExtractionStrategyKind::NativeHtml,
        None,
        &format!("{}_validated_too_few", html_out.pages.len()),
        html_out.raw_candidates,
        html_out.pages.len(),
        t2,
    );

    None
}

async fn execute_detail_api_template(
    http: &HttpClient,
    page_url: &Url,
    tmpl: &ApiEndpointTemplate,
    profile: &SiteProfile,
) -> Result<Manga, ScrapeError> {
    let target = instantiate_api_template(page_url, tmpl)?;
    let referer = profile.resolve_referer(page_url);
    let resp = http
        .fetch_text_with_profile_headers(&target, referer.as_ref(), &profile.headers)
        .await?;
    let val: Value = serde_json::from_str(&resp.html).map_err(|_| ScrapeError::NotRecognized {
        url: resp.final_url.clone(),
        reason: "tier0 detail api returned non-JSON",
    })?;
    let chapters = extract_chapters_from_json_value(&val, page_url, tmpl.items_pointer.as_deref())
        .unwrap_or_default();
    let title = tmpl
        .title_pointer
        .as_deref()
        .and_then(|p| val.pointer(p))
        .and_then(Value::as_str)
        .map(clean_text)
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| profile.host.clone());
    let cover = tmpl
        .cover_pointer
        .as_deref()
        .and_then(|p| val.pointer(p))
        .and_then(Value::as_str)
        .and_then(|u| abs_url(page_url, u));
    Ok(Manga::minimal(
        page_url.clone(),
        SiteId::generic(profile.host.clone()),
        title,
        cover,
        chapters,
    ))
}

async fn execute_chapter_api_template(
    http: &HttpClient,
    page_url: &Url,
    tmpl: &ApiEndpointTemplate,
    profile: &SiteProfile,
) -> Result<Chapter, ScrapeError> {
    let target = instantiate_api_template(page_url, tmpl)?;
    let referer = profile.resolve_referer(page_url);
    let resp = http
        .fetch_text_with_profile_headers(&target, referer.as_ref(), &profile.headers)
        .await?;
    let val: Value = serde_json::from_str(&resp.html).map_err(|_| ScrapeError::NotRecognized {
        url: resp.final_url.clone(),
        reason: "tier0 chapter api returned non-JSON",
    })?;
    let disc = discover_images_in_json(
        &val,
        page_url,
        &resp.final_url,
        tmpl.items_pointer.as_deref(),
        tmpl.url_field.as_deref(),
    )
    .ok_or_else(|| ScrapeError::NotRecognized {
        url: resp.final_url.clone(),
        reason: "tier0 chapter api JSON contained no images",
    })?;

    let prev = tmpl
        .prev_pointer
        .as_deref()
        .and_then(|p| val.pointer(p))
        .and_then(Value::as_str)
        .and_then(|u| abs_url(page_url, u));
    let next = tmpl
        .next_pointer
        .as_deref()
        .and_then(|p| val.pointer(p))
        .and_then(Value::as_str)
        .and_then(|u| abs_url(page_url, u));
    let name = tmpl
        .title_pointer
        .as_deref()
        .and_then(|p| val.pointer(p))
        .and_then(Value::as_str)
        .map(clean_text)
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| fallback_chapter_title(page_url));

    let mut ch = Chapter {
        url: page_url.clone(),
        name,
        images: disc.pages,
        prev,
        next,
        manga_url: None,
        is_partial: false,
        has_signed_urls: false,
    };
    apply_profile_headers_to_chapter(&mut ch, profile);
    Ok(ch)
}

fn instantiate_api_template(
    page_url: &Url,
    tmpl: &ApiEndpointTemplate,
) -> Result<Url, ScrapeError> {
    let host = page_url.host_str().unwrap_or("");
    let mut rendered = tmpl.url_template.replace("{host}", host);

    if let Some(regex_str) = tmpl.url_param_regex.as_deref() {
        let re = Regex::new(regex_str).map_err(|e| ScrapeError::InvalidUrl(e.to_string()))?;
        let hay = match page_url.query() {
            Some(q) => format!("{}?{q}", page_url.path()),
            None => page_url.path().to_owned(),
        };
        let caps = re
            .captures(&hay)
            .ok_or_else(|| ScrapeError::NotRecognized {
                url: page_url.clone(),
                reason: "page URL did not match learned api_template regex",
            })?;
        for name in re.capture_names().flatten() {
            if let Some(m) = caps.name(name) {
                rendered = rendered.replace(&format!("{{{name}}}"), m.as_str());
            }
        }
    }

    if rendered.contains('{') && rendered.contains('}') {
        return Err(ScrapeError::NotRecognized {
            url: page_url.clone(),
            reason: "unsubstituted placeholders remain in api_template",
        });
    }

    Url::parse(&rendered).map_err(|e| ScrapeError::InvalidUrl(e.to_string()))
}

struct XhrChapterExtraction {
    chapter: Chapter,
    api_template: Option<ApiEndpointTemplate>,
    safe_headers: BTreeMap<String, String>,
    requires_canvas_render: bool,
    has_json_title: bool,
}

fn extract_chapter_title_from_json(val: &Value) -> Option<String> {
    const WRAPPER_KEYS: &[&str] = &[
        "data",
        "episode",
        "reading_episode",
        "readingEpisode",
        "chapter",
        "story",
        "result",
        "attributes",
    ];
    const TITLE_KEYS: &[&str] = &[
        "episode_title",
        "episodeTitle",
        "chapter_title",
        "chapterTitle",
        "sub_title",
        "subTitle",
        "title",
        "name",
    ];

    let mut nodes = vec![val];
    if let Some(obj) = val.as_object() {
        for key in WRAPPER_KEYS {
            if let Some(inner) = obj.get(*key) {
                nodes.push(inner);
                if let Some(inner_obj) = inner.as_object() {
                    for sub in WRAPPER_KEYS {
                        if let Some(sub_node) = inner_obj.get(*sub) {
                            nodes.push(sub_node);
                        }
                    }
                }
            }
        }
    }

    // Prefer nested episode/chapter wrapper titles over top-level response envelopes.
    for node in nodes.into_iter().rev() {
        let Some(obj) = node.as_object() else {
            continue;
        };
        for key in TITLE_KEYS {
            if let Some(raw) = obj.get(*key).and_then(Value::as_str) {
                let cleaned = clean_text(raw);
                if !cleaned.is_empty() {
                    return Some(cleaned);
                }
            }
        }
    }
    None
}

fn extract_parent_url_from_json(val: &Value, page_url: &Url) -> Option<Url> {
    const WRAPPER_KEYS: &[&str] = &[
        "data",
        "episode",
        "reading_episode",
        "readingEpisode",
        "chapter",
        "story",
        "result",
    ];
    const URL_KEYS: &[&str] = &[
        "series_url",
        "seriesUrl",
        "manga_url",
        "mangaUrl",
        "work_url",
        "workUrl",
        "comic_url",
        "comicUrl",
    ];

    let mut nodes = vec![val];
    if let Some(obj) = val.as_object() {
        for key in WRAPPER_KEYS {
            if let Some(inner) = obj.get(*key) {
                nodes.push(inner);
            }
        }
    }

    for node in nodes {
        let Some(obj) = node.as_object() else {
            continue;
        };
        for key in URL_KEYS {
            if let Some(raw) = obj.get(*key).and_then(Value::as_str)
                && let Some(u) = abs_url(page_url, raw)
                && u != *page_url
            {
                return Some(u);
            }
        }
    }
    None
}

/// Extracts chapter pages from a captured Tier 3 XHR JSON response and opportunistically
/// synthesizes a replayable [`ApiEndpointTemplate`] when a GET endpoint shares an identifying
/// path/query token with `page_url` and does not require client-side `<canvas>` descrambling.
fn try_extract_chapter_from_captured_xhr(
    captured: &[CapturedXhrJson],
    page_url: &Url,
) -> Option<XhrChapterExtraction> {
    let mut best: Option<(&CapturedXhrJson, Value, crate::extract::JsonImageDiscovery)> = None;
    for item in captured {
        let Ok(val) = serde_json::from_str::<Value>(&item.body) else {
            continue;
        };
        if let Some(disc) = discover_images_in_json(&val, page_url, &item.url, None, None) {
            let better = best.as_ref().is_none_or(|b| {
                // Prefer unscrambled direct-HTTP arrays over scrambled arrays when both exist;
                // otherwise prefer richer page count.
                (!disc.requires_canvas_render, disc.pages.len())
                    > (!b.2.requires_canvas_render, b.2.pages.len())
            });
            if better {
                best = Some((item, val, disc));
            }
        }
    }

    let (winner, val, disc) = best?;
    let api_tmpl = if !disc.requires_canvas_render && winner.method.eq_ignore_ascii_case("GET") {
        synthesize_url_template(page_url, &winner.url).map(|(url_template, url_param_regex)| {
            ApiEndpointTemplate {
                method: "GET".to_owned(),
                url_template,
                url_param_regex: Some(url_param_regex),
                items_pointer: Some(disc.pointer.clone()),
                url_field: disc.url_field.clone(),
                ..ApiEndpointTemplate::default()
            }
        })
    } else {
        None
    };
    let safe_headers = sanitize_safe_headers(&winner.headers);
    let json_title = extract_chapter_title_from_json(&val);
    let has_json_title = json_title.is_some();
    let mut ch = Chapter {
        url: page_url.clone(),
        name: json_title.unwrap_or_else(|| fallback_chapter_title(page_url)),
        images: disc.pages,
        prev: None,
        next: None,
        manga_url: extract_parent_url_from_json(&val, page_url),
        is_partial: false,
        has_signed_urls: false,
    };
    for img in &mut ch.images {
        let image_safe =
            filter_profile_headers_for_image(&safe_headers, &img.url, Some(&img.referer));
        for (k, v) in image_safe {
            img.headers.entry(k).or_insert(v);
        }
    }
    Some(XhrChapterExtraction {
        chapter: ch,
        api_template: api_tmpl,
        safe_headers,
        requires_canvas_render: disc.requires_canvas_render,
        has_json_title,
    })
}

fn try_extract_manga_from_captured_xhr(
    captured: &[CapturedXhrJson],
    page_url: &Url,
    rendered_html: &str,
) -> Option<(Manga, Option<ApiEndpointTemplate>)> {
    let mut best: Option<(&CapturedXhrJson, Value, Vec<ChapterRef>)> = None;
    for item in captured {
        let Ok(val) = serde_json::from_str::<Value>(&item.body) else {
            continue;
        };
        if let Some(chapters) = extract_chapters_from_json_value(&val, page_url, None)
            && best.as_ref().is_none_or(|b| chapters.len() > b.2.len())
        {
            best = Some((item, val, chapters));
        }
    }
    let (winner, val, chapters) = best?;
    let host = normalize_host_key(page_url.host_str().unwrap_or("unknown"));
    let (json_title, json_cover) = extract_title_and_cover_from_json(&val, page_url);

    let (
        html_title,
        html_cover,
        html_desc,
        html_genres,
        html_tags,
        html_authors,
        html_artists,
        html_status,
    ) = if rendered_html.is_empty() {
        (
            None,
            None,
            None,
            Vec::new(),
            Vec::new(),
            Vec::new(),
            Vec::new(),
            None,
        )
    } else {
        let doc = Html::parse_document(rendered_html);
        let base = effective_base_url(&doc, page_url);
        let (genres, tags) = extract_tags_and_genres(&doc);
        let (authors, artists) = extract_creators(&doc);
        (
            extract_title(&doc),
            extract_cover(&doc, &base),
            extract_description(&doc),
            genres,
            tags,
            authors,
            artists,
            extract_status(&doc),
        )
    };

    let title = json_title.or(html_title).unwrap_or_else(|| host.clone());
    let cover = json_cover.or(html_cover);
    let mut manga = Manga::minimal(
        page_url.clone(),
        SiteId::generic(host),
        title,
        cover,
        chapters,
    );
    manga.description = html_desc;
    manga.genres = html_genres;
    manga.tags = html_tags;
    manga.authors = html_authors;
    manga.artists = html_artists;
    manga.status = html_status;

    let api_tmpl = if winner.method.eq_ignore_ascii_case("GET") {
        synthesize_url_template(page_url, &winner.url).map(|(url_template, url_param_regex)| {
            ApiEndpointTemplate {
                method: "GET".to_owned(),
                url_template,
                url_param_regex: Some(url_param_regex),
                ..ApiEndpointTemplate::default()
            }
        })
    } else {
        None
    };
    Some((manga, api_tmpl))
}

fn extract_title_and_cover_from_json(val: &Value, page_url: &Url) -> (Option<String>, Option<Url>) {
    const TITLE_KEYS: &[&str] = &[
        "title",
        "name",
        "seriesTitle",
        "mangaTitle",
        "series_title",
        "manga_title",
    ];
    const COVER_KEYS: &[&str] = &[
        "cover",
        "coverUrl",
        "cover_url",
        "thumbnail",
        "thumb",
        "poster",
        "coverImage",
        "image",
    ];
    const WRAPPER_KEYS: &[&str] = &[
        "data",
        "manga",
        "series",
        "comic",
        "book",
        "result",
        "attributes",
    ];

    let mut candidates = vec![val];
    if let Some(obj) = val.as_object() {
        for key in WRAPPER_KEYS {
            if let Some(inner) = obj.get(*key) {
                candidates.push(inner);
                if let Some(attrs) = inner.get("attributes") {
                    candidates.push(attrs);
                }
            }
        }
    }

    let mut title = None;
    let mut cover = None;
    for node in candidates {
        let Some(obj) = node.as_object() else {
            continue;
        };
        if title.is_none() {
            for key in TITLE_KEYS {
                if let Some(v) = obj.get(*key) {
                    let s = v.as_str().or_else(|| {
                        v.as_object()
                            .and_then(|m| m.get("en").or_else(|| m.values().next()))
                            .and_then(Value::as_str)
                    });
                    if let Some(raw) = s {
                        let cleaned = clean_text(raw);
                        if !cleaned.is_empty() {
                            title = Some(cleaned);
                            break;
                        }
                    }
                }
            }
        }
        if cover.is_none() {
            for key in COVER_KEYS {
                if let Some(raw) = obj.get(*key).and_then(Value::as_str)
                    && let Some(u) = abs_url(page_url, raw)
                {
                    cover = Some(u);
                    break;
                }
            }
        }
        if title.is_some() && cover.is_some() {
            break;
        }
    }
    (title, cover)
}

fn expand_container_image_selector(container: &str) -> String {
    format!(
        "{container} img, {container} amp-img, {container} [data-bg], {container} [style*='background-image']"
    )
}

fn is_static_route_keyword(seg: &str) -> bool {
    matches!(
        seg,
        "manga"
            | "comic"
            | "comics"
            | "series"
            | "title"
            | "titles"
            | "book"
            | "books"
            | "webtoon"
            | "manhwa"
            | "manhua"
            | "novel"
            | "read"
            | "reader"
            | "chapter"
            | "chapters"
            | "ch"
            | "ep"
            | "episode"
            | "episodes"
            | "view"
            | "viewer"
            | "en"
            | "vi"
            | "jp"
            | "ja"
            | "ko"
            | "zh"
            | "fr"
            | "es"
            | "de"
            | "v1"
            | "v2"
            | "v3"
            | "api"
    )
}

fn replace_token_at_boundary(path_and_query: &str, seg: &str) -> Option<String> {
    if seg.is_empty() {
        return None;
    }
    let bytes = path_and_query.as_bytes();
    let mut out = String::with_capacity(path_and_query.len() + 8);
    let mut cursor = 0usize;
    let mut replaced = false;

    while let Some(rel) = path_and_query[cursor..].find(seg) {
        let start = cursor + rel;
        let end = start + seg.len();
        let before_ok = start == 0 || matches!(bytes[start - 1], b'/' | b'=' | b'&' | b'?');
        let after_ok =
            end == bytes.len() || matches!(bytes[end], b'/' | b'=' | b'&' | b'?' | b'.' | b'#');
        if before_ok && after_ok {
            out.push_str(&path_and_query[cursor..start]);
            out.push_str("{id}");
            cursor = end;
            replaced = true;
        } else {
            out.push_str(&path_and_query[cursor..end]);
            cursor = end;
        }
    }

    if !replaced {
        return None;
    }
    out.push_str(&path_and_query[cursor..]);
    Some(out)
}

/// Finds a shared identifying path/query token between `page_url` and `api_url` to synthesize a
/// host-agnostic URL template (`https://{host}/api/.../{id}`) and multi-series capture regex.
fn synthesize_url_template(page_url: &Url, api_url: &Url) -> Option<(String, String)> {
    let page_segs: Vec<&str> = page_url
        .path_segments()?
        .filter(|s| !s.is_empty())
        .collect();
    let page_host = page_url.host_str()?;
    let api_host = api_url.host_str()?;

    let path_and_query = match api_url.query() {
        Some(q) => format!("{}?{q}", api_url.path()),
        None => api_url.path().to_owned(),
    };

    // Prefer the most specific trailing segment of `page_url` that appears at a delimiter
    // boundary inside `api_url`'s path/query (never mutating scheme/host or partial tokens like `v10`).
    for (idx, seg) in page_segs.iter().enumerate().rev() {
        if seg.len() < 2 {
            continue;
        }
        let is_token =
            seg.bytes().all(|b| b.is_ascii_digit()) || seg.len() >= 6 || seg.contains('-');
        if !is_token {
            continue;
        }
        if let Some(templated_pq) = replace_token_at_boundary(&path_and_query, seg) {
            let host_part = if api_host.eq_ignore_ascii_case(page_host) {
                "{host}".to_owned()
            } else {
                api_host.to_owned()
            };
            let port_part = api_url.port().map(|p| format!(":{p}")).unwrap_or_default();
            let tmpl = format!(
                "{}://{host_part}{port_part}{templated_pq}",
                api_url.scheme()
            );

            let prefix_segs = &page_segs[..idx];
            let mut regex = String::from("^");
            for (p_idx, p) in prefix_segs.iter().enumerate() {
                regex.push('/');
                if p_idx == 0 || is_static_route_keyword(&p.to_ascii_lowercase()) {
                    regex.push_str(&regex::escape(p));
                } else {
                    regex.push_str("[^/?#]+");
                }
            }
            regex.push_str("/(?P<id>[^/?#]+)");
            return Some((tmpl, regex));
        }
    }
    None
}

fn apply_profile_headers_to_chapter(chapter: &mut Chapter, profile: &SiteProfile) {
    let custom_ref = profile.resolve_referer(&chapter.url);
    for img in &mut chapter.images {
        if let Some(ref r) = custom_ref {
            img.referer = r.clone();
        }
        let image_safe =
            filter_profile_headers_for_image(&profile.headers, &img.url, Some(&img.referer));
        for (k, v) in image_safe {
            img.headers.entry(k).or_insert(v);
        }
    }
}

#[expect(
    clippy::too_many_arguments,
    reason = "merges newly learned resolve fields into SiteProfile without clobbering chapter selectors"
)]
async fn persist_learned_resolve_profile(
    store: &Arc<dyn ProfileStore>,
    existing: Option<&SiteProfile>,
    host: &str,
    skeleton_hash: &str,
    resolved: &Resolved,
    learned: &LearnedResolveMeta,
    discovered_search: Option<String>,
    now: i64,
) {
    let mut profile = existing
        .cloned()
        .unwrap_or_else(|| SiteProfile::new(host, now));
    profile.host = normalize_host_key(host);
    if !skeleton_hash.is_empty() {
        if profile.dom_skeleton_hash.is_none() {
            profile.dom_skeleton_hash = Some(skeleton_hash.to_owned());
        }
        match resolved {
            Resolved::Manga(_) => profile.detail_skeleton_hash = Some(skeleton_hash.to_owned()),
            Resolved::Chapter { .. } => {
                profile.chapter_skeleton_hash = Some(skeleton_hash.to_owned());
            }
            Resolved::Catalog(_) => profile.dom_skeleton_hash = Some(skeleton_hash.to_owned()),
        }
    }
    if matches!(
        learned.strategy,
        ProfileStrategy::Api | ProfileStrategy::Tier3Canvas
    ) || !matches!(
        profile.strategy,
        ProfileStrategy::Api | ProfileStrategy::Tier3Canvas
    ) {
        profile.strategy = learned.strategy;
    }
    if let Some(ref ch_link) = learned.chapter_link_selector {
        profile.selectors.chapter_link = Some(ch_link.clone());
    }
    if let Some(ref sel) = learned.chapter_image_container {
        profile.selectors.chapter_image_container = Some(sel.clone());
        profile.selectors.chapter_image_item = None;
    }
    if !learned.lazy_attrs.is_empty() {
        profile.lazy_attrs.clone_from(&learned.lazy_attrs);
    }
    if let Some(ref api) = learned.api_template {
        profile.api_template = Some(api.clone());
    }
    if let Some(search_tmpl) = discovered_search {
        profile.search_url_template = Some(search_tmpl);
    } else if let Resolved::Catalog(cat) = resolved
        && let Some(ref search_tmpl) = cat.search_url_template
    {
        profile.search_url_template = Some(search_tmpl.clone());
    }
    profile.confidence = profile.confidence.max(learned.confidence);
    profile.stale = false;
    profile.stale_reason = None;
    profile.relearn_attempts = 0;
    profile.consecutive_failures = 0;
    profile.cooldown_until = 0;
    profile.updated_at = now;
    profile.last_used_at = now;

    if let Err(err) = store.upsert(&profile).await {
        warn!(%host, %err, "failed to persist learned SiteProfile");
    }
}

async fn persist_learned_chapter_profile(
    store: &Arc<dyn ProfileStore>,
    existing: Option<&SiteProfile>,
    host: &str,
    skeleton_hash: &str,
    learned: &LearnedChapterMeta,
    now: i64,
) {
    let mut profile = existing
        .cloned()
        .unwrap_or_else(|| SiteProfile::new(host, now));
    profile.host = normalize_host_key(host);
    if !skeleton_hash.is_empty() {
        profile.chapter_skeleton_hash = Some(skeleton_hash.to_owned());
        if profile.dom_skeleton_hash.is_none() {
            profile.dom_skeleton_hash = Some(skeleton_hash.to_owned());
        }
    }
    profile.strategy = learned.strategy;
    if let Some(ref sel) = learned.container_selector {
        profile.selectors.chapter_image_container = Some(sel.clone());
        profile.selectors.chapter_image_item = None;
    }
    if let Some(ref canvas_sel) = learned.canvas_selector {
        profile.selectors.chapter_canvas_selector = Some(canvas_sel.clone());
    }
    if !learned.lazy_attrs.is_empty() {
        profile.lazy_attrs.clone_from(&learned.lazy_attrs);
    }
    if !learned.extra_headers.is_empty() {
        for (k, v) in sanitize_safe_headers(&learned.extra_headers) {
            profile.headers.insert(k, v);
        }
    }
    if let Some(ref api) = learned.api_template {
        let mut bundle = profile.api_template.take().unwrap_or_default();
        bundle.chapter_pages = Some(api.clone());
        profile.api_template = Some(bundle);
    }
    profile.confidence = learned.confidence.max(profile.confidence);
    profile.stale = false;
    profile.stale_reason = None;
    profile.relearn_attempts = 0;
    profile.consecutive_failures = 0;
    profile.cooldown_until = 0;
    profile.updated_at = now;
    profile.last_used_at = now;

    if let Err(err) = store.upsert(&profile).await {
        warn!(%host, %err, "failed to persist learned chapter SiteProfile");
    }
}

fn build_manga_from_ajax(page: &FetchedPage, host: &str, chapters: Vec<ChapterRef>) -> Manga {
    let doc = Html::parse_document(&page.html);
    let base = effective_base_url(&doc, &page.final_url);
    let title = extract_title(&doc).unwrap_or_else(|| host.to_owned());
    let cover = extract_cover(&doc, &base);
    let (genres, tags) = extract_tags_and_genres(&doc);
    let (authors, artists) = extract_creators(&doc);
    let mut manga = Manga::minimal(
        page.final_url.clone(),
        SiteId::generic(host.to_owned()),
        title,
        cover,
        chapters,
    );
    manga.description = extract_description(&doc);
    manga.genres = genres;
    manga.tags = tags;
    manga.authors = authors;
    manga.artists = artists;
    manga.status = extract_status(&doc);
    manga
}

fn derive_chapter_title_from_doc(doc: &Html, url: &Url) -> String {
    extract_title(doc).unwrap_or_else(|| fallback_chapter_title(url))
}

fn fallback_chapter_title(url: &Url) -> String {
    extract_chapter_number(url.path()).map_or_else(
        || "Chapter".to_owned(),
        |n| format!("Chapter {}", format_chapter_num(n)),
    )
}

fn empty_analysis() -> PageAnalysis {
    PageAnalysis {
        page_kind: UrlKind::ChapterPage,
        confidence: 0.5,
        signals: Vec::new(),
        js_shell_detected: false,
        canvas_or_scramble_detected: false,
        access_gate: None,
        non_json_api_payload: false,
        metadata: crate::detect::PageMetadataHints::default(),
    }
}

fn map_tier3_error(
    err: ScrapeError,
    target_url: &Url,
    prior_analysis: &PageAnalysis,
    report: &SourceDiagnosticReport,
) -> ScrapeError {
    match err {
        ScrapeError::Headless(msg) => {
            let code =
                if prior_analysis.js_shell_detected || prior_analysis.canvas_or_scramble_detected {
                    SourceErrorCode::BrowserEngineUnavailable
                } else {
                    SourceErrorCode::SourceDetectionFailed
                };
            ScrapeError::classified(ClassifiedFailureDetail {
                code,
                url: redact_url_for_diagnostics(target_url.as_str()),
                host: target_url.host_str().map(str::to_owned),
                status: report.http_status,
                stage: "tier3_browser".to_owned(),
                detail: msg,
                evidence: prior_analysis.signals.clone(),
            })
        }
        other => other,
    }
}

fn inspect_fetched_page_doc(
    submitted: &Url,
    page: &FetchedPage,
    doc: &Html,
    http: &HttpClient,
) -> PageAnalysis {
    let session = if http.has_session_cookies_for(&page.final_url) {
        SessionPresence::WithCookies
    } else {
        SessionPresence::NoCookies
    };
    analyze_html_page(PageInspectInput {
        submitted_url: submitted,
        final_url: &page.final_url,
        status: page.status,
        content_type: page.content_type.as_deref(),
        html: &page.html,
        doc,
        session,
    })
}

fn record_fetched_page_meta(page: &FetchedPage, report: &mut SourceDiagnosticReport) {
    report.final_url = Some(redact_url_for_diagnostics(page.final_url.as_str()));
    report.http_status = Some(page.status);
    report.content_type.clone_from(&page.content_type);
    report.response_bytes = Some(page.response_bytes);
    if let Some(host) = page.final_url.host_str() {
        report.domain = Some(normalize_host_key(host));
    }
}

fn apply_analysis_to_report(analysis: &PageAnalysis, report: &mut SourceDiagnosticReport) {
    report.detected_page_type = analysis.page_kind;
    report.detection_confidence = analysis.confidence;
    for sig in &analysis.signals {
        if !report.evidence.contains(sig) {
            report.evidence.push(sig.clone());
        }
    }
}

fn record_trace(
    report: &mut SourceDiagnosticReport,
    strategy: ExtractionStrategyKind,
    tag: Option<&str>,
    outcome: &str,
    candidates_found: usize,
    validated_count: usize,
    timer: Instant,
) {
    report.strategies_attempted.push(StrategyAttemptTrace {
        strategy,
        adapter_id: tag.map(str::to_owned),
        outcome: outcome.to_owned(),
        candidates_found,
        validated_count,
        duration_ms: elapsed_ms(timer),
    });
}

fn check_static_terminal_outcome(
    page: &FetchedPage,
    analysis: &PageAnalysis,
    headless_policy: HeadlessPolicy,
    raw_url: &str,
    pre: &PreFetchClassification,
    report: SourceDiagnosticReport,
) -> Option<Box<(ScrapeError, RecognitionDiagnostic)>> {
    if analysis.page_kind == UrlKind::NotAComicPage
        && !analysis.js_shell_detected
        && !analysis.canvas_or_scramble_detected
    {
        let err = ScrapeError::classified(ClassifiedFailureDetail {
            code: SourceErrorCode::NotAComicPage,
            url: redact_url_for_diagnostics(page.final_url.as_str()),
            host: page.final_url.host_str().map(str::to_owned),
            status: Some(page.status),
            stage: "source_detection".to_owned(),
            detail: "fetched page appears to be general web content rather than a comic page"
                .to_owned(),
            evidence: analysis.signals.clone(),
        });
        return Some(finalize_resolve_failure(
            err,
            raw_url,
            &page.final_url,
            pre,
            "source_detection",
            report,
        ));
    }

    if headless_policy == HeadlessPolicy::Disabled {
        let code = if analysis.js_shell_detected || analysis.canvas_or_scramble_detected {
            SourceErrorCode::JavascriptRenderRequired
        } else if analysis.page_kind == UrlKind::ChapterPage {
            SourceErrorCode::ChapterContentNotLoaded
        } else {
            SourceErrorCode::SourceDetectionFailed
        };
        let err = ScrapeError::classified(ClassifiedFailureDetail {
            code,
            url: redact_url_for_diagnostics(page.final_url.as_str()),
            host: page.final_url.host_str().map(str::to_owned),
            status: Some(page.status),
            stage: "static_extraction".to_owned(),
            detail: format!("static extraction failed ({code:?}) on {}", page.final_url),
            evidence: analysis.signals.clone(),
        });
        return Some(finalize_resolve_failure(
            err,
            raw_url,
            &page.final_url,
            pre,
            "static_extraction",
            report,
        ));
    }

    None
}

fn url_eq_ignore_trailing_slash(a: &Url, b: &Url) -> bool {
    a.as_str().trim_end_matches('/') == b.as_str().trim_end_matches('/')
}

async fn finish_sync_resolve(
    http: &HttpClient,
    outcome: SyncResolveOutcome,
    profile: Option<&SiteProfile>,
    submitted_url: &Url,
    report: &mut SourceDiagnosticReport,
) -> (Resolved, ExtractionStrategyKind, Option<Chapter>) {
    match outcome {
        SyncResolveOutcome::Resolved { resolved, strategy } => (resolved, strategy, None),
        SyncResolveOutcome::Chapter {
            chapter,
            host,
            strategy,
        } => {
            let cached_chapter = (*chapter).clone();
            let resolved =
                resolve_chapter_with_parent(http, *chapter, &host, profile, submitted_url, report)
                    .await;
            (resolved, strategy, Some(cached_chapter))
        }
    }
}

fn match_chapter_in_parent(
    manga: Manga,
    chapter_url: &Url,
    submitted_url: &Url,
    fallback: ChapterRef,
) -> Resolved {
    let matched = manga
        .chapters
        .iter()
        .find(|c| {
            url_eq_ignore_trailing_slash(&c.url, chapter_url)
                || url_eq_ignore_trailing_slash(&c.url, submitted_url)
        })
        .cloned()
        .unwrap_or(fallback);
    Resolved::Chapter {
        manga: Box::new(manga),
        at: Box::new(matched),
    }
}

async fn resolve_chapter_with_parent(
    http: &HttpClient,
    chapter: Chapter,
    host: &str,
    profile: Option<&SiteProfile>,
    submitted_url: &Url,
    report: &mut SourceDiagnosticReport,
) -> Resolved {
    let ch_ref = ChapterRef::simple(
        chapter.url.clone(),
        chapter.name.clone(),
        extract_chapter_number(&chapter.name)
            .or_else(|| extract_chapter_number(chapter.url.path())),
    );
    let mut parent_meta_fallback: Option<Manga> = None;

    if let Some(manga_url) = chapter.manga_url.as_ref() {
        if let Some(p) = profile
            && !p.stale
            && let Some(detail_api) = p.api_template.as_ref().and_then(|a| a.detail.as_ref())
            && let Ok(manga) = execute_detail_api_template(http, manga_url, detail_api, p).await
            && !manga.chapters.is_empty()
        {
            return match_chapter_in_parent(manga, &chapter.url, submitted_url, ch_ref);
        }

        match http.fetch_html(manga_url).await {
            Ok(parent_page) => {
                let mut resolved_parent =
                    GenericSource::parse_manga_html(&parent_page.html, &parent_page.final_url).ok();

                if resolved_parent.is_none()
                    && let Some(p) = profile
                    && !p.stale
                    && let Some(ch_sel) = p.selectors.chapter_link.as_deref()
                {
                    let doc = Html::parse_document(&parent_page.html);
                    let base = effective_base_url(&doc, &parent_page.final_url);
                    let chapters = extract_chapters_with_selector(&doc, &base, ch_sel);
                    if !chapters.is_empty() {
                        resolved_parent = Some(build_manga_from_ajax(&parent_page, host, chapters));
                    }
                }

                if resolved_parent.is_none()
                    && (parent_page.html.contains("wp-manga")
                        || parent_page.html.contains("wp-content/themes/madara"))
                {
                    let ajax_chaps =
                        fetch_madara_chapters_ajax(http, &parent_page.final_url, &parent_page.html)
                            .await;
                    if !ajax_chaps.is_empty() {
                        resolved_parent =
                            Some(build_manga_from_ajax(&parent_page, host, ajax_chaps));
                    }
                }

                if let Some(manga) = resolved_parent {
                    return match_chapter_in_parent(manga, &chapter.url, submitted_url, ch_ref);
                }

                // Preserve parent page title, cover, and metadata even when chapter list failed to parse.
                parent_meta_fallback = Some(build_manga_from_ajax(
                    &parent_page,
                    host,
                    vec![ch_ref.clone()],
                ));
                report
                    .evidence
                    .push("parent_series_page_lacked_chapter_list".to_owned());
            }
            Err(err) => {
                report
                    .evidence
                    .push(format!("parent_series_fetch_skipped: {err}"));
            }
        }
    }

    let fallback_manga = parent_meta_fallback.unwrap_or_else(|| {
        Manga::minimal(
            chapter.manga_url.unwrap_or_else(|| chapter.url.clone()),
            SiteId::generic(host),
            chapter.name.clone(),
            None,
            vec![ch_ref.clone()],
        )
    });
    Resolved::Chapter {
        manga: Box::new(fallback_manga),
        at: Box::new(ch_ref),
    }
}

fn classified_api_format(url: &Url, content_type: Option<&str>, status: u16) -> ScrapeError {
    ScrapeError::classified(ClassifiedFailureDetail {
        code: SourceErrorCode::UnsupportedApiFormat,
        url: redact_url_for_diagnostics(url.as_str()),
        host: url.host_str().map(str::to_owned),
        status: Some(status),
        stage: "api_decoding".to_owned(),
        detail: format!(
            "unsupported response format '{}' at {}",
            content_type.unwrap_or("binary/unknown"),
            url
        ),
        evidence: vec![format!(
            "content_type={}",
            content_type.unwrap_or("unknown")
        )],
    })
}

fn access_gate_error(
    gate: AccessGateKind,
    url: &Url,
    status: Option<u16>,
    signals: &[String],
) -> ScrapeError {
    let code = match gate {
        AccessGateKind::Verification => SourceErrorCode::VerificationRequired,
        AccessGateKind::LoginRequired => SourceErrorCode::LoginRequired,
        AccessGateKind::SessionExpired => SourceErrorCode::SessionExpired,
        AccessGateKind::Paywall => SourceErrorCode::PaywallOrSubscriptionRequired,
        AccessGateKind::GeoRestriction => SourceErrorCode::GeoRestriction,
        AccessGateKind::DrmProtected => SourceErrorCode::DrmProtectedContent,
        AccessGateKind::ExtractionNotPermitted => SourceErrorCode::ExtractionNotPermitted,
    };
    ScrapeError::classified(ClassifiedFailureDetail {
        code,
        url: redact_url_for_diagnostics(url.as_str()),
        host: url.host_str().map(str::to_owned),
        status,
        stage: "access_gate_detection".to_owned(),
        detail: format!("access gate detected ({code:?}) at {url}"),
        evidence: signals.to_vec(),
    })
}

fn classify_unresolved_code(analysis: &PageAnalysis) -> SourceErrorCode {
    if analysis.page_kind == UrlKind::NotAComicPage {
        SourceErrorCode::NotAComicPage
    } else if analysis.page_kind == UrlKind::ChapterPage {
        SourceErrorCode::ChapterContentNotLoaded
    } else {
        SourceErrorCode::SourceDetectionFailed
    }
}

fn classify_chapter_failure_code(
    analysis: &PageAnalysis,
    report: &SourceDiagnosticReport,
) -> SourceErrorCode {
    if analysis.page_kind == UrlKind::NotAComicPage {
        SourceErrorCode::NotAComicPage
    } else if report.image_candidates_count > 0 && report.validated_images_count == 0 {
        SourceErrorCode::ImageSourceChanged
    } else {
        SourceErrorCode::ChapterContentNotLoaded
    }
}

fn finalize_resolve_failure(
    err: ScrapeError,
    raw_url: &str,
    resolved_url: &Url,
    pre: &PreFetchClassification,
    stage: &str,
    mut report: SourceDiagnosticReport,
) -> Box<(ScrapeError, RecognitionDiagnostic)> {
    let browser_avail = if matches!(
        err,
        ScrapeError::InvalidUrl(_) | ScrapeError::DisallowedHost(_)
    ) {
        BrowserFallbackAvailability::Unavailable
    } else {
        BrowserFallbackAvailability::Available
    };
    report.apply_failure(err.error_code(), stage, browser_avail);

    let mut diag = diagnostic_from_error(
        &err,
        raw_url,
        Some(resolved_url),
        report.detected_page_type,
        report.domain.as_deref().or(Some(&pre.website)),
        Some("adaptive"),
        stage,
    );
    diag.confidence = report.detection_confidence;
    diag.report = Some(report);
    Box::new((err, diag))
}

fn image_url_rejected(
    raw_url: &str,
    pre: &PreFetchClassification,
) -> Box<(ScrapeError, RecognitionDiagnostic)> {
    let err = ScrapeError::classified(ClassifiedFailureDetail {
        code: SourceErrorCode::UnsupportedWebsite,
        url: redact_url_for_diagnostics(pre.normalized_url.as_str()),
        host: pre.normalized_url.host_str().map(str::to_owned),
        status: None,
        stage: "url_classification".to_owned(),
        detail: "direct image URLs are not manga or chapter pages".to_owned(),
        evidence: vec!["url_kind=IMAGE_URL".to_owned()],
    });
    let report =
        SourceDiagnosticReport::start(raw_url.trim(), UrlKind::ImageUrl, Some(pre.website.clone()));
    finalize_resolve_failure(
        err,
        raw_url,
        &pre.normalized_url,
        pre,
        "url_classification",
        report,
    )
}

fn build_success_diagnostic(
    raw_url: &str,
    resolved: &Resolved,
    pre: &PreFetchClassification,
    engine_tag: &str,
    mut report: SourceDiagnosticReport,
) -> RecognitionDiagnostic {
    let (status, url_kind, resolved_url) = match resolved {
        Resolved::Manga(m) => (
            RecognitionStatus::MangaIdentified,
            UrlKind::MangaDetail,
            m.url.as_str().to_owned(),
        ),
        Resolved::Chapter { at, .. } => (
            RecognitionStatus::ChapterIdentified,
            UrlKind::ChapterPage,
            at.url.as_str().to_owned(),
        ),
        Resolved::Catalog(c) => (
            if c.url_kind == UrlKind::SearchPage {
                RecognitionStatus::SearchResultsExtracted
            } else {
                RecognitionStatus::CatalogIdentified
            },
            c.url_kind,
            c.url.as_str().to_owned(),
        ),
    };
    report.detected_page_type = url_kind;
    report.final_url = Some(redact_url_for_diagnostics(&resolved_url));
    report.adapter_name = Some(engine_tag.to_owned());
    let confidence = report
        .extraction_confidence
        .max(report.detection_confidence);
    debug!(
        ?status,
        ?url_kind,
        engine = engine_tag,
        "adaptive resolution succeeded"
    );

    RecognitionDiagnostic {
        status,
        url_kind,
        website: report.domain.clone().or_else(|| Some(pre.website.clone())),
        adapter: Some(engine_tag.to_owned()),
        submitted_url: redact_url_for_diagnostics(raw_url.trim()),
        resolved_url: Some(redact_url_for_diagnostics(&resolved_url)),
        stage: "completed".to_owned(),
        http_status: report.http_status,
        detail: format!("Resolved via Adaptive Source Engine ({engine_tag})"),
        suggested_action: None,
        confidence,
        report: Some(report),
        timestamp_unix: now_unix_secs(),
    }
}

fn status_from_scrape_error(err: &ScrapeError) -> Option<u16> {
    match err {
        ScrapeError::HttpStatus { status, .. } | ScrapeError::AccessRestricted { status, .. } => {
            Some(*status)
        }
        ScrapeError::ApiFailure { status, .. } => *status,
        ScrapeError::RateLimited { .. } => Some(429),
        ScrapeError::Blocked { .. } => Some(403),
        ScrapeError::Classified(c) => c.status,
        _ => None,
    }
}

fn elapsed_ms(timer: Instant) -> u64 {
    u64::try_from(timer.elapsed().as_millis()).unwrap_or(u64::MAX)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn xhr_api_template_synthesis_parameterizes_host_and_chapter_token() {
        let page_url =
            Url::parse("https://reader.example.org/manga/my-series/chapter-98421").expect("url");
        let api_url = Url::parse("https://reader.example.org/api/v2/chapters/chapter-98421/pages")
            .expect("api url");
        let captured = vec![CapturedXhrJson {
            url: api_url,
            method: "GET".to_owned(),
            status: 200,
            headers: BTreeMap::from([
                ("X-Requested-With".to_owned(), "XMLHttpRequest".to_owned()),
                ("Cookie".to_owned(), "session=secret".to_owned()),
            ]),
            body: r#"{"data":{"pages":[{"url":"https://cdn.example.org/p1.webp"},{"url":"https://cdn.example.org/p2.webp"}]}}"#.to_owned(),
        }];

        let XhrChapterExtraction {
            chapter,
            api_template: tmpl_opt,
            safe_headers,
            ..
        } = try_extract_chapter_from_captured_xhr(&captured, &page_url)
            .expect("must synthesize replayable chapter API template from XHR JSON");
        let tmpl = tmpl_opt.expect("GET endpoint with shared chapter token must yield template");
        assert_eq!(chapter.images.len(), 2, "must extract both pages");
        assert_eq!(
            tmpl.url_template, "https://{host}/api/v2/chapters/{id}/pages",
            "host and chapter token must be parameterized for mirror reuse"
        );
        assert_eq!(
            tmpl.items_pointer.as_deref(),
            Some("/data/pages"),
            "must capture exact RFC 6901 JSON pointer"
        );
        assert!(
            !safe_headers.contains_key("Cookie"),
            "cookies must be stripped from learned headers"
        );

        let next_chapter_url =
            Url::parse("https://mirror-reader.net/manga/my-series/chapter-98422").expect("url");
        let instantiated = instantiate_api_template(&next_chapter_url, &tmpl)
            .expect("template must instantiate cleanly on mirror domain and new chapter ID");
        assert_eq!(
            instantiated.as_str(),
            "https://mirror-reader.net/api/v2/chapters/chapter-98422/pages",
            "mirror origin and new chapter ID must substitute accurately"
        );
    }

    #[test]
    fn canvas_cache_uri_is_deterministic_per_chapter_and_page() {
        let u = Url::parse("https://canvas.example.org/read/42").expect("url");
        let p0 = canvas_page_cache_uri(&u, 0);
        let p1 = canvas_page_cache_uri(&u, 1);
        assert!(
            p0.starts_with(CANVAS_CACHE_SCHEME_PREFIX),
            "canvas URI must use rtmaga-canvas:// scheme"
        );
        assert_ne!(p0, p1, "distinct page indices must yield distinct URIs");
        assert_eq!(
            p0,
            canvas_page_cache_uri(&u, 0),
            "same chapter + page must hash deterministically"
        );
    }

    #[test]
    fn synthesize_url_template_respects_boundaries_and_matches_multiple_series() {
        let page = Url::parse("https://reader.example.org/read/10").expect("page url");
        let api = Url::parse("https://cdn10.example.org/v10/chapter/10/images?limit=100")
            .expect("api url");
        let (tmpl, regex) =
            synthesize_url_template(&page, &api).expect("boundary token '10' must synthesize");
        assert_eq!(
            tmpl, "https://cdn10.example.org/v10/chapter/{id}/images?limit=100",
            "must replace only exact delimiter-bounded token without corrupting cdn10/v10/100"
        );
        assert_eq!(regex, "^/read/(?P<id>[^/?#]+)", "prefix regex must match");

        let series_a =
            Url::parse("https://reader.example.org/manga/series-alpha/ch-101").expect("series a");
        let series_api =
            Url::parse("https://reader.example.org/api/chapters/ch-101/pages").expect("api");
        let (tmpl_s, regex_s) =
            synthesize_url_template(&series_a, &series_api).expect("series template");
        let ep = ApiEndpointTemplate {
            method: "GET".to_owned(),
            url_template: tmpl_s,
            url_param_regex: Some(regex_s),
            ..ApiEndpointTemplate::default()
        };
        let series_b =
            Url::parse("https://reader.example.org/manga/completely-other-series/ch-202")
                .expect("series b");
        let inst = instantiate_api_template(&series_b, &ep)
            .expect("template learned on series A must instantiate cleanly on series B");
        assert_eq!(
            inst.as_str(),
            "https://reader.example.org/api/chapters/ch-202/pages",
            "multi-series template must resolve chapter ID on other series"
        );
    }

    #[test]
    fn xhr_manga_extracts_title_and_cover_from_json_and_rendered_html() {
        let page_url = Url::parse("https://spa.example.org/manga/starlight-blade").expect("url");
        let captured = vec![CapturedXhrJson {
            url: Url::parse("https://spa.example.org/api/manga/starlight-blade/chapters")
                .expect("api"),
            method: "GET".to_owned(),
            status: 200,
            headers: BTreeMap::new(),
            body: r#"{"title":"Starlight Blade","cover":"https://cdn.example.org/cover.webp","chapters":[{"url":"/read/1","name":"Chapter 1"}]}"#.to_owned(),
        }];
        let (manga, tmpl) = try_extract_manga_from_captured_xhr(&captured, &page_url, "")
            .expect("must extract manga from XHR JSON");
        assert_eq!(
            manga.title, "Starlight Blade",
            "must extract manga title from XHR JSON instead of host fallback"
        );
        assert_eq!(
            manga.cover.as_ref().map(Url::as_str),
            Some("https://cdn.example.org/cover.webp"),
            "must extract cover URL from XHR JSON"
        );
        assert!(tmpl.is_some(), "GET detail XHR must synthesize template");
    }
}
