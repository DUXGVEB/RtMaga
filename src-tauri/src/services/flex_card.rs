// Copyright (c) 2025-2026 RtMaga (DUXGVEB). Source-available, not Open Source.
// See LICENSE and COPYRIGHT.md in the repository root for permitted uses and restrictions.

//! Manga Flex Share Card backend service: native PNG media save (Windows save dialog / Pictures
//! fallback, Android `MediaStore` via `FlexSharePlugin`), native clipboard image handoff
//! (Windows `arboard`, Android `FileProvider` URI), and Android share-sheet intent dispatch.

#[cfg(not(target_os = "android"))]
use std::borrow::Cow;
use std::path::Path;
#[cfg(target_os = "android")]
use std::path::PathBuf;

use base64::Engine as _;
use base64::engine::general_purpose::STANDARD as BASE64_STANDARD;
use serde::{Deserialize, Serialize};
use tauri::AppHandle;
#[cfg(not(target_os = "android"))]
use tauri::Manager;
use tauri::ipc::{InvokeBody, Request};

use crate::error::AppError;

/// Hard ceiling for encoded PNG media payloads saved or copied to clipboard (64 MiB).
const MAX_MEDIA_PAYLOAD_BYTES: usize = 64 * 1024 * 1024;

/// Hard ceiling for metadata JSON header inside raw binary IPC media envelopes.
const MAX_ENVELOPE_META_BYTES: usize = 16 * 1024;

/// PNG 8-byte magic header.
const PNG_MAGIC: [u8; 8] = [0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A];

/// Verified media format supported by Flex Card save, share & clipboard actions.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub(crate) enum FlexMediaKind {
    Png,
}

impl FlexMediaKind {
    /// Canonical lowercase file extension without leading dot.
    pub(crate) const fn extension(self) -> &'static str {
        match self {
            Self::Png => "png",
        }
    }

    /// Canonical MIME type.
    pub(crate) const fn mime_type(self) -> &'static str {
        match self {
            Self::Png => "image/png",
        }
    }
}

/// Validated binary media payload for native Save, Share or Copy-to-Clipboard.
#[derive(Debug, Clone)]
pub(crate) struct FlexMediaInput {
    pub file_name: String,
    pub kind: FlexMediaKind,
    pub bytes: Vec<u8>,
}

/// Result returned after saving a Flex Card PNG to user storage.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct FlexCardMediaSaveResult {
    pub saved: bool,
    pub cancelled: bool,
    pub file_name: String,
    pub saved_path: Option<String>,
    pub uri: Option<String>,
    pub bytes: usize,
}

/// Result returned after copying a Flex Card PNG to the OS clipboard.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct FlexCardClipboardResult {
    pub copied: bool,
    pub mime_type: String,
    pub mode: String,
    pub bytes: usize,
}

