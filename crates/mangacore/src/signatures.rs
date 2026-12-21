// Copyright (c) 2025-2026 RtMaga (DUXGVEB). Source-available, not Open Source.
// See LICENSE and COPYRIGHT.md in the repository root for permitted uses and restrictions.

use std::collections::HashMap;
use std::sync::LazyLock;

use regex::Regex;
use scraper::Selector;
use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::cms::CmsKind;
use crate::parse::filters::{FilterAxis, FilterAxisKind, FilterOptionItem};

pub const SIGNATURES_SCHEMA_VERSION: u32 = 1;

pub const MAX_SIGNATURES_BYTES: usize = 256 * 1024;

const EMBEDDED_SIGNATURES_JSON: &str = include_str!("../assets/signatures.v1.json");

static NEUTRAL_SIGNATURE_ID_RE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"^[a-z][a-z0-9_]*\.[a-z][a-z0-9_]*\.[a-z0-9_]+$")
        .expect("static neutral signature id regex is valid")
});

static EMBEDDED_BUNDLE: LazyLock<ValidatedSignatures> = LazyLock::new(|| {
    load_signatures_from_str(EMBEDDED_SIGNATURES_JSON)
        .expect("embedded signatures.v1.json must satisfy schema and R1 constraints")
});

#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub enum SignatureLoadError {
    PayloadTooLarge { actual: usize, limit: usize },
    InvalidJson(String),
    UnsupportedSchemaVersion(u32),
    EmptySignatures,
    InvalidSignatureId(String),
    ForbiddenAbsoluteUrl(String),
    InvalidCssSelector { id: String, selector: String },
}

impl std::fmt::Display for SignatureLoadError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::PayloadTooLarge { actual, limit } => {
                write!(
                    f,
                    "signatures payload {actual} bytes exceeds {limit} byte cap"
                )
            }
            Self::InvalidJson(msg) => write!(f, "invalid signatures JSON: {msg}"),
            Self::UnsupportedSchemaVersion(v) => {
                write!(f, "unsupported signatures schema_version {v}")
            }
            Self::EmptySignatures => write!(f, "signatures array must not be empty"),
            Self::InvalidSignatureId(id) => write!(f, "invalid or duplicate signature id `{id}`"),
            Self::ForbiddenAbsoluteUrl(id) => {
                write!(f, "signature `{id}` must not contain absolute http(s) URLs")
            }
            Self::InvalidCssSelector { id, selector } => {
                write!(f, "signature `{id}` has invalid CSS selector `{selector}`")
            }
        }
    }
}

impl std::error::Error for SignatureLoadError {}

#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct SignaturesFile {
    pub schema_version: u32,
    pub signatures: Vec<SignatureEntry>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "snake_case")]
#[non_exhaustive]
pub enum SignatureKind {
    Layout,
    Taxonomy,
    Filter,
    Keywords,
}

#[derive(Debug, Clone, Default, Deserialize, Serialize)]
#[serde(default)]
pub struct SignaturePatterns {
    pub dom: Vec<String>,
    pub url: Vec<String>,
    pub header: Vec<String>,
    pub script: Vec<String>,
}

#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct SignatureEntry {
    pub id: String,
    pub kind: SignatureKind,
    #[serde(default)]
    pub patterns: SignaturePatterns,
    #[serde(default)]
    pub extracts: Value,
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default)]
pub struct MultilingualKeywords {
    pub taxonomy_segments: Vec<String>,
    pub search_param_names: Vec<String>,
    pub genre_section_headings: Vec<String>,
    pub pagination_labels: Vec<String>,
}

#[derive(Debug)]
pub struct ValidatedSignatures {
    raw: SignaturesFile,
    by_id: HashMap<String, usize>,
    card_selectors: HashMap<String, Selector>,
    genre_selector: Selector,
    tag_selector: Selector,
    default_axes: HashMap<String, Vec<FilterAxis>>,
    keywords: MultilingualKeywords,
}

impl ValidatedSignatures {
    #[must_use]
    pub const fn schema_version(&self) -> u32 {
        self.raw.schema_version
    }

    #[must_use]
    pub fn entries(&self) -> &[SignatureEntry] {
        &self.raw.signatures
    }

    #[must_use]
    pub fn get(&self, id: &str) -> Option<&SignatureEntry> {
        self.by_id.get(id).and_then(|&i| self.raw.signatures.get(i))
    }

    #[must_use]
    pub fn card_selector_for_cms(&self, kind: CmsKind) -> Option<&Selector> {
        let id = kind.mechanism_id()?;
        self.card_selectors.get(id)
    }

    #[must_use]
    pub const fn genre_selector(&self) -> &Selector {
        &self.genre_selector
    }

    #[must_use]
    pub const fn tag_selector(&self) -> &Selector {
        &self.tag_selector
    }

    #[must_use]
    pub fn default_filter_axes(&self, id: &str) -> Vec<FilterAxis> {
        self.default_axes.get(id).cloned().unwrap_or_default()
    }

    #[must_use]
    pub const fn keywords(&self) -> &MultilingualKeywords {
        &self.keywords
    }
}

#[must_use]
pub fn embedded_signatures() -> &'static ValidatedSignatures {
    &EMBEDDED_BUNDLE
}

