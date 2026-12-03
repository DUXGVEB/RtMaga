// Copyright (c) 2025-2026 RtMaga (DUXGVEB). Source-available, not Open Source.
// See LICENSE and COPYRIGHT.md in the repository root for permitted uses and restrictions.

//! Manga Flex Share Card backend service: off-runtime Radiant GIF encoding, native media save
//! (Windows save dialog / Pictures fallback, Android `MediaStore` via `FlexSharePlugin`), and
//! native clipboard image/file handoff (Windows `arboard`, Android `FileProvider` URI).

#[cfg(not(target_os = "android"))]
use std::borrow::Cow;
use std::collections::VecDeque;
use std::io::Cursor;
use std::path::Path;
#[cfg(target_os = "android")]
use std::path::PathBuf;

use base64::Engine as _;
use base64::engine::general_purpose::STANDARD as BASE64_STANDARD;
use image::codecs::gif::{GifEncoder, Repeat};
use image::{Delay, Frame, RgbaImage};
use serde::{Deserialize, Serialize};
use tauri::AppHandle;
#[cfg(not(target_os = "android"))]
use tauri::Manager;
use tauri::ipc::{InvokeBody, Request, Response};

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

/// Hard ceiling for pixels in a single Radiant GIF frame (`1080 * 1080`).
const MAX_GIF_PIXELS_PER_FRAME: usize = 1080 * 1080;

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

/// Validated Radiant GIF geometry and exact byte bounds computed strictly before allocation.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct GifHeaderSpec {
    pub width: u32,
    pub height: u32,
    pub frame_count: usize,
    pub delay_ms: u32,
    pub frame_bytes: usize,
    pub total_rgba_bytes: usize,
}

/// Validated input for encoding an animated Radiant Flex Card GIF from a flat RGBA buffer.
#[cfg(test)]
#[derive(Debug, Clone)]
pub(crate) struct GifEncodeInput {
    pub width: u32,
    pub height: u32,
    pub frame_count: usize,
    pub delay_ms: u32,
    pub rgba_frames: Vec<u8>,
}

