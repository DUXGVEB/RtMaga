// Copyright (c) 2025-2026 RtMaga (DUXGVEB). Source-available, not Open Source.
// See LICENSE and COPYRIGHT.md in the repository root for permitted uses and restrictions.

//! Multilingual relative and absolute chapter/update date parsing (CF13).
//!
//! Supports English, Vietnamese, Japanese, Chinese (Simplified/Traditional), Korean, Russian, and
//! Thai relative expressions alongside ISO `YYYY-MM-DD`, `DD/MM/YYYY`, CJK `YYYY年MM月DD日`,
//! and named-month formats (`Jan 12, 2026`).

use std::sync::LazyLock;

use regex::Regex;

static RELATIVE_TIME_RE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(
        r"(\d+)\s*(giây|phút|giờ|tiếng|ngày|tuần|tháng|năm|seconds?|secs?|minutes?|mins?|hours?|hrs?|days?|weeks?|months?|years?|秒|分钟|分鐘|分|小时|小時|時間|天|日|周|週|週間|个月|個月|ヶ月|か月|月|年|초|분|시간|일|주|개월|달|년|секунд[уы]?|минут[уы]?|час(?:а|ов)?|дн(?:я|ей)|день|недел[ьюи]|месяц(?:а|ев)?|год(?:а)?|лет|วินาที|นาที|ชั่วโมง|วัน|สัปดาห์|เดือน|ปี)",
    )
    .expect("valid relative time regex")
});

static CJK_YMD_DATE_RE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(\d{4})\s*(?:年|년)\s*(\d{1,2})\s*(?:月|월)\s*(\d{1,2})\s*(?:日|일)?")
        .expect("valid cjk date regex")
});

static YMD_DATE_RE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"\b(\d{4})[./\-](\d{1,2})[./\-](\d{1,2})\b").expect("valid ymd date regex")
});

static DMY_DATE_RE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"\b(\d{1,2})[./\-](\d{1,2})[./\-](\d{2,4})\b").expect("valid dmy date regex")
});

static EN_MONTH_DATE_RE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(
        r"\b(jan|feb|mar|apr|may|jun|jul|aug|sep|oct|nov|dec)[a-z]*\.?\s+(\d{1,2}),?\s+(\d{4})\b",
    )
    .expect("valid english month date regex")
});

/// Estimates elapsed age in hours from multilingual relative or absolute date strings.
#[must_use]
pub fn estimate_age_hours_from_label(raw: &str) -> Option<u64> {
    estimate_age_hours_at(raw, unix_secs_now())
}

/// Parses a chapter/update date string into an approximate Unix timestamp (seconds) relative to
/// `now_unix` (CF13).
#[must_use]
pub fn parse_chapter_date_unix(raw: &str, now_unix: i64) -> Option<i64> {
    let hours = estimate_age_hours_at(raw, u64::try_from(now_unix.max(0)).unwrap_or(0))?;
    let delta = i64::try_from(hours.saturating_mul(3600)).unwrap_or(i64::MAX);
    Some(now_unix.saturating_sub(delta))
}

