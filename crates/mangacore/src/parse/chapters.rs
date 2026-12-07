//! Generic heuristic for discovering and ordering chapter links on a manga page.

use std::collections::{BTreeMap, HashSet};
use std::sync::LazyLock;

use regex::Regex;
use scraper::{Html, Selector};
use url::Url;

use crate::model::ChapterRef;
use crate::parse::dom::{abs_url, clean_text, is_inside_chrome, url_pattern_key};

static LINK_SEL: LazyLock<Selector> =
    LazyLock::new(|| Selector::parse("a[href]").expect("static selector is valid"));

static CHAPTER_NUM_RE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(
        r"(?i)(?:chapter|chap|chương|chuong|ch\.?|episode|ep\.?|tập|tap|cap[ií]tulo|cap\.?|chapitre|kapitel|глава|ตอน(?:ที่)?|bab|第)[\s\-_.:/#]*(\d+)(?:([.,\-])(\d+))?",
    )
    .expect("static regex is valid")
});

static JP_WA_RE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(\d+(?:\.\d+)?)\s*(?:話|话|화|章|巻|回|巻|권|편|集|話数)")
        .expect("static regex is valid")
});

static CJK_CH_RE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"第?\s*([〇零一二三四五六七八九十百千]+)\s*(?:話|话|章|回|集|巻)")
        .expect("static regex is valid")
});

/// Parses a chapter number (including fractional chapters like `12.5` or `12-5`, fullwidth digits,
/// and CJK kanji numerals like `第十二話`) from text or URL.
pub fn extract_chapter_number(input: &str) -> Option<f32> {
    let norm = crate::encoding::normalize_nfkc_for_matching(input);
    if let Some(caps) = CHAPTER_NUM_RE.captures(&norm) {
        let whole = caps.get(1)?.as_str();
        if whole.len() >= 10 {
            return None;
        }
        if let (Some(sep), Some(frac)) = (caps.get(2), caps.get(3)) {
            let is_valid_fraction = sep.as_str() != "-" || frac.as_str().len() <= 2;
            if is_valid_fraction {
                return format!("{whole}.{}", frac.as_str()).parse::<f32>().ok();
            }
        }
        return whole.parse::<f32>().ok();
    }
    if let Some(jp_caps) = JP_WA_RE.captures(&norm) {
        let num = jp_caps.get(1)?.as_str();
        if num.len() < 10 {
            return num.parse::<f32>().ok();
        }
    }
    if let Some(cjk_caps) = CJK_CH_RE.captures(&norm) {
        return crate::parse::cjk_numerals::parse_cjk_number(cjk_caps.get(1)?.as_str());
    }
    None
}

/// Extracts the dominant chapter list from an arbitrary manga HTML page, ordered ascending.
pub fn extract_chapters(doc: &Html, base: &Url) -> Vec<ChapterRef> {
    let page_host = base.host_str().unwrap_or("").to_ascii_lowercase();
    let mut groups: BTreeMap<String, Vec<(usize, ChapterRef)>> = BTreeMap::new();

    for (dom_idx, link) in doc.select(&LINK_SEL).enumerate() {
        if is_inside_chrome(link) {
            continue;
        }
        let Some(href) = link.value().attr("href") else {
            continue;
        };
        let Some(url) = abs_url(base, href) else {
            continue;
        };
        if url.host_str().unwrap_or("").to_ascii_lowercase() != page_host {
            continue;
        }
        if url.path() == base.path() && url.query() == base.query() {
            continue;
        }

        let text = clean_text(&link.text().collect::<String>());
        let number = extract_chapter_number(&text)
            .or_else(|| extract_chapter_number(url.path()))
            .or_else(|| url.query().and_then(extract_chapter_number));
        if number.is_none() {
            continue;
        }

        let name = if text.is_empty() {
            number.map_or_else(
                || url.path().to_owned(),
                |n| format!("Chapter {}", format_chapter_num(n)),
            )
        } else {
            text
        };

        let pattern = url_pattern_key(&url);
        groups
            .entry(pattern)
            .or_default()
            .push((dom_idx, ChapterRef::simple(url, name, number)));
    }

    let mut deduped_groups: Vec<Vec<(usize, ChapterRef)>> = groups
        .into_values()
        .map(|mut group| {
            let mut seen = HashSet::new();
            group.retain(|(_, ch)| seen.insert(ch.url.as_str().to_owned()));
            group
        })
        .filter(|g| !g.is_empty())
        .collect();

    if deduped_groups.is_empty() {
        return Vec::new();
    }

    let best_idx = deduped_groups
        .iter()
        .enumerate()
        .max_by_key(|(_, g)| g.len())
        .map_or(0, |(idx, _)| idx);
    let mut merged = deduped_groups.swap_remove(best_idx);

    // Retain secondary URL pattern buckets (e.g. `/extra-1`, `/chapter-10-omake`) when they share
    // the same manga path prefix as the dominant chapter bucket or the page URL itself.
    let anchor_prefix = shared_manga_prefix(&merged, base);
    let mut seen_urls: HashSet<String> = merged
        .iter()
        .map(|(_, ch)| ch.url.as_str().trim_end_matches('/').to_owned())
        .collect();

    if let Some(prefix) = anchor_prefix {
        for group in deduped_groups {
            let matches_series = group.iter().all(|(_, ch)| {
                let p = ch.url.path().to_ascii_lowercase();
                p.starts_with(&prefix)
            });
            if matches_series {
                for (dom_idx, ch) in group {
                    let norm = ch.url.as_str().trim_end_matches('/').to_owned();
                    if seen_urls.insert(norm) {
                        merged.push((dom_idx, ch));
                    }
                }
            }
        }
    }

    // Sort ascending by chapter number; break ties by DOM order.
    merged.sort_by(|(idx_a, a), (idx_b, b)| match (a.number, b.number) {
        (Some(na), Some(nb)) => na.total_cmp(&nb).then_with(|| idx_a.cmp(idx_b)),
        (Some(_), None) => std::cmp::Ordering::Less,
        (None, Some(_)) => std::cmp::Ordering::Greater,
        (None, None) => idx_a.cmp(idx_b),
    });

    merged.into_iter().map(|(_, ch)| ch).collect()
}