/// Frame-chunked Radiant GIF input allowing the encoder to consume and `drop()` each RGBA frame
/// immediately after encoding without holding a redundant clone or full contiguous buffer.
#[derive(Debug)]
pub(crate) struct GifFrameStreamInput {
    pub spec: GifHeaderSpec,
    pub frames: VecDeque<Vec<u8>>,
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

/// Result returned after sharing a Flex Card PNG or GIF via native OS share sheet or fallback.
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

/// Validates GIF header dimensions, per-frame pixel ceiling, frame count, timing delay, and exact
/// total RGBA byte size strictly before any heap allocation occurs.
///
/// # Errors
///
/// Returns [`AppError::InvalidImageFormat`] if any constraint overflows or exceeds limits.
pub(crate) fn validate_gif_header_bounds(
    width: u32,
    height: u32,
    frame_count: usize,
    delay_ms: u32,
) -> Result<GifHeaderSpec, AppError> {
    if !(MIN_GIF_DIMENSION..=MAX_GIF_DIMENSION).contains(&width)
        || !(MIN_GIF_DIMENSION..=MAX_GIF_DIMENSION).contains(&height)
    {
        return Err(AppError::InvalidImageFormat {
            message: format!(
                "GIF dimensions {width}x{height} are outside supported range ({MIN_GIF_DIMENSION}..={MAX_GIF_DIMENSION})"
            ),
        });
    }
    if frame_count == 0 || frame_count > MAX_GIF_FRAMES {
        return Err(AppError::InvalidImageFormat {
            message: format!(
                "GIF frame count {frame_count} is outside supported range (1..={MAX_GIF_FRAMES})"
            ),
        });
    }
    if !(MIN_GIF_DELAY_MS..=MAX_GIF_DELAY_MS).contains(&delay_ms) {
        return Err(AppError::InvalidImageFormat {
            message: format!(
                "GIF frame delay {delay_ms}ms is outside supported range ({MIN_GIF_DELAY_MS}..={MAX_GIF_DELAY_MS}ms)"
            ),
        });
    }

    let width_usize = usize::try_from(width).map_err(|_| AppError::InvalidImageFormat {
        message: "GIF width overflow".to_owned(),
    })?;
    let height_usize = usize::try_from(height).map_err(|_| AppError::InvalidImageFormat {
        message: "GIF height overflow".to_owned(),
    })?;
    let pixels_per_frame =
        width_usize
            .checked_mul(height_usize)
            .ok_or_else(|| AppError::InvalidImageFormat {
                message: "GIF pixel count overflow".to_owned(),
            })?;
    if pixels_per_frame > MAX_GIF_PIXELS_PER_FRAME {
        return Err(AppError::InvalidImageFormat {
            message: "GIF frame pixel count exceeds maximum bound".to_owned(),
        });
    }
    let frame_bytes =
        pixels_per_frame
            .checked_mul(4)
            .ok_or_else(|| AppError::InvalidImageFormat {
                message: "GIF frame byte stride overflow".to_owned(),
            })?;
    let total_rgba_bytes =
        frame_bytes
            .checked_mul(frame_count)
            .ok_or_else(|| AppError::InvalidImageFormat {
                message: "GIF frame buffer size overflow".to_owned(),
            })?;
    if total_rgba_bytes > MAX_GIF_RAW_INPUT_BYTES {
        return Err(AppError::InvalidImageFormat {
            message: "GIF frame buffer exceeds 96 MiB limit".to_owned(),
        });
    }

    Ok(GifHeaderSpec {
        width,
        height,
        frame_count,
        delay_ms,
        frame_bytes,
        total_rgba_bytes,
    })
}

fn parse_gif_binary_header_and_slice(raw: &[u8]) -> Result<(GifHeaderSpec, &[u8]), AppError> {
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

    // Strict pre-allocation bounds check: malformed headers are rejected with zero heap allocation.
    let spec = validate_gif_header_bounds(width, height, frame_count, delay_ms)?;
    let payload = &raw[GIF_BINARY_HEADER_BYTES..];
    if payload.len() != spec.total_rgba_bytes {
        return Err(AppError::InvalidImageFormat {
            message: format!(
                "GIF RGBA buffer length mismatch: expected {} bytes, got {}",
                spec.total_rgba_bytes,
                payload.len()
            ),
        });
    }
    Ok((spec, payload))
}

/// Parses a raw binary GIF frame envelope:
/// `[width: u32_le, height: u32_le, frame_count: u32_le, delay_ms: u32_le, rgba_bytes...]`.
///
/// Validates all pixel, frame, delay, and total-byte bounds strictly before allocating.
///
/// # Errors
///
/// Returns [`AppError::InvalidImageFormat`] if the header is truncated or dimensions/byte counts
/// fail validation.
#[cfg(test)]
pub(crate) fn parse_gif_binary_envelope(raw: &[u8]) -> Result<GifEncodeInput, AppError> {
    let (spec, payload) = parse_gif_binary_header_and_slice(raw)?;
    Ok(GifEncodeInput {
        width: spec.width,
        height: spec.height,
        frame_count: spec.frame_count,
        delay_ms: spec.delay_ms,
        rgba_frames: payload.to_vec(),
    })
}

/// Parses a raw binary GIF frame envelope into independent per-frame owned buffers so the
/// background encoder can encode and immediately `drop()` each frame one by one.
///
/// # Errors
///
/// Returns [`AppError::InvalidImageFormat`] if header bounds or exact byte length fail validation.
pub(crate) fn parse_gif_binary_envelope_streamed(
    raw: &[u8],
) -> Result<GifFrameStreamInput, AppError> {
    let (spec, payload) = parse_gif_binary_header_and_slice(raw)?;
    let mut frames = VecDeque::with_capacity(spec.frame_count);
    for chunk in payload.chunks_exact(spec.frame_bytes) {
        frames.push_back(chunk.to_vec());
    }
    Ok(GifFrameStreamInput { spec, frames })
}

/// Validates dimensions, frame count, timing delay, and exact RGBA buffer size for GIF encoding.
///
/// # Errors
///
/// Returns [`AppError::InvalidImageFormat`] if any constraint is violated.
#[cfg(test)]
pub(crate) fn validate_gif_input(input: &GifEncodeInput) -> Result<(), AppError> {
    let spec =
        validate_gif_header_bounds(input.width, input.height, input.frame_count, input.delay_ms)?;
    if input.rgba_frames.len() != spec.total_rgba_bytes {
        return Err(AppError::InvalidImageFormat {
            message: format!(
                "GIF RGBA buffer length mismatch: expected {} bytes, got {}",
                spec.total_rgba_bytes,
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

/// Encodes a single owned RGBA frame buffer in-place (ordered dither -> GIF frame) and immediately
/// drops the consumed frame allocation once written to the encoder.
fn encode_owned_gif_frame(
    gif_encoder: &mut GifEncoder<&mut Cursor<&mut Vec<u8>>>,
    mut frame_rgba: Vec<u8>,
    spec: GifHeaderSpec,
    delay: Delay,
    frame_idx: usize,
) -> Result<(), AppError> {
    if frame_rgba.len() != spec.frame_bytes {
        return Err(AppError::InvalidImageFormat {
            message: format!(
                "GIF frame {frame_idx} byte length mismatch: expected {}, got {}",
                spec.frame_bytes,
                frame_rgba.len()
            ),
        });
    }
    apply_light_ordered_dither(&mut frame_rgba, spec.width, spec.height);
    let img = RgbaImage::from_raw(spec.width, spec.height, frame_rgba).ok_or_else(|| {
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
    // `frame` (and its owned RGBA buffer) is consumed and dropped right here before the next frame.
    Ok(())
}

/// Streams frame-chunked RGBA buffers into an infinite-loop `GIF89a` byte stream, popping and
/// immediately dropping each frame buffer after encoding to minimize peak RSS inside
/// `spawn_blocking`.
///
/// # Errors
///
/// Returns [`AppError::InvalidImageFormat`] if bounds or frame counts are invalid or
/// [`AppError::Internal`] if GIF encoding fails.
pub(crate) fn encode_radiant_gif_streamed(input: GifFrameStreamInput) -> Result<Vec<u8>, AppError> {
    let GifFrameStreamInput { spec, mut frames } = input;
    let verified =
        validate_gif_header_bounds(spec.width, spec.height, spec.frame_count, spec.delay_ms)?;
    if frames.len() != verified.frame_count {
        return Err(AppError::InvalidImageFormat {
            message: format!(
                "GIF frame queue count mismatch: expected {}, got {}",
                verified.frame_count,
                frames.len()
            ),
        });
    }

    let mut gif_bytes = Vec::with_capacity(256 * 1024);
    {
        let mut cursor = Cursor::new(&mut gif_bytes);
        let mut gif_encoder = GifEncoder::new_with_speed(&mut cursor, RADIANT_GIF_QUANT_SPEED);
        gif_encoder
            .set_repeat(Repeat::Infinite)
            .map_err(|err| AppError::Internal {
                message: format!("failed to configure infinite GIF repeat loop: {err}"),
            })?;

        let delay = Delay::from_numer_denom_ms(verified.delay_ms, 1);

        for frame_idx in 0..verified.frame_count {
            let frame_rgba = frames
                .pop_front()
                .ok_or_else(|| AppError::InvalidImageFormat {
                    message: format!("missing GIF frame {frame_idx} in frame queue"),
                })?;
            encode_owned_gif_frame(&mut gif_encoder, frame_rgba, verified, delay, frame_idx)?;
        }
    }
    drop(frames);

    if gif_bytes.len() < 6 || (&gif_bytes[..6] != b"GIF89a" && &gif_bytes[..6] != b"GIF87a") {
        return Err(AppError::Internal {
            message: "GIF encoder produced invalid GIF header".to_owned(),
        });
    }
    if gif_bytes.len() > MAX_MEDIA_PAYLOAD_BYTES {
        return Err(AppError::InvalidImageFormat {
            message: "encoded Radiant GIF exceeds 64 MiB limit".to_owned(),
        });
    }

    gif_bytes.shrink_to_fit();
    Ok(gif_bytes)
}

/// Encodes validated RGBA frames into an infinite-loop `GIF89a` byte stream using `image`'s
/// `GifEncoder` with tuned `NeuQuant` speed and light ordered dithering.
///
/// # Errors
///
/// Returns [`AppError::InvalidImageFormat`] if frame dimensions/buffers are invalid or
/// [`AppError::Internal`] if GIF encoding fails.
#[cfg(test)]
pub(crate) fn encode_radiant_gif_sync(input: &GifEncodeInput) -> Result<Vec<u8>, AppError> {
    let spec =
        validate_gif_header_bounds(input.width, input.height, input.frame_count, input.delay_ms)?;
    if input.rgba_frames.len() != spec.total_rgba_bytes {
        return Err(AppError::InvalidImageFormat {
            message: format!(
                "GIF RGBA buffer length mismatch: expected {} bytes, got {}",
                spec.total_rgba_bytes,
                input.rgba_frames.len()
            ),
        });
    }

    let mut gif_bytes = Vec::with_capacity(256 * 1024);
    {
        let mut cursor = Cursor::new(&mut gif_bytes);
        let mut gif_encoder = GifEncoder::new_with_speed(&mut cursor, RADIANT_GIF_QUANT_SPEED);
        gif_encoder
            .set_repeat(Repeat::Infinite)
            .map_err(|err| AppError::Internal {
                message: format!("failed to configure infinite GIF repeat loop: {err}"),
            })?;

        let delay = Delay::from_numer_denom_ms(spec.delay_ms, 1);

        for (frame_idx, chunk) in input.rgba_frames.chunks_exact(spec.frame_bytes).enumerate() {
            encode_owned_gif_frame(&mut gif_encoder, chunk.to_vec(), spec, delay, frame_idx)?;
        }
    }

    if gif_bytes.len() < 6 || (&gif_bytes[..6] != b"GIF89a" && &gif_bytes[..6] != b"GIF87a") {
        return Err(AppError::Internal {
            message: "GIF encoder produced invalid GIF header".to_owned(),
        });
    }
    if gif_bytes.len() > MAX_MEDIA_PAYLOAD_BYTES {
        return Err(AppError::InvalidImageFormat {
            message: "encoded Radiant GIF exceeds 64 MiB limit".to_owned(),
        });
    }

    gif_bytes.shrink_to_fit();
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

/// Maximum encoded base64 character length for a given decoded byte ceiling.
const fn max_base64_encoded_len(max_decoded_bytes: usize) -> usize {
    max_decoded_bytes.div_ceil(3).saturating_mul(4)
}

fn parse_gif_request_streamed(request: &Request<'_>) -> Result<GifFrameStreamInput, AppError> {
    match request.body() {
        InvokeBody::Raw(bytes) => parse_gif_binary_envelope_streamed(bytes),
        InvokeBody::Json(value) => {
            // Deserialize directly from borrowed `Value` (avoids cloning up to 128 MiB JSON).
            let parsed = GifEncodeJsonPayload::deserialize(value).map_err(|err| {
                AppError::InvalidImageFormat {
                    message: format!("invalid GIF JSON payload: {err}"),
                }
            })?;
            let spec = validate_gif_header_bounds(
                parsed.width,
                parsed.height,
                parsed.frame_count,
                parsed.delay_ms,
            )?;
            let trimmed = parsed.rgba_base64.trim();
            let max_b64 = max_base64_encoded_len(spec.total_rgba_bytes);
            if trimmed.len() > max_b64 {
                return Err(AppError::InvalidImageFormat {
                    message: format!(
                        "GIF base64 payload length {} exceeds maximum allowed {max_b64}",
                        trimmed.len()
                    ),
                });
            }

            let mut raw_rgba = Vec::with_capacity(spec.total_rgba_bytes);
            BASE64_STANDARD
                .decode_vec(trimmed, &mut raw_rgba)
                .map_err(|err| AppError::InvalidImageFormat {
                    message: format!("invalid base64 RGBA frames: {err}"),
                })?;
            // Release base64 string immediately before splitting into per-frame buffers.
            drop(parsed);

            if raw_rgba.len() != spec.total_rgba_bytes {
                return Err(AppError::InvalidImageFormat {
                    message: format!(
                        "GIF RGBA buffer length mismatch: expected {} bytes, got {}",
                        spec.total_rgba_bytes,
                        raw_rgba.len()
                    ),
                });
            }

            let mut frames = VecDeque::with_capacity(spec.frame_count);
            for chunk in raw_rgba.chunks_exact(spec.frame_bytes) {
                frames.push_back(chunk.to_vec());
            }
            drop(raw_rgba);

            Ok(GifFrameStreamInput { spec, frames })
        }
    }
}

fn parse_media_request(request: &Request<'_>) -> Result<FlexMediaInput, AppError> {
    match request.body() {
        InvokeBody::Raw(bytes) => parse_media_binary_envelope(bytes),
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

/// Encodes Radiant GIF RGBA frames off the async runtime via `tokio::task::spawn_blocking` and
/// returns the encoded `GIF89a` bytes directly as a binary Tauri IPC [`Response`].
///
/// # Errors
///
/// Returns [`AppError`] if input framing/validation fails or background GIF encoding fails.
pub(crate) async fn export_flex_card_gif(request: &Request<'_>) -> Result<Response, AppError> {
    let input = parse_gif_request_streamed(request)?;
    let gif_bytes = tokio::task::spawn_blocking(move || encode_radiant_gif_streamed(input))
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

/// Shares a rendered Flex Card PNG or Radiant GIF via native OS share sheet on Android
/// (`Intent.ACTION_SEND` + `FileProvider`), falling back to native clipboard handoff on desktop.
///
/// # Errors
///
/// Returns [`AppError`] if the payload is invalid or native share/clipboard handoff fails.
pub(crate) async fn share_flex_card_media(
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
        let clip = copy_clipboard_desktop(app, media).await?;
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
                set_rgba_clipboard(&mut clipboard, media.bytes, image::ImageFormat::Png)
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
                    drop(media.bytes);
                    return Ok("file_drop".to_owned());
                }
                set_rgba_clipboard(&mut clipboard, media.bytes, image::ImageFormat::Gif)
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
    use std::io::Cursor;

    use image::AnimationDecoder as _;
    use image::codecs::gif::GifDecoder;

    use super::{
        FlexMediaKind, GifEncodeInput, GifFrameStreamInput, PNG_MAGIC, apply_light_ordered_dither,
        encode_radiant_gif_streamed, encode_radiant_gif_sync, parse_gif_binary_envelope,
        parse_gif_binary_envelope_streamed, parse_media_binary_envelope, sanitize_flex_filename,
        validate_flex_media_bytes, validate_gif_header_bounds, validate_gif_input,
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

    #[test]
    fn streamed_gif_encoder_matches_sync_output_and_chunks_frames() {
        let width = 36_u32;
        let height = 44_u32;
        let frame_count = 4_usize;
        let delay_ms = 60_u32;
        let raw_frames = make_radiant_gradient_frames(width, height, frame_count);

        let mut env = Vec::with_capacity(16 + raw_frames.len());
        env.extend_from_slice(&width.to_le_bytes());
        env.extend_from_slice(&height.to_le_bytes());
        env.extend_from_slice(&(u32::try_from(frame_count).expect("fits u32")).to_le_bytes());
        env.extend_from_slice(&delay_ms.to_le_bytes());
        env.extend_from_slice(&raw_frames);

        let streamed = parse_gif_binary_envelope_streamed(&env)
            .expect("valid binary envelope must parse into streamed frames");
        assert_eq!(
            streamed.frames.len(),
            frame_count,
            "streamed queue must contain exactly one buffer per frame"
        );
        assert!(
            streamed
                .frames
                .iter()
                .all(|f| f.len() == streamed.spec.frame_bytes),
            "each streamed frame must match exact per-frame RGBA byte length"
        );

        let streamed_gif =
            encode_radiant_gif_streamed(streamed).expect("streamed GIF encoding must succeed");
        let sync_gif = encode_radiant_gif_sync(&GifEncodeInput {
            width,
            height,
            frame_count,
            delay_ms,
            rgba_frames: raw_frames,
        })
        .expect("sync GIF encoding must succeed");

        assert_eq!(
            streamed_gif, sync_gif,
            "streamed encoder must produce byte-for-byte identical GIF89a output"
        );
    }

    #[test]
    fn rejects_oom_triggering_gif_headers_strictly_before_allocation() {
        // 1080x1080x25 passes individual field checks (16..=1080, 1..=60) yet totals 116.64 MiB > 96 MiB!
        assert!(
            validate_gif_header_bounds(1080, 1080, 25, 60).is_err(),
            "header exceeding 96 MiB raw RGBA ceiling must be rejected before allocation"
        );
        assert!(
            validate_gif_header_bounds(u32::MAX, u32::MAX, 1, 60).is_err(),
            "extreme u32::MAX dimensions must be rejected without arithmetic overflow"
        );

        // Header-only 16-byte envelope claiming 1080x1080x25 must fail cleanly with zero large allocation.
        let mut oom_header = Vec::with_capacity(16);
        oom_header.extend_from_slice(&1080_u32.to_le_bytes());
        oom_header.extend_from_slice(&1080_u32.to_le_bytes());
        oom_header.extend_from_slice(&25_u32.to_le_bytes());
        oom_header.extend_from_slice(&60_u32.to_le_bytes());
        assert!(
            parse_gif_binary_envelope_streamed(&oom_header).is_err(),
            "oversized header-only binary envelope must be rejected"
        );
        assert!(
            parse_gif_binary_envelope(&oom_header).is_err(),
            "oversized header-only flat binary envelope must be rejected"
        );

        // Streamed encoder must also reject mismatched queue counts or corrupted frame lengths.
        let valid_spec = validate_gif_header_bounds(16, 16, 2, 60).expect("16x16x2 is valid");
        let short_queue = GifFrameStreamInput {
            spec: valid_spec,
            frames: std::collections::VecDeque::from(vec![vec![0_u8; valid_spec.frame_bytes]]),
        };
        assert!(
            encode_radiant_gif_streamed(short_queue).is_err(),
            "missing frame in queue must be rejected"
        );

        let bad_frame_len = GifFrameStreamInput {
            spec: valid_spec,
            frames: std::collections::VecDeque::from(vec![
                vec![0_u8; valid_spec.frame_bytes],
                vec![0_u8; valid_spec.frame_bytes - 4],
            ]),
        };
        assert!(
            encode_radiant_gif_streamed(bad_frame_len).is_err(),
            "truncated per-frame RGBA buffer must be rejected"
        );
    }
}
