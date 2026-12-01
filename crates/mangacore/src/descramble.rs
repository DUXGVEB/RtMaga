//! Pure-Rust metadata-driven image/tile and XOR descrambling for Japanese manga viewers.
//!
//! Supports three canonical mechanisms without any hardcoded third-party work URLs or secrets:
//! - [`DescrambleSpec::GigaViewerGrid`]: `GigaViewer` / Hatena 4×4 block transpose leaving
//!   right and bottom remainder strips untouched.
//! - [`DescrambleSpec::TilePermutation`]: Row-major tile permutation grids (`Comici+`, `Magapoke`,
//!   `pixiv Comic`, `MangaZ`), with optional explicit tile dimensions or automatic `W/cols × H/rows`.
//! - [`DescrambleSpec::XorMask`]: Repeating byte-level XOR unmasking (`KadoComi`, `MANGA Plus`,
//!   `Niconico Seiga`) without lossy re-encoding.

use std::io::Cursor;

use image::codecs::png::{CompressionType, FilterType, PngEncoder};
use image::{ImageEncoder, RgbaImage};

use crate::error::ScrapeError;
use crate::model::DescrambleSpec;
use crate::resolver::inspect_image_bytes;

/// Maximum pixel dimension allowed when decoding a raster image for tile descrambling.
const MAX_DESCRAMBLE_DIM: u32 = 16_384;

/// Maximum pixel area (`width * height`) allowed for tile descrambling (64 megapixels).
const MAX_DESCRAMBLE_PIXELS: u64 = 64 * 1024 * 1024;

/// Output of [`descramble_image`], carrying ready-to-render image bytes and canonical MIME type.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DescrambledImage {
    /// Descrambled image bytes ready for caching and `WebView` display.
    pub bytes: Vec<u8>,
    /// Canonical MIME content type (e.g. `"image/png"` or `"image/jpeg"`).
    pub content_type: String,
}

/// Applies `spec` to `raw_bytes` and returns ready-to-render image bytes and MIME type.
///
/// - For [`DescrambleSpec::XorMask`], unmasking operates directly on raw bytes without re-encoding
///   and validates the resulting binary image header via [`inspect_image_bytes`].
/// - For [`DescrambleSpec::GigaViewerGrid`] and [`DescrambleSpec::TilePermutation`], tiles are
///   blitted onto a destination canvas (preserving any right/bottom remainder strips intact) and
///   encoded as fast lossless PNG to avoid double-JPEG generation loss.
///
/// # Errors
///
/// Returns [`ScrapeError::CorruptedData`] if `spec` is malformed (e.g. invalid hex key or non-
/// permutation order), if decoding fails, or if the image exceeds safe dimension bounds.
pub fn descramble_image(
    raw_bytes: &[u8],
    spec: &DescrambleSpec,
    declared_content_type: Option<&str>,
) -> Result<DescrambledImage, ScrapeError> {
    if raw_bytes.is_empty() {
        return Err(ScrapeError::CorruptedData {
            detail: "cannot descramble empty image payload".to_owned(),
        });
    }

    match spec {
        DescrambleSpec::XorMask { key_hex } => {
            let unmasked = apply_xor_mask(raw_bytes, key_hex)?;
            let content_type = match inspect_image_bytes(&unmasked) {
                Ok(info) => info.format.mime_type().to_owned(),
                Err(err) => {
                    return Err(ScrapeError::CorruptedData {
                        detail: format!("XOR-descrambled payload is not a valid image: {err:?}"),
                    });
                }
            };
            Ok(DescrambledImage {
                bytes: unmasked,
                content_type,
            })
        }
        DescrambleSpec::GigaViewerGrid {
            cols,
            rows,
            divide_num,
            multiple,
        } => {
            let src = decode_rgba_bounded(raw_bytes)?;
            let dst = descramble_gigaviewer_rgba(&src, *cols, *rows, *divide_num, *multiple)?;
            encode_fast_png(&dst)
        }
        DescrambleSpec::TilePermutation {
            cols,
            rows,
            order,
            tile_width,
            tile_height,
        } => {
            let src = decode_rgba_bounded(raw_bytes)?;
            let dst = descramble_tile_permutation_rgba(
                &src,
                *cols,
                *rows,
                order,
                *tile_width,
                *tile_height,
            )?;
            let _ = declared_content_type;
            encode_fast_png(&dst)
        }
    }
}