fn shared_manga_prefix(dominant: &[(usize, ChapterRef)], base: &Url) -> Option<String> {
    let base_segs: Vec<String> = base
        .path_segments()
        .map(|it| {
            it.filter(|s| !s.is_empty())
                .map(str::to_ascii_lowercase)
                .collect()
        })
        .unwrap_or_default();
    if base_segs.len() >= 2 {
        let candidate = format!("/{}/{}/", base_segs[0], base_segs[1]);
        if dominant
            .iter()
            .any(|(_, ch)| ch.url.path().to_ascii_lowercase().starts_with(&candidate))
        {
            return Some(candidate);
        }
    }
    let first_segs: Vec<String> = dominant
        .first()?
        .1
        .url
        .path_segments()?
        .filter(|s| !s.is_empty())
        .map(str::to_ascii_lowercase)
        .collect();
    if first_segs.len() >= 3 {
        let prefix_len = first_segs.len().saturating_sub(1);
        let candidate = format!("/{}/", first_segs[..prefix_len].join("/"));
        if dominant
            .iter()
            .all(|(_, ch)| ch.url.path().to_ascii_lowercase().starts_with(&candidate))
        {
            return Some(candidate);
        }
    }
    None
}

/// Derives a replayable CSS selector (`"<container> a[href]"`) for the dominant chapter list
/// container when present, enabling Tier 0 cached detail extraction on repeat visits.
#[must_use]
pub fn derive_chapter_link_selector(doc: &Html, base: &Url) -> Option<String> {
    let page_host = base.host_str().unwrap_or("").to_ascii_lowercase();
    let mut container_counts: BTreeMap<String, usize> = BTreeMap::new();

    for link in doc.select(&LINK_SEL) {
        if is_inside_chrome(link) {
            continue;
        }
        let Some(href) = link.value().attr("href") else {
            continue;
        };
        let Some(url) = abs_url(base, href) else {
            continue;
        };
        if url.host_str().unwrap_or("").to_ascii_lowercase() != page_host {
            continue;
        }
        let text = clean_text(&link.text().collect::<String>());
        if extract_chapter_number(&text)
            .or_else(|| extract_chapter_number(url.path()))
            .is_none()
        {
            continue;
        }
        for ancestor in link
            .ancestors()
            .filter_map(scraper::ElementRef::wrap)
            .take(3)
        {
            if matches!(ancestor.value().name(), "body" | "html") {
                continue;
            }
            if let Some(sel) = derive_safe_container_selector(ancestor) {
                *container_counts.entry(sel).or_insert(0) += 1;
                break;
            }
        }
    }

    container_counts
        .into_iter()
        .filter(|(_, count)| *count >= 2)
        .max_by_key(|(_, count)| *count)
        .map(|(sel, _)| format!("{sel} a[href]"))
}