/// Result returned after sharing a Flex Card PNG via native OS share sheet or fallback.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct FlexCardShareResult {
    pub shared: bool,
    pub mime_type: String,
    pub mode: String,
    pub bytes: usize,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct FlexMediaMetaHeader {
    file_name: String,
    #[serde(default)]
    mime_type: String,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct FlexMediaJsonPayload {
    file_name: String,
    #[serde(default)]
    mime_type: String,
    data_base64: String,
}

/// RAII cleanup guard that deletes a temporary cache file on drop unless disarmed.
#[cfg(target_os = "android")]
#[derive(Debug)]
struct TempMediaGuard {
    path: PathBuf,
    armed: bool,
}

#[cfg(target_os = "android")]
impl TempMediaGuard {
    fn new(path: PathBuf) -> Self {
        Self { path, armed: true }
    }
}

#[cfg(target_os = "android")]
impl Drop for TempMediaGuard {
    fn drop(&mut self) {
        if self.armed {
            let _ = std::fs::remove_file(&self.path);
        }
    }
}

/// Validates PNG magic bytes and payload size limits.
///
/// # Errors
///
/// Returns [`AppError::InvalidImageFormat`] if the payload is empty, oversized, or not a valid PNG
/// image stream.
pub(crate) fn validate_flex_media_bytes(
    bytes: &[u8],
    declared_mime: &str,
) -> Result<FlexMediaKind, AppError> {
    if bytes.is_empty() {
        return Err(AppError::InvalidImageFormat {
            message: "Flex Card media payload is empty".to_owned(),
        });
    }
    if bytes.len() > MAX_MEDIA_PAYLOAD_BYTES {
        return Err(AppError::InvalidImageFormat {
            message: "Flex Card media payload exceeds 64 MiB limit".to_owned(),
        });
    }

    let kind = if bytes.len() >= PNG_MAGIC.len() && bytes[..PNG_MAGIC.len()] == PNG_MAGIC {
        FlexMediaKind::Png
    } else {
        return Err(AppError::InvalidImageFormat {
            message: "Flex Card media must be a valid PNG image".to_owned(),
        });
    };

    let norm_mime = declared_mime.trim().to_ascii_lowercase();
    if !norm_mime.is_empty() && norm_mime != kind.mime_type() {
        return Err(AppError::InvalidImageFormat {
            message: format!(
                "declared MIME '{norm_mime}' does not match verified payload '{}'",
                kind.mime_type()
            ),
        });
    }

    Ok(kind)
}

/// Sanitizes a requested Flex Card filename, stripping traversal/illegal characters and enforcing
/// the verified `.png` extension.
pub(crate) fn sanitize_flex_filename(raw: &str, kind: FlexMediaKind) -> String {
    let base_name = Path::new(raw)
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("");
    let stem = base_name
        .strip_suffix(".png")
        .or_else(|| base_name.strip_suffix(".PNG"))
        .unwrap_or(base_name);

    let mut clean = String::with_capacity(stem.len().min(64) + 8);
    let mut last_sep = false;
    for ch in stem.chars() {
        if clean.len() >= 64 {
            break;
        }
        if ch.is_ascii_alphanumeric() || ch == '-' || ch == '_' {
            clean.push(ch);
            last_sep = false;
        } else if (ch.is_ascii_whitespace() || ch == '.') && !clean.is_empty() && !last_sep {
            clean.push('_');
            last_sep = true;
        }
    }
    let trimmed = clean.trim_matches(['_', '-', '.']);
    let final_stem = if trimmed.is_empty() {
        "rtmaga_flex_card"
    } else {
        trimmed
    };
    format!("{final_stem}.{}", kind.extension())
}

/// Parses a binary media envelope `[meta_len: u32_le][utf8_json_meta][raw_png_bytes]`.
///
/// # Errors
///
/// Returns [`AppError::InvalidImageFormat`] if framing, metadata JSON, or PNG magic bytes fail.
pub(crate) fn parse_media_binary_envelope(raw: &[u8]) -> Result<FlexMediaInput, AppError> {
    if raw.len() < 4 {
        return Err(AppError::InvalidImageFormat {
            message: "media envelope missing 4-byte metadata length prefix".to_owned(),
        });
    }
    let meta_len_u32 = read_u32_le(raw, 0)?;
    let meta_len = usize::try_from(meta_len_u32).map_err(|_| AppError::InvalidImageFormat {
        message: "media envelope metadata length overflow".to_owned(),
    })?;
    if meta_len == 0 || meta_len > MAX_ENVELOPE_META_BYTES || raw.len() < 4 + meta_len {
        return Err(AppError::InvalidImageFormat {
            message: "invalid media envelope metadata header length".to_owned(),
        });
    }

    let meta_slice = &raw[4..4 + meta_len];
    let meta: FlexMediaMetaHeader =
        serde_json::from_slice(meta_slice).map_err(|err| AppError::InvalidImageFormat {
            message: format!("invalid media envelope metadata JSON: {err}"),
        })?;

    let payload = &raw[4 + meta_len..];
    let kind = validate_flex_media_bytes(payload, &meta.mime_type)?;
    let file_name = sanitize_flex_filename(&meta.file_name, kind);

    Ok(FlexMediaInput {
        file_name,
        kind,
        bytes: payload.to_vec(),
    })
}

/// Maximum encoded base64 character length for a given decoded byte ceiling.
const fn max_base64_encoded_len(max_decoded_bytes: usize) -> usize {
    max_decoded_bytes.div_ceil(3).saturating_mul(4)
}

fn decode_json_byte_array(
    arr: &[serde_json::Value],
    max_bytes: usize,
) -> Result<Vec<u8>, AppError> {
    if arr.len() > max_bytes {
        return Err(AppError::InvalidImageFormat {
            message: format!(
                "Flex binary JSON byte-array payload length {} exceeds limit {max_bytes}",
                arr.len()
            ),
        });
    }
    let mut bytes = Vec::with_capacity(arr.len());
    for (idx, item) in arr.iter().enumerate() {
        let Some(num) = item.as_u64().and_then(|v| u8::try_from(v).ok()) else {
            return Err(AppError::InvalidImageFormat {
                message: format!("invalid byte at index {idx} in Flex binary JSON array payload"),
            });
        };
        bytes.push(num);
    }
    Ok(bytes)
}

fn parse_media_request(request: &Request<'_>) -> Result<FlexMediaInput, AppError> {
    match request.body() {
        InvokeBody::Raw(bytes) => parse_media_binary_envelope(bytes),
        InvokeBody::Json(serde_json::Value::Array(arr)) => {
            let bytes =
                decode_json_byte_array(arr, 4 + MAX_ENVELOPE_META_BYTES + MAX_MEDIA_PAYLOAD_BYTES)?;
            parse_media_binary_envelope(&bytes)
        }
        InvokeBody::Json(value) => {
            let parsed = FlexMediaJsonPayload::deserialize(value).map_err(|err| {
                AppError::InvalidImageFormat {
                    message: format!("invalid Flex media JSON payload: {err}"),
                }
            })?;
            let trimmed = parsed.data_base64.trim();
            let max_b64 = max_base64_encoded_len(MAX_MEDIA_PAYLOAD_BYTES);
            if trimmed.is_empty() {
                return Err(AppError::InvalidImageFormat {
                    message: "Flex Card media payload is empty".to_owned(),
                });
            }
            if trimmed.len() > max_b64 {
                return Err(AppError::InvalidImageFormat {
                    message: "Flex Card media payload exceeds 64 MiB limit".to_owned(),
                });
            }

            let estimated_bytes = (trimmed.len() / 4).saturating_mul(3);
            let mut bytes = Vec::with_capacity(estimated_bytes.min(MAX_MEDIA_PAYLOAD_BYTES));
            BASE64_STANDARD
                .decode_vec(trimmed, &mut bytes)
                .map_err(|err| AppError::InvalidImageFormat {
                    message: format!("invalid base64 media payload: {err}"),
                })?;
            let file_name_raw = parsed.file_name;
            let mime_type = parsed.mime_type;
            drop(parsed.data_base64);

            let kind = validate_flex_media_bytes(&bytes, &mime_type)?;
            let file_name = sanitize_flex_filename(&file_name_raw, kind);
            Ok(FlexMediaInput {
                file_name,
                kind,
                bytes,
            })
        }
    }
}

fn read_u32_le(buf: &[u8], offset: usize) -> Result<u32, AppError> {
    let slice = buf
        .get(offset..offset + 4)
        .ok_or_else(|| AppError::InvalidImageFormat {
            message: "truncated binary header".to_owned(),
        })?;
    let arr: [u8; 4] = slice.try_into().map_err(|_| AppError::InvalidImageFormat {
        message: "invalid 4-byte integer slice".to_owned(),
    })?;
    Ok(u32::from_le_bytes(arr))
}

/// Saves a rendered Flex Card PNG to user storage.
///
/// - On Desktop (Windows): opens the native OS Save File dialog (defaulting to `Pictures/RtMaga`
///   when available) and writes atomically via temp file + rename.
/// - On Android: stages bytes inside app cache under an RAII cleanup guard and calls
///   `FlexSharePlugin.saveMedia` to insert into `MediaStore` (`Pictures/RtMaga`).
///
/// # Errors
///
/// Returns [`AppError`] if the payload is invalid or filesystem / native plugin I/O fails.
pub(crate) async fn save_flex_card_media(
    app: &AppHandle,
    request: &Request<'_>,
) -> Result<FlexCardMediaSaveResult, AppError> {
    let media = parse_media_request(request)?;

    #[cfg(target_os = "android")]
    {
        save_media_android(app, media).await
    }

    #[cfg(not(target_os = "android"))]
    {
        save_media_desktop(app, media).await
    }
}

/// Copies a rendered Flex Card PNG to the native OS clipboard.
///
/// - On Desktop (Windows): PNGs are decoded off-runtime and placed directly as native RGBA image
///   data via `arboard`.
/// - On Android: writes bytes into app cache and delegates to `FlexSharePlugin.copyImageToClipboard`
///   which exposes a `FileProvider` `content://` URI via `ClipData.newUri`.
///
/// # Errors
///
/// Returns [`AppError`] if the payload is invalid or clipboard handoff fails.
pub(crate) async fn copy_flex_card_to_clipboard(
    #[cfg_attr(
        not(target_os = "android"),
        expect(
            unused_variables,
            reason = "desktop clipboard writes RGBA directly without app paths"
        )
    )]
    app: &AppHandle,
    request: &Request<'_>,
) -> Result<FlexCardClipboardResult, AppError> {
    let media = parse_media_request(request)?;

    #[cfg(target_os = "android")]
    {
        copy_clipboard_android(app, media).await
    }

    #[cfg(not(target_os = "android"))]
    {
        copy_clipboard_desktop(media).await
    }
}

