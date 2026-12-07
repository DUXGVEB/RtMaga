// Copyright (c) 2025-2026 RtMaga (DUXGVEB). Source-available, not Open Source.
// See LICENSE and COPYRIGHT.md in the repository root for permitted uses and restrictions.

//! Cross-chapter image URL template learning and expiring signature/token detection.

use serde::{Deserialize, Serialize};
use url::Url;

/// Learned URL pattern inferred by comparing two chapters of the same series.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LearnedImageUrlTemplate {
    /// URL prefix before the varying chapter segment.
    pub prefix_before_chapter: String,
    /// Separator between the chapter segment and the numeric page index.
    pub sep_between_chapter_and_page: String,
    /// Suffix after the numeric page index (typically `.jpg` or `.webp`).
    pub suffix_after_page: String,
    /// Zero-padding width of the page index (`1` for `1.jpg`, `3` for `001.jpg`).
    pub page_zero_pad: u8,
    /// Starting page index (usually `0` or `1`).
    pub start_index: u32,
    /// File extension without dot (e.g. `"jpg"`, `"webp"`).
    pub extension: String,
    /// Sample chapter key from the first learned chapter.
    pub sample_chapter_key: String,
    /// Sample page URLs from the first learned chapter.
    pub sample_chapter_page_urls: Vec<String>,
}

/// Returns `true` when `url` carries expiring signature/token query parameters.
///
/// Domains with signed URLs must disable URL template learning and fetch fresh URLs right before
/// downloading.
#[must_use]
pub fn has_expiring_signature(url: &Url) -> bool {
    const TOKEN_KEYS: &[&str] = &[
        "token",
        "sign",
        "signature",
        "sig",
        "expires",
        "exp",
        "hash",
        "x-amz-expires",
        "x-amz-signature",
        "policy",
        "key-pair-id",
        "hdnts",
        "auth_key",
    ];
    for (k, _) in url.query_pairs() {
        let lower = k.to_ascii_lowercase();
        if TOKEN_KEYS.contains(&lower.as_str()) {
            return true;
        }
    }
    false
}

/// Attempts to infer a reusable [`LearnedImageUrlTemplate`] from two chapters' page URLs.
///
/// Returns `None` if any URL carries expiring signatures, or if the two chapters do not share a
/// clean `{prefix}{chapter}{sep}{page:0N}.{ext}` structure.
#[must_use]
pub fn learn_template_from_two_chapters(
    ch1_key: &str,
    ch1_urls: &[Url],
    ch2_key: &str,
    ch2_urls: &[Url],
) -> Option<LearnedImageUrlTemplate> {
    if ch1_urls.len() < 2
        || ch2_urls.len() < 2
        || ch1_key.is_empty()
        || ch2_key.is_empty()
        || ch1_key == ch2_key
    {
        return None;
    }
    if ch1_urls
        .iter()
        .chain(ch2_urls.iter())
        .any(has_expiring_signature)
    {
        return None;
    }

    let u1 = ch1_urls.first()?.as_str();
    let u2 = ch2_urls.first()?.as_str();
    let (p1_num, p1_pad, ext1) = split_trailing_page_and_ext(u1)?;
    let (p2_num, p2_pad, ext2) = split_trailing_page_and_ext(u2)?;
    if p1_pad != p2_pad || ext1 != ext2 {
        return None;
    }

    let idx1 = u1.find(ch1_key)?;
    let idx2 = u2.find(ch2_key)?;
    if idx1 != idx2 || u1[..idx1] != u2[..idx2] {
        return None;
    }
    let prefix = u1[..idx1].to_owned();
    let after1 = &u1[idx1 + ch1_key.len()..];
    let after2 = &u2[idx2 + ch2_key.len()..];

    let tail1_len = usize::from(p1_pad) + 1 + ext1.len();
    let tail2_len = usize::from(p2_pad) + 1 + ext2.len();
    if after1.len() < tail1_len || after2.len() < tail2_len {
        return None;
    }
    let sep1 = &after1[..after1.len() - tail1_len];
    let sep2 = &after2[..after2.len() - tail2_len];
    if sep1 != sep2 {
        return None;
    }

    Some(LearnedImageUrlTemplate {
        prefix_before_chapter: prefix,
        sep_between_chapter_and_page: sep1.to_owned(),
        suffix_after_page: format!(".{ext1}"),
        page_zero_pad: p1_pad,
        start_index: p1_num.min(p2_num),
        extension: ext1,
        sample_chapter_key: ch1_key.to_owned(),
        sample_chapter_page_urls: ch1_urls
            .iter()
            .take(3)
            .map(|u| u.as_str().to_owned())
            .collect(),
    })
}

