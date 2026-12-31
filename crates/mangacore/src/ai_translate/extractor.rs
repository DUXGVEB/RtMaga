use unicode_normalization::UnicodeNormalization;

use crate::ai_translate::{
    AI_PIPELINE_SCHEMA_VERSION, BubbleKind, DialogueExtractJson, DialogueItem, GlossaryTerm,
    OcrRawBlock, OcrRawJson, ReadingDirection, SfxMode, TextDirection, TranslatedDialogueLine,
};

#[derive(Debug, Clone)]
pub struct ExtractOptions {
    pub source_lang: String,
    pub reading_direction: ReadingDirection,
    pub sfx_mode: SfxMode,
}

impl Default for ExtractOptions {
    fn default() -> Self {
        Self {
            source_lang: "auto".to_owned(),
            reading_direction: ReadingDirection::Auto,
            sfx_mode: SfxMode::Skip,
        }
    }
}

#[expect(
    clippy::as_conversions,
    clippy::cast_precision_loss,
    reason = "image dimensions are bounded <= 32768px"
)]
fn u32_to_f32(v: u32) -> f32 {
    v as f32
}

#[expect(
    clippy::as_conversions,
    clippy::cast_precision_loss,
    reason = "line counts per bubble are small"
)]
fn usize_to_f32(v: usize) -> f32 {
    v as f32
}

fn is_hiragana_or_katakana(c: char) -> bool {
    matches!(c, '\u{3040}'..='\u{30FF}')
}

fn is_katakana_only_char(c: char) -> bool {
    matches!(c, '\u{30A0}'..='\u{30FF}' | '！' | '!' | '…')
}

fn is_cjk_ideograph(c: char) -> bool {
    matches!(c, '\u{3400}'..='\u{4DBF}' | '\u{4E00}'..='\u{9FFF}')
}

fn is_hangul(c: char) -> bool {
    matches!(c, '\u{AC00}'..='\u{D7AF}' | '\u{1100}'..='\u{11FF}')
}

fn is_cyrillic(c: char) -> bool {
    matches!(c, '\u{0400}'..='\u{04FF}')
}

fn is_thai(c: char) -> bool {
    matches!(c, '\u{0E00}'..='\u{0E7F}')
}

fn is_latin_letter(c: char) -> bool {
    matches!(
        c,
        'A'..='Z' | 'a'..='z' | '\u{00C0}'..='\u{024F}' | '\u{1E00}'..='\u{1EFF}'
    )
}

fn is_vietnamese_specific_lower(c: char) -> bool {
    matches!(
        c,
        'ă' | 'â'
            | 'đ'
            | 'ê'
            | 'ô'
            | 'ơ'
            | 'ư'
            | 'ạ'
            | 'ả'
            | 'ấ'
            | 'ầ'
            | 'ẩ'
            | 'ẫ'
            | 'ậ'
            | 'ắ'
            | 'ằ'
            | 'ẳ'
            | 'ẵ'
            | 'ặ'
            | 'ẹ'
            | 'ẻ'
            | 'ẽ'
            | 'ế'
            | 'ề'
            | 'ể'
            | 'ễ'
            | 'ệ'
            | 'ỉ'
            | 'ị'
            | 'ọ'
            | 'ỏ'
            | 'ố'
            | 'ồ'
            | 'ổ'
            | 'ỗ'
            | 'ộ'
            | 'ớ'
            | 'ờ'
            | 'ở'
            | 'ỡ'
            | 'ợ'
            | 'ụ'
            | 'ủ'
            | 'ứ'
            | 'ừ'
            | 'ử'
            | 'ữ'
            | 'ự'
            | 'ỳ'
            | 'ỷ'
            | 'ỹ'
            | 'ỵ'
    )
}

fn is_vietnamese_specific(c: char) -> bool {
    c.to_lowercase().any(is_vietnamese_specific_lower)
}

