// Copyright (c) 2025-2026 RtMaga (DUXGVEB). Source-available, not Open Source.
// See LICENSE and COPYRIGHT.md in the repository root for permitted uses and restrictions.

//! Embedded, schema-validated structural signature pack (`signatures.v1.json`, A12).
//!
//! Contains strictly mechanism-neutral CSS/DOM/URL/keyword patterns packaged locally inside the
//! compiled binary (zero remote loading, zero website names, domains, or absolute URLs).

use std::collections::HashMap;
use std::sync::LazyLock;

use regex::Regex;
use scraper::Selector;
use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::cms::CmsKind;
use crate::parse::filters::{FilterAxis, FilterAxisKind, FilterOptionItem};

/// Supported `schema_version` of the embedded signatures pack.
pub const SIGNATURES_SCHEMA_VERSION: u32 = 1;

/// Hard upper bound on serialized signatures JSON size (256 KiB) to protect mobile memory & APK budget.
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

/// Error returned when validating a structural signatures JSON payload.
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub enum SignatureLoadError {
    /// Payload exceeds [`MAX_SIGNATURES_BYTES`].
    PayloadTooLarge {
        /// Actual byte length.
        actual: usize,
        /// Configured cap.
        limit: usize,
    },
    /// Invalid JSON syntax or structure.
    InvalidJson(String),
    /// Unsupported `schema_version`.
    UnsupportedSchemaVersion(u32),
    /// `signatures` array was empty.
    EmptySignatures,
    /// Entry `id` failed neutral mechanism naming regex or was duplicated.
    InvalidSignatureId(String),
    /// Entry contained a forbidden absolute URL (`http://` or `https://`).
    ForbiddenAbsoluteUrl(String),
    /// Entry contained an invalid CSS selector in `extracts`.
    InvalidCssSelector {
        /// Signature ID containing the broken selector.
        id: String,
        /// Broken selector text.
        selector: String,
    },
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

/// Raw JSON schema root for `signatures.v1.json`.
#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct SignaturesFile {
    /// Schema version (must equal [`SIGNATURES_SCHEMA_VERSION`]).
    pub schema_version: u32,
    /// Ordered list of mechanism-neutral structural signature entries.
    pub signatures: Vec<SignatureEntry>,
}

/// Classification kind of a signature entry.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "snake_case")]
#[non_exhaustive]
pub enum SignatureKind {
    /// Repeating card-grid / layout selector bundle.
    Layout,
    /// Taxonomy / genre / tag link extraction pattern.
    Taxonomy,
    /// Default filter axis templates.
    Filter,
    /// Multilingual token table (workflow Part 13.3).
    Keywords,
}

/// Pattern groups attached to a [`SignatureEntry`].
#[derive(Debug, Clone, Default, Deserialize, Serialize)]
#[serde(default)]
pub struct SignaturePatterns {
    /// DOM selector indicators.
    pub dom: Vec<String>,
    /// Relative URL path-segment indicators (never absolute URLs or hosts).
    pub url: Vec<String>,
    /// HTTP response header indicators.
    pub header: Vec<String>,
    /// Inline script token indicators.
    pub script: Vec<String>,
}

/// Single mechanism-neutral signature record.
#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct SignatureEntry {
    /// Mechanism-neutral ID matching `^[a-z][a-z0-9_]*\.[a-z][a-z0-9_]*\.[a-z0-9_]+$`.
    pub id: String,
    /// Signature category.
    pub kind: SignatureKind,
    /// Technical pattern indicators.
    #[serde(default)]
    pub patterns: SignaturePatterns,
    /// Structured extraction rules (selectors, axes, or multilingual keyword tokens).
    #[serde(default)]
    pub extracts: Value,
}

/// Multilingual keyword tables loaded from `keywords.multilingual.v1` (Part 13.3).
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default)]
pub struct MultilingualKeywords {
    /// URL path segments commonly introducing genre/tag/category taxonomy routes.
    pub taxonomy_segments: Vec<String>,
    /// HTML `<input name="...">` keys commonly representing catalog keyword search.
    pub search_param_names: Vec<String>,
    /// Multilingual headings introducing genre/tag metadata blocks on series pages.
    pub genre_section_headings: Vec<String>,
    /// Multilingual next/previous pagination link labels.
    pub pagination_labels: Vec<String>,
}

/// Compiled and validated in-memory view of `signatures.v1.json`.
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
    /// Returns the schema version of the loaded signatures file.
    #[must_use]
    pub const fn schema_version(&self) -> u32 {
        self.raw.schema_version
    }

    /// Returns all raw validated signature entries.
    #[must_use]
    pub fn entries(&self) -> &[SignatureEntry] {
        &self.raw.signatures
    }

    /// Looks up a raw signature entry by mechanism-neutral ID.
    #[must_use]
    pub fn get(&self, id: &str) -> Option<&SignatureEntry> {
        self.by_id.get(id).and_then(|&i| self.raw.signatures.get(i))
    }

    /// Returns the compiled card-item CSS [`Selector`] for a structural layout family.
    #[must_use]
    pub fn card_selector_for_cms(&self, kind: CmsKind) -> Option<&Selector> {
        let id = kind.mechanism_id()?;
        self.card_selectors.get(id)
    }

    /// Returns the compiled genre link [`Selector`] from `taxonomy.genre_links.a`.
    #[must_use]
    pub const fn genre_selector(&self) -> &Selector {
        &self.genre_selector
    }

    /// Returns the compiled tag link [`Selector`] from `taxonomy.tag_links.a`.
    #[must_use]
    pub const fn tag_selector(&self) -> &Selector {
        &self.tag_selector
    }

    /// Returns default filter axes for `layout.card_grid.a` (`filter.default_axes.a`).
    #[must_use]
    pub fn default_filter_axes(&self, id: &str) -> Vec<FilterAxis> {
        self.default_axes.get(id).cloned().unwrap_or_default()
    }

    /// Returns the multilingual keyword table from `keywords.multilingual.v1`.
    #[must_use]
    pub const fn keywords(&self) -> &MultilingualKeywords {
        &self.keywords
    }
}

/// Returns the globally compiled embedded `signatures.v1.json` bundle.
#[must_use]
pub fn embedded_signatures() -> &'static ValidatedSignatures {
    &EMBEDDED_BUNDLE
}

/// Parses and strictly validates a signatures JSON string against schema, size, neutral ID,
/// no-absolute-URL, and valid-CSS-selector invariants.
///
/// # Errors
///
/// Returns [`SignatureLoadError`] if any structural, security, or CSS validation check fails.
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
