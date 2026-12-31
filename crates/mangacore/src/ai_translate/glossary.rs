use std::collections::{BTreeMap, BTreeSet, HashSet};

use serde::{Deserialize, Serialize};

use crate::ai_translate::hepburn::reading_to_hepburn;
use crate::ai_translate::ner::{DetectedEntity, EntityType};
use crate::ai_translate::{
    DialogueExtractJson, DialogueItem, GlossaryTerm, TranslatedDialogueJson, TranslatedDialogueLine,
};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GlossaryEntry {
    pub series_id: String,
    pub source: String,
    #[serde(default)]
    pub aliases: Vec<String>,
    #[serde(default)]
    pub reading: Option<String>,
    #[serde(default)]
    pub target: Option<String>,
    #[serde(rename = "type", default)]
    pub entity_type: EntityType,
    #[serde(default)]
    pub locked: bool,
    #[serde(default)]
    pub user_edited: bool,
}

impl GlossaryEntry {
    pub fn is_pending_target(&self) -> bool {
        self.target
            .as_deref()
            .map(str::trim)
            .is_none_or(str::is_empty)
    }

    pub fn resolved_target(&self) -> Option<&str> {
        self.target
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PageGlossaryEntry {
    pub matched_surface: String,
    pub source: String,
    pub target: String,
    #[serde(rename = "type")]
    pub entity_type: EntityType,
    pub bubble_ids: Vec<u16>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GlossaryMissingWarning {
    pub bubble_id: u16,
    pub source: String,
    pub expected_target: String,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TranslationVerifyReport {
    pub missing: Vec<GlossaryMissingWarning>,
    pub missing_bubble_ids: Vec<u16>,
}

impl TranslationVerifyReport {
    pub fn is_ok(&self) -> bool {
        self.missing.is_empty()
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct GlossaryUpdateOutcome {
    pub entries: Vec<GlossaryEntry>,
    pub added: Vec<GlossaryEntry>,
}

fn canonical_entity_key(raw: &str) -> String {
    raw.chars()
        .filter(|&c| c != '\n' && c != '\r')
        .collect::<String>()
        .trim()
        .to_owned()
}

pub fn normalize_entry_reading_and_target(
    reading: Option<String>,
    target: Option<String>,
) -> (Option<String>, Option<String>) {
    let clean_reading = reading
        .map(|r| r.trim().to_owned())
        .filter(|r| !r.is_empty());
    let clean_target = target
        .map(|t| t.trim().to_owned())
        .filter(|t| !t.is_empty());
    let resolved_target =
        clean_target.or_else(|| clean_reading.as_deref().and_then(reading_to_hepburn));
    (clean_reading, resolved_target)
}

pub fn update_glossary(
    series_id: &str,
    existing: &[GlossaryEntry],
    deleted_sources: &[String],
    detected: &[DetectedEntity],
) -> GlossaryUpdateOutcome {
    let deleted_set: HashSet<String> = deleted_sources
        .iter()
        .map(|s| canonical_entity_key(s))
        .filter(|s| !s.is_empty())
        .collect();

    let mut entries = existing.to_vec();
    let mut known_surfaces: HashSet<String> = HashSet::new();
    for entry in &entries {
        let key = canonical_entity_key(&entry.source);
        if !key.is_empty() {
            known_surfaces.insert(key);
        }
        for alias in &entry.aliases {
            let a_key = canonical_entity_key(alias);
            if !a_key.is_empty() {
                known_surfaces.insert(a_key);
            }
        }
    }

    let mut added = Vec::new();
    for ent in detected {
        let source = canonical_entity_key(&ent.source);
        if source.is_empty() || deleted_set.contains(&source) || known_surfaces.contains(&source) {
            continue;
        }
        let new_entry = GlossaryEntry {
            series_id: series_id.to_owned(),
            source: source.clone(),
            aliases: Vec::new(),
            reading: None,
            target: None,
            entity_type: ent.entity_type,
            locked: false,
            user_edited: false,
        };
        known_surfaces.insert(source);
        added.push(new_entry.clone());
        entries.push(new_entry);
    }

    GlossaryUpdateOutcome { entries, added }
}

#[derive(Debug, Clone)]
pub struct UserGlossaryEdit<'a> {
    pub series_id: &'a str,
    pub source: &'a str,
    pub aliases: Vec<String>,
    pub reading: Option<String>,
    pub target: Option<String>,
    pub entity_type: EntityType,
    pub lock_state: GlossaryLockState,
}

pub fn apply_user_glossary_edit(
    existing: Option<&GlossaryEntry>,
    edit: UserGlossaryEdit<'_>,
) -> Option<GlossaryEntry> {
    let clean_source = canonical_entity_key(edit.source);
    if clean_source.is_empty() {
        return None;
    }
    let mut clean_aliases = Vec::new();
    let mut seen_aliases: HashSet<String> = HashSet::new();
    seen_aliases.insert(clean_source.clone());
    for raw_alias in edit.aliases {
        let clean = canonical_entity_key(&raw_alias);
        if !clean.is_empty() && seen_aliases.insert(clean.clone()) {
            clean_aliases.push(clean);
        }
    }
    let (clean_reading, resolved_target) =
        normalize_entry_reading_and_target(edit.reading, edit.target);
    let locked = match edit.lock_state {
        GlossaryLockState::Locked => true,
        GlossaryLockState::Unlocked => false,
        GlossaryLockState::Preserve => existing.is_some_and(|e| e.locked),
    };
    Some(GlossaryEntry {
        series_id: edit.series_id.to_owned(),
        source: clean_source,
        aliases: clean_aliases,
        reading: clean_reading,
        target: resolved_target,
        entity_type: edit.entity_type,
        locked,
        user_edited: true,
    })
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub enum GlossaryLockState {
    Locked,
    Unlocked,
    Preserve,
}

fn find_non_overlapping_surface_matches(
    text: &str,
    candidates: &[(&str, usize)],
) -> Vec<(usize, String)> {
    let compact: String = text.chars().filter(|&c| c != '\n' && c != '\r').collect();
    let mut taken: Vec<(usize, usize)> = Vec::new();
    let mut matched = Vec::new();

    for &(surface, entry_idx) in candidates {
        let mut cursor = 0_usize;
        while let Some(rel) = compact[cursor..].find(surface) {
            let start = cursor + rel;
            let end = start + surface.len();
            let overlaps = taken.iter().any(|&(ts, te)| start < te && end > ts);
            if !overlaps {
                taken.push((start, end));
                matched.push((entry_idx, surface.to_owned()));
            }
            cursor = end;
        }
    }
    matched
}

pub fn select_page_glossary(
    page: &DialogueExtractJson,
    glossary: &[GlossaryEntry],
) -> Vec<PageGlossaryEntry> {
    let mut candidates: Vec<(String, usize)> = Vec::new();
    for (idx, entry) in glossary.iter().enumerate() {
        if entry.resolved_target().is_none() {
            continue;
        }
        let src = canonical_entity_key(&entry.source);
        if !src.is_empty() {
            candidates.push((src, idx));
        }
        for alias in &entry.aliases {
            let clean = canonical_entity_key(alias);
            if !clean.is_empty() {
                candidates.push((clean, idx));
            }
        }
    }
    candidates.sort_by(|a, b| {
        b.0.chars()
            .count()
            .cmp(&a.0.chars().count())
            .then_with(|| b.0.len().cmp(&a.0.len()))
            .then_with(|| a.0.cmp(&b.0))
    });
    candidates.dedup_by(|a, b| a.0 == b.0);
    let cand_refs: Vec<(&str, usize)> = candidates.iter().map(|(s, i)| (s.as_str(), *i)).collect();

    let mut per_surface: BTreeMap<(usize, String), BTreeSet<u16>> = BTreeMap::new();
    for item in &page.items {
        for (entry_idx, surface) in find_non_overlapping_surface_matches(&item.raw, &cand_refs) {
            per_surface
                .entry((entry_idx, surface))
                .or_default()
                .insert(item.id);
        }
    }

    let mut selected: Vec<PageGlossaryEntry> = per_surface
        .into_iter()
        .filter_map(|((entry_idx, surface), bubble_ids)| {
            let entry = glossary.get(entry_idx)?;
            let target = entry.resolved_target()?.to_owned();
            Some(PageGlossaryEntry {
                matched_surface: surface,
                source: entry.source.clone(),
                target,
                entity_type: entry.entity_type,
                bubble_ids: bubble_ids.into_iter().collect(),
            })
        })
        .collect();

    selected.sort_by(|a, b| {
        b.matched_surface
            .chars()
            .count()
            .cmp(&a.matched_surface.chars().count())
            .then_with(|| a.matched_surface.cmp(&b.matched_surface))
    });
    selected
}

pub fn page_glossary_to_terms(page_glossary: &[PageGlossaryEntry]) -> Vec<GlossaryTerm> {
    page_glossary
        .iter()
        .map(|entry| GlossaryTerm {
            term_src: entry.matched_surface.clone(),
            term_dst: entry.target.clone(),
        })
        .collect()
}

pub fn apply_page_glossary_placeholders(
    items: &[DialogueItem],
    page_glossary: &[PageGlossaryEntry],
) -> (Vec<TranslatedDialogueLine>, Vec<(String, String)>) {
    let mut sorted: Vec<&PageGlossaryEntry> = page_glossary
        .iter()
        .filter(|g| !g.matched_surface.trim().is_empty() && !g.target.trim().is_empty())
        .collect();
    sorted.sort_by_key(|g| std::cmp::Reverse(g.matched_surface.chars().count()));

    let mut replacements: Vec<(String, String)> = Vec::new();
    let mut prepared = Vec::with_capacity(items.len());

    for item in items {
        let mut text = item.raw.clone();
        let compact: String = item
            .raw
            .chars()
            .filter(|&c| c != '\n' && c != '\r')
            .collect();
        let had_newlines = compact != item.raw;
        for entry in &sorted {
            let matched_raw = text.contains(entry.matched_surface.as_str());
            let matched_compact =
                !matched_raw && had_newlines && compact.contains(entry.matched_surface.as_str());
            if matched_raw || matched_compact {
                let token = if let Some((existing, _)) =
                    replacements.iter().find(|(_, dst)| dst == &entry.target)
                {
                    existing.clone()
                } else {
                    let next = format!("RTG{}X", replacements.len());
                    replacements.push((next.clone(), entry.target.clone()));
                    next
                };
                if matched_raw {
                    text = text.replace(entry.matched_surface.as_str(), &token);
                } else {
                    text = replace_across_newlines(&text, &entry.matched_surface, &token);
                }
            }
        }
        prepared.push(TranslatedDialogueLine {
            id: item.id,
            t: text,
        });
    }
    (prepared, replacements)
}

fn replace_across_newlines(raw: &str, needle: &str, replacement: &str) -> String {
    let needle_chars: Vec<char> = needle.chars().collect();
    if needle_chars.is_empty() {
        return raw.to_owned();
    }
    let raw_chars: Vec<char> = raw.chars().collect();
    let mut out = String::with_capacity(raw.len());
    let mut i = 0_usize;
    while i < raw_chars.len() {
        let mut r_idx = i;
        let mut n_idx = 0_usize;
        while r_idx < raw_chars.len() && n_idx < needle_chars.len() {
            if matches!(raw_chars[r_idx], '\n' | '\r') && n_idx > 0 {
                r_idx += 1;
                continue;
            }
            if raw_chars[r_idx] == needle_chars[n_idx] {
                r_idx += 1;
                n_idx += 1;
            } else {
                break;
            }
        }
        if n_idx == needle_chars.len() {
            out.push_str(replacement);
            i = r_idx;
        } else {
            out.push(raw_chars[i]);
            i += 1;
        }
    }
    out
}

pub fn restore_page_glossary_placeholders(text: &str, replacements: &[(String, String)]) -> String {
    let mut out = text.to_owned();
    for (idx, (token, target)) in replacements.iter().enumerate() {
        if out.contains(token.as_str()) {
            out = out.replace(token.as_str(), target.as_str());
        } else {
            let lower_tok = token.to_ascii_lowercase();
            let spaced_upper = format!("RTG {idx} X");
            let spaced_mid = format!("RTG {idx}X");
            for variant in [lower_tok, spaced_upper, spaced_mid] {
                if out.contains(variant.as_str()) {
                    out = out.replace(variant.as_str(), target.as_str());
                }
            }
        }
    }
    out
}

fn contains_target_term(translated: &str, expected_target: &str) -> bool {
    let target_trim = expected_target.trim();
    if target_trim.is_empty() {
        return true;
    }
    if translated.contains(target_trim) {
        return true;
    }
    translated
        .to_lowercase()
        .contains(&target_trim.to_lowercase())
}

pub fn verify_translation(
    translated: &TranslatedDialogueJson,
    page_glossary: &[PageGlossaryEntry],
) -> TranslationVerifyReport {
    let by_id: BTreeMap<u16, &str> = translated
        .d
        .iter()
        .map(|line| (line.id, line.t.as_str()))
        .collect();

    let mut missing = Vec::new();
    let mut missing_bubbles: BTreeSet<u16> = BTreeSet::new();
    let mut dedup: BTreeSet<(u16, String)> = BTreeSet::new();

    for entry in page_glossary {
        for &bubble_id in &entry.bubble_ids {
            let text = by_id.get(&bubble_id).copied().unwrap_or("");
            if !contains_target_term(text, &entry.target)
                && dedup.insert((bubble_id, entry.target.clone()))
            {
                missing_bubbles.insert(bubble_id);
                missing.push(GlossaryMissingWarning {
                    bubble_id,
                    source: entry.matched_surface.clone(),
                    expected_target: entry.target.clone(),
                });
            }
        }
    }

    TranslationVerifyReport {
        missing,
        missing_bubble_ids: missing_bubbles.into_iter().collect(),
    }
}

pub fn build_missing_glossary_retry_hint(report: &TranslationVerifyReport) -> Option<String> {
    if report.missing.is_empty() {
        return None;
    }
    let mut seen: BTreeSet<String> = BTreeSet::new();
    let mut pairs = Vec::new();
    for item in &report.missing {
        let pair = format!("{}={}", item.source, item.expected_target);
        if seen.insert(pair.clone()) {
            pairs.push(pair);
        }
    }
    Some(format!(
        "Mandatory names (must appear verbatim): {}",
        pairs.join(", ")
    ))
}