pub fn detect_script_and_lang(raw: &OcrRawJson) -> (String, String) {
    let mut kana = 0_usize;
    let mut cjk = 0_usize;
    let mut hangul = 0_usize;
    let mut cyrillic = 0_usize;
    let mut thai = 0_usize;
    let mut viet = 0_usize;
    let mut latin = 0_usize;
    let mut vi_block_votes = 0_usize;
    let mut en_block_votes = 0_usize;
    let mut french_votes = 0_usize;
    let mut spanish_votes = 0_usize;
    let mut german_votes = 0_usize;
    let mut indonesian_votes = 0_usize;

    for block in &raw.blocks {
        let block_lang = block.lang.trim().to_ascii_lowercase();
        let base_lang = block_lang.split('-').next().unwrap_or("");
        match base_lang {
            "vi" => vi_block_votes += 1,
            "en" => en_block_votes += 1,
            "fr" => french_votes += 1,
            "es" => spanish_votes += 1,
            "de" => german_votes += 1,
            "id" => indonesian_votes += 1,
            _ => {}
        }
        for line in &block.lines {
            for c in line.text.nfc() {
                if is_hiragana_or_katakana(c) {
                    kana += 1;
                } else if is_cjk_ideograph(c) {
                    cjk += 1;
                } else if is_hangul(c) {
                    hangul += 1;
                } else if is_cyrillic(c) {
                    cyrillic += 1;
                } else if is_thai(c) {
                    thai += 1;
                } else if is_latin_letter(c) {
                    latin += 1;
                    if is_vietnamese_specific(c) {
                        viet += 1;
                    }
                }
            }
        }
    }

    if (kana >= 2 && (kana * 2 >= latin || kana >= 5))
        || (kana >= 1 && cjk >= 1 && (kana + cjk) * 2 >= latin)
    {
        return ("japanese".to_owned(), "ja".to_owned());
    }
    if hangul >= 2 && (hangul * 2 >= latin || hangul >= 5) {
        return ("korean".to_owned(), "ko".to_owned());
    }
    if cjk >= 2 && (cjk * 3 >= latin || cjk >= 6) {
        return ("chinese".to_owned(), "zh".to_owned());
    }
    if cyrillic >= 2 {
        return ("cyrillic".to_owned(), "ru".to_owned());
    }
    if thai >= 2 {
        return ("thai".to_owned(), "th".to_owned());
    }
    if viet >= 2
        || (viet >= 1 && vi_block_votes > 0)
        || (latin >= 4 && vi_block_votes > 0 && vi_block_votes >= en_block_votes)
    {
        return ("latin".to_owned(), "vi".to_owned());
    }
    let euro_votes = [
        ("fr", french_votes),
        ("es", spanish_votes),
        ("de", german_votes),
        ("id", indonesian_votes),
    ];
    if let Some((lang_code, votes)) = euro_votes.into_iter().max_by_key(|&(_, v)| v)
        && votes > 0
        && votes > en_block_votes
    {
        return ("latin".to_owned(), lang_code.to_owned());
    }
    ("latin".to_owned(), "en".to_owned())
}

fn box_iou(a: [f32; 4], b: [f32; 4]) -> f32 {
    let x1 = a[0].max(b[0]);
    let y1 = a[1].max(b[1]);
    let x2 = a[2].min(b[2]);
    let y2 = a[3].min(b[3]);
    let iw = (x2 - x1).max(0.0);
    let ih = (y2 - y1).max(0.0);
    let inter = iw * ih;
    if inter <= 0.0 {
        return 0.0;
    }
    let area_a = ((a[2] - a[0]).max(0.0)) * ((a[3] - a[1]).max(0.0));
    let area_b = ((b[2] - b[0]).max(0.0)) * ((b[3] - b[1]).max(0.0));
    let union = area_a + area_b - inter;
    if union <= 0.0 { 0.0 } else { inter / union }
}

fn box_containment(a: [f32; 4], b: [f32; 4]) -> f32 {
    let x1 = a[0].max(b[0]);
    let y1 = a[1].max(b[1]);
    let x2 = a[2].min(b[2]);
    let y2 = a[3].min(b[3]);
    let iw = (x2 - x1).max(0.0);
    let ih = (y2 - y1).max(0.0);
    let inter = iw * ih;
    if inter <= 0.0 {
        return 0.0;
    }
    let area_a = ((a[2] - a[0]).max(0.0)) * ((a[3] - a[1]).max(0.0));
    let area_b = ((b[2] - b[0]).max(0.0)) * ((b[3] - b[1]).max(0.0));
    let min_area = area_a.min(area_b);
    if min_area <= 0.0 {
        0.0
    } else {
        inter / min_area
    }
}