/// Applies the inverse (scrambling) transformation for `spec` to a plain raster image.
///
/// Useful for deterministic round-trip verification: feeding the returned bytes into
/// [`descramble_image`] with the same `spec` restores the original pixels (and exact bytes for
/// [`DescrambleSpec::XorMask`]).
///
/// # Errors
///
/// Returns [`ScrapeError::CorruptedData`] if `spec` is invalid or `plain_bytes` cannot be decoded.
pub fn scramble_image_for_spec(
    plain_bytes: &[u8],
    spec: &DescrambleSpec,
) -> Result<Vec<u8>, ScrapeError> {
    if plain_bytes.is_empty() {
        return Err(ScrapeError::CorruptedData {
            detail: "cannot scramble empty image payload".to_owned(),
        });
    }

    match spec {
        DescrambleSpec::XorMask { key_hex } => apply_xor_mask(plain_bytes, key_hex),
        DescrambleSpec::GigaViewerGrid {
            cols,
            rows,
            divide_num,
            multiple,
        } => {
            let plain = decode_rgba_bounded(plain_bytes)?;
            let scrambled = scramble_gigaviewer_rgba(&plain, *cols, *rows, *divide_num, *multiple)?;
            Ok(encode_fast_png(&scrambled)?.bytes)
        }
        DescrambleSpec::TilePermutation {
            cols,
            rows,
            order,
            tile_width,
            tile_height,
        } => {
            let plain = decode_rgba_bounded(plain_bytes)?;
            let scrambled = scramble_tile_permutation_rgba(
                &plain,
                *cols,
                *rows,
                order,
                *tile_width,
                *tile_height,
            )?;
            Ok(encode_fast_png(&scrambled)?.bytes)
        }
    }
}

/// Decodes a hexadecimal key string (optional `0x` prefix, case-insensitive) into raw bytes.
///
/// # Errors
///
/// Returns [`ScrapeError::CorruptedData`] if the string is empty, has odd length, or contains
/// non-hex characters.
pub fn decode_hex_key(key_hex: &str) -> Result<Vec<u8>, ScrapeError> {
    let trimmed = key_hex.trim();
    let stripped = trimmed
        .strip_prefix("0x")
        .or_else(|| trimmed.strip_prefix("0X"))
        .unwrap_or(trimmed);

    if stripped.is_empty() || !stripped.len().is_multiple_of(2) {
        return Err(ScrapeError::CorruptedData {
            detail: "invalid XOR hex key length".to_owned(),
        });
    }

    let bytes = stripped.as_bytes();
    let mut out = Vec::with_capacity(bytes.len() / 2);
    let (pairs, _) = bytes.as_chunks::<2>();
    for pair in pairs {
        let hi = hex_nibble(pair[0])?;
        let lo = hex_nibble(pair[1])?;
        out.push((hi << 4) | lo);
    }
    Ok(out)
}

/// Converts a `Comici+` scramble coordinate string (e.g. `"[0, 4, 8, ...]"` or `"0,4,8,..."`)
/// into a validated destination-to-source row-major tile permutation of length `cols * rows`.
#[must_use]
pub fn parse_comici_tile_order(raw: &str, cols: u32, rows: u32) -> Option<Vec<usize>> {
    let total = usize::try_from(cols)
        .ok()?
        .checked_mul(usize::try_from(rows).ok()?)?;
    if total == 0 {
        return None;
    }

    let cleaned = raw.trim().trim_start_matches('[').trim_end_matches(']');
    let parsed: Vec<usize> = cleaned
        .split(|c: char| c == ',' || c.is_whitespace())
        .filter(|tok| !tok.is_empty())
        .map(|tok| tok.parse::<usize>().ok())
        .collect::<Option<Vec<usize>>>()?;

    if is_valid_permutation(&parsed, total) {
        Some(parsed)
    } else {
        None
    }
}

