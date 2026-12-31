use std::collections::HashSet;
use std::fmt;
use std::future::Future;
use std::net::IpAddr;
use std::sync::Arc;
use std::time::{SystemTime, UNIX_EPOCH};

use dashmap::DashMap;
use reqwest::cookie::CookieStore;
use reqwest::header::{AUTHORIZATION, HeaderValue};
use scraper::{ElementRef, Html, Selector};
use serde::{Deserialize, Serialize};
use url::Url;

use crate::network_foundation::registrable_domain;
use crate::url_manga::failure::detect_challenge_markers;

const MAX_COOKIES_PER_DOMAIN: usize = 64;
const MAX_STORED_COOKIE_DOMAINS: usize = 256;
const MIN_TOKEN_LEN: usize = 16;
const MAX_TOKEN_LEN: usize = 4096;

pub const DEFAULT_LOGIN_SESSION_TTL_SECS: u64 = 7 * 24 * 60 * 60;

tokio::task_local! {
    static TASK_AUTH_SESSIONS: Arc<AuthSessionStore>;
}

pub async fn with_auth_sessions<F>(store: Arc<AuthSessionStore>, fut: F) -> F::Output
where
    F: Future,
{
    TASK_AUTH_SESSIONS.scope(store, fut).await
}

#[must_use]
pub fn current_task_auth_user_agent(url: &Url) -> Option<String> {
    TASK_AUTH_SESSIONS
        .try_with(|store| store.user_agent_for_url(url))
        .ok()
        .flatten()
}

#[must_use]
pub fn current_task_bearer_token(url: &Url) -> Option<String> {
    TASK_AUTH_SESSIONS
        .try_with(|store| store.bearer_token_for_url(url))
        .ok()
        .flatten()
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[non_exhaustive]
pub enum LoginReason {
    Http401,
    LoginRedirect,
    PasswordFormWithoutContent,
    LoginWallText,
}

#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub enum LoginDetectionResult {
    None,
    LoginRequired {
        url: String,
        reason: LoginReason,
    },
    PaidContent {
        url: String,
    },
    CaptchaChallenge {
        url: String,
        status: Option<u16>,
        markers: Vec<String>,
    },
}

#[must_use]
pub fn normalize_auth_domain(raw: &str) -> String {
    let trimmed = raw
        .trim()
        .trim_start_matches('.')
        .trim_end_matches('.')
        .to_ascii_lowercase();
    if trimmed.is_empty() {
        return String::new();
    }
    if trimmed.parse::<IpAddr>().is_ok() {
        return trimmed;
    }
    let reg = registrable_domain(&trimmed);
    if reg.is_empty() {
        trimmed.strip_prefix("www.").unwrap_or(&trimmed).to_owned()
    } else {
        reg
    }
}