fn block_quality_score(block: &OcrRawBlock) -> f32 {
    let mut score = 0.0_f32;
    for line in &block.lines {
        let chars = line.text.chars().filter(|c| !c.is_whitespace()).count();
        if chars == 0 {
            continue;
        }
        let conf = line.conf.clamp(0.1, 1.0);
        score += usize_to_f32(chars) * conf;
    }
    score
}

pub fn deduplicate_slice_blocks(blocks: Vec<OcrRawBlock>) -> Vec<OcrRawBlock> {
    let mut kept: Vec<OcrRawBlock> = Vec::with_capacity(blocks.len());
    for cand in blocks {
        let cand_score = block_quality_score(&cand);
        if let Some(pos) = kept.iter().position(|k| {
            box_iou(k.bbox, cand.bbox) >= 0.45 || box_containment(k.bbox, cand.bbox) >= 0.70
        }) {
            let existing_score = block_quality_score(&kept[pos]);
            if cand_score > existing_score {
                kept[pos] = cand;
            }
        } else {
            kept.push(cand);
        }
    }
    kept
}

fn is_junk_block(block: &OcrRawBlock, page_w: f32, page_h: f32) -> bool {
    let joined: String = block
        .lines
        .iter()
        .map(|l| l.text.trim())
        .collect::<Vec<_>>()
        .join(" ");
    let trimmed = joined.trim();
    if trimmed.is_empty() {
        return true;
    }
    let low = trimmed.to_ascii_lowercase();
    if low.contains("http://") || low.contains("https://") || low.contains("www.") {
        return true;
    }
    let bw = (block.bbox[2] - block.bbox[0]).max(0.0);
    let bh = (block.bbox[3] - block.bbox[1]).max(0.0);
    let area_ratio = (bw * bh) / (page_w * page_h).max(1.0);
    let cy_ratio = f32::midpoint(block.bbox[1], block.bbox[3]) / page_h.max(1.0);
    let is_page_num = trimmed.len() <= 3 && trimmed.chars().all(|c| c.is_ascii_digit());
    if is_page_num && area_ratio < 0.008 && !(0.04..=0.96).contains(&cy_ratio) {
        return true;
    }
    let avg_conf = if block.lines.is_empty() {
        0.0
    } else {
        block.lines.iter().map(|l| l.conf).sum::<f32>() / usize_to_f32(block.lines.len())
    };
    let punct_only = trimmed
        .chars()
        .all(|c| c.is_ascii_punctuation() || c.is_whitespace());
    let has_expressive_punct =
        trimmed.contains('!') || trimmed.contains('?') || trimmed.contains('…');
    if punct_only && !(block.uniform && has_expressive_punct && avg_conf >= 0.45) {
        return avg_conf < 0.55 || trimmed.chars().count() <= 1;
    }
    let has_script_letter = trimmed.chars().any(|c| {
        is_hiragana_or_katakana(c)
            || is_cjk_ideograph(c)
            || is_hangul(c)
            || is_cyrillic(c)
            || is_thai(c)
            || is_latin_letter(c)
    });
    if avg_conf < 0.35 && (!has_script_letter || (!block.uniform && trimmed.chars().count() <= 1)) {
        return true;
    }
    false
}

fn block_has_cjk_or_kana(block: &OcrRawBlock) -> bool {
    block.lines.iter().any(|l| {
        l.text
            .chars()
            .any(|c| is_hiragana_or_katakana(c) || is_cjk_ideograph(c))
    })
}

fn classify_block_direction(block: &OcrRawBlock) -> TextDirection {
    let bw = (block.bbox[2] - block.bbox[0]).max(1.0);
    let bh = (block.bbox[3] - block.bbox[1]).max(1.0);
    if !block_has_cjk_or_kana(block) {
        return TextDirection::Horizontal;
    }
    let vertical_lines = block
        .lines
        .iter()
        .filter(|l| (l.bbox[3] - l.bbox[1]) > (l.bbox[2] - l.bbox[0]) * 1.15)
        .count();
    if vertical_lines * 2 >= block.lines.len().max(1) || bh > bw * 1.15 {
        TextDirection::Vertical
    } else {
        TextDirection::Horizontal
    }
}

