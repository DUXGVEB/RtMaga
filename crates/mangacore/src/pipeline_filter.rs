// Copyright (c) 2025-2026 RtMaga (DUXGVEB). Source-available, not Open Source.
// See LICENSE and COPYRIGHT.md in the repository root for permitted uses and restrictions.

//! 8-step comic image candidate screening pipeline, ad scoring, Referer ladder, and layer pass criteria.

use std::collections::{BTreeMap, HashMap, HashSet};
use std::path::Path;

use sha2::{Digest, Sha256};
use unicode_normalization::UnicodeNormalization;
use url::Url;

use crate::http::HttpClient;
use crate::model::PageImage;
use crate::network_foundation::url_comparison_key;
use crate::parse::dom::url_pattern_key;
use crate::profile::RefererPolicy;
use crate::resolver::inspect_image_header_prefix;

/// Initial HTTP Range probe size (16 KiB) for UP6 image header verification.
pub const UP6_INITIAL_RANGE_BYTES: usize = 16_384;

/// Expanded HTTP Range probe size (64 KiB) used when a JPEG has large EXIF/APP headers before SOF.
pub const UP6_JPEG_RETRY_RANGE_BYTES: usize = 65_536;

/// Minimum occurrences of an identical first-16KB SHA-256 hash across distinct URLs in one chapter
/// to classify the asset as a repeated placeholder image and drop it (UP6).
pub const UP6_PLACEHOLDER_REPEAT_THRESHOLD: usize = 3;

const MIN_COMIC_WIDTH_PX: u32 = 300;
const MIN_PASS_SCORE: i32 = 4;
const AD_DIMENSIONS: &[(u32, u32)] = &[
    (300, 250),
    (728, 90),
    (320, 50),
    (160, 600),
    (468, 60),
    (970, 250),
    (300, 600),
    (336, 280),
];

/// Result of evaluating a candidate page list against Section 6 pass criteria.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub enum LayerPassOutcome {
    /// Met page count, cluster coherence, and sample image verification.
    Passed,
    /// Below full threshold but usable as fallback or L6 seed.
    PartialFallback,
    /// Too few valid pages or sample probe failed.
    Failed,
}

/// Detected numeric sequence gap between two page URLs (feeds L6 gap probing).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SequenceGap {
    /// Sample URL immediately before the gap.
    pub seed_url: Url,
    /// First missing page number.
    pub start_index: u32,
    /// Number of missing pages in the gap.
    pub missing_count: u32,
}

/// Optional DOM/layout context attached to a candidate (primarily from L8 `WebView`).
#[derive(Debug, Clone, Default)]
pub struct CandidateLayoutHints {
    /// Ratio of rendered element width to viewport width (`0.0..=1.0`).
    pub viewport_width_ratio: Option<f32>,
    /// `true` if inside `<iframe>`, `<ins>`, or ad/banner/sponsor/popup container.
    pub inside_ad_container: bool,
    /// `true` if wrapped by `<a href>` pointing to an external domain.
    pub wrapped_external_link: bool,
}

