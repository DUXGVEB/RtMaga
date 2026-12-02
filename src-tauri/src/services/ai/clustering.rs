//! Spatial OCR box clustering, reading-order sorting, role classification, and context-scan
//! text filtering.

use crate::services::ai::preprocess::{NORMALIZED_COORD_MAX, clamp_unit_f32};
use crate::services::ai::{BubbleRole, NormalizedRect, ReadingLayoutMode};

/// Raw OCR detection box in `[0..=1000]` normalized coordinates.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct RawOcrBox {
    /// Bounding box `[x1, y1, x2, y2]` in `[0..=1000]`.
    pub bbox: [u16; 4],
    /// Recognized text for this line/box.
    pub text: String,
    /// OCR confidence in `[0.0, 1.0]`.
    pub confidence: f32,
}

/// Unified speech/narration/SFX bubble produced by clustering proximate OCR boxes.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct ClusteredBubble {
    /// 1-based reading-order identifier.
    pub id: u32,
    /// Bounding box `[x1, y1, x2, y2]` in `[0..=1000]`.
    pub bbox: [u16; 4],
    /// Normalized `[0.0, 1.0]` rectangle `(x, y, w, h)`.
    pub rect: NormalizedRect,
    /// Joined source text of all OCR lines in this bubble.
    pub source_text: String,
    /// Semantic role of the bubble.
    pub role: BubbleRole,
    /// Mean OCR confidence across constituent boxes.
    pub confidence: f32,
}

/// Converts a `[0..=1000]` `[x1, y1, x2, y2]` bounding box into a `[0.0, 1.0]` [`NormalizedRect`].
pub(crate) fn bbox_u16_to_normalized_rect(bbox: [u16; 4]) -> NormalizedRect {
    let denom = f32::from(NORMALIZED_COORD_MAX);
    let x1 = clamp_unit_f32(f32::from(bbox[0].min(NORMALIZED_COORD_MAX)) / denom);
    let y1 = clamp_unit_f32(f32::from(bbox[1].min(NORMALIZED_COORD_MAX)) / denom);
    let x2 = clamp_unit_f32(f32::from(bbox[2].min(NORMALIZED_COORD_MAX)) / denom);
    let y2 = clamp_unit_f32(f32::from(bbox[3].min(NORMALIZED_COORD_MAX)) / denom);
    NormalizedRect {
        x: x1,
        y: y1,
        w: (x2 - x1).max(0.0),
        h: (y2 - y1).max(0.0),
    }
}

/// Converts a `[0.0, 1.0]` [`NormalizedRect`] back into a `[0..=1000]` `[x1, y1, x2, y2]` box.
#[expect(
    dead_code,
    reason = "kept for frozen contract and Wave 2 coordinate round-tripping"
)]
pub(crate) fn normalized_rect_to_bbox_u16(rect: NormalizedRect) -> [u16; 4] {
    let x = clamp_unit_f32(rect.x);
    let y = clamp_unit_f32(rect.y);
    let w = clamp_unit_f32(rect.w).min(1.0 - x);
    let h = clamp_unit_f32(rect.h).min(1.0 - y);
    let scale = f32::from(NORMALIZED_COORD_MAX);
    [
        round_norm_u16(x * scale),
        round_norm_u16(y * scale),
        round_norm_u16((x + w) * scale),
        round_norm_u16((y + h) * scale),
    ]
}

#[expect(dead_code, reason = "helper for normalized_rect_to_bbox_u16")]
fn round_norm_u16(value: f32) -> u16 {
    if !value.is_finite() || value <= 0.0 {
        return 0;
    }
    let clamped = value.round().clamp(0.0, f32::from(NORMALIZED_COORD_MAX));
    #[expect(
        clippy::as_conversions,
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        reason = "value is finite, non-negative, rounded, and clamped to 0..=1000"
    )]
    {
        clamped as u16
    }
}