fn orthogonal_tilt_deg(angle: f32) -> f32 {
    let rem = angle.abs() % 90.0;
    rem.min(90.0 - rem)
}

fn block_dialogue_char_count(block: &OcrRawBlock) -> usize {
    block
        .lines
        .iter()
        .flat_map(|l| l.text.chars())
        .filter(|&c| matches!(c, '\u{3040}'..='\u{309F}') || is_cjk_ideograph(c))
        .count()
}

fn is_sfx_block(block: &OcrRawBlock) -> bool {
    if block.uniform {
        return false;
    }
    let tilt = orthogonal_tilt_deg(block.angle);
    let dialogue_chars = block_dialogue_char_count(block);
    if tilt > 18.0 && dialogue_chars < 3 {
        return true;
    }
    if tilt > 26.0 {
        return true;
    }
    let compact: String = block
        .lines
        .iter()
        .flat_map(|l| l.text.chars())
        .filter(|c| !c.is_whitespace())
        .collect();
    !compact.is_empty()
        && compact.chars().count() <= 6
        && compact.chars().all(is_katakana_only_char)
}

fn hex_luminance(hex: &str) -> f32 {
    let clean = hex.trim().trim_start_matches('#');
    if clean.len() != 6 {
        return 1.0;
    }
    let r = f32::from(u8::from_str_radix(&clean[0..2], 16).unwrap_or(255)) / 255.0;
    let g = f32::from(u8::from_str_radix(&clean[2..4], 16).unwrap_or(255)) / 255.0;
    let b = f32::from(u8::from_str_radix(&clean[4..6], 16).unwrap_or(255)) / 255.0;
    0.2126 * r + 0.7152 * g + 0.0722 * b
}

fn bubble_boxes_connected(a: &OcrRawBlock, b: &OcrRawBlock) -> bool {
    let (Some(ba), Some(bb)) = (a.bubble_bbox, b.bubble_bbox) else {
        return false;
    };
    let tol = 10.0;
    let expanded_a = [ba[0] - tol, ba[1] - tol, ba[2] + tol, ba[3] + tol];
    let acx = f32::midpoint(a.bbox[0], a.bbox[2]);
    let acy = f32::midpoint(a.bbox[1], a.bbox[3]);
    let bcx = f32::midpoint(b.bbox[0], b.bbox[2]);
    let bcy = f32::midpoint(b.bbox[1], b.bbox[3]);
    let a_in_b =
        acx >= bb[0] - tol && acx <= bb[2] + tol && acy >= bb[1] - tol && acy <= bb[3] + tol;
    let b_in_a = bcx >= expanded_a[0]
        && bcx <= expanded_a[2]
        && bcy >= expanded_a[1]
        && bcy <= expanded_a[3];
    a_in_b || b_in_a || box_iou(expanded_a, bb) >= 0.15
}

fn overlap_ratio(a0: f32, a1: f32, b0: f32, b1: f32) -> f32 {
    let inter = (a1.min(b1) - a0.max(b0)).max(0.0);
    let min_span = (a1 - a0).min(b1 - b0).max(1.0);
    inter / min_span
}

