use std::path::Path;

use mangacore::ai_translate::ner::TokenPrediction;
use serde::{Deserialize, Serialize};
use tauri::plugin::{Builder as PluginBuilder, PluginHandle, TauriPlugin};
use tauri::{AppHandle, Manager, Runtime};

use crate::error::AppError;

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub(crate) struct AndroidAiCapabilities {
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
    pub ner_tokenizer_path: Option<String>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub(crate) struct LocalNmtManageReply {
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

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub(crate) struct BakedImageReply {
    pub bytes: u64,
    pub path: String,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct OcrReply {
    ocr_json: String,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct LocalNmtReply {
    raw_output: String,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct ManageOcrReply {
    downloaded_packs: Vec<String>,
    active_ocr_engine: String,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct ManageNerReply {
    ready: bool,
    tokenizer_path: Option<String>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct RunNerReply {
    predictions_json: String,
}

#[derive(Debug, Deserialize)]
struct NerPredictionsPayload {
    predictions: Vec<Vec<(usize, f32)>>,
}

struct AiTranslateState<R: Runtime>(PluginHandle<R>);

pub(crate) fn init_plugin<R: Runtime>() -> TauriPlugin<R> {
    PluginBuilder::new("ai_translate")
        .setup(|app, api| {
            let handle = api.register_android_plugin("com.rtmaga.reader", "AiTranslatePlugin")?;
            app.manage(AiTranslateState(handle));
            Ok(())
        })
        .build()
}

pub(crate) fn release_ai_resources(app: &AppHandle) {
    if let Some(state) = app.try_state::<AiTranslateState<tauri::Wry>>() {
        let _: Result<serde_json::Value, _> = state
            .0
            .run_mobile_plugin("releaseAiResources", serde_json::json!({}));
    }
}

pub(crate) fn cancel_local_nmt(app: &AppHandle) {
    if let Some(state) = app.try_state::<AiTranslateState<tauri::Wry>>() {
        let _: Result<serde_json::Value, _> = state
            .0
            .run_mobile_plugin("cancelLocalNmt", serde_json::json!({}));
    }
}

pub(crate) fn check_ai_capabilities(app: &AppHandle) -> Result<AndroidAiCapabilities, AppError> {
    let state = app.state::<AiTranslateState<tauri::Wry>>();
    state
        .0
        .run_mobile_plugin("checkAiCapabilities", serde_json::json!({}))
        .map_err(|e| AppError::Internal {
            message: format!("failed to check AI capabilities: {e}"),
        })
}

pub(crate) fn run_ocr(
    app: &AppHandle,
    image_path: &Path,
    script_hint: &str,
) -> Result<String, AppError> {
    let state = app.state::<AiTranslateState<tauri::Wry>>();
    let reply: OcrReply = state
        .0
        .run_mobile_plugin(
            "runOcr",
            serde_json::json!({
                "imagePath": image_path.to_string_lossy(),
                "scriptHint": script_hint,
            }),
        )
        .map_err(|e| AppError::Internal {
            message: e.to_string(),
        })?;
    Ok(reply.ocr_json)
}

pub(crate) fn translate_local_nmt(
    app: &AppHandle,
    pack_id: &str,
    src_lang: &str,
    dst_lang: &str,
    system_prompt: &str,
    user_payload: &str,
    max_tokens: u32,
) -> Result<String, AppError> {
    let state = app.state::<AiTranslateState<tauri::Wry>>();
    let reply: LocalNmtReply = state
        .0
        .run_mobile_plugin(
            "translateLocalNmt",
            serde_json::json!({
                "packId": pack_id,
                "srcLang": src_lang,
                "dstLang": dst_lang,
                "systemPrompt": system_prompt,
                "userPayload": user_payload,
                "maxTokens": max_tokens,
            }),
        )
        .map_err(|e| AppError::Internal {
            message: e.to_string(),
        })?;
    Ok(reply.raw_output)
}

#[expect(
    clippy::fn_params_excessive_bools,
    reason = "mirrors Android ManageLocalNmtArgs wifiOnly flag"
)]
pub(crate) fn manage_local_nmt_model(
    app: &AppHandle,
    action: &str,
    pack_id: &str,
    wifi_only: bool,
) -> Result<LocalNmtManageReply, AppError> {
    let state = app.state::<AiTranslateState<tauri::Wry>>();
    state
        .0
        .run_mobile_plugin(
            "manageLocalNmtModel",
            serde_json::json!({
                "action": action,
                "packId": pack_id,
                "wifiOnly": wifi_only,
            }),
        )
        .map_err(|e| AppError::Internal {
            message: e.to_string(),
        })
}

#[expect(
    clippy::fn_params_excessive_bools,
    reason = "mirrors Android ManageLocalOcrArgs wifiOnly flag"
)]
pub(crate) fn manage_local_ocr_model(
    app: &AppHandle,
    action: &str,
    pack_id: &str,
    wifi_only: bool,
) -> Result<(Vec<String>, String), AppError> {
    let state = app.state::<AiTranslateState<tauri::Wry>>();
    let reply: ManageOcrReply = state
        .0
        .run_mobile_plugin(
            "manageLocalOcrModel",
            serde_json::json!({
                "action": action,
                "packId": pack_id,
                "wifiOnly": wifi_only,
            }),
        )
        .map_err(|e| AppError::Internal {
            message: e.to_string(),
        })?;
    Ok((reply.downloaded_packs, reply.active_ocr_engine))
}

pub(crate) fn bake_translated_image(
    app: &AppHandle,
    image_path: &Path,
    render_json: &str,
    out_path: &Path,
) -> Result<BakedImageReply, AppError> {
    let state = app.state::<AiTranslateState<tauri::Wry>>();
    state
        .0
        .run_mobile_plugin(
            "bakeTranslatedImage",
            serde_json::json!({
                "imagePath": image_path.to_string_lossy(),
                "renderJson": render_json,
                "outPath": out_path.to_string_lossy(),
            }),
        )
        .map_err(|e| AppError::Internal {
            message: e.to_string(),
        })
}

#[expect(
    clippy::fn_params_excessive_bools,
    reason = "mirrors Android ManageLocalNerArgs wifiOnly flag"
)]
pub(crate) fn manage_local_ner_model(
    app: &AppHandle,
    action: &str,
    wifi_only: bool,
) -> Result<(bool, Option<String>), AppError> {
    let state = app.state::<AiTranslateState<tauri::Wry>>();
    let reply: ManageNerReply = state
        .0
        .run_mobile_plugin(
            "manageLocalNerModel",
            serde_json::json!({
                "action": action,
                "wifiOnly": wifi_only,
            }),
        )
        .map_err(|e| AppError::Internal {
            message: e.to_string(),
        })?;
    Ok((reply.ready, reply.tokenizer_path))
}

pub(crate) fn run_ner_inference(
    app: &AppHandle,
    input_ids_flat: &[i64],
    attention_mask_flat: &[i64],
    batch_size: usize,
    seq_len: usize,
) -> Result<Vec<Vec<TokenPrediction>>, AppError> {
    let input_ids_json = serde_json::to_string(input_ids_flat).map_err(|e| AppError::Internal {
        message: format!("failed to serialize ner input_ids: {e}"),
    })?;
    let attention_mask_json =
        serde_json::to_string(attention_mask_flat).map_err(|e| AppError::Internal {
            message: format!("failed to serialize ner attention_mask: {e}"),
        })?;
    let state = app.state::<AiTranslateState<tauri::Wry>>();
    let reply: RunNerReply = state
        .0
        .run_mobile_plugin(
            "runNerInference",
            serde_json::json!({
                "inputIdsJson": input_ids_json,
                "attentionMaskJson": attention_mask_json,
                "batchSize": batch_size,
                "seqLen": seq_len,
            }),
        )
        .map_err(|e| AppError::Internal {
            message: e.to_string(),
        })?;
    let parsed: NerPredictionsPayload =
        serde_json::from_str(&reply.predictions_json).map_err(|e| AppError::Internal {
            message: format!("INVALID_NER_RESPONSE: {e}"),
        })?;
    Ok(parsed
        .predictions
        .into_iter()
        .map(|seq| {
            seq.into_iter()
                .map(|(label_id, score)| TokenPrediction { label_id, score })
                .collect()
        })
        .collect())
}
