use std::collections::BTreeMap;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use base64::Engine as _;
use reqwest::header::{ACCEPT, AUTHORIZATION, HeaderMap, HeaderName, HeaderValue, USER_AGENT, VIA};
use reqwest::{Client, Method};
use serde_json::Value;
use url::Url;

use crate::http::CancellationToken;
use crate::pipeline::api_source::ApiSourceError;
use crate::pipeline::api_source::config::{ApiAuthConfig, ValidatedApiSource};
use crate::pipeline::api_source::rate_limit::ApiRateLimiter;

pub const API_USER_AGENT: &str = concat!("RtMaga/", env!("CARGO_PKG_VERSION"));
pub const MAX_RATE_LIMIT_RETRIES: u8 = 3;
const DEFAULT_BACKOFF_MS: [u64; 3] = [300, 600, 1_200];
const MAX_RETRY_AFTER_SECS: u64 = 120;
const MAX_RATE_LIMIT_SLEEP_SECS: u64 = 4;
const REQUEST_TIMEOUT_SECS: u64 = 8;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub enum ApiRetryTiming {
    Production,
    ImmediateForTest,
}

#[derive(Debug, Clone)]
pub struct ApiHttpCall<'a> {
    pub method: Method,
    pub url: Url,
    pub endpoint: &'a str,
    pub body: Option<Value>,
    pub content_id: &'a str,
}

pub fn build_auth_headers(auth: &ApiAuthConfig) -> BTreeMap<String, String> {
    let mut headers = BTreeMap::new();
    match auth {
        ApiAuthConfig::ApiKeyHeader { header, value } => {
            if !header.trim().is_empty() && !value.trim().is_empty() {
                headers.insert(header.trim().to_owned(), value.trim().to_owned());
            }
        }
        ApiAuthConfig::Basic { username, password } => {
            if !username.trim().is_empty() {
                let raw = format!("{username}:{password}");
                let enc = base64::engine::general_purpose::STANDARD.encode(raw.as_bytes());
                headers.insert("Authorization".to_owned(), format!("Basic {enc}"));
            }
        }
        ApiAuthConfig::Bearer { token } => {
            if !token.trim().is_empty() {
                headers.insert(
                    "Authorization".to_owned(),
                    format!("Bearer {}", token.trim()),
                );
            }
        }
        ApiAuthConfig::None | ApiAuthConfig::QueryParam { .. } => {}
    }
    headers
}

pub fn apply_query_auth(url: &mut Url, auth: &ApiAuthConfig) {
    if let ApiAuthConfig::QueryParam { param, value } = auth
        && !param.trim().is_empty()
        && !value.trim().is_empty()
    {
        url.query_pairs_mut()
            .append_pair(param.trim(), value.trim());
    }
}

fn current_unix_secs() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| i64::try_from(d.as_secs()).unwrap_or(0))
}

fn month_to_num(mon: &str) -> Option<u32> {
    match mon {
        "Jan" => Some(1),
        "Feb" => Some(2),
        "Mar" => Some(3),
        "Apr" => Some(4),
        "May" => Some(5),
        "Jun" => Some(6),
        "Jul" => Some(7),
        "Aug" => Some(8),
        "Sep" => Some(9),
        "Oct" => Some(10),
        "Nov" => Some(11),
        "Dec" => Some(12),
        _ => None,
    }
}

fn days_from_civil(year: i64, month: u32, day: u32) -> i64 {
    let y = if month <= 2 { year - 1 } else { year };
    let era = if y >= 0 { y } else { y - 399 } / 400;
    let yoe = y - era * 400;
    let m = i64::from(month);
    let d = i64::from(day);
    let doy = (153 * (m + if m > 2 { -3 } else { 9 }) + 2) / 5 + d - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146_097 + doe - 719_468
}

fn parse_imf_fixdate_unix(raw: &str) -> Option<i64> {
    let parts: Vec<&str> = raw.split_whitespace().collect();
    if parts.len() < 6 || parts[5] != "GMT" {
        return None;
    }
    let day: u32 = parts[1].parse().ok()?;
    let month = month_to_num(parts[2])?;
    let year: i64 = parts[3].parse().ok()?;
    let mut hms = parts[4].split(':');
    let hour: i64 = hms.next()?.parse().ok()?;
    let min: i64 = hms.next()?.parse().ok()?;
    let sec: i64 = hms.next()?.parse().ok()?;
    if !(1..=31).contains(&day)
        || !(0..=23).contains(&hour)
        || !(0..=59).contains(&min)
        || !(0..=60).contains(&sec)
    {
        return None;
    }
    let days = days_from_civil(year, month, day);
    Some(days * 86_400 + hour * 3_600 + min * 60 + sec)
}

#[must_use]
pub fn parse_retry_after_secs(headers: &HeaderMap, now_unix: i64) -> Option<u64> {
    let raw = headers
        .get("retry-after")
        .or_else(|| headers.get("x-ratelimit-retry-after"))
        .and_then(|v| v.to_str().ok())?
        .trim();
    if raw.is_empty() {
        return None;
    }
    if let Ok(num) = raw.parse::<u64>() {
        let now_u64 = u64::try_from(now_unix.max(0)).unwrap_or(0);
        if num > 1_600_000_000 && now_u64 > 0 {
            return Some(num.saturating_sub(now_u64).clamp(1, MAX_RETRY_AFTER_SECS));
        }
        return Some(num.clamp(1, MAX_RETRY_AFTER_SECS));
    }
    let target_unix = parse_imf_fixdate_unix(raw)?;
    let delta = target_unix.saturating_sub(now_unix);
    u64::try_from(delta.max(1))
        .ok()
        .map(|s| s.min(MAX_RETRY_AFTER_SECS))
}

