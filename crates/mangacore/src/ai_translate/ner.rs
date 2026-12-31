use std::sync::LazyLock;

use regex::Regex;
use serde::{Deserialize, Serialize};

use crate::ai_translate::DialogueExtractJson;
use crate::ai_translate::glossary::GlossaryEntry;

pub const NER_TIMEOUT_MS: u64 = 2_000;

pub const NER_ID2LABEL: [&str; 11] = [
    "O",
    "B-character",
    "I-character",
    "B-place",
    "I-place",
    "B-structure",
    "I-structure",
    "B-organization",
    "I-organization",
    "B-other",
    "I-other",
];

pub const HONORIFIC_SUFFIXES: &[&str] = &[
    "さん",
    "くん",
    "ちゃん",
    "先輩",
    "様",
    "殿",
    "先生",
    "クン",
    "チャン",
    "隊長",
    "会長",
    "監督",
    "部長",
];

const CLAUSE_BREAK_CHARS: &[char] = &[
    '、', '。', '！', '？', '!', '?', '…', '「', '」', '『', '』', '（', '）', '(', ')',
];

static RULE_CHAR_REGEX: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(
        r"([\u{4E00}-\u{9FFF}]{1,4}(?:\n[\u{4E00}-\u{9FFF}]{1,3})?|[\u{30A1}-\u{30FA}ー・]{2,10})(?:さん|くん|ちゃん|先輩|様|先生|隊長|会長|監督|部長)",
    )
    .expect("valid character honorific regex")
});

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
#[non_exhaustive]
pub enum EntityType {
    #[default]
    Character,
    Place,
    Structure,
    Organization,
    Other,
}

