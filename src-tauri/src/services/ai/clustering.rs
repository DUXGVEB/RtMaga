//! Spatial OCR box clustering, reading-order sorting, role classification, and context-scan
//! text filtering.

use std::cmp::Ordering;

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
            group.sort_by(|a, b| {
                a.bbox[1]
                    .cmp(&b.bbox[1])
                    .then_with(|| a.bbox[0].cmp(&b.bbox[0]))
            });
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
            let source_text = texts.join(" ");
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

    bubbles.sort_by(|a, b| compare_reading_order(a.bbox, b.bbox, layout));

    for (idx, bubble) in bubbles.iter_mut().enumerate() {
        bubble.id = u32::try_from(idx + 1).unwrap_or(u32::MAX);
    }

    bubbles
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

fn compare_reading_order(a: [u16; 4], b: [u16; 4], layout: ReadingLayoutMode) -> Ordering {
    match layout {
        ReadingLayoutMode::Webtoon => a[1].cmp(&b[1]).then_with(|| a[0].cmp(&b[0])),
        ReadingLayoutMode::Manga => {
            let overlap_y = a[3].min(b[3]).saturating_sub(a[1].max(b[1]));
            let min_h = a[3].saturating_sub(a[1]).min(b[3].saturating_sub(b[1]));
            if min_h > 0 && u32::from(overlap_y) * 10 >= u32::from(min_h) * 3 {
                let a_cx = u32::midpoint(u32::from(a[0]), u32::from(a[2]));
                let b_cx = u32::midpoint(u32::from(b[0]), u32::from(b[2]));
                b_cx.cmp(&a_cx).then_with(|| a[1].cmp(&b[1]))
            } else {
                a[1].cmp(&b[1]).then_with(|| b[2].cmp(&a[2]))
            }
        }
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