#[must_use]
pub fn normalize_cookie_domain(raw: &str) -> String {
    raw.trim()
        .trim_start_matches('.')
        .trim_end_matches('.')
        .to_ascii_lowercase()
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub enum DomainMatchScope {
    ExactHost,
    IncludeSubdomains,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub enum ContentPresence {
    Missing,
    Present,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub enum CookieSecurity {
    AnyScheme,
    HttpsOnly,
}

#[must_use]
pub fn cookie_domain_matches(
    request_host: &str,
    cookie_domain: &str,
    scope: DomainMatchScope,
) -> bool {
    let req = request_host
        .trim()
        .trim_end_matches('.')
        .trim_matches(['[', ']'])
        .to_ascii_lowercase();
    let dom = normalize_cookie_domain(cookie_domain);
    if req.is_empty() || dom.is_empty() {
        return false;
    }
    if req.parse::<IpAddr>().is_ok() || dom.parse::<IpAddr>().is_ok() {
        return req == dom;
    }
    if req == dom {
        return true;
    }
    if scope != DomainMatchScope::IncludeSubdomains || req.len() <= dom.len() {
        return false;
    }
    let prefix_len = req.len() - dom.len();
    req.ends_with(&dom) && req.as_bytes()[prefix_len - 1] == b'.'
}

#[must_use]
pub fn cookie_path_matches(request_path: &str, cookie_path: &str) -> bool {
    let req_path = if request_path.is_empty() {
        "/"
    } else {
        request_path
    };
    let c_path = if cookie_path.is_empty() {
        "/"
    } else {
        cookie_path
    };
    if req_path == c_path {
        return true;
    }
    if req_path.starts_with(c_path) {
        if c_path.ends_with('/') {
            return true;
        }
        return req_path.as_bytes().get(c_path.len()) == Some(&b'/');
    }
    false
}

fn normalize_login_segment(seg: &str) -> &str {
    for ext in [".html", ".htm", ".php", ".aspx", ".asp", ".jsp"] {
        if let Some(stripped) = seg.strip_suffix(ext) {
            return stripped;
        }
    }
    seg
}

fn path_segments_match_login(raw_path: &str) -> bool {
    let lower = raw_path.to_ascii_lowercase();
    let path_only = lower.split(['?', '#']).next().unwrap_or("");
    let segments: Vec<&str> = path_only
        .split('/')
        .filter(|s| !s.is_empty())
        .map(normalize_login_segment)
        .collect();
    if segments.is_empty() {
        return false;
    }
    if segments.iter().any(|s| {
        matches!(
            *s,
            "login"
                | "signin"
                | "sign-in"
                | "log-in"
                | "dang-nhap"
                | "dangnhap"
                | "wp-login"
                | "sign_in"
                | "log_in"
        )
    }) {
        return true;
    }
    for pair in segments.windows(2) {
        if matches!(
            (pair[0], pair[1]),
            (
                "auth" | "account" | "accounts" | "user" | "users" | "member" | "members" | "sso",
                "login" | "signin" | "sign-in" | "sign_in" | "authorize"
            ) | ("oauth" | "oauth2", "authorize" | "login")
        ) {
            return true;
        }
    }
    false
}

#[must_use]
pub fn is_login_page_url(url: &Url) -> bool {
    if path_segments_match_login(url.path()) {
        return true;
    }
    if let Some(fragment) = url.fragment() {
        let trimmed = fragment.trim();
        let spa_path = trimmed
            .strip_prefix("!/")
            .or_else(|| trimmed.strip_prefix('/'));
        if let Some(route) = spa_path
            && path_segments_match_login(route)
        {
            return true;
        }
    }
    false
}

#[must_use]
pub fn is_paywall_url(url: &Url) -> bool {
    let path = url.path().to_ascii_lowercase();
    let segments: Vec<&str> = path.split('/').filter(|s| !s.is_empty()).collect();
    if segments.iter().any(|s| {
        matches!(
            *s,
            "subscribe" | "paywall" | "checkout" | "purchase" | "pricing"
        )
    }) {
        return true;
    }
    segments.windows(2).any(|pair| {
        matches!(
            (pair[0], pair[1]),
            ("vip" | "coins" | "premium", "buy" | "upgrade")
        )
    })
}

fn is_chrome_container_token(tok: &str) -> bool {
    if tok.starts_with("has-") || tok.starts_with("with-") || tok.starts_with("no-") {
        return false;
    }
    tok.split(['-', '_']).any(|part| {
        matches!(
            part,
            "modal"
                | "popup"
                | "dialog"
                | "dropdown"
                | "drawer"
                | "sidebar"
                | "header"
                | "topbar"
                | "navbar"
                | "footer"
                | "nav"
                | "menu"
                | "offcanvas"
                | "popover"
        )
    })
}

fn is_hidden_or_chrome_element(el: &ElementRef<'_>) -> bool {
    let v = el.value();
    if v.attr("hidden").is_some()
        || v.attr("aria-hidden")
            .is_some_and(|x| x.eq_ignore_ascii_case("true"))
        || v.attr("inert").is_some()
    {
        return true;
    }
    if v.attr("style").is_some_and(|st| {
        let compact = st.to_ascii_lowercase().replace(' ', "");
        compact.contains("display:none")
            || compact.contains("visibility:hidden")
            || compact.contains("opacity:0;")
            || compact.ends_with("opacity:0")
    }) {
        return true;
    }
    let tag = v.name();
    if matches!(
        tag,
        "header" | "nav" | "footer" | "aside" | "template" | "noscript" | "dialog"
    ) {
        return true;
    }
    if v.attr("role")
        .is_some_and(|r| r.eq_ignore_ascii_case("dialog") || r.eq_ignore_ascii_case("navigation"))
    {
        return true;
    }
    let is_doc_root = matches!(tag, "html" | "body" | "main" | "article" | "section");
    ["class", "id"].iter().any(|attr_name| {
        v.attr(attr_name).is_some_and(|raw| {
            raw.split_ascii_whitespace().any(|token| {
                let low = token.to_ascii_lowercase();
                if matches!(
                    low.as_str(),
                    "hidden"
                        | "d-none"
                        | "hide"
                        | "sr-only"
                        | "visually-hidden"
                        | "invisible"
                        | "is-hidden"
                ) {
                    return true;
                }
                !is_doc_root && is_chrome_container_token(&low)
            })
        })
    })
}

fn has_visible_main_password_input(doc: &Html) -> bool {
    let Ok(selector) = Selector::parse(r#"input[type="password" i]"#) else {
        return false;
    };
    doc.select(&selector).any(|el| {
        !is_hidden_or_chrome_element(&el)
            && !el
                .ancestors()
                .filter_map(ElementRef::wrap)
                .any(|anc| is_hidden_or_chrome_element(&anc))
    })
}

fn extract_main_wall_text(doc: &Html) -> String {
    let Ok(selector) = Selector::parse(
        r#"title, h1, h2, h3, h4, p, [class*="paywall" i], [id*="paywall" i], [class*="locked" i], [class*="login" i], [id*="login" i], [class*="auth" i], [class*="require" i], [class*="gate" i], [class*="alert" i], [class*="notice" i], [class*="message" i], [class*="empty" i], [class*="error" i]"#,
    ) else {
        return String::new();
    };
    doc.select(&selector)
        .filter(|el| {
            !is_hidden_or_chrome_element(el)
                && !el
                    .ancestors()
                    .filter_map(ElementRef::wrap)
                    .any(|anc| is_hidden_or_chrome_element(&anc))
        })
        .map(|el| el.text().collect::<String>())
        .collect::<Vec<_>>()
        .join(" ")
        .to_lowercase()
}

fn classify_wall_text(wall_text: &str, final_url: &Url) -> LoginDetectionResult {
    if [
        "sign in to read",
        "login to continue",
        "log in to continue",
        "log in to view",
        "sign in to continue",
        "sign in to view",
        "login required",
        "please log in",
        "please sign in",
        "must be logged in",
        "account required",
        "đăng nhập để đọc",
        "đăng nhập để xem",
        "vui lòng đăng nhập",
        "yêu cầu đăng nhập",
        "cần đăng nhập",
        "đăng nhập để tiếp tục",
        "登录后阅读",
        "请先登录",
        "请登录",
        "ログインが必要",
        "ログインして",
        "로그인이 필요",
        "회원 전용",
    ]
    .iter()
    .any(|needle| wall_text.contains(needle))
    {
        return LoginDetectionResult::LoginRequired {
            url: final_url.to_string(),
            reason: LoginReason::LoginWallText,
        };
    }

    if [
        "subscription required",
        "members only",
        "purchase chapter",
        "paid chapter",
        "locked chapter",
        "unlock with coins",
        "coins to unlock",
        "buy coins",
        "vip only",
        "trả phí",
        "mua chương",
        "付费章节",
        "开通vip",
        "有料会員",
        "購入する",
        "유료",
    ]
    .iter()
    .any(|needle| wall_text.contains(needle))
    {
        return LoginDetectionResult::PaidContent {
            url: final_url.to_string(),
        };
    }

    LoginDetectionResult::None
}

#[must_use]
pub fn detect_login_requirement(
    status: Option<u16>,
    cf_mitigated_header: Option<&str>,
    initial_url: &Url,
    final_url: &Url,
    html: &str,
    content: ContentPresence,
) -> LoginDetectionResult {
    if status == Some(401) {
        return LoginDetectionResult::LoginRequired {
            url: final_url.to_string(),
            reason: LoginReason::Http401,
        };
    }
    if status == Some(402) {
        return LoginDetectionResult::PaidContent {
            url: final_url.to_string(),
        };
    }

    let has_content = content == ContentPresence::Present;
    let challenge_markers =
        detect_challenge_markers(status, cf_mitigated_header, html, has_content);
    if !challenge_markers.is_empty() {
        return LoginDetectionResult::CaptchaChallenge {
            url: final_url.to_string(),
            status,
            markers: challenge_markers,
        };
    }

    if is_login_page_url(final_url) && (!has_content || !is_login_page_url(initial_url)) {
        return LoginDetectionResult::LoginRequired {
            url: final_url.to_string(),
            reason: LoginReason::LoginRedirect,
        };
    }

    if is_paywall_url(final_url) && !has_content {
        return LoginDetectionResult::PaidContent {
            url: final_url.to_string(),
        };
    }

    if has_content {
        return LoginDetectionResult::None;
    }

    let low = html.to_ascii_lowercase();
    if low.contains("\"isaccessibleforfree\":false")
        || low.contains("\"isaccessibleforfree\": false")
    {
        return LoginDetectionResult::PaidContent {
            url: final_url.to_string(),
        };
    }

    let doc = Html::parse_document(html);
    if has_visible_main_password_input(&doc) {
        return LoginDetectionResult::LoginRequired {
            url: final_url.to_string(),
            reason: LoginReason::PasswordFormWithoutContent,
        };
    }

    let wall_text = extract_main_wall_text(&doc);
    classify_wall_text(&wall_text, final_url)
}

#[must_use]
pub fn is_forbidden_storage_key(key: &str) -> bool {
    let low = key.trim().to_ascii_lowercase();
    [
        "password",
        "passwd",
        "pwd",
        "passphrase",
        "passcode",
        "secret_question",
        "cvv",
        "card_number",
    ]
    .iter()
    .any(|needle| low.contains(needle))
}

#[must_use]
pub fn sanitize_storage_token(raw: Option<&str>) -> Option<String> {
    let trimmed = raw?.trim().trim_matches(['"', '\'']).trim();
    let token = trimmed
        .strip_prefix("Bearer ")
        .or_else(|| trimmed.strip_prefix("bearer "))
        .unwrap_or(trimmed)
        .trim();
    if token.len() < MIN_TOKEN_LEN || token.len() > MAX_TOKEN_LEN {
        return None;
    }
    if token
        .bytes()
        .any(|b| b <= 0x20 || b >= 0x7f || matches!(b, b'"' | b'\'' | b'\\' | b';'))
    {
        return None;
    }
    Some(token.to_owned())
}

#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ScopedCookieEntry {
    pub name: String,
    pub value: String,
    pub domain: String,
    pub include_subdomains: bool,
    pub path: String,
    pub secure_only: bool,
}

impl fmt::Debug for ScopedCookieEntry {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("ScopedCookieEntry")
            .field("name", &self.name)
            .field("value", &"<redacted>")
            .field("domain", &self.domain)
            .field("include_subdomains", &self.include_subdomains)
            .field("path", &self.path)
            .field("secure_only", &self.secure_only)
            .finish()
    }
}

impl ScopedCookieEntry {
    #[must_use]
    pub fn matches_url(&self, url: &Url) -> bool {
        if self.name.is_empty() {
            return false;
        }
        if self.secure_only && !url.scheme().eq_ignore_ascii_case("https") {
            return false;
        }
        let Some(host) = url.host_str() else {
            return false;
        };
        let scope = if self.include_subdomains {
            DomainMatchScope::IncludeSubdomains
        } else {
            DomainMatchScope::ExactHost
        };
        if !cookie_domain_matches(host, &self.domain, scope) {
            return false;
        }
        cookie_path_matches(url.path(), &self.path)
    }
}

#[must_use]
pub fn parse_cookie_header_for_host(
    host: &str,
    cookie_header: &str,
    scope: DomainMatchScope,
    security: CookieSecurity,
) -> Vec<ScopedCookieEntry> {
    let clean_host = normalize_cookie_domain(host);
    if clean_host.is_empty() || cookie_header.contains(['\r', '\n']) {
        return Vec::new();
    }
    let include_subdomains = scope == DomainMatchScope::IncludeSubdomains;
    let secure_only = security == CookieSecurity::HttpsOnly;
    let mut entries = Vec::new();
    let mut seen_names = HashSet::new();
    for segment in cookie_header.split(';') {
        let pair = segment.trim();
        let Some((name_raw, value_raw)) = pair.split_once('=') else {
            continue;
        };
        let name = name_raw.trim();
        let value = value_raw.trim();
        if name.is_empty() || !seen_names.insert(name.to_owned()) {
            continue;
        }
        entries.push(ScopedCookieEntry {
            name: name.to_owned(),
            value: value.to_owned(),
            domain: clean_host.clone(),
            include_subdomains,
            path: "/".to_owned(),
            secure_only,
        });
        if entries.len() >= MAX_COOKIES_PER_DOMAIN {
            break;
        }
    }
    entries
}

enum ParsedSetCookie {
    Upsert(ScopedCookieEntry),
    Delete {
        name: String,
        domain: String,
        path: String,
    },
}

fn default_cookie_path(url: &Url) -> String {
    let path = url.path();
    if path.is_empty() || !path.starts_with('/') {
        return "/".to_owned();
    }
    if let Some(idx) = path.rfind('/') {
        if idx == 0 {
            "/".to_owned()
        } else {
            path[..idx].to_owned()
        }
    } else {
        "/".to_owned()
    }
}

fn parse_set_cookie_header(raw: &str, origin_url: &Url) -> Option<ParsedSetCookie> {
    if raw.contains(['\r', '\n']) {
        return None;
    }
    let origin_host = normalize_cookie_domain(origin_url.host_str()?);
    if origin_host.is_empty() {
        return None;
    }
    let mut parts = raw.split(';');
    let first = parts.next()?.trim();
    let (name_raw, value_raw) = first.split_once('=')?;
    let name = name_raw.trim();
    if name.is_empty() {
        return None;
    }
    let value = value_raw.trim().to_owned();
    let mut domain = origin_host.clone();
    let mut include_subdomains = false;
    let mut path = default_cookie_path(origin_url);
    let mut secure_only = false;
    let mut delete = false;

    for attr in parts {
        let trimmed = attr.trim();
        if trimmed.is_empty() {
            continue;
        }
        if let Some((k, v)) = trimmed.split_once('=') {
            let key = k.trim().to_ascii_lowercase();
            let val = v.trim();
            match key.as_str() {
                "domain" => {
                    let cand = normalize_cookie_domain(val);
                    if !cand.is_empty()
                        && (cand.contains('.') || cand == origin_host)
                        && cookie_domain_matches(
                            &origin_host,
                            &cand,
                            DomainMatchScope::IncludeSubdomains,
                        )
                    {
                        domain = cand;
                        include_subdomains = origin_host.parse::<IpAddr>().is_err();
                    }
                }
                "path" => {
                    if val.starts_with('/') {
                        val.clone_into(&mut path);
                    }
                }
                "max-age" => {
                    if let Ok(secs) = val.parse::<i64>()
                        && secs <= 0
                    {
                        delete = true;
                    }
                }
                "expires" => {
                    let low = val.to_ascii_lowercase();
                    if low.contains("1970") || low.contains("1969") {
                        delete = true;
                    }
                }
                _ => {}
            }
        } else if trimmed.eq_ignore_ascii_case("secure") {
            secure_only = true;
        }
    }

    if delete {
        return Some(ParsedSetCookie::Delete {
            name: name.to_owned(),
            domain,
            path,
        });
    }

    Some(ParsedSetCookie::Upsert(ScopedCookieEntry {
        name: name.to_owned(),
        value,
        domain,
        include_subdomains,
        path,
        secure_only,
    }))
}

#[derive(Default)]
pub struct ScopedCookieJar {
    login_cookies: DashMap<String, Vec<ScopedCookieEntry>>,
    runtime_cookies: DashMap<String, Vec<ScopedCookieEntry>>,
}

impl fmt::Debug for ScopedCookieJar {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("ScopedCookieJar")
            .field("login_domains", &self.login_cookies.len())
            .field("runtime_domains", &self.runtime_cookies.len())
            .finish()
    }
}

