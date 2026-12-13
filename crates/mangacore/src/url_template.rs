// Copyright (c) 2025-2026 RtMaga (DUXGVEB). Source-available, not Open Source.
// See LICENSE and COPYRIGHT.md in the repository root for permitted uses and restrictions.

//! Cross-chapter image URL template learning and expiring signature/token detection.

use serde::{Deserialize, Serialize};
use url::Url;

use crate::http::HttpClient;
use crate::network_foundation::{DomainBaseline, detect_soft_404};
use crate::resolver::inspect_image_header_prefix;

/// Maximum consecutive validation failures before invalidating a learned URL template (UP5).
pub const TEMPLATE_INVALIDATE_FAILURE_THRESHOLD: u8 = 2;

/// Maximum number of mid-chapter re-acquisitions permitted for expiring signed URLs (13.7).
pub const MAX_SIGNED_URL_REACQUIRES: u8 = 2;

/// Target kind controlling UP5 hold-out acceptance threshold (`1.0` for images, `0.9` for chapters).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub enum TemplateValidationKind {
    /// Page image URL template — requires 100% (`1.0`) pass confidence + strict boundary failures.
    Image,
    /// Chapter URL template — requires >= 90% (`0.9`) pass confidence + strict boundary failures.
    Chapter,
}

impl TemplateValidationKind {
    /// Minimum required confidence ratio for acceptance.
    #[must_use]
    pub const fn min_confidence(self) -> f32 {
        match self {
            Self::Image => 1.0,
            Self::Chapter => 0.9,
        }
    }
}

/// Result of UP5 hold-out + lower/upper boundary validation on a [`LearnedImageUrlTemplate`].
#[derive(Debug, Clone, PartialEq)]
pub struct TemplateValidationResult {
    /// Ratio of passed hold-out + boundary checks (`0.0..=1.0`).
    pub confidence: f32,
    /// Number of held-out indices verified as valid.
    pub holdout_passed: usize,
    /// Total held-out indices tested (must be >= 3 to accept).
    pub holdout_total: usize,
    /// `true` when below-start boundary (`start - 1` / `0`) failed as expected.
    pub boundary_below_rejected: bool,
    /// `true` when above-end boundary (`last_valid + 1`) failed as expected.
    pub boundary_above_rejected: bool,
    /// `true` when >= 3 hold-outs tested, both boundaries rejected, and `confidence >= threshold`.
    pub accepted: bool,
}

/// Learned URL pattern inferred by comparing two chapters of the same series.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LearnedImageUrlTemplate {
    /// URL prefix before the varying chapter segment.
    pub prefix_before_chapter: String,
    /// Separator between the chapter segment and the numeric page index.
    pub sep_between_chapter_and_page: String,
    /// Suffix after the numeric page index (typically `.jpg` or `.webp`).
    pub suffix_after_page: String,
    /// Zero-padding width of the page index (`1` for `1.jpg`, `3` for `001.jpg`).
    pub page_zero_pad: u8,
    /// Starting page index (usually `0` or `1`).
    pub start_index: u32,
    /// File extension without dot (e.g. `"jpg"`, `"webp"`).
    pub extension: String,
    /// Sample chapter key from the first learned chapter.
    pub sample_chapter_key: String,
    /// Sample page URLs from the first learned chapter.
    pub sample_chapter_page_urls: Vec<String>,
    /// Last UP5 validation confidence (`0.0..=1.0`).
    #[serde(default)]
    pub confidence: f32,
    /// Consecutive runtime validation failures; invalidated when `>= 2` (UP5).
    #[serde(default)]
    pub consecutive_failures: u8,
}

impl LearnedImageUrlTemplate {
    /// Synthesizes a single concrete URL for `(chapter_key, index)`.
    #[must_use]
    pub fn synthesize_index(&self, chapter_key: &str, index: u32) -> Option<Url> {
        let width = usize::from(self.page_zero_pad.max(1));
        let formatted_num = format!("{index:0width$}");
        let raw = format!(
            "{}{}{}{}{}",
            self.prefix_before_chapter,
            chapter_key,
            self.sep_between_chapter_and_page,
            formatted_num,
            self.suffix_after_page
        );
        Url::parse(&raw).ok()
    }

