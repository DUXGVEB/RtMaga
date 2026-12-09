// Copyright (c) 2025-2026 RtMaga (DUXGVEB). Source-available, not Open Source.
// See LICENSE and COPYRIGHT.md in the repository root for permitted uses and restrictions.

//! Domain-agnostic Adaptive Source Engine for `RtMaga`.
//!
//! `mangacore` has no dependency on Tauri or SQLite. Persistence ([`ProfileStore`]) and
//! platform Tier 3 browser runtimes ([`Tier3BrowserBackend`]) are injected via traits while
//! HTML/JSON extraction heuristics live as pure functions testable offline against fixtures.

#![warn(missing_docs)]

pub mod adaptive;
pub mod cms;
pub mod descramble;
pub mod detect;
pub mod diagnostics;
pub mod doh;
pub mod encoding;
pub mod error;
pub mod extract;
pub mod http;
pub mod link_matcher;
pub mod model;
pub mod parse;
pub mod pipeline_filter;
pub mod profile;
pub mod recognize;
pub mod registry;
pub mod resolver;
pub mod source;
pub mod throttle;
pub mod tier3;
pub mod url_template;

pub use adaptive::{AdaptiveSourceEngine, CANVAS_CACHE_SCHEME_PREFIX, canvas_page_cache_uri};
pub use cms::{
    CmsKind, SiteDetectionOutcome, SiteReachability, TRUYENQQ_MIRROR_URLS, browse_or_filter_cms,
    browse_or_search_cms, browse_or_search_with_profile, detect_cms_from_html,
    detect_site_structure, discover_landing_catalog_candidates, fetch_madara_chapters_ajax,
    is_root_landing_url, is_truyenqq_host, normalize_source_root,
};
pub use descramble::{
    DescrambledImage, decode_hex_key, descramble_image, invert_permutation,
    parse_comici_tile_order, scramble_image_for_spec, seeded_tile_order,
};
pub use diagnostics::{
    BrowserFallbackAvailability, ErrorCodeDescriptor, ExtractionStrategyKind, FailureCategoryGroup,
    RecoveryActionKind, SourceDiagnosticReport, SourceErrorCode, StrategyAttemptTrace,
    describe_error_code, redact_url_for_diagnostics,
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
pub use link_matcher::{
    UserQueryKind, classify_user_input, resolve_exact_from_source, rewrite_domain_override,
    within_edit_ratio,
};
pub use model::{
    CatalogEntry, CatalogPage, Chapter, ChapterAccessState, ChapterRef, DescrambleSpec, Manga,
    NavLink, PageCaptureKind, PageImage, PaginationInfo, Resolved, SiteId,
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
pub use registry::{HeadlessPolicy, Registry, ResolveFullOutput, default_tier3_backend};
pub use resolver::{
    CandidateOrigin, DetectedImageFormat, ImageHeaderInfo, ImageValidationError, RawImageCandidate,
    ResolvedImageCollection, inspect_image_bytes,
};
pub use source::Source;
pub use throttle::{BandwidthLimiter, MAX_SPEED_LIMIT_KBPS};
pub use tier3::{
    CapturedXhrJson, InteractiveSessionMode, MAX_CANVAS_PAGE_BYTES, MAX_CAPTURED_XHR_BYTES,
    MAX_CAPTURED_XHR_ENTRIES, NoopTier3Backend, NullPageSink, StreamedCanvasPage,
    TIER3_EXTRACT_TIMEOUT, TIER3_HARD_TIMEOUT, TIER3_XHR_HOOK_JS, Tier3BrowserBackend, Tier3Mode,
    Tier3Output, Tier3PageSink, Tier3Request, should_abort_tier3_resource,
};
