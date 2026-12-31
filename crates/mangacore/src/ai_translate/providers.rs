use std::fmt::Write as _;
use std::time::Duration;

use percent_encoding::{NON_ALPHANUMERIC, utf8_percent_encode};
use reqwest::Client;
use reqwest::header::{AUTHORIZATION, CONTENT_TYPE};
use serde_json::{Value, json};

use crate::ai_translate::extractor::{apply_glossary_placeholders, restore_glossary_placeholders};
use crate::ai_translate::json_repair::parse_and_repair_translated_json;
use crate::ai_translate::{
    AiTranslateError, DialogueItem, GlossaryTerm, LOCAL_NMT_PACK_HYMT3_18B,
    LOCAL_NMT_PACK_MLKIT_FAST, MAX_ITEMS_PER_TRANSLATION_BATCH, MAX_PREV_CONTEXT_LINES,
    ProviderModelInfo, TranslatedDialogueJson, TranslatedDialogueLine, TranslationEngineKind,
    TranslationStyle, recommended_presets,
};
use crate::http::CancellationToken;

pub const GOOGLE_TRANSLATE_ENDPOINT: &str = "https://translate.googleapis.com/translate_a/single";
pub const GEMINI_API_BASE: &str = "https://generativelanguage.googleapis.com/v1beta";
pub const GROQ_API_BASE: &str = "https://api.groq.com";
pub const OPENROUTER_API_BASE: &str = "https://openrouter.ai";

pub const LLM_SYSTEM_PROMPT: &str = "Fast manga dialogue translator. Translate every item in \"d\" from \"src\" to comic \"dst\" using \"style\", \"hon\" (preserve honorifics if true), \"ctx\", and \"prev\" for consistent pronouns and tone. Keep lines concise for speech bubbles. Preserve every \"id\". Return ONLY valid JSON: {\"d\":[{\"id\":1,\"t\":\"...\"}]}.";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub enum LocalNmtPromptMode {
    Standard,
    StrictRetry,
}

#[derive(Debug, Clone)]
pub struct LocalNmtPromptInput<'a> {
    pub pack_id: &'a str,
    pub src_lang: &'a str,
    pub dst_lang: &'a str,
    pub style: TranslationStyle,
    pub keep_honorifics: bool,
    pub glossary: &'a [GlossaryTerm],
    pub items: &'a [DialogueItem],
}

pub fn language_display_name(code: &str) -> &'static str {
    match code.trim().to_ascii_lowercase().as_str() {
        "en" | "en-us" | "en-gb" => "English",
        "vi" | "vi-vn" => "Vietnamese",
        "ja" | "jp" | "ja-jp" => "Japanese",
        "ko" | "kr" | "ko-kr" => "Korean",
        "zh" | "zh-cn" | "zh-hans" => "Simplified Chinese",
        "zh-tw" | "zh-hk" | "zh-hant" => "Traditional Chinese",
        "th" | "th-th" => "Thai",
        "ru" | "ru-ru" => "Russian",
        "fr" | "fr-fr" => "French",
        "es" | "es-es" => "Spanish",
        "de" | "de-de" => "German",
        "id" | "id-id" => "Indonesian",
        _ => "the target language",
    }
}

pub fn build_numbered_local_lines(items: &[DialogueItem]) -> String {
    let mut out = String::new();
    for (idx, item) in items.iter().enumerate() {
        if idx > 0 {
            out.push('\n');
        }
        let clean: String = item.raw.split_whitespace().collect::<Vec<_>>().join(" ");
        let _ = write!(out, "{}|{clean}", idx + 1);
    }
    out
}

pub fn build_local_nmt_prompts(
    input: &LocalNmtPromptInput<'_>,
    mode: LocalNmtPromptMode,
) -> (String, String) {
    let numbered = build_numbered_local_lines(input.items);
    if input.pack_id == LOCAL_NMT_PACK_MLKIT_FAST {
        return (String::new(), numbered);
    }
    let src_name = language_display_name(input.src_lang);
    let dst_name = language_display_name(input.dst_lang);
    let glossary_line = if input.glossary.is_empty() {
        String::new()
    } else {
        let pairs: Vec<String> = input
            .glossary
            .iter()
            .take(16)
            .map(|g| format!("{}={}", g.term_src.trim(), g.term_dst.trim()))
            .collect();
        format!("Terms: {}\n", pairs.join(", "))
    };
    let retry_note = match mode {
        LocalNmtPromptMode::Standard => "",
        LocalNmtPromptMode::StrictRetry => {
            "Every line must be translated into the target language without repeating the source text.\n"
        }
    };
    let style_note = match input.style {
        TranslationStyle::Literal => "literal",
        TranslationStyle::Casual => "casual comic",
        TranslationStyle::Natural => "natural comic",
    };

    if input.pack_id == LOCAL_NMT_PACK_HYMT3_18B {
        let retry_clause = match mode {
            LocalNmtPromptMode::Standard => "",
            LocalNmtPromptMode::StrictRetry => {
                " Translate every single line without echoing the source text."
            }
        };
        let user = format!(
            "Translate the following numbered manga lines from {src_name} into {style_note} {dst_name}. Keep each leading line number and pipe (1|, 2|, ...) on its own line and keep lines concise.{retry_clause} Output only the translated lines in {dst_name} without explanation:\n{glossary_line}\n{numbered}"
        );
        return (String::new(), user);
    }

    let hon_note = if input.keep_honorifics {
        "Keep honorifics."
    } else {
        "Adapt honorifics."
    };
    let system = format!(
        "You are a manga translator. Translate each numbered line from {src_name} into {style_note} {dst_name}. {hon_note} Keep each line's leading number and pipe (1|, 2|, ...). Output ONLY the translated lines in {dst_name}, one per input line. Never repeat {src_name} or add commentary."
    );
    let user =
        format!("Translate to {dst_name}:\n{glossary_line}{retry_note}{numbered}\n/no_think");
    (system, user)
}

pub fn select_complex_indices_for_refine(
    items: &[DialogueItem],
    max_items: usize,
    max_total_chars: usize,
) -> Vec<usize> {
    if items.is_empty() || max_items == 0 || max_total_chars == 0 {
        return Vec::new();
    }
    let mut ranked: Vec<(usize, usize)> = items
        .iter()
        .enumerate()
        .filter_map(|(idx, item)| {
            let trimmed = item.raw.trim();
            let char_len = trimmed.chars().count();
            let has_alpha = trimmed.chars().any(char::is_alphabetic);
            if !has_alpha || char_len < 12 {
                return None;
            }
            let word_bonus = trimmed.split_whitespace().count().saturating_mul(3);
            let punct_bonus = usize::from(
                trimmed.contains(',')
                    || trimmed.contains('?')
                    || trimmed.contains('!')
                    || trimmed.contains('。')
                    || trimmed.contains('、'),
            ) * 4;
            Some((
                idx,
                char_len
                    .saturating_add(word_bonus)
                    .saturating_add(punct_bonus),
            ))
        })
        .collect();
    ranked.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(&b.0)));

    let mut chosen = Vec::new();
    let mut used_chars = 0_usize;
    for (idx, _) in ranked {
        if chosen.len() >= max_items {
            break;
        }
        let len = items[idx].raw.trim().chars().count();
        if !chosen.is_empty() && used_chars.saturating_add(len) > max_total_chars {
            continue;
        }
        used_chars = used_chars.saturating_add(len);
        chosen.push(idx);
    }
    chosen.sort_unstable();
    chosen
}