/// Generates a deterministic Fisher-Yates tile permutation of length `cols * rows` from a 64-bit
/// numeric seed (used by seeded grid viewers such as `Magapoke`, `pixiv Comic`, and `MangaZ`).
#[must_use]
pub fn seeded_tile_order(seed: u64, cols: u32, rows: u32) -> Vec<usize> {
    let Ok(c) = usize::try_from(cols) else {
        return Vec::new();
    };
    let Ok(r) = usize::try_from(rows) else {
        return Vec::new();
    };
    let Some(total) = c.checked_mul(r) else {
        return Vec::new();
    };
    if total == 0 {
        return Vec::new();
    }

    let mut order: Vec<usize> = (0..total).collect();
    // Deterministic SplitMix64 PRNG so permutations are identical across CPU architectures.
    let mut state = seed.wrapping_add(0x9E37_79B9_7F4A_7C15);
    for i in (1..total).rev() {
        state = state.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = state;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^= z >> 31;
        let bound = u64::try_from(i + 1).unwrap_or(1);
        let j = usize::try_from(z % bound).unwrap_or(0);
        order.swap(i, j);
    }
    order
}

/// Inverts a valid permutation `perm` so that `inv[perm[i]] == i`.
#[must_use]
pub fn invert_permutation(perm: &[usize]) -> Option<Vec<usize>> {
    let total = perm.len();
    if !is_valid_permutation(perm, total) {
        return None;
    }
    let mut inv = vec![0_usize; total];
    for (idx, &target) in perm.iter().enumerate() {
        inv[target] = idx;
    }
    Some(inv)
}

fn hex_nibble(b: u8) -> Result<u8, ScrapeError> {
    match b {
        b'0'..=b'9' => Ok(b - b'0'),
        b'a'..=b'f' => Ok(b - b'a' + 10),
        b'A'..=b'F' => Ok(b - b'A' + 10),
        _ => Err(ScrapeError::CorruptedData {
            detail: "XOR hex key contains non-hexadecimal character".to_owned(),
        }),
    }
}

fn apply_xor_mask(input: &[u8], key_hex: &str) -> Result<Vec<u8>, ScrapeError> {
    let key = decode_hex_key(key_hex)?;
    let key_len = key.len();
    let mut out = Vec::with_capacity(input.len());
    for (idx, &byte) in input.iter().enumerate() {
        out.push(byte ^ key[idx % key_len]);
    }
    Ok(out)
}

fn decode_rgba_bounded(raw_bytes: &[u8]) -> Result<RgbaImage, ScrapeError> {
    let reader = image::ImageReader::new(Cursor::new(raw_bytes))
        .with_guessed_format()
        .map_err(|e| ScrapeError::CorruptedData {
            detail: format!("failed to probe scrambled image format: {e}"),
        })?;
    let (w, h) = reader
        .into_dimensions()
        .map_err(|e| ScrapeError::CorruptedData {
            detail: format!("failed to read scrambled image dimensions: {e}"),
        })?;
    if w == 0 || h == 0 || w > MAX_DESCRAMBLE_DIM || h > MAX_DESCRAMBLE_DIM {
        return Err(ScrapeError::CorruptedData {
            detail: format!("image dimensions {w}x{h} outside safe descramble limits"),
        });
    }
    if u64::from(w).saturating_mul(u64::from(h)) > MAX_DESCRAMBLE_PIXELS {
        return Err(ScrapeError::CorruptedData {
            detail: format!("image pixel area {w}x{h} exceeds safe descramble limit"),
        });
    }

    let decoded = image::load_from_memory(raw_bytes).map_err(|e| ScrapeError::CorruptedData {
        detail: format!("failed to decode scrambled image: {e}"),
    })?;
    Ok(decoded.to_rgba8())
}

fn encode_fast_png(img: &RgbaImage) -> Result<DescrambledImage, ScrapeError> {
    let mut out = Vec::with_capacity(img.as_raw().len() / 2);
    let encoder = PngEncoder::new_with_quality(&mut out, CompressionType::Fast, FilterType::Sub);
    encoder
        .write_image(
            img.as_raw(),
            img.width(),
            img.height(),
            image::ExtendedColorType::Rgba8,
        )
        .map_err(|e| ScrapeError::CorruptedData {
            detail: format!("failed to encode descrambled PNG: {e}"),
        })?;
    Ok(DescrambledImage {
        bytes: out,
        content_type: "image/png".to_owned(),
    })
}