/// Classifies a clustered bubble's semantic role from its geometry, line count, and text.
pub(crate) fn classify_bubble_role(bbox: [u16; 4], line_count: usize, text: &str) -> BubbleRole {
    let trimmed = text.trim();
    if (trimmed.starts_with('(') && trimmed.ends_with(')'))
        || (trimmed.starts_with('（') && trimmed.ends_with('）'))
    {
        return BubbleRole::Thought;
    }

    let width = bbox[2].saturating_sub(bbox[0]);
    let height = bbox[3].saturating_sub(bbox[1]);
    let char_count = trimmed.chars().count();

    if line_count <= 1 && (char_count <= 2 || is_likely_sfx_text(trimmed)) {
        return BubbleRole::Sfx;
    }

    let is_edge_band = bbox[1] <= 70 || bbox[3] >= 930;
    let is_wide_box = width > height.saturating_mul(2) && width >= 220;
    if is_edge_band && is_wide_box {
        return BubbleRole::Narration;
    }

    BubbleRole::Dialogue
}

fn is_likely_sfx_text(text: &str) -> bool {
    let mut has_alnum = false;
    let mut non_punct = 0_usize;
    for ch in text.chars() {
        if ch.is_alphanumeric() {
            has_alnum = true;
            non_punct += 1;
        } else if !ch.is_whitespace() && !ch.is_ascii_punctuation() {
            non_punct += 1;
        }
    }
    !has_alnum || non_punct <= 2
}

/// Clusters proximate OCR boxes into unified speech bubbles and sorts them in natural reading
/// order (`Manga`: RTL + TTB; `Webtoon`: TTB).
pub(crate) fn cluster_and_order_bubbles(
    lines: &[RawOcrBox],
    layout: ReadingLayoutMode,
) -> Vec<ClusteredBubble> {
    let valid: Vec<&RawOcrBox> = lines
        .iter()
        .filter(|b| !b.text.trim().is_empty() && b.bbox[2] > b.bbox[0] && b.bbox[3] > b.bbox[1])
        .collect();

    if valid.is_empty() {
        return Vec::new();
    }

    let n = valid.len();
    let mut parent: Vec<usize> = (0..n).collect();

    for i in 0..n {
        for j in (i + 1)..n {
            if boxes_are_proximate(valid[i].bbox, valid[j].bbox) {
                union(&mut parent, i, j);
            }
        }
    }

    let mut groups: Vec<Vec<&RawOcrBox>> = vec![Vec::new(); n];
    for (idx, item) in valid.iter().enumerate() {
        let root = find(&mut parent, idx);
        groups[root].push(item);
    }

    let mut bubbles: Vec<ClusteredBubble> = groups
        .into_iter()
        .filter(|g| !g.is_empty())
        .map(|mut group| {
            sort_lines_inside_bubble(&mut group, layout);
            let mut min_x = u16::MAX;
            let mut min_y = u16::MAX;
            let mut max_x = 0_u16;
            let mut max_y = 0_u16;
            let mut conf_sum = 0.0_f32;
            let mut texts = Vec::with_capacity(group.len());

            for item in &group {
                min_x = min_x.min(item.bbox[0]);
                min_y = min_y.min(item.bbox[1]);
                max_x = max_x.max(item.bbox[2]);
                max_y = max_y.max(item.bbox[3]);
                conf_sum += clamp_unit_f32(item.confidence);
                texts.push(item.text.trim());
            }

            let bbox = [min_x, min_y, max_x, max_y];
            let source_text = join_bubble_lines(&texts);
            let role = classify_bubble_role(bbox, group.len(), &source_text);
            #[expect(
                clippy::as_conversions,
                clippy::cast_precision_loss,
                reason = "group.len() is a small OCR line count per bubble"
            )]
            let confidence = conf_sum / (group.len() as f32);

            ClusteredBubble {
                id: 0,
                bbox,
                rect: bbox_u16_to_normalized_rect(bbox),
                source_text,
                role,
                confidence,
            }
        })
        .collect();

    order_bubbles_in_reading_order(&mut bubbles, layout);

    for (idx, bubble) in bubbles.iter_mut().enumerate() {
        bubble.id = u32::try_from(idx + 1).unwrap_or(u32::MAX);
    }

    bubbles
}

