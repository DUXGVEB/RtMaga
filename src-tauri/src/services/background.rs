//! Local custom application background media storage, validation, and `bgmedia://` Range streaming.

use std::path::{Path, PathBuf};
use std::sync::Arc;

use base64::Engine as _;
use base64::engine::general_purpose::STANDARD;
use http::{Response, StatusCode};
use serde::Serialize;
use tauri::{AppHandle, Emitter};
use tokio::io::{AsyncReadExt as _, AsyncSeekExt as _};
use url::Url;

use crate::error::AppError;
use crate::settings::{BackgroundMediaKind, Settings, is_safe_background_filename};
use crate::state::AppState;

/// Maximum permitted raw media file size (200 MiB).
pub(crate) const MAX_BACKGROUND_BYTES: u64 = 200 * 1024 * 1024;

/// Maximum permitted cropped canvas payload size (32 MiB).
const MAX_CROPPED_IMAGE_BYTES: usize = 32 * 1024 * 1024;

/// Maximum chunk size returned per open-ended HTTP `206 Partial Content` response (2 MiB).
const RANGE_CHUNK_CAP_BYTES: u64 = 2 * 1024 * 1024;

/// Maximum whole-file direct `200 OK` read size (16 MiB); larger media requires byte-range reads.
const DIRECT_FULL_READ_CAP_BYTES: u64 = 16 * 1024 * 1024;

/// Image resolution threshold (`>= 4K`) that triggers the performance warning dialog.
const IMAGE_WARN_LONG_SIDE: u32 = 3840;
const IMAGE_WARN_SHORT_SIDE: u32 = 2160;

/// Video resolution and frame-rate thresholds (`>= 2K` or `>= 60fps`) that trigger the warning.
const VIDEO_WARN_LONG_SIDE: u32 = 2560;
const VIDEO_WARN_SHORT_SIDE: u32 = 1440;
const VIDEO_WARN_MIN_FPS: f32 = 59.5;

const ACTIVE_DIR_NAME: &str = "background";
const STAGING_DIR_NAME: &str = "bg_staging";

/// Metadata returned after picking and staging a candidate background file via Android SAF.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct PickedBackgroundPreview {
    pub cancelled: bool,
    pub staging_name: Option<String>,
    pub media_kind: BackgroundMediaKind,
    pub mime_type: Option<String>,
    pub width: u32,
    pub height: u32,
    pub fps: Option<f32>,
    pub size_bytes: u64,
    pub needs_warning: bool,
}

impl PickedBackgroundPreview {
    fn cancelled() -> Self {
        Self {
            cancelled: true,
            staging_name: None,
            media_kind: BackgroundMediaKind::None,
            mime_type: None,
            width: 0,
            height: 0,
            fps: None,
            size_bytes: 0,
            needs_warning: false,
        }
    }
}

/// Evaluates whether a picked media asset should prompt the performance warning dialog.
///
/// - Videos warn at `>= 2K` (`>= 2560` long side or `>= 1440` short side) OR `>= 60fps` (`>= 59.5`).
/// - Images warn at `>= 4K` (`>= 3840` long side or `>= 2160` short side).
pub(crate) fn needs_performance_warning(
    kind: BackgroundMediaKind,
    width: u32,
    height: u32,
    fps: Option<f32>,
) -> bool {
    let long_side = width.max(height);
    let short_side = width.min(height);
    match kind {
        BackgroundMediaKind::Image => {
            long_side >= IMAGE_WARN_LONG_SIDE || short_side >= IMAGE_WARN_SHORT_SIDE
        }
        BackgroundMediaKind::Video => {
            long_side >= VIDEO_WARN_LONG_SIDE
                || short_side >= VIDEO_WARN_SHORT_SIDE
                || fps.is_some_and(|rate| rate.is_finite() && rate >= VIDEO_WARN_MIN_FPS)
        }
        BackgroundMediaKind::None => false,
    }
}

/// Inspects raw image header magic bytes for cropped canvas output, rejecting GIF and unknown types.
pub(crate) fn detect_cropped_image_magic(bytes: &[u8]) -> Option<(&'static str, &'static str)> {
    if bytes.len() < 12 {
        return None;
    }
    if bytes.starts_with(b"GIF87a") || bytes.starts_with(b"GIF89a") {
        return None;
    }
    if bytes.starts_with(&[0xFF, 0xD8, 0xFF]) {
        return Some(("image/jpeg", "jpg"));
    }
    if bytes.starts_with(&[0x89, 0x50, 0x4E, 0x47, 0x0D, 0x0A, 0x1A, 0x0A]) {
        return Some(("image/png", "png"));
    }
    if bytes.starts_with(b"RIFF") && bytes.get(8..12) == Some(b"WEBP") {
        return Some(("image/webp", "webp"));
    }
    None
}