fn should_merge_blocks(a: &OcrRawBlock, b: &OcrRawBlock, dir: TextDirection) -> bool {
    if (hex_luminance(&a.bg_hex) - hex_luminance(&b.bg_hex)).abs() > 0.30 {
        return false;
    }
    match dir {
        TextDirection::Vertical => {
            let v_ov = overlap_ratio(a.bbox[1], a.bbox[3], b.bbox[1], b.bbox[3]);
            if v_ov < 0.30 {
                return false;
            }
            if bubble_boxes_connected(a, b) {
                return true;
            }
            let h_gap = (b.bbox[0] - a.bbox[2]).max(a.bbox[0] - b.bbox[2]).max(0.0);
            let char_w = ((a.bbox[2] - a.bbox[0]) / usize_to_f32(a.lines.len().max(1)))
                .max((b.bbox[2] - b.bbox[0]) / usize_to_f32(b.lines.len().max(1)))
                .clamp(12.0, 96.0);
            let mult = if a.uniform && b.uniform { 1.65 } else { 1.35 };
            h_gap <= char_w * mult
        }
        TextDirection::Horizontal => {
            let h_ov = overlap_ratio(a.bbox[0], a.bbox[2], b.bbox[0], b.bbox[2]);
            if h_ov < 0.35 {
                return false;
            }
            if bubble_boxes_connected(a, b) {
                return true;
            }
            let v_gap = (b.bbox[1] - a.bbox[3]).max(a.bbox[1] - b.bbox[3]).max(0.0);
            let line_h = ((a.bbox[3] - a.bbox[1]) / usize_to_f32(a.lines.len().max(1)))
                .max((b.bbox[3] - b.bbox[1]) / usize_to_f32(b.lines.len().max(1)))
                .clamp(12.0, 96.0);
            v_gap <= line_h * 0.95
        }
    }
}

fn filter_vertical_furigana_lines<'a>(
    lines: &[&'a crate::ai_translate::OcrRawLine],
) -> Vec<&'a crate::ai_translate::OcrRawLine> {
    if lines.len() < 2 {
        return lines.to_vec();
    }
    lines
        .iter()
        .copied()
        .enumerate()
        .filter(|&(idx, cand)| {
            let compact: String = cand.text.chars().filter(|c| !c.is_whitespace()).collect();
            if compact.is_empty() || !compact.chars().all(is_hiragana_or_katakana) {
                return true;
            }
            let cand_w = (cand.bbox[2] - cand.bbox[0]).max(1.0);
            let is_ruby = lines.iter().enumerate().any(|(other_idx, main)| {
                if other_idx == idx {
                    return false;
                }
                let main_has_kanji = main.text.chars().any(is_cjk_ideograph);
                if !main_has_kanji {
                    return false;
                }
                let main_w = (main.bbox[2] - main.bbox[0]).max(1.0);
                if cand_w >= main_w * 0.58 {
                    return false;
                }
                let cand_cx = f32::midpoint(cand.bbox[0], cand.bbox[2]);
                let main_cx = f32::midpoint(main.bbox[0], main.bbox[2]);
                if cand_cx <= main_cx {
                    return false;
                }
                let h_gap = (cand.bbox[0] - main.bbox[2]).max(0.0);
                let v_ov = overlap_ratio(cand.bbox[1], cand.bbox[3], main.bbox[1], main.bbox[3]);
                h_gap <= main_w * 0.85 && v_ov >= 0.45
            });
            !is_ruby
        })
        .map(|(_, line)| line)
        .collect()
}

fn median_span(values: &mut [f32], min_v: f32, max_v: f32) -> f32 {
    if values.is_empty() {
        return 24.0;
    }
    values.sort_by(f32::total_cmp);
    values[values.len() / 2].clamp(min_v, max_v)
}

fn join_vertical_lines(lines: &[&crate::ai_translate::OcrRawLine]) -> String {
    let filtered = filter_vertical_furigana_lines(lines);
    if filtered.is_empty() {
        return String::new();
    }
    let mut widths: Vec<f32> = filtered
        .iter()
        .map(|l| (l.bbox[2] - l.bbox[0]).max(1.0))
        .collect();
    let col_tol = median_span(&mut widths, 12.0, 96.0) * 0.48;

    let mut by_x = filtered;
    by_x.sort_by(|a, b| {
        let ax = f32::midpoint(a.bbox[0], a.bbox[2]);
        let bx = f32::midpoint(b.bbox[0], b.bbox[2]);
        bx.total_cmp(&ax)
    });

    let mut columns: Vec<(f32, Vec<&crate::ai_translate::OcrRawLine>)> = Vec::new();
    for line in by_x {
        let cx = f32::midpoint(line.bbox[0], line.bbox[2]);
        if let Some((col_x, col_lines)) = columns
            .iter_mut()
            .find(|(existing_x, _)| (*existing_x - cx).abs() <= col_tol)
        {
            let prev_n = usize_to_f32(col_lines.len());
            *col_x = (*col_x * prev_n + cx) / (prev_n + 1.0);
            col_lines.push(line);
        } else {
            columns.push((cx, vec![line]));
        }
    }

    columns.sort_by(|a, b| b.0.total_cmp(&a.0));
    let mut out = String::new();
    for (_, mut col_lines) in columns {
        col_lines.sort_by(|a, b| a.bbox[1].total_cmp(&b.bbox[1]));
        for line in col_lines {
            let trimmed = line.text.trim();
            if !trimmed.is_empty() {
                out.push_str(trimmed);
            }
        }
    }
    out
}