fn compute_gigaviewer_cell_size(
    width: u32,
    height: u32,
    cols: u32,
    rows: u32,
    divide_num: u32,
    multiple: u32,
) -> Result<(u32, u32), ScrapeError> {
    if cols == 0 || rows == 0 || divide_num == 0 {
        return Err(ScrapeError::CorruptedData {
            detail: "GigaViewer grid requires non-zero cols, rows, and divide_num".to_owned(),
        });
    }
    let (cell_w, cell_h) = if multiple > 0 {
        let unit = divide_num.saturating_mul(multiple);
        if unit == 0 {
            return Err(ScrapeError::CorruptedData {
                detail: "GigaViewer grid alignment unit overflowed".to_owned(),
            });
        }
        ((width / unit) * multiple, (height / unit) * multiple)
    } else {
        (width / cols, height / rows)
    };
    Ok((cell_w, cell_h))
}

fn descramble_gigaviewer_rgba(
    src: &RgbaImage,
    cols: u32,
    rows: u32,
    divide_num: u32,
    multiple: u32,
) -> Result<RgbaImage, ScrapeError> {
    let (cell_w, cell_h) =
        compute_gigaviewer_cell_size(src.width(), src.height(), cols, rows, divide_num, multiple)?;
    if cell_w == 0
        || cell_h == 0
        || cols.saturating_mul(cell_w) > src.width()
        || rows.saturating_mul(cell_h) > src.height()
    {
        return Ok(src.clone());
    }

    // Clone preserves the unscrambled right and bottom remainder strips untouched.
    let mut dst = src.clone();
    let total = cols.saturating_mul(rows);
    for idx in 0..total {
        let src_col = idx / rows;
        let src_row = idx % rows;
        let dst_col = idx % cols;
        let dst_row = idx / cols;
        blit_tile(
            src,
            &mut dst,
            src_col * cell_w,
            src_row * cell_h,
            dst_col * cell_w,
            dst_row * cell_h,
            cell_w,
            cell_h,
        );
    }
    Ok(dst)
}

fn scramble_gigaviewer_rgba(
    plain: &RgbaImage,
    cols: u32,
    rows: u32,
    divide_num: u32,
    multiple: u32,
) -> Result<RgbaImage, ScrapeError> {
    let (cell_w, cell_h) = compute_gigaviewer_cell_size(
        plain.width(),
        plain.height(),
        cols,
        rows,
        divide_num,
        multiple,
    )?;
    if cell_w == 0
        || cell_h == 0
        || cols.saturating_mul(cell_w) > plain.width()
        || rows.saturating_mul(cell_h) > plain.height()
    {
        return Ok(plain.clone());
    }

    let mut scrambled = plain.clone();
    let total = cols.saturating_mul(rows);
    for idx in 0..total {
        let src_col = idx / rows;
        let src_row = idx % rows;
        let dst_col = idx % cols;
        let dst_row = idx / cols;
        // Inverse of descramble: copy plain (dst_col, dst_row) into scrambled (src_col, src_row).
        blit_tile(
            plain,
            &mut scrambled,
            dst_col * cell_w,
            dst_row * cell_h,
            src_col * cell_w,
            src_row * cell_h,
            cell_w,
            cell_h,
        );
    }
    Ok(scrambled)
}

fn validate_tile_permutation_geometry(
    width: u32,
    height: u32,
    cols: u32,
    rows: u32,
    order: &[usize],
    tile_width: Option<u32>,
    tile_height: Option<u32>,
) -> Result<(usize, u32, u32), ScrapeError> {
    if cols == 0 || rows == 0 {
        return Err(ScrapeError::CorruptedData {
            detail: "tile permutation grid requires non-zero cols and rows".to_owned(),
        });
    }
    let cols_usize = usize::try_from(cols).map_err(|_| ScrapeError::CorruptedData {
        detail: "tile permutation cols exceeds usize".to_owned(),
    })?;
    let rows_usize = usize::try_from(rows).map_err(|_| ScrapeError::CorruptedData {
        detail: "tile permutation rows exceeds usize".to_owned(),
    })?;
    let total = cols_usize
        .checked_mul(rows_usize)
        .ok_or_else(|| ScrapeError::CorruptedData {
            detail: "tile permutation grid size overflowed".to_owned(),
        })?;
    if !is_valid_permutation(order, total) {
        return Err(ScrapeError::CorruptedData {
            detail: format!(
                "invalid tile permutation: expected bijection of length {total}, got {}",
                order.len()
            ),
        });
    }

    let tw = tile_width.filter(|&w| w > 0).unwrap_or(width / cols);
    let th = tile_height.filter(|&h| h > 0).unwrap_or(height / rows);
    if tw == 0 || th == 0 {
        return Err(ScrapeError::CorruptedData {
            detail: format!("tile dimensions {tw}x{th} are zero for {width}x{height} image"),
        });
    }
    if cols.saturating_mul(tw) > width || rows.saturating_mul(th) > height {
        return Err(ScrapeError::CorruptedData {
            detail: format!(
                "tile grid {cols}x{rows} of {tw}x{th} exceeds image bounds {width}x{height}"
            ),
        });
    }

    Ok((cols_usize, tw, th))
}

