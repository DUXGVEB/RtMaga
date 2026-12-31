use std::collections::HashMap;

use crate::ai_translate::glossary::GlossaryMissingWarning;
use crate::ai_translate::{
    AI_PIPELINE_SCHEMA_VERSION, DialogueExtractJson, MaskRect, NormRect, PageRenderJson, TextAlign,
    TextDirection, TranslatedBubbleLayer, TranslatedDialogueJson,
};

#[derive(Debug, Clone)]
pub struct RenderCompileOptions {
    pub engine_label: String,
    pub target_lang: String,
    pub font_scale_percent: u8,
    pub partial: bool,
    pub fallback_used: bool,
}

#[expect(
    clippy::as_conversions,
    clippy::cast_precision_loss,
    reason = "page dimensions and line counts are small bounded integers"
)]
fn u32_to_f32(v: u32) -> f32 {
    v as f32
}

#[expect(
    clippy::as_conversions,
    clippy::cast_precision_loss,
    reason = "wrapped line count per speech bubble is small"
)]
fn usize_to_f32(v: usize) -> f32 {
    v as f32
}

fn is_horizontal_target(lang: &str) -> bool {
    !matches!(lang.trim(), "ja" | "zh" | "zh-TW")
}

fn is_wide_char(c: char) -> bool {
    matches!(
        c,
        '\u{3000}'..='\u{30FF}'
            | '\u{3400}'..='\u{4DBF}'
            | '\u{4E00}'..='\u{9FFF}'
            | '\u{AC00}'..='\u{D7AF}'
            | '\u{FF00}'..='\u{FFEF}'
    )
}

