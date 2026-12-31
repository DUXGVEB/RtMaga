use std::collections::HashSet;
use std::time::Duration;

use reqwest::Client;
use reqwest::header::{
    ACCEPT, ACCEPT_LANGUAGE, AUTHORIZATION, CONTENT_TYPE, ETAG, IF_MODIFIED_SINCE, IF_NONE_MATCH,
    LAST_MODIFIED, REFERER, USER_AGENT,
};
use serde_json::Value;
use url::Url;

use crate::http::CancellationToken;
use crate::url_manga::meta::{
    FoundChapter, extract_chapter_list_from_html, extract_chapters_from_embedded_json,
    find_html_series_pagination_base, validate_and_normalize_chapters,
};
use crate::url_manga::{
    UrlMangaError, adaptive_accept_language, check_access_block_for_request, decode_html_bytes,
    format_error_chain,
};

const STALE_30_DAYS_SECS: i64 = 30 * 86_400;
const STALE_90_DAYS_SECS: i64 = 90 * 86_400;
const COOLDOWN_24H_SECS: i64 = 24 * 3_600;
const COOLDOWN_48H_SECS: i64 = 48 * 3_600;
const MIN_RECHECK_SECS: i64 = 3_600;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
#[non_exhaustive]
pub enum ChapterOrderHint {
    #[default]
    Unknown,
    NewestFirst,
    OldestFirst,
}

