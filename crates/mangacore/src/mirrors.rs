// Copyright (c) 2025-2026 RtMaga (DUXGVEB). Source-available, not Open Source.
// See LICENSE and COPYRIGHT.md in the repository root for permitted uses and restrictions.

//! Content-signal mirror suggestion scoring (A11, Part 12.5).
//!
//! Strictly NEVER merges sources by `dom_skeleton_hash` alone (multiple unrelated websites sharing
//! a CMS theme have identical DOM skeletons) and NEVER auto-merges or silently rewrites URLs.
//! Suggestions are computed lazily from at most [`MAX_MIRROR_COMPARE_SERIES`] (20) series per
//! source pair using content signals (slug Jaccard, normalized title overlap, cached cover dHash
//! similarity, chapter counts within 5%, and latest chapter alignment) and require explicit user
//! confirmation before recording a `source_fallback`.

use std::collections::{HashMap, HashSet};

use image::imageops::FilterType;
use serde::{Deserialize, Serialize};
use unicode_normalization::UnicodeNormalization;

/// Hard upper cap on series sampled per source when scoring a candidate mirror pair (A11).
pub const MAX_MIRROR_COMPARE_SERIES: usize = 20;

/// Minimum composite content-signal score (`>= 0.80`) required to surface a mirror suggestion.
pub const MIRROR_SUGGESTION_THRESHOLD: f64 = 0.80;

/// Compact per-series metadata sampled from already-fetched local catalog/library entries.
#[derive(Debug, Clone, PartialEq)]
pub struct SeriesMirrorSample {
    /// Trailing URL slug identifying the series on its source host.
    pub slug: String,
    /// Display series title.
    pub title: String,
    /// Known chapter count, if available.
    pub chapter_count: Option<u32>,
    /// Latest known chapter number, if available.
    pub latest_chapter: Option<f32>,
    /// 64-bit difference perceptual hash (`dHash`) computed from an already-cached cover image
    /// (zero extra network downloads).
    pub cover_dhash: Option<u64>,
}

/// Breakdown of individual content signals contributing to a mirror suggestion score.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MirrorSignals {
    /// Jaccard similarity of normalized slug sets (`0.0..=1.0`).
    pub slug_jaccard: f64,
    /// Jaccard similarity of NFKC/diacritic-stripped normalized titles (`0.0..=1.0`).
    pub title_jaccard: f64,
    /// Mean perceptual cover hash similarity over matched pairs with cached covers (`0.0..=1.0`).
    pub cover_similarity: Option<f64>,
    /// Fraction of matched pairs whose chapter counts agree within 5% (`0.0..=1.0`).
    pub chapter_count_agreement: Option<f64>,
    /// Fraction of matched pairs whose latest chapter numbers align (`<= 2.0` delta, `0.0..=1.0`).
    pub latest_chapter_agreement: Option<f64>,
    /// Number of series compared on the smaller side (capped at [`MAX_MIRROR_COMPARE_SERIES`]).
    pub samples_compared: usize,
    /// Number of matched series pairs found across the two sources.
    pub matched_pairs: usize,
}

/// Final content-signal mirror evaluation for two distinct sources.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MirrorScoreResult {
    /// Composite content similarity score (`0.0..=1.0`).
    pub score: f64,
    /// `true` only when `score >= MIRROR_SUGGESTION_THRESHOLD` and at least 3 series matched.
    pub should_suggest: bool,
    /// Individual content signals audited for transparency and debugging.
    pub signals: MirrorSignals,
}

/// Normalizes a series title for mirror comparison: NFKC, lowercase, diacritic-stripped,
/// punctuation removed, whitespace collapsed to a single ASCII space.
#[must_use]
pub fn normalize_mirror_title(raw: &str) -> String {
    let nfkc: String = raw.nfkc().collect();
    let mut out = String::with_capacity(nfkc.len());
    let mut prev_space = true;
    for ch in nfkc.nfd() {
        let cp = u32::from(ch);
        if matches!(
            cp,
            0x0300..=0x036F | 0x1AB0..=0x1AFF | 0x1DC0..=0x1DFF | 0x20D0..=0x20FF | 0xFE20..=0xFE2F
        ) {
            continue;
        }
        let mapped = match ch {
            'đ' | 'Đ' => 'd',
            other => other,
        };
        if mapped.is_alphanumeric() {
            for lc in mapped.to_lowercase() {
                out.push(lc);
            }
            prev_space = false;
        } else if !prev_space {
            out.push(' ');
            prev_space = true;
        }
    }
    out.trim().to_owned()
}

