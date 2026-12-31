use std::fmt::Write as _;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

use mangacore::CancellationToken;
use mangacore::ai_translate::extractor::{ExtractOptions, extract_dialogue_json};
use mangacore::ai_translate::glossary::{
    GlossaryEntry, GlossaryLockState, PageGlossaryEntry, UserGlossaryEdit,
    apply_page_glossary_placeholders, apply_user_glossary_edit, build_missing_glossary_retry_hint,
    page_glossary_to_terms, restore_page_glossary_placeholders, select_page_glossary,
    update_glossary, verify_translation,
};
use mangacore::ai_translate::ner::{
    EntityType, NER_TIMEOUT_MS, PageEntitiesJson, decode_bio_entities, dialogue_to_ner_input,
};
use mangacore::ai_translate::providers::{
    CloudTranslateRequest, LocalNmtPromptInput, LocalNmtPromptMode, build_local_nmt_prompts,
    build_numbered_local_lines, compute_local_nmt_max_tokens_for_items, fetch_provider_models,
    is_truncated_hybrid_refinement, looks_untranslated_line, parse_local_nmt_numbered_output,
    select_complex_indices_for_refine, translate_with_cloud_api_with_hint, translate_with_google,
};
use mangacore::ai_translate::render_json::{
    RenderCompileOptions, attach_glossary_warnings, compile_page_render_json,
};
use mangacore::ai_translate::{
    AI_PIPELINE_SCHEMA_VERSION, AiTranslateError, DialogueExtractJson, DialogueItem, GlossaryTerm,
    LOCAL_NMT_PACK_MLKIT_FAST, LOCAL_NMT_PACK_QWEN3_06B, MAX_PREV_CONTEXT_LINES, OcrRawJson,
    PageRenderJson, ProviderModelInfo, ProviderModelPreset, ReadingDirection,
    TranslatedDialogueJson, TranslatedDialogueLine, TranslationEngineKind,
    default_model_for_engine, normalize_local_nmt_pack_id, parse_local_nmt_pack_id,
    recommended_presets,
};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use tauri::{AppHandle, Manager};