impl ScopedCookieJar {
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    pub fn set_login_cookies(&self, session_domain: &str, entries: &[ScopedCookieEntry]) {
        let key = normalize_auth_domain(session_domain);
        if key.is_empty() {
            return;
        }
        let filtered: Vec<ScopedCookieEntry> = entries
            .iter()
            .filter(|entry| {
                !entry.name.is_empty()
                    && !entry.domain.is_empty()
                    && !entry.value.contains(['\r', '\n'])
            })
            .take(MAX_COOKIES_PER_DOMAIN)
            .cloned()
            .collect();
        if filtered.is_empty() {
            self.login_cookies.remove(&key);
        } else {
            self.login_cookies.insert(key, filtered);
        }
    }

    pub fn add_cookie_str(&self, raw_set_cookie: &str, url: &Url) {
        let Some(parsed) = parse_set_cookie_header(raw_set_cookie, url) else {
            return;
        };
        match parsed {
            ParsedSetCookie::Delete { name, domain, path } => {
                if let Some(mut list) = self.runtime_cookies.get_mut(&domain) {
                    list.retain(|c| !(c.name == name && c.path == path));
                }
                for mut bucket in self.login_cookies.iter_mut() {
                    bucket.value_mut().retain(|c| {
                        !(c.name == name
                            && normalize_cookie_domain(&c.domain) == domain
                            && c.path == path)
                    });
                }
            }
            ParsedSetCookie::Upsert(entry) => {
                if self.runtime_cookies.len() >= MAX_STORED_COOKIE_DOMAINS
                    && !self.runtime_cookies.contains_key(&entry.domain)
                {
                    return;
                }
                let domain_key = entry.domain.clone();
                let mut bucket = self.runtime_cookies.entry(domain_key).or_default();
                if let Some(existing) = bucket
                    .iter_mut()
                    .find(|c| c.name == entry.name && c.path == entry.path)
                {
                    *existing = entry;
                } else if bucket.len() < MAX_COOKIES_PER_DOMAIN {
                    bucket.push(entry);
                }
            }
        }
    }