/// Normalizes a URL slug for Jaccard set comparison (strips trailing numeric ID suffixes and
/// folds ASCII case/separators).
#[must_use]
pub fn normalize_mirror_slug(raw: &str) -> String {
    let trimmed = raw
        .trim()
        .trim_matches('/')
        .rsplit('/')
        .next()
        .unwrap_or("")
        .to_ascii_lowercase();
    let clean: String = trimmed
        .chars()
        .map(|c| if c.is_ascii_alphanumeric() { c } else { '-' })
        .collect();
    let parts: Vec<&str> = clean.split('-').filter(|s| !s.is_empty()).collect();
    // Strip a trailing pure numeric ID suffix (common on CMS mirrors like `my-manga-12345`).
    let trimmed_parts = if parts.len() >= 2
        && parts
            .last()
            .is_some_and(|p| p.chars().all(|c| c.is_ascii_digit()))
    {
        &parts[..parts.len() - 1]
    } else {
        &parts[..]
    };
    trimmed_parts.join("-")
}

/// Computes a fast 64-bit grayscale difference perceptual hash (`dHash`, 9x8) directly from
/// cached cover image bytes (zero network requests).
#[must_use]
pub fn compute_cover_dhash(image_bytes: &[u8]) -> Option<u64> {
    let img = image::load_from_memory(image_bytes).ok()?;
    let small = img
        .grayscale()
        .resize_exact(9, 8, FilterType::Triangle)
        .to_luma8();
    let mut hash = 0_u64;
    let mut bit = 0_u32;
    for y in 0..8_u32 {
        for x in 0..8_u32 {
            let left = small.get_pixel(x, y)[0];
            let right = small.get_pixel(x + 1, y)[0];
            if left > right {
                hash |= 1_u64 << bit;
            }
            bit += 1;
        }
    }
    Some(hash)
}

/// Returns perceptual similarity (`0.0..=1.0`) between two 64-bit cover `dHash` values.
#[must_use]
pub fn dhash_similarity(a: u64, b: u64) -> f64 {
    let dist = (a ^ b).count_ones();
    1.0 - f64::from(dist) / 64.0
}

