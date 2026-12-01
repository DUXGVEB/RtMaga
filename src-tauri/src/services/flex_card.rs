// Copyright (c) 2025-2026 RtMaga (DUXGVEB). Source-available, not Open Source.
// See LICENSE and COPYRIGHT.md in the repository root for permitted uses and restrictions.

//! Manga Flex Share Card backend service: off-runtime Radiant GIF encoding, native media save
//! (Windows save dialog / Pictures fallback, Android `MediaStore` via `FlexSharePlugin`), and
//! native clipboard image/file handoff (Windows `arboard`, Android `FileProvider` URI).

#[cfg(not(target_os = "android"))]
use std::borrow::Cow;
use std::io::Cursor;
use std::path::Path;
#[cfg(target_os = "android")]
use std::path::PathBuf;

use base64::Engine as _;
use base64::engine::general_purpose::STANDARD as BASE64_STANDARD;
use image::codecs::gif::{GifEncoder, Repeat};
use image::{Delay, Frame, RgbaImage};
use serde::{Deserialize, Serialize};
use tauri::ipc::{InvokeBody, Request, Response};
use tauri::{AppHandle, Manager};

use crate::error::AppError;

/// Minimum accepted pixel dimension for a Radiant GIF export.
pub(crate) const MIN_GIF_DIMENSION: u32 = 16;

/// Maximum accepted pixel dimension for a Radiant GIF export (covers 360p/480p with safe margin).
pub(crate) const MAX_GIF_DIMENSION: u32 = 1080;

/// Maximum number of frames accepted in a single Radiant GIF export.
pub(crate) const MAX_GIF_FRAMES: usize = 60;

/// Minimum frame delay in milliseconds (2 centiseconds).
pub(crate) const MIN_GIF_DELAY_MS: u32 = 20;

/// Maximum frame delay in milliseconds.
pub(crate) const MAX_GIF_DELAY_MS: u32 = 500;

/// Hard ceiling for raw uncompressed RGBA frame payloads (96 MiB).
const MAX_GIF_RAW_INPUT_BYTES: usize = 96 * 1024 * 1024;

/// Hard ceiling for encoded PNG/GIF media payloads saved or copied to clipboard (64 MiB).
const MAX_MEDIA_PAYLOAD_BYTES: usize = 64 * 1024 * 1024;

/// Hard ceiling for metadata JSON header inside raw binary IPC media envelopes.
const MAX_ENVELOPE_META_BYTES: usize = 16 * 1024;

/// Fixed 16-byte little-endian header size for raw binary GIF frame envelopes:
/// `[width: u32, height: u32, frame_count: u32, delay_ms: u32]`.
const GIF_BINARY_HEADER_BYTES: usize = 16;

/// `NeuQuant` quantization speed passed to `GifEncoder::new_with_speed` (1..=30; 10 balances
/// smooth radiant palette quality with fast desktop/mobile encoding).
const RADIANT_GIF_QUANT_SPEED: i32 = 10;

/// Light 4x4 Bayer ordered dithering offsets in `[-4, +3]` RGB units.
///
/// Spatially stationary across frames so animated Radiant gradients avoid banding without
/// introducing temporal shimmer or hurting GIF LZW compression.
const BAYER_4X4_LIGHT: [[i16; 4]; 4] = [
    [-4, 0, -3, 1],
    [2, -2, 3, -1],
    [-3, 1, -4, 0],
    [3, -1, 2, -2],
];

/// PNG 8-byte magic header.
const PNG_MAGIC: [u8; 8] = [0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A];

/// Verified media format supported by Flex Card save & clipboard actions.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub(crate) enum FlexMediaKind {
    Png,
    Gif,
}

impl FlexMediaKind {
    /// Canonical lowercase file extension without leading dot.
    pub(crate) const fn extension(self) -> &'static str {
        match self {
            Self::Png => "png",
            Self::Gif => "gif",
        }
    }

    /// Canonical MIME type.
    pub(crate) const fn mime_type(self) -> &'static str {
        match self {
            Self::Png => "image/png",
            Self::Gif => "image/gif",
        }
    }
}

