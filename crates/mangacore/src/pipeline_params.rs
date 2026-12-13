// Copyright (c) 2025-2026 RtMaga (DUXGVEB). Source-available, not Open Source.
// See LICENSE and COPYRIGHT.md in the repository root for permitted uses and restrictions.

//! Centralized acquisition pipeline thresholds, timeouts, budgets, and versioning (P11, Part 17).
//!
//! All tunable heuristic constants are re-exported from one canonical module paired with
//! [`PIPELINE_VERSION`] so threshold updates are auditable and trigger automatic recipe
//! revalidation when incremented.

use std::time::Duration;

pub use crate::canvas_orchestrator::{
    A5_VERTICAL_OVERLAP_THRESHOLD, ALTERNATION_TOTAL_TIMEOUT, CANVAS_ADAPTER_TIMEOUT,
    CANVAS_PAGE_TIMEOUT, IMG8_CHALLENGE_TIMEOUT, IMG8_SESSION_TIMEOUT, MAX_CONCURRENT_CANVAS_READS,
    ROUND2_STABILITY_WAIT_MS,
};
pub use crate::catalog::SF8_COMPLETENESS_THRESHOLD;
pub use crate::compose::{MAX_COMPOSE_DIM, MAX_COMPOSE_OPS, MAX_COMPOSE_PIXELS};
pub use crate::diagnostics::{
    MAX_FAILURE_REPORT_BYTES, MAX_FAILURE_REPORTS, MAX_FAILURE_REPORTS_TOTAL_BYTES,
};
pub use crate::extract::sequence_probe::{
    CONSECUTIVE_404_STOP, MAX_SEQUENCE_PAGES, MAX_UP7_PARALLEL_WORKERS,
};
pub use crate::mirrors::{MAX_MIRROR_COMPARE_SERIES, MIRROR_SUGGESTION_THRESHOLD};
pub use crate::pipeline_filter::{
    UP6_INITIAL_RANGE_BYTES, UP6_JPEG_RETRY_RANGE_BYTES, UP6_PLACEHOLDER_REPEAT_THRESHOLD,
};
pub use crate::recipe::{PIPELINE_VERSION, RECIPE_DELETE_FAILURE_THRESHOLD};
pub use crate::signatures::{MAX_SIGNATURES_BYTES, SIGNATURES_SCHEMA_VERSION};
pub use crate::throttle::{DEFAULT_MAX_CONCURRENT_PER_HOST, DEFAULT_MIN_DOMAIN_INTERVAL_MS};
pub use crate::url_template::{MAX_SIGNED_URL_REACQUIRES, TEMPLATE_INVALIDATE_FAILURE_THRESHOLD};

/// Maximum acceptable chapter-list gap ratio (`5%`) before flagging `possibly_incomplete` (CF9).
pub const CF9_MAX_GAP_RATIO: f64 = 0.05;

/// Minimum chapter-list completeness ratio (`95%`) vs declared/expected total before flagging truncation (CF10).
pub const CF10_MIN_EXPECTED_COMPLETENESS: f64 = 0.95;

/// Maximum pagination overlap ratio (`90%`) between consecutive pages before halting loop (UP8).
pub const UP8_MAX_OVERLAP_RATIO: f64 = 0.90;

/// Consecutive low-yield pages (`< 2` new series) before terminating UP8 pagination walk.
pub const UP8_LOW_YIELD_STREAK_LIMIT: u32 = 3;

/// Maximum UP9 chapter API candidates tested per series page.
pub const UP9_MAX_API_CANDIDATES: usize = 5;

/// Default host-profile TTL before cheap revalidation (30 days = 720 hours).
pub const SITE_PROFILE_TTL: Duration = Duration::from_hours(720);

/// Default minimum required fixture pass ratio across the full acquisition benchmark suite (P11).
pub const P11_MIN_SUITE_PASS_RATIO: f64 = 0.90;

/// Immutable snapshot of active pipeline parameters for audit tests and Metric 12.7 correlation.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PipelineParametersSnapshot {
    /// Active monotonic acquisition pipeline version.
    pub pipeline_version: u32,
    /// SF8 card completeness threshold (`0.80`).
    pub sf8_completeness: f64,
    /// CF9 maximum gap ratio (`0.05`).
    pub cf9_max_gap_ratio: f64,
    /// UP8 infinite-loop overlap cutoff (`0.90`).
    pub up8_max_overlap_ratio: f64,
    /// Minimum domain request interval in milliseconds (`500` ms = max 2 req/s).
    pub min_domain_interval_ms: u64,
    /// Total 3-round alternation wall-clock cap in seconds (`60` s).
    pub alternation_timeout_secs: u64,
    /// Content-signal mirror suggestion score threshold (`0.80`).
    pub mirror_suggestion_threshold: f64,
    /// Maximum series sampled per source pair during mirror scoring (`20`).
    pub max_mirror_compare_series: usize,
}

/// Returns the current active [`PipelineParametersSnapshot`].
#[must_use]
pub const fn active_pipeline_parameters() -> PipelineParametersSnapshot {
    PipelineParametersSnapshot {
        pipeline_version: PIPELINE_VERSION,
        sf8_completeness: SF8_COMPLETENESS_THRESHOLD,
        cf9_max_gap_ratio: CF9_MAX_GAP_RATIO,
        up8_max_overlap_ratio: UP8_MAX_OVERLAP_RATIO,
        min_domain_interval_ms: DEFAULT_MIN_DOMAIN_INTERVAL_MS,
        alternation_timeout_secs: ALTERNATION_TOTAL_TIMEOUT.as_secs(),
        mirror_suggestion_threshold: MIRROR_SUGGESTION_THRESHOLD,
        max_mirror_compare_series: MAX_MIRROR_COMPARE_SERIES,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pipeline_parameters_are_within_documented_bounds() {
        let p = active_pipeline_parameters();
        assert_eq!(p.pipeline_version, 1);
        assert!((p.sf8_completeness - 0.80).abs() < f64::EPSILON);
        assert!((p.cf9_max_gap_ratio - 0.05).abs() < f64::EPSILON);
        assert!((p.up8_max_overlap_ratio - 0.90).abs() < f64::EPSILON);
        assert!(p.min_domain_interval_ms >= 500);
        assert_eq!(p.alternation_timeout_secs, 60);
        assert_eq!(p.max_mirror_compare_series, 20);
    }
}