/// Maps a validated background file extension to its served MIME type.
fn mime_for_extension(path: &Path) -> &'static str {
    match path
        .extension()
        .and_then(|e| e.to_str())
        .map(str::to_ascii_lowercase)
        .as_deref()
    {
        Some("jpg" | "jpeg") => "image/jpeg",
        Some("png") => "image/png",
        Some("webp") => "image/webp",
        Some("avif") => "image/avif",
        Some("mp4" | "m4v" | "mov") => "video/mp4",
        Some("webm") => "video/webm",
        Some("mkv") => "video/x-matroska",
        _ => "application/octet-stream",
    }
}

/// Normalizes a reported video MIME type to a WebView-compatible content type and safe extension.
fn normalize_video_mime(mime: &str, path: &Path) -> Result<(&'static str, &'static str), AppError> {
    let lower = mime.trim().to_ascii_lowercase();
    let ext = path
        .extension()
        .and_then(|e| e.to_str())
        .map(str::to_ascii_lowercase);
    match (lower.as_str(), ext.as_deref()) {
        ("video/webm", _) | (_, Some("webm")) => Ok(("video/webm", "webm")),
        ("video/x-matroska", _) | (_, Some("mkv")) => Ok(("video/x-matroska", "mkv")),
        ("video/mp4" | "video/quicktime" | "video/x-m4v", _) | (_, Some("mp4" | "mov" | "m4v")) => {
            Ok(("video/mp4", "mp4"))
        }
        _ => Err(AppError::UnsupportedFormat {
            message: "Unsupported video format".to_owned(),
        }),
    }
}

/// Normalizes an image file extension to a safe WebView-supported MIME type.
fn normalize_image_ext(path: &Path) -> Result<(&'static str, &'static str), AppError> {
    match path
        .extension()
        .and_then(|e| e.to_str())
        .map(str::to_ascii_lowercase)
        .as_deref()
    {
        Some("jpg" | "jpeg") => Ok(("image/jpeg", "jpg")),
        Some("png") => Ok(("image/png", "png")),
        Some("webp") => Ok(("image/webp", "webp")),
        Some("avif") => Ok(("image/avif", "avif")),
        _ => Err(AppError::UnsupportedFormat {
            message: "Unsupported image format".to_owned(),
        }),
    }
}

/// Parses an HTTP `Range: bytes=...` header into an inclusive `(start, end)` byte range.
pub(crate) fn parse_http_byte_range(header: &str, total_len: u64) -> Option<(u64, u64)> {
    if total_len == 0 {
        return None;
    }
    let spec = header
        .trim()
        .strip_prefix("bytes=")
        .or_else(|| header.trim().strip_prefix("BYTES="))?
        .split(',')
        .next()?
        .trim();
    let (start_str, end_str) = spec.split_once('-')?;
    let last_idx = total_len.saturating_sub(1);

    if start_str.is_empty() {
        let suffix = end_str.trim().parse::<u64>().ok()?;
        if suffix == 0 {
            return None;
        }
        let start = total_len.saturating_sub(suffix);
        return Some((start, last_idx));
    }

    let start = start_str.trim().parse::<u64>().ok()?;
    if start >= total_len {
        return None;
    }
    let end = if end_str.trim().is_empty() {
        start
            .saturating_add(RANGE_CHUNK_CAP_BYTES.saturating_sub(1))
            .min(last_idx)
    } else {
        let requested_end = end_str.trim().parse::<u64>().ok()?.min(last_idx);
        if requested_end < start {
            return None;
        }
        requested_end.min(start.saturating_add(RANGE_CHUNK_CAP_BYTES.saturating_sub(1)))
    };
    Some((start, end))
}

fn active_dir(data_dir: &Path) -> PathBuf {
    data_dir.join(ACTIVE_DIR_NAME)
}

fn staging_dir(data_dir: &Path) -> PathBuf {
    data_dir.join(STAGING_DIR_NAME)
}

