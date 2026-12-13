// Copyright (c) 2025-2026 RtMaga (DUXGVEB). Source-available, not Open Source.
// See LICENSE and COPYRIGHT.md in the repository root for permitted uses and restrictions.

//! Multilingual HTML charset detection, decoding, Unicode normalization, and regional HTTP hints.

use chardetng::EncodingDetector;
use encoding_rs::Encoding;
use unicode_normalization::UnicodeNormalization;

/// Result of decoding raw HTTP response bytes into UTF-8 text.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DecodedText {
    /// Decoded UTF-8 string.
    pub text: String,
    /// Canonical `encoding_rs` label used to decode the payload (e.g. `"UTF-8"`, `"Shift_JIS"`).
    pub encoding_label: &'static str,
}

/// Decodes raw HTML/text bytes using priority:
/// 1. `Content-Type: ...; charset=...`
/// 2. Byte Order Mark (BOM)
/// 3. `<meta charset="...">` or `<meta http-equiv="Content-Type" ...>` in the first 4096 bytes
/// 4. `chardetng::EncodingDetector` with optional TLD hint from `host`
/// 5. UTF-8 fallback
#[must_use]
pub fn decode_html_bytes(
    raw: &[u8],
    raw_content_type: Option<&str>,
    host: Option<&str>,
) -> DecodedText {
    if raw.is_empty() {
        return DecodedText {
            text: String::new(),
            encoding_label: "UTF-8",
        };
    }

    if let Some(enc) = raw_content_type
        .and_then(extract_charset_from_content_type)
        .and_then(|label| Encoding::for_label(label.as_bytes()))
    {
        return decode_with_encoding(raw, enc);
    }

    if let Some((enc, _bom_len)) = Encoding::for_bom(raw) {
        return decode_with_encoding(raw, enc);
    }

    if let Some(enc) = sniff_meta_charset(raw) {
        return decode_with_encoding(raw, enc);
    }

    let mut detector = EncodingDetector::new();
    let sample_len = raw.len().min(65_536);
    detector.feed(&raw[..sample_len], raw.len() <= sample_len);
    let tld_hint = host.and_then(tld_hint_bytes_for_host);
    let enc = detector.guess(tld_hint, true);
    decode_with_encoding(raw, enc)
}

fn decode_with_encoding(raw: &[u8], enc: &'static Encoding) -> DecodedText {
    let (cow, actual_enc, _) = enc.decode(raw);
    DecodedText {
        text: cow.into_owned(),
        encoding_label: actual_enc.name(),
    }
}

fn extract_charset_from_content_type(ct: &str) -> Option<&str> {
    for part in ct.split(';').skip(1) {
        let trimmed = part.trim();
        if let Some((k, v)) = trimmed.split_once('=')
            && k.trim().eq_ignore_ascii_case("charset")
        {
            let label = v.trim().trim_matches(|c| c == '"' || c == '\'');
            if !label.is_empty() {
                return Some(label);
            }
        }
    }
    None
}

fn sniff_meta_charset(raw: &[u8]) -> Option<&'static Encoding> {
    let head_len = raw.len().min(4096);
    let head_lossy = String::from_utf8_lossy(&raw[..head_len]);
    let lower = head_lossy.to_ascii_lowercase();

    if let Some(pos) = lower.find("charset=") {
        let rest = &head_lossy[pos + "charset=".len()..];
        let trimmed = rest.trim_start();
        let label = if let Some(after_quote) = trimmed.strip_prefix('"') {
            after_quote.split('"').next().unwrap_or("")
        } else if let Some(after_quote) = trimmed.strip_prefix('\'') {
            after_quote.split('\'').next().unwrap_or("")
        } else {
            trimmed
                .split(|c: char| c.is_whitespace() || matches!(c, ';' | '>' | '"' | '\'' | '/'))
                .next()
                .unwrap_or("")
        };
        let clean = label.trim();
        if !clean.is_empty()
            && let Some(enc) = Encoding::for_label(clean.as_bytes())
        {
            return Some(enc);
        }
    }
    None
}

fn tld_hint_bytes_for_host(host: &str) -> Option<&'static [u8]> {
    match host
        .trim()
        .rsplit('.')
        .next()
        .unwrap_or("")
        .to_ascii_lowercase()
        .as_str()
    {
        "jp" => Some(b"jp"),
        "cn" => Some(b"cn"),
        "tw" => Some(b"tw"),
        "hk" => Some(b"hk"),
        "kr" => Some(b"kr"),
        "ru" => Some(b"ru"),
        _ => None,
    }
}

