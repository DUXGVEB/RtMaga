// Copyright (c) 2025-2026 RtMaga (DUXGVEB). Source-available, not Open Source.
// See LICENSE and COPYRIGHT.md in the repository root for permitted uses and restrictions.

//! Clean-room A2 draw-call rectangle replay compositor (Part 7A, decision A2).
//!
//! Strictly replays the ordered `(sx, sy, sw, sh) -> (dx, dy, dw, dh)` `drawImage` rectangles
//! recorded directly from the page's own canvas execution. Contains ZERO service-specific
//! permutation math, tile formulas, keys, or constants.

use std::collections::HashMap;
use std::io::Cursor;

use image::{GenericImageView, ImageFormat, RgbaImage, imageops};
use serde::{Deserialize, Serialize};

/// Maximum canvas dimension along either axis accepted by [`compose_from_draw_ops`].
pub const MAX_COMPOSE_DIM: u32 = 16_384;

/// Maximum pixel area per composed band/canvas (16 megapixels, Part 7A.5).
pub const MAX_COMPOSE_PIXELS: u64 = 16_000_000;

/// Maximum number of recorded `drawImage` rectangles accepted for a single page.
pub const MAX_COMPOSE_OPS: usize = 4_096;

/// Single `CanvasRenderingContext2D.drawImage` rectangle recorded verbatim by the runtime hook.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DrawRectOp {
    /// Source image URL observed by the hook (fetched in Rust with safe headers).
    pub source_url: String,
    /// Source crop X coordinate in pixels.
    pub sx: u32,
    /// Source crop Y coordinate in pixels.
    pub sy: u32,
    /// Source crop width in pixels.
    pub sw: u32,
    /// Source crop height in pixels.
    pub sh: u32,
    /// Destination X coordinate on target canvas in pixels.
    pub dx: u32,
    /// Destination Y coordinate on target canvas in pixels.
    pub dy: u32,
    /// Destination width on target canvas in pixels.
    pub dw: u32,
    /// Destination height on target canvas in pixels.
    pub dh: u32,
}

/// Failure modes for clean-room A2 rectangle replay composition.
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub enum ComposeError {
    /// Target dimensions were zero, exceeded [`MAX_COMPOSE_DIM`], or exceeded [`MAX_COMPOSE_PIXELS`].
    InvalidCanvasBounds {
        /// Requested width.
        width: u32,
        /// Requested height.
        height: u32,
    },
    /// No draw operations were supplied or count exceeded [`MAX_COMPOSE_OPS`].
    InvalidOpCount(usize),
    /// Referenced source image bytes were not provided or could not be decoded as a standard raster image.
    MissingOrInvalidSource(String),
    /// A draw operation had zero area or lay outside source/destination bounds.
    OutOfBoundsOp(usize),
    /// Output encoding failed.
    EncodeFailed(String),
}

impl std::fmt::Display for ComposeError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::InvalidCanvasBounds { width, height } => {
                write!(f, "invalid canvas bounds {width}x{height}")
            }
            Self::InvalidOpCount(n) => write!(f, "invalid draw op count {n}"),
            Self::MissingOrInvalidSource(id) => {
                write!(f, "missing or unreadable draw source `{id}`")
            }
            Self::OutOfBoundsOp(idx) => write!(f, "draw op #{idx} exceeds image or canvas bounds"),
            Self::EncodeFailed(msg) => write!(f, "compose output encode failed: {msg}"),
        }
    }
}

impl std::error::Error for ComposeError {}