use crate::android_ai;
use crate::error::AppError;
use crate::image_proxy::resolve_image_bytes;
use crate::repo::diagnostics::NewDiagnosticLog;
use crate::services::reader::SavedImageOutcome;
use crate::settings::{AiTranslationSettings, HonorificsMode, Language, ModelDownloadNetwork};
use crate::state::AppState;

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct AiCapabilitiesView {
    pub gms_available: bool,
    pub downloaded_nmt_packs: Vec<String>,
    pub downloading_nmt_pack_id: Option<String>,
    pub nmt_download_phase: String,
    pub nmt_download_progress: u8,
    pub nmt_downloaded_bytes: u64,
    pub nmt_total_bytes: u64,
    pub nmt_download_error: Option<String>,
    pub device_total_ram_mb: u64,
    pub available_storage_mb: u64,
    pub downloaded_ocr_packs: Vec<String>,
    pub active_ocr_engine: String,
    pub ner_model_ready: bool,
    pub local_slm_ready: bool,
    pub local_slm_path: Option<String>,
    pub local_slm_endpoint: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct LocalNerModelStatus {
    pub ready: bool,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct LocalNmtModelsStatus {
    pub downloaded_packs: Vec<String>,
    pub downloading_pack_id: Option<String>,
    pub phase: String,
    pub progress_percent: u8,
    pub downloaded_bytes: u64,
    pub total_bytes: u64,
    pub error: Option<String>,
    pub device_total_ram_mb: u64,
    pub available_storage_mb: u64,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct LocalOcrModelsStatus {
    pub downloaded_packs: Vec<String>,
    pub active_ocr_engine: String,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct LocalSlmStatus {
    pub ready: bool,
    pub endpoint: Option<String>,
    pub model_path: Option<String>,
    pub detail: String,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct ProviderModelsResult {
    pub provider: TranslationEngineKind,
    pub presets: Vec<ProviderModelPreset>,
    pub live_models: Vec<ProviderModelInfo>,
    pub key_valid: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct MangaTranslationPrefsView {
    pub manga_id: i64,
    pub source_lang: String,
    pub target_lang: Option<String>,
    pub reading_direction: ReadingDirection,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
#[non_exhaustive]
pub(crate) enum LocalModelAction {
    List,
    Download,
    Cancel,
    Delete,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
#[non_exhaustive]
pub(crate) enum LocalSlmAction {
    Status,
    SetEndpoint,
    Delete,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
#[non_exhaustive]
pub(crate) enum GlossaryAction {
    List,
    Upsert,
    Delete,
    SetLocked,
}

#[derive(Debug, Clone, Default)]
pub(crate) struct GlossaryManageInput<'a> {
    pub term_src: Option<&'a str>,
    pub term_dst: Option<&'a str>,
    pub aliases: Option<Vec<String>>,
    pub reading: Option<&'a str>,
    pub entity_type: Option<EntityType>,
    pub locked: Option<bool>,
}

fn language_to_code(lang: Language) -> &'static str {
    match lang {
        Language::En => "en",
        Language::Vi => "vi",
        Language::Zh => "zh",
        Language::Ja => "ja",
        Language::Ru => "ru",
        Language::Ko => "ko",
        Language::Th => "th",
    }
}

fn parse_reading_direction(raw: &str) -> ReadingDirection {
    match raw.trim() {
        "rtl" => ReadingDirection::Rtl,
        "ltr" => ReadingDirection::Ltr,
        _ => ReadingDirection::Auto,
    }
}

fn reading_direction_to_str(dir: ReadingDirection) -> &'static str {
    match dir {
        ReadingDirection::Rtl => "rtl",
        ReadingDirection::Ltr => "ltr",
        ReadingDirection::Auto | _ => "auto",
    }
}

fn page_hash_hex(bytes: &[u8]) -> String {
    let digest = Sha256::digest(bytes);
    let mut out = String::with_capacity(16);
    for b in &digest[..8] {
        let _ = write!(out, "{b:02x}");
    }
    out
}

async fn record_ai_translate_diagnostic(
    state: &AppState,
    phase: &str,
    engine_key: &str,
    err: &AppError,
) {
    let msg = match err {
        AppError::Internal { message } | AppError::Network { message } => message.as_str(),
        _ => return,
    };
    if msg.contains("SAME_SOURCE_TARGET") {
        return;
    }
    tracing::warn!(
        phase = %phase,
        engine = %engine_key,
        detail = %msg,
        "ai translate failed"
    );
    let _ = state
        .db
        .record_diagnostic_log(&NewDiagnosticLog {
            level: "warn".to_owned(),
            category: "ai_translate".to_owned(),
            message: format!("AI translate failed ({phase})"),
            adapter: Some(engine_key.to_owned()),
            parsing_stage: Some(phase.to_owned()),
            api_error: Some(msg.to_owned()),
            ..Default::default()
        })
        .await;
}

fn map_ai_err(err: &AiTranslateError) -> AppError {
    match err {
        AiTranslateError::Cancelled => AppError::Cancelled { code: "CANCELLED" },
        other => AppError::Internal {
            message: other.to_string(),
        },
    }
}

fn active_model_and_key(
    cfg: &AiTranslationSettings,
    engine: TranslationEngineKind,
) -> (&str, Option<&str>) {
    match engine {
        TranslationEngineKind::Gemini => (
            if cfg.gemini_model.trim().is_empty() {
                default_model_for_engine(engine)
            } else {
                cfg.gemini_model.as_str()
            },
            cfg.gemini_api_key.as_deref(),
        ),
        TranslationEngineKind::Groq => (
            if cfg.groq_model.trim().is_empty() {
                default_model_for_engine(engine)
            } else {
                cfg.groq_model.as_str()
            },
            cfg.groq_api_key.as_deref(),
        ),
        TranslationEngineKind::OpenRouter => (
            if cfg.openrouter_model.trim().is_empty() {
                default_model_for_engine(engine)
            } else {
                cfg.openrouter_model.as_str()
            },
            cfg.openrouter_api_key.as_deref(),
        ),
        TranslationEngineKind::LocalNmt => {
            (normalize_local_nmt_pack_id(&cfg.local_nmt_model), None)
        }
        _ => (default_model_for_engine(engine), None),
    }
}

fn debug_endpoint_override(cfg: &AiTranslationSettings) -> Option<&str> {
    if cfg!(debug_assertions) {
        cfg.debug_api_base_override.as_deref()
    } else {
        None
    }
}

const MAX_CHAPTER_CONTEXT_ENTRIES: usize = 24;
const MAX_WEBVIEW_SNAPSHOT_BYTES: u64 = 20 * 1024 * 1024;

fn ai_temp_dir(app: &AppHandle, state: &AppState) -> PathBuf {
    app.path()
        .app_cache_dir()
        .unwrap_or_else(|_| state.data_dir.join("cache"))
        .join("ai_ocr_tmp")
}

fn validate_snapshot_path_in_tmp(base_dir: &Path, raw_path: &str) -> Result<PathBuf, AppError> {
    let trimmed = raw_path.trim();
    if trimmed.is_empty() {
        return Err(AppError::Internal {
            message: "INVALID_SNAPSHOT_PATH: empty path".to_owned(),
        });
    }
    let canonical_base = std::fs::canonicalize(base_dir).map_err(|_| AppError::Internal {
        message: "INVALID_SNAPSHOT_PATH: staging directory unavailable".to_owned(),
    })?;
    let canonical_target =
        std::fs::canonicalize(Path::new(trimmed)).map_err(|_| AppError::Internal {
            message: "INVALID_SNAPSHOT_PATH: snapshot file missing".to_owned(),
        })?;
    if !canonical_target.starts_with(&canonical_base) || !canonical_target.is_file() {
        return Err(AppError::Internal {
            message: "INVALID_SNAPSHOT_PATH: outside staging directory".to_owned(),
        });
    }
    Ok(canonical_target)
}

pub(crate) async fn cleanup_ai_temp_dir(app: &AppHandle, state: &AppState) {
    let base = ai_temp_dir(app, state);
    let _ = tokio::fs::remove_dir_all(&base).await;
}

async fn write_temp_image(
    app: &AppHandle,
    state: &AppState,
    bytes: &[u8],
    prefix: &str,
) -> Result<PathBuf, AppError> {
    let base = ai_temp_dir(app, state);
    let nonce: u64 = rand::random();
    let path = base.join(format!("{prefix}_{nonce:016x}.img"));
    let owned = bytes.to_vec();
    let target = path.clone();
    tokio::task::spawn_blocking(move || -> Result<(), AppError> {
        if let Some(parent) = target.parent() {
            std::fs::create_dir_all(parent).map_err(|e| AppError::Internal {
                message: format!("failed to prepare ai temp dir: {e}"),
            })?;
        }
        std::fs::write(&target, &owned).map_err(|e| AppError::Internal {
            message: format!("failed to stage page image: {e}"),
        })
    })
    .await
    .map_err(|e| AppError::Internal {
        message: format!("stage worker join failed: {e}"),
    })??;
    Ok(path)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum CacheMode {
    UseCache,
    ForceRefresh,
}

async fn resolve_dialogue_with_cache(
    app: &AppHandle,
    state: &AppState,
    chapter_url: &str,
    page_hash: &str,
    image_bytes: &[u8],
    extract_opts: &ExtractOptions,
    cache_mode: CacheMode,
) -> Result<DialogueExtractJson, AppError> {
    if cache_mode == CacheMode::UseCache
        && let Ok(Some(cached)) = state.db.get_ai_ocr_cache(page_hash).await
        && let Ok(parsed) = serde_json::from_str::<DialogueExtractJson>(&cached.dialogue_json)
        && parsed.v == AI_PIPELINE_SCHEMA_VERSION
    {
        return Ok(parsed);
    }

    let script_hint = if !extract_opts.source_lang.eq_ignore_ascii_case("auto") {
        extract_opts.source_lang.clone()
    } else if let Some(cached_script) = state.ai_chapter_scripts.get(chapter_url) {
        cached_script.value().clone()
    } else {
        "auto".to_owned()
    };

    let tmp_path = write_temp_image(app, state, image_bytes, "ocr").await?;
    let app_handle = app.clone();
    let path_for_ocr = tmp_path.clone();
    let ocr_res = tokio::task::spawn_blocking(move || {
        android_ai::run_ocr(&app_handle, &path_for_ocr, &script_hint)
    })
    .await
    .map_err(|e| AppError::Internal {
        message: format!("ocr task failed: {e}"),
    })?;
    let _ = tokio::fs::remove_file(&tmp_path).await;
    let ocr_json_str = ocr_res?;

    let raw_ocr: OcrRawJson =
        serde_json::from_str(&ocr_json_str).map_err(|e| AppError::Internal {
            message: format!("INVALID_RESPONSE: malformed ocr json: {e}"),
        })?;
    if !raw_ocr.script.trim().is_empty() {
        if state.ai_chapter_scripts.len() >= MAX_CHAPTER_CONTEXT_ENTRIES {
            state.ai_chapter_scripts.clear();
        }
        state
            .ai_chapter_scripts
            .insert(chapter_url.to_owned(), raw_ocr.script.clone());
    }
    let dialogue = extract_dialogue_json(&raw_ocr, page_hash, extract_opts);
    if let Ok(serialized) = serde_json::to_string(&dialogue) {
        let _ = state
            .db
            .upsert_ai_ocr_cache(
                page_hash,
                &raw_ocr.script,
                &dialogue.src_lang,
                dialogue.w,
                dialogue.h,
                &serialized,
            )
            .await;
    }
    Ok(dialogue)
}

fn map_native_nmt_err(err: AppError) -> AppError {
    if let AppError::Internal { ref message } = err
        && message.to_ascii_uppercase().contains("CANCELLED")
    {
        return AppError::Cancelled { code: "CANCELLED" };
    }
    err
}

async fn call_local_nmt_once(
    app: &AppHandle,
    pack_id: &str,
    src_lang: &str,
    dst_lang: &str,
    system_prompt: String,
    user_payload: String,
    max_tokens: u32,
) -> Result<String, AppError> {
    let app_handle = app.clone();
    let pack_owned = pack_id.to_owned();
    let src_owned = src_lang.to_owned();
    let dst_owned = dst_lang.to_owned();
    tokio::task::spawn_blocking(move || {
        android_ai::translate_local_nmt(
            &app_handle,
            &pack_owned,
            &src_owned,
            &dst_owned,
            &system_prompt,
            &user_payload,
            max_tokens,
        )
    })
    .await
    .map_err(|e| AppError::Internal {
        message: format!("local nmt worker failed: {e}"),
    })?
    .map_err(map_native_nmt_err)
}

async fn run_mlkit_fast_chunk(
    app: &AppHandle,
    src_lang: &str,
    dst_lang: &str,
    page_glossary: &[mangacore::ai_translate::glossary::PageGlossaryEntry],
    items: &[DialogueItem],
) -> Result<(TranslatedDialogueJson, bool), AppError> {
    let (prepared, replacements) = apply_page_glossary_placeholders(items, page_glossary);
    let placeholder_items: Vec<DialogueItem> = items
        .iter()
        .zip(prepared.iter())
        .map(|(orig, prep)| {
            let mut cloned = orig.clone();
            cloned.raw.clone_from(&prep.t);
            cloned
        })
        .collect();
    let payload = build_numbered_local_lines(&placeholder_items);
    let raw_output = call_local_nmt_once(
        app,
        LOCAL_NMT_PACK_MLKIT_FAST,
        src_lang,
        dst_lang,
        String::new(),
        payload,
        0,
    )
    .await?;
    let (mut parsed, partial) =
        parse_local_nmt_numbered_output(&raw_output, items).map_err(|e| map_ai_err(&e))?;
    for line in &mut parsed.d {
        line.t = restore_page_glossary_placeholders(&line.t, &replacements);
    }
    Ok((parsed, partial))
}

async fn repair_untranslated_local_lines(
    app: &AppHandle,
    state: &AppState,
    ctx: &EngineRunContext<'_>,
    pack_id: &str,
    chunk: &[DialogueItem],
    lines: &mut [TranslatedDialogueLine],
) {
    let bad_positions: Vec<usize> = chunk
        .iter()
        .zip(lines.iter())
        .enumerate()
        .filter_map(|(pos, (src, out))| {
            looks_untranslated_line(&src.raw, &out.t, &ctx.dialogue.src_lang, ctx.target_lang)
                .then_some(pos)
        })
        .collect();
    if bad_positions.is_empty() || ctx.cancel.is_cancelled() {
        return;
    }
    let bad_items: Vec<DialogueItem> = bad_positions.iter().map(|&p| chunk[p].clone()).collect();
    let has_mlkit = state
        .cached_nmt_packs()
        .is_some_and(|packs| packs.iter().any(|p| p == LOCAL_NMT_PACK_MLKIT_FAST));
    let repaired = if has_mlkit {
        run_mlkit_fast_chunk(
            app,
            &ctx.dialogue.src_lang,
            ctx.target_lang,
            ctx.page_glossary,
            &bad_items,
        )
        .await
        .ok()
        .map(|(res, _)| res.d)
    } else {
        let (sys_prompt, user_payload) = build_local_nmt_prompts(
            &LocalNmtPromptInput {
                pack_id,
                src_lang: &ctx.dialogue.src_lang,
                dst_lang: ctx.target_lang,
                style: ctx.cfg.translation_style,
                keep_honorifics: ctx.cfg.honorifics_mode == HonorificsMode::Keep,
                glossary: ctx.glossary_terms,
                items: &bad_items,
            },
            LocalNmtPromptMode::StrictRetry,
        );
        let max_tok = compute_local_nmt_max_tokens_for_items(&bad_items, 256);
        match call_local_nmt_once(
            app,
            pack_id,
            &ctx.dialogue.src_lang,
            ctx.target_lang,
            sys_prompt,
            user_payload,
            max_tok,
        )
        .await
        {
            Ok(raw) => parse_local_nmt_numbered_output(&raw, &bad_items)
                .ok()
                .map(|(res, _)| res.d),
            Err(_) => None,
        }
    };
    if let Some(fixed_lines) = repaired {
        for (pos, fixed) in bad_positions.into_iter().zip(fixed_lines) {
            if !fixed.t.trim().is_empty()
                && !looks_untranslated_line(
                    &chunk[pos].raw,
                    &fixed.t,
                    &ctx.dialogue.src_lang,
                    ctx.target_lang,
                )
            {
                lines[pos].t = fixed.t;
            }
        }
    }
}

fn chunk_all_untranslated(
    chunk: &[DialogueItem],
    lines: &[TranslatedDialogueLine],
    src_lang: &str,
    dst_lang: &str,
) -> bool {
    let alpha_count = chunk
        .iter()
        .filter(|it| it.raw.chars().any(char::is_alphabetic))
        .count();
    alpha_count > 0
        && chunk.iter().zip(lines.iter()).all(|(src, out)| {
            !src.raw.chars().any(char::is_alphabetic)
                || looks_untranslated_line(&src.raw, &out.t, src_lang, dst_lang)
        })
}

async fn run_hybrid_local_llm_refine(
    app: &AppHandle,
    ctx: &EngineRunContext<'_>,
    pack_id: &str,
) -> Result<(TranslatedDialogueJson, bool), AppError> {
    let (mut baseline, partial) = run_mlkit_fast_chunk(
        app,
        &ctx.dialogue.src_lang,
        ctx.target_lang,
        ctx.page_glossary,
        &ctx.dialogue.items,
    )
    .await?;
    if ctx.cancel.is_cancelled() {
        return Err(AppError::Cancelled { code: "CANCELLED" });
    }
    let (max_items, max_chars, max_out_cap) = if pack_id == LOCAL_NMT_PACK_QWEN3_06B {
        (6_usize, 240_usize, 256_u32)
    } else {
        (5_usize, 200_usize, 224_u32)
    };
    let selected_indices =
        select_complex_indices_for_refine(&ctx.dialogue.items, max_items, max_chars);
    if selected_indices.is_empty() {
        return Ok((baseline, partial));
    }
    let selected_items: Vec<DialogueItem> = selected_indices
        .iter()
        .map(|&idx| ctx.dialogue.items[idx].clone())
        .collect();
    let mode = if ctx.retry_hint.is_some() {
        LocalNmtPromptMode::StrictRetry
    } else {
        LocalNmtPromptMode::Standard
    };
    let (sys_prompt, user_payload) = build_local_nmt_prompts(
        &LocalNmtPromptInput {
            pack_id,
            src_lang: &ctx.dialogue.src_lang,
            dst_lang: ctx.target_lang,
            style: ctx.cfg.translation_style,
            keep_honorifics: ctx.cfg.honorifics_mode == HonorificsMode::Keep,
            glossary: ctx.glossary_terms,
            items: &selected_items,
        },
        mode,
    );
    let max_tokens = compute_local_nmt_max_tokens_for_items(&selected_items, max_out_cap);
    let raw_output = call_local_nmt_once(
        app,
        pack_id,
        &ctx.dialogue.src_lang,
        ctx.target_lang,
        sys_prompt,
        user_payload,
        max_tokens,
    )
    .await?;
    if ctx.cancel.is_cancelled() {
        return Err(AppError::Cancelled { code: "CANCELLED" });
    }
    if let Ok((refined, _)) = parse_local_nmt_numbered_output(&raw_output, &selected_items) {
        for (&orig_idx, refined_line) in selected_indices.iter().zip(refined.d) {
            let trimmed = refined_line.t.trim();
            if !trimmed.is_empty()
                && !looks_untranslated_line(
                    &ctx.dialogue.items[orig_idx].raw,
                    trimmed,
                    &ctx.dialogue.src_lang,
                    ctx.target_lang,
                )
                && !is_truncated_hybrid_refinement(
                    &ctx.dialogue.items[orig_idx].raw,
                    &baseline.d[orig_idx].t,
                    trimmed,
                )
            {
                trimmed.clone_into(&mut baseline.d[orig_idx].t);
            }
        }
    }
    Ok((baseline, partial))
}

async fn run_local_nmt_translation(
    app: &AppHandle,
    state: &AppState,
    ctx: &EngineRunContext<'_>,
) -> Result<(TranslatedDialogueJson, bool, String), AppError> {
    let pack_id = normalize_local_nmt_pack_id(&ctx.cfg.local_nmt_model);
    if ctx.dialogue.items.is_empty() {
        return Ok((
            TranslatedDialogueJson { d: Vec::new() },
            false,
            format!("local_nmt:{pack_id}"),
        ));
    }
    let _local_guard = tokio::select! {
        biased;
        () = ctx.cancel.cancelled() => return Err(AppError::Cancelled { code: "CANCELLED" }),
        guard = state.ai_local_nmt_lock.lock() => guard,
    };
    if ctx.cancel.is_cancelled() {
        return Err(AppError::Cancelled { code: "CANCELLED" });
    }
    if pack_id == LOCAL_NMT_PACK_MLKIT_FAST {
        let (parsed, partial) = run_mlkit_fast_chunk(
            app,
            &ctx.dialogue.src_lang,
            ctx.target_lang,
            ctx.page_glossary,
            &ctx.dialogue.items,
        )
        .await?;
        if ctx.cancel.is_cancelled() {
            return Err(AppError::Cancelled { code: "CANCELLED" });
        }
        return Ok((parsed, partial, format!("local_nmt:{pack_id}")));
    }
    let has_mlkit = state
        .cached_nmt_packs()
        .is_some_and(|packs| packs.iter().any(|p| p == LOCAL_NMT_PACK_MLKIT_FAST));
    if has_mlkit {
        let (parsed, partial) = run_hybrid_local_llm_refine(app, ctx, pack_id).await?;
        return Ok((parsed, partial, format!("local_nmt:{pack_id}")));
    }

    let (chunk_cap, out_cap) = if pack_id == LOCAL_NMT_PACK_QWEN3_06B {
        (10_usize, 320_u32)
    } else {
        (8_usize, 288_u32)
    };
    let mut combined = Vec::with_capacity(ctx.dialogue.items.len());
    let mut any_partial = false;
    for chunk in ctx.dialogue.items.chunks(chunk_cap) {
        if ctx.cancel.is_cancelled() {
            return Err(AppError::Cancelled { code: "CANCELLED" });
        }
        let mode = if ctx.retry_hint.is_some() {
            LocalNmtPromptMode::StrictRetry
        } else {
            LocalNmtPromptMode::Standard
        };
        let (sys_prompt, user_payload) = build_local_nmt_prompts(
            &LocalNmtPromptInput {
                pack_id,
                src_lang: &ctx.dialogue.src_lang,
                dst_lang: ctx.target_lang,
                style: ctx.cfg.translation_style,
                keep_honorifics: ctx.cfg.honorifics_mode == HonorificsMode::Keep,
                glossary: ctx.glossary_terms,
                items: chunk,
            },
            mode,
        );
        let max_tokens = compute_local_nmt_max_tokens_for_items(chunk, out_cap);
        let raw_output = call_local_nmt_once(
            app,
            pack_id,
            &ctx.dialogue.src_lang,
            ctx.target_lang,
            sys_prompt,
            user_payload,
            max_tokens,
        )
        .await?;
        if ctx.cancel.is_cancelled() {
            return Err(AppError::Cancelled { code: "CANCELLED" });
        }
        let (mut parsed, partial) =
            parse_local_nmt_numbered_output(&raw_output, chunk).map_err(|e| map_ai_err(&e))?;
        repair_untranslated_local_lines(app, state, ctx, pack_id, chunk, &mut parsed.d).await;
        if chunk_all_untranslated(chunk, &parsed.d, &ctx.dialogue.src_lang, ctx.target_lang) {
            return Err(AppError::Internal {
                message: "INVALID_RESPONSE: local model echoed source language".to_owned(),
            });
        }
        any_partial |= partial;
        combined.extend(parsed.d);
    }
    Ok((
        TranslatedDialogueJson { d: combined },
        any_partial,
        format!("local_nmt:{pack_id}"),
    ))
}

async fn resolve_ner_tokenizer_path(app: &AppHandle, state: &AppState) -> Option<PathBuf> {
    if let Some(cached) = state.cached_ner_tokenizer_path()
        && cached.is_file()
    {
        return Some(cached);
    }
    let app_handle = app.clone();
    let listed = tokio::task::spawn_blocking(move || {
        android_ai::manage_local_ner_model(&app_handle, "list", true)
    })
    .await
    .ok()?
    .ok()?;
    let path = listed
        .0
        .then_some(listed.1)
        .flatten()
        .map(PathBuf::from)
        .filter(|p| p.is_file());
    state.set_cached_ner_tokenizer_path(path.clone());
    path
}

async fn run_find_entities_stage(
    app: &AppHandle,
    state: &Arc<AppState>,
    dialogue: &DialogueExtractJson,
) -> Option<PageEntitiesJson> {
    if dialogue.items.is_empty() || !dialogue.src_lang.eq_ignore_ascii_case("ja") {
        return None;
    }
    let tok_path = resolve_ner_tokenizer_path(app, state).await?;
    let ner_input = dialogue_to_ner_input(dialogue);
    let app_handle = app.clone();
    let state_ref = Arc::clone(state);

    let fut = tokio::task::spawn_blocking(move || -> Result<PageEntitiesJson, AppError> {
        let tokenizer = state_ref.get_or_load_ner_tokenizer(&tok_path)?;
        let texts: Vec<&str> = ner_input.bubbles.iter().map(|b| b.text.as_str()).collect();
        let batch = tokenizer.encode_batch(&texts);
        let preds = android_ai::run_ner_inference(
            &app_handle,
            &batch.input_ids_flat,
            &batch.attention_mask_flat,
            batch.batch_size,
            batch.seq_len,
        )?;
        let mut all_entities = Vec::new();
        for ((bubble, pred_seq), offsets) in ner_input
            .bubbles
            .iter()
            .zip(preds.iter())
            .zip(batch.per_sequence_offsets.iter())
        {
            let decoded = decode_bio_entities(&bubble.bubble_id, &bubble.text, pred_seq, offsets);
            all_entities.extend(decoded);
        }
        Ok(PageEntitiesJson {
            entities: all_entities,
        })
    });

    match tokio::time::timeout(Duration::from_millis(NER_TIMEOUT_MS), fut).await {
        Ok(Ok(Ok(entities))) => Some(entities),
        Ok(Ok(Err(err))) => {
            record_ai_translate_diagnostic(state, "find_entities", "ner_onnx", &err).await;
            None
        }
        Ok(Err(join_err)) => {
            let err = AppError::Internal {
                message: format!("ner worker join failed: {join_err}"),
            };
            record_ai_translate_diagnostic(state, "find_entities", "ner_onnx", &err).await;
            None
        }
        Err(_) => {
            let err = AppError::Internal {
                message: "NER_TIMEOUT: exceeded 2000ms; falling back to existing glossary"
                    .to_owned(),
            };
            record_ai_translate_diagnostic(state, "find_entities", "ner_onnx", &err).await;
            None
        }
    }
}

async fn run_ner_and_update_glossary(
    app: &AppHandle,
    state: &Arc<AppState>,
    manga_id: i64,
    dialogue: &DialogueExtractJson,
) -> Vec<GlossaryEntry> {
    let existing = state
        .db
        .list_ai_manga_glossary_entries(manga_id)
        .await
        .unwrap_or_default();
    let Some(detected) = run_find_entities_stage(app, state, dialogue).await else {
        return existing;
    };
    if detected.entities.is_empty() {
        return existing;
    }
    let deleted = state
        .db
        .list_ai_manga_glossary_deleted(manga_id)
        .await
        .unwrap_or_default();
    let series_id = manga_id.to_string();
    let outcome = update_glossary(&series_id, &existing, &deleted, &detected.entities);
    if !outcome.added.is_empty() {
        let _ = state
            .db
            .insert_ai_discovered_glossary_entries(manga_id, &outcome.added)
            .await;
    }
    outcome.entries
}

struct EngineRunContext<'a> {
    cfg: &'a AiTranslationSettings,
    dialogue: &'a DialogueExtractJson,
    target_lang: &'a str,
    page_glossary: &'a [PageGlossaryEntry],
    glossary_terms: &'a [GlossaryTerm],
    retry_hint: Option<&'a str>,
    prev_lines: &'a [String],
    cancel: &'a CancellationToken,
}

async fn execute_cloud_with_fallback(
    client: &reqwest::Client,
    ctx: &EngineRunContext<'_>,
) -> Result<(TranslatedDialogueJson, bool, bool, String), AppError> {
    let engine = ctx.cfg.engine;
    let (model, key_opt) = active_model_and_key(ctx.cfg, engine);
    let req = CloudTranslateRequest {
        engine,
        api_key: key_opt.unwrap_or(""),
        model,
        src_lang: &ctx.dialogue.src_lang,
        dst_lang: ctx.target_lang,
        style: ctx.cfg.translation_style,
        keep_honorifics: ctx.cfg.honorifics_mode == HonorificsMode::Keep,
        glossary: ctx.glossary_terms,
        prev_lines: ctx.prev_lines,
        items: &ctx.dialogue.items,
        endpoint_override: debug_endpoint_override(ctx.cfg),
    };
    match translate_with_cloud_api_with_hint(client, &req, ctx.retry_hint, ctx.cancel).await {
        Ok((res, partial)) => Ok((
            res,
            partial,
            false,
            format!("{}:{model}", engine.as_storage_str()),
        )),
        Err(primary_err)
            if ctx.cfg.auto_fallback_to_google
                && matches!(
                    primary_err,
                    AiTranslateError::RateLimited(_) | AiTranslateError::Network(_)
                ) =>
        {
            match translate_with_google(
                client,
                &ctx.dialogue.src_lang,
                ctx.target_lang,
                &ctx.dialogue.items,
                ctx.glossary_terms,
                None,
                ctx.cancel,
            )
            .await
            {
                Ok(fb) => Ok((fb, false, true, "google_translate".to_owned())),
                Err(fb_err) => {
                    tracing::warn!(
                        engine = %engine.as_storage_str(),
                        primary = %primary_err,
                        fallback = %fb_err,
                        "cloud translate google fallback also failed; returning primary error"
                    );
                    Err(map_ai_err(&primary_err))
                }
            }
        }
        Err(err) => Err(map_ai_err(&err)),
    }
}

async fn execute_engine_translation(
    app: &AppHandle,
    state: &AppState,
    ctx: &EngineRunContext<'_>,
) -> Result<(TranslatedDialogueJson, bool, bool, String), AppError> {
    let client = state.url_manga_client()?;
    match ctx.cfg.engine {
        TranslationEngineKind::GoogleTranslate => {
            let (prepared, replacements) =
                apply_page_glossary_placeholders(&ctx.dialogue.items, ctx.page_glossary);
            let placeholder_items: Vec<mangacore::ai_translate::DialogueItem> = ctx
                .dialogue
                .items
                .iter()
                .zip(prepared.iter())
                .map(|(orig, prep)| {
                    let mut cloned = orig.clone();
                    cloned.raw.clone_from(&prep.t);
                    cloned
                })
                .collect();
            let mut res = translate_with_google(
                &client,
                &ctx.dialogue.src_lang,
                ctx.target_lang,
                &placeholder_items,
                &[],
                None,
                ctx.cancel,
            )
            .await
            .map_err(|e| map_ai_err(&e))?;
            for line in &mut res.d {
                line.t = restore_page_glossary_placeholders(&line.t, &replacements);
            }
            Ok((res, false, false, "google_translate".to_owned()))
        }
        TranslationEngineKind::LocalNmt => {
            let (res, partial, label) = run_local_nmt_translation(app, state, ctx).await?;
            Ok((res, partial, false, label))
        }
        TranslationEngineKind::LocalSlm => {
            let Some(ref local_ep) = ctx.cfg.local_slm_endpoint else {
                return Err(AppError::Internal {
                    message: "LOCAL_MODEL_NOT_DOWNLOADED: configure local SLM endpoint or switch to Local NMT"
                        .to_owned(),
                });
            };
            let req = CloudTranslateRequest {
                engine: TranslationEngineKind::LocalSlm,
                api_key: "",
                model: "local-slm",
                src_lang: &ctx.dialogue.src_lang,
                dst_lang: ctx.target_lang,
                style: ctx.cfg.translation_style,
                keep_honorifics: ctx.cfg.honorifics_mode == HonorificsMode::Keep,
                glossary: ctx.glossary_terms,
                prev_lines: ctx.prev_lines,
                items: &ctx.dialogue.items,
                endpoint_override: Some(local_ep.as_str()),
            };
            let (res, partial) =
                translate_with_cloud_api_with_hint(&client, &req, ctx.retry_hint, ctx.cancel)
                    .await
                    .map_err(|e| map_ai_err(&e))?;
            Ok((res, partial, false, "local_slm".to_owned()))
        }
        TranslationEngineKind::Gemini
        | TranslationEngineKind::Groq
        | TranslationEngineKind::OpenRouter => execute_cloud_with_fallback(&client, ctx).await,
        _ => Err(AppError::Internal {
            message: "unsupported translation engine".to_owned(),
        }),
    }
}

struct VerifiedTranslateInput<'a> {
    cfg: &'a AiTranslationSettings,
    dialogue: &'a DialogueExtractJson,
    target_lang: &'a str,
    page_glossary: &'a [PageGlossaryEntry],
    prev_lines: &'a [String],
    cancel: &'a CancellationToken,
}

async fn execute_translation_with_glossary_verify(
    app: &AppHandle,
    state: &AppState,
    input: &VerifiedTranslateInput<'_>,
) -> Result<
    (
        TranslatedDialogueJson,
        bool,
        bool,
        String,
        Vec<mangacore::ai_translate::glossary::GlossaryMissingWarning>,
    ),
    AppError,
> {
    let glossary_terms = page_glossary_to_terms(input.page_glossary);
    let first_ctx = EngineRunContext {
        cfg: input.cfg,
        dialogue: input.dialogue,
        target_lang: input.target_lang,
        page_glossary: input.page_glossary,
        glossary_terms: &glossary_terms,
        retry_hint: None,
        prev_lines: input.prev_lines,
        cancel: input.cancel,
    };
    let (mut translated, mut partial, mut fallback_used, mut engine_label) =
        execute_engine_translation(app, state, &first_ctx).await?;

    let first_verify = verify_translation(&translated, input.page_glossary);
    if first_verify.is_ok() {
        return Ok((translated, partial, fallback_used, engine_label, Vec::new()));
    }

    let retry_hint = build_missing_glossary_retry_hint(&first_verify);
    let retry_ctx = EngineRunContext {
        cfg: input.cfg,
        dialogue: input.dialogue,
        target_lang: input.target_lang,
        page_glossary: input.page_glossary,
        glossary_terms: &glossary_terms,
        retry_hint: retry_hint.as_deref(),
        prev_lines: input.prev_lines,
        cancel: input.cancel,
    };
    if let Ok((retried, r_partial, r_fb, r_label)) =
        execute_engine_translation(app, state, &retry_ctx).await
    {
        let second_verify = verify_translation(&retried, input.page_glossary);
        if second_verify.missing.len() <= first_verify.missing.len() {
            translated = retried;
            partial = r_partial;
            fallback_used = r_fb;
            engine_label = r_label;
            return Ok((
                translated,
                partial,
                fallback_used,
                engine_label,
                second_verify.missing,
            ));
        }
    }

    Ok((
        translated,
        partial,
        fallback_used,
        engine_label,
        first_verify.missing,
    ))
}

struct ResolvedTranslateConfig {
    cfg: AiTranslationSettings,
    source_lang: String,
    target_lang: String,
    reading_direction: ReadingDirection,
    engine_key: String,
    style_key: String,
}

async fn resolve_translate_config(state: &AppState, manga_id: i64) -> ResolvedTranslateConfig {
    let settings = state.current_settings().await;
    let battery_saver = settings.is_battery_saver_active();
    let effective_nmt = settings.effective_local_nmt_model().to_owned();
    let mut cfg = settings.ai_translation;
    if battery_saver {
        cfg.engine = TranslationEngineKind::LocalNmt;
        cfg.local_nmt_model = effective_nmt;
    }
    let prefs = state.db.get_ai_manga_prefs(manga_id).await.ok().flatten();
    let source_lang = prefs
        .as_ref()
        .map_or_else(|| cfg.source_lang.clone(), |p| p.source_lang.clone());
    let target_lang = {
        let global_t = cfg.target_lang.trim();
        if global_t.is_empty() {
            prefs
                .as_ref()
                .and_then(|p| p.target_lang.clone())
                .filter(|s| !s.trim().is_empty())
                .unwrap_or_else(|| language_to_code(settings.language).to_owned())
        } else {
            global_t.to_owned()
        }
    };
    let reading_direction = prefs.as_ref().map_or(cfg.reading_direction, |p| {
        parse_reading_direction(&p.reading_direction)
    });
    let (model, _) = active_model_and_key(&cfg, cfg.engine);
    let engine_key = format!("{}:{model}", cfg.engine.as_storage_str());
    let glossary_entries = state
        .db
        .list_ai_manga_glossary_entries(manga_id)
        .await
        .unwrap_or_default();
    let mut g_hasher = Sha256::new();
    for entry in &glossary_entries {
        if let Some(target) = entry.resolved_target() {
            g_hasher.update(entry.source.as_bytes());
            g_hasher.update(b"=");
            g_hasher.update(target.as_bytes());
            for alias in &entry.aliases {
                g_hasher.update(b"|");
                g_hasher.update(alias.as_bytes());
            }
            g_hasher.update(b"\n");
        }
    }
    let g_digest = g_hasher.finalize();
    let mut g_hex = String::with_capacity(8);
    for b in &g_digest[..4] {
        let _ = write!(g_hex, "{b:02x}");
    }
    let style_key = format!(
        "{}:{}:{}:{g_hex}",
        cfg.translation_style.as_wire_str(),
        u8::from(cfg.honorifics_mode == HonorificsMode::Keep),
        cfg.font_scale_percent
    );
    ResolvedTranslateConfig {
        cfg,
        source_lang,
        target_lang,
        reading_direction,
        engine_key,
        style_key,
    }
}

struct CompileDialogueContext<'a> {
    manga_id: i64,
    chapter_url: &'a str,
    page_hash: &'a str,
    resolved: &'a ResolvedTranslateConfig,
    dialogue: &'a DialogueExtractJson,
    cancel: &'a CancellationToken,
}

async fn translate_and_compile_dialogue(
    app: &AppHandle,
    state: &Arc<AppState>,
    ctx: &CompileDialogueContext<'_>,
) -> Result<PageRenderJson, AppError> {
    let glossary_entries =
        run_ner_and_update_glossary(app, state, ctx.manga_id, ctx.dialogue).await;
    let page_glossary = select_page_glossary(ctx.dialogue, &glossary_entries);
    let prev_lines = if ctx.resolved.cfg.use_chapter_context {
        state
            .ai_chapter_prev_lines
            .get(ctx.chapter_url)
            .map(|r| r.value().clone())
            .unwrap_or_default()
    } else {
        Vec::new()
    };

    let (translated, partial, fallback_used, final_engine_label, glossary_warnings) =
        execute_translation_with_glossary_verify(
            app,
            state,
            &VerifiedTranslateInput {
                cfg: &ctx.resolved.cfg,
                dialogue: ctx.dialogue,
                target_lang: &ctx.resolved.target_lang,
                page_glossary: &page_glossary,
                prev_lines: &prev_lines,
                cancel: ctx.cancel,
            },
        )
        .await?;

    if ctx.resolved.cfg.use_chapter_context && !translated.d.is_empty() {
        if state.ai_chapter_prev_lines.len() >= MAX_CHAPTER_CONTEXT_ENTRIES {
            state.ai_chapter_prev_lines.clear();
        }
        let tail: Vec<String> = translated
            .d
            .iter()
            .rev()
            .take(MAX_PREV_CONTEXT_LINES)
            .rev()
            .map(|l: &TranslatedDialogueLine| l.t.clone())
            .collect();
        state
            .ai_chapter_prev_lines
            .insert(ctx.chapter_url.to_owned(), tail);
    }

    let mut rendered = compile_page_render_json(
        ctx.dialogue,
        &translated,
        &RenderCompileOptions {
            engine_label: final_engine_label,
            target_lang: ctx.resolved.target_lang.clone(),
            font_scale_percent: ctx.resolved.cfg.font_scale_percent,
            partial,
            fallback_used,
        },
    );
    attach_glossary_warnings(&mut rendered, glossary_warnings);
    let all_untranslated = !rendered.layers.is_empty()
        && rendered.layers.iter().all(|layer| {
            looks_untranslated_line(
                &layer.original,
                &layer.translated,
                &ctx.dialogue.src_lang,
                &ctx.resolved.target_lang,
            )
        });
    if !partial
        && !all_untranslated
        && rendered.glossary_warnings.is_empty()
        && let Ok(serialized) = serde_json::to_string(&rendered)
    {
        let _ = state
            .db
            .upsert_ai_translation_cache(
                ctx.page_hash,
                &ctx.resolved.engine_key,
                &ctx.resolved.target_lang,
                &ctx.resolved.style_key,
                &serialized,
            )
            .await;
    }

    Ok(rendered)
}

async fn preflight_engine_ready(
    app: &AppHandle,
    state: &AppState,
    resolved: &ResolvedTranslateConfig,
) -> Result<(), AppError> {
    match resolved.cfg.engine {
        TranslationEngineKind::Gemini
        | TranslationEngineKind::Groq
        | TranslationEngineKind::OpenRouter => {
            let (_, key_opt) = active_model_and_key(&resolved.cfg, resolved.cfg.engine);
            if key_opt.map_or("", str::trim).is_empty() {
                return Err(AppError::Internal {
                    message: "INVALID_API_KEY: api key is empty".to_owned(),
                });
            }
            Ok(())
        }
        TranslationEngineKind::LocalSlm => {
            let has_ep = resolved
                .cfg
                .local_slm_endpoint
                .as_deref()
                .map(str::trim)
                .is_some_and(|s| !s.is_empty());
            if !has_ep {
                return Err(AppError::Internal {
                    message: "LOCAL_MODEL_NOT_DOWNLOADED: configure local SLM endpoint".to_owned(),
                });
            }
            Ok(())
        }
        TranslationEngineKind::LocalNmt => {
            let required_pack = normalize_local_nmt_pack_id(&resolved.cfg.local_nmt_model);
            let cached_has_pack = state
                .cached_nmt_packs()
                .is_some_and(|packs| packs.iter().any(|p| p == required_pack));
            if cached_has_pack {
                return Ok(());
            }
            let app_handle = app.clone();
            let listed = tokio::task::spawn_blocking(move || {
                android_ai::manage_local_nmt_model(&app_handle, "list", "", true)
            })
            .await
            .map_err(|e| AppError::Internal {
                message: format!("local nmt preflight worker failed: {e}"),
            })??;
            state.set_cached_nmt_packs(listed.downloaded_packs.clone());
            if !listed.downloaded_packs.iter().any(|p| p == required_pack) {
                return Err(AppError::Internal {
                    message: format!("LOCAL_MODEL_NOT_DOWNLOADED: {required_pack}"),
                });
            }
            Ok(())
        }
        _ => Ok(()),
    }
}

#[expect(
    clippy::fn_params_excessive_bools,
    reason = "maps Tauri IPC force_refresh boolean"
)]
pub(crate) async fn translate_manga_page(
    app: &AppHandle,
    state: &Arc<AppState>,
    manga_id: i64,
    chapter_url: &str,
    page_token: &str,
    force_refresh: bool,
) -> Result<PageRenderJson, AppError> {
    let resolved = resolve_translate_config(state, manga_id).await;
    preflight_engine_ready(app, state, &resolved).await?;

    let cancel = state
        .ai_active_cancels
        .entry(chapter_url.to_owned())
        .or_default()
        .value()
        .clone();
    if cancel.is_cancelled() {
        return Err(AppError::Cancelled { code: "CANCELLED" });
    }

    let (bytes, _, _) = resolve_image_bytes(state, page_token).await?;
    let page_hash = page_hash_hex(&bytes);
    let cache_mode = if force_refresh {
        CacheMode::ForceRefresh
    } else {
        CacheMode::UseCache
    };

    if cache_mode == CacheMode::UseCache
        && let Ok(Some(cached_render)) = state
            .db
            .get_ai_translation_cache(
                &page_hash,
                &resolved.engine_key,
                &resolved.target_lang,
                &resolved.style_key,
            )
            .await
        && let Ok(parsed) = serde_json::from_str::<PageRenderJson>(&cached_render)
        && parsed.v == AI_PIPELINE_SCHEMA_VERSION
    {
        return Ok(parsed);
    }

    let _permit = state
        .ai_translate_semaphore
        .acquire()
        .await
        .map_err(|_| AppError::Cancelled { code: "CANCELLED" })?;
    if cancel.is_cancelled() {
        return Err(AppError::Cancelled { code: "CANCELLED" });
    }

    let extract_opts = ExtractOptions {
        source_lang: resolved.source_lang.clone(),
        reading_direction: resolved.reading_direction,
        sfx_mode: resolved.cfg.sfx_mode,
    };
    let dialogue = resolve_dialogue_with_cache(
        app,
        state,
        chapter_url,
        &page_hash,
        &bytes,
        &extract_opts,
        cache_mode,
    )
    .await?;

    if dialogue.items.is_empty() {
        return Ok(PageRenderJson {
            v: AI_PIPELINE_SCHEMA_VERSION,
            page_hash,
            engine: resolved.engine_key,
            src_lang: dialogue.src_lang,
            target_lang: resolved.target_lang,
            w: dialogue.w,
            h: dialogue.h,
            partial: false,
            fallback_used: false,
            layers: Vec::new(),
            glossary_warnings: Vec::new(),
        });
    }
    if dialogue
        .src_lang
        .eq_ignore_ascii_case(&resolved.target_lang)
    {
        return Err(AppError::Internal {
            message: format!("SAME_SOURCE_TARGET: {}", dialogue.src_lang),
        });
    }

    let compile_ctx = CompileDialogueContext {
        manga_id,
        chapter_url,
        page_hash: &page_hash,
        resolved: &resolved,
        dialogue: &dialogue,
        cancel: &cancel,
    };
    let result = translate_and_compile_dialogue(app, state, &compile_ctx).await;
    if let Err(ref err) = result
        && !matches!(err, AppError::Cancelled { .. })
    {
        record_ai_translate_diagnostic(state, "translate", &resolved.engine_key, err).await;
    }
    result
}

pub(crate) async fn cancel_webview_snapshot_translate(state: &AppState) {
    let mut guard = state.webview_translate_cancel.lock().await;
    if let Some(prev) = guard.take() {
        prev.cancel();
    }
}

async fn read_and_remove_webview_snapshot(
    app: &AppHandle,
    state: &AppState,
    image_path: &str,
) -> Result<Vec<u8>, AppError> {
    let base = ai_temp_dir(app, state);
    let raw = image_path.to_owned();
    tokio::task::spawn_blocking(move || -> Result<Vec<u8>, AppError> {
        let canonical = validate_snapshot_path_in_tmp(&base, &raw)?;
        let meta = std::fs::metadata(&canonical).map_err(|e| AppError::Internal {
            message: format!("SNAPSHOT_READ_FAILED: {e}"),
        })?;
        if meta.len() == 0 || meta.len() > MAX_WEBVIEW_SNAPSHOT_BYTES {
            let _ = std::fs::remove_file(&canonical);
            return Err(AppError::Internal {
                message: "INVALID_SNAPSHOT_SIZE".to_owned(),
            });
        }
        let bytes = std::fs::read(&canonical).map_err(|e| AppError::Internal {
            message: format!("SNAPSHOT_READ_FAILED: {e}"),
        });
        let _ = std::fs::remove_file(&canonical);
        bytes
    })
    .await
    .map_err(|e| AppError::Internal {
        message: format!("snapshot read worker failed: {e}"),
    })?
}

pub(crate) async fn translate_webview_snapshot(
    app: &AppHandle,
    state: &Arc<AppState>,
    manga_id: i64,
    chapter_url: &str,
    image_path: &str,
) -> Result<PageRenderJson, AppError> {
    let cancel = CancellationToken::new();
    {
        let mut guard = state.webview_translate_cancel.lock().await;
        if let Some(prev) = guard.replace(cancel.clone()) {
            prev.cancel();
        }
    }

    let bytes = read_and_remove_webview_snapshot(app, state, image_path).await?;
    if cancel.is_cancelled() {
        return Err(AppError::Cancelled { code: "CANCELLED" });
    }

    let resolved = resolve_translate_config(state, manga_id).await;
    preflight_engine_ready(app, state, &resolved).await?;
    if cancel.is_cancelled() {
        return Err(AppError::Cancelled { code: "CANCELLED" });
    }

    let page_hash = page_hash_hex(&bytes);
    if let Ok(Some(cached_render)) = state
        .db
        .get_ai_translation_cache(
            &page_hash,
            &resolved.engine_key,
            &resolved.target_lang,
            &resolved.style_key,
        )
        .await
        && let Ok(parsed) = serde_json::from_str::<PageRenderJson>(&cached_render)
        && parsed.v == AI_PIPELINE_SCHEMA_VERSION
    {
        return Ok(parsed);
    }

    let _permit = tokio::select! {
        biased;
        () = cancel.cancelled() => return Err(AppError::Cancelled { code: "CANCELLED" }),
        res = state.ai_translate_semaphore.acquire() => {
            res.map_err(|_| AppError::Cancelled { code: "CANCELLED" })?
        }
    };
    if cancel.is_cancelled() {
        return Err(AppError::Cancelled { code: "CANCELLED" });
    }

    let extract_opts = ExtractOptions {
        source_lang: resolved.source_lang.clone(),
        reading_direction: resolved.reading_direction,
        sfx_mode: resolved.cfg.sfx_mode,
    };
    let dialogue = resolve_dialogue_with_cache(
        app,
        state,
        chapter_url,
        &page_hash,
        &bytes,
        &extract_opts,
        CacheMode::UseCache,
    )
    .await?;
    if cancel.is_cancelled() {
        return Err(AppError::Cancelled { code: "CANCELLED" });
    }

    if dialogue.items.is_empty() {
        return Ok(PageRenderJson {
            v: AI_PIPELINE_SCHEMA_VERSION,
            page_hash,
            engine: resolved.engine_key,
            src_lang: dialogue.src_lang,
            target_lang: resolved.target_lang,
            w: dialogue.w,
            h: dialogue.h,
            partial: false,
            fallback_used: false,
            layers: Vec::new(),
            glossary_warnings: Vec::new(),
        });
    }
    if dialogue
        .src_lang
        .eq_ignore_ascii_case(&resolved.target_lang)
    {
        return Err(AppError::Internal {
            message: format!("SAME_SOURCE_TARGET: {}", dialogue.src_lang),
        });
    }

    let compile_ctx = CompileDialogueContext {
        manga_id,
        chapter_url,
        page_hash: &page_hash,
        resolved: &resolved,
        dialogue: &dialogue,
        cancel: &cancel,
    };
    let result = translate_and_compile_dialogue(app, state, &compile_ctx).await;
    if let Err(ref err) = result
        && !matches!(err, AppError::Cancelled { .. })
    {
        record_ai_translate_diagnostic(state, "webview_translate", &resolved.engine_key, err).await;
    }
    result
}

const MAX_PAGES_PER_BATCH: usize = 3;
const BATCH_PAGE_ID_STRIDE: u16 = 1000;

struct BatchPagePrepared {
    slot: usize,
    page_hash: String,
    dialogue: DialogueExtractJson,
}

struct BatchRenderMeta<'a> {
    partial: bool,
    fallback_used: bool,
    final_engine_label: &'a str,
}

async fn compile_and_cache_batch_page(
    state: &Arc<AppState>,
    resolved: &ResolvedTranslateConfig,
    prepared: &BatchPagePrepared,
    translated: &TranslatedDialogueJson,
    meta: &BatchRenderMeta<'_>,
) -> PageRenderJson {
    let rendered = compile_page_render_json(
        &prepared.dialogue,
        translated,
        &RenderCompileOptions {
            engine_label: meta.final_engine_label.to_owned(),
            target_lang: resolved.target_lang.clone(),
            font_scale_percent: resolved.cfg.font_scale_percent,
            partial: meta.partial,
            fallback_used: meta.fallback_used,
        },
    );
    let all_untranslated = !rendered.layers.is_empty()
        && rendered.layers.iter().all(|layer| {
            looks_untranslated_line(
                &layer.original,
                &layer.translated,
                &prepared.dialogue.src_lang,
                &resolved.target_lang,
            )
        });
    if !meta.partial
        && !all_untranslated
        && let Ok(serialized) = serde_json::to_string(&rendered)
    {
        let _ = state
            .db
            .upsert_ai_translation_cache(
                &prepared.page_hash,
                &resolved.engine_key,
                &resolved.target_lang,
                &resolved.style_key,
                &serialized,
            )
            .await;
    }
    rendered
}

fn split_merged_glossary_warnings(
    warnings: Vec<mangacore::ai_translate::glossary::GlossaryMissingWarning>,
    page_count: usize,
) -> Vec<Vec<mangacore::ai_translate::glossary::GlossaryMissingWarning>> {
    let mut per_page = vec![Vec::new(); page_count];
    for mut warn in warnings {
        let p_idx = usize::from(warn.bubble_id / BATCH_PAGE_ID_STRIDE);
        warn.bubble_id %= BATCH_PAGE_ID_STRIDE;
        if let Some(bucket) = per_page.get_mut(p_idx) {
            bucket.push(warn);
        }
    }
    per_page
}

async fn translate_merged_pages_once(
    app: &AppHandle,
    state: &Arc<AppState>,
    manga_id: i64,
    chapter_url: &str,
    resolved: &ResolvedTranslateConfig,
    pages: &[BatchPagePrepared],
    cancel: &CancellationToken,
) -> Result<Vec<(usize, PageRenderJson)>, AppError> {
    let mut merged_items = Vec::new();
    for (idx, p) in pages.iter().enumerate() {
        let offset = u16::try_from(idx)
            .unwrap_or(0)
            .saturating_mul(BATCH_PAGE_ID_STRIDE);
        for item in &p.dialogue.items {
            let mut shifted = item.clone();
            shifted.id = offset.saturating_add(item.id);
            merged_items.push(shifted);
        }
    }
    let first = &pages[0];
    let merged_dialogue = DialogueExtractJson {
        v: first.dialogue.v,
        page_hash: first.page_hash.clone(),
        w: first.dialogue.w,
        h: first.dialogue.h,
        src_lang: first.dialogue.src_lang.clone(),
        direction: first.dialogue.direction,
        items: merged_items,
    };
    let glossary_entries =
        run_ner_and_update_glossary(app, state, manga_id, &merged_dialogue).await;
    let page_glossary = select_page_glossary(&merged_dialogue, &glossary_entries);
    let prev_lines = if resolved.cfg.use_chapter_context {
        state
            .ai_chapter_prev_lines
            .get(chapter_url)
            .map(|r| r.value().clone())
            .unwrap_or_default()
    } else {
        Vec::new()
    };

    let (translated, partial, fallback_used, final_engine_label, merged_warnings) =
        execute_translation_with_glossary_verify(
            app,
            state,
            &VerifiedTranslateInput {
                cfg: &resolved.cfg,
                dialogue: &merged_dialogue,
                target_lang: &resolved.target_lang,
                page_glossary: &page_glossary,
                prev_lines: &prev_lines,
                cancel,
            },
        )
        .await?;

    if resolved.cfg.use_chapter_context && !translated.d.is_empty() {
        if state.ai_chapter_prev_lines.len() >= MAX_CHAPTER_CONTEXT_ENTRIES {
            state.ai_chapter_prev_lines.clear();
        }
        let tail: Vec<String> = translated
            .d
            .iter()
            .rev()
            .take(MAX_PREV_CONTEXT_LINES)
            .rev()
            .map(|l| l.t.clone())
            .collect();
        state
            .ai_chapter_prev_lines
            .insert(chapter_url.to_owned(), tail);
    }

    let mut per_page: Vec<Vec<TranslatedDialogueLine>> = vec![Vec::new(); pages.len()];
    for line in translated.d {
        let p_idx = usize::from(line.id / BATCH_PAGE_ID_STRIDE);
        let local_id = line.id % BATCH_PAGE_ID_STRIDE;
        if let Some(bucket) = per_page.get_mut(p_idx) {
            bucket.push(TranslatedDialogueLine {
                id: local_id,
                t: line.t,
            });
        }
    }

    let mut per_page_warnings = split_merged_glossary_warnings(merged_warnings, pages.len());
    let render_meta = BatchRenderMeta {
        partial,
        fallback_used,
        final_engine_label: &final_engine_label,
    };
    let mut out = Vec::with_capacity(pages.len());
    for (idx, p) in pages.iter().enumerate() {
        let page_trans = TranslatedDialogueJson {
            d: std::mem::take(&mut per_page[idx]),
        };
        let mut rendered =
            compile_and_cache_batch_page(state, resolved, p, &page_trans, &render_meta).await;
        attach_glossary_warnings(&mut rendered, std::mem::take(&mut per_page_warnings[idx]));
        out.push((p.slot, rendered));
    }
    Ok(out)
}

async fn resolve_batch_dialogues_parallel(
    app: &AppHandle,
    state: &Arc<AppState>,
    chapter_url: &str,
    pending: Vec<(usize, String, Vec<u8>)>,
    extract_opts: &ExtractOptions,
    cache_mode: CacheMode,
    cancel: &CancellationToken,
) -> Result<Vec<(usize, String, DialogueExtractJson)>, AppError> {
    let mut join_set: tokio::task::JoinSet<Result<(usize, String, DialogueExtractJson), AppError>> =
        tokio::task::JoinSet::new();
    for (slot, page_hash, bytes) in pending {
        let app_c = app.clone();
        let state_c = Arc::clone(state);
        let ch_c = chapter_url.to_owned();
        let opts_c = extract_opts.clone();
        join_set.spawn(async move {
            let dialogue = resolve_dialogue_with_cache(
                &app_c, &state_c, &ch_c, &page_hash, &bytes, &opts_c, cache_mode,
            )
            .await?;
            Ok((slot, page_hash, dialogue))
        });
    }
    let mut resolved_pages = Vec::new();
    loop {
        let next_res = tokio::select! {
            biased;
            () = cancel.cancelled() => {
                join_set.abort_all();
                return Err(AppError::Cancelled { code: "CANCELLED" });
            }
            item = join_set.join_next() => item,
        };
        let Some(joined) = next_res else {
            break;
        };
        match joined {
            Ok(Ok(page)) => resolved_pages.push(page),
            Ok(Err(err)) => {
                join_set.abort_all();
                return Err(err);
            }
            Err(join_err) => {
                join_set.abort_all();
                return Err(AppError::Internal {
                    message: format!("parallel ocr task failed: {join_err}"),
                });
            }
        }
    }
    resolved_pages.sort_by_key(|(slot, _, _)| *slot);
    Ok(resolved_pages)
}

#[expect(
    clippy::fn_params_excessive_bools,
    clippy::too_many_lines,
    reason = "maps Tauri IPC force_refresh boolean and coordinates multi-page batch cache, parallel OCR, and merged translation"
)]
pub(crate) async fn translate_manga_pages_batch(
    app: &AppHandle,
    state: &Arc<AppState>,
    manga_id: i64,
    chapter_url: &str,
    page_tokens: &[String],
    force_refresh: bool,
) -> Result<Vec<PageRenderJson>, AppError> {
    let tokens: Vec<&String> = page_tokens.iter().take(MAX_PAGES_PER_BATCH).collect();
    if tokens.is_empty() {
        return Ok(Vec::new());
    }
    if tokens.len() == 1 {
        let single =
            translate_manga_page(app, state, manga_id, chapter_url, tokens[0], force_refresh)
                .await?;
        return Ok(vec![single]);
    }

    let resolved = resolve_translate_config(state, manga_id).await;
    preflight_engine_ready(app, state, &resolved).await?;
    let cancel = state
        .ai_active_cancels
        .entry(chapter_url.to_owned())
        .or_default()
        .value()
        .clone();
    if cancel.is_cancelled() {
        return Err(AppError::Cancelled { code: "CANCELLED" });
    }

    let cache_mode = if force_refresh {
        CacheMode::ForceRefresh
    } else {
        CacheMode::UseCache
    };
    let mut results: Vec<Option<PageRenderJson>> = vec![None; tokens.len()];
    let mut pending: Vec<(usize, String, Vec<u8>)> = Vec::new();
    for (slot, tok) in tokens.iter().enumerate() {
        let (bytes, _, _) = resolve_image_bytes(state, tok).await?;
        let page_hash = page_hash_hex(&bytes);
        if cache_mode == CacheMode::UseCache
            && let Ok(Some(cached_render)) = state
                .db
                .get_ai_translation_cache(
                    &page_hash,
                    &resolved.engine_key,
                    &resolved.target_lang,
                    &resolved.style_key,
                )
                .await
            && let Ok(parsed) = serde_json::from_str::<PageRenderJson>(&cached_render)
            && parsed.v == AI_PIPELINE_SCHEMA_VERSION
        {
            results[slot] = Some(parsed);
            continue;
        }
        pending.push((slot, page_hash, bytes));
    }

    if pending.is_empty() {
        return Ok(results.into_iter().flatten().collect());
    }

    let _permit = state
        .ai_translate_semaphore
        .acquire()
        .await
        .map_err(|_| AppError::Cancelled { code: "CANCELLED" })?;
    if cancel.is_cancelled() {
        return Err(AppError::Cancelled { code: "CANCELLED" });
    }

    let extract_opts = ExtractOptions {
        source_lang: resolved.source_lang.clone(),
        reading_direction: resolved.reading_direction,
        sfx_mode: resolved.cfg.sfx_mode,
    };
    let resolved_dialogues = resolve_batch_dialogues_parallel(
        app,
        state,
        chapter_url,
        pending,
        &extract_opts,
        cache_mode,
        &cancel,
    )
    .await?;
    let mut to_translate: Vec<BatchPagePrepared> = Vec::new();
    for (slot, page_hash, dialogue) in resolved_dialogues {
        if dialogue.items.is_empty()
            || dialogue
                .src_lang
                .eq_ignore_ascii_case(&resolved.target_lang)
        {
            results[slot] = Some(PageRenderJson {
                v: AI_PIPELINE_SCHEMA_VERSION,
                page_hash,
                engine: resolved.engine_key.clone(),
                src_lang: dialogue.src_lang,
                target_lang: resolved.target_lang.clone(),
                w: dialogue.w,
                h: dialogue.h,
                partial: false,
                fallback_used: false,
                layers: Vec::new(),
                glossary_warnings: Vec::new(),
            });
            continue;
        }
        to_translate.push(BatchPagePrepared {
            slot,
            page_hash,
            dialogue,
        });
    }

    if !to_translate.is_empty() {
        let same_lang = to_translate
            .iter()
            .all(|p| p.dialogue.src_lang == to_translate[0].dialogue.src_lang);
        let can_merge = same_lang && to_translate.len() >= 2;
        if can_merge {
            match translate_merged_pages_once(
                app,
                state,
                manga_id,
                chapter_url,
                &resolved,
                &to_translate,
                &cancel,
            )
            .await
            {
                Ok(rendered_list) => {
                    for (slot, r) in rendered_list {
                        results[slot] = Some(r);
                    }
                }
                Err(err) => {
                    if !matches!(err, AppError::Cancelled { .. }) {
                        record_ai_translate_diagnostic(
                            state,
                            "translate_batch",
                            &resolved.engine_key,
                            &err,
                        )
                        .await;
                    }
                    return Err(err);
                }
            }
        } else {
            for p in &to_translate {
                let compile_ctx = CompileDialogueContext {
                    manga_id,
                    chapter_url,
                    page_hash: &p.page_hash,
                    resolved: &resolved,
                    dialogue: &p.dialogue,
                    cancel: &cancel,
                };
                match translate_and_compile_dialogue(app, state, &compile_ctx).await {
                    Ok(rendered) => {
                        results[p.slot] = Some(rendered);
                    }
                    Err(err) => {
                        if !matches!(err, AppError::Cancelled { .. }) {
                            record_ai_translate_diagnostic(
                                state,
                                "translate",
                                &resolved.engine_key,
                                &err,
                            )
                            .await;
                        }
                        return Err(err);
                    }
                }
            }
        }
    }

    Ok(results.into_iter().flatten().collect())
}

