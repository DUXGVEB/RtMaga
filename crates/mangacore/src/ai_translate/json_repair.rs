use std::collections::HashMap;

use serde_json::Value;

use crate::ai_translate::{
    AiTranslateError, DialogueItem, TranslatedDialogueJson, TranslatedDialogueLine,
};

fn strip_thinking_blocks(raw: &str) -> String {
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
    out
}

fn strip_code_fences(raw: &str) -> String {
    let trimmed = raw.trim();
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

fn isolate_json_slice(raw: &str) -> String {
    let without_think = strip_thinking_blocks(raw);
    let cleaned = strip_code_fences(&without_think);
    let start = cleaned.find(['{', '[']);
    let Some(s_idx) = start else {
        return cleaned;
    };
    let tail = &cleaned[s_idx..];
    let end = tail.rfind(['}', ']']);
    match end {
        Some(e_idx) => tail[..=e_idx].to_owned(),
        None => tail.to_owned(),
    }
}

fn remove_trailing_commas(input: &str) -> String {
    let chars: Vec<char> = input.chars().collect();
    let mut out = String::with_capacity(input.len());
    let mut in_str = false;
    let mut escaped = false;
    for (idx, &ch) in chars.iter().enumerate() {
        if in_str {
            out.push(ch);
            if escaped {
                escaped = false;
            } else if ch == '\\' {
                escaped = true;
            } else if ch == '"' {
                in_str = false;
            }
            continue;
        }
        if ch == '"' {
            in_str = true;
            out.push(ch);
            continue;
        }
        if ch == ',' {
            let next_non_ws = chars[(idx + 1)..]
                .iter()
                .copied()
                .find(|c| !c.is_whitespace());
            if matches!(next_non_ws, Some('}' | ']')) {
                continue;
            }
        }
        out.push(ch);
    }
    out
}

fn close_truncated_json(input: &str) -> String {
    let mut out = input.trim_end().to_owned();
    let mut stack: Vec<char> = Vec::new();
    let mut in_str = false;
    let mut escaped = false;
    for ch in out.chars() {
        if in_str {
            if escaped {
                escaped = false;
            } else if ch == '\\' {
                escaped = true;
            } else if ch == '"' {
                in_str = false;
            }
            continue;
        }
        match ch {
            '"' => in_str = true,
            '{' => stack.push('}'),
            '[' => stack.push(']'),
            '}' | ']' if stack.last().copied() == Some(ch) => {
                stack.pop();
            }
            _ => {}
        }
    }
    if in_str {
        out.push('"');
    }
    while let Some(closing) = stack.pop() {
        out.push(closing);
    }
    out
}

fn extract_entries_from_value(val: &Value) -> Option<Vec<(u16, String)>> {
    let arr = val
        .get("d")
        .and_then(Value::as_array)
        .or_else(|| val.get("items").and_then(Value::as_array))
        .or_else(|| val.as_array())?;
    let mut out = Vec::with_capacity(arr.len());
    for entry in arr {
        let id_u64 = entry.get("id").and_then(Value::as_u64).or_else(|| {
            entry
                .get("id")
                .and_then(Value::as_str)
                .and_then(|s| s.trim().parse::<u64>().ok())
        });
        let text = entry
            .get("t")
            .and_then(Value::as_str)
            .or_else(|| entry.get("text").and_then(Value::as_str))
            .or_else(|| entry.get("translated").and_then(Value::as_str));
        if let (Some(id_raw), Some(t)) = (id_u64, text)
            && let Ok(id) = u16::try_from(id_raw)
        {
            out.push((id, t.trim().to_owned()));
        }
    }
    Some(out)
}

pub fn parse_and_repair_translated_json(
    raw_output: &str,
    expected_items: &[DialogueItem],
) -> Result<(TranslatedDialogueJson, bool), AiTranslateError> {
    if expected_items.is_empty() {
        return Ok((TranslatedDialogueJson { d: Vec::new() }, false));
    }
    let slice = isolate_json_slice(raw_output);
    let cleaned = remove_trailing_commas(&slice);
    let parsed_value = serde_json::from_str::<Value>(&cleaned).or_else(|_| {
        let repaired = remove_trailing_commas(&close_truncated_json(&cleaned));
        serde_json::from_str::<Value>(&repaired)
    });
    let val = parsed_value.map_err(|e| AiTranslateError::InvalidResponse(e.to_string()))?;
    let entries = extract_entries_from_value(&val)
        .ok_or_else(|| AiTranslateError::InvalidResponse("missing dialogue array".to_owned()))?;
    if entries.is_empty() {
        return Err(AiTranslateError::InvalidResponse(
            "empty dialogue response".to_owned(),
        ));
    }

    let by_id: HashMap<u16, String> = entries.into_iter().collect();
    let mut partial = false;
    let mut lines = Vec::with_capacity(expected_items.len());
    for item in expected_items {
        if let Some(t) = by_id.get(&item.id).filter(|s| !s.is_empty()) {
            lines.push(TranslatedDialogueLine {
                id: item.id,
                t: t.clone(),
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
