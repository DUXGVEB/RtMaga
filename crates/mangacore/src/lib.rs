// Copyright (c) 2025-2026 RtMaga (DUXGVEB). Source-available, not Open Source.
// See LICENSE and COPYRIGHT.md in the repository root for permitted uses and restrictions.

//! Domain-agnostic Adaptive Source Engine for `RtMaga`.
//!
//! `mangacore` has no dependency on Tauri or SQLite. Persistence ([`ProfileStore`]) and
//! platform Tier 3 browser runtimes ([`Tier3BrowserBackend`]) are injected via traits while
//! HTML/JSON extraction heuristics live as pure functions testable offline against fixtures.

#![warn(missing_docs)]

pub mod adaptive;
pub mod canvas_orchestrator;
pub mod catalog;
pub mod cms;
pub mod compose;
pub mod detect;
pub mod diagnostics;
pub mod doh;
pub mod encoding;
pub mod error;
pub mod extract;
pub mod http;
pub mod link_matcher;
pub mod mirrors;
pub mod model;
pub mod network_foundation;
pub mod parse;
pub mod pipeline_filter;
pub mod pipeline_params;
pub mod profile;
pub mod recipe;
pub mod recognize;
pub mod registry;
pub mod resolver;
pub mod signatures;
pub mod source;
pub mod throttle;
pub mod tier3;
pub mod url_template;

