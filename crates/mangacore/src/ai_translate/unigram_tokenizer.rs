use std::collections::HashMap;
use std::path::Path;

use serde::Deserialize;

const UNK_PENALTY: f64 = 10.0;
const DEFAULT_MAX_LENGTH: usize = 256;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EncodedSequence {
    pub input_ids: Vec<i64>,
    pub attention_mask: Vec<i64>,
    pub offsets: Vec<(usize, usize)>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EncodedBatch {
    pub batch_size: usize,
    pub seq_len: usize,
    pub input_ids_flat: Vec<i64>,
    pub attention_mask_flat: Vec<i64>,
    pub per_sequence_offsets: Vec<Vec<(usize, usize)>>,
}

#[derive(Debug, Clone)]
pub struct UnigramTokenizer {
    pieces: HashMap<String, (u32, f64)>,
    byte_tokens: [Option<u32>; 256],
    max_piece_bytes: usize,
    unk_id: u32,
    unk_score: f64,
    bos_id: u32,
    eos_id: u32,
    pad_id: u32,
    max_length: usize,
    split_hiragana: bool,
}

#[derive(Deserialize)]
struct RawTokenizerJson {
    model: RawUnigramModel,
    #[serde(default)]
    pre_tokenizer: Option<serde_json::Value>,
    #[serde(default)]
    truncation: Option<RawTruncation>,
}

#[derive(Deserialize)]
struct RawTruncation {
    #[serde(default)]
    max_length: Option<usize>,
}

#[derive(Deserialize)]
struct RawUnigramModel {
    #[serde(rename = "type")]
    model_type: String,
    #[serde(default)]
    unk_id: u32,
    #[serde(default)]
    byte_fallback: bool,
    vocab: Vec<(String, f64)>,
}

fn parse_byte_token(piece: &str) -> Option<u8> {
    let inner = piece.strip_prefix("<0x")?.strip_suffix('>')?;
    if inner.len() != 2 {
        return None;
    }
    u8::from_str_radix(inner, 16).ok()
}

fn is_isolated_hiragana(c: char) -> bool {
    matches!(c, '\u{3041}'..='\u{3093}')
}

fn pre_tokenizer_has_hiragana_split(pre: Option<&serde_json::Value>) -> bool {
    pre.is_some_and(|v| v.to_string().contains("[ぁ-ん]"))
}

impl UnigramTokenizer {
    pub fn from_file(path: &Path) -> Result<Self, String> {
        let content = std::fs::read_to_string(path)
            .map_err(|e| format!("failed to read tokenizer.json: {e}"))?;
        Self::from_json_str(&content)
    }

    pub fn from_json_str(json_str: &str) -> Result<Self, String> {
        let raw: RawTokenizerJson = serde_json::from_str(json_str)
            .map_err(|e| format!("failed to parse tokenizer.json: {e}"))?;
        if raw.model.model_type != "Unigram" {
            return Err(format!(
                "unsupported tokenizer model type: {}",
                raw.model.model_type
            ));
        }

        let mut pieces = HashMap::with_capacity(raw.model.vocab.len());
        let mut byte_tokens = [None; 256];
        let mut max_piece_bytes = 0_usize;
        let mut min_score = f64::INFINITY;
        let mut bos_id = 1_u32;
        let mut eos_id = 2_u32;
        let mut pad_id = 3_u32;

        for (idx, (piece, score)) in raw.model.vocab.into_iter().enumerate() {
            let Ok(id) = u32::try_from(idx) else {
                break;
            };
            match piece.as_str() {
                "<s>" => bos_id = id,
                "</s>" => eos_id = id,
                "<pad>" => pad_id = id,
                _ => {}
            }
            if raw.model.byte_fallback
                && let Some(b) = parse_byte_token(&piece)
            {
                byte_tokens[usize::from(b)] = Some(id);
                continue;
            }
            if score < 0.0 && !piece.is_empty() {
                if score < min_score {
                    min_score = score;
                }
                if piece.len() > max_piece_bytes {
                    max_piece_bytes = piece.len();
                }
                pieces.insert(piece, (id, score));
            }
        }

        let unk_score = if min_score.is_finite() {
            min_score - UNK_PENALTY
        } else {
            -25.0
        };
        let max_length = raw
            .truncation
            .and_then(|t| t.max_length)
            .filter(|&n| n >= 4)
            .unwrap_or(DEFAULT_MAX_LENGTH);

        Ok(Self {
            pieces,
            byte_tokens,
            max_piece_bytes,
            unk_id: raw.model.unk_id,
            unk_score,
            bos_id,
            eos_id,
            pad_id,
            max_length,
            split_hiragana: pre_tokenizer_has_hiragana_split(raw.pre_tokenizer.as_ref()),
        })
    }

    pub const fn pad_id(&self) -> u32 {
        self.pad_id
    }

    fn pre_tokenize(&self, text: &str) -> Vec<(String, usize)> {
        let mut segments: Vec<(String, usize)> = Vec::new();
        let mut cur = String::new();
        let mut cur_cp_start = 0_usize;

        for (cp_idx, ch) in text.chars().enumerate() {
            let mapped = if ch == ' ' { '▁' } else { ch };
            if self.split_hiragana && is_isolated_hiragana(ch) {
                if !cur.is_empty() {
                    segments.push((std::mem::take(&mut cur), cur_cp_start));
                }
                segments.push((mapped.to_string(), cp_idx));
                cur_cp_start = cp_idx + 1;
            } else {
                if cur.is_empty() {
                    cur_cp_start = cp_idx;
                }
                cur.push(mapped);
            }
        }
        if !cur.is_empty() {
            segments.push((cur, cur_cp_start));
        }
        segments
    }

    fn encode_segment(
        &self,
        seg: &str,
        base_cp_offset: usize,
        out_ids: &mut Vec<i64>,
        out_offsets: &mut Vec<(usize, usize)>,
    ) {
        if seg.is_empty() {
            return;
        }
        let mut boundaries: Vec<usize> = seg.char_indices().map(|(b, _)| b).collect();
        boundaries.push(seg.len());
        let n = boundaries.len() - 1;

        let mut best_score = vec![f64::NEG_INFINITY; n + 1];
        let mut best_prev: Vec<(usize, Option<u32>)> = vec![(0, None); n + 1];
        best_score[0] = 0.0;

        for i in 0..n {
            if !best_score[i].is_finite() {
                continue;
            }
            let start_byte = boundaries[i];
            let mut matched_single = false;
            for j in (i + 1)..=n {
                let end_byte = boundaries[j];
                if end_byte - start_byte > self.max_piece_bytes {
                    break;
                }
                let slice = &seg[start_byte..end_byte];
                if let Some(&(tok_id, piece_score)) = self.pieces.get(slice) {
                    if j == i + 1 {
                        matched_single = true;
                    }
                    let cand = best_score[i] + piece_score;
                    if cand > best_score[j] {
                        best_score[j] = cand;
                        best_prev[j] = (i, Some(tok_id));
                    }
                }
            }
            if !matched_single {
                let cand = best_score[i] + self.unk_score;
                if cand > best_score[i + 1] {
                    best_score[i + 1] = cand;
                    best_prev[i + 1] = (i, None);
                }
            }
        }

        let mut rev_steps: Vec<(usize, usize, Option<u32>)> = Vec::new();
        let mut pos = n;
        while pos > 0 {
            let (prev, tok_opt) = best_prev[pos];
            rev_steps.push((prev, pos, tok_opt));
            pos = prev;
        }
        rev_steps.reverse();

        for (s_char, e_char, tok_opt) in rev_steps {
            let cp_start = base_cp_offset + s_char;
            let cp_end = base_cp_offset + e_char;
            if let Some(tok_id) = tok_opt {
                out_ids.push(i64::from(tok_id));
                out_offsets.push((cp_start, cp_end));
            } else {
                let slice = &seg[boundaries[s_char]..boundaries[e_char]];
                let mut emitted_bytes = false;
                for &byte in slice.as_bytes() {
                    if let Some(bid) = self.byte_tokens[usize::from(byte)] {
                        out_ids.push(i64::from(bid));
                        out_offsets.push((cp_start, cp_end));
                        emitted_bytes = true;
                    }
                }
                if !emitted_bytes {
                    out_ids.push(i64::from(self.unk_id));
                    out_offsets.push((cp_start, cp_end));
                }
            }
        }
    }

    pub fn encode(&self, text: &str) -> EncodedSequence {
        let mut ids = Vec::with_capacity(text.chars().count().saturating_add(4));
        let mut offsets = Vec::with_capacity(text.chars().count().saturating_add(4));

        ids.push(i64::from(self.bos_id));
        offsets.push((0, 0));

        let max_interior = self.max_length.saturating_sub(2);
        for (seg, base_cp) in self.pre_tokenize(text) {
            self.encode_segment(&seg, base_cp, &mut ids, &mut offsets);
            if ids.len().saturating_sub(1) >= max_interior {
                ids.truncate(max_interior + 1);
                offsets.truncate(max_interior + 1);
                break;
            }
        }

        ids.push(i64::from(self.eos_id));
        offsets.push((0, 0));

        let mask = vec![1_i64; ids.len()];
        EncodedSequence {
            input_ids: ids,
            attention_mask: mask,
            offsets,
        }
    }

    pub fn encode_batch(&self, texts: &[&str]) -> EncodedBatch {
        let encoded: Vec<EncodedSequence> = texts.iter().map(|t| self.encode(t)).collect();
        let seq_len = encoded.iter().map(|e| e.input_ids.len()).max().unwrap_or(0);
        let pad = i64::from(self.pad_id);
        let mut input_ids_flat = Vec::with_capacity(encoded.len().saturating_mul(seq_len));
        let mut attention_mask_flat = Vec::with_capacity(encoded.len().saturating_mul(seq_len));
        let mut per_sequence_offsets = Vec::with_capacity(encoded.len());

        for seq in encoded {
            let pad_count = seq_len.saturating_sub(seq.input_ids.len());
            input_ids_flat.extend(seq.input_ids);
            input_ids_flat.extend(std::iter::repeat_n(pad, pad_count));
            attention_mask_flat.extend(seq.attention_mask);
            attention_mask_flat.extend(std::iter::repeat_n(0_i64, pad_count));
            per_sequence_offsets.push(seq.offsets);
        }

        EncodedBatch {
            batch_size: texts.len(),
            seq_len,
            input_ids_flat,
            attention_mask_flat,
            per_sequence_offsets,
        }
    }
}
