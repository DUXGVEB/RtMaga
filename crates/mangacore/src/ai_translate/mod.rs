pub mod extractor;
pub mod glossary;
pub mod hepburn;
pub mod json_repair;
pub mod ner;
pub mod providers;
pub mod render_json;
pub mod unigram_tokenizer;

use serde::{Deserialize, Serialize};
use thiserror::Error;

pub const AI_PIPELINE_SCHEMA_VERSION: u8 = 4;
pub const MAX_GLOSSARY_TERMS_PER_MANGA: usize = 250;
pub const MAX_PREV_CONTEXT_LINES: usize = 4;
pub const MAX_ITEMS_PER_TRANSLATION_BATCH: usize = 64;
pub const MAX_ITEMS_PER_LOCAL_NMT_BATCH: usize = 24;

pub const LOCAL_NMT_PACK_MLKIT_FAST: &str = "mlkit_fast";
pub const LOCAL_NMT_PACK_QWEN3_06B: &str = "qwen3_06b";
pub const LOCAL_NMT_PACK_HYMT3_18B: &str = "hymt3_18b";
pub const LOCAL_NMT_PACKS: &[&str] = &[
    LOCAL_NMT_PACK_MLKIT_FAST,
    LOCAL_NMT_PACK_QWEN3_06B,
    LOCAL_NMT_PACK_HYMT3_18B,
];

pub fn parse_local_nmt_pack_id(raw: &str) -> Option<&'static str> {
    match raw.trim().to_ascii_lowercase().as_str() {
        "mlkit_fast" | "mlkit" | "fast" => Some(LOCAL_NMT_PACK_MLKIT_FAST),
        "qwen3_06b" | "qwen3-0.6b" | "0.6b" | "qwen35_08b" | "qwen3.5-0.8b" | "qwen35-0.8b"
        | "0.8b" | "08b" => Some(LOCAL_NMT_PACK_QWEN3_06B),
        "hymt3_18b" | "hy-mt3-1.8b" | "hymt3" | "1.8b" | "qwen35_2b" | "qwen3.5-2b"
        | "qwen35-2b" | "2b" | "qwen35_4b" | "qwen3.5-4b" | "qwen35-4b" | "4b" => {
            Some(LOCAL_NMT_PACK_HYMT3_18B)
        }
        _ => None,
    }
}

pub fn normalize_local_nmt_pack_id(raw: &str) -> &'static str {
    parse_local_nmt_pack_id(raw).unwrap_or(LOCAL_NMT_PACK_MLKIT_FAST)
}

pub const SUPPORTED_SOURCE_LANGS: &[&str] = &[
    "auto", "ja", "ko", "zh", "zh-TW", "en", "vi", "th", "ru", "fr", "es", "de", "id",
];

pub const SUPPORTED_TARGET_LANGS: &[&str] = &[
    "vi", "en", "ja", "zh", "zh-TW", "ko", "th", "ru", "fr", "es", "de", "id",
];

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
#[non_exhaustive]
pub enum TranslationEngineKind {
    #[default]
    GoogleTranslate,
    LocalNmt,
    LocalSlm,
    Gemini,
    Groq,
    #[serde(rename = "openrouter", alias = "open_router")]
    OpenRouter,
}