fn descramble_tile_permutation_rgba(
    src: &RgbaImage,
    cols: u32,
    rows: u32,
    order: &[usize],
    tile_width: Option<u32>,
    tile_height: Option<u32>,
) -> Result<RgbaImage, ScrapeError> {
    let (cols_usize, tw, th) = validate_tile_permutation_geometry(
        src.width(),
        src.height(),
        cols,
        rows,
        order,
        tile_width,
        tile_height,
    )?;

    let mut dst = src.clone();
    for (dst_idx, &src_idx) in order.iter().enumerate() {
        let dst_col = u32::try_from(dst_idx % cols_usize).unwrap_or(0);
        let dst_row = u32::try_from(dst_idx / cols_usize).unwrap_or(0);
        let src_col = u32::try_from(src_idx % cols_usize).unwrap_or(0);
        let src_row = u32::try_from(src_idx / cols_usize).unwrap_or(0);
        blit_tile(
            src,
            &mut dst,
            src_col * tw,
            src_row * th,
            dst_col * tw,
            dst_row * th,
            tw,
            th,
        );
    }
    Ok(dst)
}

fn scramble_tile_permutation_rgba(
    plain: &RgbaImage,
    cols: u32,
    rows: u32,
    order: &[usize],
    tile_width: Option<u32>,
    tile_height: Option<u32>,
) -> Result<RgbaImage, ScrapeError> {
    let (cols_usize, tw, th) = validate_tile_permutation_geometry(
        plain.width(),
        plain.height(),
        cols,
        rows,
        order,
        tile_width,
        tile_height,
    )?;

    let mut scrambled = plain.clone();
    for (dst_idx, &src_idx) in order.iter().enumerate() {
        let dst_col = u32::try_from(dst_idx % cols_usize).unwrap_or(0);
        let dst_row = u32::try_from(dst_idx / cols_usize).unwrap_or(0);
        let src_col = u32::try_from(src_idx % cols_usize).unwrap_or(0);
        let src_row = u32::try_from(src_idx / cols_usize).unwrap_or(0);
        blit_tile(
            plain,
            &mut scrambled,
            dst_col * tw,
            dst_row * th,
            src_col * tw,
            src_row * th,
            tw,
            th,
        );
    }
    Ok(scrambled)
}

fn is_valid_permutation(order: &[usize], total: usize) -> bool {
    if order.len() != total || total == 0 {
        return false;
    }
    let mut seen = vec![false; total];
    for &idx in order {
        if idx >= total || seen[idx] {
            return false;
        }
        seen[idx] = true;
    }
    true
}

#[expect(
    clippy::too_many_arguments,
    reason = "tile blit requires explicit source/destination coordinates and tile dimensions"
)]
fn blit_tile(
    src: &RgbaImage,
    dst: &mut RgbaImage,
    src_x: u32,
    src_y: u32,
    dst_x: u32,
    dst_y: u32,
    tile_w: u32,
    tile_h: u32,
) {
    let Ok(stride) = usize::try_from(src.width()).map(|w| w.saturating_mul(4)) else {
        return;
    };
    let Ok(row_bytes) = usize::try_from(tile_w).map(|w| w.saturating_mul(4)) else {
        return;
    };
    let Ok(sx_off) = usize::try_from(src_x).map(|x| x.saturating_mul(4)) else {
        return;
    };
    let Ok(dx_off) = usize::try_from(dst_x).map(|x| x.saturating_mul(4)) else {
        return;
    };
    let src_raw = src.as_raw();
    let dst_raw = dst.as_mut();

    for dy in 0..tile_h {
        let Ok(sy) = usize::try_from(src_y.saturating_add(dy)) else {
            break;
        };
        let Ok(ty) = usize::try_from(dst_y.saturating_add(dy)) else {
            break;
        };
        let src_start = sy.saturating_mul(stride).saturating_add(sx_off);
        let dst_start = ty.saturating_mul(stride).saturating_add(dx_off);
        if let (Some(src_slice), Some(dst_slice)) = (
            src_raw.get(src_start..src_start.saturating_add(row_bytes)),
            dst_raw.get_mut(dst_start..dst_start.saturating_add(row_bytes)),
        ) {
            dst_slice.copy_from_slice(src_slice);
        }
    }
}