fn is_cjk_or_kana(ch: char) -> bool {
    matches!(
        u32::from(ch),
        0x3000..=0x30FF | 0x3400..=0x4DBF | 0x4E00..=0x9FFF | 0xF900..=0xFAFF | 0xFF00..=0xFFEF
    )
}

fn join_bubble_lines(lines: &[&str]) -> String {
    let mut out = String::new();
    for &seg in lines {
        let trimmed = seg.trim();
        if trimmed.is_empty() {
            continue;
        }
        if let (Some(prev), Some(next)) = (out.chars().last(), trimmed.chars().next())
            && !(is_cjk_or_kana(prev) && is_cjk_or_kana(next))
        {
            out.push(' ');
        }
        out.push_str(trimmed);
    }
    out
}

/// Orders constituent OCR line boxes inside one speech bubble:
/// - Vertical manga columns (predominantly tall/narrow boxes in `Manga` layout): right-to-left,
///   then top-to-bottom.
/// - Horizontal lines: top-to-bottom, then left-to-right.
fn sort_lines_inside_bubble(group: &mut [&RawOcrBox], layout: ReadingLayoutMode) {
    if group.len() <= 1 {
        return;
    }
    let vertical_count = group
        .iter()
        .filter(|b| {
            let w = u32::from(b.bbox[2].saturating_sub(b.bbox[0]));
            let h = u32::from(b.bbox[3].saturating_sub(b.bbox[1]));
            h.saturating_mul(4) > w.saturating_mul(5)
        })
        .count();
    let is_vertical_rtl =
        layout == ReadingLayoutMode::Manga && vertical_count.saturating_mul(2) >= group.len();

    if is_vertical_rtl {
        group.sort_by(|a, b| {
            let a_cx = u32::midpoint(u32::from(a.bbox[0]), u32::from(a.bbox[2]));
            let b_cx = u32::midpoint(u32::from(b.bbox[0]), u32::from(b.bbox[2]));
            b_cx.cmp(&a_cx)
                .then_with(|| a.bbox[1].cmp(&b.bbox[1]))
                .then_with(|| b.bbox[2].cmp(&a.bbox[2]))
        });
    } else {
        group.sort_by(|a, b| {
            a.bbox[1]
                .cmp(&b.bbox[1])
                .then_with(|| a.bbox[0].cmp(&b.bbox[0]))
        });
    }
}