fn strip_local_think_and_fences(raw: &str) -> String {
    let mut out = String::with_capacity(raw.len());
    let mut cursor = 0_usize;
    let lower = raw.to_ascii_lowercase();
    while cursor < raw.len() {
        let Some(rel_start) = lower[cursor..].find("<think>") else {
            out.push_str(&raw[cursor..]);
            break;
        };
        let start = cursor + rel_start;
        out.push_str(&raw[cursor..start]);
        let after_open = start + "<think>".len();
        if let Some(rel_end) = lower[after_open..].find("</think>") {
            cursor = after_open + rel_end + "</think>".len();
        } else {
            break;
        }
    }
    let trimmed = out.trim();
    if let Some(rest) = trimmed.strip_prefix("```") {
        let after_lang = rest.split_once('\n').map_or(rest, |(_, body)| body).trim();
        return after_lang
            .strip_suffix("```")
            .unwrap_or(after_lang)
            .trim()
            .to_owned();
    }
    trimmed.to_owned()
}

fn sanitize_local_nmt_text(raw: &str) -> String {
    let mut s = raw.trim();
    while let Some(rest) = s
        .strip_prefix("N|")
        .or_else(|| s.strip_prefix("n|"))
        .or_else(|| s.strip_prefix("N>"))
        .or_else(|| s.strip_prefix("n>"))
        .or_else(|| s.strip_prefix("N｜"))
        .or_else(|| s.strip_prefix("n｜"))
        .or_else(|| s.strip_prefix('|'))
        .or_else(|| s.strip_prefix('>'))
        .or_else(|| s.strip_prefix('｜'))
    {
        s = rest.trim_start();
    }
    while let Some(rest) = s
        .strip_suffix("N|")
        .or_else(|| s.strip_suffix("n|"))
        .or_else(|| s.strip_suffix("|N"))
        .or_else(|| s.strip_suffix("|n"))
        .or_else(|| s.strip_suffix("N>"))
        .or_else(|| s.strip_suffix("n>"))
        .or_else(|| s.strip_suffix('|'))
        .or_else(|| s.strip_suffix('｜'))
    {
        s = rest.trim_end();
    }
    let trimmed = s.trim();
    if trimmed.is_empty() || !trimmed.chars().any(char::is_alphanumeric) {
        return String::new();
    }
    if trimmed.contains('|') {
        let parts: Vec<&str> = trimmed.split('|').map(str::trim).collect();
        let all_tiny = parts.len() >= 2
            && parts
                .iter()
                .all(|p| p.chars().filter(|c| c.is_alphanumeric()).count() <= 1);
        if all_tiny {
            return String::new();
        }
    }
    trimmed.to_owned()
}

pub fn is_truncated_hybrid_refinement(src: &str, baseline: &str, refined: &str) -> bool {
    let ref_trimmed = refined.trim();
    if ref_trimmed.is_empty() {
        return true;
    }
    let base_trimmed = baseline.trim();
    let base_chars = base_trimmed.chars().count();
    let ref_chars = ref_trimmed.chars().count();
    let src_chars = src.trim().chars().count();
    let base_words = base_trimmed.split_whitespace().count();
    if base_chars >= 12 && base_words >= 3 && ref_chars < 4 {
        return true;
    }
    base_chars >= 20 && src_chars >= 12 && ref_chars.saturating_mul(4) < base_chars
}

fn parse_numbered_prefix(line: &str) -> Option<(usize, &str)> {
    let trimmed = line.trim();
    if trimmed.is_empty() {
        return None;
    }
    let stripped = trimmed
        .strip_prefix('[')
        .or_else(|| trimmed.strip_prefix('('))
        .unwrap_or(trimmed);
    let digits_len = stripped.bytes().take_while(u8::is_ascii_digit).count();
    if digits_len == 0 || digits_len > 5 {
        return None;
    }
    let num: usize = stripped[..digits_len].parse().ok()?;
    let rest = stripped[digits_len..].trim_start();
    let after_sep = rest
        .strip_prefix("|>")
        .or_else(|| rest.strip_prefix('|'))
        .or_else(|| rest.strip_prefix('｜'))
        .or_else(|| rest.strip_prefix("->"))
        .or_else(|| rest.strip_prefix('>'))
        .or_else(|| rest.strip_prefix("]|"))
        .or_else(|| rest.strip_prefix(']'))
        .or_else(|| rest.strip_prefix(')'))
        .or_else(|| rest.strip_prefix(':'))
        .or_else(|| rest.strip_prefix('：'))
        .or_else(|| rest.strip_prefix('.'))
        .or_else(|| rest.strip_prefix(" - "))
        .or_else(|| rest.strip_prefix('-'))?;
    let text = after_sep.trim();
    if text.is_empty() {
        None
    } else {
        Some((num, text))
    }
}

fn parse_plain_local_nmt_lines(
    cleaned: &str,
    plain_lines: &[String],
    expected_items: &[DialogueItem],
) -> Result<(TranslatedDialogueJson, bool), AiTranslateError> {
    if cleaned.contains('{')
        && let Ok(json_res) = parse_and_repair_translated_json(cleaned, expected_items)
    {
        return Ok(json_res);
    }
    if plain_lines.len() == expected_items.len() {
        let mut partial = false;
        let mut any_valid = false;
        let lines = expected_items
            .iter()
            .zip(plain_lines)
            .map(|(item, raw)| {
                let t = sanitize_local_nmt_text(raw);
                if t.is_empty() {
                    partial = true;
                    TranslatedDialogueLine {
                        id: item.id,
                        t: item.raw.clone(),
                    }
                } else {
                    any_valid = true;
                    TranslatedDialogueLine { id: item.id, t }
                }
            })
            .collect();
        if any_valid {
            return Ok((TranslatedDialogueJson { d: lines }, partial));
        }
    }
    if expected_items.len() == 1 && !plain_lines.is_empty() {
        let joined = sanitize_local_nmt_text(&plain_lines.join(" "));
        if !joined.is_empty() {
            return Ok((
                TranslatedDialogueJson {
                    d: vec![TranslatedDialogueLine {
                        id: expected_items[0].id,
                        t: joined,
                    }],
                },
                false,
            ));
        }
    }
    Err(AiTranslateError::InvalidResponse(
        "unparseable local NMT output".to_owned(),
    ))
}