    /// Records a runtime validation failure and returns `true` when the template must be
    /// invalidated (`consecutive_failures >= 2`).
    pub const fn record_failure(&mut self) -> bool {
        self.consecutive_failures = self.consecutive_failures.saturating_add(1);
        self.consecutive_failures >= TEMPLATE_INVALIDATE_FAILURE_THRESHOLD
    }

    /// Resets the consecutive-failure streak after a successful reuse.
    pub const fn record_success(&mut self) {
        self.consecutive_failures = 0;
    }
}

/// Returns `true` when `url` carries expiring signature/token query parameters.
///
/// Domains with signed URLs must disable URL template learning and fetch fresh URLs right before
/// downloading.
#[must_use]
pub fn has_expiring_signature(url: &Url) -> bool {
    const TOKEN_KEYS: &[&str] = &[
        "token",
        "sign",
        "signature",
        "sig",
        "expires",
        "exp",
        "hash",
        "x-amz-expires",
        "x-amz-signature",
        "policy",
        "key-pair-id",
        "hdnts",
        "auth_key",
    ];
    for (k, _) in url.query_pairs() {
        let lower = k.to_ascii_lowercase();
        if TOKEN_KEYS.contains(&lower.as_str()) {
            return true;
        }
    }
    false
}

/// Attempts to infer a reusable [`LearnedImageUrlTemplate`] from two chapters' page URLs.
///
/// Returns `None` if any URL carries expiring signatures, or if the two chapters do not share a
/// clean `{prefix}{chapter}{sep}{page:0N}.{ext}` structure.
#[must_use]
pub fn learn_template_from_two_chapters(
    ch1_key: &str,
    ch1_urls: &[Url],
    ch2_key: &str,
    ch2_urls: &[Url],
) -> Option<LearnedImageUrlTemplate> {
    if ch1_urls.len() < 2
        || ch2_urls.len() < 2
        || ch1_key.is_empty()
        || ch2_key.is_empty()
        || ch1_key == ch2_key
    {
        return None;
    }
    if ch1_urls
        .iter()
        .chain(ch2_urls.iter())
        .any(has_expiring_signature)
    {
        return None;
    }

    let u1 = ch1_urls.first()?.as_str();
    let u2 = ch2_urls.first()?.as_str();
    let (p1_num, p1_pad, ext1) = split_trailing_page_and_ext(u1)?;
    let (p2_num, p2_pad, ext2) = split_trailing_page_and_ext(u2)?;
    if p1_pad != p2_pad || ext1 != ext2 {
        return None;
    }

    let idx1 = u1.find(ch1_key)?;
    let idx2 = u2.find(ch2_key)?;
    if idx1 != idx2 || u1[..idx1] != u2[..idx2] {
        return None;
    }
    let prefix = u1[..idx1].to_owned();
    let after1 = &u1[idx1 + ch1_key.len()..];
    let after2 = &u2[idx2 + ch2_key.len()..];

    let tail1_len = usize::from(p1_pad) + 1 + ext1.len();
    let tail2_len = usize::from(p2_pad) + 1 + ext2.len();
    if after1.len() < tail1_len || after2.len() < tail2_len {
        return None;
    }
    let sep1 = &after1[..after1.len() - tail1_len];
    let sep2 = &after2[..after2.len() - tail2_len];
    if sep1 != sep2 {
        return None;
    }

    Some(LearnedImageUrlTemplate {
        prefix_before_chapter: prefix,
        sep_between_chapter_and_page: sep1.to_owned(),
        suffix_after_page: format!(".{ext1}"),
        page_zero_pad: p1_pad,
        start_index: p1_num.min(p2_num),
        extension: ext1,
        sample_chapter_key: ch1_key.to_owned(),
        sample_chapter_page_urls: ch1_urls
            .iter()
            .take(3)
            .map(|u| u.as_str().to_owned())
            .collect(),
        confidence: 0.0,
        consecutive_failures: 0,
    })
}

