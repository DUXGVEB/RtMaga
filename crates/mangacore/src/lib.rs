#![expect(
    clippy::missing_errors_doc,
    clippy::missing_panics_doc,
    reason = "internal workspace crate with concise APIs"
)]

pub mod catalog;
pub mod cms;
pub mod cover_engine;
pub mod diagnostics;
pub mod doh;
pub mod encoding;
pub mod error;
pub mod http;
pub mod mirrors;
pub mod model;
pub mod network_foundation;
pub mod parse;
pub mod profile;
pub mod recognize;
pub mod registry;
pub mod resolver;
pub mod signatures;
pub mod throttle;
pub mod tier3;
pub mod url_manga;

pub use catalog::parser::{
    discover_search_template, extract_chapter_number, looks_like_gallery_page, parse_catalog_html,
    rewrite_domain_override,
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
    network_provider_catalog, test_doh_config,
};
pub use error::{ClassifiedFailureDetail, ScrapeError};
pub use http::{
    CancellationToken, DomainProxyRule, DomainRuleAction, FetchedBytes, FetchedPage, HttpClient,
    HttpPolicy, ImageFetchOptions, ImageValidationMode, ProxyConfig, ProxyEndpoint, ProxyProtocol,
    ProxyTestResult, RequestPriority, normalize_url,
};
pub use mirrors::{
    MAX_MIRROR_COMPARE_SERIES, MIRROR_SUGGESTION_THRESHOLD, MirrorScoreResult, MirrorSignals,
    SeriesMirrorSample, compute_cover_dhash, dhash_similarity, normalize_mirror_slug,
    normalize_mirror_title, score_mirror_candidate_pair,
};
pub use model::{
    CatalogEntry, CatalogPage, Chapter, ChapterAccessState, ChapterRef, Manga, NavLink,
    PageCaptureKind, PageImage, PaginationInfo, Resolved, SiteId,
};
pub use network_foundation::{
    CacheTtlClass, ClearanceEntry, ClearanceStore, ConditionalFetchOutcome, DomainBaseline,
    FetchClassification, HostKey, HttpValidatorEntry, InMemoryValidatorStore, RobotsDirectives,
    classify_fetch_outcome, hash_url_key, parse_cache_control, parse_robots_txt,
    registrable_domain, resolve_and_normalize_href, unescape_script_url, url_comparison_key,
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