/// Deterministic clock-injected age estimator in hours.
#[must_use]
#[expect(
    clippy::too_many_lines,
    reason = "sequential multilingual relative and absolute date format matchers"
)]
pub fn estimate_age_hours_at(raw: &str, now_unix_secs: u64) -> Option<u64> {
    let lower = crate::encoding::normalize_nfkc_for_matching(raw.trim()).to_lowercase();
    if lower.is_empty() {
        return None;
    }

    if lower.contains("vừa xong")
        || lower.contains("just now")
        || lower.contains("hôm nay")
        || lower.contains("today")
        || lower.contains("今日")
        || lower.contains("今天")
        || lower.contains("刚刚")
        || lower.contains("剛剛")
        || lower.contains("たった今")
        || lower.contains("오늘")
        || lower.contains("방금")
        || lower.contains("сегодня")
        || lower.contains("только что")
        || lower.contains("วันนี้")
        || lower.contains("เมื่อสักครู่")
    {
        return Some(1);
    }

    if lower.contains("hôm qua")
        || lower.contains("yesterday")
        || lower.contains("昨日")
        || lower.contains("昨天")
        || lower.contains("어제")
        || lower.contains("вчера")
        || lower.contains("เมื่อวาน")
    {
        return Some(24);
    }

    if let Some(caps) = RELATIVE_TIME_RE.captures(&lower) {
        let num = caps.get(1)?.as_str().parse::<u64>().ok()?;
        let unit = caps.get(2)?.as_str();
        let hours = match unit {
            "giây" | "phút" | "sec" | "secs" | "second" | "seconds" | "min" | "mins" | "minute"
            | "minutes" | "秒" | "초" | "分钟" | "分鐘" | "分" | "분" | "винาที" | "วินาที"
            | "นาที" => 0,
            u if u.starts_with("секунд") || u.starts_with("минут") => 0,
            "giờ"
            | "tiếng"
            | "hour"
            | "hours"
            | "hr"
            | "hrs"
            | "小时"
            | "小時"
            | "時間"
            | "시간"
            | "ชั่วโมง" => num,
            u if u.starts_with("час") => num,
            "ngày" | "day" | "days" | "天" | "日" | "일" | "день" | "วัน" => {
                num.saturating_mul(24)
            }
            u if u.starts_with("дн") => num.saturating_mul(24),
            "tuần" | "week" | "weeks" | "周" | "週" | "週間" | "주" | "สัปดาห์" => {
                num.saturating_mul(24 * 7)
            }
            u if u.starts_with("недел") => num.saturating_mul(24 * 7),
            "tháng" | "month" | "months" | "个月" | "個月" | "ヶ月" | "か月" | "개월" | "달"
            | "月" | "เดือน" => num.saturating_mul(24 * 30),
            u if u.starts_with("месяц") => num.saturating_mul(24 * 30),
            "năm" | "year" | "years" | "年" | "년" | "лет" | "ปี" => {
                num.saturating_mul(24 * 365)
            }
            u if u.starts_with("год") => num.saturating_mul(24 * 365),
            _ => return None,
        };
        return Some(hours);
    }

    let now_days = now_unix_secs / 86_400;
    if let Some(caps) = CJK_YMD_DATE_RE.captures(&lower) {
        let y = caps.get(1)?.as_str().parse::<i32>().ok()?;
        let m = caps.get(2)?.as_str().parse::<u32>().ok()?;
        let d = caps.get(3)?.as_str().parse::<u32>().ok()?;
        let target_days = civil_to_days(y, m, d)?;
        return Some(now_days.saturating_sub(target_days).saturating_mul(24));
    }
    if let Some(caps) = EN_MONTH_DATE_RE.captures(&lower) {
        let m = match caps.get(1)?.as_str() {
            "jan" => 1,
            "feb" => 2,
            "mar" => 3,
            "apr" => 4,
            "may" => 5,
            "jun" => 6,
            "jul" => 7,
            "aug" => 8,
            "sep" => 9,
            "oct" => 10,
            "nov" => 11,
            "dec" => 12,
            _ => return None,
        };
        let d = caps.get(2)?.as_str().parse::<u32>().ok()?;
        let y = caps.get(3)?.as_str().parse::<i32>().ok()?;
        let target_days = civil_to_days(y, m, d)?;
        return Some(now_days.saturating_sub(target_days).saturating_mul(24));
    }
    if let Some(caps) = YMD_DATE_RE.captures(&lower) {
        let y = caps.get(1)?.as_str().parse::<i32>().ok()?;
        let m = caps.get(2)?.as_str().parse::<u32>().ok()?;
        let d = caps.get(3)?.as_str().parse::<u32>().ok()?;
        let target_days = civil_to_days(y, m, d)?;
        return Some(now_days.saturating_sub(target_days).saturating_mul(24));
    }
    if let Some(caps) = DMY_DATE_RE.captures(&lower) {
        let d = caps.get(1)?.as_str().parse::<u32>().ok()?;
        let m = caps.get(2)?.as_str().parse::<u32>().ok()?;
        let mut y = caps.get(3)?.as_str().parse::<i32>().ok()?;
        if y < 100 {
            y += 2000;
        }
        let target_days = civil_to_days(y, m, d)?;
        return Some(now_days.saturating_sub(target_days).saturating_mul(24));
    }

    None
}

fn unix_secs_now() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs()
}

/// Howard Hinnant's civil-from-epoch day formula (`1970-01-01` = day 0).
fn civil_to_days(year: i32, month: u32, day: u32) -> Option<u64> {
    if !(1..=12).contains(&month) || !(1..=31).contains(&day) || year < 1970 {
        return None;
    }
    let y = i64::from(year) - i64::from(month <= 2);
    let era = if y >= 0 { y } else { y - 399 } / 400;
    let yoe = y - era * 400;
    let m_adj = i64::from(month) + if month > 2 { -3 } else { 9 };
    let doy = (153 * m_adj + 2) / 5 + i64::from(day) - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    let days = era * 146_097 + doe - 719_468;
    u64::try_from(days).ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_multilingual_relative_and_absolute_dates() {
        let now = 1_760_000_000_u64;
        assert_eq!(
            estimate_age_hours_at("3 hours ago", now),
            Some(3),
            "EN hours"
        );
        assert_eq!(
            estimate_age_hours_at("2 ngày trước", now),
            Some(48),
            "VI days"
        );
        assert_eq!(estimate_age_hours_at("5時間前", now), Some(5), "JA hours");
        assert_eq!(estimate_age_hours_at("3天前", now), Some(72), "ZH days");
        assert_eq!(estimate_age_hours_at("2주 전", now), Some(336), "KO weeks");
        assert_eq!(
            estimate_age_hours_at("4 дня назад", now),
            Some(96),
            "RU days"
        );
        assert_eq!(estimate_age_hours_at("3 วันที่แล้ว", now), Some(72), "TH days");
        assert!(
            estimate_age_hours_at("Jan 12, 2025", now).is_some(),
            "English month format"
        );
        assert!(
            estimate_age_hours_at("2025年08月15日", now).is_some(),
            "CJK YMD format"
        );
    }
}