pub fn parse_local_nmt_numbered_output(
    raw_output: &str,
    expected_items: &[DialogueItem],
) -> Result<(TranslatedDialogueJson, bool), AiTranslateError> {
    if expected_items.is_empty() {
        return Ok((TranslatedDialogueJson { d: Vec::new() }, false));
    }
    let cleaned = strip_local_think_and_fences(raw_output);
    if cleaned.is_empty() {
        return Err(AiTranslateError::InvalidResponse(
            "empty local NMT response".to_owned(),
        ));
    }

    let mut by_slot: std::collections::HashMap<usize, String> = std::collections::HashMap::new();
    let mut by_item_id: std::collections::HashMap<u16, String> = std::collections::HashMap::new();
    let mut plain_lines: Vec<String> = Vec::new();

    for raw_line in cleaned.lines() {
        let trimmed = raw_line.trim();
        if trimmed.is_empty() {
            continue;
        }
        plain_lines.push(trimmed.to_owned());
        if let Some((num, text)) = parse_numbered_prefix(trimmed) {
            let clean_text = sanitize_local_nmt_text(text);
            if clean_text.is_empty() {
                continue;
            }
            if num >= 1 && num <= expected_items.len() {
                by_slot.entry(num - 1).or_insert(clean_text);
            } else if let Ok(id_u16) = u16::try_from(num) {
                by_item_id.entry(id_u16).or_insert(clean_text);
            }
        }
    }

    if by_slot.is_empty() && by_item_id.is_empty() {
        return parse_plain_local_nmt_lines(&cleaned, &plain_lines, expected_items);
    }

    let mut partial = false;
    let positional_fallback = plain_lines.len() == expected_items.len();
    let mut lines = Vec::with_capacity(expected_items.len());
    for (slot, item) in expected_items.iter().enumerate() {
        let found = by_slot
            .get(&slot)
            .or_else(|| by_item_id.get(&item.id))
            .filter(|s| !s.trim().is_empty())
            .cloned()
            .or_else(|| {
                if positional_fallback {
                    let raw_pos = plain_lines[slot].trim();
                    let body = parse_numbered_prefix(raw_pos).map_or(raw_pos, |(_, txt)| txt);
                    let cleaned_pos = sanitize_local_nmt_text(body);
                    (!cleaned_pos.is_empty()).then_some(cleaned_pos)
                } else {
                    None
                }
            });
        if let Some(t) = found {
            lines.push(TranslatedDialogueLine {
                id: item.id,
                t: t.trim().to_owned(),
            });
        } else {
            partial = true;
            lines.push(TranslatedDialogueLine {
                id: item.id,
                t: item.raw.clone(),
            });
        }
    }
    Ok((TranslatedDialogueJson { d: lines }, partial))
}

const RETRY_BACKOFF_MS: [u64; 2] = [800, 2000];

#[derive(Debug, Clone)]
pub struct CloudTranslateRequest<'a> {
    pub engine: TranslationEngineKind,
    pub api_key: &'a str,
    pub model: &'a str,
    pub src_lang: &'a str,
    pub dst_lang: &'a str,
    pub style: TranslationStyle,
    pub keep_honorifics: bool,
    pub glossary: &'a [GlossaryTerm],
    pub prev_lines: &'a [String],
    pub items: &'a [DialogueItem],
    pub endpoint_override: Option<&'a str>,
}

#[derive(Debug, Clone)]
pub struct CompactPromptInput<'a> {
    pub src_lang: &'a str,
    pub dst_lang: &'a str,
    pub style: TranslationStyle,
    pub keep_honorifics: bool,
    pub glossary: &'a [GlossaryTerm],
    pub prev_lines: &'a [String],
    pub items: &'a [DialogueItem],
}

pub fn build_compact_llm_payload(input: &CompactPromptInput<'_>) -> String {
    build_compact_llm_payload_with_hint(input, None)
}

pub fn build_compact_llm_payload_with_hint(
    input: &CompactPromptInput<'_>,
    retry_hint: Option<&str>,
) -> String {
    let mut ctx_parts = Vec::new();
    if !input.glossary.is_empty() {
        let pairs: Vec<String> = input
            .glossary
            .iter()
            .take(32)
            .map(|g| format!("{}={}", g.term_src.trim(), g.term_dst.trim()))
            .collect();
        ctx_parts.push(format!("Terms: {}", pairs.join(", ")));
    }
    if let Some(hint) = retry_hint.map(str::trim).filter(|s| !s.is_empty()) {
        ctx_parts.push(hint.to_owned());
    }
    let ctx = ctx_parts.join(". ");
    let prev: Vec<&str> = input
        .prev_lines
        .iter()
        .rev()
        .take(MAX_PREV_CONTEXT_LINES)
        .rev()
        .map(String::as_str)
        .collect();
    let d: Vec<Value> = input
        .items
        .iter()
        .map(|it| json!({ "id": it.id, "t": it.raw }))
        .collect();
    json!({
        "src": input.src_lang,
        "dst": input.dst_lang,
        "style": input.style.as_wire_str(),
        "hon": input.keep_honorifics,
        "ctx": ctx,
        "prev": prev,
        "d": d
    })
    .to_string()
}

fn parse_google_gtx_text(val: &Value) -> Option<String> {
    let sentences = val.as_array()?.first()?.as_array()?;
    let mut out = String::new();
    for seg in sentences {
        if let Some(piece) = seg
            .as_array()
            .and_then(|a| a.first())
            .and_then(Value::as_str)
        {
            out.push_str(piece);
        }
    }
    Some(out)
}

const GOOGLE_CLIENT_MODES: [&str; 3] = ["gtx", "tw-ob", "dict-chrome-ex"];
const GOOGLE_MAX_BATCH_ITEMS: usize = 12;
const GOOGLE_MAX_BATCH_CHARS: usize = 900;
const GOOGLE_MAX_GET_QUERY_BYTES: usize = 1400;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum GoogleHttpMethod {
    Get,
    Post,
}

struct GoogleGtxParams<'a> {
    base_url: &'a str,
    mode: &'a str,
    source_param: &'a str,
    target_param: &'a str,
    query_param: &'a str,
    method: GoogleHttpMethod,
}

async fn send_google_gtx_attempt(
    client: &Client,
    params: &GoogleGtxParams<'_>,
    cancel: &CancellationToken,
) -> Result<reqwest::Response, AiTranslateError> {
    let base_query = format!(
        "{}?client={}&sl={}&tl={}&dt=t",
        params.base_url, params.mode, params.source_param, params.target_param
    );
    let req_builder = match params.method {
        GoogleHttpMethod::Post => client
            .post(&base_query)
            .header(CONTENT_TYPE, "application/x-www-form-urlencoded")
            .body(format!("q={}", params.query_param)),
        GoogleHttpMethod::Get => client.get(format!("{base_query}&q={}", params.query_param)),
    };
    let fut = req_builder.timeout(Duration::from_secs(12)).send();
    tokio::select! {
        biased;
        () = cancel.cancelled() => Err(AiTranslateError::Cancelled),
        r = fut => r.map_err(classify_reqwest_error),
    }
}