fn remove_dir_contents_except(dir: &Path, keep_name: Option<&str>) {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let name = entry.file_name();
        if let Some(keep) = keep_name
            && name.to_str() == Some(keep)
        {
            continue;
        }
        let _ = std::fs::remove_file(entry.path());
    }
}

/// Removes all active and staged background media files under `<data_dir>`.
pub(crate) fn clear_background_files(data_dir: &Path) {
    remove_dir_contents_except(&active_dir(data_dir), None);
    remove_dir_contents_except(&staging_dir(data_dir), None);
}

/// Moves a file atomically when on the same filesystem, falling back to copy + delete.
fn move_file_replacing(src: &Path, dst: &Path) -> Result<(), AppError> {
    if let Some(parent) = dst.parent() {
        std::fs::create_dir_all(parent).map_err(|e| AppError::Internal {
            message: format!("failed to prepare background directory: {e}"),
        })?;
    }
    if std::fs::rename(src, dst).is_ok() {
        return Ok(());
    }
    std::fs::copy(src, dst).map_err(|e| AppError::Internal {
        message: format!("failed to persist background media: {e}"),
    })?;
    let _ = std::fs::remove_file(src);
    Ok(())
}

/// Opens the native Android SAF media picker and stages a validated background candidate.
pub(crate) async fn pick_background(
    app: &AppHandle,
    state: &Arc<AppState>,
) -> Result<PickedBackgroundPreview, AppError> {
    let app_clone = app.clone();
    let reply = tokio::task::spawn_blocking(move || {
        crate::android_env::pick_background_media_saf(&app_clone)
    })
    .await
    .map_err(|e| AppError::Internal {
        message: format!("background picker task failed: {e}"),
    })??;

    if reply.cancelled {
        return Ok(PickedBackgroundPreview::cancelled());
    }

    let raw_temp = reply
        .temp_path
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .ok_or_else(|| AppError::Internal {
            message: "background picker returned an empty path".to_owned(),
        })?;
    let src_path = PathBuf::from(raw_temp);

    let kind = match reply.media_kind.as_deref().map(str::trim) {
        Some("image") => BackgroundMediaKind::Image,
        Some("video") => BackgroundMediaKind::Video,
        _ => {
            let _ = std::fs::remove_file(&src_path);
            return Err(AppError::UnsupportedFormat {
                message: "Unsupported media format".to_owned(),
            });
        }
    };

    if reply.size_bytes > MAX_BACKGROUND_BYTES {
        let _ = std::fs::remove_file(&src_path);
        return Err(AppError::UnsupportedFormat {
            message: "File exceeds the 200 MB limit".to_owned(),
        });
    }

    let ext = reply
        .ext
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty() && s.len() <= 8 && s.bytes().all(|b| b.is_ascii_alphanumeric()))
        .unwrap_or(match kind {
            BackgroundMediaKind::Image => "jpg",
            BackgroundMediaKind::Video => "mp4",
            BackgroundMediaKind::None => "bin",
        });

    let ts_ms = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_millis());
    let staging_name = format!("stage_{ts_ms}.{ext}");
    let stage_dir = staging_dir(&state.data_dir);
    let dst_path = stage_dir.join(&staging_name);

    remove_dir_contents_except(&stage_dir, None);
    move_file_replacing(&src_path, &dst_path)?;

    let needs_warning = needs_performance_warning(kind, reply.width, reply.height, reply.fps);
    Ok(PickedBackgroundPreview {
        cancelled: false,
        staging_name: Some(staging_name),
        media_kind: kind,
        mime_type: reply.mime_type,
        width: reply.width,
        height: reply.height,
        fps: reply.fps,
        size_bytes: reply.size_bytes,
        needs_warning,
    })
}

/// Persists updated background fields inside `Settings` and broadcasts the change.
async fn persist_background_settings(
    app: &AppHandle,
    state: &Arc<AppState>,
    kind: BackgroundMediaKind,
    file_name: Option<String>,
    mime_type: Option<String>,
) -> Result<Settings, AppError> {
    let mut next = state.current_settings().await;
    next.ui.background.kind = kind;
    next.ui.background.file_name = file_name;
    next.ui.background.mime_type = mime_type;
    next.ui.background.revision = next.ui.background.revision.wrapping_add(1).max(1);
    let saved = state.db.save_settings(&next).await?;
    {
        let mut guard = state.settings.write().await;
        *guard = saved.clone();
    }
    let _ = app.emit("settings://changed", &saved);
    Ok(saved)
}