#[cfg(test)]
mod tests {
    use std::io::Cursor;

    use image::codecs::jpeg::JpegEncoder;
    use image::{DynamicImage, ImageFormat, Rgba, RgbaImage};

    use super::{
        decode_hex_key, descramble_image, invert_permutation, parse_comici_tile_order,
        scramble_image_for_spec, seeded_tile_order,
    };
    use crate::model::DescrambleSpec;

    fn make_unique_rgba_pattern(width: u32, height: u32) -> RgbaImage {
        let mut img = RgbaImage::new(width, height);
        for y in 0..height {
            for x in 0..width {
                let r = u8::try_from((x * 7 + y * 3) % 256).expect("mod 256 fits u8");
                let g = u8::try_from((x * 5 + y * 11 + 40) % 256).expect("mod 256 fits u8");
                let b = u8::try_from((x * 13 + y * 2 + 90) % 256).expect("mod 256 fits u8");
                img.put_pixel(x, y, Rgba([r, g, b, 255]));
            }
        }
        img
    }

    fn encode_png(img: &RgbaImage) -> Vec<u8> {
        let mut buf = Cursor::new(Vec::new());
        DynamicImage::ImageRgba8(img.clone())
            .write_to(&mut buf, ImageFormat::Png)
            .expect("synthetic PNG encodes");
        buf.into_inner()
    }

    fn encode_jpeg(img: &RgbaImage) -> Vec<u8> {
        let rgb = DynamicImage::ImageRgba8(img.clone()).to_rgb8();
        let mut buf = Vec::new();
        let mut enc = JpegEncoder::new_with_quality(&mut buf, 95);
        enc.encode_image(&rgb).expect("synthetic JPEG encodes");
        buf
    }

    #[test]
    fn gigaviewer_grid_png_round_trip_preserves_pixels_and_remainder_strips() {
        // 135x141 is intentionally not divisible by 32 (4 * 8):
        // cell_w = floor(135 / 32) * 8 = 32 -> grid = 128px wide, right remainder strip = 7px.
        // cell_h = floor(141 / 32) * 8 = 32 -> grid = 128px tall, bottom remainder strip = 13px.
        let original = make_unique_rgba_pattern(135, 141);
        let original_png = encode_png(&original);
        let spec = DescrambleSpec::GigaViewerGrid {
            cols: 4,
            rows: 4,
            divide_num: 4,
            multiple: 8,
        };

        let scrambled_bytes =
            scramble_image_for_spec(&original_png, &spec).expect("GigaViewer scramble succeeds");
        let scrambled_img = image::load_from_memory(&scrambled_bytes)
            .expect("scrambled image decodes")
            .to_rgba8();
        assert_ne!(
            scrambled_img.as_raw(),
            original.as_raw(),
            "scrambled GigaViewer grid must differ from original"
        );
        // Verify remainder strips (x >= 128 or y >= 128) were left untouched during scrambling.
        for y in 0..141 {
            for x in 128..135 {
                assert_eq!(
                    scrambled_img.get_pixel(x, y),
                    original.get_pixel(x, y),
                    "right remainder strip pixel ({x},{y}) must stay intact"
                );
            }
        }
        for y in 128..141 {
            for x in 0..135 {
                assert_eq!(
                    scrambled_img.get_pixel(x, y),
                    original.get_pixel(x, y),
                    "bottom remainder strip pixel ({x},{y}) must stay intact"
                );
            }
        }

        let restored = descramble_image(&scrambled_bytes, &spec, Some("image/png"))
            .expect("GigaViewer descramble succeeds");
        assert_eq!(
            restored.content_type, "image/png",
            "GigaViewer descramble outputs PNG"
        );
        let restored_img = image::load_from_memory(&restored.bytes)
            .expect("restored PNG decodes")
            .to_rgba8();
        assert_eq!(
            restored_img.as_raw(),
            original.as_raw(),
            "GigaViewer descramble must restore every pixel identically"
        );
    }