async fn call_google_gtx_single(
    client: &Client,
    base_url: &str,
    src_lang: &str,
    dst_lang: &str,
    text: &str,
    cancel: &CancellationToken,
) -> Result<String, AiTranslateError> {
    if cancel.is_cancelled() {
        return Err(AiTranslateError::Cancelled);
    }
    let sl = if src_lang.trim().is_empty() {
        "auto"
    } else {
        src_lang.trim()
    };
    let query_param = utf8_percent_encode(text, NON_ALPHANUMERIC).to_string();
    let source_param = utf8_percent_encode(sl, NON_ALPHANUMERIC).to_string();
    let target_param = utf8_percent_encode(dst_lang.trim(), NON_ALPHANUMERIC).to_string();
    let initial_method = if query_param.len() > GOOGLE_MAX_GET_QUERY_BYTES {
        GoogleHttpMethod::Post
    } else {
        GoogleHttpMethod::Get
    };
    let mut last_err = AiTranslateError::Network("google translate unavailable".to_owned());

    for mode in GOOGLE_CLIENT_MODES {
        let mut resp_res = send_google_gtx_attempt(
            client,
            &GoogleGtxParams {
                base_url,
                mode,
                source_param: &source_param,
                target_param: &target_param,
                query_param: &query_param,
                method: initial_method,
            },
            cancel,
        )
        .await;

        let needs_post_retry = match &resp_res {
            Err(AiTranslateError::Cancelled) => return Err(AiTranslateError::Cancelled),
            Err(_) => initial_method == GoogleHttpMethod::Get,
            Ok(resp) => initial_method == GoogleHttpMethod::Get && resp.status().as_u16() == 414,
        };
        if needs_post_retry {
            resp_res = send_google_gtx_attempt(
                client,
                &GoogleGtxParams {
                    base_url,
                    mode,
                    source_param: &source_param,
                    target_param: &target_param,
                    query_param: &query_param,
                    method: GoogleHttpMethod::Post,
                },
                cancel,
            )
            .await;
        }

        let resp = match resp_res {
            Ok(r) => r,
            Err(AiTranslateError::Cancelled) => return Err(AiTranslateError::Cancelled),
            Err(err) => {
                last_err = err;
                continue;
            }
        };
        let status = resp.status().as_u16();
        if status == 429 || status == 403 {
            last_err = AiTranslateError::RateLimited("google translate rate limited".to_owned());
            continue;
        }
        if !resp.status().is_success() {
            last_err = AiTranslateError::Network(format!("google translate http {status}"));
            continue;
        }
        let val: Value = match resp.json().await {
            Ok(v) => v,
            Err(e) => {
                last_err = AiTranslateError::InvalidResponse(e.to_string());
                continue;
            }
        };
        if let Some(parsed) = parse_google_gtx_text(&val) {
            return Ok(parsed);
        }
        last_err = AiTranslateError::InvalidResponse("unexpected gtx json".to_owned());
    }
    Err(last_err)
}

fn split_google_chunks(prepared: &[TranslatedDialogueLine]) -> Vec<&[TranslatedDialogueLine]> {
    let mut chunks = Vec::new();
    let mut start = 0_usize;
    let mut chars_in_chunk = 0_usize;
    for (idx, line) in prepared.iter().enumerate() {
        let line_chars = line.t.chars().count().saturating_add(12);
        let exceeds_count = idx.saturating_sub(start) >= GOOGLE_MAX_BATCH_ITEMS;
        let exceeds_chars =
            idx > start && chars_in_chunk.saturating_add(line_chars) > GOOGLE_MAX_BATCH_CHARS;
        if exceeds_count || exceeds_chars {
            chunks.push(&prepared[start..idx]);
            start = idx;
            chars_in_chunk = 0;
        }
        chars_in_chunk = chars_in_chunk.saturating_add(line_chars);
    }
    if start < prepared.len() {
        chunks.push(&prepared[start..]);
    }
    chunks
}

fn split_google_batch_anchors(
    translated_blob: &str,
    expected: &[TranslatedDialogueLine],
) -> Option<Vec<TranslatedDialogueLine>> {
    let mut results = Vec::with_capacity(expected.len());
    let mut cursor = 0_usize;
    for (idx, line) in expected.iter().enumerate() {
        let marker = format!("<<<{}>>>", line.id);
        let found_rel = translated_blob[cursor..].find(&marker)?;
        let content_start = cursor + found_rel + marker.len();
        let content_end = if let Some(next_line) = expected.get(idx + 1) {
            let next_marker = format!("<<<{}>>>", next_line.id);
            let next_rel = translated_blob[content_start..].find(&next_marker)?;
            content_start + next_rel
        } else {
            translated_blob.len()
        };
        let text = translated_blob[content_start..content_end]
            .trim()
            .to_owned();
        results.push(TranslatedDialogueLine {
            id: line.id,
            t: text,
        });
        cursor = content_end;
    }
    if results.len() == expected.len() {
        Some(results)
    } else {
        None
    }
}

fn is_cjk_or_kana_or_hangul(c: char) -> bool {
    matches!(
        c,
        '\u{3040}'..='\u{30FF}'
            | '\u{3400}'..='\u{4DBF}'
            | '\u{4E00}'..='\u{9FFF}'
            | '\u{AC00}'..='\u{D7AF}'
    )
}

fn is_cjk_target_lang(lang: &str) -> bool {
    let clean = lang.trim().to_ascii_lowercase();
    clean.starts_with("ja") || clean.starts_with("zh") || clean.starts_with("ko")
}

const VIETNAMESE_DIACRITICS: &str = "àáảãạăằắẳẵặâầấẩẫậđèéẻẽẹêềếểễệìíỉĩịòóỏõọôồốổỗộơờớởỡợùúủũụưừứửữựỳýỷỹỵÀÁẢÃẠĂẰẮẲẴẶÂẦẤẨẪẬĐÈÉẺẼẸÊỀẾỂỄỆÌÍỈĨỊÒÓỎÕỌÔỒỐỔỖỘƠỜỚỞỠỢÙÚỦŨỤƯỪỨỬỮỰỲÝỶỸỴ";

fn is_vietnamese_diacritic(c: char) -> bool {
    VIETNAMESE_DIACRITICS.contains(c)
}

fn is_english_stopword(w: &str) -> bool {
    matches!(
        w,
        "the"
            | "you"
            | "your"
            | "what"
            | "that"
            | "this"
            | "are"
            | "was"
            | "were"
            | "not"
            | "have"
            | "with"
            | "for"
            | "from"
            | "will"
            | "just"
            | "know"
            | "want"
            | "going"
            | "here"
            | "there"
            | "they"
            | "them"
            | "their"
            | "about"
            | "would"
            | "could"
            | "should"
            | "really"
            | "think"
            | "wait"
            | "stop"
            | "please"
            | "sorry"
            | "thank"
            | "thanks"
            | "hello"
            | "don't"
            | "can't"
            | "won't"
            | "didn't"
            | "it's"
            | "i'm"
            | "you're"
            | "we're"
    )
}

fn is_thai_char(c: char) -> bool {
    matches!(c, '\u{0E00}'..='\u{0E7F}')
}

fn is_cyrillic_char(c: char) -> bool {
    matches!(c, '\u{0400}'..='\u{04FF}')
}

