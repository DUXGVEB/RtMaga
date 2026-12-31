pub mod api_source;
pub mod canvas;
pub mod constants;
pub mod extractor;
pub mod image_filter;
pub mod jobs;
pub mod prefetch;
pub mod rule_cache;

pub use api_source::{
    API_USER_AGENT, ApiAdapterExtra, ApiAdapterKind, ApiAuthConfig, ApiCacheTtls, ApiChapterRef,
    ApiChapterResult, ApiPathPatterns, ApiSeriesResult, ApiSourceAdapter, ApiSourceError,
    ApiSourceLayer, Layer0ChapterOutcome, Layer0SeriesOutcome, LocalHostPolicy,
    MAX_PAGE_SERVER_TTL_SECS, MAX_RATE_LIMIT_RETRIES, RateLimitRule, RawApiSourceEntry,
    ValidatedApiSource, normalize_api_host, parse_retry_after_secs,
};

pub use prefetch::{
    ChapterReadiness, ChapterSlot, PrefetchAction, PrefetchWindowState, ReaderForegroundState,
};

pub use canvas::{
    ActiveCaptureClock, C1B_MINIMAL_HOOKS_JS, C1PipelineOutcome, C1bEligibilityDecision,
    C2BackgroundStatus, C2PassRequest, C2PassResult, C2StitchBand, CanvasCaptureMethod,
    CanvasChapterOutcome, CanvasDetectionResult, CanvasElementProbe, CanvasEncodingChoice,
    CanvasExtractionBackend, CanvasFailureReason, CanvasFrameOrigin, CanvasPassMode,
    CanvasPassRequest, CanvasPassResult, CanvasPositionKind, CanvasSliceRect, CapturedCanvasSlice,
    DocumentStartSupport, FailedCanvasItem, IframeBoundaryStatus, MixedPageItem,
    ReusedCanvasDeduplicator, ViewportCropRect, choose_canvas_encoding, classify_canvas_page,
    compute_c2_stitch_bands, compute_vertical_slices, compute_viewport_intersection,
    decide_c1b_eligibility, run_c1_and_c1b_stages, run_canvas_chapter_policy,
};
pub use jobs::{
    EnqueueOutcome, ExtractionJobKind, ExtractionJobState, ExtractionJobSummary,
    ExtractionQueuePlanner, JobQueueError, apply_monotonic_progress, has_sufficient_free_storage,
    make_chapter_key,
};

pub use extractor::{
    CanvasProbeSummary, ExtractionLayer, LAYER4_COLLECT_IMAGES_JS, NoopPipelineWebView,
    PipelineError, PipelineOutcome, PipelineWebViewBackend, RenderedPageSnapshot, RetryTiming,
    SavedChapterPage, build_canvas_hint_entry, discover_layer3_api_urls,
    extract_layer1_static_html, extract_layer2_embedded_data, extract_layer3_hidden_api,
    has_early_canvas_hint, run_chapter_image_pipeline, validate_decoded_image_bytes,
};
pub use image_filter::{
    CandidateSourceKind, ContainerScope, CoverCheckOutcome, PageMetadataHints,
    VisualImageCandidate, evaluate_cover_only, extract_page_metadata_hints,
    filter_and_order_candidates, normalize_compare_url,
};
pub use rule_cache::{
    CanvasMethodHint, InMemoryStructuralRuleStore, StructuralRuleEntry, StructuralRuleKey,
    StructuralRuleStore,
};