/// Shares a rendered Flex Card PNG via native OS share sheet on Android
/// (`Intent.ACTION_SEND` + `FileProvider`), falling back to native clipboard handoff on desktop.
///
/// # Errors
///
/// Returns [`AppError`] if the payload is invalid or native share/clipboard handoff fails.
pub(crate) async fn share_flex_card_media(
    #[cfg_attr(
        not(target_os = "android"),
        expect(
            unused_variables,
            reason = "desktop fallback writes RGBA directly to clipboard"
        )
    )]
    app: &AppHandle,
    request: &Request<'_>,
) -> Result<FlexCardShareResult, AppError> {
    let media = parse_media_request(request)?;

    #[cfg(target_os = "android")]
    {
        share_media_android(app, media).await
    }

    #[cfg(not(target_os = "android"))]
    {
        let clip = copy_clipboard_desktop(media).await?;
        Ok(FlexCardShareResult {
            shared: clip.copied,
            mime_type: clip.mime_type,
            mode: "desktop_clipboard".to_owned(),
            bytes: clip.bytes,
        })
    }
}

#[cfg(not(target_os = "android"))]
fn write_file_atomically(dest: &Path, ext: &str, bytes: &[u8]) -> Result<(), AppError> {
    if let Some(parent) = dest.parent() {
        std::fs::create_dir_all(parent).map_err(|err| AppError::Internal {
            message: format!("failed to prepare destination folder: {err}"),
        })?;
    }
    let nonce: u64 = rand::random();
    let tmp = dest.with_extension(format!("{ext}.tmp.{nonce:08x}"));
    if let Err(err) = std::fs::write(&tmp, bytes) {
        let _ = std::fs::remove_file(&tmp);
        return Err(AppError::Internal {
            message: format!("failed to write Flex Card file: {err}"),
        });
    }
    if let Err(err) = std::fs::rename(&tmp, dest) {
        if dest.exists() {
            let _ = std::fs::remove_file(dest);
            if let Err(retry_err) = std::fs::rename(&tmp, dest) {
                let _ = std::fs::remove_file(&tmp);
                return Err(AppError::Internal {
                    message: format!("failed to replace destination file: {retry_err}"),
                });
            }
        } else {
            let _ = std::fs::remove_file(&tmp);
            return Err(AppError::Internal {
                message: format!("failed to finalize Flex Card file: {err}"),
            });
        }
    }
    Ok(())
}