fn estimate_text_width_em(s: &str) -> f32 {
    let mut width = 0.0_f32;
    for c in s.chars() {
        if c.is_whitespace() {
            width += 0.32;
        } else if is_wide_char(c) {
            width += 1.02;
        } else if c.is_uppercase() {
            width += 0.74;
        } else if matches!(
            c,
            'i' | 'l' | 'I' | '!' | '.' | ',' | ':' | ';' | '\'' | '|'
        ) {
            width += 0.34;
        } else if !c.is_ascii() {
            width += 0.62;
        } else {
            width += 0.60;
        }
    }
    width
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum WrapMode {
    WholeWordsOnly,
    BreakLongWords,
}

fn wrap_text_for_width(
    text: &str,
    max_width_px: f32,
    font_px: f32,
    mode: WrapMode,
) -> Option<Vec<String>> {
    let trimmed = text.trim();
    if trimmed.is_empty() {
        return Some(Vec::new());
    }
    let max_em = (max_width_px / font_px.max(1.0)).max(1.2);
    let has_spaces = trimmed.contains(' ');
    if !has_spaces {
        if mode == WrapMode::WholeWordsOnly
            && !trimmed.chars().any(is_wide_char)
            && estimate_text_width_em(trimmed) > max_em
        {
            return None;
        }
        let mut lines = Vec::new();
        let mut cur = String::new();
        let mut cur_em = 0.0_f32;
        for c in trimmed.chars() {
            let cw = if is_wide_char(c) { 1.02 } else { 0.62 };
            if !cur.is_empty() && cur_em + cw > max_em {
                lines.push(cur);
                cur = String::new();
                cur_em = 0.0;
            }
            cur.push(c);
            cur_em += cw;
        }
        if !cur.is_empty() {
            lines.push(cur);
        }
        return Some(lines);
    }

    let mut lines = Vec::new();
    let mut cur = String::new();
    let mut cur_em = 0.0_f32;
    for word in trimmed.split_whitespace() {
        let w_em = estimate_text_width_em(word);
        if cur.is_empty() {
            if w_em > max_em && word.chars().count() > 2 {
                if mode == WrapMode::WholeWordsOnly {
                    return None;
                }
                let mut sub = String::new();
                let mut sub_em = 0.0_f32;
                for c in word.chars() {
                    let cw = if is_wide_char(c) { 1.02 } else { 0.62 };
                    if !sub.is_empty() && sub_em + cw > max_em {
                        lines.push(sub);
                        sub = String::new();
                        sub_em = 0.0;
                    }
                    sub.push(c);
                    sub_em += cw;
                }
                cur = sub;
                cur_em = sub_em;
            } else {
                cur.push_str(word);
                cur_em = w_em;
            }
        } else if cur_em + 0.32 + w_em <= max_em {
            cur.push(' ');
            cur.push_str(word);
            cur_em += 0.32 + w_em;
        } else {
            lines.push(std::mem::take(&mut cur));
            if w_em > max_em && word.chars().count() > 2 {
                if mode == WrapMode::WholeWordsOnly {
                    return None;
                }
                let mut sub = String::new();
                let mut sub_em = 0.0_f32;
                for c in word.chars() {
                    let cw = if is_wide_char(c) { 1.02 } else { 0.62 };
                    if !sub.is_empty() && sub_em + cw > max_em {
                        lines.push(sub);
                        sub = String::new();
                        sub_em = 0.0;
                    }
                    sub.push(c);
                    sub_em += cw;
                }
                cur = sub;
                cur_em = sub_em;
            } else {
                cur.push_str(word);
                cur_em = w_em;
            }
        }
    }
    if !cur.is_empty() {
        lines.push(cur);
    }
    Some(lines)
}

fn fit_font_and_wrap(
    text: &str,
    width_px: f32,
    height_px: f32,
    scale_factor: f32,
) -> (f32, Vec<String>) {
    let min_font = (11.0 * scale_factor).clamp(9.5, 20.0);
    let max_font = (38.0 * scale_factor).clamp(min_font, 46.0);
    let line_height = 1.22_f32;
    let usable_w = width_px * 0.94;
    let usable_h = height_px * 0.94;
    let mut lo = min_font;
    let mut hi = max_font;
    let mut best_font = min_font;
    let mut found_whole = false;
    let mut best_lines = wrap_text_for_width(text, usable_w, min_font, WrapMode::WholeWordsOnly)
        .unwrap_or_else(|| {
            wrap_text_for_width(text, usable_w, min_font, WrapMode::BreakLongWords)
                .unwrap_or_default()
        });

    for _ in 0..12 {
        let mid = f32::midpoint(lo, hi);
        if let Some(lines) = wrap_text_for_width(text, usable_w, mid, WrapMode::WholeWordsOnly) {
            let total_h = usize_to_f32(lines.len()) * mid * line_height;
            let max_line_px = lines
                .iter()
                .map(|l| estimate_text_width_em(l) * mid)
                .fold(0.0_f32, f32::max);
            if total_h <= usable_h && max_line_px <= usable_w {
                best_font = mid;
                best_lines = lines;
                found_whole = true;
                lo = mid;
                continue;
            }
        }
        hi = mid;
    }

    if !found_whole {
        let mut b_lo = min_font;
        let mut b_hi = max_font;
        for _ in 0..10 {
            let mid = f32::midpoint(b_lo, b_hi);
            let lines = wrap_text_for_width(text, usable_w, mid, WrapMode::BreakLongWords)
                .unwrap_or_default();
            let total_h = usize_to_f32(lines.len()) * mid * line_height;
            let max_line_px = lines
                .iter()
                .map(|l| estimate_text_width_em(l) * mid)
                .fold(0.0_f32, f32::max);
            if total_h <= usable_h && max_line_px <= usable_w {
                best_font = mid;
                best_lines = lines;
                b_lo = mid;
            } else {
                b_hi = mid;
            }
        }
    }
    (best_font, best_lines)
}

fn parse_rgb_hex(hex: &str) -> (f32, f32, f32) {
    let clean = hex.trim().trim_start_matches('#');
    if clean.len() != 6 {
        return (1.0, 1.0, 1.0);
    }
    let r = u8::from_str_radix(&clean[0..2], 16).unwrap_or(255);
    let g = u8::from_str_radix(&clean[2..4], 16).unwrap_or(255);
    let b = u8::from_str_radix(&clean[4..6], 16).unwrap_or(255);
    (
        f32::from(r) / 255.0,
        f32::from(g) / 255.0,
        f32::from(b) / 255.0,
    )
}

fn relative_luminance(hex: &str) -> f32 {
    let (r, g, b) = parse_rgb_hex(hex);
    0.2126 * r + 0.7152 * g + 0.0722 * b
}

fn rects_overlap(a: &NormRect, b: &NormRect) -> bool {
    a.x < (b.x + b.w) && (a.x + a.w) > b.x && a.y < (b.y + b.h) && (a.y + a.h) > b.y
}

fn clip_mask_against_neighbors(rect: &mut NormRect, others: &[NormRect]) {
    for other in others {
        if !rects_overlap(rect, other) {
            continue;
        }
        let overlap_left = (other.x + other.w) - rect.x;
        let overlap_right = (rect.x + rect.w) - other.x;
        let overlap_top = (other.y + other.h) - rect.y;
        let overlap_bottom = (rect.y + rect.h) - other.y;
        let min_ov = overlap_left
            .min(overlap_right)
            .min(overlap_top)
            .min(overlap_bottom);
        if (min_ov - overlap_left).abs() < f32::EPSILON && rect.w > overlap_left + 0.015 {
            rect.x += overlap_left;
            rect.w -= overlap_left;
        } else if (min_ov - overlap_right).abs() < f32::EPSILON && rect.w > overlap_right + 0.015 {
            rect.w -= overlap_right;
        } else if (min_ov - overlap_top).abs() < f32::EPSILON && rect.h > overlap_top + 0.015 {
            rect.y += overlap_top;
            rect.h -= overlap_top;
        } else if rect.h > overlap_bottom + 0.015 {
            rect.h -= overlap_bottom;
        }
    }
}

struct LayerLayoutCtx {
    canonical_w: f32,
    canonical_h: f32,
    scale_factor: f32,
    horiz_target: bool,
}

fn resolve_mask_colors(item: &crate::ai_translate::DialogueItem) -> (String, String, String) {
    let lum = relative_luminance(&item.bg);
    if !item.uniform {
        if lum >= 0.42 {
            (
                "#F8F8F8".to_owned(),
                "#111111".to_owned(),
                "#FFFFFF".to_owned(),
            )
        } else {
            (
                "#181818".to_owned(),
                "#F8F8F8".to_owned(),
                "#111111".to_owned(),
            )
        }
    } else if lum >= 0.45 {
        (item.bg.clone(), "#111111".to_owned(), "#FFFFFF".to_owned())
    } else {
        (item.bg.clone(), "#F8F8F8".to_owned(), "#111111".to_owned())
    }
}

fn compute_layer_boxes(
    item: &crate::ai_translate::DialogueItem,
    neighbors: &[NormRect],
    ctx: &LayerLayoutCtx,
) -> (NormRect, NormRect) {
    let (pad_left, pad_right, pad_y) = if item.dir == TextDirection::Vertical {
        (
            (item.bbox[2] * 0.12).clamp(0.010, 0.024),
            (item.bbox[2] * 0.24).clamp(0.016, 0.034),
            (item.bbox[3] * 0.06).clamp(0.009, 0.022),
        )
    } else {
        let px = (item.bbox[2] * 0.06).clamp(0.008, 0.020);
        (px, px, (item.bbox[3] * 0.10).clamp(0.008, 0.022))
    };

    let mask_left = (item.bbox[0] - pad_left).clamp(0.0, 0.99);
    let mask_top = (item.bbox[1] - pad_y).clamp(0.0, 0.99);
    let mask_right = (item.bbox[0] + item.bbox[2] + pad_right).clamp(mask_left + 0.01, 1.0);
    let mask_bottom = (item.bbox[1] + item.bbox[3] + pad_y).clamp(mask_top + 0.01, 1.0);
    let mut mask_norm = NormRect {
        x: mask_left,
        y: mask_top,
        w: (mask_right - mask_left).max(0.01),
        h: (mask_bottom - mask_top).max(0.01),
    };

    let mut text_box = NormRect {
        x: item.bbox[0].clamp(0.0, 0.99),
        y: item.bbox[1].clamp(0.0, 0.99),
        w: item.bbox[2].clamp(0.01, 1.0 - item.bbox[0].clamp(0.0, 0.99)),
        h: item.bbox[3].clamp(0.01, 1.0 - item.bbox[1].clamp(0.0, 0.99)),
    };

    if let Some(bb) = item.bubble_bbox
        && item.uniform
    {
        let b_left = bb[0].clamp(0.0, 0.99);
        let b_top = bb[1].clamp(0.0, 0.99);
        let b_right = (bb[0] + bb[2]).clamp(b_left + 0.01, 1.0);
        let b_bottom = (bb[1] + bb[3]).clamp(b_top + 0.01, 1.0);
        let union_left = mask_norm.x.min(b_left);
        let union_top = mask_norm.y.min(b_top);
        let union_right = (mask_norm.x + mask_norm.w).max(b_right);
        let union_bottom = (mask_norm.y + mask_norm.h).max(b_bottom);
        let mut clipped_mask = NormRect {
            x: union_left,
            y: union_top,
            w: (union_right - union_left).max(0.01),
            h: (union_bottom - union_top).max(0.01),
        };
        clip_mask_against_neighbors(&mut clipped_mask, neighbors);
        mask_norm = clipped_mask;
        let inset_x = (mask_norm.w * 0.05).clamp(0.003, 0.012);
        let inset_y = (mask_norm.h * 0.05).clamp(0.003, 0.012);
        text_box = NormRect {
            x: (mask_norm.x + inset_x).min(mask_norm.x + mask_norm.w - 0.01),
            y: (mask_norm.y + inset_y).min(mask_norm.y + mask_norm.h - 0.01),
            w: (mask_norm.w - inset_x * 2.0).max(0.01),
            h: (mask_norm.h - inset_y * 2.0).max(0.01),
        };
    } else {
        let pixel_w = text_box.w * ctx.canonical_w;
        let pixel_h = text_box.h * ctx.canonical_h;
        if item.dir == TextDirection::Vertical && ctx.horiz_target && pixel_w < pixel_h * 0.65 {
            let target_w = if item.uniform {
                (text_box.w * 1.65).clamp(0.11, 0.30)
            } else {
                (text_box.w * 1.35).clamp(0.09, 0.24)
            };
            let cx = text_box.x + text_box.w * 0.5;
            let expanded = NormRect {
                x: (cx - target_w * 0.5).clamp(0.0, (1.0 - target_w).max(0.0)),
                y: text_box.y,
                w: target_w.min(1.0),
                h: text_box.h,
            };
            if !neighbors.iter().any(|n| rects_overlap(&expanded, n)) {
                text_box = expanded.clone();
                let left = mask_norm.x.min((expanded.x - pad_left * 0.5).max(0.0));
                let right = (mask_norm.x + mask_norm.w)
                    .max((expanded.x + expanded.w + pad_right * 0.5).min(1.0));
                mask_norm.x = left;
                mask_norm.w = (right - left).min(1.0 - left);
            }
        }
        clip_mask_against_neighbors(&mut mask_norm, neighbors);
        let inset_x = (mask_norm.w * 0.03).clamp(0.002, 0.008);
        let inset_y = (mask_norm.h * 0.03).clamp(0.002, 0.008);
        text_box.x = (mask_norm.x + inset_x).min(mask_norm.x + mask_norm.w - 0.01);
        text_box.y = (mask_norm.y + inset_y).min(mask_norm.y + mask_norm.h - 0.01);
        text_box.w = (mask_norm.w - inset_x * 2.0).max(0.01);
        text_box.h = (mask_norm.h - inset_y * 2.0).max(0.01);
    }

    (mask_norm, text_box)
}

fn compile_single_layer(
    item: &crate::ai_translate::DialogueItem,
    translated_text: String,
    neighbors: &[NormRect],
    ctx: &LayerLayoutCtx,
) -> TranslatedBubbleLayer {
    let (mask_norm, text_box) = compute_layer_boxes(item, neighbors, ctx);
    let width_px = (text_box.w * ctx.canonical_w).max(24.0);
    let height_px = (text_box.h * ctx.canonical_h).max(20.0);
    let (font_px, lines) =
        fit_font_and_wrap(&translated_text, width_px, height_px, ctx.scale_factor);
    let (mask_fill, color, stroke) = resolve_mask_colors(item);

    TranslatedBubbleLayer {
        id: item.id,
        mask: MaskRect {
            x: mask_norm.x,
            y: mask_norm.y,
            w: mask_norm.w,
            h: mask_norm.h,
            rx: (mask_norm.w.min(mask_norm.h) * 0.26).clamp(0.006, 0.030),
            fill: mask_fill,
            feather: if item.uniform { 1.0 } else { 2.5 },
        },
        text_box,
        lines,
        font_px,
        line_height: 1.22,
        align: TextAlign::Center,
        color,
        stroke,
        stroke_px: (font_px * 0.12).clamp(1.5, 3.5),
        original: item.raw.clone(),
        translated: translated_text,
        missing_glossary_terms: Vec::new(),
    }
}

pub fn compile_page_render_json(
    dialogue: &DialogueExtractJson,
    translated: &TranslatedDialogueJson,
    opts: &RenderCompileOptions,
) -> PageRenderJson {
    let by_id: HashMap<u16, &str> = translated.d.iter().map(|l| (l.id, l.t.as_str())).collect();
    let aspect = u32_to_f32(dialogue.h.max(1)) / u32_to_f32(dialogue.w.max(1));
    let layout_ctx = LayerLayoutCtx {
        canonical_w: 1000.0,
        canonical_h: (1000.0 * aspect).max(100.0),
        scale_factor: f32::from(opts.font_scale_percent.clamp(80, 130)) / 100.0,
        horiz_target: is_horizontal_target(&opts.target_lang),
    };

    let base_rects: Vec<NormRect> = dialogue
        .items
        .iter()
        .map(|it| NormRect {
            x: it.bbox[0],
            y: it.bbox[1],
            w: it.bbox[2],
            h: it.bbox[3],
        })
        .collect();

    let mut layers = Vec::with_capacity(dialogue.items.len());
    for (idx, item) in dialogue.items.iter().enumerate() {
        let translated_text = by_id
            .get(&item.id)
            .copied()
            .filter(|s| !s.trim().is_empty())
            .unwrap_or(item.raw.as_str())
            .trim()
            .to_owned();
        if translated_text.is_empty() {
            continue;
        }
        let neighbors: Vec<NormRect> = base_rects
            .iter()
            .enumerate()
            .filter_map(|(i, r)| (i != idx).then_some(r.clone()))
            .collect();
        layers.push(compile_single_layer(
            item,
            translated_text,
            &neighbors,
            &layout_ctx,
        ));
    }

    PageRenderJson {
        v: AI_PIPELINE_SCHEMA_VERSION,
        page_hash: dialogue.page_hash.clone(),
        engine: opts.engine_label.clone(),
        src_lang: dialogue.src_lang.clone(),
        target_lang: opts.target_lang.clone(),
        w: dialogue.w,
        h: dialogue.h,
        partial: opts.partial,
        fallback_used: opts.fallback_used,
        layers,
        glossary_warnings: Vec::new(),
    }
}

pub fn attach_glossary_warnings(
    render: &mut PageRenderJson,
    warnings: Vec<GlossaryMissingWarning>,
) {
    if warnings.is_empty() {
        render.glossary_warnings.clear();
        for layer in &mut render.layers {
            layer.missing_glossary_terms.clear();
        }
        return;
    }
    for layer in &mut render.layers {
        layer.missing_glossary_terms = warnings
            .iter()
            .filter(|w| w.bubble_id == layer.id)
            .map(|w| w.expected_target.clone())
            .collect();
    }
    render.glossary_warnings = warnings;
}