/// Promotes a staged video into `<data_dir>/background/` and activates it in settings.
pub(crate) async fn commit_video(
    app: &AppHandle,
    state: &Arc<AppState>,
    staging_name: &str,
    mime_type: &str,
) -> Result<Settings, AppError> {
    if !is_safe_background_filename(staging_name) {
        return Err(AppError::Internal {
            message: "invalid staged background filename".to_owned(),
        });
    }
    let src_path = staging_dir(&state.data_dir).join(staging_name);
    let meta = std::fs::metadata(&src_path).map_err(|_| AppError::NotFound {
        message: "staged video no longer exists".to_owned(),
    })?;
    if meta.len() > MAX_BACKGROUND_BYTES {
        let _ = std::fs::remove_file(&src_path);
        return Err(AppError::UnsupportedFormat {
            message: "File exceeds the 200 MB limit".to_owned(),
        });
    }
    let (norm_mime, ext) = normalize_video_mime(mime_type, &src_path)?;
    let rev = state
        .current_settings()
        .await
        .ui
        .background
        .revision
        .wrapping_add(1)
        .max(1);
    let final_name = format!("bg_{rev}.{ext}");
    let dest_dir = active_dir(&state.data_dir);
    let dest_path = dest_dir.join(&final_name);

    move_file_replacing(&src_path, &dest_path)?;
    remove_dir_contents_except(&dest_dir, Some(&final_name));
    remove_dir_contents_except(&staging_dir(&state.data_dir), None);

    persist_background_settings(
        app,
        state,
        BackgroundMediaKind::Video,
        Some(final_name),
        Some(norm_mime.to_owned()),
    )
    .await
}

/// Commits either the cropped image payload or the staged image file as active background.
pub(crate) async fn commit_image(
    app: &AppHandle,
    state: &Arc<AppState>,
    staging_name: &str,
    cropped_base64: Option<&str>,
) -> Result<Settings, AppError> {
    if !is_safe_background_filename(staging_name) {
        return Err(AppError::Internal {
            message: "invalid staged background filename".to_owned(),
        });
    }
    let stage_path = staging_dir(&state.data_dir).join(staging_name);
    let dest_dir = active_dir(&state.data_dir);
    let rev = state
        .current_settings()
        .await
        .ui
        .background
        .revision
        .wrapping_add(1)
        .max(1);

    let (final_name, final_mime) = if let Some(b64) =
        cropped_base64.filter(|s| !s.trim().is_empty())
    {
        let raw_bytes = STANDARD
            .decode(b64.trim())
            .map_err(|_| AppError::CorruptedData {
                message: "Invalid cropped image data".to_owned(),
            })?;
        if raw_bytes.len() > MAX_CROPPED_IMAGE_BYTES {
            return Err(AppError::UnsupportedFormat {
                message: "Cropped image exceeds allowed size".to_owned(),
            });
        }
        let (mime, ext) =
            detect_cropped_image_magic(&raw_bytes).ok_or_else(|| AppError::UnsupportedFormat {
                message: "Unsupported cropped image format".to_owned(),
            })?;
        let name = format!("bg_{rev}.{ext}");
        let tmp_path = dest_dir.join(format!("{name}.tmp"));
        let final_path = dest_dir.join(&name);
        std::fs::create_dir_all(&dest_dir).map_err(|e| AppError::Internal {
            message: format!("failed to prepare background directory: {e}"),
        })?;
        std::fs::write(&tmp_path, &raw_bytes).map_err(|e| AppError::Internal {
            message: format!("failed to write cropped background: {e}"),
        })?;
        std::fs::rename(&tmp_path, &final_path).map_err(|e| AppError::Internal {
            message: format!("failed to finalize cropped background: {e}"),
        })?;
        (name, mime)
    } else {
        if !stage_path.exists() {
            return Err(AppError::NotFound {
                message: "staged image no longer exists".to_owned(),
            });
        }
        let (mime, ext) = normalize_image_ext(&stage_path)?;
        let name = format!("bg_{rev}.{ext}");
        move_file_replacing(&stage_path, &dest_dir.join(&name))?;
        (name, mime)
    };

    remove_dir_contents_except(&dest_dir, Some(&final_name));
    remove_dir_contents_except(&staging_dir(&state.data_dir), None);

    persist_background_settings(
        app,
        state,
        BackgroundMediaKind::Image,
        Some(final_name),
        Some(final_mime.to_owned()),
    )
    .await
}