/// Normalizes text with Unicode NFKC for keyword and numeral matching (e.g. `０１２` -> `012`).
#[must_use]
pub fn normalize_nfkc_for_matching(input: &str) -> String {
    input.nfkc().collect()
}

/// Normalizes text with Unicode NFC for display/storage while preserving original language glyphs.
#[must_use]
pub fn normalize_nfc_display(input: &str) -> String {
    input.nfc().collect()
}

/// Returns the default `Accept-Language` header value inferred from the target `host` TLD.
#[must_use]
pub fn default_accept_language_for_host(host: &str) -> &'static str {
    match host
        .trim()
        .rsplit('.')
        .next()
        .unwrap_or("")
        .to_ascii_lowercase()
        .as_str()
    {
        "jp" => "ja,en;q=0.8",
        "cn" => "zh-CN,zh;q=0.9,en;q=0.8",
        "tw" | "hk" => "zh-TW,zh;q=0.9,en;q=0.8",
        "kr" => "ko,en;q=0.8",
        "vn" => "vi-VN,vi;q=0.9,en-US;q=0.8,en;q=0.7",
        _ => "en-US,en;q=0.9",
    }
}

/// Returns the HTTP timeout multiplier (`1.0` for `.vn`, `1.5` for international hosts).
#[must_use]
pub fn http_timeout_scale_for_host(host: &str) -> f32 {
    if host
        .trim()
        .rsplit('.')
        .next()
        .is_some_and(|tld| tld.eq_ignore_ascii_case("vn"))
    {
        1.0
    } else {
        1.5
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn decodes_shift_jis_from_meta_past_1024_bytes() {
        let padding = format!("<!-- {} -->", "a".repeat(1200));
        let head = format!("<html><head>{padding}<meta charset=\"Shift_JIS\"></head><body>");
        let (jp_bytes, _, _) = encoding_rs::SHIFT_JIS.encode("第十二話 冒険の始まり");
        let mut raw = head.into_bytes();
        raw.extend_from_slice(&jp_bytes);
        raw.extend_from_slice(b"</body></html>");

        let decoded = decode_html_bytes(&raw, Some("text/html"), Some("example.jp"));
        assert_eq!(decoded.encoding_label, "Shift_JIS");
        assert!(decoded.text.contains("第十二話 冒険の始まり"));
    }

    #[test]
    fn decodes_gb18030_big5_euc_kr_and_windows_1251() {
        let (gb, _, _) = encoding_rs::GB18030.encode("第1话 热血少年");
        let dec_gb = decode_html_bytes(&gb, Some("text/html; charset=gbk"), Some("example.cn"));
        assert!(dec_gb.text.contains("热血少年"));

        let (b5, _, _) = encoding_rs::BIG5.encode("第1話 繁體漫畫");
        let dec_b5 = decode_html_bytes(&b5, Some("text/html; charset=big5"), Some("example.tw"));
        assert!(dec_b5.text.contains("繁體漫畫"));

        let (kr, _, _) = encoding_rs::EUC_KR.encode("제1화 판타지");
        let dec_kr = decode_html_bytes(&kr, Some("text/html; charset=euc-kr"), Some("example.kr"));
        assert!(dec_kr.text.contains("판타지"));

        let (ru, _, _) = encoding_rs::WINDOWS_1251.encode("Глава 1 Фэнтези");
        let dec_ru = decode_html_bytes(
            &ru,
            Some("text/html; charset=windows-1251"),
            Some("example.ru"),
        );
        assert!(dec_ru.text.contains("Глава 1 Фэнтези"));
    }

    #[test]
    fn normalizes_nfkc_fullwidth_and_maps_tld_headers() {
        assert_eq!(
            normalize_nfkc_for_matching("第１２話　Ｃｈ．５"),
            "第12話 Ch.5"
        );
        assert_eq!(
            default_accept_language_for_host("comic.example.jp"),
            "ja,en;q=0.8"
        );
        assert_eq!(
            default_accept_language_for_host("manhua.example.cn"),
            "zh-CN,zh;q=0.9,en;q=0.8"
        );
        assert_eq!(
            default_accept_language_for_host("ac.example.tw"),
            "zh-TW,zh;q=0.9,en;q=0.8"
        );
        assert_eq!(
            default_accept_language_for_host("toon.example.kr"),
            "ko,en;q=0.8"
        );
        assert_eq!(http_timeout_scale_for_host("site.example.vn"), 1.0);
        assert_eq!(http_timeout_scale_for_host("site.example.jp"), 1.5);
    }
}