    #[test]
    fn tile_permutation_round_trip_with_auto_and_explicit_tile_sizes() {
        let original = make_unique_rgba_pattern(100, 86);
        let original_png = encode_png(&original);

        // Explicit 4x4 grid with 24x20 tiles -> 96x80 scrambled area + 4px right & 6px bottom strips.
        let order = seeded_tile_order(0x1234_5678_9ABC_DEF0, 4, 4);
        let spec = DescrambleSpec::TilePermutation {
            cols: 4,
            rows: 4,
            order: order.clone(),
            tile_width: Some(24),
            tile_height: Some(20),
        };
        let scrambled =
            scramble_image_for_spec(&original_png, &spec).expect("tile permutation scramble");
        let scrambled_img = image::load_from_memory(&scrambled)
            .expect("scrambled tile PNG decodes")
            .to_rgba8();
        assert_ne!(
            scrambled_img.as_raw(),
            original.as_raw(),
            "permuted image must differ from plain image"
        );

        let restored = descramble_image(&scrambled, &spec, Some("image/png"))
            .expect("tile permutation descramble");
        let restored_img = image::load_from_memory(&restored.bytes)
            .expect("restored tile PNG decodes")
            .to_rgba8();
        assert_eq!(
            restored_img.as_raw(),
            original.as_raw(),
            "explicit TilePermutation must restore pixels identically"
        );

        // Auto tile dimensions (None) with Comici+ parsed permutation string.
        let comici_csv = "15,14,13,12,11,10,9,8,7,6,5,4,3,2,1,0";
        let comici_order =
            parse_comici_tile_order(comici_csv, 4, 4).expect("valid Comici+ permutation");
        let auto_spec = DescrambleSpec::TilePermutation {
            cols: 4,
            rows: 4,
            order: comici_order,
            tile_width: None,
            tile_height: None,
        };
        let scrambled_auto =
            scramble_image_for_spec(&original_png, &auto_spec).expect("auto tile scramble");
        let restored_auto = descramble_image(&scrambled_auto, &auto_spec, Some("image/png"))
            .expect("auto tile descramble");
        let restored_auto_img = image::load_from_memory(&restored_auto.bytes)
            .expect("restored auto tile PNG decodes")
            .to_rgba8();
        assert_eq!(
            restored_auto_img.as_raw(),
            original.as_raw(),
            "auto-sized Comici+ TilePermutation must restore pixels identically"
        );

        let inv = invert_permutation(&order).expect("valid permutation inverts");
        for (i, &src) in order.iter().enumerate() {
            assert_eq!(
                inv[src], i,
                "inverted permutation must satisfy inv[perm[i]] == i"
            );
        }
    }

    #[test]
    fn xor_mask_jpeg_and_png_round_trip_are_byte_and_pixel_exact() {
        let original = make_unique_rgba_pattern(64, 64);
        let original_jpg = encode_jpeg(&original);
        let original_png = encode_png(&original);

        let spec = DescrambleSpec::XorMask {
            key_hex: "0xdeadbeefcafebabe0123456789abcdef".to_owned(),
        };

        let masked_jpg =
            scramble_image_for_spec(&original_jpg, &spec).expect("JPEG XOR masking succeeds");
        assert_ne!(
            &masked_jpg[..3],
            &[0xFF, 0xD8, 0xFF],
            "XOR-masked JPEG bytes must not expose plain JPEG header"
        );
        let restored_jpg = descramble_image(&masked_jpg, &spec, Some("application/octet-stream"))
            .expect("JPEG XOR unmasking succeeds");
        assert_eq!(
            restored_jpg.content_type, "image/jpeg",
            "XOR-unmasked JPEG must report canonical image/jpeg MIME"
        );
        assert_eq!(
            restored_jpg.bytes, original_jpg,
            "XOR unmasking must restore exact JPEG bytes without re-encoding"
        );

        let masked_png =
            scramble_image_for_spec(&original_png, &spec).expect("PNG XOR masking succeeds");
        let restored_png =
            descramble_image(&masked_png, &spec, None).expect("PNG XOR unmasking succeeds");
        assert_eq!(
            restored_png.content_type, "image/png",
            "XOR-unmasked PNG must report canonical image/png MIME"
        );
        assert_eq!(
            restored_png.bytes, original_png,
            "XOR unmasking must restore exact PNG bytes without re-encoding"
        );
    }