/// Deletes any staged candidate background file when the user cancels a warning or crop step.
pub(crate) fn discard_staged(state: &Arc<AppState>, staging_name: Option<&str>) {
    let dir = staging_dir(&state.data_dir);
    if let Some(name) = staging_name
        && is_safe_background_filename(name)
    {
        let _ = std::fs::remove_file(dir.join(name));
        return;
    }
    remove_dir_contents_except(&dir, None);
}

/// Removes the custom background and restores the default theme canvas.
pub(crate) async fn clear_background(
    app: &AppHandle,
    state: &Arc<AppState>,
) -> Result<Settings, AppError> {
    clear_background_files(&state.data_dir);
    persist_background_settings(app, state, BackgroundMediaKind::None, None, None).await
}

fn simple_response(status: StatusCode, body: &[u8]) -> Response<Vec<u8>> {
    Response::builder()
        .status(status)
        .header("Access-Control-Allow-Origin", "*")
        .body(body.to_vec())
        .unwrap_or_else(|_| Response::new(Vec::new()))
}

async fn serve_partial_range(
    file: &mut tokio::fs::File,
    start: u64,
    end: u64,
    total_len: u64,
    content_type: &str,
    cache_control: &str,
) -> Response<Vec<u8>> {
    let chunk_len_u64 = end.saturating_sub(start).saturating_add(1);
    let Ok(chunk_len) = usize::try_from(chunk_len_u64) else {
        return simple_response(StatusCode::INTERNAL_SERVER_ERROR, b"range overflow");
    };
    if start > 0 && file.seek(std::io::SeekFrom::Start(start)).await.is_err() {
        return simple_response(StatusCode::INTERNAL_SERVER_ERROR, b"seek failed");
    }
    let mut buf = vec![0_u8; chunk_len];
    if file.read_exact(&mut buf).await.is_err() {
        return simple_response(StatusCode::INTERNAL_SERVER_ERROR, b"read failed");
    }
    Response::builder()
        .status(StatusCode::PARTIAL_CONTENT)
        .header("Content-Type", content_type)
        .header("Accept-Ranges", "bytes")
        .header("Content-Range", format!("bytes {start}-{end}/{total_len}"))
        .header("Content-Length", chunk_len.to_string())
        .header("Cache-Control", cache_control)
        .header("Access-Control-Allow-Origin", "*")
        .body(buf)
        .unwrap_or_else(|_| Response::new(Vec::new()))
}