pub fn looks_untranslated_line(src: &str, out: &str, src_lang: &str, dst_lang: &str) -> bool {
    if src_lang.eq_ignore_ascii_case(dst_lang) {
        return false;
    }
    let compact_src: String = src.chars().filter(|c| !c.is_whitespace()).collect();
    let compact_out: String = out.chars().filter(|c| !c.is_whitespace()).collect();
    if compact_src.is_empty() || compact_out.is_empty() {
        return true;
    }
    let has_letters = compact_src.chars().any(char::is_alphabetic);
    if !has_letters {
        return false;
    }
    if compact_src.eq_ignore_ascii_case(&compact_out) && compact_src.chars().count() >= 2 {
        return true;
    }
    let dst_low = dst_lang.trim().to_ascii_lowercase();
    if !is_cjk_target_lang(&dst_low) {
        let src_cjk = compact_src
            .chars()
            .filter(|&c| is_cjk_or_kana_or_hangul(c))
            .count();
        let out_cjk = compact_out
            .chars()
            .filter(|&c| is_cjk_or_kana_or_hangul(c))
            .count();
        if src_cjk >= 2 && out_cjk * 2 >= src_cjk {
            return true;
        }
    }
    let ascii_letters = compact_out
        .chars()
        .filter(char::is_ascii_alphabetic)
        .count();
    if dst_low.starts_with("vi") && ascii_letters >= 10 && !out.chars().any(is_vietnamese_diacritic)
    {
        let out_words: Vec<String> = out
            .split(|c: char| !c.is_ascii_alphabetic() && c != '\'')
            .filter(|w| w.len() >= 2)
            .map(str::to_ascii_lowercase)
            .collect();
        let src_words: std::collections::HashSet<String> = src
            .split(|c: char| !c.is_ascii_alphabetic() && c != '\'')
            .filter(|w| w.len() >= 2)
            .map(str::to_ascii_lowercase)
            .collect();
        let shared = out_words
            .iter()
            .filter(|w| src_words.contains(w.as_str()))
            .count();
        let eng_hits = out_words
            .iter()
            .filter(|w| is_english_stopword(w.as_str()))
            .count();
        if (shared >= 2 && shared * 2 >= out_words.len()) || eng_hits >= 2 {
            return true;
        }
    }
    if ascii_letters >= 10 {
        if is_cjk_target_lang(&dst_low) && !compact_out.chars().any(is_cjk_or_kana_or_hangul) {
            return true;
        }
        if dst_low.starts_with("th") && !compact_out.chars().any(is_thai_char) {
            return true;
        }
        if dst_low.starts_with("ru") && !compact_out.chars().any(is_cyrillic_char) {
            return true;
        }
    }
    false
}

async fn retry_single_google_line(
    client: &Client,
    base_url: &str,
    src_lang: &str,
    dst_lang: &str,
    text: &str,
    cancel: &CancellationToken,
) -> Option<String> {
    if let Ok(single) =
        call_google_gtx_single(client, base_url, src_lang, dst_lang, text, cancel).await
    {
        let trimmed = single.trim();
        if !trimmed.is_empty() && !looks_untranslated_line(text, trimmed, src_lang, dst_lang) {
            return Some(trimmed.to_owned());
        }
    }
    if !src_lang.eq_ignore_ascii_case("auto")
        && let Ok(single) =
            call_google_gtx_single(client, base_url, "auto", dst_lang, text, cancel).await
    {
        let trimmed = single.trim();
        if !trimmed.is_empty() && !looks_untranslated_line(text, trimmed, src_lang, dst_lang) {
            return Some(trimmed.to_owned());
        }
    }
    None
}

pub async fn translate_with_google(
    client: &Client,
    src_lang: &str,
    dst_lang: &str,
    items: &[DialogueItem],
    glossary: &[GlossaryTerm],
    endpoint_override: Option<&str>,
    cancel: &CancellationToken,
) -> Result<TranslatedDialogueJson, AiTranslateError> {
    if items.is_empty() {
        return Ok(TranslatedDialogueJson { d: Vec::new() });
    }
    let base_url = endpoint_override
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or(GOOGLE_TRANSLATE_ENDPOINT);
    let (prepared, replacements) = apply_glossary_placeholders(items, glossary);
    let mut all_translated = Vec::with_capacity(prepared.len());

    for chunk in split_google_chunks(&prepared) {
        let mut batch_blob = String::new();
        for (idx, line) in chunk.iter().enumerate() {
            if idx > 0 {
                batch_blob.push('\n');
            }
            let _ = write!(batch_blob, "<<<{}>>>\n{}", line.id, line.t);
        }
        let raw_out =
            call_google_gtx_single(client, base_url, src_lang, dst_lang, &batch_blob, cancel)
                .await?;
        if let Some(parsed_chunk) = split_google_batch_anchors(&raw_out, chunk) {
            for (src_line, mut entry) in chunk.iter().zip(parsed_chunk) {
                if looks_untranslated_line(&src_line.t, &entry.t, src_lang, dst_lang)
                    && let Some(fixed) = retry_single_google_line(
                        client,
                        base_url,
                        src_lang,
                        dst_lang,
                        &src_line.t,
                        cancel,
                    )
                    .await
                {
                    entry.t = fixed;
                }
                entry.t = restore_glossary_placeholders(&entry.t, &replacements);
                all_translated.push(entry);
            }
        } else {
            for line in chunk {
                let single =
                    retry_single_google_line(client, base_url, src_lang, dst_lang, &line.t, cancel)
                        .await;
                let resolved = match single {
                    Some(text) => text,
                    None => call_google_gtx_single(
                        client, base_url, src_lang, dst_lang, &line.t, cancel,
                    )
                    .await?
                    .trim()
                    .to_owned(),
                };
                all_translated.push(TranslatedDialogueLine {
                    id: line.id,
                    t: restore_glossary_placeholders(&resolved, &replacements),
                });
            }
        }
    }

    Ok(TranslatedDialogueJson { d: all_translated })
}

fn truncate_clean_text(raw: &str, max_chars: usize) -> String {
    let single_line: String = raw.split_whitespace().collect::<Vec<_>>().join(" ");
    let mut out: String = single_line.chars().take(max_chars).collect();
    if single_line.chars().count() > max_chars {
        out.push('…');
    }
    out
}

fn extract_provider_error_message(body: &str) -> String {
    if let Ok(val) = serde_json::from_str::<Value>(body) {
        let primary = val
            .pointer("/error/message")
            .and_then(Value::as_str)
            .or_else(|| val.get("message").and_then(Value::as_str))
            .or_else(|| val.get("error").and_then(Value::as_str))
            .map(str::trim)
            .filter(|s| !s.is_empty());
        let raw_meta = val
            .pointer("/error/metadata/raw")
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|s| !s.is_empty());
        if let Some(msg) = primary {
            let clean = msg
                .split("See available models")
                .next()
                .unwrap_or(msg)
                .trim();
            if let Some(meta) = raw_meta
                && !clean.contains(meta)
                && clean.len() < 120
            {
                return truncate_clean_text(&format!("{clean} ({meta})"), 200);
            }
            return truncate_clean_text(clean, 200);
        }
    }
    truncate_clean_text(body, 180)
}

fn classify_reqwest_error(err: reqwest::Error) -> AiTranslateError {
    let is_connect = err.is_connect();
    let is_timeout = err.is_timeout();
    let stripped = err.without_url();
    let mut detail = stripped.to_string();
    if let Some(src) = std::error::Error::source(&stripped) {
        let src_str = src.to_string();
        if !src_str.is_empty() && !detail.contains(&src_str) {
            detail = format!("{detail}: {src_str}");
        }
    }
    let clean = truncate_clean_text(&detail, 200);
    if is_timeout {
        return AiTranslateError::Network(format!("timeout: {clean}"));
    }
    if is_connect || clean.to_ascii_lowercase().contains("dns") {
        return AiTranslateError::NetworkOffline(clean);
    }
    AiTranslateError::Network(clean)
}

