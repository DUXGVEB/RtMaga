use std::collections::{BTreeMap, HashMap, HashSet};
use std::fs;
use std::net::{IpAddr, Ipv4Addr, Ipv6Addr};
use std::path::Path;
use std::time::{SystemTime, UNIX_EPOCH};

use async_trait::async_trait;
use serde::{Deserialize, Serialize};
use url::Url;

use crate::doh::{DohConfig, DohFallbackPolicy, DohResolver};

pub const FETCH_FAILURE_PREFIX: &str = "FETCH_FAILURE_JSON:";
pub const RECOMMENDED_PRIVATE_DNS_PRIMARY: &str = "one.one.one.one";
pub const RECOMMENDED_PRIVATE_DNS_SECONDARY: &str = "dns.google";

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[non_exhaustive]
pub enum NetworkBlockReason {
    DnsBlocked,
    SniOrIpBlocked,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PrivateDnsInfo {
    pub mode: Option<String>,
    pub specifier: Option<String>,
    pub has_active_network: Option<bool>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
#[non_exhaustive]
pub enum FetchFailure {
    NetworkBlocked {
        url: String,
        host: String,
        reason: NetworkBlockReason,
        private_dns_mode: Option<String>,
        private_dns_specifier: Option<String>,
        already_recommended_dns: bool,
        other_private_dns: Option<String>,
    },
    Challenge {
        url: String,
        host: String,
        status: Option<u16>,
        markers: Vec<String>,
    },
    LoginRequired {
        url: String,
        host: String,
        expired: bool,
    },
    PaidContent {
        url: String,
        host: String,
    },
    CanvasProtected {
        url: String,
        host: String,
        signals: Vec<String>,
        #[serde(default)]
        canvas_count: usize,
        #[serde(default)]
        html_image_count: usize,
    },
    MetadataMissing {
        url: String,
        host: String,
        title: String,
    },
    Other {
        url: String,
        host: String,
        detail: String,
        is_offline: bool,
        is_timeout: bool,
        webview_unavailable: bool,
    },
}

impl FetchFailure {
    #[must_use]
    pub fn priority(&self) -> u8 {
        match self {
            Self::NetworkBlocked { .. } => 0,
            Self::LoginRequired { .. } => 1,
            Self::PaidContent { .. } => 2,
            Self::Challenge { .. } => 3,
            Self::CanvasProtected { .. } => 4,
            Self::MetadataMissing { .. } => 5,
            Self::Other { .. } => 6,
        }
    }

    #[must_use]
    pub fn select_highest(failures: impl IntoIterator<Item = Self>) -> Option<Self> {
        failures.into_iter().min_by_key(Self::priority)
    }

    #[must_use]
    pub fn encode_envelope(&self) -> String {
        serde_json::to_string(self).map_or_else(
            |_| format!("{FETCH_FAILURE_PREFIX}{{}}"),
            |json| format!("{FETCH_FAILURE_PREFIX}{json}"),
        )
    }

    #[must_use]
    pub fn decode_envelope(raw: &str) -> Option<Self> {
        let rest = raw.trim().strip_prefix(FETCH_FAILURE_PREFIX)?;
        serde_json::from_str(rest).ok()
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct CanvasSignals {
    pub large_canvas_count: usize,
    pub js_blob_img_count: usize,
    pub decode_failed_count: usize,
    pub protected_error: bool,
}

impl CanvasSignals {
    #[must_use]
    pub fn is_protected(&self) -> bool {
        self.large_canvas_count > 0
            || self.js_blob_img_count > 0
            || self.decode_failed_count > 0
            || self.protected_error
    }

    #[must_use]
    pub fn to_labels(&self) -> Vec<String> {
        let mut out = Vec::new();
        if self.large_canvas_count > 0 {
            out.push("large_canvas".to_owned());
        }
        if self.js_blob_img_count > 0 {
            out.push("js_blob_image".to_owned());
        }
        if self.decode_failed_count > 0 {
            out.push("decode_failed".to_owned());
        }
        if self.protected_error {
            out.push("canvas_extraction_blocked".to_owned());
        }
        out
    }
}

#[must_use]
pub fn parse_canvas_signal_counts(signals: &[String]) -> (usize, usize) {
    let mut canvas_count = 0usize;
    let mut html_count = 0usize;
    for sig in signals {
        if let Some(rest) = sig.strip_prefix("canvas_count:") {
            canvas_count = canvas_count.max(rest.parse::<usize>().unwrap_or(0));
        } else if let Some(rest) = sig.strip_prefix("html_images:") {
            html_count = html_count.max(rest.parse::<usize>().unwrap_or(0));
        } else if sig == "large_canvas" && canvas_count == 0 {
            canvas_count = 1;
        }
    }
    (canvas_count, html_count)
}

#[must_use]
pub fn host_from_url(raw: &str) -> String {
    Url::parse(raw)
        .ok()
        .and_then(|u| u.host_str().map(str::to_ascii_lowercase))
        .unwrap_or_default()
}

#[must_use]
pub fn is_reset_error_text(msg: &str) -> bool {
    let low = msg.to_ascii_lowercase();
    [
        "err_connection_reset",
        "net_error -101",
        "error -101",
        "os error 104",
        "connection reset",
        "reset by peer",
        "forcibly closed by the remote host",
        "os error 10054",
        "unexpected eof",
        "handshake failed",
        "tls connection failed",
        "ssl error code 1",
    ]
    .iter()
    .any(|needle| low.contains(needle))
}

#[must_use]
pub fn is_timeout_error_text(msg: &str) -> bool {
    let low = msg.to_ascii_lowercase();
    !is_reset_error_text(&low)
        && [
            "timed out",
            "timeout",
            "etimedout",
            "err_timed_out",
            "deadline has elapsed",
        ]
        .iter()
        .any(|needle| low.contains(needle))
}

#[must_use]
pub fn is_offline_error_text(msg: &str) -> bool {
    let low = msg.to_ascii_lowercase();
    [
        "network is unreachable",
        "enetunreach",
        "err_internet_disconnected",
        "err_network_changed",
        "no route to host",
        "ehostunreach",
        "no address associated with hostname",
    ]
    .iter()
    .any(|needle| low.contains(needle))
}

#[must_use]
pub fn is_bogon_or_private_ip(ip: IpAddr) -> bool {
    match ip {
        IpAddr::V4(v4) => is_bogon_ipv4(v4),
        IpAddr::V6(v6) => is_bogon_ipv6(v6),
    }
}

fn is_bogon_ipv4(v4: Ipv4Addr) -> bool {
    let o = v4.octets();
    v4.is_private()
        || v4.is_loopback()
        || v4.is_link_local()
        || v4.is_broadcast()
        || v4.is_documentation()
        || v4.is_unspecified()
        || v4.is_multicast()
        || (o[0] == 100 && (64..=127).contains(&o[1]))
        || (o[0] == 198 && (o[1] == 18 || o[1] == 19))
        || o[0] == 0
        || o[0] >= 240
}

fn is_bogon_ipv6(v6: Ipv6Addr) -> bool {
    v6.is_loopback()
        || v6.is_unspecified()
        || v6.is_multicast()
        || (v6.segments()[0] & 0xfe00) == 0xfc00
        || (v6.segments()[0] & 0xffc0) == 0xfe80
        || (v6.segments()[0] == 0x2001 && v6.segments()[1] == 0x0db8)
}

#[async_trait]
pub trait DnsProber: Send + Sync {
    async fn resolve_system(&self, host: &str) -> Result<Vec<IpAddr>, String>;
    async fn resolve_doh_cloudflare(&self, host: &str) -> Result<Vec<IpAddr>, String>;
    async fn resolve_doh_google(&self, host: &str) -> Result<Vec<IpAddr>, String>;
}

#[derive(Debug, Default, Clone, Copy)]
pub struct LiveDnsProber;

#[async_trait]
impl DnsProber for LiveDnsProber {
    async fn resolve_system(&self, host: &str) -> Result<Vec<IpAddr>, String> {
        let addrs = tokio::net::lookup_host((host, 443))
            .await
            .map_err(|e| e.to_string())?;
        Ok(addrs.map(|a| a.ip()).collect())
    }

    async fn resolve_doh_cloudflare(&self, host: &str) -> Result<Vec<IpAddr>, String> {
        let cfg = DohConfig {
            enabled: true,
            provider_id: "cloudflare".to_owned(),
            profile_id: "default".to_owned(),
            custom_profile_id: None,
            allow_system_fallback: false,
        };
        let ep = cfg.resolve_endpoint().map_err(|e| e.to_string())?;
        let resolver =
            DohResolver::new(ep, DohFallbackPolicy::FailClosed).map_err(|e| e.to_string())?;
        resolver.query_public_ips(host).await
    }

    async fn resolve_doh_google(&self, host: &str) -> Result<Vec<IpAddr>, String> {
        let cfg = DohConfig {
            enabled: true,
            provider_id: "google".to_owned(),
            profile_id: "default".to_owned(),
            custom_profile_id: None,
            allow_system_fallback: false,
        };
        let ep = cfg.resolve_endpoint().map_err(|e| e.to_string())?;
        let resolver =
            DohResolver::new(ep, DohFallbackPolicy::FailClosed).map_err(|e| e.to_string())?;
        resolver.query_public_ips(host).await
    }
}

fn is_recommended_private_dns(specifier: &str) -> bool {
    let low = specifier.trim().to_ascii_lowercase();
    matches!(
        low.as_str(),
        "one.one.one.one"
            | "1dot1dot1dot1.cloudflare-dns.com"
            | "cloudflare-dns.com"
            | "dns.google"
    )
}

fn build_network_blocked(
    url: &str,
    host: String,
    reason: NetworkBlockReason,
    private_dns: &PrivateDnsInfo,
) -> FetchFailure {
    let mode_norm = private_dns
        .mode
        .as_deref()
        .map(|s| s.trim().to_ascii_lowercase())
        .filter(|s| !s.is_empty());
    let spec_norm = private_dns
        .specifier
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_owned);

    let hostname_mode = mode_norm.as_deref() == Some("hostname");
    let already_recommended_dns =
        hostname_mode && spec_norm.as_deref().is_some_and(is_recommended_private_dns);
    let other_private_dns = if hostname_mode && !already_recommended_dns {
        spec_norm.clone()
    } else {
        None
    };

    FetchFailure::NetworkBlocked {
        url: url.to_owned(),
        host,
        reason,
        private_dns_mode: mode_norm,
        private_dns_specifier: spec_norm,
        already_recommended_dns,
        other_private_dns,
    }
}

pub async fn diagnose_network_failure(
    url: &str,
    raw_error: &str,
    private_dns: &PrivateDnsInfo,
    prober: &dyn DnsProber,
) -> FetchFailure {
    let host = host_from_url(url);
    if private_dns.has_active_network == Some(false) {
        return FetchFailure::Other {
            url: url.to_owned(),
            host,
            detail: raw_error.to_owned(),
            is_offline: true,
            is_timeout: false,
            webview_unavailable: false,
        };
    }
    if is_timeout_error_text(raw_error) {
        return FetchFailure::Other {
            url: url.to_owned(),
            host,
            detail: raw_error.to_owned(),
            is_offline: false,
            is_timeout: true,
            webview_unavailable: false,
        };
    }

    let (sys_res, cf_res, gg_res) = tokio::join!(
        prober.resolve_system(&host),
        prober.resolve_doh_cloudflare(&host),
        prober.resolve_doh_google(&host),
    );

    let mut doh_ips: Vec<IpAddr> = Vec::new();
    if let Ok(ips) = cf_res {
        doh_ips.extend(ips);
    }
    if let Ok(ips) = gg_res {
        doh_ips.extend(ips);
    }
    let doh_public: HashSet<IpAddr> = doh_ips
        .into_iter()
        .filter(|ip| !is_bogon_or_private_ip(*ip))
        .collect();

    if doh_public.is_empty() && (sys_res.is_err() || is_offline_error_text(raw_error)) {
        return FetchFailure::Other {
            url: url.to_owned(),
            host,
            detail: raw_error.to_owned(),
            is_offline: true,
            is_timeout: false,
            webview_unavailable: false,
        };
    }

    let sys_ips: Vec<IpAddr> = sys_res.unwrap_or_default();
    let has_bogon = sys_ips.iter().any(|ip| is_bogon_or_private_ip(*ip));
    let sys_public: HashSet<IpAddr> = sys_ips
        .iter()
        .copied()
        .filter(|ip| !is_bogon_or_private_ip(*ip))
        .collect();
    let dns_mismatch =
        !doh_public.is_empty() && (sys_public.is_empty() || sys_public.is_disjoint(&doh_public));

    let reason = if has_bogon || dns_mismatch {
        NetworkBlockReason::DnsBlocked
    } else if is_reset_error_text(raw_error) {
        NetworkBlockReason::SniOrIpBlocked
    } else {
        return FetchFailure::Other {
            url: url.to_owned(),
            host,
            detail: raw_error.to_owned(),
            is_offline: is_offline_error_text(raw_error),
            is_timeout: false,
            webview_unavailable: false,
        };
    };

    build_network_blocked(url, host, reason, private_dns)
}

#[must_use]
pub fn detect_challenge_markers(
    status: Option<u16>,
    cf_mitigated_header: Option<&str>,
    html: &str,
    has_content_images: bool,
) -> Vec<String> {
    let mut markers = Vec::new();
    if cf_mitigated_header.is_some_and(|v| v.to_ascii_lowercase().contains("challenge")) {
        markers.push("cf-mitigated:challenge".to_owned());
    }
    let low = html.to_ascii_lowercase();
    let challenge_status = matches!(status, Some(403 | 429 | 503));
    let interstitial_markers = [
        ("_cf_chl_opt", "cf-challenge"),
        ("id=\"challenge-running\"", "cf-challenge"),
        ("id=\"challenge-stage\"", "cf-challenge"),
        ("id=\"challenge-form\"", "cf-challenge"),
        ("<title>just a moment", "just-a-moment"),
        ("checking your browser before accessing", "checking-browser"),
        ("attention required! | cloudflare", "attention-required"),
    ];
    for (needle, tag) in interstitial_markers {
        if low.contains(needle) && !markers.iter().any(|m| m == tag) {
            markers.push(tag.to_owned());
        }
    }

    if !has_content_images || challenge_status {
        let widget_markers = [
            ("cf-turnstile", "cf-turnstile"),
            ("h-captcha", "h-captcha"),
            ("hcaptcha.com/1/api.js", "h-captcha"),
            ("px-captcha", "px-captcha"),
            ("datadome", "datadome"),
            ("baxia-dialog", "captcha-frontend"),
            ("id=\"nc_wrapper\"", "captcha-frontend"),
            ("just a moment...", "just-a-moment"),
            ("verify you are human", "verify-human"),
        ];
        for (needle, tag) in widget_markers {
            if low.contains(needle) && !markers.iter().any(|m| m == tag) {
                markers.push(tag.to_owned());
            }
        }
    }

    if challenge_status
        && (low.contains("cdn-cgi/challenge-platform") || low.contains("challenge-platform"))
        && !markers.iter().any(|m| m == "challenge-platform")
    {
        markers.push("challenge-platform".to_owned());
    }
    if challenge_status
        && (low.contains("captcha-frontend") || low.contains("feilin"))
        && !markers.iter().any(|m| m == "captcha-frontend")
    {
        markers.push("captcha-frontend".to_owned());
    }

    let soft_recaptcha = low.contains("g-recaptcha")
        || low.contains("recaptcha/api2/bframe")
        || low.contains("recaptcha/api.js");
    if soft_recaptcha && (!has_content_images || challenge_status) {
        let has_interactive_widget = low.contains("class=\"g-recaptcha\"")
            || low.contains("class='g-recaptcha'")
            || low.contains("recaptcha/api2/bframe")
            || challenge_status;
        if has_interactive_widget && !markers.iter().any(|m| m == "g-recaptcha") {
            markers.push("g-recaptcha".to_owned());
        }
    }

    if challenge_status
        && markers.is_empty()
        && [
            "cloudflare",
            "captcha",
            "access denied",
            "bot protection",
            "ddos-guard",
        ]
        .iter()
        .any(|k| low.contains(k))
    {
        markers.push(format!("http-{}-challenge", status.unwrap_or(403)));
    }
    markers
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct HostClearance {
    pub user_agent: String,
    pub expires_at: u64,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct HostRuntimeData {
    pub meta_strategy: BTreeMap<String, u8>,
    pub clearance: HashMap<String, HostClearance>,
    pub read_mode: HashMap<String, String>,
}

fn now_unix_secs() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_secs())
}

fn runtime_file_path(root: &Path) -> std::path::PathBuf {
    root.join(".host_runtime.json")
}

#[must_use]
pub fn load_host_runtime(root: &Path) -> HostRuntimeData {
    let path = runtime_file_path(root);
    fs::read_to_string(path)
        .ok()
        .and_then(|s| serde_json::from_str(&s).ok())
        .unwrap_or_default()
}

pub fn save_host_runtime(root: &Path, data: &HostRuntimeData) {
    let _ = fs::create_dir_all(root);
    let path = runtime_file_path(root);
    let tmp = root.join(".host_runtime.json.tmp");
    if let Ok(json) = serde_json::to_string(data)
        && fs::write(&tmp, json).is_ok()
    {
        let _ = fs::rename(&tmp, &path);
    }
}

fn canonical_host_key(host: &str) -> String {
    let clean = host.trim().trim_end_matches('.').to_ascii_lowercase();
    clean.strip_prefix("www.").unwrap_or(&clean).to_owned()
}

#[must_use]
pub fn get_learned_meta_strategy(root: &Path, host: &str) -> Option<u8> {
    let raw = host.trim().to_ascii_lowercase();
    let canonical = canonical_host_key(host);
    let data = load_host_runtime(root);
    data.meta_strategy
        .get(&canonical)
        .or_else(|| data.meta_strategy.get(&raw))
        .copied()
}

pub fn record_meta_strategy(root: &Path, host: &str, layer: u8) {
    let key = canonical_host_key(host);
    if key.is_empty() || !(1..=6).contains(&layer) {
        return;
    }
    let mut data = load_host_runtime(root);
    data.meta_strategy.insert(key, layer);
    save_host_runtime(root, &data);
}

#[must_use]
pub fn get_active_clearance(root: &Path, host: &str) -> Option<HostClearance> {
    let raw = host.trim().to_ascii_lowercase();
    let canonical = canonical_host_key(host);
    let now = now_unix_secs();
    let data = load_host_runtime(root);
    data.clearance
        .get(&canonical)
        .or_else(|| data.clearance.get(&raw))
        .filter(|c| c.expires_at > now)
        .cloned()
}

pub fn set_host_clearance(root: &Path, host: &str, user_agent: &str, ttl_secs: u64) {
    let key = canonical_host_key(host);
    if key.is_empty() {
        return;
    }
    let mut data = load_host_runtime(root);
    let raw = host.trim().to_ascii_lowercase();
    if raw != key {
        data.clearance.remove(&raw);
    }
    data.clearance.insert(
        key,
        HostClearance {
            user_agent: user_agent.to_owned(),
            expires_at: now_unix_secs().saturating_add(ttl_secs.max(60)),
        },
    );
    save_host_runtime(root, &data);
}

pub fn clear_host_clearance(root: &Path, host: &str) {
    let raw = host.trim().to_ascii_lowercase();
    let canonical = canonical_host_key(host);
    let mut data = load_host_runtime(root);
    let removed_canonical = data.clearance.remove(&canonical).is_some();
    let removed_raw = raw != canonical && data.clearance.remove(&raw).is_some();
    if removed_canonical || removed_raw {
        save_host_runtime(root, &data);
    }
}

#[must_use]
pub fn get_host_read_mode(root: &Path, host: &str) -> Option<String> {
    let raw = host.trim().to_ascii_lowercase();
    let canonical = canonical_host_key(host);
    let data = load_host_runtime(root);
    data.read_mode
        .get(&canonical)
        .or_else(|| data.read_mode.get(&raw))
        .cloned()
}

pub fn set_host_read_mode(root: &Path, host: &str, mode: &str) {
    let key = canonical_host_key(host);
    if key.is_empty() {
        return;
    }
    let mut data = load_host_runtime(root);
    let raw = host.trim().to_ascii_lowercase();
    if raw != key {
        data.read_mode.remove(&raw);
    }
    data.read_mode.insert(key, mode.to_owned());
    save_host_runtime(root, &data);
}

pub fn clear_host_read_mode(root: &Path, host: &str) {
    let raw = host.trim().to_ascii_lowercase();
    let canonical = canonical_host_key(host);
    let mut data = load_host_runtime(root);
    let removed_canonical = data.read_mode.remove(&canonical).is_some();
    let removed_raw = raw != canonical && data.read_mode.remove(&raw).is_some();
    if removed_canonical || removed_raw {
        save_host_runtime(root, &data);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    struct MockDnsProber {
        sys: Result<Vec<IpAddr>, String>,
        cf: Result<Vec<IpAddr>, String>,
        gg: Result<Vec<IpAddr>, String>,
    }

    #[async_trait]
    impl DnsProber for MockDnsProber {
        async fn resolve_system(&self, _host: &str) -> Result<Vec<IpAddr>, String> {
            self.sys.clone()
        }

        async fn resolve_doh_cloudflare(&self, _host: &str) -> Result<Vec<IpAddr>, String> {
            self.cf.clone()
        }

        async fn resolve_doh_google(&self, _host: &str) -> Result<Vec<IpAddr>, String> {
            self.gg.clone()
        }
    }

    #[test]
    fn failure_priority_ordering() {
        let picked = FetchFailure::select_highest([
            FetchFailure::Other {
                url: "https://example.org/a".to_owned(),
                host: "example.org".to_owned(),
                detail: "err".to_owned(),
                is_offline: false,
                is_timeout: false,
                webview_unavailable: false,
            },
            FetchFailure::CanvasProtected {
                url: "https://example.org/a".to_owned(),
                host: "example.org".to_owned(),
                signals: vec!["large_canvas".to_owned()],
                canvas_count: 1,
                html_image_count: 0,
            },
            FetchFailure::Challenge {
                url: "https://example.org/a".to_owned(),
                host: "example.org".to_owned(),
                status: Some(403),
                markers: vec!["cf-turnstile".to_owned()],
            },
            FetchFailure::MetadataMissing {
                url: "https://example.org/a".to_owned(),
                host: "example.org".to_owned(),
                title: "Title".to_owned(),
            },
        ]);
        assert!(matches!(picked, Some(FetchFailure::Challenge { .. })));

        let net_wins = FetchFailure::select_highest([
            FetchFailure::Challenge {
                url: "https://example.org/a".to_owned(),
                host: "example.org".to_owned(),
                status: Some(403),
                markers: vec!["cf-turnstile".to_owned()],
            },
            FetchFailure::NetworkBlocked {
                url: "https://example.org/a".to_owned(),
                host: "example.org".to_owned(),
                reason: NetworkBlockReason::DnsBlocked,
                private_dns_mode: None,
                private_dns_specifier: None,
                already_recommended_dns: false,
                other_private_dns: None,
            },
        ]);
        assert!(matches!(
            net_wins,
            Some(FetchFailure::NetworkBlocked { .. })
        ));
    }

    #[tokio::test]
    async fn mock_dns_mismatch_and_reset_classified_as_dns_blocked() {
        let prober = MockDnsProber {
            sys: Ok(vec![IpAddr::V4(Ipv4Addr::LOCALHOST)]),
            cf: Ok(vec![IpAddr::V4(Ipv4Addr::new(104, 21, 10, 20))]),
            gg: Ok(vec![IpAddr::V4(Ipv4Addr::new(104, 21, 10, 20))]),
        };
        let pdns = PrivateDnsInfo {
            mode: Some("off".to_owned()),
            specifier: None,
            has_active_network: Some(true),
        };
        let failure = diagnose_network_failure(
            "https://blocked.example/ch/1",
            "ERR_CONNECTION_RESET net_error -101",
            &pdns,
            &prober,
        )
        .await;
        match failure {
            FetchFailure::NetworkBlocked {
                reason,
                already_recommended_dns,
                other_private_dns,
                ..
            } => {
                assert_eq!(reason, NetworkBlockReason::DnsBlocked);
                assert!(!already_recommended_dns);
                assert!(other_private_dns.is_none());
            }
            other => panic!("expected NetworkBlocked, got {other:?}"),
        }
    }

    #[tokio::test]
    async fn mock_same_ip_and_reset_classified_as_sni_or_ip_blocked() {
        let ip = IpAddr::V4(Ipv4Addr::new(104, 21, 10, 20));
        let prober = MockDnsProber {
            sys: Ok(vec![ip]),
            cf: Ok(vec![ip]),
            gg: Ok(vec![ip]),
        };
        let pdns = PrivateDnsInfo {
            mode: Some("hostname".to_owned()),
            specifier: Some("one.one.one.one".to_owned()),
            has_active_network: Some(true),
        };
        let failure = diagnose_network_failure(
            "https://blocked.example/ch/1",
            "net_error -101 connection reset by peer",
            &pdns,
            &prober,
        )
        .await;
        match failure {
            FetchFailure::NetworkBlocked {
                reason,
                already_recommended_dns,
                ..
            } => {
                assert_eq!(reason, NetworkBlockReason::SniOrIpBlocked);
                assert!(already_recommended_dns);
            }
            other => panic!("expected NetworkBlocked, got {other:?}"),
        }
    }

    #[tokio::test]
    async fn mock_other_private_dns_reported() {
        let prober = MockDnsProber {
            sys: Ok(vec![IpAddr::V4(Ipv4Addr::new(192, 168, 1, 1))]),
            cf: Ok(vec![IpAddr::V4(Ipv4Addr::new(104, 21, 10, 20))]),
            gg: Ok(vec![]),
        };
        let pdns = PrivateDnsInfo {
            mode: Some("hostname".to_owned()),
            specifier: Some("dns.adguard.com".to_owned()),
            has_active_network: Some(true),
        };
        let failure = diagnose_network_failure(
            "https://blocked.example/ch/1",
            "ERR_CONNECTION_RESET",
            &pdns,
            &prober,
        )
        .await;
        match failure {
            FetchFailure::NetworkBlocked {
                already_recommended_dns,
                other_private_dns,
                ..
            } => {
                assert!(!already_recommended_dns);
                assert_eq!(other_private_dns.as_deref(), Some("dns.adguard.com"));
            }
            other => panic!("expected NetworkBlocked, got {other:?}"),
        }
    }

    #[tokio::test]
    async fn offline_and_timeout_not_classified_as_network_blocked() {
        let prober = MockDnsProber {
            sys: Err("offline".to_owned()),
            cf: Err("offline".to_owned()),
            gg: Err("offline".to_owned()),
        };
        let offline_pdns = PrivateDnsInfo {
            mode: None,
            specifier: None,
            has_active_network: Some(false),
        };
        let offline = diagnose_network_failure(
            "https://example.org/ch/1",
            "ERR_CONNECTION_RESET",
            &offline_pdns,
            &prober,
        )
        .await;
        assert!(matches!(
            offline,
            FetchFailure::Other {
                is_offline: true,
                is_timeout: false,
                ..
            }
        ));

        let timeout_pdns = PrivateDnsInfo {
            mode: None,
            specifier: None,
            has_active_network: Some(true),
        };
        let timeout = diagnose_network_failure(
            "https://example.org/ch/1",
            "operation timed out",
            &timeout_pdns,
            &prober,
        )
        .await;
        assert!(matches!(
            timeout,
            FetchFailure::Other {
                is_offline: false,
                is_timeout: true,
                ..
            }
        ));
    }

    #[test]
    fn challenge_marker_detection_distinguishes_challenge_vs_normal() {
        let cf = detect_challenge_markers(
            Some(403),
            Some("challenge"),
            "<html><title>Just a moment...</title></html>",
            false,
        );
        assert!(cf.iter().any(|m| m == "cf-mitigated:challenge"));

        let turnstile =
            detect_challenge_markers(Some(200), None, "<div class=\"cf-turnstile\"></div>", false);
        assert!(turnstile.iter().any(|m| m == "cf-turnstile"));

        let normal_with_bg_recaptcha = detect_challenge_markers(
            Some(200),
            None,
            "<html><script src=\"https://www.google.com/recaptcha/enterprise.js\"></script></html>",
            true,
        );
        assert_eq!(normal_with_bg_recaptcha, Vec::<String>::new());

        let normal_with_cf_jsd = detect_challenge_markers(
            Some(200),
            None,
            "<html><head><title>Chapter 1</title></head><body><script src=\"/cdn-cgi/challenge-platform/scripts/jsd/main.js\"></script></body></html>",
            false,
        );
        assert_eq!(normal_with_cf_jsd, Vec::<String>::new());

        let loaded_page_with_comment_turnstile = detect_challenge_markers(
            None,
            None,
            "<html><head><title>Manga Series</title></head><body><div class=\"comments\"><div class=\"cf-turnstile\"></div><div class=\"h-captcha\"></div><script src=\"https://cdn.example/datadome-tags.js\"></script></div></body></html>",
            true,
        );
        assert_eq!(loaded_page_with_comment_turnstile, Vec::<String>::new());

        let full_interstitial_still_triggers = detect_challenge_markers(
            None,
            None,
            "<html><head><title>Just a moment...</title></head><body><div id=\"challenge-stage\"></div></body></html>",
            true,
        );
        assert!(
            full_interstitial_still_triggers
                .iter()
                .any(|m| m == "cf-challenge" || m == "just-a-moment")
        );
    }

    #[test]
    fn host_clearance_and_read_mode_normalize_www_prefix() {
        let dir =
            std::env::temp_dir().join(format!("rtmaga_clearance_norm_{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        set_host_clearance(&dir, "www.Site.Example.", "AndroidWebViewUA/1.0", 3600);
        let hit = get_active_clearance(&dir, "site.example");
        assert!(
            hit.is_some(),
            "expected clearance to match without www prefix"
        );
        assert_eq!(
            hit.map(|c| c.user_agent),
            Some("AndroidWebViewUA/1.0".to_owned())
        );

        set_host_read_mode(&dir, "site.example", "webview");
        assert_eq!(
            get_host_read_mode(&dir, "WWW.SITE.EXAMPLE").as_deref(),
            Some("webview")
        );
        clear_host_clearance(&dir, "site.example");
        assert!(get_active_clearance(&dir, "www.site.example").is_none());
        clear_host_read_mode(&dir, "www.site.example");
        assert!(get_host_read_mode(&dir, "site.example").is_none());
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn canvas_signals_activation_gate() {
        let empty = CanvasSignals::default();
        assert!(!empty.is_protected());

        let with_canvas = CanvasSignals {
            large_canvas_count: 1,
            ..CanvasSignals::default()
        };
        assert!(with_canvas.is_protected());
    }
}