fn join_horizontal_lines(mut lines: Vec<&crate::ai_translate::OcrRawLine>) -> String {
    if lines.is_empty() {
        return String::new();
    }
    let mut heights: Vec<f32> = lines
        .iter()
        .map(|l| (l.bbox[3] - l.bbox[1]).max(1.0))
        .collect();
    let row_tol = median_span(&mut heights, 10.0, 96.0) * 0.45;
    lines.sort_by(|a, b| {
        let ay = f32::midpoint(a.bbox[1], a.bbox[3]);
        let by = f32::midpoint(b.bbox[1], b.bbox[3]);
        ay.total_cmp(&by)
    });

    let mut rows: Vec<(f32, Vec<&crate::ai_translate::OcrRawLine>)> = Vec::new();
    for line in lines {
        let cy = f32::midpoint(line.bbox[1], line.bbox[3]);
        if let Some((row_y, row_lines)) = rows
            .iter_mut()
            .find(|(existing_y, _)| (*existing_y - cy).abs() <= row_tol)
        {
            let prev_n = usize_to_f32(row_lines.len());
            *row_y = (*row_y * prev_n + cy) / (prev_n + 1.0);
            row_lines.push(line);
        } else {
            rows.push((cy, vec![line]));
        }
    }

    rows.sort_by(|a, b| a.0.total_cmp(&b.0));
    let mut out = String::new();
    for (_, mut row_lines) in rows {
        row_lines.sort_by(|a, b| a.bbox[0].total_cmp(&b.bbox[0]));
        for line in row_lines {
            let trimmed = line.text.trim();
            if trimmed.is_empty() {
                continue;
            }
            if out.ends_with('-') && trimmed.chars().next().is_some_and(char::is_alphabetic) {
                out.pop();
                out.push_str(trimmed);
            } else {
                if !out.is_empty() {
                    out.push(' ');
                }
                out.push_str(trimmed);
            }
        }
    }
    out
}

fn join_cluster_text(blocks: &[&OcrRawBlock], dir: TextDirection) -> String {
    let lines: Vec<&crate::ai_translate::OcrRawLine> =
        blocks.iter().flat_map(|b| b.lines.iter()).collect();
    match dir {
        TextDirection::Vertical => join_vertical_lines(&lines),
        TextDirection::Horizontal => join_horizontal_lines(lines),
    }
}

struct UnionFind {
    parent: Vec<usize>,
}

impl UnionFind {
    fn new(n: usize) -> Self {
        Self {
            parent: (0..n).collect(),
        }
    }

    fn find(&mut self, mut x: usize) -> usize {
        while self.parent[x] != x {
            self.parent[x] = self.parent[self.parent[x]];
            x = self.parent[x];
        }
        x
    }

    fn union(&mut self, a: usize, b: usize) {
        let ra = self.find(a);
        let rb = self.find(b);
        if ra != rb {
            self.parent[rb] = ra;
        }
    }
}

fn sanitize_hex_color(raw: &str, fallback: &str) -> String {
    let trimmed = raw.trim();
    if trimmed.len() == 7
        && trimmed.starts_with('#')
        && trimmed[1..].bytes().all(|b| b.is_ascii_hexdigit())
    {
        trimmed.to_ascii_uppercase()
    } else {
        fallback.to_owned()
    }
}