fn build_request_headers(source: &ValidatedApiSource) -> HeaderMap {
    let mut headers = HeaderMap::new();
    headers.insert(USER_AGENT, HeaderValue::from_static(API_USER_AGENT));
    let accept_val = source
        .extra
        .accept_header
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .and_then(|s| HeaderValue::from_str(s).ok())
        .unwrap_or_else(|| HeaderValue::from_static("application/json"));
    headers.insert(ACCEPT, accept_val);
    for (k, v) in build_auth_headers(&source.auth) {
        if k.eq_ignore_ascii_case(VIA.as_str()) {
            continue;
        }
        if let (Ok(name), Ok(val)) = (
            HeaderName::from_bytes(k.as_bytes()),
            HeaderValue::from_str(&v),
        ) && (name == AUTHORIZATION || name != USER_AGENT)
        {
            headers.insert(name, val);
        }
    }
    headers.remove(VIA);
    headers
}

fn map_non_success_status(status: u16, host: &str, content_id: &str) -> ApiSourceError {
    match status {
        401 => ApiSourceError::Unauthorized {
            host: host.to_owned(),
        },
        403 => ApiSourceError::Forbidden {
            host: host.to_owned(),
        },
        404 => ApiSourceError::NotFound {
            host: host.to_owned(),
            content_id: content_id.to_owned(),
        },
        _ => ApiSourceError::FallbackEligible {
            reason: format!("api http status {status}"),
        },
    }
}

fn rate_limit_delay(parsed_wait: Option<u64>, attempt: u8) -> Duration {
    parsed_wait.map_or_else(
        || {
            let ms = DEFAULT_BACKOFF_MS
                .get(usize::from(attempt))
                .copied()
                .unwrap_or(1_200);
            Duration::from_millis(ms)
        },
        |secs| Duration::from_secs(secs.min(MAX_RATE_LIMIT_SLEEP_SECS)),
    )
}

pub async fn execute_json_request(
    client: &Client,
    source: &ValidatedApiSource,
    rate_limiter: &ApiRateLimiter,
    call: ApiHttpCall<'_>,
    timing: ApiRetryTiming,
    cancel: &CancellationToken,
) -> Result<Value, ApiSourceError> {
    let mut target_url = call.url;
    apply_query_auth(&mut target_url, &source.auth);
    let headers = build_request_headers(source);
    let ep_interval = source.endpoint_interval(call.endpoint);
    let mut last_retry_after: Option<u64> = None;

    for attempt in 0..MAX_RATE_LIMIT_RETRIES {
        if cancel.is_cancelled() {
            return Err(ApiSourceError::Cancelled);
        }
        if timing == ApiRetryTiming::Production
            && !rate_limiter
                .wait_turn(
                    &source.host,
                    call.endpoint,
                    source.global_interval,
                    ep_interval,
                    cancel,
                )
                .await
        {
            return Err(ApiSourceError::Cancelled);
        }

        let mut req = client
            .request(call.method.clone(), target_url.clone())
            .headers(headers.clone())
            .timeout(Duration::from_secs(REQUEST_TIMEOUT_SECS));
        if let Some(ref body) = call.body {
            req = req.json(body);
        }

        let resp = match tokio::select! {
            biased;
            () = cancel.cancelled() => return Err(ApiSourceError::Cancelled),
            res = req.send() => res,
        } {
            Ok(r) => r,
            Err(err) => {
                let kind = if err.is_timeout() {
                    "timeout"
                } else {
                    "transport"
                };
                return Err(ApiSourceError::FallbackEligible {
                    reason: format!("api {kind} error"),
                });
            }
        };

        let status = resp.status().as_u16();
        if status == 429 {
            let parsed_wait = parse_retry_after_secs(resp.headers(), current_unix_secs());
            last_retry_after = parsed_wait;
            if attempt + 1 >= MAX_RATE_LIMIT_RETRIES {
                return Err(ApiSourceError::RateLimited {
                    host: source.host.clone(),
                    retry_after_secs: last_retry_after,
                    attempts: MAX_RATE_LIMIT_RETRIES,
                });
            }
            if timing == ApiRetryTiming::Production {
                let delay = rate_limit_delay(parsed_wait, attempt);
                rate_limiter
                    .record_retry_after(&source.host, call.endpoint, delay)
                    .await;
                tokio::select! {
                    biased;
                    () = cancel.cancelled() => return Err(ApiSourceError::Cancelled),
                    () = tokio::time::sleep(delay) => {}
                }
            }
            continue;
        }
        if !(200..300).contains(&status) {
            return Err(map_non_success_status(
                status,
                &source.host,
                call.content_id,
            ));
        }

        let Ok(body_text) = (tokio::select! {
            biased;
            () = cancel.cancelled() => return Err(ApiSourceError::Cancelled),
            res = resp.text() => res,
        }) else {
            return Err(ApiSourceError::FallbackEligible {
                reason: "api body read failed".to_owned(),
            });
        };
        return serde_json::from_str::<Value>(&body_text).map_err(|_| {
            ApiSourceError::FallbackEligible {
                reason: "api returned malformed json".to_owned(),
            }
        });
    }

    Err(ApiSourceError::RateLimited {
        host: source.host.clone(),
        retry_after_secs: last_retry_after,
        attempts: MAX_RATE_LIMIT_RETRIES,
    })
}