#[cfg(not(target_os = "android"))]
async fn save_media_desktop(
    app: &AppHandle,
    media: FlexMediaInput,
) -> Result<FlexCardMediaSaveResult, AppError> {
    use tauri_plugin_dialog::DialogExt;

    let default_name = media.file_name.clone();
    let filter_label = match media.kind {
        FlexMediaKind::Png => "PNG Image",
    };
    let ext = media.kind.extension();

    let default_dir = app.path().picture_dir().ok().map(|p| p.join("RtMaga"));
    if let Some(ref dir) = default_dir {
        let _ = std::fs::create_dir_all(dir);
    }

    let app_clone = app.clone();
    let chosen = tokio::task::spawn_blocking(move || {
        let mut dialog = app_clone
            .dialog()
            .file()
            .set_file_name(&default_name)
            .add_filter(filter_label, &[ext]);
        if let Some(ref dir) = default_dir
            && dir.is_dir()
        {
            dialog = dialog.set_directory(dir);
        }
        dialog.blocking_save_file()
    })
    .await
    .map_err(|err| AppError::Internal {
        message: format!("save file dialog task failed: {err}"),
    })?;

    let Some(file_path_enum) = chosen else {
        return Ok(FlexCardMediaSaveResult {
            saved: false,
            cancelled: true,
            file_name: media.file_name,
            saved_path: None,
            uri: None,
            bytes: 0,
        });
    };

    let dest_path = file_path_enum
        .into_path()
        .map_err(|err| AppError::Internal {
            message: format!("failed to resolve chosen save destination: {err}"),
        })?;

    let byte_len = media.bytes.len();
    let dest_for_write = dest_path.clone();
    let final_ext = media.kind.extension().to_owned();
    tokio::task::spawn_blocking(move || {
        write_file_atomically(&dest_for_write, &final_ext, &media.bytes)
    })
    .await
    .map_err(|err| AppError::Internal {
        message: format!("Flex Card save worker failed: {err}"),
    })??;

    let display_path = dest_path
        .to_string_lossy()
        .trim_start_matches(r"\\?\")
        .to_owned();
    let saved_file_name = dest_path
        .file_name()
        .and_then(|n| n.to_str())
        .map_or(media.file_name, str::to_owned);

    Ok(FlexCardMediaSaveResult {
        saved: true,
        cancelled: false,
        file_name: saved_file_name,
        saved_path: Some(display_path),
        uri: None,
        bytes: byte_len,
    })
}

#[cfg(not(target_os = "android"))]
fn set_rgba_clipboard(
    clipboard: &mut arboard::Clipboard,
    bytes: Vec<u8>,
    format: image::ImageFormat,
) -> Result<String, AppError> {
    let decoded = image::load_from_memory_with_format(&bytes, format)
        .map_err(|err| AppError::InvalidImageFormat {
            message: format!("failed to decode Flex Card image for clipboard: {err}"),
        })?
        .into_rgba8();
    // Free compressed PNG/GIF buffer immediately before allocating OS clipboard bitmap memory.
    drop(bytes);

    let width = usize::try_from(decoded.width()).map_err(|_| AppError::Internal {
        message: "clipboard image width overflow".to_owned(),
    })?;
    let height = usize::try_from(decoded.height()).map_err(|_| AppError::Internal {
        message: "clipboard image height overflow".to_owned(),
    })?;
    clipboard
        .set_image(arboard::ImageData {
            width,
            height,
            bytes: Cow::Owned(decoded.into_raw()),
        })
        .map_err(|err| AppError::Internal {
            message: format!("failed to write image to clipboard: {err}"),
        })?;
    Ok("image_rgba".to_owned())
}

#[cfg(not(target_os = "android"))]
async fn copy_clipboard_desktop(
    media: FlexMediaInput,
) -> Result<FlexCardClipboardResult, AppError> {
    let byte_len = media.bytes.len();
    let mime_type = media.kind.mime_type().to_owned();

    let mode = tokio::task::spawn_blocking(move || -> Result<String, AppError> {
        let mut clipboard = arboard::Clipboard::new().map_err(|err| AppError::Internal {
            message: format!("failed to access OS clipboard: {err}"),
        })?;

        match media.kind {
            FlexMediaKind::Png => {
                set_rgba_clipboard(&mut clipboard, media.bytes, image::ImageFormat::Png)
            }
        }
    })
    .await
    .map_err(|err| AppError::Internal {
        message: format!("clipboard worker failed: {err}"),
    })??;

    Ok(FlexCardClipboardResult {
        copied: true,
        mime_type,
        mode,
        bytes: byte_len,
    })
}

/// Keeps `cache/flex_share/` bounded by removing staged clipboard exports older than 10 minutes.
#[cfg(target_os = "android")]
fn sweep_old_flex_share_files(dir: &Path) {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    let cutoff = std::time::SystemTime::now()
        .checked_sub(std::time::Duration::from_secs(600))
        .unwrap_or(std::time::UNIX_EPOCH);
    for entry in entries.flatten() {
        let path = entry.path();
        if let Ok(meta) = entry.metadata()
            && meta.is_file()
            && meta.modified().is_ok_and(|mtime| mtime < cutoff)
        {
            let _ = std::fs::remove_file(path);
        }
    }
}

#[cfg(target_os = "android")]
mod android_bridge {
    use tauri::plugin::{Builder as PluginBuilder, PluginHandle, TauriPlugin};
    use tauri::{AppHandle, Manager, Runtime};

    use super::{
        FlexCardClipboardResult, FlexCardMediaSaveResult, FlexCardShareResult, FlexMediaInput,
        TempMediaGuard, sweep_old_flex_share_files,
    };
    use crate::error::AppError;

    struct FlexShareState<R: Runtime>(PluginHandle<R>);

    #[derive(Debug, serde::Deserialize)]
    #[serde(rename_all = "camelCase")]
    struct AndroidSaveMediaReply {
        saved_path: String,
        uri: Option<String>,
    }

    #[derive(Debug, serde::Deserialize)]
    #[serde(rename_all = "camelCase")]
    struct AndroidClipboardReply {
        copied: bool,
    }

    #[derive(Debug, serde::Deserialize)]
    #[serde(rename_all = "camelCase")]
    struct AndroidShareReply {
        shared: bool,
    }

    /// Registers the native `FlexSharePlugin` Kotlin class on Android.
    pub(crate) fn init_plugin<R: Runtime>() -> TauriPlugin<R> {
        PluginBuilder::new("flex_share")
            .setup(|app, api| {
                let handle = api.register_android_plugin("com.rtmaga.reader", "FlexSharePlugin")?;
                app.manage(FlexShareState(handle));
                Ok(())
            })
            .build()
    }

    pub(crate) async fn save_media_android(
        app: &AppHandle,
        media: FlexMediaInput,
    ) -> Result<FlexCardMediaSaveResult, AppError> {
        let cache_dir = app
            .path()
            .app_cache_dir()
            .map_err(|err| AppError::Internal {
                message: format!("failed to resolve Android app cache directory: {err}"),
            })?;
        let nonce: u64 = rand::random();
        let ext = media.kind.extension();
        let temp_path = cache_dir.join(format!("flex_card_save_{nonce:016x}.{ext}"));
        let byte_len = media.bytes.len();
        let bytes = media.bytes;
        let temp_for_write = temp_path.clone();

        tokio::task::spawn_blocking(move || -> Result<(), AppError> {
            std::fs::create_dir_all(&cache_dir).map_err(|err| AppError::Internal {
                message: format!("failed to prepare Android cache directory: {err}"),
            })?;
            std::fs::write(&temp_for_write, &bytes).map_err(|err| AppError::Internal {
                message: format!("failed to write staged Flex Card image: {err}"),
            })?;
            Ok(())
        })
        .await
        .map_err(|err| AppError::Internal {
            message: format!("Android cache staging task failed: {err}"),
        })??;

        let _cleanup = TempMediaGuard::new(temp_path.clone());
        let app_clone = app.clone();
        let file_name = media.file_name.clone();
        let mime_type = media.kind.mime_type().to_owned();

        let reply: AndroidSaveMediaReply = tokio::task::spawn_blocking(move || {
            let state = app_clone.state::<FlexShareState<tauri::Wry>>();
            state
                .0
                .run_mobile_plugin(
                    "saveMedia",
                    serde_json::json!({
                        "tempPath": temp_path.to_string_lossy(),
                        "fileName": file_name,
                        "mimeType": mime_type,
                    }),
                )
                .map_err(|err| AppError::Internal {
                    message: format!("Android FlexSharePlugin.saveMedia failed: {err}"),
                })
        })
        .await
        .map_err(|err| AppError::Internal {
            message: format!("Android saveMedia bridge task failed: {err}"),
        })??;

        Ok(FlexCardMediaSaveResult {
            saved: true,
            cancelled: false,
            file_name: media.file_name,
            saved_path: Some(reply.saved_path),
            uri: reply.uri,
            bytes: byte_len,
        })
    }

    pub(crate) async fn copy_clipboard_android(
        app: &AppHandle,
        media: FlexMediaInput,
    ) -> Result<FlexCardClipboardResult, AppError> {
        let cache_dir = app
            .path()
            .app_cache_dir()
            .map_err(|err| AppError::Internal {
                message: format!("failed to resolve Android app cache directory: {err}"),
            })?;
        let share_dir = cache_dir.join("flex_share");
        let nonce: u64 = rand::random();
        let ext = media.kind.extension();
        let staged_path = share_dir.join(format!("flex_clip_{nonce:08x}.{ext}"));
        let byte_len = media.bytes.len();
        let bytes = media.bytes;
        let staged_for_write = staged_path.clone();

        tokio::task::spawn_blocking(move || -> Result<(), AppError> {
            std::fs::create_dir_all(&share_dir).map_err(|err| AppError::Internal {
                message: format!("failed to prepare Android flex_share cache directory: {err}"),
            })?;
            sweep_old_flex_share_files(&share_dir);
            std::fs::write(&staged_for_write, &bytes).map_err(|err| AppError::Internal {
                message: format!("failed to write staged clipboard media: {err}"),
            })?;
            Ok(())
        })
        .await
        .map_err(|err| AppError::Internal {
            message: format!("Android clipboard staging task failed: {err}"),
        })??;

        let app_clone = app.clone();
        let file_name = media.file_name;
        let mime_type = media.kind.mime_type().to_owned();
        let mime_for_call = mime_type.clone();

        let reply: AndroidClipboardReply = tokio::task::spawn_blocking(move || {
            let state = app_clone.state::<FlexShareState<tauri::Wry>>();
            state
                .0
                .run_mobile_plugin(
                    "copyImageToClipboard",
                    serde_json::json!({
                        "tempPath": staged_path.to_string_lossy(),
                        "fileName": file_name,
                        "mimeType": mime_for_call,
                    }),
                )
                .map_err(|err| AppError::Internal {
                    message: format!("Android FlexSharePlugin.copyImageToClipboard failed: {err}"),
                })
        })
        .await
        .map_err(|err| AppError::Internal {
            message: format!("Android clipboard bridge task failed: {err}"),
        })??;

        Ok(FlexCardClipboardResult {
            copied: reply.copied,
            mime_type,
            mode: "android_content_uri".to_owned(),
            bytes: byte_len,
        })
    }

    pub(crate) async fn share_media_android(
        app: &AppHandle,
        media: FlexMediaInput,
    ) -> Result<FlexCardShareResult, AppError> {
        let cache_dir = app
            .path()
            .app_cache_dir()
            .map_err(|err| AppError::Internal {
                message: format!("failed to resolve Android app cache directory: {err}"),
            })?;
        let share_dir = cache_dir.join("flex_share");
        let nonce: u64 = rand::random();
        let ext = media.kind.extension();
        let staged_path = share_dir.join(format!("flex_share_{nonce:08x}.{ext}"));
        let byte_len = media.bytes.len();
        let bytes = media.bytes;
        let staged_for_write = staged_path.clone();

        tokio::task::spawn_blocking(move || -> Result<(), AppError> {
            std::fs::create_dir_all(&share_dir).map_err(|err| AppError::Internal {
                message: format!("failed to prepare Android flex_share cache directory: {err}"),
            })?;
            sweep_old_flex_share_files(&share_dir);
            std::fs::write(&staged_for_write, &bytes).map_err(|err| AppError::Internal {
                message: format!("failed to write staged share media: {err}"),
            })?;
            Ok(())
        })
        .await
        .map_err(|err| AppError::Internal {
            message: format!("Android share staging task failed: {err}"),
        })??;

        let app_clone = app.clone();
        let file_name = media.file_name;
        let mime_type = media.kind.mime_type().to_owned();
        let mime_for_call = mime_type.clone();

        let reply: AndroidShareReply = tokio::task::spawn_blocking(move || {
            let state = app_clone.state::<FlexShareState<tauri::Wry>>();
            state
                .0
                .run_mobile_plugin(
                    "shareMedia",
                    serde_json::json!({
                        "tempPath": staged_path.to_string_lossy(),
                        "fileName": file_name,
                        "mimeType": mime_for_call,
                        "title": "RtMaga",
                    }),
                )
                .map_err(|err| AppError::Internal {
                    message: format!("Android FlexSharePlugin.shareMedia failed: {err}"),
                })
        })
        .await
        .map_err(|err| AppError::Internal {
            message: format!("Android share bridge task failed: {err}"),
        })??;

        Ok(FlexCardShareResult {
            shared: reply.shared,
            mime_type,
            mode: "android_intent".to_owned(),
            bytes: byte_len,
        })
    }
}

#[cfg(target_os = "android")]
pub(crate) use android_bridge::init_plugin;
#[cfg(target_os = "android")]
use android_bridge::{copy_clipboard_android, save_media_android, share_media_android};

#[cfg(test)]
mod tests {
    use super::{
        FlexMediaKind, PNG_MAGIC, parse_media_binary_envelope, sanitize_flex_filename,
        validate_flex_media_bytes,
    };

    #[test]
    fn binary_media_envelope_parses_and_validates_png_magic_bytes() {
        let meta_json = br#"{"fileName":"../../Solo Leveling!.png","mimeType":"image/png"}"#;
        let meta_len = u32::try_from(meta_json.len()).expect("meta len fits u32");
        let mut media_env = Vec::new();
        media_env.extend_from_slice(&meta_len.to_le_bytes());
        media_env.extend_from_slice(meta_json);
        media_env.extend_from_slice(&PNG_MAGIC);
        media_env.extend_from_slice(&[0_u8; 16]);

        let parsed_media =
            parse_media_binary_envelope(&media_env).expect("valid PNG media envelope must parse");
        assert_eq!(
            parsed_media.kind,
            FlexMediaKind::Png,
            "verified media kind must be PNG"
        );
        assert_eq!(
            parsed_media.file_name, "Solo_Leveling.png",
            "path traversal and invalid characters must be sanitized"
        );

        assert!(
            validate_flex_media_bytes(b"not an image", "image/png").is_err(),
            "non-image bytes must be rejected"
        );
        assert!(
            validate_flex_media_bytes(b"GIF89a\x01\x00\x01\x00", "image/gif").is_err(),
            "GIF bytes must be rejected under PNG-only Flex Card pipeline"
        );
        assert!(
            validate_flex_media_bytes(&PNG_MAGIC, "image/gif").is_err(),
            "MIME mismatch against verified PNG magic bytes must be rejected"
        );
        assert_eq!(
            sanitize_flex_filename("   ", FlexMediaKind::Png),
            "rtmaga_flex_card.png",
            "blank filename must fall back to default with verified PNG extension"
        );
    }

    #[test]
    fn decodes_android_json_byte_array_media_envelope() {
        // Android WebView serializes `Uint8Array` invoke bodies as JSON arrays of 0..=255 integers.
        let mut png_bytes = Vec::new();
        let img = image::RgbaImage::from_pixel(4, 4, image::Rgba([20, 40, 80, 255]));
        image::DynamicImage::ImageRgba8(img)
            .write_to(
                &mut std::io::Cursor::new(&mut png_bytes),
                image::ImageFormat::Png,
            )
            .expect("encode tiny PNG");

        let meta = r#"{"fileName":"demo_flex_card.png","mimeType":"image/png"}"#;
        let meta_bytes = meta.as_bytes();
        let meta_len = u32::try_from(meta_bytes.len()).expect("meta fits u32");
        let mut raw_env = Vec::with_capacity(4 + meta_bytes.len() + png_bytes.len());
        raw_env.extend_from_slice(&meta_len.to_le_bytes());
        raw_env.extend_from_slice(meta_bytes);
        raw_env.extend_from_slice(&png_bytes);

        let json_arr: Vec<serde_json::Value> = raw_env
            .iter()
            .map(|&b| serde_json::Value::from(b))
            .collect();
        let decoded = super::decode_json_byte_array(&json_arr, 1024 * 1024)
            .expect("valid byte array must decode");
        let parsed = parse_media_binary_envelope(&decoded)
            .expect("decoded JSON byte array must parse as valid PNG media envelope");
        assert_eq!(parsed.file_name, "demo_flex_card.png");
        assert_eq!(parsed.bytes, png_bytes);

        let invalid_arr = vec![serde_json::Value::from(256_u32)];
        assert!(
            super::decode_json_byte_array(&invalid_arr, 16).is_err(),
            "out-of-range integer > 255 must be rejected"
        );
    }
}
