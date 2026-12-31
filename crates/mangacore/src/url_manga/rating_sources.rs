#![expect(
    clippy::unwrap_used,
    clippy::many_single_char_names,
    reason = "url_manga port preserving main.rs structure"
)]

use std::collections::{HashSet, VecDeque};
use std::sync::OnceLock;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use percent_encoding::{NON_ALPHANUMERIC, utf8_percent_encode};
use regex::Regex;
use reqwest::Client;
use reqwest::header::{ACCEPT, CONTENT_TYPE, HeaderMap, RETRY_AFTER};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use tokio::sync::Mutex;

use crate::http::CancellationToken;
use crate::url_manga::clean_whitespace;
use crate::url_manga::meta::SeriesInfo;

pub const ANILIST_GRAPHQL_ENDPOINT: &str = "https://graphql.anilist.co";
const ANILIST_MAX_REQUESTS_PER_WINDOW: usize = 30;
const ANILIST_RATE_WINDOW: Duration = Duration::from_secs(60);
const ANILIST_DEFAULT_RETRY_AFTER: Duration = Duration::from_secs(60);
const ANILIST_MAX_RETRY_AFTER_SECS: u64 = 300;
const ANILIST_COVER_QUERY: &str = "query($s:String){Page(perPage:10){media(search:$s,type:MANGA,format_in:[MANGA,ONE_SHOT]){id title{romaji english native} synonyms coverImage{extraLarge}}}}";

#[derive(Debug, Default)]
struct AniListLimiterState {
    timestamps: VecDeque<Instant>,
    blocked_until: Option<Instant>,
}

#[derive(Debug)]
pub struct AniListRateLimiter {
    max_requests: usize,
    window: Duration,
    state: Mutex<AniListLimiterState>,
}

impl AniListRateLimiter {
    pub fn new(max_requests: usize, window: Duration) -> Self {
        Self {
            max_requests: max_requests.max(1),
            window,
            state: Mutex::new(AniListLimiterState::default()),
        }
    }

    pub async fn acquire(&self, cancel: &CancellationToken) -> Result<(), AniListError> {
        loop {
            if cancel.is_cancelled() {
                return Err(AniListError::Cancelled);
            }
            let wait = {
                let mut guard = self.state.lock().await;
                let now = Instant::now();
                if let Some(until) = guard.blocked_until {
                    if until > now {
                        Some(until.saturating_duration_since(now))
                    } else {
                        guard.blocked_until = None;
                        None
                    }
                } else {
                    None
                }
                .or_else(|| {
                    while let Some(&front) = guard.timestamps.front() {
                        if now.saturating_duration_since(front) >= self.window {
                            guard.timestamps.pop_front();
                        } else {
                            break;
                        }
                    }
                    if guard.timestamps.len() < self.max_requests {
                        guard.timestamps.push_back(now);
                        None
                    } else {
                        guard.timestamps.front().map(|&oldest| {
                            self.window
                                .saturating_sub(now.saturating_duration_since(oldest))
                                .max(Duration::from_millis(10))
                        })
                    }
                })
            };
            let Some(delay) = wait else {
                return Ok(());
            };
            tokio::select! {
                biased;
                () = cancel.cancelled() => return Err(AniListError::Cancelled),
                () = tokio::time::sleep(delay) => {}
            }
        }
    }

    pub async fn record_retry_after(&self, delay: Duration) {
        if delay.is_zero() {
            return;
        }
        let until = Instant::now() + delay;
        let mut guard = self.state.lock().await;
        if guard.blocked_until.is_none_or(|cur| cur < until) {
            guard.blocked_until = Some(until);
        }
    }
}

pub fn shared_anilist_limiter() -> &'static AniListRateLimiter {
    static LIMITER: OnceLock<AniListRateLimiter> = OnceLock::new();
    LIMITER.get_or_init(|| {
        AniListRateLimiter::new(ANILIST_MAX_REQUESTS_PER_WINDOW, ANILIST_RATE_WINDOW)
    })
}