impl ChapterOrderHint {
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Unknown => "unknown",
            Self::NewestFirst => "desc",
            Self::OldestFirst => "asc",
        }
    }

    #[must_use]
    pub fn from_db(raw: Option<&str>) -> Self {
        match raw.map(str::trim) {
            Some("desc") => Self::NewestFirst,
            Some("asc") => Self::OldestFirst,
            _ => Self::Unknown,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
#[non_exhaustive]
pub enum UpdateAdapterKind {
    #[default]
    Auto,
    Layer0Api,
    RestV5Api,
    StaticHtml,
    EmbeddedJson,
    WebViewDom,
}

impl UpdateAdapterKind {
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Auto => "auto",
            Self::Layer0Api => "layer0_api",
            Self::RestV5Api => "rest_v5_api",
            Self::StaticHtml => "static_html",
            Self::EmbeddedJson => "embedded_json",
            Self::WebViewDom => "webview_dom",
        }
    }

    #[must_use]
    pub fn from_db(raw: Option<&str>) -> Self {
        match raw.map(str::trim) {
            Some("layer0_api") => Self::Layer0Api,
            Some("rest_v5_api") => Self::RestV5Api,
            Some("static_html") => Self::StaticHtml,
            Some("embedded_json") => Self::EmbeddedJson,
            Some("webview_dom") => Self::WebViewDom,
            _ => Self::Auto,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub enum UpdateErrorKind {
    CaptchaOrBot,
    RateLimited,
    LoginRequired,
    PaidContent,
    NotFound,
    Timeout,
    NetworkBlocked,
    ParseEmpty,
    Other,
}

impl UpdateErrorKind {
    #[must_use]
    pub const fn code(self) -> &'static str {
        match self {
            Self::CaptchaOrBot => "captcha_or_bot",
            Self::RateLimited => "rate_limited",
            Self::LoginRequired => "login_required",
            Self::PaidContent => "paid_content",
            Self::NotFound => "not_found",
            Self::Timeout => "timeout",
            Self::NetworkBlocked => "network_blocked",
            Self::ParseEmpty => "parse_empty",
            Self::Other => "other",
        }
    }

    #[must_use]
    pub const fn is_hard_stop(self) -> bool {
        matches!(
            self,
            Self::CaptchaOrBot
                | Self::RateLimited
                | Self::LoginRequired
                | Self::PaidContent
                | Self::NotFound
        )
    }

    #[must_use]
    pub const fn requires_user_action(self) -> bool {
        matches!(
            self,
            Self::CaptchaOrBot | Self::LoginRequired | Self::PaidContent
        )
    }

    #[must_use]
    pub const fn aborts_host_bucket(self) -> bool {
        matches!(
            self,
            Self::CaptchaOrBot | Self::RateLimited | Self::LoginRequired | Self::PaidContent
        )
    }
}

#[must_use]
pub fn classify_update_error(err: &UrlMangaError) -> UpdateErrorKind {
    match err {
        UrlMangaError::Challenge { .. } | UrlMangaError::ProtectedContent(_) => {
            UpdateErrorKind::CaptchaOrBot
        }
        UrlMangaError::LoginRequired(_) => UpdateErrorKind::LoginRequired,
        UrlMangaError::PaidContent(_) => UpdateErrorKind::PaidContent,
        UrlMangaError::NoChapters(_) | UrlMangaError::CatalogPage(_) => UpdateErrorKind::ParseEmpty,
        UrlMangaError::Network(msg) => classify_network_error_msg(msg),
        _ => UpdateErrorKind::Other,
    }
}

fn classify_network_error_msg(msg: &str) -> UpdateErrorKind {
    let low = msg.to_ascii_lowercase();
    if low.contains("429") || low.contains("rate_limited") || low.contains("too many requests") {
        return UpdateErrorKind::RateLimited;
    }
    if low.contains("http 404") || low.contains("api_not_found") {
        return UpdateErrorKind::NotFound;
    }
    if low.contains("http 403") && (low.contains("cloudflare") || low.contains("challenge")) {
        return UpdateErrorKind::CaptchaOrBot;
    }
    if low.contains("timed out") || low.contains("timeout") {
        return UpdateErrorKind::Timeout;
    }
    if low.contains("dns")
        || low.contains("connect")
        || low.contains("reset")
        || low.contains("tls")
        || low.contains("certificate")
        || low.contains("ssl")
        || low.contains("refused")
    {
        return UpdateErrorKind::NetworkBlocked;
    }
    UpdateErrorKind::Other
}

#[derive(Debug, Clone)]
pub struct ConditionalHtmlResult {
    pub html: String,
    pub final_url: Url,
    pub etag: Option<String>,
    pub last_modified: Option<String>,
}

#[derive(Debug, Clone)]
#[non_exhaustive]
pub enum ConditionalFetchResult {
    NotModified,
    Fresh(ConditionalHtmlResult),
}

pub async fn fetch_html_conditional(
    c: &Client,
    u: &str,
    rf: &str,
    etag: Option<&str>,
    last_modified: Option<&str>,
    cancel: &CancellationToken,
) -> Result<ConditionalFetchResult, UrlMangaError> {
    if cancel.is_cancelled() {
        return Err(UrlMangaError::Cancelled);
    }
    let accept_lang = adaptive_accept_language(u);
    let parsed_initial = Url::parse(u).ok();
    let mut req = c
        .get(u)
        .header(REFERER, rf)
        .header(
            ACCEPT,
            "text/html,application/xhtml+xml,application/xml;q=0.9,*/*;q=0.8",
        )
        .header(ACCEPT_LANGUAGE, accept_lang);
    if let Some(tag) = etag.map(str::trim).filter(|s| !s.is_empty()) {
        req = req.header(IF_NONE_MATCH, tag);
    }
    if let Some(lm) = last_modified.map(str::trim).filter(|s| !s.is_empty()) {
        req = req.header(IF_MODIFIED_SINCE, lm);
    }
    if let Some(ref init_u) = parsed_initial {
        if let Some(ua) = crate::auth_session::current_task_auth_user_agent(init_u) {
            req = req.header(USER_AGENT, ua);
        }
        if let Some(token) = crate::auth_session::current_task_bearer_token(init_u) {
            req = req.header(AUTHORIZATION, format!("Bearer {token}"));
        }
    }
    let r = tokio::select! {
        biased;
        () = cancel.cancelled() => return Err(UrlMangaError::Cancelled),
        res = req.send() => res.map_err(|e| UrlMangaError::Network(format_error_chain(&e)))?,
    };
    let status = r.status();
    if status.as_u16() == 304 {
        return Ok(ConditionalFetchResult::NotModified);
    }
    let cf_mitigated = r
        .headers()
        .get("cf-mitigated")
        .and_then(|v| v.to_str().ok())
        .map(str::to_owned);
    let resp_etag = r
        .headers()
        .get(ETAG)
        .and_then(|v| v.to_str().ok())
        .map(|s| s.trim().to_owned())
        .filter(|s| !s.is_empty() && s.len() <= 256);
    let resp_last_modified = r
        .headers()
        .get(LAST_MODIFIED)
        .and_then(|v| v.to_str().ok())
        .map(|s| s.trim().to_owned())
        .filter(|s| !s.is_empty() && s.len() <= 128);
    let final_url = r.url().clone();
    if status.as_u16() == 401 {
        return Err(UrlMangaError::LoginRequired(final_url.to_string()));
    }
    if status.as_u16() == 402 {
        return Err(UrlMangaError::PaidContent(final_url.to_string()));
    }
    let ct_charset = r
        .headers()
        .get(CONTENT_TYPE)
        .and_then(|v| v.to_str().ok())
        .and_then(|v| {
            v.split(';')
                .find_map(|p| p.trim().strip_prefix("charset="))
                .map(|s| s.trim_matches(['"', '\'', ' ']).to_owned())
        });
    let bytes = tokio::select! {
        biased;
        () = cancel.cancelled() => return Err(UrlMangaError::Cancelled),
        res = r.bytes() => res.map_err(|e| UrlMangaError::Network(format_error_chain(&e)))?,
    };
    let host = final_url.host_str().unwrap_or("");
    let html = decode_html_bytes(&bytes, ct_charset.as_deref(), host);
    let init_ref = parsed_initial.as_ref().unwrap_or(&final_url);
    if let Some(gate) = check_access_block_for_request(
        Some(status.as_u16()),
        cf_mitigated.as_deref(),
        init_ref,
        &final_url,
        &html,
    ) {
        return Err(gate);
    }
    if !status.is_success() {
        return Err(UrlMangaError::Network(format!(
            "HTTP {} for {}",
            status.as_u16(),
            final_url
        )));
    }
    Ok(ConditionalFetchResult::Fresh(ConditionalHtmlResult {
        html,
        final_url,
        etag: resp_etag,
        last_modified: resp_last_modified,
    }))
}

#[derive(Debug, Clone)]
#[non_exhaustive]
pub enum FastHtmlChaptersOutcome {
    NotModified,
    Chapters {
        chapters: Vec<FoundChapter>,
        final_url: Url,
        etag: Option<String>,
        last_modified: Option<String>,
        adapter: UpdateAdapterKind,
    },
}

pub async fn fetch_chapters_fast_html(
    c: &Client,
    series_url: &Url,
    etag: Option<&str>,
    last_modified: Option<&str>,
    order_hint: ChapterOrderHint,
    cancel: &CancellationToken,
) -> Result<FastHtmlChaptersOutcome, UrlMangaError> {
    let fetched = match fetch_html_conditional(
        c,
        series_url.as_str(),
        series_url.as_str(),
        etag,
        last_modified,
        cancel,
    )
    .await?
    {
        ConditionalFetchResult::NotModified => return Ok(FastHtmlChaptersOutcome::NotModified),
        ConditionalFetchResult::Fresh(res) => res,
    };

    let mut chapters = extract_chapter_list_from_html(&fetched.html, &fetched.final_url);
    let embedded = extract_chapters_from_embedded_json(&fetched.html, &fetched.final_url, None);
    let mut adapter = UpdateAdapterKind::StaticHtml;
    if embedded.len() > chapters.len() {
        chapters = embedded;
        adapter = UpdateAdapterKind::EmbeddedJson;
    }

    let detected_order = if order_hint == ChapterOrderHint::Unknown {
        detect_chapter_order(&chapters)
    } else {
        order_hint
    };

    if detected_order == ChapterOrderHint::OldestFirst
        && let Some((page_key, last_page)) =
            find_html_series_pagination_base(&fetched.html, &fetched.final_url)
        && last_page >= 2
    {
        let mut last_url = fetched.final_url.clone();
        let kept_pairs: Vec<(String, String)> = fetched
            .final_url
            .query_pairs()
            .filter(|(k, _)| k.as_ref() != page_key.as_str())
            .map(|(k, v)| (k.into_owned(), v.into_owned()))
            .collect();
        {
            let mut qp = last_url.query_pairs_mut();
            qp.clear();
            for (k, v) in kept_pairs {
                qp.append_pair(&k, &v);
            }
            qp.append_pair(&page_key, &last_page.to_string());
        }
        if let Ok(Ok(ConditionalFetchResult::Fresh(last_res))) = tokio::time::timeout(
            Duration::from_secs(6),
            fetch_html_conditional(
                c,
                last_url.as_str(),
                fetched.final_url.as_str(),
                None,
                None,
                cancel,
            ),
        )
        .await
        {
            let last_chaps = extract_chapter_list_from_html(&last_res.html, &last_res.final_url);
            if !last_chaps.is_empty() {
                chapters = last_chaps;
            }
        }
    }

    if chapters.is_empty() {
        return Err(UrlMangaError::NoChapters(fetched.final_url.to_string()));
    }

    Ok(FastHtmlChaptersOutcome::Chapters {
        chapters: validate_and_normalize_chapters(chapters, &fetched.final_url),
        final_url: fetched.final_url,
        etag: fetched.etag,
        last_modified: fetched.last_modified,
        adapter,
    })
}

#[must_use]
pub fn detect_chapter_order(chapters: &[FoundChapter]) -> ChapterOrderHint {
    let first_num = chapters.iter().find_map(|c| c.chapter_num);
    let last_num = chapters.iter().rev().find_map(|c| c.chapter_num);
    match (first_num, last_num) {
        (Some(a), Some(b)) if (a - b).abs() > 1e-4 => {
            if a > b {
                ChapterOrderHint::NewestFirst
            } else {
                ChapterOrderHint::OldestFirst
            }
        }
        _ => ChapterOrderHint::Unknown,
    }
}

#[must_use]
pub fn filter_incremental_new_chapters<S: std::hash::BuildHasher>(
    discovered: &[FoundChapter],
    existing_urls: &HashSet<String, S>,
    known_max_chapter: Option<f64>,
    order_hint: ChapterOrderHint,
) -> (Vec<FoundChapter>, ChapterOrderHint) {
    let detected = detect_chapter_order(discovered);
    let effective_order = if detected == ChapterOrderHint::Unknown {
        order_hint
    } else {
        detected
    };
    if existing_urls.is_empty() || discovered.is_empty() {
        return (Vec::new(), effective_order);
    }

    let mut fresh: Vec<FoundChapter> = Vec::new();
    let mut seen_new: HashSet<String> = HashSet::new();

    match effective_order {
        ChapterOrderHint::NewestFirst => {
            collect_until_known_boundary(
                discovered.iter(),
                existing_urls,
                known_max_chapter,
                &mut seen_new,
                &mut fresh,
            );
        }
        ChapterOrderHint::OldestFirst => {
            collect_until_known_boundary(
                discovered.iter().rev(),
                existing_urls,
                known_max_chapter,
                &mut seen_new,
                &mut fresh,
            );
        }
        ChapterOrderHint::Unknown => {
            for ch in discovered {
                let norm = normalize_chapter_key(&ch.url);
                if existing_urls.contains(&norm) || !seen_new.insert(norm) {
                    continue;
                }
                if known_max_chapter.is_none_or(|max_n| ch.chapter_num.is_none_or(|n| n > max_n)) {
                    fresh.push(ch.clone());
                }
            }
        }
    }

    if let Some(max_n) = known_max_chapter {
        for ch in discovered {
            if ch.chapter_num.is_some_and(|n| n > max_n + 1e-6) {
                let norm = normalize_chapter_key(&ch.url);
                if !existing_urls.contains(&norm) && seen_new.insert(norm) {
                    fresh.push(ch.clone());
                }
            }
        }
    }

    fresh.sort_by(|a, b| match (a.chapter_num, b.chapter_num) {
        (Some(x), Some(y)) => x.total_cmp(&y),
        _ => std::cmp::Ordering::Equal,
    });
    (fresh, effective_order)
}

fn collect_until_known_boundary<'a, I, S: std::hash::BuildHasher>(
    iter: I,
    existing_urls: &HashSet<String, S>,
    known_max_chapter: Option<f64>,
    seen_new: &mut HashSet<String>,
    out: &mut Vec<FoundChapter>,
) where
    I: Iterator<Item = &'a FoundChapter>,
{
    for ch in iter {
        let norm = normalize_chapter_key(&ch.url);
        if existing_urls.contains(&norm) {
            break;
        }
        if let (Some(max_n), Some(cur_n)) = (known_max_chapter, ch.chapter_num)
            && cur_n <= max_n + 1e-6
        {
            break;
        }
        if seen_new.insert(norm) {
            out.push(ch.clone());
        }
    }
}

fn normalize_chapter_key(raw: &str) -> String {
    raw.trim().trim_end_matches('/').to_owned()
}

fn is_uuid_segment(seg: &str) -> bool {
    let bytes = seg.as_bytes();
    if bytes.len() != 36 {
        return false;
    }
    bytes.iter().enumerate().all(|(i, b)| match i {
        8 | 13 | 18 | 23 => *b == b'-',
        _ => b.is_ascii_hexdigit(),
    })
}

fn extract_rest_v5_series_id(series_url: &Url) -> Option<String> {
    let segs: Vec<&str> = series_url
        .path_segments()?
        .filter(|s| !s.is_empty())
        .collect();
    if segs.len() >= 2 && matches!(segs[0], "title" | "manga") && is_uuid_segment(segs[1]) {
        return Some(segs[1].to_owned());
    }
    None
}

pub async fn try_rest_manga_v5_series_feed_fast(
    c: &Client,
    series_url: &Url,
    cancel: &CancellationToken,
) -> Option<Vec<FoundChapter>> {
    if cancel.is_cancelled() {
        return None;
    }
    let series_id = extract_rest_v5_series_id(series_url)?;
    let raw_host = series_url.host_str()?;
    let root_host = raw_host
        .trim_start_matches("www.")
        .trim_start_matches("m.")
        .to_ascii_lowercase();
    if root_host.is_empty()
        || !root_host.contains('.')
        || root_host.starts_with("api.")
        || root_host.parse::<std::net::IpAddr>().is_ok()
    {
        return None;
    }
    let api_url = format!(
        "{}://api.{root_host}/manga/{series_id}/feed?limit=24&order[chapter]=desc&order[publishAt]=desc&includeExternalUrl=0",
        series_url.scheme()
    );
    let req = c
        .get(&api_url)
        .header(USER_AGENT, crate::pipeline::API_USER_AGENT)
        .header(ACCEPT, "application/json")
        .timeout(Duration::from_secs(7));
    let resp = tokio::select! {
        biased;
        () = cancel.cancelled() => return None,
        res = req.send() => res.ok()?,
    };
    if !resp.status().is_success() {
        return None;
    }
    let body = tokio::select! {
        biased;
        () = cancel.cancelled() => return None,
        res = resp.text() => res.ok()?,
    };
    let val: Value = serde_json::from_str(&body).ok()?;
    let chaps = parse_rest_v5_feed_chapters(&val, series_url.scheme(), &root_host);
    (!chaps.is_empty()).then_some(chaps)
}

#[must_use]
pub fn parse_rest_v5_feed_chapters(
    val: &Value,
    scheme: &str,
    root_host: &str,
) -> Vec<FoundChapter> {
    let Some(items) = val.get("data").and_then(Value::as_array) else {
        return Vec::new();
    };
    let mut out = Vec::with_capacity(items.len());
    let mut seen_ids: HashSet<String> = HashSet::new();
    for item in items {
        let Some(id) = item
            .get("id")
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|s| !s.is_empty())
        else {
            continue;
        };
        if !seen_ids.insert(id.to_owned()) {
            continue;
        }
        let Some(attrs) = item.get("attributes") else {
            continue;
        };
        let external = attrs
            .get("externalUrl")
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|s| !s.is_empty());
        if external.is_some() {
            continue;
        }
        let ch_str = attrs
            .get("chapter")
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|s| !s.is_empty());
        let ch_num = ch_str
            .and_then(|s| s.parse::<f64>().ok())
            .filter(|v| v.is_finite());
        let raw_title = attrs
            .get("title")
            .and_then(Value::as_str)
            .map_or("", str::trim);
        let display_name = match (ch_str, raw_title.is_empty()) {
            (Some(n), false) => format!("Ch. {n} - {raw_title}"),
            (Some(n), true) => format!("Chapter {n}"),
            (None, false) => raw_title.to_owned(),
            (None, true) => "Oneshot".to_owned(),
        };
        out.push(FoundChapter {
            url: format!("{scheme}://{root_host}/chapter/{id}"),
            display_name,
            chapter_num: ch_num,
        });
    }
    out
}

