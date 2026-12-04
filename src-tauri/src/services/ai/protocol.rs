//! XML-tag translation protocol, resilient parser with truncated-stream recovery, character
//! extraction, anti-hallucination guards, glossary substitution, and synopsis cleanup.

use std::collections::HashMap;
use std::fmt::Write as _;
use std::sync::LazyLock;

use regex::Regex;

use crate::services::ai::clustering::ClusteredBubble;
use crate::services::ai::{BubbleRole, NewCharacterCandidate};

static BUBBLE_TAG_RE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r#"(?s)<b\s+id="(\d+)"(?:\s+role="[^"]*")?[^>]*>(.*?)</b>"#)
        .expect("bubble tag regex is valid")
});

static UNCLOSED_BUBBLE_RE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r#"(?s)<b\s+id="(\d+)"(?:\s+role="[^"]*")?[^>]*>([^<]+)$"#)
        .expect("unclosed bubble tag regex is valid")
});

static CHAR_TAG_RE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(
        r#"<char\s+char_id="([^"]*)"\s+raw="([^"]*)"\s+translated="([^"]*)"\s+pronouns="([^"]*)"\s+note="([^"]*)"\s*/?>"#,
    )
    .expect("char tag regex is valid")
});

static HTML_TAG_RE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"<[^>]+>").expect("html tag regex is valid"));

/// Glossary term used for prompt injection and deterministic post-translation substitution.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct GlossaryTerm {
    /// Original source-language name or term.
    pub raw_name: String,
    /// Target-language translation.
    pub translated_name: String,
    /// Preferred pronouns (e.g. `he/him`, `she/her`).
    pub pronouns: String,
    /// Optional context note.
    pub note: String,
}

/// Result of parsing an LLM XML-tag translation response.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct ParsedXmlTranslation {
    /// Map of bubble `id` -> translated text (with per-id OCR fallback applied).
    pub translations: HashMap<u32, String>,
    /// Newly discovered character glossary candidates.
    pub new_characters: Vec<NewCharacterCandidate>,
    /// Count of expected bubbles that received a direct XML translation from the model.
    pub translated_count: usize,
    /// Count of expected bubbles that fell back to raw OCR `source_text`.
    pub fallback_count: usize,
}

/// Anti-hallucination check outcome.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub(crate) enum HallucinationVerdict {
    /// Output length and repetition are within normal bounds.
    Ok,
    /// Output is abnormally long relative to the source text.
    RatioAnomaly,
    /// Output contains a consecutive n-gram repetition loop.
    RepetitionLoop,
}

/// Builds the system prompt for local LLM XML-tag translation.
pub(crate) fn build_translation_system_prompt(
    target_lang: &str,
    main_context: &str,
    glossary: &[GlossaryTerm],
) -> String {
    let mut prompt = format!(
        "You are a professional manga translator. Translate every <b id=\"N\" role=\"...\">...</b> \
         tag into {target_lang}. Preserve the exact <b id=\"N\">...</b> tags and return ONLY \
         translated <b> tags plus optional <char char_id=\"...\" raw=\"...\" translated=\"...\" \
         pronouns=\"...\" note=\"...\"/> tags for newly introduced named characters."
    );

    let ctx = main_context.trim();
    if !ctx.is_empty() {
        let _ = write!(prompt, "\n\nSeries context:\n{ctx}");
    }

    if !glossary.is_empty() {
        prompt.push_str("\n\nGlossary (use these exact translations):");
        for term in glossary {
            if !term.raw_name.trim().is_empty() && !term.translated_name.trim().is_empty() {
                let _ = write!(
                    prompt,
                    "\n- {} => {} ({})",
                    term.raw_name.trim(),
                    term.translated_name.trim(),
                    term.pronouns.trim()
                );
            }
        }
    }

    prompt
}

/// Serializes clustered bubbles into the XML-tag user payload.
pub(crate) fn build_translation_user_payload(bubbles: &[ClusteredBubble]) -> String {
    let mut out = String::new();
    for bubble in bubbles {
        let role_str = match bubble.role {
            BubbleRole::Dialogue => "dialogue",
            BubbleRole::Thought => "thought",
            BubbleRole::Narration => "narration",
            BubbleRole::Sfx => "sfx",
        };
        let _ = writeln!(
            out,
            "<b id=\"{}\" role=\"{}\">{}</b>",
            bubble.id,
            role_str,
            bubble.source_text.trim()
        );
    }
    out
}