pub use adaptive::{AdaptiveSourceEngine, CANVAS_CACHE_SCHEME_PREFIX, canvas_page_cache_uri};
pub use canvas_orchestrator::{
    A5_VERTICAL_OVERLAP_THRESHOLD, ALTERNATION_TOTAL_TIMEOUT, AlternationRoundOutcome,
    AlternationRoundPlan, CANVAS_ADAPTER_PRIORITY, CANVAS_ADAPTER_TIMEOUT, CANVAS_PAGE_TIMEOUT,
    CanvasAdapterId, CanvasFrameSample, CvfRejectionReason, CvfScreenResult,
    IMG8_CHALLENGE_TIMEOUT, IMG8_SESSION_TIMEOUT, MAX_CONCURRENT_CANVAS_READS, OrchestrationResult,
    ROUND2_STABILITY_WAIT_MS, VerticalMediaSlot, resolve_mixed_vertical_slots_a5,
    run_canvas_or_mixed_orchestration, screen_canvas_frames_cvf,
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
    discover_landing_catalog_candidates, fetch_madara_chapters_ajax, is_root_landing_url,
    normalize_source_root,
};
pub use compose::{
    ComposeError, DrawRectOp, MAX_COMPOSE_DIM, MAX_COMPOSE_OPS, MAX_COMPOSE_PIXELS,
    compose_from_draw_ops, plan_vertical_canvas_bands,
};
pub use detect::{RenderKind, classify_render_kind_from_areas, detect_render_kind_static};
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
pub use extract::sequence_probe::{
    CONSECUTIVE_404_STOP, MAX_SEQUENCE_PAGES, MAX_UP7_PARALLEL_WORKERS, SequenceProbeResult,
    probe_l6_url_sequence, probe_l6_url_sequence_gallop, probe_l7_paginated_reader,
};
pub use http::{
    CancellationToken, DomainProxyRule, DomainRuleAction, FetchedBytes, FetchedPage, HttpClient,
    HttpPolicy, ImageFetchOptions, ImageValidationMode, ProxyConfig, ProxyEndpoint, ProxyProtocol,
    ProxyTestResult, RequestPriority, normalize_url,
};
pub use link_matcher::{
    UserQueryKind, classify_user_input, resolve_exact_from_source, rewrite_domain_override,
    within_edit_ratio,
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
    Soft404Reason, classify_fetch_outcome, detect_soft_404, hash_url_key, parse_cache_control,
    parse_robots_txt, probe_domain_baseline, registrable_domain, resolve_and_normalize_href,
    unescape_script_url, url_comparison_key,
};
pub use parse::chapter_pipeline::{
    ChapterApiPaginationMode, ChapterListQuality, ChapterOrderDirection, ChapterPipelineOutput,
    ChapterVersionGroup, ChapterVersionRef, IncrementalChapterDiff, PagedApiTemplate,
    assess_chapter_quality, decode_encoded_chapter_list, diff_incremental_chapter_refresh,
    discover_chapter_api_candidates_up9, extract_chapters_from_sitemap_or_feed,
    fetch_paged_chapter_api, merge_chapter_layers_cf14, run_chapter_pipeline_html,
    verify_id_only_belongs_to_series,
};
pub use parse::dates::parse_chapter_date_unix;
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
pub use pipeline_filter::{
    UP6_INITIAL_RANGE_BYTES, UP6_JPEG_RETRY_RANGE_BYTES, UP6_PLACEHOLDER_REPEAT_THRESHOLD,
    detect_repeated_placeholder_urls, filter_pages_with_up6_probes, first_16k_sha256,
    format_nfc_safe_segment, format_zero_padded_page_filename, is_nearly_solid_color_image,
    write_page_file_atomic,
};
pub use pipeline_params::{
    CF9_MAX_GAP_RATIO, CF10_MIN_EXPECTED_COMPLETENESS, P11_MIN_SUITE_PASS_RATIO,
    PipelineParametersSnapshot, SITE_PROFILE_TTL, UP8_LOW_YIELD_STREAK_LIMIT,
    UP8_MAX_OVERLAP_RATIO, UP9_MAX_API_CANDIDATES, active_pipeline_parameters,
};
pub use profile::{
    AdaptiveLayer, ApiEndpointTemplate, CatalogApiTemplate, DEFAULT_PROFILE_MAX_IN_FLIGHT,
    InMemoryProfileStore, LearnedApiTemplates, MAX_PROFILE_COOLDOWN_SECS,
    MAX_RELEARN_ATTEMPTS_PER_CYCLE, ProfileStore, ProfileStrategy, RefererPolicy, SiteProfile,
    SiteSelectors, SkeletonRole, compute_cooldown_secs, compute_dom_skeleton_hash,
    current_profile_ts, normalize_host_key, sanitize_safe_headers,
};
pub use recipe::{
    InMemoryRecipeStore, PIPELINE_VERSION, RECIPE_DELETE_FAILURE_THRESHOLD, Recipe, RecipeProbe,
    RecipeRenderKind, RecipeRules, RecipeStore, RecipeUrlKind, derive_url_path_template,
    evaluate_html_probes, evaluate_json_probes, normalize_host_scope, template_matches_url,
};
pub use recognize::{
    PreFetchClassification, RecognitionDiagnostic, RecognitionStatus, UrlKind,
    classify_normalized_url, classify_url_pre_fetch, diagnostic_from_error,
};
pub use registry::{HeadlessPolicy, Registry, ResolveFullOutput, default_tier3_backend};
pub use resolver::{
    CandidateOrigin, DetectedImageFormat, ImageHeaderInfo, ImageValidationError, RawImageCandidate,
    ResolvedImageCollection, inspect_image_bytes, inspect_image_header_prefix,
};
pub use signatures::{
    MAX_SIGNATURES_BYTES, MultilingualKeywords, SIGNATURES_SCHEMA_VERSION, SignatureEntry,
    SignatureKind, SignatureLoadError, SignaturePatterns, SignaturesFile, ValidatedSignatures,
    embedded_signatures, load_signatures_from_str,
};
pub use source::Source;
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
pub use url_template::{
    LearnedImageUrlTemplate, MAX_SIGNED_URL_REACQUIRES, TEMPLATE_INVALIDATE_FAILURE_THRESHOLD,
    TemplateValidationKind, TemplateValidationResult, download_signed_chapter_with_reacquire,
    has_expiring_signature, learn_template_from_two_chapters, synthesize_chapter_urls,
    validate_template_holdout_and_boundary,
};