pub(crate) fn cancel_ai_translation_jobs(
    app: &AppHandle,
    state: &AppState,
    chapter_url: Option<&str>,
) {
    if let Some(ch) = chapter_url {
        if let Some((_, tok)) = state.ai_active_cancels.remove(ch) {
            tok.cancel();
            let app_handle = app.clone();
            std::mem::drop(tokio::task::spawn_blocking(move || {
                android_ai::cancel_local_nmt(&app_handle);
            }));
        }
    } else {
        let keys: Vec<String> = state
            .ai_active_cancels
            .iter()
            .map(|e| e.key().clone())
            .collect();
        for k in keys {
            if let Some((_, tok)) = state.ai_active_cancels.remove(&k) {
                tok.cancel();
            }
        }
        state.ai_chapter_scripts.clear();
        state.ai_chapter_prev_lines.clear();
        let app_handle = app.clone();
        std::mem::drop(tokio::task::spawn_blocking(move || {
            android_ai::release_ai_resources(&app_handle);
        }));
    }
}

pub(crate) async fn bake_translated_page_image(
    app: &AppHandle,
    state: &AppState,
    page_token: &str,
    render_json: &PageRenderJson,
    manga_title: Option<&str>,
    page_index: Option<u32>,
) -> Result<SavedImageOutcome, AppError> {
    let (bytes, _, _) = resolve_image_bytes(state, page_token).await?;
    let src_tmp = write_temp_image(app, state, &bytes, "bake_src").await?;
    let out_tmp = src_tmp.with_extension("webp");
    let render_str = serde_json::to_string(render_json).map_err(|e| AppError::Internal {
        message: format!("failed to serialize render json: {e}"),
    })?;
    let app_handle = app.clone();
    let src_for_bake = src_tmp.clone();
    let out_for_bake = out_tmp.clone();
    let bake_res = tokio::task::spawn_blocking(move || {
        android_ai::bake_translated_image(&app_handle, &src_for_bake, &render_str, &out_for_bake)
    })
    .await
    .map_err(|e| AppError::Internal {
        message: format!("bake worker failed: {e}"),
    })?;
    let _ = tokio::fs::remove_file(&src_tmp).await;
    let baked = bake_res?;

    let slug: String = manga_title
        .unwrap_or("rtmaga")
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() {
                c.to_ascii_lowercase()
            } else {
                '_'
            }
        })
        .take(36)
        .collect();
    let page_num = page_index.map_or(1, |idx| idx.saturating_add(1));
    let ts = crate::repo::now_unix_secs();
    let file_name = format!("{slug}_translated_p{page_num:03}_{ts}.webp");
    let app_for_save = app.clone();
    let out_for_save = out_tmp.clone();
    let file_name_save = file_name.clone();
    let saved = tokio::task::spawn_blocking(move || {
        crate::android_env::save_image_to_gallery(
            &app_for_save,
            &out_for_save,
            &file_name_save,
            "image/webp",
        )
    })
    .await
    .map_err(|e| AppError::Internal {
        message: format!("gallery save worker failed: {e}"),
    })?;
    let _ = tokio::fs::remove_file(&out_tmp).await;
    let reply = saved?;

    Ok(SavedImageOutcome {
        saved_path: reply.saved_path,
        file_name,
        bytes: baked.bytes,
    })
}