impl TranslationEngineKind {
    pub const fn as_storage_str(self) -> &'static str {
        match self {
            Self::GoogleTranslate => "google_translate",
            Self::LocalNmt => "local_nmt",
            Self::LocalSlm => "local_slm",
            Self::Gemini => "gemini",
            Self::Groq => "groq",
            Self::OpenRouter => "openrouter",
        }
    }

    pub const fn is_cloud_api(self) -> bool {
        matches!(self, Self::Gemini | Self::Groq | Self::OpenRouter)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
#[non_exhaustive]
pub enum ReadingDirection {
    #[default]
    Auto,
    Rtl,
    Ltr,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
#[non_exhaustive]
pub enum TranslationStyle {
    #[default]
    Natural,
    Literal,
    Casual,
}

impl TranslationStyle {
    pub const fn as_wire_str(self) -> &'static str {
        match self {
            Self::Natural => "natural",
            Self::Literal => "literal",
            Self::Casual => "casual",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
#[non_exhaustive]
pub enum SfxMode {
    #[default]
    Skip,
    Translate,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
#[non_exhaustive]
pub enum BubbleKind {
    Speech,
    Narration,
    Sfx,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
#[non_exhaustive]
pub enum TextDirection {
    Vertical,
    Horizontal,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
#[non_exhaustive]
pub enum TextAlign {
    Center,
    Left,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ProviderModelPreset {
    pub id: &'static str,
    pub label: &'static str,
    pub badge: &'static str,
}

const GEMINI_PRESETS: &[ProviderModelPreset] = &[
    ProviderModelPreset {
        id: "gemini-2.5-flash-lite",
        label: "Gemini 2.5 Flash-Lite",
        badge: "fastest",
    },
    ProviderModelPreset {
        id: "gemini-3.1-flash-lite",
        label: "Gemini 3.1 Flash-Lite",
        badge: "fast",
    },
    ProviderModelPreset {
        id: "gemini-2.5-flash",
        label: "Gemini 2.5 Flash",
        badge: "balanced",
    },
];

const GROQ_PRESETS: &[ProviderModelPreset] = &[
    ProviderModelPreset {
        id: "llama-3.1-8b-instant",
        label: "Llama 3.1 8B Instant",
        badge: "fastest",
    },
    ProviderModelPreset {
        id: "qwen/qwen3-32b",
        label: "Qwen 3 32B",
        badge: "best_asian",
    },
];

const OPENROUTER_PRESETS: &[ProviderModelPreset] = &[
    ProviderModelPreset {
        id: "google/gemini-2.5-flash-lite",
        label: "Gemini 2.5 Flash-Lite",
        badge: "fastest",
    },
    ProviderModelPreset {
        id: "qwen/qwen3-32b",
        label: "Qwen 3 32B",
        badge: "best_asian",
    },
    ProviderModelPreset {
        id: "meta-llama/llama-3.1-8b-instruct",
        label: "Llama 3.1 8B Instruct",
        badge: "budget",
    },
];

const LOCAL_NMT_PRESETS: &[ProviderModelPreset] = &[
    ProviderModelPreset {
        id: LOCAL_NMT_PACK_MLKIT_FAST,
        label: "NMT Fast",
        badge: "fastest",
    },
    ProviderModelPreset {
        id: LOCAL_NMT_PACK_QWEN3_06B,
        label: "Qwen3-0.6B",
        badge: "balanced",
    },
    ProviderModelPreset {
        id: LOCAL_NMT_PACK_HYMT3_18B,
        label: "Hy-MT3-1.8B",
        badge: "high_accuracy",
    },
];

pub const fn recommended_presets(engine: TranslationEngineKind) -> &'static [ProviderModelPreset] {
    match engine {
        TranslationEngineKind::Gemini => GEMINI_PRESETS,
        TranslationEngineKind::Groq => GROQ_PRESETS,
        TranslationEngineKind::OpenRouter => OPENROUTER_PRESETS,
        TranslationEngineKind::LocalNmt => LOCAL_NMT_PRESETS,
        TranslationEngineKind::GoogleTranslate | TranslationEngineKind::LocalSlm => &[],
    }
}

pub const fn default_model_for_engine(engine: TranslationEngineKind) -> &'static str {
    match engine {
        TranslationEngineKind::Gemini => "gemini-2.5-flash-lite",
        TranslationEngineKind::Groq => "llama-3.1-8b-instant",
        TranslationEngineKind::OpenRouter => "google/gemini-2.5-flash-lite",
        TranslationEngineKind::GoogleTranslate => "gtx",
        TranslationEngineKind::LocalNmt => LOCAL_NMT_PACK_MLKIT_FAST,
        TranslationEngineKind::LocalSlm => "local_slm",
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct OcrRawLine {
    pub text: String,
    pub bbox: [f32; 4],
    pub conf: f32,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct OcrRawBlock {
    pub bbox: [f32; 4],
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub bubble_bbox: Option<[f32; 4]>,
    pub angle: f32,
    pub lang: String,
    pub bg_hex: String,
    pub fg_hex: String,
    pub uniform: bool,
    pub lines: Vec<OcrRawLine>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct OcrRawJson {
    pub v: u8,
    pub w: u32,
    pub h: u32,
    pub script: String,
    pub blocks: Vec<OcrRawBlock>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DialogueItem {
    pub id: u16,
    pub kind: BubbleKind,
    pub dir: TextDirection,
    pub bbox: [f32; 4],
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub bubble_bbox: Option<[f32; 4]>,
    pub raw: String,
    pub bg: String,
    pub fg: String,
    pub uniform: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DialogueExtractJson {
    pub v: u8,
    pub page_hash: String,
    pub w: u32,
    pub h: u32,
    pub src_lang: String,
    pub direction: ReadingDirection,
    pub items: Vec<DialogueItem>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TranslatedDialogueLine {
    pub id: u16,
    pub t: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TranslatedDialogueJson {
    pub d: Vec<TranslatedDialogueLine>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct NormRect {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MaskRect {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
    pub rx: f32,
    pub fill: String,
    pub feather: f32,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TranslatedBubbleLayer {
    pub id: u16,
    pub mask: MaskRect,
    pub text_box: NormRect,
    pub lines: Vec<String>,
    pub font_px: f32,
    pub line_height: f32,
    pub align: TextAlign,
    pub color: String,
    pub stroke: String,
    pub stroke_px: f32,
    pub original: String,
    pub translated: String,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub missing_glossary_terms: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PageRenderJson {
    pub v: u8,
    pub page_hash: String,
    pub engine: String,
    pub src_lang: String,
    pub target_lang: String,
    pub w: u32,
    pub h: u32,
    pub partial: bool,
    pub fallback_used: bool,
    pub layers: Vec<TranslatedBubbleLayer>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub glossary_warnings: Vec<glossary::GlossaryMissingWarning>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GlossaryTerm {
    pub term_src: String,
    pub term_dst: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ProviderModelInfo {
    pub id: String,
    pub label: String,
    pub recommended: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Error)]
#[non_exhaustive]
pub enum AiTranslateError {
    #[error("INVALID_API_KEY: {0}")]
    InvalidApiKey(String),
    #[error("PROVIDER_FORBIDDEN: {0}")]
    ProviderForbidden(String),
    #[error("INSUFFICIENT_CREDITS: {0}")]
    InsufficientCredits(String),
    #[error("RATE_LIMITED: {0}")]
    RateLimited(String),
    #[error("MODEL_NOT_FOUND: {0}")]
    ModelNotFound(String),
    #[error("LOCAL_MODEL_NOT_DOWNLOADED: {0}")]
    LocalModelNotDownloaded(String),
    #[error("OCR_GMS_UNAVAILABLE: {0}")]
    OcrGmsUnavailable(String),
    #[error("NETWORK_OFFLINE: {0}")]
    NetworkOffline(String),
    #[error("SAME_SOURCE_TARGET: {0}")]
    SameSourceTarget(String),
    #[error("CANCELLED")]
    Cancelled,
    #[error("INVALID_RESPONSE: {0}")]
    InvalidResponse(String),
    #[error("NETWORK_ERROR: {0}")]
    Network(String),
}