/// UP5: Validates a learned URL template on at least 3 held-out indices NOT used during
/// inference, plus strict lower (`start - 1` / `0`) and upper (`last_valid + 1`) boundary checks
/// that MUST fail (or match soft-404 baseline).
#[expect(
    clippy::too_many_arguments,
    reason = "UP5 validation takes client, template, chapter key, holdout set, upper bound, optional referer/baseline, and target kind"
)]
pub async fn validate_template_holdout_and_boundary(
    http: &HttpClient,
    template: &mut LearnedImageUrlTemplate,
    chapter_key: &str,
    holdout_indices: &[u32],
    last_valid_index: u32,
    referer: Option<&Url>,
    baseline: Option<&DomainBaseline>,
    kind: TemplateValidationKind,
) -> TemplateValidationResult {
    let mut holdout_passed = 0_usize;
    let holdout_total = holdout_indices.len();

    for &idx in holdout_indices {
        if let Some(url) = template.synthesize_index(chapter_key, idx)
            && probe_target_exists(http, &url, referer, baseline, kind).await
        {
            holdout_passed += 1;
        }
    }

    // Lower boundary: page `start_index - 1` (if start >= 1) must NOT exist.
    // When `start_index == 0`, probe a guaranteed-invalid sentinel (`999_999`) for lower/catch-all rejection.
    let below_idx = if template.start_index > 0 {
        template.start_index - 1
    } else {
        999_999
    };
    let boundary_below_rejected = match template.synthesize_index(chapter_key, below_idx) {
        Some(url) => !probe_target_exists(http, &url, referer, baseline, kind).await,
        None => true,
    };

    // Upper boundary: `last_valid_index + 1` must NOT exist.
    let above_idx = last_valid_index.saturating_add(1);
    let boundary_above_rejected = match template.synthesize_index(chapter_key, above_idx) {
        Some(url) => !probe_target_exists(http, &url, referer, baseline, kind).await,
        None => true,
    };

    let total_checks = holdout_total + 2;
    let passed_checks = holdout_passed
        + usize::from(boundary_below_rejected)
        + usize::from(boundary_above_rejected);
    let confidence = if total_checks == 0 {
        0.0
    } else {
        f32::from(u16::try_from(passed_checks).unwrap_or(u16::MAX))
            / f32::from(u16::try_from(total_checks).unwrap_or(1))
    };

    let accepted = holdout_total >= 3
        && boundary_below_rejected
        && boundary_above_rejected
        && confidence >= kind.min_confidence();

    template.confidence = confidence;
    if accepted {
        template.record_success();
    } else {
        let _ = template.record_failure();
    }

    TemplateValidationResult {
        confidence,
        holdout_passed,
        holdout_total,
        boundary_below_rejected,
        boundary_above_rejected,
        accepted,
    }
}

async fn probe_target_exists(
    http: &HttpClient,
    url: &Url,
    referer: Option<&Url>,
    baseline: Option<&DomainBaseline>,
    kind: TemplateValidationKind,
) -> bool {
    match kind {
        TemplateValidationKind::Image => http
            .fetch_image_header_bytes(url, referer, 16_384)
            .await
            .is_ok_and(|bytes| inspect_image_header_prefix(&bytes).is_ok()),
        TemplateValidationKind::Chapter => {
            let Ok((status, final_url, body)) = http.fetch_html_raw_status(url).await else {
                return false;
            };
            if !(200..300).contains(&status) {
                return false;
            }
            if let Some(base) = baseline
                && detect_soft_404(url, &final_url, status, &body, Some(base)).is_some()
            {
                return false;
            }
            !body.trim().is_empty()
        }
    }
}

/// 13.7: Downloads a chapter's expiring signed image URLs without persisting concrete URLs,
/// transparently re-acquiring a fresh URL list up to [`MAX_SIGNED_URL_REACQUIRES`] (2) times on
/// mid-chapter HTTP `403` or `410` expiry responses.
///
/// Returns `(downloaded_pages_bytes, reacquire_count)`.
///
/// # Errors
///
/// Returns [`crate::error::ScrapeError`] if re-acquisition fails or expiry persists past 2 retries.
pub async fn download_signed_chapter_with_reacquire<F, Fut>(
    http: &HttpClient,
    initial_urls: Vec<Url>,
    referer: &Url,
    mut reacquire: F,
) -> Result<(Vec<Vec<u8>>, u8), crate::error::ScrapeError>
where
    F: FnMut() -> Fut,
    Fut: std::future::Future<Output = Result<Vec<Url>, crate::error::ScrapeError>>,
{
    let mut urls = initial_urls;
    let mut results: Vec<Vec<u8>> = Vec::with_capacity(urls.len());
    let mut reacquire_count = 0_u8;
    let mut idx = 0_usize;

    while idx < urls.len() {
        let target = urls[idx].clone();
        match http
            .fetch_image_header_bytes(&target, Some(referer), 4 * 1024 * 1024)
            .await
        {
            Ok(bytes) => {
                results.push(bytes);
                idx += 1;
            }
            Err(crate::error::ScrapeError::HttpStatus {
                status: 403 | 410, ..
            }) if reacquire_count < MAX_SIGNED_URL_REACQUIRES => {
                reacquire_count = reacquire_count.saturating_add(1);
                let fresh = reacquire().await?;
                if fresh.len() <= idx {
                    return Err(crate::error::ScrapeError::HttpStatus {
                        url: target,
                        status: 410,
                    });
                }
                urls = fresh;
            }
            Err(err) => return Err(err),
        }
    }

    Ok((results, reacquire_count))
}

