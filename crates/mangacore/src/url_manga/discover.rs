use std::cmp::Reverse;
use std::collections::HashSet;
use std::fmt::Write as _;
use std::time::{Duration, Instant};

use reqwest::Client;
use scraper::Html;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use unicode_normalization::UnicodeNormalization;
use url::Url;

use crate::http::CancellationToken;
use crate::url_manga::meta::{
    extract_chapter_list, extract_chapter_number_str, extract_cover_candidates,
    extract_series_title, is_listing_url,
};
use crate::url_manga::rating_sources::{ExpandedMangaQuery, expand_manga_titles};
use crate::url_manga::{
    MIN_PAGE_COUNT, UrlMangaError, extract_layer_html, extract_layer_raw, is_protected_canvas_html,
    strip_tracking_query, validate_url,
};

pub const MIN_TITLE_MATCH_SCORE: f32 = 0.42;
pub const MAX_DISCOVER_PROBE_CANDIDATES: usize = 16;
pub const MAX_CHAPTER_CANVAS_PROBES: usize = 6;
pub const DISCOVER_SERIES_TIMEOUT_MS: u64 = 4_500;
pub const DISCOVER_CHAPTER_TIMEOUT_MS: u64 = 2_500;
pub const DISCOVER_MAX_CHAPTER_BYTES: usize = 512 * 1024;
pub const DISCOVER_CACHE_TTL_SECS: i64 = 6 * 3600;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
#[non_exhaustive]
pub enum CanvasStatus {
    NonCanvas,
    Unknown,
    CanvasLikely,
    CanvasConfirmed,
}

impl CanvasStatus {
    pub const fn rank(self) -> u8 {
        match self {
            Self::NonCanvas => 3,
            Self::Unknown => 2,
            Self::CanvasLikely => 1,
            Self::CanvasConfirmed => 0,
        }
    }

    pub const fn as_storage_str(self) -> &'static str {
        match self {
            Self::NonCanvas => "non_canvas",
            Self::Unknown => "unknown",
            Self::CanvasLikely => "canvas_likely",
            Self::CanvasConfirmed => "canvas_confirmed",
        }
    }

    pub fn from_storage_str(raw: &str) -> Self {
        match raw.trim() {
            "non_canvas" => Self::NonCanvas,
            "canvas_likely" => Self::CanvasLikely,
            "canvas_confirmed" => Self::CanvasConfirmed,
            _ => Self::Unknown,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
#[non_exhaustive]
pub enum ProbeState {
    Queued,
    Verified,
    Failed,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub enum ProbePolicy {
    PublicOnly,
    AllowLocalTest,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DiscoverCandidateInput {
    pub url: String,
    pub title: String,
    pub source_name: String,
    pub cover_url: Option<String>,
    pub latest_chapter_label: Option<String>,
    pub host_canvas_hint: CanvasStatus,
    pub already_in_library: bool,
    pub library_manga_id: Option<i64>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct UrlSuggestionItem {
    pub url: String,
    pub canonical_url: String,
    pub title: String,
    pub host: String,
    pub source_name: String,
    pub cover_url: Option<String>,
    pub chapter_count: u32,
    pub effective_chapters: u32,
    pub chapter_count_estimated: bool,
    pub latest_chapter_label: Option<String>,
    pub canvas_status: CanvasStatus,
    pub title_score: f32,
    pub probe_state: ProbeState,
    pub probe_latency_ms: u32,
    pub already_in_library: bool,
    pub library_manga_id: Option<i64>,
}

#[expect(
    clippy::as_conversions,
    clippy::cast_precision_loss,
    reason = "small bounded text token counts converted to f32 score"
)]
fn usize_to_f32(v: usize) -> f32 {
    v as f32
}

#[expect(
    clippy::as_conversions,
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    reason = "normalized score in 0..=1 clamped before integer bucket cast"
)]
fn score_to_bucket(score: f32) -> u16 {
    (score.clamp(0.0, 1.0) * 100.0).round() as u16
}

#[expect(
    clippy::as_conversions,
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    reason = "chapter numbers are validated positive and <= 50_000 before floor cast"
)]
fn chapter_num_to_u32(val: f64) -> Option<u32> {
    if !val.is_finite() || val <= 0.0 || val > 50_000.0 {
        return None;
    }
    Some(val.floor() as u32)
}