impl EntityType {
    pub const fn as_storage_str(self) -> &'static str {
        match self {
            Self::Character => "character",
            Self::Place => "place",
            Self::Structure => "structure",
            Self::Organization => "organization",
            Self::Other => "other",
        }
    }

    pub fn from_storage_str(raw: &str) -> Self {
        match raw.trim().to_ascii_lowercase().as_str() {
            "place" => Self::Place,
            "structure" => Self::Structure,
            "organization" => Self::Organization,
            "other" => Self::Other,
            _ => Self::Character,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DetectedEntity {
    pub bubble_id: String,
    pub start: usize,
    pub end: usize,
    pub source: String,
    #[serde(rename = "type")]
    pub entity_type: EntityType,
    pub score: f32,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PageEntitiesJson {
    pub entities: Vec<DetectedEntity>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BubbleNerInput {
    pub bubble_id: String,
    pub text: String,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PageNerInput {
    pub bubbles: Vec<BubbleNerInput>,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct TokenPrediction {
    pub label_id: usize,
    pub score: f32,
}

pub fn dialogue_to_ner_input(dialogue: &DialogueExtractJson) -> PageNerInput {
    PageNerInput {
        bubbles: dialogue
            .items
            .iter()
            .map(|item| BubbleNerInput {
                bubble_id: format!("b{}", item.id),
                text: item.raw.clone(),
            })
            .collect(),
    }
}

pub fn slice_code_points(text: &str, start: usize, end: usize) -> Option<String> {
    if end < start {
        return None;
    }
    let chars: Vec<char> = text.chars().collect();
    if end > chars.len() {
        return None;
    }
    Some(chars[start..end].iter().collect())
}

pub fn byte_span_to_code_point_span(
    text: &str,
    byte_start: usize,
    byte_end: usize,
) -> Option<(usize, usize)> {
    if byte_end < byte_start
        || !text.is_char_boundary(byte_start)
        || !text.is_char_boundary(byte_end)
    {
        return None;
    }
    let cp_start = text[..byte_start].chars().count();
    let cp_len = text[byte_start..byte_end].chars().count();
    Some((cp_start, cp_start + cp_len))
}

pub fn strip_character_honorific(
    chars: &[char],
    start: usize,
    mut end: usize,
    entity_type: EntityType,
) -> (usize, usize) {
    if entity_type != EntityType::Character || end <= start || end > chars.len() {
        return (start, end);
    }
    loop {
        let current: String = chars[start..end].iter().collect();
        let mut stripped = false;
        for suffix in HONORIFIC_SUFFIXES {
            let suffix_len = suffix.chars().count();
            if current.ends_with(suffix) && end - start > suffix_len {
                end -= suffix_len;
                stripped = true;
                break;
            }
        }
        if !stripped {
            break;
        }
    }
    (start, end)
}

fn parse_bio_label(label_id: usize) -> Option<(char, EntityType)> {
    let raw = *NER_ID2LABEL.get(label_id)?;
    let (prefix, body) = raw.split_once('-')?;
    let p_char = prefix.chars().next()?;
    let entity_type = EntityType::from_storage_str(body);
    Some((p_char, entity_type))
}

fn flush_raw_span(
    bubble_id: &str,
    chars: &[char],
    raw: (usize, usize, EntityType, f32, usize),
    out: &mut Vec<DetectedEntity>,
) {
    let (mut start, mut end, entity_type, score_sum, score_count) = raw;
    if end > chars.len() || start >= end {
        return;
    }
    while start < end && chars[start].is_whitespace() {
        start += 1;
    }
    while end > start && chars[end - 1].is_whitespace() {
        end -= 1;
    }
    let (start, end) = strip_character_honorific(chars, start, end, entity_type);
    if end <= start {
        return;
    }
    let source: String = chars[start..end].iter().collect();
    if source.is_empty() {
        return;
    }
    #[expect(
        clippy::as_conversions,
        clippy::cast_precision_loss,
        reason = "entity token span length is small"
    )]
    let avg_score = if score_count == 0 {
        0.0
    } else {
        (score_sum / (score_count as f32)).clamp(0.0, 1.0)
    };
    out.push(DetectedEntity {
        bubble_id: bubble_id.to_owned(),
        start,
        end,
        source,
        entity_type,
        score: avg_score,
    });
}

pub fn decode_bio_entities(
    bubble_id: &str,
    text: &str,
    predictions: &[TokenPrediction],
    offsets: &[(usize, usize)],
) -> Vec<DetectedEntity> {
    let chars: Vec<char> = text.chars().collect();
    let mut out = Vec::new();
    let mut active: Option<(usize, usize, EntityType, f32, usize)> = None;

    for (pred, &(tok_start, tok_end)) in predictions.iter().zip(offsets.iter()) {
        let is_special = tok_start == 0 && tok_end == 0;
        let has_clause_break = !is_special
            && tok_end <= chars.len()
            && chars[tok_start..tok_end]
                .iter()
                .any(|c| CLAUSE_BREAK_CHARS.contains(c));
        if is_special || has_clause_break {
            if let Some(span) = active.take() {
                flush_raw_span(bubble_id, &chars, span, &mut out);
            }
            continue;
        }
        match parse_bio_label(pred.label_id) {
            Some(('B', ent_type)) => {
                if let Some(span) = active.take() {
                    flush_raw_span(bubble_id, &chars, span, &mut out);
                }
                active = Some((tok_start, tok_end, ent_type, pred.score, 1));
            }
            Some(('I', ent_type)) => {
                if let Some((s, _e, cur_type, sum, cnt)) = active
                    && cur_type == ent_type
                {
                    active = Some((s, tok_end, cur_type, sum + pred.score, cnt + 1));
                } else {
                    if let Some(span) = active.take() {
                        flush_raw_span(bubble_id, &chars, span, &mut out);
                    }
                    active = Some((tok_start, tok_end, ent_type, pred.score, 1));
                }
            }
            _ => {
                if let Some(span) = active.take() {
                    flush_raw_span(bubble_id, &chars, span, &mut out);
                }
            }
        }
    }
    if let Some(span) = active.take() {
        flush_raw_span(bubble_id, &chars, span, &mut out);
    }
    out
}

fn spans_overlap(taken: &[(usize, usize)], start: usize, end: usize) -> bool {
    taken.iter().any(|&(ts, te)| start < te && end > ts)
}

pub fn find_entities_rule_baseline(
    page: &PageNerInput,
    existing_glossary: &[GlossaryEntry],
) -> PageEntitiesJson {
    let mut surfaces: Vec<(&str, EntityType)> = Vec::new();
    for entry in existing_glossary {
        if !entry.source.trim().is_empty() {
            surfaces.push((entry.source.trim(), entry.entity_type));
        }
        for alias in &entry.aliases {
            if !alias.trim().is_empty() {
                surfaces.push((alias.trim(), entry.entity_type));
            }
        }
    }
    surfaces.sort_by_key(|(s, _)| std::cmp::Reverse(s.chars().count()));

    let mut entities = Vec::new();
    for bubble in &page.bubbles {
        let mut taken: Vec<(usize, usize)> = Vec::new();
        for &(surface, entity_type) in &surfaces {
            let mut search_from = 0_usize;
            while let Some(rel) = bubble.text[search_from..].find(surface) {
                let b_start = search_from + rel;
                let b_end = b_start + surface.len();
                if let Some((cp_start, cp_end)) =
                    byte_span_to_code_point_span(&bubble.text, b_start, b_end)
                    && !spans_overlap(&taken, cp_start, cp_end)
                {
                    taken.push((cp_start, cp_end));
                    entities.push(DetectedEntity {
                        bubble_id: bubble.bubble_id.clone(),
                        start: cp_start,
                        end: cp_end,
                        source: surface.to_owned(),
                        entity_type,
                        score: 1.0,
                    });
                }
                search_from = b_end;
            }
        }

        for caps in RULE_CHAR_REGEX.captures_iter(&bubble.text) {
            if let Some(m) = caps.get(1)
                && let Some((cp_start, cp_end)) =
                    byte_span_to_code_point_span(&bubble.text, m.start(), m.end())
                && !spans_overlap(&taken, cp_start, cp_end)
            {
                let chars: Vec<char> = bubble.text.chars().collect();
                let (clean_s, clean_e) =
                    strip_character_honorific(&chars, cp_start, cp_end, EntityType::Character);
                if clean_e > clean_s {
                    taken.push((clean_s, clean_e));
                    let source: String = chars[clean_s..clean_e].iter().collect();
                    entities.push(DetectedEntity {
                        bubble_id: bubble.bubble_id.clone(),
                        start: clean_s,
                        end: clean_e,
                        source,
                        entity_type: EntityType::Character,
                        score: 0.75,
                    });
                }
            }
        }
    }
    PageEntitiesJson { entities }
}
