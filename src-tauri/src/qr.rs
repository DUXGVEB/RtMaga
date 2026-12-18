//! URL -> QR code PNG rendering (offline, no extra crate features).

use std::io::Cursor;

use image::{GrayImage, ImageFormat, Luma};
use qrcode::{Color, EcLevel, QrCode};
use url::Url;

pub(crate) const MIN_SIZE: u32 = 128;
pub(crate) const MAX_SIZE: u32 = 2048;
const QUIET_ZONE: u32 = 4;

/// Normalises user input: adds `https://` when the scheme is missing and only
/// accepts http/https URLs with a dotted host (or `localhost`).
pub(crate) fn normalize_url(input: &str) -> Result<String, String> {
    let input = input.trim();
    if input.is_empty() {
        return Err("Enter a URL.".to_owned());
    }
    let candidate = if input.contains("://") {
        input.to_owned()
    } else {
        format!("https://{input}")
    };
    let invalid = || "Invalid URL. Example: https://example.com".to_owned();
    let parsed = Url::parse(&candidate).map_err(|_| invalid())?;
    if !matches!(parsed.scheme(), "http" | "https") {
        return Err("Only http and https URLs are supported.".to_owned());
    }
    match parsed.host_str() {
        Some(host) if host.contains('.') || host == "localhost" => Ok(candidate),
        _ => Err(invalid()),
    }
}

/// `L`, `M`, `Q` or `H` (case-insensitive). Defaults to `M`.
pub(crate) fn parse_ec_level(level: Option<&str>) -> EcLevel {
    match level.map(str::to_ascii_uppercase).as_deref() {
        Some("L") => EcLevel::L,
        Some("Q") => EcLevel::Q,
        Some("H") => EcLevel::H,
        _ => EcLevel::M,
    }
}

/// Renders a black-on-white PNG with a quiet zone. `size` is the minimum side
/// in pixels, clamped to `MIN_SIZE..=MAX_SIZE`.
pub(crate) fn url_to_qr_png(url: &str, ec: EcLevel, size: u32) -> Result<Vec<u8>, String> {
    let url = normalize_url(url)?;
    let size = size.clamp(MIN_SIZE, MAX_SIZE);
    let code = QrCode::with_error_correction_level(url.as_bytes(), ec)
        .map_err(|e| format!("Cannot build QR code (URL too long?): {e}"))?;
    let modules = u32::try_from(code.width()).map_err(|e| e.to_string())?;
    let total = modules + 2 * QUIET_ZONE;
    let scale = size.div_ceil(total).max(1);
    let side = total * scale;
    let mut img = GrayImage::from_pixel(side, side, Luma([255]));
    for (i, color) in code.to_colors().into_iter().enumerate() {
        if color != Color::Dark {
            continue;
        }
        let i = u32::try_from(i).map_err(|e| e.to_string())?;
        let (x0, y0) = (
            (i % modules + QUIET_ZONE) * scale,
            (i / modules + QUIET_ZONE) * scale,
        );
        for dy in 0..scale {
            for dx in 0..scale {
                img.put_pixel(x0 + dx, y0 + dy, Luma([0]));
            }
        }
    }
    let mut png = Vec::new();
    img.write_to(&mut Cursor::new(&mut png), ImageFormat::Png)
        .map_err(|e| format!("Cannot encode PNG: {e}"))?;
    Ok(png)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn generates_valid_png() {
        let png = url_to_qr_png("https://example.com", EcLevel::M, 256).expect("png");
        assert_eq!(&png[..8], b"\x89PNG\r\n\x1a\n", "PNG signature");
    }

    #[test]
    fn adds_https_when_missing() {
        assert_eq!(
            normalize_url("example.com/a").as_deref(),
            Ok("https://example.com/a")
        );
    }

    #[test]
    fn rejects_bad_input() {
        assert!(url_to_qr_png("", EcLevel::M, 256).is_err(), "empty");
        assert!(
            url_to_qr_png("ftp://example.com", EcLevel::M, 256).is_err(),
            "ftp"
        );
        assert!(url_to_qr_png("abc", EcLevel::M, 256).is_err(), "no dot");
    }
}