/// Plans vertical reading bands `(band_y, band_height)` so that no single canvas read or band
/// allocation exceeds `max_pixels_per_band` (default [`MAX_COMPOSE_PIXELS`] = 16 MP, Part 7A.5).
#[must_use]
pub fn plan_vertical_canvas_bands(
    width: u32,
    height: u32,
    max_pixels_per_band: u64,
) -> Vec<(u32, u32)> {
    if width == 0 || height == 0 {
        return Vec::new();
    }
    let cap = max_pixels_per_band.max(u64::from(width));
    let max_band_h = u32::try_from((cap / u64::from(width)).max(1)).unwrap_or(u32::MAX);
    let mut bands = Vec::new();
    let mut y = 0_u32;
    while y < height {
        let h = (height - y).min(max_band_h);
        bands.push((y, h));
        y = y.saturating_add(h);
    }
    bands
}

/// Replays ordered `drawImage` rectangle operations onto a fresh `canvas_width x canvas_height`
/// RGBA surface and encodes the resulting page as PNG bytes (A2 clean-room compositor).
///
/// # Errors
///
/// Returns [`ComposeError`] if bounds exceed mobile safety caps, any source image is missing or
/// undecodable, or a rectangle falls outside bounds.
pub fn compose_from_draw_ops<S: std::hash::BuildHasher>(
    canvas_width: u32,
    canvas_height: u32,
    sources: &HashMap<String, Vec<u8>, S>,
    ops: &[DrawRectOp],
) -> Result<Vec<u8>, ComposeError> {
    let total_pixels = u64::from(canvas_width).saturating_mul(u64::from(canvas_height));
    if canvas_width == 0
        || canvas_height == 0
        || canvas_width > MAX_COMPOSE_DIM
        || canvas_height > MAX_COMPOSE_DIM
        || total_pixels > MAX_COMPOSE_PIXELS
    {
        return Err(ComposeError::InvalidCanvasBounds {
            width: canvas_width,
            height: canvas_height,
        });
    }
    if ops.is_empty() || ops.len() > MAX_COMPOSE_OPS {
        return Err(ComposeError::InvalidOpCount(ops.len()));
    }

    // Decode each unique referenced source image once.
    let mut decoded_cache: HashMap<&str, image::DynamicImage> = HashMap::new();
    for op in ops {
        if !decoded_cache.contains_key(op.source_url.as_str()) {
            let raw = sources
                .get(&op.source_url)
                .ok_or_else(|| ComposeError::MissingOrInvalidSource(op.source_url.clone()))?;
            let img = image::load_from_memory(raw)
                .map_err(|_| ComposeError::MissingOrInvalidSource(op.source_url.clone()))?;
            decoded_cache.insert(op.source_url.as_str(), img);
        }
    }

    let mut target = RgbaImage::new(canvas_width, canvas_height);
    for (idx, op) in ops.iter().enumerate() {
        if op.sw == 0 || op.sh == 0 || op.dw == 0 || op.dh == 0 {
            return Err(ComposeError::OutOfBoundsOp(idx));
        }
        let Some(src_img) = decoded_cache.get(op.source_url.as_str()) else {
            return Err(ComposeError::MissingOrInvalidSource(op.source_url.clone()));
        };
        let (src_w, src_h) = src_img.dimensions();
        if op.sx.saturating_add(op.sw) > src_w
            || op.sy.saturating_add(op.sh) > src_h
            || op.dx.saturating_add(op.dw) > canvas_width
            || op.dy.saturating_add(op.dh) > canvas_height
        {
            return Err(ComposeError::OutOfBoundsOp(idx));
        }

        let cropped = src_img.crop_imm(op.sx, op.sy, op.sw, op.sh).to_rgba8();
        let patch = if op.sw == op.dw && op.sh == op.dh {
            cropped
        } else {
            imageops::resize(&cropped, op.dw, op.dh, imageops::FilterType::Triangle)
        };
        imageops::replace(&mut target, &patch, i64::from(op.dx), i64::from(op.dy));
    }

    let mut out = Cursor::new(Vec::new());
    image::DynamicImage::ImageRgba8(target)
        .write_to(&mut out, ImageFormat::Png)
        .map_err(|e| ComposeError::EncodeFailed(e.to_string()))?;
    Ok(out.into_inner())
}