#[must_use]
pub fn should_skip_by_adaptive_cadence(
    last_new_chapter_at: Option<i64>,
    checked_at: Option<i64>,
    now: i64,
    base_interval_secs: i64,
) -> bool {
    let Some(last_checked) = checked_at else {
        return false;
    };
    let since_checked = now.saturating_sub(last_checked);
    let effective_cooldown = match last_new_chapter_at {
        Some(last_new) if now.saturating_sub(last_new) >= STALE_90_DAYS_SECS => {
            base_interval_secs.max(COOLDOWN_48H_SECS)
        }
        Some(last_new) if now.saturating_sub(last_new) >= STALE_30_DAYS_SECS => {
            base_interval_secs.max(COOLDOWN_24H_SECS)
        }
        _ => MIN_RECHECK_SECS,
    };
    since_checked < effective_cooldown
}

#[cfg(test)]
mod tests {
    use super::*;

    fn mk(num: Option<f64>, slug: &str) -> FoundChapter {
        FoundChapter {
            url: format!("https://reader.example/series/s1/{slug}"),
            display_name: slug.to_owned(),
            chapter_num: num,
        }
    }

    #[test]
    fn incremental_filter_stops_at_known_39_and_keeps_39_5_40_and_extra_desc() {
        let existing: HashSet<String> = [
            "https://reader.example/series/s1/ch-38".to_owned(),
            "https://reader.example/series/s1/ch-39".to_owned(),
        ]
        .into_iter()
        .collect();
        let discovered = vec![
            mk(None, "extra-beach"),
            mk(Some(40.0), "ch-40"),
            mk(Some(39.5), "ch-39-5"),
            mk(Some(39.0), "ch-39"),
            mk(Some(37.0), "ch-37-unseen-old"),
        ];
        let (fresh, order) = filter_incremental_new_chapters(
            &discovered,
            &existing,
            Some(39.0),
            ChapterOrderHint::Unknown,
        );
        assert_eq!(order, ChapterOrderHint::NewestFirst);
        let urls: Vec<&str> = fresh.iter().map(|c| c.url.as_str()).collect();
        assert_eq!(
            urls,
            vec![
                "https://reader.example/series/s1/extra-beach",
                "https://reader.example/series/s1/ch-39-5",
                "https://reader.example/series/s1/ch-40",
            ]
        );
    }