/// Parses XML-tag translation output with truncated-stream recovery and per-id OCR fallback.
pub(crate) fn parse_xml_translation_output(
    raw: &str,
    expected_bubbles: &[ClusteredBubble],
) -> ParsedXmlTranslation {
    let mut translations = HashMap::with_capacity(expected_bubbles.len());
    let mut last_match_end = 0_usize;

    for cap in BUBBLE_TAG_RE.captures_iter(raw) {
        if let (Some(full), Some(id_m), Some(body_m)) = (cap.get(0), cap.get(1), cap.get(2)) {
            last_match_end = last_match_end.max(full.end());
            if let Ok(id) = id_m.as_str().parse::<u32>() {
                let text = body_m.as_str().trim();
                if !text.is_empty() {
                    translations.insert(id, text.to_owned());
                }
            }
        }
    }

    // Truncated-stream recovery: recover an unclosed trailing <b id="N">... if present.
    if last_match_end < raw.len()
        && let Some(cap) = UNCLOSED_BUBBLE_RE.captures(&raw[last_match_end..])
        && let (Some(id_m), Some(body_m)) = (cap.get(1), cap.get(2))
        && let Ok(id) = id_m.as_str().parse::<u32>()
    {
        let text = body_m.as_str().trim();
        if !text.is_empty() {
            translations.entry(id).or_insert_with(|| text.to_owned());
        }
    }

    // Per-id OCR fallback for any missing or empty bubble, tracking real translation coverage
    // so callers can distinguish genuine translations from untranslated raw-OCR fallback.
    let mut translated_count = 0_usize;
    let mut fallback_count = 0_usize;
    for bubble in expected_bubbles {
        if let std::collections::hash_map::Entry::Vacant(entry) = translations.entry(bubble.id) {
            fallback_count += 1;
            entry.insert(bubble.source_text.clone());
        } else {
            translated_count += 1;
        }
    }

    let mut new_characters = Vec::new();
    for cap in CHAR_TAG_RE.captures_iter(raw) {
        let char_id = cap.get(1).map_or("", |m| m.as_str()).trim().to_owned();
        let raw_name = cap.get(2).map_or("", |m| m.as_str()).trim().to_owned();
        let translated_name = cap.get(3).map_or("", |m| m.as_str()).trim().to_owned();
        let pronouns = cap.get(4).map_or("", |m| m.as_str()).trim().to_owned();
        let note = cap.get(5).map_or("", |m| m.as_str()).trim().to_owned();
        if !raw_name.is_empty() && !translated_name.is_empty() {
            new_characters.push(NewCharacterCandidate {
                char_id,
                raw_name,
                translated_name,
                pronouns,
                note,
            });
        }
    }

    ParsedXmlTranslation {
        translations,
        new_characters,
        translated_count,
        fallback_count,
    }
}

/// Checks translated output for length-ratio anomalies or consecutive n-gram repetition loops.
pub(crate) fn check_hallucination(source: &str, output: &str) -> HallucinationVerdict {
    let src_len = source.chars().count();
    let out_len = output.chars().count();
    if src_len > 0 && out_len > src_len.saturating_mul(6).max(60) {
        return HallucinationVerdict::RatioAnomaly;
    }

    let words: Vec<&str> = output.split_whitespace().collect();
    if words.len() >= 4 {
        let mut run = 1_usize;
        for pair in words.windows(2) {
            if pair[0].eq_ignore_ascii_case(pair[1]) {
                run += 1;
                if run >= 4 {
                    return HallucinationVerdict::RepetitionLoop;
                }
            } else {
                run = 1;
            }
        }
    }

    if words.len() >= 9 {
        for n in 2..=3 {
            let mut consecutive = 1_usize;
            let mut idx = 0_usize;
            while idx + 2 * n <= words.len() {
                if words[idx..idx + n] == words[idx + n..idx + 2 * n] {
                    consecutive += 1;
                    if consecutive >= 3 {
                        return HallucinationVerdict::RepetitionLoop;
                    }
                    idx += n;
                } else {
                    consecutive = 1;
                    idx += 1;
                }
            }
        }
    }

    HallucinationVerdict::Ok
}