pub(crate) async fn get_ai_translation_capabilities(
    app: &AppHandle,
    state: &AppState,
) -> Result<AiCapabilitiesView, AppError> {
    let app_handle = app.clone();
    let native =
        tokio::task::spawn_blocking(move || android_ai::check_ai_capabilities(&app_handle))
            .await
            .map_err(|e| AppError::Internal {
                message: format!("capability check worker failed: {e}"),
            })??;
    state.set_cached_nmt_packs(native.downloaded_nmt_packs.clone());
    state.set_cached_ner_tokenizer_path(
        native
            .ner_model_ready
            .then_some(native.ner_tokenizer_path)
            .flatten()
            .map(PathBuf::from),
    );
    let settings = state.current_settings().await;
    let slm_ep = settings.ai_translation.local_slm_endpoint;
    let slm_path = settings.ai_translation.local_slm_model_path;
    let active_ocr = if native.active_ocr_engine.trim().is_empty() {
        if native.downloaded_ocr_packs.iter().any(|p| p == "core") {
            "ppocr_v6".to_owned()
        } else {
            "mlkit".to_owned()
        }
    } else {
        native.active_ocr_engine
    };
    let nmt_phase = if native.nmt_download_phase.trim().is_empty() {
        "idle".to_owned()
    } else {
        native.nmt_download_phase
    };
    Ok(AiCapabilitiesView {
        gms_available: native.gms_available,
        downloaded_nmt_packs: native.downloaded_nmt_packs,
        downloading_nmt_pack_id: native.downloading_nmt_pack_id,
        nmt_download_phase: nmt_phase,
        nmt_download_progress: native.nmt_download_progress,
        nmt_downloaded_bytes: native.nmt_downloaded_bytes,
        nmt_total_bytes: native.nmt_total_bytes,
        nmt_download_error: native.nmt_download_error,
        device_total_ram_mb: native.device_total_ram_mb,
        available_storage_mb: native.available_storage_mb,
        downloaded_ocr_packs: native.downloaded_ocr_packs,
        active_ocr_engine: active_ocr,
        ner_model_ready: native.ner_model_ready,
        local_slm_ready: slm_ep.is_some(),
        local_slm_path: slm_path,
        local_slm_endpoint: slm_ep,
    })
}

