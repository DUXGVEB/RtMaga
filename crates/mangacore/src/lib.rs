#![expect(
    clippy::missing_errors_doc,
    clippy::missing_panics_doc,
    reason = "internal workspace crate with concise APIs"
)]

pub mod ai_translate;
pub mod auth_session;
pub mod catalog;
pub mod cms;
pub mod cover_engine;
pub mod diagnostics;
pub mod doh;
pub mod encoding;
pub mod engine_tune;
pub mod error;
pub mod http;
pub mod model;
pub mod network_foundation;
pub mod parse;
pub mod pipeline;
pub mod profile;
pub mod recognize;
pub mod registry;
pub mod resolver;
pub mod signatures;
pub mod throttle;
pub mod tier3;
pub mod url_extension;
pub mod url_gate_manga;
pub mod url_gate_source;
pub mod url_manga;

pub fn warmup_static_parsers() {
    let _ = signatures::embedded_signatures();
    cms::warmup_cms_statics();
    catalog::parser::warmup_catalog_statics();
    parse::dom::warmup_dom_statics();
    parse::meta::warmup_meta_statics();
    parse::filters::warmup_filter_statics();
    parse::pagination::warmup_pagination_statics();
    http::warmup_http_statics();
}

pub use auth_session::{
    AuthSessionStore, ContentPresence, CookieSecurity, DEFAULT_LOGIN_SESSION_TTL_SECS,
    DomainMatchScope, HostAuthSession, HostAuthSessionSummary, LoginDetectionResult, LoginReason,
    ScopedCookieEntry, ScopedCookieJar, cookie_domain_matches, cookie_path_matches,
    detect_login_requirement, is_forbidden_storage_key, is_login_page_url, is_paywall_url,
    normalize_auth_domain, normalize_cookie_domain, parse_cookie_header_for_host,
    sanitize_storage_token, with_auth_sessions,
};
pub use catalog::parser::{
    discover_search_template, extract_chapter_number, fetch_rest_manga_v5_catalog_from_api,
    looks_like_gallery_page, parse_catalog_html, rewrite_domain_override,
    try_rest_manga_v5_catalog_fallback,
};
pub use catalog::{
    CardExtractionReport, CatalogApiMode, CatalogApiWalkConfig, CatalogCoverageReport,
    CatalogEntryPoints, CatalogMap, CatalogWalkResult, PaginationStopReason, ParsedSitemap,
    SF8_COMPLETENESS_THRESHOLD, discover_catalog_entry_points, discover_feed_links,
    extract_catalog_cards_sf, fetch_sitemap_series_urls, infer_declared_catalog_total,
    parse_rss_or_atom_feed, parse_sitemap_xml, union_catalog_coverage, walk_html_catalog_up8,
    walk_json_catalog_api_up8,
};
pub use cms::{
    CmsKind, SiteDetectionOutcome, SiteReachability, browse_or_filter_cms, browse_or_search_cms,
    browse_or_search_with_profile, detect_cms_from_html, detect_site_structure,
    discover_landing_catalog_candidates, is_root_landing_url, normalize_source_root,
};
pub use diagnostics::{
    AlternationRoundTrace, BrowserFallbackAvailability, ErrorCodeDescriptor,
    ExtractionStrategyKind, FailureAttemptTrace, FailureCategoryGroup, FailureReport,
    MAX_FAILURE_REPORT_BYTES, MAX_FAILURE_REPORTS, MAX_FAILURE_REPORTS_TOTAL_BYTES, ReasonCode,
    RecoveryActionKind, SourceDiagnosticReport, SourceErrorCode, StrategyAttemptTrace,
    describe_error_code, log_domain, log_domain_str, mask_url_secrets, redact_error_for_log,
    redact_url_for_diagnostics,
};
pub use doh::{
    DohConfig, DohProfileInfo, DohTestResult, NetworkProviderInfo, NetworkServiceType,
    build_doh_resolver, network_provider_catalog, test_doh_config,
};
pub use engine_tune::{
    CanvasDetectionInfo, DomainEngineRule, EngineKind, EnginePreviewDiff,
    EngineTuneValidationError, MangaExtractionSnapshot, MangaFilterSearchResult, MangaLevelPool,
    MangaTargetKind, PickedElementSample, PreviewChangeKind, PreviewImageItem, PreviewTextItem,
    RulePersistPolicy, SavedFilterRule, ScoredMangaCandidate, ScoredSourceCandidate,
    SourceCardSnapshot, SourceExtractionSnapshot, SourceFilterSearchResult, SourceLevelPool,
    SourceTargetKind, StoppedEngine, UrlHostPolicy, apply_manga_filter_rule, apply_manga_level,
    apply_source_filter_rule, apply_source_level, build_manga_level_pool, build_source_level_pool,
    catalog_page_from_snapshot, clamp_engine_level, compute_image_list_preview_diff,
    compute_manga_preview_diff, compute_source_preview_diff, detect_canvas_reading_area,
    extract_baseline_manga_snapshot, normalize_rule_domain, sanitize_picked_samples,
    search_manga_filter, search_source_filter, snapshot_from_catalog_page, validate_css_selector,
    validate_safe_http_url,
};
pub use error::{ClassifiedFailureDetail, ScrapeError};
pub use http::{
    CancellationToken, DomainProxyRule, DomainRuleAction, FetchedBytes, FetchedPage, HttpClient,
    HttpPolicy, ImageFetchOptions, ImageValidationMode, ProxyConfig, ProxyEndpoint, ProxyProtocol,
    ProxyTestResult, RequestPriority, normalize_url,
};
pub use model::{
    CatalogEntry, CatalogPage, Chapter, ChapterAccessState, ChapterRef, Manga, NavLink,
    PageCaptureKind, PageImage, PaginationInfo, Resolved, SiteId,
};
pub use network_foundation::{
    CacheTtlClass, ClearanceEntry, ClearanceStore, ConditionalFetchOutcome, DomainBaseline,
    FetchClassification, HostKey, HttpValidatorEntry, InMemoryValidatorStore, RobotsDirectives,
    classify_fetch_outcome, hash_url_key, is_same_origin_domain_host, parse_cache_control,
    parse_robots_txt, registrable_domain, resolve_and_normalize_href, unescape_script_url,
    url_comparison_key,
};
pub use parse::filters::{
    CatalogFilterQuery, FilterAxis, FilterAxisKind, FilterOptionItem, FilterTagOption,
    SiteFilterSchema, UnhandledFilterMask, UpdatedWithinFilter, build_filtered_catalog_url,
    estimate_age_hours_from_label, extract_generic_filter_schema, filter_entries_client_side,
    merge_filter_schemas,
};
pub use parse::meta::{sanitize_tag_label, sanitize_tag_list};
pub use parse::pagination::{
    apply_page_to_template, extract_page_number_from_url, extract_universal_pagination,
    template_from_numbered_url,
};
pub use parse::taxonomy::{
    FormControlKind, FormControlOption, FormFilterControl, FormFilterSpec, SeriesTagsResult,
    TaxonomyDiscovery, TaxonomyTemplate, TaxonomyTerm, discover_get_filter_forms,
    discover_opensearch_link, discover_taxonomy_links_and_template, extract_series_tags_v2,
    normalize_tag_for_matching, parse_opensearch_xml, validate_effective_filter_controls,
};
pub use profile::{
    AdaptiveLayer, ApiEndpointTemplate, CatalogApiTemplate, DEFAULT_PROFILE_MAX_IN_FLIGHT,
    InMemoryProfileStore, LearnedApiTemplates, MAX_PROFILE_COOLDOWN_SECS,
    MAX_RELEARN_ATTEMPTS_PER_CYCLE, ProfileStore, ProfileStrategy, RefererPolicy, SiteProfile,
    SiteSelectors, SkeletonRole, compute_cooldown_secs, compute_dom_skeleton_hash,
    current_profile_ts, normalize_host_key, sanitize_safe_headers,
};
pub use recognize::{
    PreFetchClassification, RecognitionDiagnostic, RecognitionStatus, UrlKind,
    classify_normalized_url, classify_url_pre_fetch, diagnostic_from_error,
};
pub use registry::{HeadlessPolicy, Registry, default_tier3_backend};
pub use resolver::{
    CandidateOrigin, DetectedImageFormat, ImageHeaderInfo, ImageValidationError, RawImageCandidate,
    ResolvedImageCollection, inspect_image_bytes, inspect_image_header_prefix,
};
pub use signatures::{
    MAX_SIGNATURES_BYTES, SIGNATURES_SCHEMA_VERSION, SignatureEntry, SignatureKind,
    SignatureLoadError, SignaturePatterns, SignaturesFile, ValidatedSignatures,
    embedded_signatures, load_signatures_from_str,
};
pub use throttle::{
    BandwidthLimiter, DEFAULT_MAX_CONCURRENT_PER_HOST, DEFAULT_MIN_DOMAIN_INTERVAL_MS,
    HostConcurrencyLimiter, HostRateLimiter, MAX_SPEED_LIMIT_KBPS,
};
pub use tier3::{
    CapturedXhrJson, InteractiveSessionMode, MAX_CANVAS_PAGE_BYTES, MAX_CAPTURED_XHR_BYTES,
    MAX_CAPTURED_XHR_ENTRIES, NoopTier3Backend, NullPageSink, StreamedCanvasPage,
    TIER3_EXTRACT_TIMEOUT, TIER3_HARD_TIMEOUT, TIER3_XHR_HOOK_JS, Tier3BrowserBackend, Tier3Mode,
    Tier3Output, Tier3PageSink, Tier3Request, should_abort_tier3_resource,
};
pub use url_extension::{
    ExtensionFormatKind, ExtractedExtensionSource, MAX_AMBIGUOUS_PROBE_BYTES,
    MAX_DECOMPRESSED_INDEX_BYTES, MAX_EXTRACTED_SOURCES, MAX_INDEX_BYTES,
    MAX_REPO_PROBE_CANDIDATES, MAX_SINGLE_TEXT_FILE_BYTES, MAX_SUB_INDEX_HOPS,
    ParsedExtensionPayload, UrlExtensionError, UrlRouteDecision, classify_source_bar_url,
    deduplicate_extracted_sources, discover_index_urls_from_html, github_repo_probe_urls,
    infer_repo_label_from_url, parse_extension_bytes, repo_probe_urls, rewrite_code_host_to_raw,
    sibling_index_probe_urls, unwrap_embedded_extension_url,
};
pub use url_manga::fetch_series_chapters_webview_fast;
pub use url_manga::update_check::{
    ChapterOrderHint, ConditionalFetchResult, ConditionalHtmlResult, FastHtmlChaptersOutcome,
    UpdateAdapterKind, UpdateErrorKind, classify_update_error, detect_chapter_order,
    fetch_chapters_fast_html, fetch_html_conditional, filter_incremental_new_chapters,
    parse_rest_v5_feed_chapters, should_skip_by_adaptive_cadence,
    try_rest_manga_v5_series_feed_fast,
};