pub fn is_valid_discovery_query(raw: &str) -> bool {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return false;
    }
    let has_cjk = trimmed.chars().any(is_cjk_or_kana_or_hangul);
    if has_cjk {
        true
    } else {
        trimmed.chars().count() >= 2
    }
}

fn is_cjk_or_kana_or_hangul(c: char) -> bool {
    matches!(
        c,
        '\u{3040}'..='\u{30FF}'
            | '\u{3400}'..='\u{4DBF}'
            | '\u{4E00}'..='\u{9FFF}'
            | '\u{AC00}'..='\u{D7AF}'
            | '\u{F900}'..='\u{FAFF}'
    )
}

fn is_combining_mark(c: char) -> bool {
    matches!(
        c,
        '\u{0300}'..='\u{036F}' | '\u{1AB0}'..='\u{1AFF}' | '\u{1DC0}'..='\u{1DFF}' | '\u{FE20}'..='\u{FE2F}'
    )
}

pub fn normalize_title_query(raw: &str) -> String {
    let mut out = String::with_capacity(raw.len());
    let mut prev_space = true;
    for ch in raw.nfkc() {
        let mapped = match ch {
            'đ' | 'Đ' => 'd',
            other => other,
        };
        if mapped.is_ascii() {
            let low = mapped.to_ascii_lowercase();
            if low.is_ascii_alphanumeric() {
                out.push(low);
                prev_space = false;
            } else if !prev_space {
                out.push(' ');
                prev_space = true;
            }
            continue;
        }
        if is_cjk_or_kana_or_hangul(mapped) {
            out.push(mapped);
            prev_space = false;
            continue;
        }
        for dec in mapped.to_string().nfd() {
            if is_combining_mark(dec) {
                continue;
            }
            for low in dec.to_lowercase() {
                if low.is_alphanumeric() {
                    out.push(low);
                    prev_space = false;
                } else if !prev_space {
                    out.push(' ');
                    prev_space = true;
                }
            }
        }
    }
    out.trim().to_owned()
}

fn title_tokens(norm: &str) -> Vec<String> {
    norm.split_whitespace()
        .filter(|t| !t.is_empty())
        .map(str::to_owned)
        .collect()
}

fn char_bigrams(s: &str) -> HashSet<(char, char)> {
    let compact: Vec<char> = s.chars().filter(|c| !c.is_whitespace()).collect();
    if compact.len() < 2 {
        return HashSet::new();
    }
    compact.windows(2).map(|w| (w[0], w[1])).collect()
}

fn score_single_pair(query_norm: &str, candidate_norm: &str) -> f32 {
    if query_norm.is_empty() || candidate_norm.is_empty() {
        return 0.0;
    }
    if query_norm == candidate_norm {
        return 1.0;
    }
    let substr_score = if candidate_norm.starts_with(query_norm) {
        1.0
    } else if candidate_norm.contains(query_norm) || query_norm.contains(candidate_norm) {
        0.85
    } else {
        0.0
    };

    let q_tokens = title_tokens(query_norm);
    let c_tokens = title_tokens(candidate_norm);
    let token_score = if q_tokens.is_empty() || c_tokens.is_empty() {
        0.0
    } else {
        let matched = q_tokens
            .iter()
            .filter(|qt| {
                c_tokens.iter().any(|ct| {
                    ct == *qt || ct.starts_with(qt.as_str()) || qt.starts_with(ct.as_str())
                })
            })
            .count();
        usize_to_f32(matched) / usize_to_f32(q_tokens.len())
    };

    let q_bg = char_bigrams(query_norm);
    let c_bg = char_bigrams(candidate_norm);
    let dice_score = if q_bg.is_empty() || c_bg.is_empty() {
        if candidate_norm.contains(query_norm) {
            1.0
        } else {
            0.0
        }
    } else {
        let inter = q_bg.intersection(&c_bg).count();
        (2.0 * usize_to_f32(inter)) / usize_to_f32(q_bg.len() + c_bg.len())
    };

    (0.45 * substr_score + 0.40 * token_score + 0.15 * dice_score).clamp(0.0, 1.0)
}

pub fn score_title_match(raw_query: &str, alt_titles: &[String], candidate_title: &str) -> f32 {
    let cand_norm = normalize_title_query(candidate_title);
    if cand_norm.is_empty() {
        return 0.0;
    }
    let mut best = score_single_pair(&normalize_title_query(raw_query), &cand_norm);
    for alt in alt_titles {
        let s = score_single_pair(&normalize_title_query(alt), &cand_norm);
        if s > best {
            best = s;
        }
    }
    best
}