/// Synthesizes candidate page URLs for `chapter_key` using a learned template.
#[must_use]
pub fn synthesize_chapter_urls(
    template: &LearnedImageUrlTemplate,
    chapter_key: &str,
    count_hint: usize,
) -> Vec<Url> {
    let mut out = Vec::with_capacity(count_hint);
    let width = usize::from(template.page_zero_pad.max(1));
    for offset in 0..count_hint {
        let idx = template
            .start_index
            .saturating_add(u32::try_from(offset).unwrap_or(u32::MAX));
        let formatted_num = format!("{idx:0width$}");
        let raw = format!(
            "{}{}{}{}{}",
            template.prefix_before_chapter,
            chapter_key,
            template.sep_between_chapter_and_page,
            formatted_num,
            template.suffix_after_page
        );
        if let Ok(u) = Url::parse(&raw) {
            out.push(u);
        }
    }
    out
}

fn split_trailing_page_and_ext(raw: &str) -> Option<(u32, u8, String)> {
    let no_query = raw.split(['?', '#']).next()?;
    let (before_ext, ext) = no_query.rsplit_once('.')?;
    if ext.is_empty() || ext.len() > 5 {
        return None;
    }
    let digits: String = before_ext
        .chars()
        .rev()
        .take_while(char::is_ascii_digit)
        .collect::<String>()
        .chars()
        .rev()
        .collect();
    if digits.is_empty() || digits.len() > 5 {
        return None;
    }
    let num = digits.parse::<u32>().ok()?;
    let pad = u8::try_from(digits.len()).ok()?;
    Some((num, pad, ext.to_ascii_lowercase()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn detects_expiring_signatures_and_disables_template_learning() {
        let signed =
            Url::parse("https://cdn.example.com/1/001.jpg?X-Amz-Signature=abc&Expires=999")
                .unwrap();
        assert!(has_expiring_signature(&signed));

        let ch1 = vec![
            Url::parse("https://cdn.example.com/1/001.jpg?X-Amz-Signature=abc&Expires=999")
                .unwrap(),
            Url::parse("https://cdn.example.com/1/002.jpg?X-Amz-Signature=def").unwrap(),
        ];
        let ch2 = vec![
            Url::parse("https://cdn.example.com/2/001.jpg?X-Amz-Signature=ghi").unwrap(),
            Url::parse("https://cdn.example.com/2/002.jpg?X-Amz-Signature=jkl").unwrap(),
        ];
        assert!(learn_template_from_two_chapters("1", &ch1, "2", &ch2).is_none());
    }

    #[test]
    fn learns_padded_template_and_synthesizes_chapter_urls() {
        let ch1 = vec![
            Url::parse("https://cdn.site.jp/manga/ch-10/001.webp").unwrap(),
            Url::parse("https://cdn.site.jp/manga/ch-10/002.webp").unwrap(),
        ];
        let ch2 = vec![
            Url::parse("https://cdn.site.jp/manga/ch-11/001.webp").unwrap(),
            Url::parse("https://cdn.site.jp/manga/ch-11/002.webp").unwrap(),
        ];
        let tpl = learn_template_from_two_chapters("ch-10", &ch1, "ch-11", &ch2)
            .expect("should learn template");
        assert_eq!(tpl.page_zero_pad, 3);
        assert_eq!(tpl.extension, "webp");

        let syn = synthesize_chapter_urls(&tpl, "ch-12", 2);
        assert_eq!(syn[0].as_str(), "https://cdn.site.jp/manga/ch-12/001.webp");
        assert_eq!(syn[1].as_str(), "https://cdn.site.jp/manga/ch-12/002.webp");
    }
}