    pub fn clear_domain(&self, domain: &str) {
        let canonical = normalize_auth_domain(domain);
        let exact = normalize_cookie_domain(domain);
        if canonical.is_empty() && exact.is_empty() {
            return;
        }
        let domain_hit = |candidate: &str| {
            (!canonical.is_empty()
                && cookie_domain_matches(
                    candidate,
                    &canonical,
                    DomainMatchScope::IncludeSubdomains,
                ))
                || (!exact.is_empty()
                    && cookie_domain_matches(
                        candidate,
                        &exact,
                        DomainMatchScope::IncludeSubdomains,
                    ))
        };
        self.login_cookies.retain(|k, list| {
            if domain_hit(k) {
                return false;
            }
            list.retain(|entry| !domain_hit(&entry.domain));
            !list.is_empty()
        });
        self.runtime_cookies.retain(|k, list| {
            if domain_hit(k) {
                return false;
            }
            list.retain(|entry| !domain_hit(&entry.domain));
            !list.is_empty()
        });
    }

    pub fn clear_all(&self) {
        self.login_cookies.clear();
        self.runtime_cookies.clear();
    }

    #[must_use]
    pub fn select_cookies_for_url(&self, url: &Url) -> Vec<(String, String)> {
        let mut selected: Vec<(String, String)> = Vec::new();
        let mut seen_names: HashSet<String> = HashSet::new();

        for bucket in &self.login_cookies {
            for entry in bucket.value() {
                if entry.matches_url(url) && seen_names.insert(entry.name.clone()) {
                    selected.push((entry.name.clone(), entry.value.clone()));
                }
            }
        }
        for bucket in &self.runtime_cookies {
            for entry in bucket.value() {
                if entry.matches_url(url) && seen_names.insert(entry.name.clone()) {
                    selected.push((entry.name.clone(), entry.value.clone()));
                }
            }
        }
        selected
    }
}