fn build_cluster_dialogue_item(
    block_refs: &[&OcrRawBlock],
    dir: TextDirection,
    kind: BubbleKind,
    page_w: f32,
    page_h: f32,
) -> Option<DialogueItem> {
    let text = join_cluster_text(block_refs, dir);
    if text.trim().is_empty() {
        return None;
    }
    let mut x0 = f32::MAX;
    let mut y0 = f32::MAX;
    let mut x1 = 0.0_f32;
    let mut y1 = 0.0_f32;
    let mut bx0 = f32::MAX;
    let mut by0 = f32::MAX;
    let mut bx1 = 0.0_f32;
    let mut by1 = 0.0_f32;
    let mut has_bubble = false;
    for b in block_refs {
        x0 = x0.min(b.bbox[0]);
        y0 = y0.min(b.bbox[1]);
        x1 = x1.max(b.bbox[2]);
        y1 = y1.max(b.bbox[3]);
        if let Some(bb) = b.bubble_bbox {
            has_bubble = true;
            bx0 = bx0.min(bb[0]);
            by0 = by0.min(bb[1]);
            bx1 = bx1.max(bb[2]);
            by1 = by1.max(bb[3]);
        }
    }
    let nx = (x0 / page_w).clamp(0.0, 1.0);
    let ny = (y0 / page_h).clamp(0.0, 1.0);
    let nw = ((x1 - x0) / page_w).clamp(0.01, 1.0 - nx);
    let nh = ((y1 - y0) / page_h).clamp(0.01, 1.0 - ny);
    let bubble_bbox = if has_bubble {
        let ux0 = bx0.min(x0);
        let uy0 = by0.min(y0);
        let ux1 = bx1.max(x1);
        let uy1 = by1.max(y1);
        let bnx = (ux0 / page_w).clamp(0.0, 1.0);
        let bny = (uy0 / page_h).clamp(0.0, 1.0);
        let bnw = ((ux1 - ux0) / page_w).clamp(nw, 1.0 - bnx);
        let bnh = ((uy1 - uy0) / page_h).clamp(nh, 1.0 - bny);
        Some([bnx, bny, bnw, bnh])
    } else {
        None
    };
    let uniform = block_refs.iter().any(|b| b.uniform);
    let rep = block_refs
        .iter()
        .copied()
        .find(|b| b.uniform)
        .unwrap_or(block_refs[0]);
    Some(DialogueItem {
        id: 0,
        kind,
        dir,
        bbox: [nx, ny, nw, nh],
        bubble_bbox,
        raw: text,
        bg: sanitize_hex_color(&rep.bg_hex, "#FFFFFF"),
        fg: sanitize_hex_color(&rep.fg_hex, "#111111"),
        uniform,
    })
}

fn cluster_and_build_items(
    filtered: &[(OcrRawBlock, TextDirection, BubbleKind)],
    page_w: f32,
    page_h: f32,
    resolved_dir: ReadingDirection,
) -> Vec<DialogueItem> {
    let mut uf = UnionFind::new(filtered.len());
    for i in 0..filtered.len() {
        if filtered[i].2 == BubbleKind::Sfx {
            continue;
        }
        for j in (i + 1)..filtered.len() {
            if filtered[j].2 == BubbleKind::Sfx || filtered[i].1 != filtered[j].1 {
                continue;
            }
            if should_merge_blocks(&filtered[i].0, &filtered[j].0, filtered[i].1) {
                uf.union(i, j);
            }
        }
    }

    let mut groups: std::collections::BTreeMap<usize, Vec<usize>> =
        std::collections::BTreeMap::new();
    for idx in 0..filtered.len() {
        let root = uf.find(idx);
        groups.entry(root).or_default().push(idx);
    }

    let mut draft_items: Vec<DialogueItem> = Vec::with_capacity(groups.len());
    for indices in groups.into_values() {
        let first = &filtered[indices[0]];
        let block_refs: Vec<&OcrRawBlock> = indices.iter().map(|&i| &filtered[i].0).collect();
        if let Some(item) =
            build_cluster_dialogue_item(&block_refs, first.1, first.2, page_w, page_h)
        {
            draft_items.push(item);
        }
    }

    draft_items.sort_by(|a, b| {
        let band_a = (a.bbox[1] / 0.18).floor();
        let band_b = (b.bbox[1] / 0.18).floor();
        band_a
            .total_cmp(&band_b)
            .then_with(|| match resolved_dir {
                ReadingDirection::Rtl => {
                    let ax = a.bbox[0] + a.bbox[2] * 0.5;
                    let bx = b.bbox[0] + b.bbox[2] * 0.5;
                    bx.total_cmp(&ax)
                }
                ReadingDirection::Ltr | ReadingDirection::Auto => a.bbox[0].total_cmp(&b.bbox[0]),
            })
            .then_with(|| a.bbox[1].total_cmp(&b.bbox[1]))
    });

    for (idx, item) in draft_items.iter_mut().enumerate() {
        item.id = u16::try_from(idx + 1).unwrap_or(u16::MAX);
    }
    draft_items
}

