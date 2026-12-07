// Copyright (c) 2025-2026 RtMaga (DUXGVEB). Source-available, not Open Source.
// See LICENSE and COPYRIGHT.md in the repository root for permitted uses and restrictions.

//! Chinese/Japanese kanji numeral parser (`〇一二三四五六七八九十百千`) for chapter numbers.

/// Parses a CJK kanji numeral string (e.g. `"十二"` -> `Some(12.0)`, `"百二十三"` -> `Some(123.0)`).
#[must_use]
pub fn parse_cjk_number(input: &str) -> Option<f32> {
    let trimmed = input.trim();
    if trimmed.is_empty() {
        return None;
    }
    let mut total = 0_u32;
    let mut current = 0_u32;
    let mut saw_digit = false;

    for ch in trimmed.chars() {
        match cjk_digit_value(ch) {
            Some(d) => {
                saw_digit = true;
                current = d;
            }
            None => match ch {
                '十' | '拾' => {
                    saw_digit = true;
                    let mult = if current == 0 { 1 } else { current };
                    total = total.saturating_add(mult * 10);
                    current = 0;
                }
                '百' => {
                    saw_digit = true;
                    let mult = if current == 0 { 1 } else { current };
                    total = total.saturating_add(mult * 100);
                    current = 0;
                }
                '千' => {
                    saw_digit = true;
                    let mult = if current == 0 { 1 } else { current };
                    total = total.saturating_add(mult * 1000);
                    current = 0;
                }
                _ => return None,
            },
        }
    }

    if !saw_digit {
        return None;
    }
    let val = total.saturating_add(current);
    u16::try_from(val).ok().map(f32::from)
}

const fn cjk_digit_value(ch: char) -> Option<u32> {
    match ch {
        '〇' | '零' => Some(0),
        '一' | '壱' => Some(1),
        '二' | '弐' => Some(2),
        '三' | '参' => Some(3),
        '四' => Some(4),
        '五' => Some(5),
        '六' => Some(6),
        '七' => Some(7),
        '八' => Some(8),
        '九' => Some(9),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_kanji_chapter_numerals() {
        assert_eq!(parse_cjk_number("一"), Some(1.0));
        assert_eq!(parse_cjk_number("十"), Some(10.0));
        assert_eq!(parse_cjk_number("十二"), Some(12.0));
        assert_eq!(parse_cjk_number("二十五"), Some(25.0));
        assert_eq!(parse_cjk_number("百二十三"), Some(123.0));
        assert_eq!(parse_cjk_number("千"), Some(1000.0));
        assert_eq!(parse_cjk_number("番外"), None);
    }
}