impl CookieStore for ScopedCookieJar {
    fn set_cookies(&self, cookie_headers: &mut dyn Iterator<Item = &HeaderValue>, url: &Url) {
        for header in cookie_headers {
            if let Ok(raw) = header.to_str() {
                self.add_cookie_str(raw, url);
            }
        }
    }

    fn cookies(&self, url: &Url) -> Option<HeaderValue> {
        let pairs = self.select_cookies_for_url(url);
        if pairs.is_empty() {
            return None;
        }
        let header = pairs
            .into_iter()
            .map(|(k, v)| format!("{k}={v}"))
            .collect::<Vec<_>>()
            .join("; ");
        HeaderValue::from_str(&header).ok()
    }
}

#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct HostAuthSession {
    pub domain: String,
    pub user_agent: String,
    pub cookies: Vec<ScopedCookieEntry>,
    pub auth_token: Option<String>,
    pub updated_at: u64,
    pub expires_at: u64,
}

impl fmt::Debug for HostAuthSession {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("HostAuthSession")
            .field("domain", &self.domain)
            .field("cookie_count", &self.cookies.len())
            .field("has_auth_token", &self.auth_token.is_some())
            .field("updated_at", &self.updated_at)
            .field("expires_at", &self.expires_at)
            .finish_non_exhaustive()
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct HostAuthSessionSummary {
    pub domain: String,
    pub updated_at: u64,
}

fn now_unix_secs() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_secs())
}