/// Synthesizes candidate page URLs for `chapter_key` using a learned template.
#[must_use]
pub fn synthesize_chapter_urls(
    template: &LearnedImageUrlTemplate,
    chapter_key: &str,
    count_hint: usize,
) -> Vec<Url> {
    let mut out = Vec::with_capacity(count_hint);
    let width = usize::from(template.page_zero_pad.max(1));
    for offset in 0..count_hint {
        let idx = template
            .start_index
            .saturating_add(u32::try_from(offset).unwrap_or(u32::MAX));
        let formatted_num = format!("{idx:0width$}");
        let raw = format!(
            "{}{}{}{}{}",
            template.prefix_before_chapter,
            chapter_key,
            template.sep_between_chapter_and_page,
            formatted_num,
            template.suffix_after_page
        );
        if let Ok(u) = Url::parse(&raw) {
            out.push(u);
        }
    }
    out
}

fn split_trailing_page_and_ext(raw: &str) -> Option<(u32, u8, String)> {
    let no_query = raw.split(['?', '#']).next()?;
    let (before_ext, ext) = no_query.rsplit_once('.')?;
    if ext.is_empty() || ext.len() > 5 {
        return None;
    }
    let digits: String = before_ext
        .chars()
        .rev()
        .take_while(char::is_ascii_digit)
        .collect::<String>()
        .chars()
        .rev()
        .collect();
    if digits.is_empty() || digits.len() > 5 {
        return None;
    }
    let num = digits.parse::<u32>().ok()?;
    let pad = u8::try_from(digits.len()).ok()?;
    Some((num, pad, ext.to_ascii_lowercase()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn detects_expiring_signatures_and_disables_template_learning() {
        let signed =
            Url::parse("https://cdn.example.com/1/001.jpg?X-Amz-Signature=abc&Expires=999")
                .unwrap();
        assert!(has_expiring_signature(&signed));

        let ch1 = vec![
            Url::parse("https://cdn.example.com/1/001.jpg?X-Amz-Signature=abc&Expires=999")
                .unwrap(),
            Url::parse("https://cdn.example.com/1/002.jpg?X-Amz-Signature=def").unwrap(),
        ];
        let ch2 = vec![
            Url::parse("https://cdn.example.com/2/001.jpg?X-Amz-Signature=ghi").unwrap(),
            Url::parse("https://cdn.example.com/2/002.jpg?X-Amz-Signature=jkl").unwrap(),
        ];
        assert!(learn_template_from_two_chapters("1", &ch1, "2", &ch2).is_none());
    }

    #[test]
    fn learns_padded_template_and_synthesizes_chapter_urls() {
        let ch1 = vec![
            Url::parse("https://cdn.site.example.jp/manga/ch-10/001.webp").unwrap(),
            Url::parse("https://cdn.site.example.jp/manga/ch-10/002.webp").unwrap(),
        ];
        let ch2 = vec![
            Url::parse("https://cdn.site.example.jp/manga/ch-11/001.webp").unwrap(),
            Url::parse("https://cdn.site.example.jp/manga/ch-11/002.webp").unwrap(),
        ];
        let tpl = learn_template_from_two_chapters("ch-10", &ch1, "ch-11", &ch2)
            .expect("should learn template");
        assert_eq!(tpl.page_zero_pad, 3);
        assert_eq!(tpl.extension, "webp");

        let syn = synthesize_chapter_urls(&tpl, "ch-12", 2);
        assert_eq!(
            syn[0].as_str(),
            "https://cdn.site.example.jp/manga/ch-12/001.webp"
        );
        assert_eq!(
            syn[1].as_str(),
            "https://cdn.site.example.jp/manga/ch-12/002.webp"
        );
    }
}