pub fn should_fire_canonical_wave(raw_query: &str, canonical_title: &str) -> bool {
    let a: HashSet<String> = title_tokens(&normalize_title_query(raw_query))
        .into_iter()
        .collect();
    let b: HashSet<String> = title_tokens(&normalize_title_query(canonical_title))
        .into_iter()
        .collect();
    if a.is_empty() || b.is_empty() {
        return false;
    }
    let inter = a.intersection(&b).count();
    let union = a.union(&b).count();
    if union == 0 {
        return false;
    }
    (usize_to_f32(inter) / usize_to_f32(union)) < 0.70
}

pub async fn expand_query_titles(
    client: &Client,
    raw_query: &str,
    cancel: &CancellationToken,
) -> ExpandedMangaQuery {
    expand_manga_titles(client, raw_query, cancel).await
}

pub fn canonicalize_discovery_url(raw_url: &str, policy: ProbePolicy) -> Option<Url> {
    let mut parsed = Url::parse(raw_url.trim()).ok()?;
    parsed.set_fragment(None);
    strip_tracking_query(&mut parsed);
    let allow_local = matches!(policy, ProbePolicy::AllowLocalTest);
    validate_url(&parsed, allow_local).ok()?;
    let trimmed_path = parsed.path().trim_end_matches('/').to_owned();
    if trimmed_path.is_empty() {
        parsed.set_path("/");
    } else {
        parsed.set_path(&trimmed_path);
    }
    Some(parsed)
}

pub fn discovery_url_sha256(canonical_url: &str) -> String {
    let digest = Sha256::digest(canonical_url.as_bytes());
    let mut hex = String::with_capacity(64);
    for b in digest {
        let _ = write!(hex, "{b:02x}");
    }
    hex
}

pub fn classify_chapter_html_canvas(html: &str, chapter_url: &Url) -> CanvasStatus {
    if is_protected_canvas_html(html) {
        return CanvasStatus::CanvasConfirmed;
    }
    let low = html.to_ascii_lowercase();
    let has_canvas_signal =
        low.contains("<canvas") || low.contains("getcontext(") || low.contains("drawimage(");
    let html_imgs = extract_layer_html(html, chapter_url);
    let raw_imgs = if html_imgs.len() >= MIN_PAGE_COUNT {
        Vec::new()
    } else {
        extract_layer_raw(html, chapter_url)
    };
    let total_static_imgs = html_imgs.len().max(raw_imgs.len());
    if has_canvas_signal && total_static_imgs < MIN_PAGE_COUNT {
        return CanvasStatus::CanvasLikely;
    }
    if total_static_imgs >= MIN_PAGE_COUNT && !has_canvas_signal {
        return CanvasStatus::NonCanvas;
    }
    if has_canvas_signal {
        return CanvasStatus::CanvasLikely;
    }
    CanvasStatus::Unknown
}

async fn fetch_bounded_html(
    client: &Client,
    url: &Url,
    referer: &Url,
    timeout_ms: u64,
    max_bytes: usize,
    cancel: &CancellationToken,
) -> Result<(String, Url), UrlMangaError> {
    if cancel.is_cancelled() {
        return Err(UrlMangaError::Cancelled);
    }
    let mut req = client
        .get(url.as_str())
        .header(reqwest::header::REFERER, referer.as_str())
        .timeout(Duration::from_millis(timeout_ms));
    if let Some(ua) = crate::auth_session::current_task_auth_user_agent(url) {
        req = req.header(reqwest::header::USER_AGENT, ua);
    }
    if let Some(token) = crate::auth_session::current_task_bearer_token(url) {
        req = req.header(reqwest::header::AUTHORIZATION, format!("Bearer {token}"));
    }
    let send_fut = req.send();
    let resp = tokio::select! {
        biased;
        () = cancel.cancelled() => return Err(UrlMangaError::Cancelled),
        r = send_fut => r.map_err(|e| UrlMangaError::Network(e.to_string()))?,
    };
    let status = resp.status();
    let final_url = resp.url().clone();
    if status.as_u16() == 401 {
        return Err(UrlMangaError::LoginRequired(final_url.to_string()));
    }
    if status.as_u16() == 402 {
        return Err(UrlMangaError::PaidContent(final_url.to_string()));
    }
    if !status.is_success() {
        return Err(UrlMangaError::Network(format!("http {}", status.as_u16())));
    }
    let mut body = Vec::new();
    let mut stream = resp;
    loop {
        if cancel.is_cancelled() {
            return Err(UrlMangaError::Cancelled);
        }
        match stream.chunk().await {
            Ok(Some(chunk)) => {
                let remaining = max_bytes.saturating_sub(body.len());
                if remaining == 0 {
                    break;
                }
                let take = chunk.len().min(remaining);
                body.extend_from_slice(&chunk[..take]);
                if body.len() >= max_bytes {
                    break;
                }
            }
            Ok(None) => break,
            Err(e) => return Err(UrlMangaError::Network(e.to_string())),
        }
    }
    let html = String::from_utf8_lossy(&body).into_owned();
    if let Some(gate) =
        super::check_access_block_for_request(Some(status.as_u16()), None, url, &final_url, &html)
    {
        return Err(gate);
    }
    Ok((html, final_url))
}

