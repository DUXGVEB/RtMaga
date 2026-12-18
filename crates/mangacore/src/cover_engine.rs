//! Cover preview (360p) and tap-to-view (original / 1080p upscale) image engine.

use std::io::Cursor;

use image::codecs::jpeg::JpegEncoder;
use image::imageops::FilterType;
use image::{DynamicImage, ExtendedColorType, ImageReader};

/// Target width for compressed preview covers when the original is `>= 1080px` wide.
pub const COVER_PREVIEW_WIDTH: u32 = 360;

/// Target width threshold for original vs upscaled tap-to-view covers.
pub const COVER_FULL_WIDTH: u32 = 1080;

const PREVIEW_JPEG_QUALITY: u8 = 70;
const UPSCALE_JPEG_QUALITY: u8 = 92;

/// Classification of the cover payload returned by [`make_preview`] or [`on_tap`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub enum CoverKind {
    /// Re-encoded JPEG (360p preview or 1080p upscale).
    Compressed,
    /// Original image bytes returned untouched.
    Original,
}

/// Output bytes and MIME type produced by [`make_preview`] or [`on_tap`].
#[derive(Debug, Clone)]
pub struct CoverOutput {
    pub kind: CoverKind,
    pub bytes: Vec<u8>,
    pub content_type: String,
}

fn is_passthrough_mime(content_type: &str) -> bool {
    matches!(
        content_type.trim().to_ascii_lowercase().as_str(),
        "image/gif" | "image/svg+xml" | "image/x-icon" | "image/vnd.microsoft.icon"
    )
}

fn dims(bytes: &[u8]) -> Result<(u32, u32), String> {
    let reader = ImageReader::new(Cursor::new(bytes))
        .with_guessed_format()
        .map_err(|e| e.to_string())?;
    let (w, h) = reader.into_dimensions().map_err(|e| e.to_string())?;
    if w == 0 || h == 0 {
        return Err("image has zero dimensions".to_owned());
    }
    Ok((w, h))
}

fn decode(bytes: &[u8]) -> Result<DynamicImage, String> {
    ImageReader::new(Cursor::new(bytes))
        .with_guessed_format()
        .map_err(|e| e.to_string())?
        .decode()
        .map_err(|e| e.to_string())
}

fn resize_width(img: &DynamicImage, target_w: u32) -> DynamicImage {
    let h_u64 = (u64::from(img.height()) * u64::from(target_w)) / u64::from(img.width().max(1));
    let h = u32::try_from(h_u64.max(1)).unwrap_or(1);
    img.resize_exact(target_w, h, FilterType::Lanczos3)
}

fn encode_jpeg(img: &DynamicImage, quality: u8) -> Result<Vec<u8>, String> {
    let rgb = img.to_rgb8();
    let mut out = Vec::new();
    JpegEncoder::new_with_quality(&mut out, quality)
        .encode(
            rgb.as_raw(),
            rgb.width(),
            rgb.height(),
            ExtendedColorType::Rgb8,
        )
        .map_err(|e| e.to_string())?;
    Ok(out)
}

/// Builds a lightweight preview cover:
/// - If `width < 1080`, returns original bytes untouched.
/// - If `width >= 1080`, downscales to `360px` wide JPEG (quality 70).
///
/// # Errors
///
/// Returns an error string if the image header or pixel payload cannot be decoded.
pub fn make_preview(bytes: &[u8], declared_content_type: &str) -> Result<CoverOutput, String> {
    let canonical_mime = declared_content_type.trim().to_owned();
    if is_passthrough_mime(&canonical_mime) {
        return Ok(CoverOutput {
            kind: CoverKind::Original,
            bytes: bytes.to_vec(),
            content_type: canonical_mime,
        });
    }
    let (w, _) = dims(bytes)?;
    if w < COVER_FULL_WIDTH {
        return Ok(CoverOutput {
            kind: CoverKind::Original,
            bytes: bytes.to_vec(),
            content_type: canonical_mime,
        });
    }
    let img = decode(bytes)?;
    let encoded = encode_jpeg(
        &resize_width(&img, COVER_PREVIEW_WIDTH),
        PREVIEW_JPEG_QUALITY,
    )?;
    Ok(CoverOutput {
        kind: CoverKind::Compressed,
        bytes: encoded,
        content_type: "image/jpeg".to_owned(),
    })
}