#[derive(Default)]
pub struct AuthSessionStore {
    sessions: DashMap<String, HostAuthSession>,
}

impl fmt::Debug for AuthSessionStore {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("AuthSessionStore")
            .field("active_domains", &self.sessions.len())
            .finish()
    }
}

impl AuthSessionStore {
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    pub fn upsert(&self, mut session: HostAuthSession) {
        let key = normalize_auth_domain(&session.domain);
        if key.is_empty() {
            return;
        }
        session.domain.clone_from(&key);
        session.auth_token = sanitize_storage_token(session.auth_token.as_deref());
        self.sessions.insert(key, session);
    }

    #[must_use]
    pub fn get_active_for_host(&self, host: &str) -> Option<HostAuthSession> {
        let key = normalize_auth_domain(host);
        if key.is_empty() {
            return None;
        }
        let now = now_unix_secs();
        let entry = self.sessions.get(&key)?;
        if entry.expires_at <= now {
            drop(entry);
            self.sessions.remove(&key);
            return None;
        }
        Some(entry.value().clone())
    }

    #[must_use]
    pub fn has_active_for_host(&self, host: &str) -> bool {
        self.get_active_for_host(host).is_some()
    }

    #[must_use]
    pub fn user_agent_for_url(&self, url: &Url) -> Option<String> {
        let host = url.host_str()?;
        let session = self.get_active_for_host(host)?;
        let ua = session.user_agent.trim();
        (!ua.is_empty()).then(|| ua.to_owned())
    }