/// Serves active and staged background media over `bgmedia://` with HTTP `206 Partial Content` support.
pub(crate) async fn handle_protocol_request(
    state: &AppState,
    uri: &str,
    range_header: Option<&str>,
) -> Response<Vec<u8>> {
    let Ok(parsed) = Url::parse(uri) else {
        return simple_response(StatusCode::BAD_REQUEST, b"invalid uri");
    };
    let mut segs = parsed.path().trim_start_matches('/').split('/');
    let Some(scope) = segs.next() else {
        return simple_response(StatusCode::BAD_REQUEST, b"missing scope");
    };
    let Some(file_name) = segs.next() else {
        return simple_response(StatusCode::BAD_REQUEST, b"missing filename");
    };
    if segs.next().is_some() || !is_safe_background_filename(file_name) {
        return simple_response(StatusCode::FORBIDDEN, b"invalid path");
    }

    let (base_dir, cache_control) = match scope {
        "active" => (
            active_dir(&state.data_dir),
            "private, max-age=31536000, immutable",
        ),
        "staging" => (staging_dir(&state.data_dir), "no-store"),
        _ => return simple_response(StatusCode::NOT_FOUND, b"unknown scope"),
    };

    let full_path = base_dir.join(file_name);
    let Ok(mut file) = tokio::fs::File::open(&full_path).await else {
        return simple_response(StatusCode::NOT_FOUND, b"not found");
    };
    let Ok(meta) = file.metadata().await else {
        return simple_response(StatusCode::NOT_FOUND, b"no metadata");
    };
    let total_len = meta.len();
    let content_type = mime_for_extension(&full_path);

    if let Some(range_raw) = range_header {
        let Some((start, end)) = parse_http_byte_range(range_raw, total_len) else {
            return Response::builder()
                .status(StatusCode::RANGE_NOT_SATISFIABLE)
                .header("Content-Range", format!("bytes */{total_len}"))
                .header("Access-Control-Allow-Origin", "*")
                .body(Vec::new())
                .unwrap_or_else(|_| Response::new(Vec::new()));
        };
        return serve_partial_range(
            &mut file,
            start,
            end,
            total_len,
            content_type,
            cache_control,
        )
        .await;
    }

    if total_len > DIRECT_FULL_READ_CAP_BYTES {
        let end = RANGE_CHUNK_CAP_BYTES
            .saturating_sub(1)
            .min(total_len.saturating_sub(1));
        return serve_partial_range(&mut file, 0, end, total_len, content_type, cache_control)
            .await;
    }

    let Ok(full_len) = usize::try_from(total_len) else {
        return simple_response(StatusCode::INTERNAL_SERVER_ERROR, b"size overflow");
    };
    let mut buf = Vec::with_capacity(full_len);
    if file.read_to_end(&mut buf).await.is_err() {
        return simple_response(StatusCode::INTERNAL_SERVER_ERROR, b"read failed");
    }
    Response::builder()
        .status(StatusCode::OK)
        .header("Content-Type", content_type)
        .header("Accept-Ranges", "bytes")
        .header("Content-Length", buf.len().to_string())
        .header("Cache-Control", cache_control)
        .header("Access-Control-Allow-Origin", "*")
        .body(buf)
        .unwrap_or_else(|_| Response::new(Vec::new()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn performance_warning_thresholds_match_rules() {
        assert!(!needs_performance_warning(
            BackgroundMediaKind::Image,
            2560,
            1440,
            None
        ));
        assert!(needs_performance_warning(
            BackgroundMediaKind::Image,
            3840,
            2160,
            None
        ));
        assert!(needs_performance_warning(
            BackgroundMediaKind::Image,
            2160,
            3840,
            None
        ));
        assert!(needs_performance_warning(
            BackgroundMediaKind::Image,
            4000,
            1800,
            None
        ));

        assert!(!needs_performance_warning(
            BackgroundMediaKind::Video,
            1920,
            1080,
            Some(30.0)
        ));
        assert!(needs_performance_warning(
            BackgroundMediaKind::Video,
            1920,
            1080,
            Some(60.0)
        ));
        assert!(needs_performance_warning(
            BackgroundMediaKind::Video,
            1920,
            1080,
            Some(59.94)
        ));
        assert!(needs_performance_warning(
            BackgroundMediaKind::Video,
            2560,
            1440,
            Some(30.0)
        ));
        assert!(needs_performance_warning(
            BackgroundMediaKind::Video,
            1440,
            2560,
            Some(24.0)
        ));
        assert!(!needs_performance_warning(
            BackgroundMediaKind::None,
            7680,
            4320,
            Some(120.0)
        ));
    }

    #[test]
    fn cropped_image_magic_rejects_gif_and_accepts_popular_formats() {
        assert_eq!(detect_cropped_image_magic(b"GIF89a1234567890"), None);
        assert_eq!(detect_cropped_image_magic(b"GIF87a1234567890"), None);
        assert_eq!(
            detect_cropped_image_magic(&[0xFF, 0xD8, 0xFF, 0xE0, 0, 0, 0, 0, 0, 0, 0, 0]),
            Some(("image/jpeg", "jpg"))
        );
        assert_eq!(
            detect_cropped_image_magic(&[
                0x89, 0x50, 0x4E, 0x47, 0x0D, 0x0A, 0x1A, 0x0A, 0, 0, 0, 0
            ]),
            Some(("image/png", "png"))
        );
        assert_eq!(
            detect_cropped_image_magic(b"RIFF\x00\x00\x00\x00WEBP1234"),
            Some(("image/webp", "webp"))
        );
    }

    #[test]
    fn byte_range_parser_clamps_open_ended_ranges() {
        assert_eq!(parse_http_byte_range("bytes=0-99", 500), Some((0, 99)));
        assert_eq!(parse_http_byte_range("bytes=0-", 500), Some((0, 499)));
        assert_eq!(
            parse_http_byte_range("bytes=0-", 10_000_000),
            Some((0, RANGE_CHUNK_CAP_BYTES - 1))
        );
        assert_eq!(parse_http_byte_range("bytes=-100", 500), Some((400, 499)));
        assert_eq!(parse_http_byte_range("bytes=500-600", 500), None);
    }
}