/// Evaluates whether two sources appear to be mirrors strictly from content signals (A11, 12.5).
///
/// Caps comparison at [`MAX_MIRROR_COMPARE_SERIES`] (20) series per source. Requires at least 3
/// matched series and composite score `>= 0.80` to set `should_suggest = true`.
#[must_use]
#[expect(
    clippy::too_many_lines,
    reason = "computes slug/title Jaccard, cover dHash similarity, chapter count/latest alignment, and weighted score in one pass"
)]
pub fn score_mirror_candidate_pair(
    source_a: &[SeriesMirrorSample],
    source_b: &[SeriesMirrorSample],
) -> MirrorScoreResult {
    let slice_a = &source_a[..source_a.len().min(MAX_MIRROR_COMPARE_SERIES)];
    let slice_b = &source_b[..source_b.len().min(MAX_MIRROR_COMPARE_SERIES)];
    let samples_compared = slice_a.len().min(slice_b.len());

    if slice_a.is_empty() || slice_b.is_empty() {
        return MirrorScoreResult {
            score: 0.0,
            should_suggest: false,
            signals: MirrorSignals {
                slug_jaccard: 0.0,
                title_jaccard: 0.0,
                cover_similarity: None,
                chapter_count_agreement: None,
                latest_chapter_agreement: None,
                samples_compared: 0,
                matched_pairs: 0,
            },
        };
    }

    let slugs_a: HashSet<String> = slice_a
        .iter()
        .map(|s| normalize_mirror_slug(&s.slug))
        .filter(|s| !s.is_empty())
        .collect();
    let slugs_b: HashSet<String> = slice_b
        .iter()
        .map(|s| normalize_mirror_slug(&s.slug))
        .filter(|s| !s.is_empty())
        .collect();
    let slug_jaccard = jaccard(&slugs_a, &slugs_b);

    let titles_a: HashMap<String, &SeriesMirrorSample> = slice_a
        .iter()
        .filter_map(|s| {
            let t = normalize_mirror_title(&s.title);
            if t.is_empty() { None } else { Some((t, s)) }
        })
        .collect();
    let titles_b: HashMap<String, &SeriesMirrorSample> = slice_b
        .iter()
        .filter_map(|s| {
            let t = normalize_mirror_title(&s.title);
            if t.is_empty() { None } else { Some((t, s)) }
        })
        .collect();
    let title_set_a: HashSet<String> = titles_a.keys().cloned().collect();
    let title_set_b: HashSet<String> = titles_b.keys().cloned().collect();
    let title_jaccard = jaccard(&title_set_a, &title_set_b);

    // Build matched series pairs (by normalized title, falling back to normalized slug).
    let slugs_map_b: HashMap<String, &SeriesMirrorSample> = slice_b
        .iter()
        .filter_map(|s| {
            let sl = normalize_mirror_slug(&s.slug);
            if sl.is_empty() { None } else { Some((sl, s)) }
        })
        .collect();

    let mut matched: Vec<(&SeriesMirrorSample, &SeriesMirrorSample)> = Vec::new();
    for a in slice_a {
        let ta = normalize_mirror_title(&a.title);
        if let Some(&b) = titles_b.get(&ta) {
            matched.push((a, b));
            continue;
        }
        let sa = normalize_mirror_slug(&a.slug);
        if let Some(&b) = slugs_map_b.get(&sa) {
            matched.push((a, b));
        }
    }

    let mut cover_sum = 0.0_f64;
    let mut cover_n = 0_u32;
    let mut count_ok = 0_u32;
    let mut count_n = 0_u32;
    let mut latest_ok = 0_u32;
    let mut latest_n = 0_u32;

    for (a, b) in &matched {
        if let (Some(ha), Some(hb)) = (a.cover_dhash, b.cover_dhash) {
            cover_sum += dhash_similarity(ha, hb);
            cover_n += 1;
        }
        if let (Some(ca), Some(cb)) = (a.chapter_count, b.chapter_count) {
            let hi = ca.max(cb);
            let tol = (hi / 20).max(1); // within 5% (minimum 1 chapter tolerance)
            if ca.abs_diff(cb) <= tol {
                count_ok += 1;
            }
            count_n += 1;
        }
        if let (Some(la), Some(lb)) = (a.latest_chapter, b.latest_chapter) {
            if (la - lb).abs() <= 2.0 {
                latest_ok += 1;
            }
            latest_n += 1;
        }
    }

    let cover_similarity = (cover_n > 0).then(|| cover_sum / f64::from(cover_n));
    let chapter_count_agreement = (count_n > 0).then(|| f64::from(count_ok) / f64::from(count_n));
    let latest_chapter_agreement =
        (latest_n > 0).then(|| f64::from(latest_ok) / f64::from(latest_n));

    // Weighted combination strictly driven by content signals (normalized over present signals).
    let mut weighted_sum = 0.35 * title_jaccard + 0.25 * slug_jaccard;
    let mut weight_total = 0.60_f64;
    if let Some(cs) = cover_similarity {
        weighted_sum += 0.20 * cs;
        weight_total += 0.20;
    }
    if let Some(cc) = chapter_count_agreement {
        weighted_sum += 0.10 * cc;
        weight_total += 0.10;
    }
    if let Some(lc) = latest_chapter_agreement {
        weighted_sum += 0.10 * lc;
        weight_total += 0.10;
    }

    let score = if matched.is_empty() {
        0.0
    } else {
        (weighted_sum / weight_total).clamp(0.0, 1.0)
    };
    let should_suggest = matched.len() >= 3 && score >= MIRROR_SUGGESTION_THRESHOLD;

    MirrorScoreResult {
        score,
        should_suggest,
        signals: MirrorSignals {
            slug_jaccard,
            title_jaccard,
            cover_similarity,
            chapter_count_agreement,
            latest_chapter_agreement,
            samples_compared,
            matched_pairs: matched.len(),
        },
    }
}

fn jaccard(a: &HashSet<String>, b: &HashSet<String>) -> f64 {
    let union = a.union(b).count();
    if union == 0 {
        return 0.0;
    }
    let inter = a.intersection(b).count();
    f64::from(u32::try_from(inter).unwrap_or(0)) / f64::from(u32::try_from(union).unwrap_or(1))
}