fn derive_safe_container_selector(el: scraper::ElementRef<'_>) -> Option<String> {
    let val = el.value();
    let is_safe = |s: &str| {
        !s.is_empty()
            && s.len() <= 36
            && s.bytes()
                .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
            && !s.as_bytes()[0].is_ascii_digit()
            && !s.chars().any(|c| c.is_ascii_digit())
    };
    if let Some(id) = val.attr("id").map(str::trim)
        && is_safe(id)
    {
        return Some(format!("#{id}"));
    }
    if let Some(cls) = val.attr("class") {
        let classes: Vec<&str> = cls
            .split_whitespace()
            .filter(|c| is_safe(c))
            .take(2)
            .collect();
        if !classes.is_empty() {
            return Some(format!("{}.{}", val.name(), classes.join(".")));
        }
    }
    None
}

/// Extracts chapters directly using a cached CSS link selector from a learned
/// [`crate::profile::SiteProfile`] (Tier 0 fast path).
#[must_use]
pub fn extract_chapters_with_selector(
    doc: &Html,
    base: &Url,
    selector_str: &str,
) -> Vec<ChapterRef> {
    let Ok(sel) = Selector::parse(selector_str) else {
        return Vec::new();
    };
    let page_host = base.host_str().unwrap_or("").to_ascii_lowercase();
    let mut seen = HashSet::new();
    let mut found: Vec<(usize, ChapterRef)> = Vec::new();

    for (dom_idx, link) in doc.select(&sel).enumerate() {
        if is_inside_chrome(link) {
            continue;
        }
        let Some(href) = link.value().attr("href") else {
            continue;
        };
        let Some(url) = abs_url(base, href) else {
            continue;
        };
        if url.host_str().unwrap_or("").to_ascii_lowercase() != page_host {
            continue;
        }
        if url.path() == base.path() && url.query() == base.query() {
            continue;
        }
        let norm = url.as_str().trim_end_matches('/').to_owned();
        if !seen.insert(norm) {
            continue;
        }
        let text = clean_text(&link.text().collect::<String>());
        let number = extract_chapter_number(&text)
            .or_else(|| extract_chapter_number(url.path()))
            .or_else(|| url.query().and_then(extract_chapter_number));
        let name = if text.is_empty() {
            number.map_or_else(
                || url.path().to_owned(),
                |n| format!("Chapter {}", format_chapter_num(n)),
            )
        } else {
            text
        };
        found.push((dom_idx, ChapterRef::simple(url, name, number)));
    }

    found.sort_by(|(idx_a, a), (idx_b, b)| match (a.number, b.number) {
        (Some(na), Some(nb)) => na.total_cmp(&nb).then_with(|| idx_a.cmp(idx_b)),
        (Some(_), None) => std::cmp::Ordering::Less,
        (None, Some(_)) => std::cmp::Ordering::Greater,
        (None, None) => idx_a.cmp(idx_b),
    });
    found.into_iter().map(|(_, ch)| ch).collect()
}

/// Formats a chapter number without redundant `.0` for integer values.
pub fn format_chapter_num(n: f32) -> String {
    if (n.fract()).abs() < f32::EPSILON {
        format!("{n:.0}")
    } else {
        format!("{n}")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hyphen_dates_or_slug_ids_do_not_become_decimals() {
        assert_eq!(extract_chapter_number("chap-10-2026"), Some(10.0));
        assert_eq!(extract_chapter_number("chapter-5-12345"), Some(5.0));
        assert_eq!(extract_chapter_number("chap-10-5"), Some(10.5));
        assert_eq!(extract_chapter_number("Chapter 12.5"), Some(12.5));
    }

    #[test]
    fn extract_chapters_keeps_same_series_extra_url_patterns() {
        let html = r#"
            <html><body><main>
              <a href="/manga/hero/chapter-1">Chapter 1</a>
              <a href="/manga/hero/chapter-2">Chapter 2</a>
              <a href="/manga/hero/chapter-3">Chapter 3</a>
              <a href="/manga/hero/extra-1">Chapter 3.5 Extra</a>
            </main></body></html>
        "#;
        let doc = Html::parse_document(html);
        let base = Url::parse("https://example.com/manga/hero/").unwrap();
        let chapters = extract_chapters(&doc, &base);
        assert_eq!(chapters.len(), 4);
        assert!(chapters.iter().any(|c| c.url.path().ends_with("/extra-1")));
    }
}