/// Deterministic, strictly total-ordered reading-order sort (`Manga`: banded RTL + TTB;
/// `Webtoon`: strict TTB + LTR). Avoids non-transitive pairwise overlap comparators.
fn order_bubbles_in_reading_order(bubbles: &mut Vec<ClusteredBubble>, layout: ReadingLayoutMode) {
    if bubbles.len() <= 1 {
        return;
    }
    match layout {
        ReadingLayoutMode::Webtoon => {
            bubbles.sort_by(|a, b| {
                a.bbox[1]
                    .cmp(&b.bbox[1])
                    .then_with(|| a.bbox[0].cmp(&b.bbox[0]))
            });
        }
        ReadingLayoutMode::Manga => {
            // 1. Sort strictly top-to-bottom (ties right-to-left).
            bubbles.sort_by(|a, b| {
                a.bbox[1]
                    .cmp(&b.bbox[1])
                    .then_with(|| b.bbox[2].cmp(&a.bbox[2]))
                    .then_with(|| b.bbox[0].cmp(&a.bbox[0]))
            });

            // 2. Partition into vertical reading bands where consecutive bubbles share >=30%
            //    vertical overlap with the active band, then sort each band strictly RTL.
            let mut bands: Vec<(u16, u16, Vec<ClusteredBubble>)> = Vec::new();
            for bubble in bubbles.drain(..) {
                let b_top = bubble.bbox[1];
                let b_bot = bubble.bbox[3];
                let b_h = b_bot.saturating_sub(b_top);
                if let Some((band_top, band_bot, items)) = bands.last_mut() {
                    let overlap = (*band_bot)
                        .min(b_bot)
                        .saturating_sub((*band_top).max(b_top));
                    let band_h = band_bot.saturating_sub(*band_top);
                    let min_h = b_h.min(band_h);
                    if min_h > 0 && u32::from(overlap) * 10 >= u32::from(min_h) * 3 {
                        *band_top = (*band_top).min(b_top);
                        *band_bot = (*band_bot).max(b_bot);
                        items.push(bubble);
                        continue;
                    }
                }
                bands.push((b_top, b_bot, vec![bubble]));
            }

            for (_, _, mut band) in bands {
                band.sort_by(|a, b| {
                    let a_cx = u32::midpoint(u32::from(a.bbox[0]), u32::from(a.bbox[2]));
                    let b_cx = u32::midpoint(u32::from(b.bbox[0]), u32::from(b.bbox[2]));
                    b_cx.cmp(&a_cx)
                        .then_with(|| a.bbox[1].cmp(&b.bbox[1]))
                        .then_with(|| b.bbox[2].cmp(&a.bbox[2]))
                });
                bubbles.extend(band);
            }
        }
    }
}

/// Extracts clean dialogue/narration text from clustered bubbles for context scanning,
/// stripping SFX and short noise (`< 2` chars).
pub(crate) fn filter_context_scan_text(bubbles: &[ClusteredBubble]) -> String {
    bubbles
        .iter()
        .filter(|b| b.role != BubbleRole::Sfx)
        .map(|b| b.source_text.trim())
        .filter(|t| t.chars().count() >= 2 && !is_likely_sfx_text(t))
        .collect::<Vec<_>>()
        .join("\n")
}

fn boxes_are_proximate(a: [u16; 4], b: [u16; 4]) -> bool {
    let a_h = a[3].saturating_sub(a[1]);
    let b_h = b[3].saturating_sub(b[1]);
    let avg_h = u32::midpoint(u32::from(a_h), u32::from(b_h));
    let v_thresh = u16::try_from((avg_h * 9 / 10).max(25)).unwrap_or(u16::MAX);
    let h_thresh = u16::try_from((avg_h * 8 / 10).max(25)).unwrap_or(u16::MAX);

    let h_gap = if a[2] < b[0] {
        b[0].saturating_sub(a[2])
    } else {
        a[0].saturating_sub(b[2])
    };

    let v_gap = if a[3] < b[1] {
        b[1].saturating_sub(a[3])
    } else {
        a[1].saturating_sub(b[3])
    };

    h_gap <= h_thresh && v_gap <= v_thresh
}

fn find(parent: &mut [usize], mut x: usize) -> usize {
    while parent[x] != x {
        parent[x] = parent[parent[x]];
        x = parent[x];
    }
    x
}