pub(crate) async fn manage_local_ner_model(
    app: &AppHandle,
    state: &AppState,
    action: LocalModelAction,
) -> Result<LocalNerModelStatus, AppError> {
    let settings = state.current_settings().await;
    let wifi_only =
        settings.ai_translation.model_download_network == ModelDownloadNetwork::WifiOnly;
    let action_str = match action {
        LocalModelAction::List | LocalModelAction::Cancel => "list",
        LocalModelAction::Download => "download",
        LocalModelAction::Delete => "delete",
    }
    .to_owned();
    let app_handle = app.clone();
    let (ready, tok_path) = tokio::task::spawn_blocking(move || {
        android_ai::manage_local_ner_model(&app_handle, &action_str, wifi_only)
    })
    .await
    .map_err(|e| AppError::Internal {
        message: format!("local ner manager worker failed: {e}"),
    })??;
    if action == LocalModelAction::Delete {
        state.clear_ner_tokenizer();
    } else {
        state.set_cached_ner_tokenizer_path(ready.then_some(tok_path).flatten().map(PathBuf::from));
    }
    Ok(LocalNerModelStatus { ready })
}

pub(crate) async fn manage_local_ocr_model(
    app: &AppHandle,
    state: &AppState,
    action: LocalModelAction,
    pack_id: Option<&str>,
) -> Result<LocalOcrModelsStatus, AppError> {
    let settings = state.current_settings().await;
    let wifi_only =
        settings.ai_translation.model_download_network == ModelDownloadNetwork::WifiOnly;
    let action_str = match action {
        LocalModelAction::List | LocalModelAction::Cancel => "list",
        LocalModelAction::Download => "download",
        LocalModelAction::Delete => "delete",
    }
    .to_owned();
    let pack = pack_id
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or("core")
        .to_owned();
    let app_handle = app.clone();
    let (packs, active_engine) = tokio::task::spawn_blocking(move || {
        android_ai::manage_local_ocr_model(&app_handle, &action_str, &pack, wifi_only)
    })
    .await
    .map_err(|e| AppError::Internal {
        message: format!("local ocr manager worker failed: {e}"),
    })??;
    if action != LocalModelAction::List {
        state.ai_chapter_scripts.clear();
        let _ = state.db.clear_ai_translation_cache().await;
    }
    Ok(LocalOcrModelsStatus {
        downloaded_packs: packs,
        active_ocr_engine: active_engine,
    })
}