async fn resolve_chapter_canvas_status(
    client: &Client,
    hint: CanvasStatus,
    sample_chapter_url: Option<&str>,
    referer: &Url,
    policy: ProbePolicy,
    probe_chapter_canvas: bool,
    cancel: &CancellationToken,
) -> Option<CanvasStatus> {
    if hint != CanvasStatus::Unknown || !probe_chapter_canvas {
        return Some(hint);
    }
    let sample = sample_chapter_url?;
    let Some(chap_url) = canonicalize_discovery_url(sample, policy) else {
        return Some(hint);
    };
    match fetch_bounded_html(
        client,
        &chap_url,
        referer,
        DISCOVER_CHAPTER_TIMEOUT_MS,
        DISCOVER_MAX_CHAPTER_BYTES,
        cancel,
    )
    .await
    {
        Ok((chap_html, final_chap_url)) => {
            Some(classify_chapter_html_canvas(&chap_html, &final_chap_url))
        }
        Err(UrlMangaError::LoginRequired(_) | UrlMangaError::PaidContent(_)) => None,
        Err(_) => Some(CanvasStatus::Unknown),
    }
}

fn build_unverified_suggestion(
    input: &DiscoverCandidateInput,
    canonical: &Url,
    raw_query: &str,
    alt_titles: &[String],
    latency_ms: u32,
) -> Option<UrlSuggestionItem> {
    let title = input.title.trim();
    if title.is_empty() {
        return None;
    }
    let title_score = score_title_match(raw_query, alt_titles, title);
    if title_score < MIN_TITLE_MATCH_SCORE {
        return None;
    }
    let hint_num = input
        .latest_chapter_label
        .as_deref()
        .and_then(extract_chapter_number_str)
        .and_then(chapter_num_to_u32)
        .unwrap_or(0);
    let host = canonical.host_str().unwrap_or("web").to_owned();
    Some(UrlSuggestionItem {
        url: canonical.to_string(),
        canonical_url: canonical.to_string(),
        title: title.to_owned(),
        host,
        source_name: input.source_name.clone(),
        cover_url: input.cover_url.clone(),
        chapter_count: 0,
        effective_chapters: hint_num,
        chapter_count_estimated: true,
        latest_chapter_label: input.latest_chapter_label.clone(),
        canvas_status: input.host_canvas_hint,
        title_score,
        probe_state: ProbeState::Failed,
        probe_latency_ms: latency_ms,
        already_in_library: input.already_in_library,
        library_manga_id: input.library_manga_id,
    })
}