/// Validated input for encoding an animated Radiant Flex Card GIF.
#[derive(Debug, Clone)]
pub(crate) struct GifEncodeInput {
    pub width: u32,
    pub height: u32,
    pub frame_count: usize,
    pub delay_ms: u32,
    pub rgba_frames: Vec<u8>,
}

/// Validated binary media payload for native Save or Copy-to-Clipboard.
#[derive(Debug, Clone)]
pub(crate) struct FlexMediaInput {
    pub file_name: String,
    pub kind: FlexMediaKind,
    pub bytes: Vec<u8>,
}

/// Result returned after saving a Flex Card PNG or GIF to user storage.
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

/// Result returned after copying a Flex Card PNG or GIF to the OS clipboard.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct FlexCardClipboardResult {
    pub copied: bool,
    pub mime_type: String,
    pub mode: String,
    pub bytes: usize,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct GifEncodeJsonPayload {
    width: u32,
    height: u32,
    frame_count: usize,
    delay_ms: u32,
    rgba_base64: String,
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

/// Parses a raw binary GIF frame envelope:
/// `[width: u32_le, height: u32_le, frame_count: u32_le, delay_ms: u32_le, rgba_bytes...]`.
///
/// # Errors
///
/// Returns [`AppError::InvalidImageFormat`] if the header is truncated or dimensions/byte counts
/// fail validation.
pub(crate) fn parse_gif_binary_envelope(raw: &[u8]) -> Result<GifEncodeInput, AppError> {
    if raw.len() < GIF_BINARY_HEADER_BYTES {
        return Err(AppError::InvalidImageFormat {
            message: "GIF frame payload is shorter than 16-byte header".to_owned(),
        });
    }
    if raw.len() > MAX_GIF_RAW_INPUT_BYTES.saturating_add(GIF_BINARY_HEADER_BYTES) {
        return Err(AppError::InvalidImageFormat {
            message: "GIF frame payload exceeds maximum 96 MiB limit".to_owned(),
        });
    }

    let width = read_u32_le(raw, 0)?;
    let height = read_u32_le(raw, 4)?;
    let frame_count_u32 = read_u32_le(raw, 8)?;
    let delay_ms = read_u32_le(raw, 12)?;
    let frame_count =
        usize::try_from(frame_count_u32).map_err(|_| AppError::InvalidImageFormat {
            message: "GIF frame count exceeds platform address space".to_owned(),
        })?;

    let input = GifEncodeInput {
        width,
        height,
        frame_count,
        delay_ms,
        rgba_frames: raw[GIF_BINARY_HEADER_BYTES..].to_vec(),
    };
    validate_gif_input(&input)?;
    Ok(input)
}

/// Validates dimensions, frame count, timing delay, and exact RGBA buffer size for GIF encoding.
///
/// # Errors
///
/// Returns [`AppError::InvalidImageFormat`] if any constraint is violated.
pub(crate) fn validate_gif_input(input: &GifEncodeInput) -> Result<(), AppError> {
    if !(MIN_GIF_DIMENSION..=MAX_GIF_DIMENSION).contains(&input.width)
        || !(MIN_GIF_DIMENSION..=MAX_GIF_DIMENSION).contains(&input.height)
    {
        return Err(AppError::InvalidImageFormat {
            message: format!(
                "GIF dimensions {}x{} are outside supported range ({MIN_GIF_DIMENSION}..={MAX_GIF_DIMENSION})",
                input.width, input.height
            ),
        });
    }
    if input.frame_count == 0 || input.frame_count > MAX_GIF_FRAMES {
        return Err(AppError::InvalidImageFormat {
            message: format!(
                "GIF frame count {} is outside supported range (1..={MAX_GIF_FRAMES})",
                input.frame_count
            ),
        });
    }
    if !(MIN_GIF_DELAY_MS..=MAX_GIF_DELAY_MS).contains(&input.delay_ms) {
        return Err(AppError::InvalidImageFormat {
            message: format!(
                "GIF frame delay {}ms is outside supported range ({MIN_GIF_DELAY_MS}..={MAX_GIF_DELAY_MS}ms)",
                input.delay_ms
            ),
        });
    }

    let width_usize = usize::try_from(input.width).map_err(|_| AppError::InvalidImageFormat {
        message: "GIF width overflow".to_owned(),
    })?;
    let height_usize = usize::try_from(input.height).map_err(|_| AppError::InvalidImageFormat {
        message: "GIF height overflow".to_owned(),
    })?;
    let expected_bytes = width_usize
        .checked_mul(height_usize)
        .and_then(|px| px.checked_mul(4))
        .and_then(|frame_bytes| frame_bytes.checked_mul(input.frame_count))
        .ok_or_else(|| AppError::InvalidImageFormat {
            message: "GIF frame buffer size overflow".to_owned(),
        })?;

    if expected_bytes > MAX_GIF_RAW_INPUT_BYTES {
        return Err(AppError::InvalidImageFormat {
            message: "GIF frame buffer exceeds 96 MiB limit".to_owned(),
        });
    }
    if input.rgba_frames.len() != expected_bytes {
        return Err(AppError::InvalidImageFormat {
            message: format!(
                "GIF RGBA buffer length mismatch: expected {expected_bytes} bytes, got {}",
                input.rgba_frames.len()
            ),
        });
    }
    Ok(())
}

/// Applies light, spatially stationary 4x4 Bayer ordered dithering to RGB channels of an RGBA
/// frame buffer to suppress banding in smooth Radiant gradients while keeping LZW sizes compact.
pub(crate) fn apply_light_ordered_dither(rgba: &mut [u8], width: u32, height: u32) {
    let Ok(w) = usize::try_from(width) else {
        return;
    };
    let Ok(h) = usize::try_from(height) else {
        return;
    };
    if w == 0 || h == 0 || rgba.len() < w.saturating_mul(h).saturating_mul(4) {
        return;
    }

    for y in 0..h {
        let bayer_row = &BAYER_4X4_LIGHT[y & 3];
        let row_start = y * w * 4;
        for x in 0..w {
            let offset = row_start + x * 4;
            let delta = bayer_row[x & 3];
            for ch in 0..3 {
                let raw = i16::from(rgba[offset + ch]);
                let adjusted = raw.saturating_add(delta).clamp(0, 255);
                if let Ok(byte) = u8::try_from(adjusted) {
                    rgba[offset + ch] = byte;
                }
            }
        }
    }
}

/// Encodes validated RGBA frames into an infinite-loop `GIF89a` byte stream using `image`'s
/// `GifEncoder` with tuned `NeuQuant` speed and light ordered dithering.
///
/// # Errors
///
/// Returns [`AppError::InvalidImageFormat`] if frame dimensions/buffers are invalid or
/// [`AppError::Internal`] if GIF encoding fails.
pub(crate) fn encode_radiant_gif_sync(input: &GifEncodeInput) -> Result<Vec<u8>, AppError> {
    validate_gif_input(input)?;

    let width_usize = usize::try_from(input.width).map_err(|_| AppError::InvalidImageFormat {
        message: "GIF width overflow".to_owned(),
    })?;
    let height_usize = usize::try_from(input.height).map_err(|_| AppError::InvalidImageFormat {
        message: "GIF height overflow".to_owned(),
    })?;
    let frame_len = width_usize
        .checked_mul(height_usize)
        .and_then(|px| px.checked_mul(4))
        .ok_or_else(|| AppError::InvalidImageFormat {
            message: "GIF frame stride overflow".to_owned(),
        })?;

    let mut gif_bytes = Vec::with_capacity(256 * 1024);
    {
        let mut cursor = Cursor::new(&mut gif_bytes);
        let mut gif_encoder = GifEncoder::new_with_speed(&mut cursor, RADIANT_GIF_QUANT_SPEED);
        gif_encoder
            .set_repeat(Repeat::Infinite)
            .map_err(|err| AppError::Internal {
                message: format!("failed to configure infinite GIF repeat loop: {err}"),
            })?;

        let delay = Delay::from_numer_denom_ms(input.delay_ms, 1);

        for frame_idx in 0..input.frame_count {
            let start = frame_idx * frame_len;
            let end = start + frame_len;
            let mut frame_rgba = input.rgba_frames[start..end].to_vec();
            apply_light_ordered_dither(&mut frame_rgba, input.width, input.height);

            let img =
                RgbaImage::from_raw(input.width, input.height, frame_rgba).ok_or_else(|| {
                    AppError::InvalidImageFormat {
                        message: "failed to construct RGBA image from GIF frame buffer".to_owned(),
                    }
                })?;
            let frame = Frame::from_parts(img, 0, 0, delay);
            gif_encoder
                .encode_frame(frame)
                .map_err(|err| AppError::Internal {
                    message: format!("failed to encode GIF frame {frame_idx}: {err}"),
                })?;
        }
    }

    if gif_bytes.len() < 6 || (&gif_bytes[..6] != b"GIF89a" && &gif_bytes[..6] != b"GIF87a") {
        return Err(AppError::Internal {
            message: "GIF encoder produced invalid GIF header".to_owned(),
        });
    }

    Ok(gif_bytes)
}

/// Validates PNG or GIF magic bytes and payload size limits.
///
/// # Errors
///
/// Returns [`AppError::InvalidImageFormat`] if the payload is empty, oversized, or neither a
/// valid PNG nor GIF stream.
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
    } else if bytes.len() >= 6 && (&bytes[..6] == b"GIF89a" || &bytes[..6] == b"GIF87a") {
        FlexMediaKind::Gif
    } else {
        return Err(AppError::InvalidImageFormat {
            message: "Flex Card media must be a valid PNG or GIF image".to_owned(),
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
/// the verified media extension (`.png` or `.gif`).
pub(crate) fn sanitize_flex_filename(raw: &str, kind: FlexMediaKind) -> String {
    let base_name = Path::new(raw)
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("");
    let stem = base_name
        .strip_suffix(".png")
        .or_else(|| base_name.strip_suffix(".PNG"))
        .or_else(|| base_name.strip_suffix(".gif"))
        .or_else(|| base_name.strip_suffix(".GIF"))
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

/// Parses a binary media envelope `[meta_len: u32_le][utf8_json_meta][raw_png_or_gif_bytes]`.
///
/// # Errors
///
/// Returns [`AppError::InvalidImageFormat`] if framing, metadata JSON, or image magic bytes fail.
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

fn parse_gif_request(request: &Request<'_>) -> Result<GifEncodeInput, AppError> {
    match request.body() {
        InvokeBody::Raw(bytes) => parse_gif_binary_envelope(bytes),
        InvokeBody::Json(value) => {
            let parsed: GifEncodeJsonPayload =
                serde_json::from_value(value.clone()).map_err(|err| {
                    AppError::InvalidImageFormat {
                        message: format!("invalid GIF JSON payload: {err}"),
                    }
                })?;
            let rgba_frames = BASE64_STANDARD
                .decode(parsed.rgba_base64.trim())
                .map_err(|err| AppError::InvalidImageFormat {
                    message: format!("invalid base64 RGBA frames: {err}"),
                })?;
            let input = GifEncodeInput {
                width: parsed.width,
                height: parsed.height,
                frame_count: parsed.frame_count,
                delay_ms: parsed.delay_ms,
                rgba_frames,
            };
            validate_gif_input(&input)?;
            Ok(input)
        }
    }
}

fn parse_media_request(request: &Request<'_>) -> Result<FlexMediaInput, AppError> {
    match request.body() {
        InvokeBody::Raw(bytes) => parse_media_binary_envelope(bytes),
        InvokeBody::Json(value) => {
            let parsed: FlexMediaJsonPayload =
                serde_json::from_value(value.clone()).map_err(|err| {
                    AppError::InvalidImageFormat {
                        message: format!("invalid Flex media JSON payload: {err}"),
                    }
                })?;
            let bytes = BASE64_STANDARD
                .decode(parsed.data_base64.trim())
                .map_err(|err| AppError::InvalidImageFormat {
                    message: format!("invalid base64 media payload: {err}"),
                })?;
            let kind = validate_flex_media_bytes(&bytes, &parsed.mime_type)?;
            let file_name = sanitize_flex_filename(&parsed.file_name, kind);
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

/// Encodes Radiant GIF RGBA frames off the async runtime via `tokio::task::spawn_blocking` and
/// returns the encoded `GIF89a` bytes directly as a binary Tauri IPC [`Response`].
///
/// # Errors
///
/// Returns [`AppError`] if input framing/validation fails or background GIF encoding fails.
pub(crate) async fn export_flex_card_gif(request: &Request<'_>) -> Result<Response, AppError> {
    let input = parse_gif_request(request)?;
    let gif_bytes = tokio::task::spawn_blocking(move || encode_radiant_gif_sync(&input))
        .await
        .map_err(|err| AppError::Internal {
            message: format!("Radiant GIF encoder worker failed: {err}"),
        })??;
    Ok(Response::new(gif_bytes))
}

/// Saves a rendered Flex Card PNG or Radiant GIF to user storage.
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

/// Copies a rendered Flex Card PNG or Radiant GIF to the native OS clipboard.
///
/// - On Desktop (Windows): PNGs are decoded off-runtime and placed directly as native RGBA image
///   data via `arboard`; GIFs are placed as a native OS file-list (`CF_HDROP`) referencing a
///   managed cache file so chat apps paste the animated GIF directly (falling back to frame-0 RGBA
///   if file-list clipboard is unavailable).
/// - On Android: writes bytes into app cache and delegates to `FlexSharePlugin.copyImageToClipboard`
///   which exposes a `FileProvider` `content://` URI via `ClipData.newUri`.
///
/// # Errors
///
/// Returns [`AppError`] if the payload is invalid or clipboard handoff fails.
pub(crate) async fn copy_flex_card_to_clipboard(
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
        copy_clipboard_desktop(app, media).await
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
        FlexMediaKind::Gif => "Animated GIF",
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
    bytes: &[u8],
    format: image::ImageFormat,
) -> Result<String, AppError> {
    let decoded = image::load_from_memory_with_format(bytes, format)
        .map_err(|err| AppError::InvalidImageFormat {
            message: format!("failed to decode Flex Card image for clipboard: {err}"),
        })?
        .into_rgba8();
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
    app: &AppHandle,
    media: FlexMediaInput,
) -> Result<FlexCardClipboardResult, AppError> {
    let byte_len = media.bytes.len();
    let mime_type = media.kind.mime_type().to_owned();
    let cache_dir = app
        .path()
        .app_cache_dir()
        .or_else(|_| app.path().app_local_data_dir())
        .map_err(|err| AppError::Internal {
            message: format!("failed to resolve app cache directory: {err}"),
        })?;

    let mode = tokio::task::spawn_blocking(move || -> Result<String, AppError> {
        let mut clipboard = arboard::Clipboard::new().map_err(|err| AppError::Internal {
            message: format!("failed to access OS clipboard: {err}"),
        })?;

        match media.kind {
            FlexMediaKind::Png => {
                set_rgba_clipboard(&mut clipboard, &media.bytes, image::ImageFormat::Png)
            }
            FlexMediaKind::Gif => {
                let share_dir = cache_dir.join("flex_share");
                std::fs::create_dir_all(&share_dir).map_err(|err| AppError::Internal {
                    message: format!("failed to create flex_share cache directory: {err}"),
                })?;
                sweep_old_flex_share_files(&share_dir);

                let target_path = share_dir.join(&media.file_name);
                std::fs::write(&target_path, &media.bytes).map_err(|err| AppError::Internal {
                    message: format!("failed to stage GIF for clipboard: {err}"),
                })?;

                if clipboard.set().file_list(&[&target_path]).is_ok() {
                    return Ok("file_drop".to_owned());
                }
                set_rgba_clipboard(&mut clipboard, &media.bytes, image::ImageFormat::Gif)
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
        FlexCardClipboardResult, FlexCardMediaSaveResult, FlexMediaInput, TempMediaGuard,
        sweep_old_flex_share_files,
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
}

#[cfg(target_os = "android")]
pub(crate) use android_bridge::init_plugin;
#[cfg(target_os = "android")]
use android_bridge::{copy_clipboard_android, save_media_android};

#[cfg(test)]
mod tests {
    use std::io::Cursor;

    use image::AnimationDecoder as _;
    use image::codecs::gif::GifDecoder;

    use super::{
        FlexMediaKind, GifEncodeInput, PNG_MAGIC, apply_light_ordered_dither,
        encode_radiant_gif_sync, parse_gif_binary_envelope, parse_media_binary_envelope,
        sanitize_flex_filename, validate_flex_media_bytes, validate_gif_input,
    };

    fn make_radiant_gradient_frames(width: u32, height: u32, frame_count: usize) -> Vec<u8> {
        let w = usize::try_from(width).expect("test width fits usize");
        let h = usize::try_from(height).expect("test height fits usize");
        let mut out = Vec::with_capacity(w * h * 4 * frame_count);
        for f in 0..frame_count {
            let shift = u8::try_from((f * 32) % 256).expect("shift fits u8");
            for y in 0..h {
                let gy = u8::try_from((y * 255) / h.max(1)).expect("gy fits u8");
                for x in 0..w {
                    let gx = u8::try_from((x * 255) / w.max(1)).expect("gx fits u8");
                    out.push(gx.wrapping_add(shift));
                    out.push(gy);
                    out.push(200_u8.saturating_sub(gy / 2));
                    out.push(255);
                }
            }
        }
        out
    }

    #[test]
    fn encodes_valid_infinite_loop_gif89a_with_exact_frames() {
        let width = 48_u32;
        let height = 60_u32;
        let frame_count = 6_usize;
        let input = GifEncodeInput {
            width,
            height,
            frame_count,
            delay_ms: 60,
            rgba_frames: make_radiant_gradient_frames(width, height, frame_count),
        };

        let gif_bytes = encode_radiant_gif_sync(&input).expect("GIF encoding must succeed");
        assert!(
            gif_bytes.len() > 32,
            "encoded GIF must be non-empty and include headers and frames"
        );
        assert_eq!(
            &gif_bytes[..6],
            b"GIF89a",
            "encoded Radiant GIF must carry GIF89a header"
        );
        assert_eq!(
            gif_bytes.last().copied(),
            Some(0x3B),
            "encoded GIF must terminate with standard 0x3B trailer byte"
        );
        // Netscape 2.0 application extension signals Repeat::Infinite in GIF89a.
        assert!(
            gif_bytes.windows(11).any(|w| w == b"NETSCAPE2.0"),
            "encoded Radiant GIF must include NETSCAPE2.0 infinite repeat extension"
        );

        let decoder = GifDecoder::new(Cursor::new(&gif_bytes)).expect("GIF must decode cleanly");
        let frames = decoder
            .into_frames()
            .collect_frames()
            .expect("all GIF frames must decode");
        assert_eq!(
            frames.len(),
            frame_count,
            "decoded GIF frame count must match input frame count"
        );
        let first_buf = frames[0].buffer();
        assert_eq!(
            (first_buf.width(), first_buf.height()),
            (width, height),
            "decoded GIF dimensions must match input"
        );
    }

    #[test]
    fn rejects_invalid_gif_dimensions_counts_delays_and_lengths() {
        let valid_rgba = vec![0_u8; 32 * 32 * 4 * 2];

        let zero_dim = GifEncodeInput {
            width: 0,
            height: 32,
            frame_count: 2,
            delay_ms: 60,
            rgba_frames: Vec::new(),
        };
        assert!(
            validate_gif_input(&zero_dim).is_err(),
            "zero width must be rejected"
        );

        let oversized = GifEncodeInput {
            width: 2048,
            height: 2048,
            frame_count: 1,
            delay_ms: 60,
            rgba_frames: Vec::new(),
        };
        assert!(
            validate_gif_input(&oversized).is_err(),
            "dimensions above MAX_GIF_DIMENSION must be rejected"
        );

        let too_many_frames = GifEncodeInput {
            width: 32,
            height: 32,
            frame_count: 61,
            delay_ms: 60,
            rgba_frames: valid_rgba.clone(),
        };
        assert!(
            validate_gif_input(&too_many_frames).is_err(),
            "frame count above MAX_GIF_FRAMES must be rejected"
        );

        let bad_delay = GifEncodeInput {
            width: 32,
            height: 32,
            frame_count: 2,
            delay_ms: 5,
            rgba_frames: valid_rgba.clone(),
        };
        assert!(
            validate_gif_input(&bad_delay).is_err(),
            "delay below MIN_GIF_DELAY_MS must be rejected"
        );

        let truncated = GifEncodeInput {
            width: 32,
            height: 32,
            frame_count: 2,
            delay_ms: 60,
            rgba_frames: valid_rgba[..valid_rgba.len() - 4].to_vec(),
        };
        assert!(
            validate_gif_input(&truncated).is_err(),
            "truncated RGBA buffer must be rejected"
        );
    }

    #[test]
    fn binary_gif_and_media_envelopes_parse_and_validate_magic_bytes() {
        let mut gif_env = Vec::new();
        gif_env.extend_from_slice(&24_u32.to_le_bytes());
        gif_env.extend_from_slice(&30_u32.to_le_bytes());
        gif_env.extend_from_slice(&2_u32.to_le_bytes());
        gif_env.extend_from_slice(&60_u32.to_le_bytes());
        gif_env.extend_from_slice(&make_radiant_gradient_frames(24, 30, 2));

        let parsed_gif =
            parse_gif_binary_envelope(&gif_env).expect("valid GIF binary envelope must parse");
        assert_eq!(parsed_gif.width, 24, "parsed width must match");
        assert_eq!(parsed_gif.height, 30, "parsed height must match");
        assert_eq!(parsed_gif.frame_count, 2, "parsed frame count must match");
        assert_eq!(parsed_gif.delay_ms, 60, "parsed delay must match");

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
            validate_flex_media_bytes(&PNG_MAGIC, "image/gif").is_err(),
            "MIME mismatch against verified magic bytes must be rejected"
        );
        assert_eq!(
            sanitize_flex_filename("   ", FlexMediaKind::Gif),
            "rtmaga_flex_card.gif",
            "blank filename must fall back to default with verified extension"
        );
    }

    #[test]
    fn ordered_dither_preserves_alpha_and_stays_in_bounds() {
        let mut pixels = vec![
            0_u8, 255, 128, 200, // (0,0)
            255, 0, 128, 123, // (1,0)
            10, 245, 50, 255, // (0,1)
            250, 5, 200, 0, // (1,1)
        ];
        apply_light_ordered_dither(&mut pixels, 2, 2);
        assert_eq!(pixels[3], 200, "alpha channel at (0,0) must not be altered");
        assert_eq!(pixels[7], 123, "alpha channel at (1,0) must not be altered");
        assert_eq!(
            pixels[11], 255,
            "alpha channel at (0,1) must not be altered"
        );
        assert_eq!(pixels[15], 0, "alpha channel at (1,1) must not be altered");
    }
}