pub(crate) async fn manage_local_nmt_model(
    app: &AppHandle,
    state: &AppState,
    action: LocalModelAction,
    pack_id: Option<&str>,
) -> Result<LocalNmtModelsStatus, AppError> {
    let settings = state.current_settings().await;
    let wifi_only =
        settings.ai_translation.model_download_network == ModelDownloadNetwork::WifiOnly;
    let action_str = match action {
        LocalModelAction::List => "list",
        LocalModelAction::Download => "download",
        LocalModelAction::Cancel => "cancel",
        LocalModelAction::Delete => "delete",
    }
    .to_owned();
    let normalized_pack = match action {
        LocalModelAction::Download | LocalModelAction::Delete => {
            let raw = pack_id.unwrap_or("").trim();
            let Some(valid) = parse_local_nmt_pack_id(raw) else {
                return Err(AppError::Internal {
                    message: format!("UNSUPPORTED_LOCAL_NMT_PACK: {raw}"),
                });
            };
            valid.to_owned()
        }
        LocalModelAction::Cancel => pack_id
            .and_then(parse_local_nmt_pack_id)
            .unwrap_or("")
            .to_owned(),
        LocalModelAction::List => String::new(),
    };
    let app_handle = app.clone();
    let reply = tokio::task::spawn_blocking(move || {
        android_ai::manage_local_nmt_model(&app_handle, &action_str, &normalized_pack, wifi_only)
    })
    .await
    .map_err(|e| AppError::Internal {
        message: format!("local nmt manager worker failed: {e}"),
    })??;
    state.set_cached_nmt_packs(reply.downloaded_packs.clone());
    let phase = if reply.phase.trim().is_empty() {
        "idle".to_owned()
    } else {
        reply.phase
    };
    Ok(LocalNmtModelsStatus {
        downloaded_packs: reply.downloaded_packs,
        downloading_pack_id: reply.downloading_pack_id,
        phase,
        progress_percent: reply.progress_percent,
        downloaded_bytes: reply.downloaded_bytes,
        total_bytes: reply.total_bytes,
        error: reply.error,
        device_total_ram_mb: reply.device_total_ram_mb,
        available_storage_mb: reply.available_storage_mb,
    })
}