    #[test]
    fn incremental_filter_handles_oldest_first_and_zero_new_chapters() {
        let existing: HashSet<String> = [
            "https://reader.example/series/s1/ch-38".to_owned(),
            "https://reader.example/series/s1/ch-39".to_owned(),
        ]
        .into_iter()
        .collect();
        let asc_new = vec![
            mk(Some(37.0), "ch-37-old"),
            mk(Some(38.0), "ch-38"),
            mk(Some(39.0), "ch-39"),
            mk(Some(40.0), "ch-40"),
        ];
        let (fresh, order) = filter_incremental_new_chapters(
            &asc_new,
            &existing,
            Some(39.0),
            ChapterOrderHint::Unknown,
        );
        assert_eq!(order, ChapterOrderHint::OldestFirst);
        assert_eq!(fresh.len(), 1);
        assert_eq!(fresh[0].chapter_num, Some(40.0));

        let no_new = vec![mk(Some(39.0), "ch-39"), mk(Some(38.0), "ch-38")];
        let (empty, _) = filter_incremental_new_chapters(
            &no_new,
            &existing,
            Some(39.0),
            ChapterOrderHint::NewestFirst,
        );
        assert!(empty.is_empty());
    }

    #[test]
    fn rest_v5_feed_parser_extracts_chapters_and_skips_external() {
        let payload = serde_json::json!({
            "data": [
                {
                    "id": "11111111-2222-3333-4444-555555555555",
                    "attributes": { "chapter": "40", "title": "Finale", "externalUrl": null }
                },
                {
                    "id": "aaaaaaaa-bbbb-cccc-dddd-eeeeeeeeeeee",
                    "attributes": { "chapter": "41", "title": "External", "externalUrl": "https://other.example/41" }
                },
                {
                    "id": "22222222-3333-4444-5555-666666666666",
                    "attributes": { "chapter": "39.5", "title": "", "externalUrl": null }
                }
            ]
        });
        let chaps = parse_rest_v5_feed_chapters(&payload, "https", "reader.example");
        assert_eq!(chaps.len(), 2);
        assert_eq!(
            chaps[0].url,
            "https://reader.example/chapter/11111111-2222-3333-4444-555555555555"
        );
        assert_eq!(chaps[0].display_name, "Ch. 40 - Finale");
        assert_eq!(chaps[1].chapter_num, Some(39.5));
        assert_eq!(chaps[1].display_name, "Chapter 39.5");
    }