/// Deterministically substitutes approved glossary terms in translated text.
pub(crate) fn apply_glossary_substitution(text: &str, glossary: &[GlossaryTerm]) -> String {
    let mut result = text.to_owned();
    for term in glossary {
        let raw = term.raw_name.trim();
        let translated = term.translated_name.trim();
        if !raw.is_empty() && !translated.is_empty() && raw != translated {
            result = result.replace(raw, translated);
        }
    }
    result
}

/// Strips HTML tags and common aggregator boilerplate from a raw series synopsis.
pub(crate) fn strip_synopsis_boilerplate(raw_desc: &str) -> String {
    let no_html = HTML_TAG_RE.replace_all(raw_desc, " ");
    let mut kept = Vec::new();
    for line in no_html.lines() {
        let trimmed = line.trim();
        if trimmed.is_empty() {
            continue;
        }
        let lower = trimmed.to_ascii_lowercase();
        if lower.starts_with("read ") && lower.contains(" online") {
            continue;
        }
        if lower.starts_with("source:") || lower.starts_with("alternative:") {
            continue;
        }
        kept.push(trimmed);
    }
    kept.join(" ")
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::services::ai::clustering::bbox_u16_to_normalized_rect;

    fn sample_bubble(id: u32, text: &str) -> ClusteredBubble {
        let bbox = [100, 100, 300, 200];
        ClusteredBubble {
            id,
            bbox,
            rect: bbox_u16_to_normalized_rect(bbox),
            source_text: text.to_owned(),
            role: BubbleRole::Dialogue,
            confidence: 0.9,
        }
    }

    #[test]
    fn parses_xml_with_truncated_recovery_and_ocr_fallback() {
        let bubbles = vec![
            sample_bubble(1, "おはよう"),
            sample_bubble(2, "アキラ"),
            sample_bubble(3, "またね"),
        ];
        let raw = r#"<b id="1" role="dialogue">Good morning</b><char char_id="akira" raw="アキラ" translated="Akira" pronouns="he/him" note="MC"/><b id="2">Akira"#;
        let parsed = parse_xml_translation_output(raw, &bubbles);
        assert_eq!(
            parsed.translations.get(&1).map(String::as_str),
            Some("Good morning"),
            "closed tag parsed"
        );
        assert_eq!(
            parsed.translations.get(&2).map(String::as_str),
            Some("Akira"),
            "truncated trailing tag recovered"
        );
        assert_eq!(
            parsed.translations.get(&3).map(String::as_str),
            Some("またね"),
            "missing id falls back to OCR source_text"
        );
        assert_eq!(parsed.translated_count, 2, "two bubbles translated");
        assert_eq!(parsed.fallback_count, 1, "one bubble fell back to raw OCR");
        assert_eq!(parsed.new_characters.len(), 1, "one character extracted");
        assert_eq!(
            parsed.new_characters[0].translated_name, "Akira",
            "character name matches"
        );

        let empty_raw = "Sorry, I cannot translate this.";
        let fallback_only = parse_xml_translation_output(empty_raw, &bubbles);
        assert_eq!(fallback_only.translated_count, 0, "no bubbles translated");
        assert_eq!(
            fallback_only.fallback_count,
            bubbles.len(),
            "all bubbles recorded as raw-OCR fallback"
        );
    }

    #[test]
    fn detects_hallucination_ratio_and_repetition() {
        assert_eq!(
            check_hallucination("Hi", "Hello there"),
            HallucinationVerdict::Ok,
            "normal translation passes"
        );
        assert_eq!(
            check_hallucination("Hi", &"a".repeat(100)),
            HallucinationVerdict::RatioAnomaly,
            "excessive output length flagged"
        );
        assert_eq!(
            check_hallucination("test", "no no no no"),
            HallucinationVerdict::RepetitionLoop,
            "4x repeated word flagged"
        );
    }

    #[test]
    fn applies_glossary_and_strips_boilerplate() {
        let glossary = vec![GlossaryTerm {
            raw_name: "アキラ".to_owned(),
            translated_name: "Akira".to_owned(),
            pronouns: "he/him".to_owned(),
            note: String::new(),
        }];
        assert_eq!(
            apply_glossary_substitution("Hello アキラ!", &glossary),
            "Hello Akira!",
            "glossary term substituted"
        );
        let cleaned = strip_synopsis_boilerplate(
            "<p>Read Manga Online</p>\nA young hero rises.\nSource: Example",
        );
        assert_eq!(cleaned, "A young hero rises.", "boilerplate stripped");
    }
}