pub(crate) async fn manage_local_slm_model(
    state: &AppState,
    action: LocalSlmAction,
    endpoint_or_path: Option<&str>,
) -> Result<LocalSlmStatus, AppError> {
    let mut settings = state.current_settings().await;
    match action {
        LocalSlmAction::Status => {}
        LocalSlmAction::SetEndpoint => {
            let clean = endpoint_or_path.map(str::trim).filter(|s| !s.is_empty());
            if let Some(ep) = clean {
                let parsed = url::Url::parse(ep).map_err(|e| AppError::Internal {
                    message: format!("invalid local SLM endpoint: {e}"),
                })?;
                let host = parsed.host_str().unwrap_or("");
                if host != "127.0.0.1" && host != "localhost" {
                    return Err(AppError::Internal {
                        message: "local SLM endpoint must target 127.0.0.1 or localhost".to_owned(),
                    });
                }
                settings.ai_translation.local_slm_endpoint = Some(parsed.to_string());
            } else {
                settings.ai_translation.local_slm_endpoint = None;
            }
            let sanitized = settings.sanitized();
            state.db.save_settings(&sanitized).await?;
            *state.settings.write().await = sanitized;
        }
        LocalSlmAction::Delete => {
            settings.ai_translation.local_slm_endpoint = None;
            settings.ai_translation.local_slm_model_path = None;
            let sanitized = settings.sanitized();
            state.db.save_settings(&sanitized).await?;
            *state.settings.write().await = sanitized;
        }
    }
    let current = state.current_settings().await.ai_translation;
    Ok(LocalSlmStatus {
        ready: current.local_slm_endpoint.is_some(),
        endpoint: current.local_slm_endpoint,
        model_path: current.local_slm_model_path,
        detail: "zero-apk-weight local SLM mode".to_owned(),
    })
}