/// Builds the tap-to-view cover:
/// - If `width >= 1080`, returns original bytes untouched.
/// - If `width < 1080`, upscales to `1080px` wide JPEG (quality 92).
///
/// # Errors
///
/// Returns an error string if the image header or pixel payload cannot be decoded.
pub fn on_tap(bytes: &[u8], declared_content_type: &str) -> Result<CoverOutput, String> {
    let canonical_mime = declared_content_type.trim().to_owned();
    if is_passthrough_mime(&canonical_mime) {
        return Ok(CoverOutput {
            kind: CoverKind::Original,
            bytes: bytes.to_vec(),
            content_type: canonical_mime,
        });
    }
    let (w, _) = dims(bytes)?;
    if w >= COVER_FULL_WIDTH {
        return Ok(CoverOutput {
            kind: CoverKind::Original,
            bytes: bytes.to_vec(),
            content_type: canonical_mime,
        });
    }
    let img = decode(bytes)?;
    let encoded = encode_jpeg(&resize_width(&img, COVER_FULL_WIDTH), UPSCALE_JPEG_QUALITY)?;
    Ok(CoverOutput {
        kind: CoverKind::Compressed,
        bytes: encoded,
        content_type: "image/jpeg".to_owned(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use image::{ImageBuffer, Rgb};

    fn make_png(w: u32, h: u32) -> Vec<u8> {
        let img: ImageBuffer<Rgb<u8>, Vec<u8>> = ImageBuffer::from_fn(w, h, |x, y| {
            Rgb([
                u8::try_from(x % 256).unwrap_or(0),
                u8::try_from(y % 256).unwrap_or(0),
                128,
            ])
        });
        let mut out = Vec::new();
        DynamicImage::ImageRgb8(img)
            .write_to(&mut Cursor::new(&mut out), image::ImageFormat::Png)
            .expect("encode test png");
        out
    }

    #[test]
    fn large_cover_compresses_preview_and_keeps_original_on_tap() {
        let raw = make_png(1200, 1600);
        let preview = make_preview(&raw, "image/png").expect("preview");
        assert_eq!(preview.kind, CoverKind::Compressed);
        assert_eq!(preview.content_type, "image/jpeg");
        let (pw, ph) = dims(&preview.bytes).expect("preview dims");
        assert_eq!(pw, 360);
        assert_eq!(ph, 480);

        let tapped = on_tap(&raw, "image/png").expect("on_tap");
        assert_eq!(tapped.kind, CoverKind::Original);
        assert_eq!(tapped.bytes, raw);
    }

    #[test]
    fn small_cover_keeps_original_preview_and_upscales_on_tap() {
        let raw = make_png(600, 800);
        let preview = make_preview(&raw, "image/png").expect("preview");
        assert_eq!(preview.kind, CoverKind::Original);
        assert_eq!(preview.bytes, raw);

        let tapped = on_tap(&raw, "image/png").expect("on_tap");
        assert_eq!(tapped.kind, CoverKind::Compressed);
        assert_eq!(tapped.content_type, "image/jpeg");
        let (tw, th) = dims(&tapped.bytes).expect("tap dims");
        assert_eq!(tw, 1080);
        assert_eq!(th, 1440);
    }

    #[test]
    fn passthrough_svg_and_gif_untouched() {
        let svg = b"<svg xmlns=\"http://www.w3.org/2000/svg\"></svg>";
        let p = make_preview(svg, "image/svg+xml").expect("svg preview");
        assert_eq!(p.kind, CoverKind::Original);
        assert_eq!(p.bytes, svg);

        let gif = b"GIF89a";
        let t = on_tap(gif, "image/gif").expect("gif tap");
        assert_eq!(t.kind, CoverKind::Original);
        assert_eq!(t.bytes, gif);
    }
}