pub fn extract_dialogue_json(
    raw: &OcrRawJson,
    page_hash: &str,
    opts: &ExtractOptions,
) -> DialogueExtractJson {
    let page_w = u32_to_f32(raw.w.max(1));
    let page_h = u32_to_f32(raw.h.max(1));
    let (_, detected_lang) = detect_script_and_lang(raw);
    let resolved_lang =
        if opts.source_lang.trim().is_empty() || opts.source_lang.eq_ignore_ascii_case("auto") {
            detected_lang
        } else {
            opts.source_lang.trim().to_owned()
        };
    let resolved_dir = match opts.reading_direction {
        ReadingDirection::Auto => {
            if resolved_lang == "ja" && u32_to_f32(raw.h) <= page_w * 2.2 {
                ReadingDirection::Rtl
            } else {
                ReadingDirection::Ltr
            }
        }
        explicit => explicit,
    };

    let deduped = deduplicate_slice_blocks(raw.blocks.clone());
    let filtered: Vec<(OcrRawBlock, TextDirection, BubbleKind)> = deduped
        .into_iter()
        .filter(|b| !is_junk_block(b, page_w, page_h))
        .filter_map(|b| {
            let dir = classify_block_direction(&b);
            let kind = if is_sfx_block(&b) {
                BubbleKind::Sfx
            } else if !b.uniform {
                BubbleKind::Narration
            } else {
                BubbleKind::Speech
            };
            if kind == BubbleKind::Sfx && opts.sfx_mode == SfxMode::Skip {
                return None;
            }
            Some((b, dir, kind))
        })
        .collect();

    let items = cluster_and_build_items(&filtered, page_w, page_h, resolved_dir);

    DialogueExtractJson {
        v: AI_PIPELINE_SCHEMA_VERSION,
        page_hash: page_hash.to_owned(),
        w: raw.w,
        h: raw.h,
        src_lang: resolved_lang,
        direction: resolved_dir,
        items,
    }
}

pub fn apply_glossary_placeholders(
    items: &[DialogueItem],
    glossary: &[GlossaryTerm],
) -> (Vec<TranslatedDialogueLine>, Vec<(String, String)>) {
    let mut sorted_terms: Vec<&GlossaryTerm> = glossary
        .iter()
        .filter(|g| !g.term_src.trim().is_empty() && !g.term_dst.trim().is_empty())
        .collect();
    sorted_terms.sort_by_key(|a| std::cmp::Reverse(a.term_src.len()));

    let mut replacements: Vec<(String, String)> = Vec::new();
    let mut prepared = Vec::with_capacity(items.len());

    for item in items {
        let mut text = item.raw.clone();
        for term in &sorted_terms {
            if text.contains(term.term_src.as_str()) {
                let token = if let Some((existing, _)) =
                    replacements.iter().find(|(_, dst)| dst == &term.term_dst)
                {
                    existing.clone()
                } else {
                    let next = format!("RTG{}X", replacements.len());
                    replacements.push((next.clone(), term.term_dst.clone()));
                    next
                };
                text = text.replace(term.term_src.as_str(), &token);
            }
        }
        prepared.push(TranslatedDialogueLine {
            id: item.id,
            t: text,
        });
    }
    (prepared, replacements)
}

pub fn restore_glossary_placeholders(text: &str, replacements: &[(String, String)]) -> String {
    crate::ai_translate::glossary::restore_page_glossary_placeholders(text, replacements)
}