#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub enum AniListError {
    Cancelled,
    Network(String),
    HttpStatus(u16),
    Parse(String),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub enum AniListRetryPolicy {
    NoRetry,
    WaitAndRetryOnce,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AniListCoverCandidate {
    pub id: i64,
    pub titles: Vec<String>,
    pub cover_extra_large: Option<String>,
}

fn parse_retry_after_header(headers: &HeaderMap, fallback: Duration) -> Duration {
    if let Some(raw) = headers.get(RETRY_AFTER).and_then(|v| v.to_str().ok())
        && let Ok(secs) = raw.trim().parse::<u64>()
    {
        return Duration::from_secs(secs.min(ANILIST_MAX_RETRY_AFTER_SECS));
    }
    if let Some(raw) = headers
        .get("x-ratelimit-reset")
        .and_then(|v| v.to_str().ok())
        && let Ok(reset_ts) = raw.trim().parse::<u64>()
    {
        let now_ts = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_or(0, |d| d.as_secs());
        if reset_ts > now_ts {
            return Duration::from_secs(
                reset_ts
                    .saturating_sub(now_ts)
                    .min(ANILIST_MAX_RETRY_AFTER_SECS),
            );
        }
    }
    fallback
}

pub async fn post_anilist_graphql_with_limiter(
    client: &Client,
    endpoint: &str,
    body: &Value,
    timeout: Duration,
    retry_policy: AniListRetryPolicy,
    limiter: &AniListRateLimiter,
    cancel: &CancellationToken,
) -> Result<Value, AniListError> {
    let payload = body.to_string();
    let max_attempts = match retry_policy {
        AniListRetryPolicy::NoRetry => 1_u8,
        AniListRetryPolicy::WaitAndRetryOnce => 2_u8,
    };
    for attempt in 0..max_attempts {
        limiter.acquire(cancel).await?;
        let send_fut = client
            .post(endpoint)
            .header(CONTENT_TYPE, "application/json")
            .header(ACCEPT, "application/json")
            .body(payload.clone())
            .timeout(timeout)
            .send();
        let resp = tokio::select! {
            biased;
            () = cancel.cancelled() => return Err(AniListError::Cancelled),
            res = send_fut => res.map_err(|e| AniListError::Network(e.to_string()))?,
        };
        let status = resp.status();
        if status.as_u16() == 429 {
            let wait = parse_retry_after_header(resp.headers(), ANILIST_DEFAULT_RETRY_AFTER);
            limiter.record_retry_after(wait).await;
            if attempt + 1 < max_attempts {
                if !wait.is_zero() {
                    tokio::select! {
                        biased;
                        () = cancel.cancelled() => return Err(AniListError::Cancelled),
                        () = tokio::time::sleep(wait) => {}
                    }
                }
                continue;
            }
            return Err(AniListError::HttpStatus(429));
        }
        if !status.is_success() {
            return Err(AniListError::HttpStatus(status.as_u16()));
        }
        let text = tokio::select! {
            biased;
            () = cancel.cancelled() => return Err(AniListError::Cancelled),
            res = resp.text() => res.map_err(|e| AniListError::Network(e.to_string()))?,
        };
        return serde_json::from_str::<Value>(&text)
            .map_err(|e| AniListError::Parse(e.to_string()));
    }
    Err(AniListError::HttpStatus(429))
}

pub async fn post_anilist_graphql(
    client: &Client,
    body: &Value,
    timeout: Duration,
    retry_policy: AniListRetryPolicy,
    cancel: &CancellationToken,
) -> Result<Value, AniListError> {
    post_anilist_graphql_with_limiter(
        client,
        ANILIST_GRAPHQL_ENDPOINT,
        body,
        timeout,
        retry_policy,
        shared_anilist_limiter(),
        cancel,
    )
    .await
}

pub async fn search_anilist_manga_covers(
    client: &Client,
    endpoint: &str,
    query: &str,
    limiter: &AniListRateLimiter,
    cancel: &CancellationToken,
) -> Result<Vec<AniListCoverCandidate>, AniListError> {
    let trimmed = query.trim();
    if trimmed.is_empty() {
        return Ok(Vec::new());
    }
    let body = json!({
        "query": ANILIST_COVER_QUERY,
        "variables": { "s": trimmed }
    });
    let val = post_anilist_graphql_with_limiter(
        client,
        endpoint,
        &body,
        Duration::from_secs(12),
        AniListRetryPolicy::WaitAndRetryOnce,
        limiter,
        cancel,
    )
    .await?;
    let Some(items) = val.pointer("/data/Page/media").and_then(Value::as_array) else {
        return Ok(Vec::new());
    };
    let mut out = Vec::with_capacity(items.len());
    for item in items {
        let Some(id) = item.get("id").and_then(Value::as_i64) else {
            continue;
        };
        let mut titles = Vec::new();
        if let Some(title_obj) = item.get("title") {
            collect_text_leaves(title_obj, &mut titles);
        }
        if let Some(syns) = item.get("synonyms") {
            collect_text_leaves(syns, &mut titles);
        }
        let cover_extra_large = item
            .pointer("/coverImage/extraLarge")
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(str::to_owned);
        out.push(AniListCoverCandidate {
            id,
            titles,
            cover_extra_large,
        });
    }
    Ok(out)
}

pub async fn search_anilist_manga_covers_default(
    client: &Client,
    query: &str,
    cancel: &CancellationToken,
) -> Result<Vec<AniListCoverCandidate>, AniListError> {
    search_anilist_manga_covers(
        client,
        ANILIST_GRAPHQL_ENDPOINT,
        query,
        shared_anilist_limiter(),
        cancel,
    )
    .await
}

struct RatingProviderSpec {
    display_name: &'static str,
    items_ptr: &'static str,
    title_ptrs: &'static [&'static str],
    rating_score: &'static str,
    max: f64,
    genre_tags: &'static [(&'static str, &'static str)],
    synopsis: &'static str,
    url: &'static str,
    url_prefix: &'static str,
    request_builder: fn(&str) -> (String, Option<Value>),
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct RatingResult {
    pub rating_score: Option<f64>,
    pub genre_tags: Vec<String>,
    pub synopsis: String,
    pub url: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ExternalRating {
    pub source: String,
    pub score: Option<f64>,
    pub url: Option<String>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ExpandedMangaQuery {
    pub raw_query: String,
    pub canonical_title: Option<String>,
    pub alt_titles: Vec<String>,
    pub cover_hint: Option<String>,
}

fn push_unique_title(dst: &mut Vec<String>, candidate: &str) {
    let cleaned = candidate.trim();
    if cleaned.chars().count() < 2 {
        return;
    }
    let lowered = cleaned.to_lowercase();
    if !dst
        .iter()
        .any(|existing| existing.to_lowercase() == lowered)
    {
        dst.push(cleaned.to_owned());
    }
}

async fn query_title_expansion_provider(
    c: &Client,
    spec: &'static RatingProviderSpec,
    query: &str,
    cancel: &CancellationToken,
) -> Option<(Option<String>, Vec<String>)> {
    if cancel.is_cancelled() {
        return None;
    }
    let (u, b) = (spec.request_builder)(query);
    let val = if spec.display_name == "AniList" {
        let body = b?;
        post_anilist_graphql(
            c,
            &body,
            Duration::from_millis(1600),
            AniListRetryPolicy::NoRetry,
            cancel,
        )
        .await
        .ok()?
    } else {
        let r = match b {
            Some(body) => c
                .post(&u)
                .header(CONTENT_TYPE, "application/json")
                .body(body.to_string()),
            None => c.get(&u),
        };
        let text = r
            .header(ACCEPT, "application/vnd.api+json, application/json")
            .timeout(Duration::from_millis(1600))
            .send()
            .await
            .ok()?
            .error_for_status()
            .ok()?
            .text()
            .await
            .ok()?;
        serde_json::from_str::<Value>(&text).ok()?
    };
    let first = val.pointer(spec.items_ptr)?.as_array()?.first()?;
    let mut titles = Vec::new();
    for ptr in spec.title_ptrs {
        if let Some(node) = first.pointer(ptr) {
            collect_text_leaves(node, &mut titles);
        }
    }
    let mut deduped = Vec::new();
    for title in titles {
        push_unique_title(&mut deduped, &title);
    }
    let canonical = deduped.first().cloned();
    Some((canonical, deduped))
}

pub async fn expand_manga_titles(
    c: &Client,
    raw_query: &str,
    cancel: &CancellationToken,
) -> ExpandedMangaQuery {
    let trimmed = raw_query.trim();
    let mut out = ExpandedMangaQuery {
        raw_query: trimmed.to_owned(),
        canonical_title: None,
        alt_titles: Vec::new(),
        cover_hint: None,
    };
    if trimmed.chars().count() < 2 || cancel.is_cancelled() {
        return out;
    }
    let query_arc = std::sync::Arc::new(trimmed.to_owned());
    let mut set = tokio::task::JoinSet::new();
    for idx in [1_usize, 0_usize] {
        if let Some(spec) = RATING_PROVIDERS.get(idx) {
            let client = c.clone();
            let q = std::sync::Arc::clone(&query_arc);
            let tok = cancel.clone();
            set.spawn(async move { query_title_expansion_provider(&client, spec, &q, &tok).await });
        }
    }
    let deadline = tokio::time::sleep(Duration::from_millis(1800));
    tokio::pin!(deadline);
    loop {
        tokio::select! {
            biased;
            () = cancel.cancelled() => {
                set.abort_all();
                break;
            }
            () = &mut deadline => {
                set.abort_all();
                break;
            }
            res = set.join_next() => match res {
                Some(Ok(Some((canonical, titles)))) => {
                    if out.canonical_title.is_none() {
                        out.canonical_title = canonical;
                    }
                    for t in titles {
                        push_unique_title(&mut out.alt_titles, &t);
                    }
                }
                Some(_) => {}
                None => break,
            }
        }
    }
    out.alt_titles.truncate(12);
    out
}

fn percent_encode_query(q: &str) -> String {
    utf8_percent_encode(q, NON_ALPHANUMERIC).to_string()
}

const RATING_PROVIDERS: &[RatingProviderSpec] = &[
    RatingProviderSpec {
        display_name: "MyAnimeList",
        items_ptr: "/data",
        title_ptrs: &["/title", "/title_english", "/title_japanese", "/titles"],
        rating_score: "/score",
        max: 10.0,
        genre_tags: &[
            ("/genres", "/name"),
            ("/themes", "/name"),
            ("/demographics", "/name"),
        ],
        synopsis: "/synopsis",
        url: "/url",
        url_prefix: "",
        request_builder: |q| {
            (
                format!(
                    "https://api.jikan.moe/v4/manga?limit=5&q={}",
                    percent_encode_query(q)
                ),
                None,
            )
        },
    },
    RatingProviderSpec {
        display_name: "AniList",
        items_ptr: "/data/Page/media",
        title_ptrs: &["/title", "/synonyms"],
        rating_score: "/averageScore",
        max: 100.0,
        genre_tags: &[("/genres", ""), ("/tags", "/name")],
        synopsis: "/description",
        url: "/siteUrl",
        url_prefix: "",
        request_builder: |q| {
            (
                ANILIST_GRAPHQL_ENDPOINT.to_string(),
                Some(json!({
                    "query": "query($s:String){Page(perPage:5){media(search:$s,type:MANGA){title{romaji english native} synonyms averageScore genres tags{name} description siteUrl}}}",
                    "variables": {"s": q}
                })),
            )
        },
    },
    RatingProviderSpec {
        display_name: "Kitsu",
        items_ptr: "/data",
        title_ptrs: &[
            "/attributes/canonicalTitle",
            "/attributes/titles",
            "/attributes/abbreviatedTitles",
        ],
        rating_score: "/attributes/averageRating",
        max: 100.0,
        genre_tags: &[],
        synopsis: "/attributes/synopsis",
        url: "/attributes/slug",
        url_prefix: "https://kitsu.io/manga/",
        request_builder: |q| {
            (
                format!(
                    "https://kitsu.io/api/edge/manga?page[limit]=5&filter[text]={}",
                    percent_encode_query(q)
                ),
                None,
            )
        },
    },
    RatingProviderSpec {
        display_name: "MangaUpdates",
        items_ptr: "/results",
        title_ptrs: &["/record/title", "/hit_title"],
        rating_score: "/record/bayesian_rating",
        max: 10.0,
        genre_tags: &[("/record/genres", "/genre")],
        synopsis: "/record/description",
        url: "/record/url",
        url_prefix: "",
        request_builder: |q| {
            (
                "https://api.mangaupdates.com/v1/series/search".to_string(),
                Some(json!({"search": q, "perpage": 5})),
            )
        },
    },
];

fn tokenize_title_words(s: &str) -> HashSet<String> {
    s.to_lowercase()
        .split(|c: char| !c.is_alphanumeric())
        .filter(|t| !t.is_empty())
        .map(String::from)
        .collect()
}

#[expect(
    clippy::cast_precision_loss,
    clippy::as_conversions,
    reason = "token counts are tiny; f64 ratio mirrors main.rs"
)]
fn titles_match_fuzzy(a: &str, b: &str) -> bool {
    let (x, y) = (tokenize_title_words(a), tokenize_title_words(b));
    let n = x.intersection(&y).count();
    n > 0 && n as f64 >= 0.8 * x.len().max(y.len()) as f64
}

fn matches_candidate_titles(q: &[String], r: &[String]) -> bool {
    q.iter().any(|a| r.iter().any(|b| titles_match_fuzzy(a, b)))
}

fn collect_text_leaves(v: &Value, o: &mut Vec<String>) {
    match v {
        Value::String(s) => o.push(s.clone()),
        Value::Array(a) => a.iter().for_each(|x| collect_text_leaves(x, o)),
        Value::Object(m) => m.values().for_each(|x| collect_text_leaves(x, o)),
        _ => {}
    }
}

fn parse_rating_score(v: Option<&Value>) -> Option<f64> {
    let v = v?;
    v.as_f64().or_else(|| v.as_str()?.parse().ok())
}

pub fn strip_html_markup(s: &str) -> String {
    static R: std::sync::OnceLock<Regex> = std::sync::OnceLock::new();
    let r = R.get_or_init(|| Regex::new(r"<[^>]*>|~!|!~").unwrap());
    clean_whitespace(&r.replace_all(s, " "))
        .replace("&nbsp;", " ")
        .replace("&#039;", "'")
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
}

pub fn format_rating_score(d: Option<f64>) -> String {
    d.map_or("-/10".to_string(), |x| format!("{x:.1}/10"))
}

fn parse_provider_entry(
    s: &RatingProviderSpec,
    it: &Value,
    display_name: &[String],
) -> Option<RatingResult> {
    let mut t = Vec::new();
    s.title_ptrs
        .iter()
        .filter_map(|p| it.pointer(p))
        .for_each(|x| collect_text_leaves(x, &mut t));
    if !matches_candidate_titles(display_name, &t) {
        return None;
    }
    let mut genre_tags = Vec::new();
    for (items_ptr, f) in s.genre_tags {
        for x in it
            .pointer(items_ptr)
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
        {
            if let Some(n) = x.pointer(f).and_then(Value::as_str) {
                genre_tags.push(n.to_string());
            }
        }
    }
    let query_text = |p: &str| {
        it.pointer(p)
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_string()
    };
    let u = query_text(s.url);
    Some(RatingResult {
        rating_score: parse_rating_score(it.pointer(s.rating_score))
            .filter(|&d| d > 0.0)
            .map(|d| d * 10.0 / s.max),
        genre_tags,
        synopsis: strip_html_markup(&query_text(s.synopsis)),
        url: if u.is_empty() {
            u
        } else {
            format!("{}{}", s.url_prefix, u)
        },
    })
}

async fn query_single_provider(
    c: &Client,
    s: &'static RatingProviderSpec,
    display_name: &[String],
    cancel: &CancellationToken,
) -> Option<RatingResult> {
    for q in display_name.iter().take(2) {
        if cancel.is_cancelled() {
            return None;
        }
        let (u, b) = (s.request_builder)(q);
        let v = if s.display_name == "AniList" {
            let Some(body) = b else {
                continue;
            };
            match post_anilist_graphql(
                c,
                &body,
                Duration::from_secs(4),
                AniListRetryPolicy::NoRetry,
                cancel,
            )
            .await
            {
                Ok(val) => val,
                Err(_) => return None,
            }
        } else {
            let r = match b {
                Some(b) => c
                    .post(&u)
                    .header(CONTENT_TYPE, "application/json")
                    .body(b.to_string()),
                None => c.get(&u),
            };
            let t = r
                .header(ACCEPT, "application/vnd.api+json, application/json")
                .timeout(Duration::from_secs(4))
                .send()
                .await
                .ok()?
                .error_for_status()
                .ok()?
                .text()
                .await
                .ok()?;
            let Ok(val) = serde_json::from_str::<Value>(&t) else {
                continue;
            };
            val
        };
        if let Some(n) = v
            .pointer(s.items_ptr)
            .and_then(Value::as_array)
            .and_then(|a| {
                a.iter()
                    .find_map(|it| parse_provider_entry(s, it, display_name))
            })
        {
            return Some(n);
        }
    }
    None
}

async fn query_all_providers(
    c: &Client,
    display_name: &[String],
    cancel: &CancellationToken,
) -> Vec<Option<RatingResult>> {
    let display_name: std::sync::Arc<Vec<String>> = std::sync::Arc::new(display_name.to_vec());
    let mut set = tokio::task::JoinSet::new();
    for (i, s) in RATING_PROVIDERS.iter().enumerate() {
        let (c, display_name, cancel) = (
            c.clone(),
            std::sync::Arc::clone(&display_name),
            cancel.clone(),
        );
        set.spawn(async move {
            (
                i,
                query_single_provider(&c, s, &display_name, &cancel).await,
            )
        });
    }
    let mut provider_results: Vec<Option<RatingResult>> = vec![None; RATING_PROVIDERS.len()];
    let deadline = tokio::time::sleep(Duration::from_secs(5));
    tokio::pin!(deadline);
    loop {
        tokio::select! {
            biased;
            () = cancel.cancelled() => {
                set.abort_all();
                break;
            }
            () = &mut deadline => {
                set.abort_all();
                break;
            }
            j = set.join_next() => match j {
                Some(Ok((i, n))) => provider_results[i] = n,
                Some(Err(_)) => {}
                None => break,
            }
        }
    }
    provider_results
}

fn build_search_titles(info: &SeriesInfo) -> Vec<String> {
    let mut display_name: Vec<String> = Vec::new();
    for t in std::iter::once(&info.series_title)
        .chain(&info.display_name)
        .chain(&info.alt_titles_list)
    {
        if t.chars().count() >= 2
            && !display_name
                .iter()
                .any(|x| x.to_lowercase() == t.to_lowercase())
        {
            display_name.push(t.clone());
        }
    }
    display_name.sort_by_key(|t| !t.is_ascii());
    display_name
}

pub async fn enrich_external_ratings(
    c: &Client,
    info: &mut SeriesInfo,
    cancel: &CancellationToken,
) -> Vec<ExternalRating> {
    let display_name = build_search_titles(info);
    if display_name.is_empty() {
        return Vec::new();
    }
    let provider_results = query_all_providers(c, &display_name, cancel).await;
    if info.tags.is_empty() {
        let mut u: Vec<String> = Vec::new();
        for t in provider_results
            .iter()
            .flatten()
            .flat_map(|x| x.genre_tags.iter())
        {
            if !u.iter().any(|x| x.to_lowercase() == t.to_lowercase()) {
                u.push(t.clone());
            }
        }
        u.truncate(15);
        info.tags = u;
    }
    if info.synopsis.is_empty()
        && let Some(m) = provider_results
            .iter()
            .flatten()
            .map(|x| &x.synopsis)
            .find(|t| !t.is_empty())
    {
        info.synopsis = m.chars().take(1500).collect();
    } else {
        info.synopsis = info.synopsis.chars().take(1500).collect();
    }
    RATING_PROVIDERS
        .iter()
        .zip(&provider_results)
        .map(|(s, k)| ExternalRating {
            source: s.display_name.to_string(),
            score: k.as_ref().and_then(|x| x.rating_score),
            url: k
                .as_ref()
                .filter(|x| !x.url.is_empty())
                .map(|x| x.url.clone()),
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_provider_entry_per_source() {
        let q = vec!["Solo Leveling".to_string()];
        let ani: Value = serde_json::from_str(r#"{"title":{"romaji":"Ore dake Level Up na Ken","english":"Solo Leveling"},"synonyms":["Only I Level Up"],"averageScore":86,"genres":["Action"],"tags":[{"name":"Dungeon"}],"description":"A<br>story ~!spoiler!~","siteUrl":"https://anilist.co/manga/1"}"#).unwrap();
        let n = parse_provider_entry(&RATING_PROVIDERS[1], &ani, &q).unwrap();
        assert_eq!(format_rating_score(n.rating_score), "8.6/10");
        assert_eq!(n.genre_tags, vec!["Action", "Dungeon"]);
        assert_eq!(n.synopsis, "A story spoiler");
        let mal: Value = serde_json::from_str(r#"{"title":"Solo Leveling","titles":[{"type":"Default","title":"Solo Leveling"}],"score":null,"genres":[{"name":"Action"}],"url":"https://myanimelist.net/manga/2"}"#).unwrap();
        assert_eq!(
            format_rating_score(
                parse_provider_entry(&RATING_PROVIDERS[0], &mal, &q)
                    .unwrap()
                    .rating_score
            ),
            "-/10"
        );
        assert!(
            parse_provider_entry(
                &RATING_PROVIDERS[0],
                &mal,
                &["Solo Leveling Ragnarok".to_string()]
            )
            .is_none()
        );
        let kit: Value = serde_json::from_str(r#"{"attributes":{"canonicalTitle":"Solo Leveling","averageRating":"85.0","slug":"solo-leveling"}}"#).unwrap();
        let k = parse_provider_entry(&RATING_PROVIDERS[2], &kit, &q).unwrap();
        assert_eq!(
            (format_rating_score(k.rating_score), k.url),
            (
                "8.5/10".to_string(),
                "https://kitsu.io/manga/solo-leveling".to_string()
            )
        );
        let mu: Value = serde_json::from_str(r#"{"record":{"title":"Solo Leveling","bayesian_rating":8.4,"genres":[{"genre":"Action"}]},"hit_title":"Solo Leveling"}"#).unwrap();
        assert_eq!(
            format_rating_score(
                parse_provider_entry(&RATING_PROVIDERS[3], &mu, &q)
                    .unwrap()
                    .rating_score
            ),
            "8.4/10"
        );
    }
}