#[expect(
    clippy::too_many_lines,
    reason = "probes series page HTML, falls back to unverified hint on SPA/Cloudflare, and resolves chapter canvas status"
)]
pub async fn probe_series_candidate(
    client: &Client,
    input: &DiscoverCandidateInput,
    raw_query: &str,
    alt_titles: &[String],
    policy: ProbePolicy,
    probe_chapter_canvas: bool,
    cancel: &CancellationToken,
) -> Option<UrlSuggestionItem> {
    let started = Instant::now();
    let canonical = canonicalize_discovery_url(&input.url, policy)?;
    if is_listing_url(&canonical) {
        return None;
    }
    let fetched = fetch_bounded_html(
        client,
        &canonical,
        &canonical,
        DISCOVER_SERIES_TIMEOUT_MS,
        1024 * 1024,
        cancel,
    )
    .await;
    let (series_html, final_series_url) = match fetched {
        Ok(pair) => pair,
        Err(
            UrlMangaError::LoginRequired(_)
            | UrlMangaError::PaidContent(_)
            | UrlMangaError::Cancelled,
        ) => return None,
        Err(_) => {
            let latency = u32::try_from(started.elapsed().as_millis()).unwrap_or(u32::MAX);
            return build_unverified_suggestion(input, &canonical, raw_query, alt_titles, latency);
        }
    };
    let final_canonical = canonicalize_discovery_url(final_series_url.as_str(), policy)?;
    if is_listing_url(&final_canonical) {
        return None;
    }

    let (resolved_title, chapters, cover_candidate) = {
        let doc = Html::parse_document(&series_html);
        let title_from_html = extract_series_title(&doc, &final_canonical);
        let best_title = if input.title.trim().is_empty() {
            title_from_html
        } else {
            input.title.trim().to_owned()
        };
        let found = extract_chapter_list(&doc, &final_canonical);
        let cover = input.cover_url.clone().or_else(|| {
            extract_cover_candidates(&doc, &final_canonical)
                .into_iter()
                .next()
        });
        (best_title, found, cover)
    };

    let title_score = score_title_match(raw_query, alt_titles, &resolved_title);
    if title_score < MIN_TITLE_MATCH_SCORE {
        return None;
    }

    let verified_count = u32::try_from(chapters.len()).unwrap_or(u32::MAX);
    let max_from_list = chapters
        .iter()
        .filter_map(|c| c.chapter_num.and_then(chapter_num_to_u32))
        .max()
        .unwrap_or(0);
    let hint_num = input
        .latest_chapter_label
        .as_deref()
        .and_then(extract_chapter_number_str)
        .and_then(chapter_num_to_u32)
        .unwrap_or(0);
    let highest_num = max_from_list.max(hint_num);
    if verified_count == 0 && highest_num == 0 {
        let latency = u32::try_from(started.elapsed().as_millis()).unwrap_or(u32::MAX);
        return build_unverified_suggestion(
            input,
            &final_canonical,
            raw_query,
            alt_titles,
            latency,
        );
    }

    let (effective_chapters, chapter_count_estimated) = if verified_count >= highest_num {
        (verified_count, false)
    } else {
        (highest_num, true)
    };
    let sample_chap = chapters
        .last()
        .or_else(|| chapters.first())
        .map(|c| c.url.as_str());
    let canvas_status = resolve_chapter_canvas_status(
        client,
        input.host_canvas_hint,
        sample_chap,
        &final_canonical,
        policy,
        probe_chapter_canvas,
        cancel,
    )
    .await?;

    let latest_label = chapters
        .last()
        .map(|c| c.display_name.clone())
        .or_else(|| input.latest_chapter_label.clone());
    let host = final_canonical.host_str().unwrap_or("web").to_owned();
    let latency = u32::try_from(started.elapsed().as_millis()).unwrap_or(u32::MAX);

    Some(UrlSuggestionItem {
        url: final_canonical.to_string(),
        canonical_url: final_canonical.to_string(),
        title: resolved_title,
        host,
        source_name: input.source_name.clone(),
        cover_url: cover_candidate,
        chapter_count: verified_count,
        effective_chapters,
        chapter_count_estimated,
        latest_chapter_label: latest_label,
        canvas_status,
        title_score,
        probe_state: ProbeState::Verified,
        probe_latency_ms: latency,
        already_in_library: input.already_in_library,
        library_manga_id: input.library_manga_id,
    })
}

pub fn sort_url_suggestions(items: &mut [UrlSuggestionItem]) {
    items.sort_by(|a, b| {
        let key_a = (
            a.effective_chapters,
            a.canvas_status.rank(),
            u8::from(!a.chapter_count_estimated),
            score_to_bucket(a.title_score),
            Reverse(a.probe_latency_ms),
            Reverse(a.canonical_url.as_str()),
        );
        let key_b = (
            b.effective_chapters,
            b.canvas_status.rank(),
            u8::from(!b.chapter_count_estimated),
            score_to_bucket(b.title_score),
            Reverse(b.probe_latency_ms),
            Reverse(b.canonical_url.as_str()),
        );
        key_b.cmp(&key_a)
    });
}

pub fn filter_url_suggestions(
    mut items: Vec<UrlSuggestionItem>,
    non_canvas_only: bool,
) -> Vec<UrlSuggestionItem> {
    if non_canvas_only {
        items.retain(|it| it.canvas_status == CanvasStatus::NonCanvas);
    }
    sort_url_suggestions(&mut items);
    items
}