fn map_http_status_error(status: u16, detail: &str) -> AiTranslateError {
    let clean = extract_provider_error_message(detail);
    match status {
        401 => AiTranslateError::InvalidApiKey(if clean.is_empty() {
            "http 401".to_owned()
        } else {
            format!("http 401: {clean}")
        }),
        402 => AiTranslateError::InsufficientCredits(if clean.is_empty() {
            "http 402".to_owned()
        } else {
            clean
        }),
        403 => AiTranslateError::ProviderForbidden(if clean.is_empty() {
            "http 403".to_owned()
        } else {
            clean
        }),
        404 => AiTranslateError::ModelNotFound(if clean.is_empty() {
            "http 404".to_owned()
        } else {
            clean
        }),
        429 => AiTranslateError::RateLimited(if clean.is_empty() {
            "http 429".to_owned()
        } else {
            clean
        }),
        _ => AiTranslateError::Network(if clean.is_empty() {
            format!("http {status}")
        } else {
            format!("http {status}: {clean}")
        }),
    }
}

fn parse_retry_after_ms(resp: &reqwest::Response) -> Option<u64> {
    resp.headers()
        .get("retry-after")
        .and_then(|v| v.to_str().ok())
        .and_then(|s| s.trim().parse::<u64>().ok())
        .map(|secs| secs.clamp(1, 10) * 1000)
}

async fn sleep_cancelable(ms: u64, cancel: &CancellationToken) -> Result<(), AiTranslateError> {
    tokio::select! {
        biased;
        () = cancel.cancelled() => Err(AiTranslateError::Cancelled),
        () = tokio::time::sleep(Duration::from_millis(ms)) => Ok(()),
    }
}

fn gemini_response_schema() -> Value {
    json!({
        "type": "OBJECT",
        "properties": {
            "d": {
                "type": "ARRAY",
                "items": {
                    "type": "OBJECT",
                    "properties": {
                        "id": { "type": "INTEGER" },
                        "t": { "type": "STRING" }
                    },
                    "required": ["id", "t"]
                }
            }
        },
        "required": ["d"]
    })
}