pub fn load_signatures_from_str(json: &str) -> Result<ValidatedSignatures, SignatureLoadError> {
    if json.len() > MAX_SIGNATURES_BYTES {
        return Err(SignatureLoadError::PayloadTooLarge {
            actual: json.len(),
            limit: MAX_SIGNATURES_BYTES,
        });
    }

    let parsed: SignaturesFile =
        serde_json::from_str(json).map_err(|e| SignatureLoadError::InvalidJson(e.to_string()))?;

    if parsed.schema_version != SIGNATURES_SCHEMA_VERSION {
        return Err(SignatureLoadError::UnsupportedSchemaVersion(
            parsed.schema_version,
        ));
    }
    if parsed.signatures.is_empty() {
        return Err(SignatureLoadError::EmptySignatures);
    }

    let mut by_id = HashMap::with_capacity(parsed.signatures.len());
    let mut card_selectors = HashMap::new();
    let mut genre_selector: Option<Selector> = None;
    let mut tag_selector: Option<Selector> = None;
    let mut default_axes = HashMap::new();
    let mut keywords = MultilingualKeywords::default();

    for (idx, entry) in parsed.signatures.iter().enumerate() {
        if !NEUTRAL_SIGNATURE_ID_RE.is_match(&entry.id) {
            return Err(SignatureLoadError::InvalidSignatureId(entry.id.clone()));
        }
        if by_id.insert(entry.id.clone(), idx).is_some() {
            return Err(SignatureLoadError::InvalidSignatureId(entry.id.clone()));
        }

        let serialized = serde_json::to_string(entry)
            .map_err(|e| SignatureLoadError::InvalidJson(e.to_string()))?;
        let lower = serialized.to_ascii_lowercase();
        if lower.contains("http://") || lower.contains("https://") {
            return Err(SignatureLoadError::ForbiddenAbsoluteUrl(entry.id.clone()));
        }

        match entry.kind {
            SignatureKind::Layout => {
                if let Some(sel_str) = entry.extracts.get("card_selector").and_then(Value::as_str) {
                    let sel = Selector::parse(sel_str).map_err(|_| {
                        SignatureLoadError::InvalidCssSelector {
                            id: entry.id.clone(),
                            selector: sel_str.to_owned(),
                        }
                    })?;
                    card_selectors.insert(entry.id.clone(), sel);
                }
            }
            SignatureKind::Taxonomy => {
                if let Some(sel_str) = entry.extracts.get("selector").and_then(Value::as_str) {
                    let sel = Selector::parse(sel_str).map_err(|_| {
                        SignatureLoadError::InvalidCssSelector {
                            id: entry.id.clone(),
                            selector: sel_str.to_owned(),
                        }
                    })?;
                    if entry.id == "taxonomy.genre_links.a" {
                        genre_selector = Some(sel);
                    } else if entry.id == "taxonomy.tag_links.a" {
                        tag_selector = Some(sel);
                    }
                }
            }
            SignatureKind::Filter => {
                if let Some(axes_val) = entry.extracts.get("axes") {
                    let parsed_axes = parse_filter_axes_value(axes_val)
                        .map_err(SignatureLoadError::InvalidJson)?;
                    default_axes.insert(entry.id.clone(), parsed_axes);
                }
            }
            SignatureKind::Keywords => {
                if entry.id == "keywords.multilingual.v1" {
                    keywords = serde_json::from_value(entry.extracts.clone())
                        .map_err(|e| SignatureLoadError::InvalidJson(e.to_string()))?;
                }
            }
        }
    }

    let genre_selector = genre_selector.ok_or_else(|| {
        SignatureLoadError::InvalidJson("missing required `taxonomy.genre_links.a`".to_owned())
    })?;
    let tag_selector = tag_selector.ok_or_else(|| {
        SignatureLoadError::InvalidJson("missing required `taxonomy.tag_links.a`".to_owned())
    })?;

    Ok(ValidatedSignatures {
        raw: parsed,
        by_id,
        card_selectors,
        genre_selector,
        tag_selector,
        default_axes,
        keywords,
    })
}

#[derive(Deserialize)]
struct RawFilterAxis {
    key: String,
    label: String,
    kind: FilterAxisKind,
    options: Vec<FilterOptionItem>,
}

fn parse_filter_axes_value(val: &Value) -> Result<Vec<FilterAxis>, String> {
    let raw: Vec<RawFilterAxis> = serde_json::from_value(val.clone()).map_err(|e| e.to_string())?;
    Ok(raw
        .into_iter()
        .map(|a| FilterAxis {
            key: a.key,
            label: a.label,
            kind: a.kind,
            options: a.options,
        })
        .collect())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn embedded_signatures_bundle_loads_and_validates() {
        let sigs = embedded_signatures();
        assert_eq!(sigs.schema_version(), SIGNATURES_SCHEMA_VERSION);
        assert!(sigs.card_selector_for_cms(CmsKind::Madara).is_some());
        assert!(sigs.card_selector_for_cms(CmsKind::MangaThemesia).is_some());
        assert!(sigs.card_selector_for_cms(CmsKind::WpComics).is_some());
        assert!(sigs.card_selector_for_cms(CmsKind::FlatGallery).is_some());
        assert!(sigs.default_filter_axes("filter.default_axes.a").len() >= 2);
        assert!(sigs.keywords().taxonomy_segments.len() >= 10);
    }

    #[test]
    fn rejects_non_neutral_id_and_absolute_url() {
        let bad_id = r#"{"schema_version":1,"signatures":[{"id":"BadId","kind":"layout","patterns":{},"extracts":{}}]}"#;
        assert!(matches!(
            load_signatures_from_str(bad_id),
            Err(SignatureLoadError::InvalidSignatureId(_))
        ));

        let abs_url = r#"{"schema_version":1,"signatures":[{"id":"layout.card_grid.x","kind":"layout","patterns":{"url":["https://example.invalid/x"]},"extracts":{}}]}"#;
        assert!(matches!(
            load_signatures_from_str(abs_url),
            Err(SignatureLoadError::ForbiddenAbsoluteUrl(_))
        ));
    }
}