    #[test]
    fn adaptive_cadence_and_error_classification_enforce_policy() {
        let now = 2_000_000_000_i64;
        assert!(should_skip_by_adaptive_cadence(
            Some(now - 100 * 86_400),
            Some(now - 20 * 3_600),
            now,
            6 * 3_600
        ));
        assert!(!should_skip_by_adaptive_cadence(
            Some(now - 100 * 86_400),
            Some(now - 50 * 3_600),
            now,
            6 * 3_600
        ));
        assert!(should_skip_by_adaptive_cadence(
            Some(now - 45 * 86_400),
            Some(now - 10 * 3_600),
            now,
            6 * 3_600
        ));
        assert!(
            classify_update_error(&UrlMangaError::Challenge {
                url: "https://reader.example/s".to_owned(),
                status: Some(403),
                markers: vec!["cf".to_owned()],
            })
            .is_hard_stop()
        );
        assert!(
            classify_update_error(&UrlMangaError::Network("HTTP 429 for x".to_owned()))
                .aborts_host_bucket()
        );
        assert!(
            !classify_update_error(&UrlMangaError::Network("operation timed out".to_owned()))
                .is_hard_stop()
        );
    }

    #[tokio::test]
    async fn webview_fast_snapshot_uses_single_eval_without_duplicate_html_calls() {
        use std::sync::Arc;
        use std::sync::atomic::{AtomicUsize, Ordering};

        use async_trait::async_trait;

        use crate::url_manga::{WebViewBridge, WebViewTab, fetch_series_chapters_webview_fast};

        struct CountingTab {
            eval_str_calls: Arc<AtomicUsize>,
            html_calls: Arc<AtomicUsize>,
            closed: Arc<AtomicUsize>,
            payload: String,
        }

        #[async_trait]
        impl WebViewTab for CountingTab {
            async fn eval_async(
                &self,
                _script: &str,
                _cancel: &CancellationToken,
            ) -> Result<(), String> {
                Ok(())
            }

            async fn eval_str(
                &self,
                _script: &str,
                _cancel: &CancellationToken,
            ) -> Result<String, String> {
                self.eval_str_calls.fetch_add(1, Ordering::SeqCst);
                Ok(self.payload.clone())
            }

            async fn html(&self, _cancel: &CancellationToken) -> Result<String, String> {
                self.html_calls.fetch_add(1, Ordering::SeqCst);
                Ok(String::new())
            }

            async fn close(&self) {
                self.closed.fetch_add(1, Ordering::SeqCst);
            }
        }

        struct CountingBridge {
            eval_str_calls: Arc<AtomicUsize>,
            html_calls: Arc<AtomicUsize>,
            closed: Arc<AtomicUsize>,
            payload: String,
        }

        #[async_trait]
        impl WebViewBridge for CountingBridge {
            fn available(&self) -> bool {
                true
            }

            async fn open(
                &self,
                _url: &str,
                _user_agent: &str,
                _cancel: &CancellationToken,
            ) -> Result<Box<dyn WebViewTab>, String> {
                Ok(Box::new(CountingTab {
                    eval_str_calls: Arc::clone(&self.eval_str_calls),
                    html_calls: Arc::clone(&self.html_calls),
                    closed: Arc::clone(&self.closed),
                    payload: self.payload.clone(),
                }))
            }
        }

        let eval_str_calls = Arc::new(AtomicUsize::new(0));
        let html_calls = Arc::new(AtomicUsize::new(0));
        let closed = Arc::new(AtomicUsize::new(0));
        let payload = serde_json::json!({
            "href": "https://reader.example/works/42#top",
            "dom": "<html><body><a href=\"/works/42/chapter-10\">Chapter 10</a></body></html>",
            "cap": "[]"
        })
        .to_string();
        let bridge = CountingBridge {
            eval_str_calls: Arc::clone(&eval_str_calls),
            html_calls: Arc::clone(&html_calls),
            closed: Arc::clone(&closed),
            payload,
        };
        let cancel = CancellationToken::new();
        let preview = fetch_series_chapters_webview_fast(
            "https://reader.example/works/42",
            &bridge,
            &cancel,
            "Mozilla/5.0",
        )
        .await
        .expect("single-eval webview snapshot should succeed")
        .expect("preview should be present");

        assert_eq!(eval_str_calls.load(Ordering::SeqCst), 1);
        assert_eq!(html_calls.load(Ordering::SeqCst), 0);
        assert_eq!(closed.load(Ordering::SeqCst), 1);
        assert_eq!(
            preview.final_url.as_deref(),
            Some("https://reader.example/works/42")
        );
        assert!(preview.dom.contains("Chapter 10"));
    }
}