    #[test]
    fn gigaviewer_jpeg_input_decodes_and_restores_exact_pixels() {
        // Construct solid 32x32 color blocks (exact multiple of 8x8 JPEG MCUs) so JPEG
        // encoding preserves block boundaries cleanly and descramble matches the decoded JPEG.
        let mut block_img = RgbaImage::new(128, 128);
        for row in 0..4_u32 {
            for col in 0..4_u32 {
                let r = u8::try_from(row * 60 + 20).expect("fits u8");
                let g = u8::try_from(col * 60 + 20).expect("fits u8");
                let b = u8::try_from((row + col) * 35 + 15).expect("fits u8");
                for y in (row * 32)..((row + 1) * 32) {
                    for x in (col * 32)..((col + 1) * 32) {
                        block_img.put_pixel(x, y, Rgba([r, g, b, 255]));
                    }
                }
            }
        }
        let plain_jpg = encode_jpeg(&block_img);
        let decoded_plain = image::load_from_memory(&plain_jpg)
            .expect("plain JPEG decodes")
            .to_rgba8();

        let spec = DescrambleSpec::GigaViewerGrid {
            cols: 4,
            rows: 4,
            divide_num: 4,
            multiple: 8,
        };
        // Scramble the decoded JPEG image and re-encode as JPEG (simulating GigaViewer CDN).
        let scrambled_png = scramble_image_for_spec(&plain_jpg, &spec).expect("scramble works");
        let scrambled_rgba = image::load_from_memory(&scrambled_png)
            .expect("scrambled PNG decodes")
            .to_rgba8();
        let scrambled_jpg = encode_jpeg(&scrambled_rgba);
        let scrambled_jpg_decoded = image::load_from_memory(&scrambled_jpg)
            .expect("scrambled JPEG decodes")
            .to_rgba8();

        let restored = descramble_image(&scrambled_jpg, &spec, Some("image/jpeg"))
            .expect("GigaViewer JPEG descramble succeeds");
        let restored_rgba = image::load_from_memory(&restored.bytes)
            .expect("restored image decodes")
            .to_rgba8();

        // Check center pixel of every 32x32 block matches the original plain block color.
        for row in 0..4_u32 {
            for col in 0..4_u32 {
                let cx = col * 32 + 16;
                let cy = row * 32 + 16;
                assert_eq!(
                    restored_rgba.get_pixel(cx, cy),
                    decoded_plain.get_pixel(cx, cy),
                    "block ({col},{row}) center pixel must match original after JPEG descramble"
                );
            }
        }
        assert_ne!(
            scrambled_jpg_decoded.get_pixel(16, 48),
            decoded_plain.get_pixel(16, 48),
            "off-diagonal block (0,1) should differ while scrambled"
        );
    }

    #[test]
    fn rejects_invalid_hex_keys_and_invalid_tile_permutations() {
        assert!(
            decode_hex_key("").is_err(),
            "empty hex key must be rejected"
        );
        assert!(
            decode_hex_key("abc").is_err(),
            "odd-length hex key must be rejected"
        );
        assert!(
            decode_hex_key("zzzz").is_err(),
            "non-hex key must be rejected"
        );
        assert!(
            parse_comici_tile_order("0,0,1,2", 2, 2).is_none(),
            "duplicate indices must not be accepted as a valid permutation"
        );

        let img = encode_png(&make_unique_rgba_pattern(32, 32));
        let bad_spec = DescrambleSpec::TilePermutation {
            cols: 2,
            rows: 2,
            order: vec![0, 1, 1, 3],
            tile_width: None,
            tile_height: None,
        };
        assert!(
            descramble_image(&img, &bad_spec, Some("image/png")).is_err(),
            "non-bijective TilePermutation must fail cleanly"
        );
    }
}