/// Sample probe summary for first, middle, and last pages.
#[derive(Debug, Clone, Default)]
pub struct SampleProbeSummary {
    /// Number of sample pages probed.
    pub probed: usize,
    /// Number of sample pages confirmed valid raster images (`>= 300px` wide or valid header).
    pub valid: usize,
    /// Winning [`RefererPolicy`] discovered via the Referer ladder on 403, if any.
    pub winning_referer: Option<RefererPolicy>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ClusterMembership {
    Dominant,
    Outside,
}

const BLOCKED_URL_SUBSTRINGS: &[&str] = &[
    "doubleclick.net",
    "googlesyndication.com",
    "google-analytics.com",
    "googletagmanager.com",
    "taboola.com",
    "outbrain.com",
    "histats.com",
    "mgid.com",
    "/ads/",
    "/adv/",
    "/sponsor",
    "/banner",
    "/avatar",
    "/logo",
    "/icon",
];

/// Output of running the offline + optional network screening pipeline.
#[derive(Debug, Clone)]
pub struct ScreenedPagesResult {
    /// Filtered, scored, deduplicated pages in reading order.
    pub pages: Vec<PageImage>,
    /// Detected sequence gaps that L6 can attempt to fill.
    pub sequence_gaps: Vec<SequenceGap>,
    /// Sample probe summary (populated when network verification ran).
    pub sample_summary: SampleProbeSummary,
    /// Pass/partial/fail evaluation.
    pub outcome: LayerPassOutcome,
}

/// Checks if a URL path/query matches known ad, tracker, or non-comic UI patterns.
#[must_use]
pub fn is_ad_or_ui_url(url: &Url) -> bool {
    let lower = url.as_str().to_ascii_lowercase();
    let path_lower = url.path().to_ascii_lowercase();
    if std::path::Path::new(&path_lower)
        .extension()
        .is_some_and(|ext| ext.eq_ignore_ascii_case("svg") || ext.eq_ignore_ascii_case("ico"))
    {
        return true;
    }
    BLOCKED_URL_SUBSTRINGS.iter().any(|s| lower.contains(s))
}

/// Extracts a trailing numeric page index from a URL filename (e.g. `001.jpg` -> `Some(1)`).
#[must_use]
pub fn extract_page_sequence_number(url: &Url) -> Option<u32> {
    let seg = url.path_segments()?.next_back()?;
    let stem = seg.split('.').next().unwrap_or(seg);
    let digits: String = stem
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
    digits.parse::<u32>().ok()
}

/// Strips tracking query parameters and normalizes scheme for deduplication (Step 7).
#[must_use]
pub fn canonical_dedup_key(url: &Url) -> String {
    let mut cloned = url.clone();
    let _ = cloned.set_scheme("https");
    cloned.set_fragment(None);
    let kept: Vec<(String, String)> = cloned
        .query_pairs()
        .filter(|(k, _)| {
            let kl = k.to_ascii_lowercase();
            !kl.starts_with("utm_") && !matches!(kl.as_str(), "fbclid" | "gclid" | "_ga" | "ref")
        })
        .map(|(k, v)| (k.into_owned(), v.into_owned()))
        .collect();
    if kept.is_empty() {
        cloned.set_query(None);
    } else {
        cloned.query_pairs_mut().clear().extend_pairs(kept);
    }
    cloned.into()
}

/// Returns `true` when `(width, height)` matches a standard IAB ad banner size.
#[must_use]
pub fn is_standard_ad_dimensions(width: u32, height: u32) -> bool {
    AD_DIMENSIONS.contains(&(width, height))
}

/// Upgrades common thumbnail URLs (`-150x150`, `/thumb/`, `_thumb.`, `_s.`) to full-size candidates.
#[must_use]
pub fn promote_thumbnail_url_candidate(url: &Url) -> Option<Url> {
    let s = url.as_str();
    let promoted = s
        .replace("/thumb/", "/")
        .replace("/thumbs/", "/")
        .replace("/small/", "/")
        .replace("_thumb.", ".")
        .replace("_s.", ".");
    if promoted != s
        && let Ok(u) = Url::parse(&promoted)
    {
        return Some(u);
    }
    None
}

/// Runs Steps 1–3 & 7 (offline URL filter, cluster scoring, sequence gap detection, dedup).
#[must_use]
pub fn screen_pages_offline(
    pages: Vec<PageImage>,
    hints: &[CandidateLayoutHints],
    min_pages: usize,
) -> ScreenedPagesResult {
    let mut cluster_counts: BTreeMap<String, usize> = BTreeMap::new();
    for p in &pages {
        if !is_ad_or_ui_url(&p.url) {
            *cluster_counts.entry(url_pattern_key(&p.url)).or_default() += 1;
        }
    }
    let dominant_key = cluster_counts
        .iter()
        .max_by_key(|(_, c)| *c)
        .map(|(k, _)| k.clone())
        .unwrap_or_default();

    let mut seen = HashSet::new();
    let mut kept = Vec::with_capacity(pages.len());
    for (idx, mut page) in pages.into_iter().enumerate() {
        if is_ad_or_ui_url(&page.url) {
            continue;
        }
        let key = canonical_dedup_key(&page.url);
        if !seen.insert(key) {
            continue;
        }
        let membership = if url_pattern_key(&page.url) == dominant_key {
            ClusterMembership::Dominant
        } else {
            ClusterMembership::Outside
        };
        let hint = hints.get(idx);
        let score = score_candidate(&page, membership, hint);
        if score < MIN_PASS_SCORE {
            continue;
        }
        if let Some(promoted) = promote_thumbnail_url_candidate(&page.url)
            && !page.fallbacks.contains(&promoted)
        {
            page.fallbacks.insert(0, page.url.clone());
            page.url = promoted;
        }
        kept.push(page);
    }

    let sequence_gaps = detect_sequence_gaps(&kept);
    let outcome = if kept.len() >= min_pages {
        LayerPassOutcome::Passed
    } else if !kept.is_empty() {
        LayerPassOutcome::PartialFallback
    } else {
        LayerPassOutcome::Failed
    };

    ScreenedPagesResult {
        pages: kept,
        sequence_gaps,
        sample_summary: SampleProbeSummary::default(),
        outcome,
    }
}

fn score_candidate(
    page: &PageImage,
    membership: ClusterMembership,
    hint: Option<&CandidateLayoutHints>,
) -> i32 {
    let mut score = 0_i32;
    if membership == ClusterMembership::Dominant {
        score += 5;
    }
    if page.width.is_some_and(|w| w >= MIN_COMIC_WIDTH_PX) {
        score += 2;
    }
    if extract_page_sequence_number(&page.url).is_some() {
        score += 2;
    }
    if let Some(h) = hint {
        if h.viewport_width_ratio.is_some_and(|r| r >= 0.60) {
            score += 2;
        }
        if h.inside_ad_container {
            score -= 4;
        }
        if h.wrapped_external_link {
            score -= 2;
        }
    }
    if membership == ClusterMembership::Outside
        && let (Some(w), Some(h)) = (page.width, page.height)
        && is_standard_ad_dimensions(w, h)
    {
        score -= 4;
    }
    score
}

fn detect_sequence_gaps(pages: &[PageImage]) -> Vec<SequenceGap> {
    let mut gaps = Vec::new();
    let mut prev: Option<(u32, &Url)> = None;
    for page in pages {
        if let Some(num) = extract_page_sequence_number(&page.url) {
            if let Some((p_num, p_url)) = prev
                && num > p_num + 1
                && num - p_num <= 20
            {
                gaps.push(SequenceGap {
                    seed_url: p_url.clone(),
                    start_index: p_num + 1,
                    missing_count: num - p_num - 1,
                });
            }
            prev = Some((num, &page.url));
        }
    }
    gaps
}

/// Probes first, middle, and last pages via `Range: bytes=0-16383` and runs the Referer ladder on 403.
pub async fn verify_sample_pages_with_referer_ladder(
    http: &HttpClient,
    pages: &mut [PageImage],
    chapter_url: &Url,
    manga_url: Option<&Url>,
) -> SampleProbeSummary {
    if pages.is_empty() {
        return SampleProbeSummary::default();
    }
    let indices: Vec<usize> = match pages.len() {
        1 => vec![0],
        2 => vec![0, 1],
        n => vec![0, n / 2, n - 1],
    };

    let mut summary = SampleProbeSummary::default();
    let policies = [
        RefererPolicy::PageUrl,
        RefererPolicy::Origin,
        RefererPolicy::None,
    ];
    let mut active_policy = RefererPolicy::PageUrl;

    for idx in indices {
        summary.probed += 1;
        let url = pages[idx].url.clone();
        let _headers = pages[idx].headers.clone();
        let mut ok = false;

        for &policy in &policies {
            let ref_url = match policy {
                RefererPolicy::PageUrl => Some(chapter_url.clone()),
                RefererPolicy::Origin => chapter_url
                    .origin()
                    .ascii_serialization()
                    .parse::<Url>()
                    .ok()
                    .or_else(|| manga_url.cloned()),
                RefererPolicy::None | RefererPolicy::Custom => None,
            };
            let bytes_opt = match http
                .fetch_image_header_bytes(&url, ref_url.as_ref(), UP6_INITIAL_RANGE_BYTES)
                .await
            {
                Ok(b) if inspect_image_header_prefix(&b).is_ok() => Some(b),
                Ok(b) if b.len() >= 2 && b[0] == 0xFF && b[1] == 0xD8 => {
                    // UP6: JPEG with oversized EXIF/APP segments before SOF -> retry with 64 KiB.
                    http.fetch_image_header_bytes(
                        &url,
                        ref_url.as_ref(),
                        UP6_JPEG_RETRY_RANGE_BYTES,
                    )
                    .await
                    .ok()
                }
                _ => None,
            };
            if let Some(bytes) = bytes_opt
                && let Ok(info) = inspect_image_header_prefix(&bytes)
            {
                if info.width > 0 && info.width < MIN_COMIC_WIDTH_PX {
                    break;
                }
                pages[idx].width = Some(info.width);
                pages[idx].height = Some(info.height);
                active_policy = policy;
                summary.winning_referer = Some(policy);
                ok = true;
                break;
            }
        }
        if ok {
            summary.valid += 1;
        }
    }

    if let Some(winning) = summary.winning_referer
        && winning != RefererPolicy::PageUrl
        && let Ok(origin_url) = chapter_url.origin().ascii_serialization().parse::<Url>()
    {
        let _ = active_policy;
        for page in pages.iter_mut() {
            if winning == RefererPolicy::Origin {
                page.referer = origin_url.clone();
            }
        }
    }

    summary
}

/// Fast luminance variance check to detect nearly solid-color placeholder images (Step 8).
#[must_use]
pub fn is_nearly_solid_color_image(raw_bytes: &[u8]) -> bool {
    let Ok(img) = image::load_from_memory(raw_bytes) else {
        return false;
    };
    let rgb = img.to_rgb8();
    let (img_w, img_h) = rgb.dimensions();
    if img_w < 16 || img_h < 16 {
        return true;
    }
    let step_x = (img_w / 16).max(1);
    let step_y = (img_h / 16).max(1);
    let mut samples = Vec::with_capacity(256);
    let mut pos_y = 0;
    while pos_y < img_h {
        let mut pos_x = 0;
        while pos_x < img_w {
            let px = rgb.get_pixel(pos_x, pos_y);
            let luma =
                (u32::from(px[0]) * 299 + u32::from(px[1]) * 587 + u32::from(px[2]) * 114) / 1000;
            samples.push(luma);
            pos_x += step_x;
        }
        pos_y += step_y;
    }
    let Some(first) = samples.first().copied() else {
        return false;
    };
    samples.iter().all(|&v| v.abs_diff(first) <= 4)
}

/// Computes the SHA-256 hash of up to the first 16 KiB of `bytes` for UP6 placeholder detection.
#[must_use]
pub fn first_16k_sha256(bytes: &[u8]) -> [u8; 32] {
    let slice = &bytes[..bytes.len().min(UP6_INITIAL_RANGE_BYTES)];
    let mut hasher = Sha256::new();
    hasher.update(slice);
    let digest = hasher.finalize();
    let mut out = [0_u8; 32];
    out.copy_from_slice(&digest);
    out
}

/// UP6: Identifies repeated identical placeholder image hashes appearing across at least
/// [`UP6_PLACEHOLDER_REPEAT_THRESHOLD`] (3) distinct page URLs in the same chapter and returns
/// the comparison keys of placeholder URLs to reject.
#[must_use]
pub fn detect_repeated_placeholder_urls(samples: &[(Url, [u8; 32])]) -> HashSet<String> {
    let mut by_hash: HashMap<[u8; 32], HashSet<String>> = HashMap::new();
    for (url, hash) in samples {
        by_hash
            .entry(*hash)
            .or_default()
            .insert(url_comparison_key(url));
    }
    let mut rejected = HashSet::new();
    for urls in by_hash.values() {
        if urls.len() >= UP6_PLACEHOLDER_REPEAT_THRESHOLD {
            rejected.extend(urls.iter().cloned());
        }
    }
    rejected
}

/// UP6 full-chapter probe & placeholder filter: probes pages with Referer ladder (`PageUrl` ->
/// `Origin` -> `None`), retries oversized JPEG EXIF headers with 64 KiB, drops tiny/invalid assets,
/// and drops any repeated placeholder image whose first-16KB SHA-256 matches `>= 3` distinct URLs.
pub async fn filter_pages_with_up6_probes(
    http: &HttpClient,
    pages: Vec<PageImage>,
    chapter_url: &Url,
    manga_url: Option<&Url>,
) -> (Vec<PageImage>, Option<RefererPolicy>, usize) {
    let mut probed_hashes: Vec<(Url, [u8; 32])> = Vec::new();
    let mut valid_pages: Vec<PageImage> = Vec::new();
    let mut winning_policy: Option<RefererPolicy> = None;

    let policies = [
        RefererPolicy::PageUrl,
        RefererPolicy::Origin,
        RefererPolicy::None,
    ];

    for mut page in pages {
        let mut accepted = None;
        let ordered_policies: Vec<RefererPolicy> = winning_policy.map_or_else(
            || policies.to_vec(),
            |w| {
                let mut v = vec![w];
                for &p in &policies {
                    if p != w {
                        v.push(p);
                    }
                }
                v
            },
        );

        for policy in ordered_policies {
            let ref_url = match policy {
                RefererPolicy::PageUrl => Some(chapter_url.clone()),
                RefererPolicy::Origin => chapter_url
                    .origin()
                    .ascii_serialization()
                    .parse::<Url>()
                    .ok()
                    .or_else(|| manga_url.cloned()),
                RefererPolicy::None | RefererPolicy::Custom => None,
            };

            let bytes_opt = match http
                .fetch_image_header_bytes(&page.url, ref_url.as_ref(), UP6_INITIAL_RANGE_BYTES)
                .await
            {
                Ok(b) if inspect_image_header_prefix(&b).is_ok() => Some(b),
                Ok(b) if b.len() >= 2 && b[0] == 0xFF && b[1] == 0xD8 => http
                    .fetch_image_header_bytes(
                        &page.url,
                        ref_url.as_ref(),
                        UP6_JPEG_RETRY_RANGE_BYTES,
                    )
                    .await
                    .ok(),
                _ => None,
            };

            if let Some(bytes) = bytes_opt
                && let Ok(info) = inspect_image_header_prefix(&bytes)
            {
                if info.width < MIN_COMIC_WIDTH_PX || info.height < 100 {
                    break;
                }
                page.width = Some(info.width);
                page.height = Some(info.height);
                if let Some(ref r) = ref_url {
                    page.referer = r.clone();
                }
                winning_policy = Some(policy);
                accepted = Some(first_16k_sha256(&bytes));
                break;
            }
        }

        if let Some(h) = accepted {
            probed_hashes.push((page.url.clone(), h));
            valid_pages.push(page);
        }
    }

    let rejected_keys = detect_repeated_placeholder_urls(&probed_hashes);
    let rejected_count = rejected_keys.len();
    let kept = valid_pages
        .into_iter()
        .filter(|p| !rejected_keys.contains(&url_comparison_key(&p.url)))
        .collect();
    (kept, winning_policy, rejected_count)
}

/// Part 13.11: Normalizes a filesystem path segment to Unicode NFC, strips path separators and
/// unsafe characters, and bounds length so Android/Windows/Linux storage paths never collide.
#[must_use]
pub fn format_nfc_safe_segment(raw: &str) -> String {
    let nfc: String = raw.nfc().collect();
    let cleaned: String = nfc
        .chars()
        .map(|ch| {
            if ch.is_control() || matches!(ch, '/' | '\\' | ':' | '*' | '?' | '"' | '<' | '>' | '|')
            {
                '_'
            } else {
                ch
            }
        })
        .collect();
    let trimmed = cleaned.trim().trim_matches('.');
    let truncated: String = trimmed.chars().take(64).collect();
    if truncated.is_empty() {
        "item".to_owned()
    } else {
        truncated
    }
}

/// Part 9: Formats a zero-padded page filename (`001.jpg`, `0001.webp`, minimum width 3).
#[must_use]
pub fn format_zero_padded_page_filename(
    page_index_1based: usize,
    total_pages: usize,
    ext: &str,
) -> String {
    let digits = total_pages.max(1).to_string().len().max(3);
    let clean_ext = ext
        .trim()
        .trim_start_matches('.')
        .chars()
        .filter(char::is_ascii_alphanumeric)
        .collect::<String>()
        .to_ascii_lowercase();
    let final_ext = if clean_ext.is_empty() {
        "jpg".to_owned()
    } else {
        clean_ext
    };
    format!("{page_index_1based:0digits$}.{final_ext}")
}

/// Part 9: Writes `bytes` to `target` atomically via a sibling temporary file + rename, supporting
/// resume when `target` already exists with non-empty valid content.
///
/// # Errors
///
/// Returns an [`std::io::Error`] if creating parent directories, writing the temp file, or
/// renaming fails.
pub fn write_page_file_atomic(target: &Path, bytes: &[u8]) -> std::io::Result<bool> {
    if let Ok(meta) = std::fs::metadata(target)
        && meta.is_file()
        && meta.len() > 0
    {
        return Ok(false);
    }
    if let Some(parent) = target.parent() {
        std::fs::create_dir_all(parent)?;
    }
    let tmp_name = format!(
        ".{}.{}.tmp",
        target
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or("page"),
        std::process::id()
    );
    let tmp_path = target.with_file_name(tmp_name);
    std::fs::write(&tmp_path, bytes)?;
    std::fs::rename(&tmp_path, target)?;
    Ok(true)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn mk_page(url: &str, width: Option<u32>, height: Option<u32>) -> PageImage {
        let parsed_url = Url::parse(url).expect("valid url");
        let referer_url = Url::parse("https://example.com/ch-1").expect("valid ref");
        let mut page = PageImage::simple(parsed_url, Vec::new(), referer_url);
        page.width = width;
        page.height = height;
        page
    }

    #[test]
    fn keeps_webtoon_slice_in_dominant_cluster_and_drops_external_ad_banner() {
        let pages = vec![
            mk_page(
                "https://cdn.site.example.com/ch1/001.jpg",
                Some(728),
                Some(90),
            ),
            mk_page(
                "https://cdn.site.example.com/ch1/002.jpg",
                Some(728),
                Some(1200),
            ),
            mk_page(
                "https://cdn.site.example.com/ch1/003.jpg",
                Some(728),
                Some(90),
            ),
            mk_page(
                "https://other-ad.example.net/promo/banner_728x90.jpg",
                Some(728),
                Some(90),
            ),
        ];
        let res = screen_pages_offline(pages, &[], 3);
        assert_eq!(res.outcome, LayerPassOutcome::Passed);
        assert_eq!(res.pages.len(), 3);
    }

    #[test]
    fn preserves_japanese_double_spread_and_detects_sequence_gap() {
        let pages = vec![
            mk_page("https://cdn.example.jp/m/001.jpg", Some(1600), Some(1200)),
            mk_page("https://cdn.example.jp/m/003.jpg", Some(800), Some(1200)),
            mk_page("https://cdn.example.jp/m/004.jpg", Some(800), Some(1200)),
        ];
        let res = screen_pages_offline(pages, &[], 3);
        assert_eq!(res.pages.len(), 3);
        assert_eq!(res.sequence_gaps.len(), 1);
        assert_eq!(res.sequence_gaps[0].start_index, 2);
        assert_eq!(res.sequence_gaps[0].missing_count, 1);
    }
}