pub(crate) async fn fetch_ai_provider_models(
    state: &AppState,
    provider: TranslationEngineKind,
    api_key_override: Option<&str>,
) -> Result<ProviderModelsResult, AppError> {
    let settings = state.current_settings().await;
    let cfg = settings.ai_translation;
    let (_, stored_key) = active_model_and_key(&cfg, provider);
    let key = api_key_override
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .or(stored_key)
        .unwrap_or("");
    if key.trim().is_empty() {
        return Err(AppError::Internal {
            message: "INVALID_API_KEY: api key is empty".to_owned(),
        });
    }
    let presets = recommended_presets(provider).to_vec();
    let client = state.url_manga_client()?;
    let cancel = CancellationToken::new();
    let live_models = match fetch_provider_models(
        &client,
        provider,
        key,
        debug_endpoint_override(&cfg),
        &cancel,
    )
    .await
    .map_err(|e| map_ai_err(&e))
    {
        Ok(models) => models,
        Err(err) => {
            record_ai_translate_diagnostic(state, "fetch_models", provider.as_storage_str(), &err)
                .await;
            return Err(err);
        }
    };
    Ok(ProviderModelsResult {
        provider,
        presets,
        live_models,
        key_valid: true,
    })
}

pub(crate) async fn manage_ai_manga_glossary(
    state: &AppState,
    action: GlossaryAction,
    manga_id: i64,
    input: GlossaryManageInput<'_>,
) -> Result<Vec<GlossaryEntry>, AppError> {
    match action {
        GlossaryAction::List => {}
        GlossaryAction::Upsert => {
            let src = input.term_src.map_or("", str::trim);
            if !src.is_empty() {
                let existing_rows = state.db.list_ai_manga_glossary_entries(manga_id).await?;
                let existing = existing_rows.iter().find(|e| e.source == src);
                let lock_state = match input.locked {
                    Some(true) => GlossaryLockState::Locked,
                    Some(false) => GlossaryLockState::Unlocked,
                    None => GlossaryLockState::Preserve,
                };
                let series_id = manga_id.to_string();
                let aliases = input
                    .aliases
                    .unwrap_or_else(|| existing.map(|e| e.aliases.clone()).unwrap_or_default());
                let reading = input
                    .reading
                    .map(str::to_owned)
                    .or_else(|| existing.and_then(|e| e.reading.clone()));
                let entity_type = input
                    .entity_type
                    .or_else(|| existing.map(|e| e.entity_type))
                    .unwrap_or_default();
                if let Some(entry) = apply_user_glossary_edit(
                    existing,
                    UserGlossaryEdit {
                        series_id: &series_id,
                        source: src,
                        aliases,
                        reading,
                        target: input.term_dst.map(str::to_owned),
                        entity_type,
                        lock_state,
                    },
                ) {
                    state
                        .db
                        .upsert_ai_manga_glossary_entry(manga_id, &entry)
                        .await?;
                }
            }
        }
        GlossaryAction::SetLocked => {
            let src = input.term_src.map_or("", str::trim);
            if !src.is_empty()
                && let Some(locked) = input.locked
            {
                let lock_state = if locked {
                    GlossaryLockState::Locked
                } else {
                    GlossaryLockState::Unlocked
                };
                state
                    .db
                    .set_ai_manga_glossary_locked(manga_id, src, lock_state)
                    .await?;
            }
        }
        GlossaryAction::Delete => {
            let src = input.term_src.map_or("", str::trim);
            if !src.is_empty() {
                state.db.delete_ai_manga_glossary(manga_id, src).await?;
            }
        }
    }
    state.db.list_ai_manga_glossary_entries(manga_id).await
}

pub(crate) async fn set_manga_translation_prefs(
    state: &AppState,
    manga_id: i64,
    source_lang: &str,
    target_lang: Option<&str>,
    reading_direction: ReadingDirection,
) -> Result<MangaTranslationPrefsView, AppError> {
    let clean_src = if source_lang.trim().is_empty() {
        "auto"
    } else {
        source_lang.trim()
    };
    let clean_dst = target_lang.map(str::trim).filter(|s| !s.is_empty());
    state
        .db
        .upsert_ai_manga_prefs(
            manga_id,
            clean_src,
            clean_dst,
            reading_direction_to_str(reading_direction),
        )
        .await?;
    Ok(MangaTranslationPrefsView {
        manga_id,
        source_lang: clean_src.to_owned(),
        target_lang: clean_dst.map(str::to_owned),
        reading_direction,
    })
}

pub(crate) async fn clear_ai_translation_cache(
    app: &AppHandle,
    state: &AppState,
) -> Result<u64, AppError> {
    state.ai_chapter_scripts.clear();
    state.ai_chapter_prev_lines.clear();
    state.clear_ner_tokenizer();
    cleanup_ai_temp_dir(app, state).await;
    let app_handle = app.clone();
    std::mem::drop(tokio::task::spawn_blocking(move || {
        android_ai::release_ai_resources(&app_handle);
    }));
    state.db.clear_ai_translation_cache().await
}