fn union(parent: &mut [usize], a: usize, b: usize) {
    let ra = find(parent, a);
    let rb = find(parent, b);
    if ra != rb {
        parent[rb] = ra;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn clusters_proximate_lines_and_sorts_manga_rtl_ttb() {
        let lines = vec![
            RawOcrBox {
                bbox: [100, 100, 220, 130],
                text: "Left".to_owned(),
                confidence: 0.9,
            },
            RawOcrBox {
                bbox: [105, 135, 215, 165],
                text: "bubble".to_owned(),
                confidence: 0.8,
            },
            RawOcrBox {
                bbox: [700, 100, 820, 140],
                text: "Right".to_owned(),
                confidence: 0.95,
            },
        ];

        let bubbles = cluster_and_order_bubbles(&lines, ReadingLayoutMode::Manga);
        assert_eq!(bubbles.len(), 2, "two distinct bubbles expected");
        assert_eq!(bubbles[0].id, 1, "first bubble id is 1");
        assert_eq!(
            bubbles[0].source_text, "Right",
            "right bubble comes first in manga"
        );
        assert_eq!(bubbles[1].id, 2, "second bubble id is 2");
        assert_eq!(bubbles[1].source_text, "Left bubble", "left lines merged");
    }

    #[test]
    fn sorts_vertical_japanese_columns_rtl_without_spurious_spaces() {
        let lines = vec![
            RawOcrBox {
                bbox: [400, 100, 430, 240],
                text: "世界".to_owned(),
                confidence: 0.92,
            },
            RawOcrBox {
                bbox: [440, 100, 470, 240],
                text: "こんにちは".to_owned(),
                confidence: 0.95,
            },
        ];
        let bubbles = cluster_and_order_bubbles(&lines, ReadingLayoutMode::Manga);
        assert_eq!(bubbles.len(), 1, "adjacent vertical columns merge");
        assert_eq!(
            bubbles[0].source_text, "こんにちは世界",
            "right column must precede left column with no CJK space"
        );
    }

    #[test]
    fn staircase_overlapping_bubbles_never_violate_total_order() {
        // Staircase pattern where consecutive bubbles overlap vertically across many rows.
        let mut lines = Vec::new();
        for i in 0..24_u16 {
            let y1 = i.saturating_mul(25);
            let x1 = ((i % 4) * 240).min(850);
            lines.push(RawOcrBox {
                bbox: [x1, y1, x1 + 90, y1 + 45],
                text: format!("B{i}"),
                confidence: 0.9,
            });
        }
        let bubbles = cluster_and_order_bubbles(&lines, ReadingLayoutMode::Manga);
        assert!(
            !bubbles.is_empty(),
            "staircase bubbles ordered without panic"
        );
        for (idx, b) in bubbles.iter().enumerate() {
            assert_eq!(
                b.id,
                u32::try_from(idx + 1).expect("small index"),
                "sequential 1-based ids assigned"
            );
        }
    }

    #[test]
    fn sorts_webtoon_top_to_bottom() {
        let lines = vec![
            RawOcrBox {
                bbox: [700, 300, 850, 350],
                text: "Second".to_owned(),
                confidence: 0.9,
            },
            RawOcrBox {
                bbox: [100, 100, 250, 150],
                text: "First".to_owned(),
                confidence: 0.9,
            },
        ];
        let bubbles = cluster_and_order_bubbles(&lines, ReadingLayoutMode::Webtoon);
        assert_eq!(bubbles.len(), 2, "two webtoon bubbles");
        assert_eq!(
            bubbles[0].source_text, "First",
            "top bubble first in webtoon"
        );
        assert_eq!(
            bubbles[1].source_text, "Second",
            "bottom bubble second in webtoon"
        );
    }

    #[test]
    fn filters_sfx_and_short_noise_for_context_scan() {
        let bubbles = vec![
            ClusteredBubble {
                id: 1,
                bbox: [100, 100, 200, 140],
                rect: bbox_u16_to_normalized_rect([100, 100, 200, 140]),
                source_text: "!".to_owned(),
                role: BubbleRole::Sfx,
                confidence: 0.9,
            },
            ClusteredBubble {
                id: 2,
                bbox: [300, 100, 500, 180],
                rect: bbox_u16_to_normalized_rect([300, 100, 500, 180]),
                source_text: "Hello Akira!".to_owned(),
                role: BubbleRole::Dialogue,
                confidence: 0.95,
            },
        ];
        assert_eq!(
            filter_context_scan_text(&bubbles),
            "Hello Akira!",
            "SFX and short noise stripped"
        );
    }
}