pub fn resolve_local_slm_chat_url(raw_endpoint: &str) -> String {
    let trimmed = raw_endpoint.trim().trim_end_matches('/');
    let lower = trimmed.to_ascii_lowercase();
    if lower.ends_with("/chat/completions") {
        trimmed.to_owned()
    } else if lower.ends_with("/v1") {
        format!("{trimmed}/chat/completions")
    } else {
        format!("{trimmed}/v1/chat/completions")
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum JsonFormatMode {
    Enforced,
    PromptOnly,
}

fn compute_cloud_max_tokens(item_count: usize) -> u32 {
    let n = u32::try_from(item_count).unwrap_or(64);
    n.saturating_mul(96).saturating_add(512).clamp(1024, 4096)
}

pub fn compute_local_nmt_max_tokens(item_count: usize) -> u32 {
    let n = u32::try_from(item_count).unwrap_or(24);
    n.saturating_mul(18).saturating_add(64).clamp(96, 448)
}

pub fn compute_local_nmt_max_tokens_for_items(items: &[DialogueItem], cap: u32) -> u32 {
    let mut non_ascii = 0_usize;
    let mut ascii = 0_usize;
    for item in items {
        for ch in item.raw.chars() {
            if ch.is_ascii() {
                ascii = ascii.saturating_add(1);
            } else {
                non_ascii = non_ascii.saturating_add(1);
            }
        }
    }
    let est = non_ascii
        .saturating_mul(2)
        .saturating_add(ascii / 2)
        .saturating_add(items.len().saturating_mul(8))
        .saturating_add(32);
    let ceiling = cap.clamp(64, 448);
    u32::try_from(est).unwrap_or(ceiling).clamp(64, ceiling)
}

fn parse_affordable_max_tokens(err_body: &str) -> Option<u32> {
    let low = err_body.to_ascii_lowercase();
    let idx = low.find("can only afford ")?;
    let tail = &low[idx + "can only afford ".len()..];
    let digits: String = tail.chars().take_while(char::is_ascii_digit).collect();
    digits.parse::<u32>().ok()
}

fn build_local_slm_request(
    client: &Client,
    base_override: Option<&str>,
    req: &CloudTranslateRequest<'_>,
    user_payload: &str,
    format_mode: JsonFormatMode,
    max_tokens: u32,
) -> Result<reqwest::RequestBuilder, AiTranslateError> {
    let Some(ep) = base_override else {
        return Err(AiTranslateError::LocalModelNotDownloaded(
            "local SLM endpoint is empty".to_owned(),
        ));
    };
    let url = resolve_local_slm_chat_url(ep);
    let mut body = json!({
        "model": req.model.trim(),
        "temperature": 0.2,
        "max_tokens": max_tokens,
        "messages": [
            { "role": "system", "content": LLM_SYSTEM_PROMPT },
            { "role": "user", "content": user_payload }
        ]
    });
    if format_mode == JsonFormatMode::Enforced
        && let Some(obj) = body.as_object_mut()
    {
        obj.insert(
            "response_format".to_owned(),
            json!({ "type": "json_object" }),
        );
    }
    let mut rb = client
        .post(&url)
        .header(CONTENT_TYPE, "application/json")
        .json(&body);
    if !req.api_key.trim().is_empty() {
        rb = rb.header(AUTHORIZATION, format!("Bearer {}", req.api_key.trim()));
    }
    Ok(rb)
}

fn build_openai_compat_body(
    model: &str,
    user_payload: &str,
    format_mode: JsonFormatMode,
    max_tokens: u32,
) -> serde_json::Value {
    let mut body = json!({
        "model": model.trim(),
        "temperature": 0.2,
        "max_tokens": max_tokens,
        "messages": [
            { "role": "system", "content": LLM_SYSTEM_PROMPT },
            { "role": "user", "content": user_payload }
        ]
    });
    if format_mode == JsonFormatMode::Enforced
        && let Some(obj) = body.as_object_mut()
    {
        obj.insert(
            "response_format".to_owned(),
            json!({ "type": "json_object" }),
        );
    }
    body
}

fn build_cloud_request(
    client: &Client,
    req: &CloudTranslateRequest<'_>,
    user_payload: &str,
    format_mode: JsonFormatMode,
    max_tokens: u32,
) -> Result<reqwest::RequestBuilder, AiTranslateError> {
    let base_override = req
        .endpoint_override
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(|s| s.trim_end_matches('/'));

    match req.engine {
        TranslationEngineKind::Gemini => {
            let base = base_override.unwrap_or(GEMINI_API_BASE);
            let encoded_model = utf8_percent_encode(req.model.trim(), NON_ALPHANUMERIC).to_string();
            let url = format!("{base}/models/{encoded_model}:generateContent");
            let body = json!({
                "systemInstruction": {
                    "parts": [{ "text": LLM_SYSTEM_PROMPT }]
                },
                "contents": [{
                    "role": "user",
                    "parts": [{ "text": user_payload }]
                }],
                "generationConfig": {
                    "temperature": 0.2,
                    "maxOutputTokens": max_tokens,
                    "responseMimeType": "application/json",
                    "responseJsonSchema": gemini_response_schema(),
                    "thinkingConfig": { "thinkingBudget": 0 }
                }
            });
            Ok(client
                .post(&url)
                .header("x-goog-api-key", req.api_key.trim())
                .header(CONTENT_TYPE, "application/json")
                .json(&body))
        }
        TranslationEngineKind::Groq => {
            let base = base_override.unwrap_or(GROQ_API_BASE);
            let url = format!("{base}/openai/v1/chat/completions");
            let mut body =
                build_openai_compat_body(req.model, user_payload, format_mode, max_tokens);
            if req.model.to_ascii_lowercase().contains("qwen3")
                && let Some(obj) = body.as_object_mut()
            {
                obj.insert("reasoning_effort".to_owned(), json!("none"));
            }
            Ok(client
                .post(&url)
                .header(AUTHORIZATION, format!("Bearer {}", req.api_key.trim()))
                .header(CONTENT_TYPE, "application/json")
                .json(&body))
        }
        TranslationEngineKind::OpenRouter => {
            let base = base_override.unwrap_or(OPENROUTER_API_BASE);
            let url = format!("{base}/api/v1/chat/completions");
            let body = build_openai_compat_body(req.model, user_payload, format_mode, max_tokens);
            Ok(client
                .post(&url)
                .header(AUTHORIZATION, format!("Bearer {}", req.api_key.trim()))
                .header("X-Title", "RtMaga")
                .header(CONTENT_TYPE, "application/json")
                .json(&body))
        }
        TranslationEngineKind::LocalSlm => build_local_slm_request(
            client,
            base_override,
            req,
            user_payload,
            format_mode,
            max_tokens,
        ),
        _ => Err(AiTranslateError::InvalidResponse(
            "non-cloud engine passed to cloud translator".to_owned(),
        )),
    }
}

fn is_response_format_400(status: u16, err_body: &str) -> bool {
    if status != 400 {
        return false;
    }
    let low = err_body.to_ascii_lowercase();
    low.contains("response_format") || low.contains("json_object")
}

async fn send_cloud_batch_once(
    client: &Client,
    req: &CloudTranslateRequest<'_>,
    user_payload: &str,
    format_mode: JsonFormatMode,
    max_tokens: u32,
    cancel: &CancellationToken,
) -> Result<(String, Option<u64>), AiTranslateError> {
    let builder = build_cloud_request(client, req, user_payload, format_mode, max_tokens)?;
    let fut = builder.timeout(Duration::from_secs(30)).send();
    let resp = tokio::select! {
        biased;
        () = cancel.cancelled() => return Err(AiTranslateError::Cancelled),
        r = fut => r.map_err(classify_reqwest_error)?,
    };
    let status = resp.status().as_u16();
    let retry_after = parse_retry_after_ms(&resp);
    if !resp.status().is_success() {
        let err_body = resp.text().await.unwrap_or_default();
        if format_mode == JsonFormatMode::Enforced
            && req.engine != TranslationEngineKind::Gemini
            && is_response_format_400(status, &err_body)
        {
            return Ok(("__RETRY_PROMPT_ONLY__".to_owned(), None));
        }
        if status == 402
            && req.engine == TranslationEngineKind::OpenRouter
            && let Some(affordable) = parse_affordable_max_tokens(&err_body)
            && affordable >= 384
        {
            let capped = affordable
                .saturating_sub(128)
                .clamp(384, max_tokens.saturating_sub(1).max(384));
            if capped < max_tokens {
                return Ok((format!("__RETRY_MAX_TOKENS__:{capped}"), None));
            }
        }
        let clean = extract_provider_error_message(&err_body);
        if status == 429 || status == 503 {
            return Ok((format!("__RETRYABLE__:{status}:{clean}"), retry_after));
        }
        return Err(map_http_status_error(status, &err_body));
    }

    let val: Value = resp
        .json()
        .await
        .map_err(|e| AiTranslateError::InvalidResponse(e.to_string()))?;
    let content = match req.engine {
        TranslationEngineKind::Gemini => val
            .pointer("/candidates/0/content/parts/0/text")
            .and_then(Value::as_str)
            .map(str::to_owned),
        TranslationEngineKind::Groq
        | TranslationEngineKind::OpenRouter
        | TranslationEngineKind::LocalSlm => val
            .pointer("/choices/0/message/content")
            .and_then(Value::as_str)
            .map(str::to_owned),
        _ => None,
    }
    .ok_or_else(|| AiTranslateError::InvalidResponse("missing assistant content".to_owned()))?;

    Ok((content, None))
}

pub async fn translate_with_cloud_api(
    client: &Client,
    req: &CloudTranslateRequest<'_>,
    cancel: &CancellationToken,
) -> Result<(TranslatedDialogueJson, bool), AiTranslateError> {
    translate_with_cloud_api_with_hint(client, req, None, cancel).await
}

pub async fn translate_with_cloud_api_with_hint(
    client: &Client,
    req: &CloudTranslateRequest<'_>,
    retry_hint: Option<&str>,
    cancel: &CancellationToken,
) -> Result<(TranslatedDialogueJson, bool), AiTranslateError> {
    if req.engine != TranslationEngineKind::LocalSlm && req.api_key.trim().is_empty() {
        return Err(AiTranslateError::InvalidApiKey(
            "api key is empty".to_owned(),
        ));
    }
    if req.items.is_empty() {
        return Ok((TranslatedDialogueJson { d: Vec::new() }, false));
    }
    let mut combined = Vec::with_capacity(req.items.len());
    let mut any_partial = false;
    let mut format_mode = JsonFormatMode::Enforced;

    for chunk in req.items.chunks(MAX_ITEMS_PER_TRANSLATION_BATCH) {
        let payload = build_compact_llm_payload_with_hint(
            &CompactPromptInput {
                src_lang: req.src_lang,
                dst_lang: req.dst_lang,
                style: req.style,
                keep_honorifics: req.keep_honorifics,
                glossary: req.glossary,
                prev_lines: req.prev_lines,
                items: chunk,
            },
            retry_hint,
        );
        let mut max_tokens = compute_cloud_max_tokens(chunk.len());
        let mut retried_cap = false;
        let mut attempt = 0_usize;
        let raw_content = loop {
            let (content, retry_ms) =
                send_cloud_batch_once(client, req, &payload, format_mode, max_tokens, cancel)
                    .await?;
            if content == "__RETRY_PROMPT_ONLY__" {
                format_mode = JsonFormatMode::PromptOnly;
                continue;
            }
            if let Some(cap_str) = content.strip_prefix("__RETRY_MAX_TOKENS__:")
                && !retried_cap
                && let Ok(capped) = cap_str.parse::<u32>()
            {
                retried_cap = true;
                max_tokens = capped;
                continue;
            }
            if let Some(rest) = content.strip_prefix("__RETRYABLE__:") {
                if attempt >= RETRY_BACKOFF_MS.len() {
                    let detail = rest
                        .split_once(':')
                        .map_or(rest, |(_, d)| d)
                        .trim()
                        .to_owned();
                    return Err(if rest.starts_with("429") {
                        AiTranslateError::RateLimited(detail)
                    } else {
                        AiTranslateError::Network(detail)
                    });
                }
                let wait = retry_ms.unwrap_or(RETRY_BACKOFF_MS[attempt]);
                attempt += 1;
                sleep_cancelable(wait, cancel).await?;
                continue;
            }
            break content;
        };
        let (parsed, partial) = parse_and_repair_translated_json(&raw_content, chunk)?;
        any_partial |= partial;
        combined.extend(parsed.d);
    }

    Ok((TranslatedDialogueJson { d: combined }, any_partial))
}

fn openrouter_family_rank(id: &str) -> u8 {
    let low = id.to_ascii_lowercase();
    let is_popular = low.starts_with("google/")
        || low.starts_with("qwen/")
        || low.starts_with("openai/")
        || low.starts_with("anthropic/")
        || low.starts_with("deepseek/")
        || low.starts_with("meta-llama/")
        || low.starts_with("mistralai/");
    u8::from(!is_popular)
}

fn is_chat_compatible_model_id(id: &str) -> bool {
    let low = id.trim().to_ascii_lowercase();
    if low.is_empty() || low.ends_with(":batch") || low.contains(":batch") {
        return false;
    }
    ![
        "whisper",
        "playai-tts",
        "-tts",
        "/tts",
        "orpheus",
        "embed",
        "rerank",
        "moderation",
        "llama-guard",
        "prompt-guard",
        "safeguard",
        "imagen",
        "dall-e",
    ]
    .iter()
    .any(|bad| low.contains(bad))
}

fn model_supports_text_output(m: &Value) -> bool {
    let Some(mods) = m
        .pointer("/architecture/output_modalities")
        .and_then(Value::as_array)
    else {
        return true;
    };
    mods.is_empty() || mods.iter().any(|x| x.as_str() == Some("text"))
}

fn parse_provider_models_value(
    engine: TranslationEngineKind,
    val: &Value,
) -> Vec<ProviderModelInfo> {
    let presets = recommended_presets(engine);
    let mut out = Vec::new();
    match engine {
        TranslationEngineKind::Gemini => {
            if let Some(arr) = val.get("models").and_then(Value::as_array) {
                for m in arr {
                    let supports_gen = m
                        .get("supportedGenerationMethods")
                        .and_then(Value::as_array)
                        .is_none_or(|methods| {
                            methods
                                .iter()
                                .any(|x| x.as_str() == Some("generateContent"))
                        });
                    if !supports_gen {
                        continue;
                    }
                    let Some(raw_name) = m.get("name").and_then(Value::as_str) else {
                        continue;
                    };
                    let id = raw_name
                        .strip_prefix("models/")
                        .unwrap_or(raw_name)
                        .to_owned();
                    let label = m
                        .get("displayName")
                        .and_then(Value::as_str)
                        .unwrap_or(id.as_str())
                        .to_owned();
                    let recommended = presets.iter().any(|p| p.id == id);
                    out.push(ProviderModelInfo {
                        id,
                        label,
                        recommended,
                    });
                }
            }
        }
        TranslationEngineKind::Groq | TranslationEngineKind::OpenRouter => {
            if let Some(arr) = val.get("data").and_then(Value::as_array) {
                for m in arr {
                    if engine == TranslationEngineKind::OpenRouter && !model_supports_text_output(m)
                    {
                        continue;
                    }
                    let Some(id) = m.get("id").and_then(Value::as_str) else {
                        continue;
                    };
                    if !is_chat_compatible_model_id(id) {
                        continue;
                    }
                    let label = m
                        .get("name")
                        .and_then(Value::as_str)
                        .unwrap_or(id)
                        .to_owned();
                    let recommended = presets.iter().any(|p| p.id == id);
                    out.push(ProviderModelInfo {
                        id: id.to_owned(),
                        label,
                        recommended,
                    });
                }
            }
        }
        _ => {}
    }

    out.sort_by(|a, b| {
        b.recommended
            .cmp(&a.recommended)
            .then_with(|| {
                if engine == TranslationEngineKind::OpenRouter {
                    openrouter_family_rank(&a.id).cmp(&openrouter_family_rank(&b.id))
                } else {
                    std::cmp::Ordering::Equal
                }
            })
            .then_with(|| a.id.cmp(&b.id))
    });
    out.truncate(250);
    out
}

async fn verify_openrouter_api_key(
    client: &Client,
    api_key: &str,
    cancel: &CancellationToken,
) -> Result<(), AiTranslateError> {
    let fut = client
        .get(format!("{OPENROUTER_API_BASE}/api/v1/auth/key"))
        .header(AUTHORIZATION, format!("Bearer {}", api_key.trim()))
        .header("X-Title", "RtMaga")
        .timeout(Duration::from_secs(10))
        .send();
    let resp = tokio::select! {
        biased;
        () = cancel.cancelled() => return Err(AiTranslateError::Cancelled),
        r = fut => r.map_err(classify_reqwest_error)?,
    };
    let status = resp.status().as_u16();
    if !resp.status().is_success() {
        let body = resp.text().await.unwrap_or_default();
        return Err(map_http_status_error(status, &body));
    }
    Ok(())
}

pub async fn fetch_provider_models(
    client: &Client,
    engine: TranslationEngineKind,
    api_key: &str,
    endpoint_override: Option<&str>,
    cancel: &CancellationToken,
) -> Result<Vec<ProviderModelInfo>, AiTranslateError> {
    if api_key.trim().is_empty() {
        return Err(AiTranslateError::InvalidApiKey(
            "api key is empty".to_owned(),
        ));
    }
    let base_override = endpoint_override
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(|s| s.trim_end_matches('/'));
    if engine == TranslationEngineKind::OpenRouter && base_override.is_none() {
        verify_openrouter_api_key(client, api_key, cancel).await?;
    }
    let builder = match engine {
        TranslationEngineKind::Gemini => {
            let base = base_override.unwrap_or(GEMINI_API_BASE);
            client
                .get(format!("{base}/models"))
                .header("x-goog-api-key", api_key.trim())
        }
        TranslationEngineKind::Groq => {
            let base = base_override.unwrap_or(GROQ_API_BASE);
            client
                .get(format!("{base}/openai/v1/models"))
                .header(AUTHORIZATION, format!("Bearer {}", api_key.trim()))
        }
        TranslationEngineKind::OpenRouter => {
            let base = base_override.unwrap_or(OPENROUTER_API_BASE);
            client
                .get(format!("{base}/api/v1/models"))
                .header(AUTHORIZATION, format!("Bearer {}", api_key.trim()))
                .header("X-Title", "RtMaga")
        }
        _ => return Ok(Vec::new()),
    };

    let fut = builder.timeout(Duration::from_secs(12)).send();
    let resp = tokio::select! {
        biased;
        () = cancel.cancelled() => return Err(AiTranslateError::Cancelled),
        r = fut => r.map_err(classify_reqwest_error)?,
    };
    let status = resp.status().as_u16();
    if !resp.status().is_success() {
        let body = resp.text().await.unwrap_or_default();
        return Err(map_http_status_error(status, &body));
    }
    let val: Value = resp
        .json()
        .await
        .map_err(|e| AiTranslateError::InvalidResponse(e.to_string()))?;

    Ok(parse_provider_models_value(engine, &val))
}