    #[must_use]
    pub fn bearer_token_for_url(&self, url: &Url) -> Option<String> {
        if !url.scheme().eq_ignore_ascii_case("https") {
            return None;
        }
        let host = normalize_cookie_domain(url.host_str()?);
        let session = self.get_active_for_host(&host)?;
        let token = session.auth_token?;
        let domain = session.domain;
        let eligible = host == domain
            || host == format!("www.{domain}")
            || host == format!("api.{domain}")
            || host == format!("m.{domain}");
        eligible.then_some(token)
    }

    pub fn attach_bearer_if_eligible(&self, headers: &mut reqwest::header::HeaderMap, url: &Url) {
        if headers.contains_key(AUTHORIZATION) {
            return;
        }
        if let Some(token) = self.bearer_token_for_url(url)
            && let Ok(val) = HeaderValue::from_str(&format!("Bearer {token}"))
        {
            headers.insert(AUTHORIZATION, val);
        }
    }

    #[must_use]
    pub fn latest_user_agent(&self) -> Option<String> {
        let now = now_unix_secs();
        self.sessions
            .iter()
            .filter(|e| e.expires_at > now && !e.user_agent.trim().is_empty())
            .max_by_key(|e| e.updated_at)
            .map(|e| e.user_agent.clone())
    }

    pub fn remove_domain(&self, domain: &str) -> bool {
        let key = normalize_auth_domain(domain);
        if key.is_empty() {
            return false;
        }
        self.sessions.remove(&key).is_some()
    }

    pub fn clear_all(&self) {
        self.sessions.clear();
    }

    #[must_use]
    pub fn list_summaries(&self) -> Vec<HostAuthSessionSummary> {
        let now = now_unix_secs();
        let mut out: Vec<HostAuthSessionSummary> = self
            .sessions
            .iter()
            .filter(|e| e.expires_at > now)
            .map(|e| HostAuthSessionSummary {
                domain: e.domain.clone(),
                updated_at: e.updated_at,
            })
            .collect();
        out.sort_by(|a, b| {
            b.updated_at
                .cmp(&a.updated_at)
                .then(a.domain.cmp(&b.domain))
        });
        out
    }
}
