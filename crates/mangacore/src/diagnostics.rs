use serde::{Deserialize, Serialize};
use url::Url;

use crate::recognize::{UrlKind, now_unix_secs};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
#[non_exhaustive]
pub enum SourceErrorCode {
    InvalidUrl,
    UnsupportedWebsite,
    NotAComicPage,
    SourceDetectionFailed,
    ChapterNotFound,
    ChapterContentNotLoaded,
    JavascriptRenderRequired,
    BrowserEngineUnavailable,
    LoginRequired,
    SessionExpired,
    VerificationRequired,
    AccessDenied,
    GeoRestriction,
    PaywallOrSubscriptionRequired,
    DrmProtectedContent,
    ExtractionNotPermitted,
    UnsupportedApiFormat,
    UnsupportedImageFormat,
    ImageDecodeFailed,
    ImageRequestFailed,
    ImageSourceChanged,
    RateLimited,
    NetworkTimeout,
    ServerError,
    AdapterOutdated,
    AdapterExecutionFailed,
    RequestCancelled,
    UnknownSourceError,
}

impl SourceErrorCode {
    #[must_use]
    pub const fn all() -> &'static [Self] {
        &[
            Self::InvalidUrl,
            Self::UnsupportedWebsite,
            Self::NotAComicPage,
            Self::SourceDetectionFailed,
            Self::ChapterNotFound,
            Self::ChapterContentNotLoaded,
            Self::JavascriptRenderRequired,
            Self::BrowserEngineUnavailable,
            Self::LoginRequired,
            Self::SessionExpired,
            Self::VerificationRequired,
            Self::AccessDenied,
            Self::GeoRestriction,
            Self::PaywallOrSubscriptionRequired,
            Self::DrmProtectedContent,
            Self::ExtractionNotPermitted,
            Self::UnsupportedApiFormat,
            Self::UnsupportedImageFormat,
            Self::ImageDecodeFailed,
            Self::ImageRequestFailed,
            Self::ImageSourceChanged,
            Self::RateLimited,
            Self::NetworkTimeout,
            Self::ServerError,
            Self::AdapterOutdated,
            Self::AdapterExecutionFailed,
            Self::RequestCancelled,
            Self::UnknownSourceError,
        ]
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
#[non_exhaustive]
pub enum FailureCategoryGroup {
    SourceDetection,
    ChapterIdentification,
    ContentLoading,
    ImageExtraction,
    AccessPermission,
    UnsupportedFormat,
    Network,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
#[non_exhaustive]
pub enum ExtractionStrategyKind {
    SiteAdapter,
    StructuredDataAndApi,
    NativeHtml,
    BrowserRendering,
    AuthenticatedBrowser,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
#[non_exhaustive]
pub enum RecoveryActionKind {
    Retry,
    OpenBrowserReadingMode,
    SignInViaBrowser,
    CompleteVerification,
    OpenOriginalWebsite,
    ConfigureNetworkOrProxy,
    ExportDiagnostics,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct StrategyAttemptTrace {
    pub strategy: ExtractionStrategyKind,
    pub adapter_id: Option<String>,
    pub outcome: String,
    pub candidates_found: usize,
    pub validated_count: usize,
    pub duration_ms: u64,
}

#[derive(Debug, Clone)]
pub struct ErrorCodeDescriptor {
    pub group: FailureCategoryGroup,
    pub title_vi: &'static str,
    pub explanation_vi: &'static str,
    pub title_en: &'static str,
    pub explanation_en: &'static str,
    pub suggested_action_vi: &'static str,
    pub suggested_action_en: &'static str,
    pub retryable: bool,
    pub user_interaction_required: bool,
    pub actions: Vec<RecoveryActionKind>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SourceDiagnosticReport {
    pub original_url: String,
    pub final_url: Option<String>,
    pub domain: Option<String>,
    pub detected_page_type: UrlKind,
    pub detection_confidence: f32,
    pub extraction_confidence: f32,
    pub selected_strategy: Option<ExtractionStrategyKind>,
    pub strategies_attempted: Vec<StrategyAttemptTrace>,
    pub failed_stage: Option<String>,
    pub http_status: Option<u16>,
    pub content_type: Option<String>,
    pub response_bytes: Option<usize>,
    pub image_candidates_count: usize,
    pub validated_images_count: usize,
    pub adapter_name: Option<String>,
    pub adapter_version: Option<String>,
    pub browser_errors: Vec<String>,
    pub error_code: Option<SourceErrorCode>,
    pub failure_group: Option<FailureCategoryGroup>,
    pub title_vi: Option<String>,
    pub explanation_vi: Option<String>,
    pub title_en: Option<String>,
    pub explanation_en: Option<String>,
    pub evidence: Vec<String>,
    pub retryable: bool,
    pub user_interaction_required: bool,
    pub browser_reading_available: bool,
    pub suggested_action_vi: Option<String>,
    pub suggested_action_en: Option<String>,
    pub recovery_actions: Vec<RecoveryActionKind>,
    pub timestamp_unix: i64,
}

impl SourceDiagnosticReport {
    #[must_use]
    pub fn start(raw_url: &str, detected_page_type: UrlKind, domain: Option<String>) -> Self {
        Self {
            original_url: redact_url_for_diagnostics(raw_url.trim()),
            final_url: None,
            domain,
            detected_page_type,
            detection_confidence: 0.0,
            extraction_confidence: 0.0,
            selected_strategy: None,
            strategies_attempted: Vec::new(),
            failed_stage: None,
            http_status: None,
            content_type: None,
            response_bytes: None,
            image_candidates_count: 0,
            validated_images_count: 0,
            adapter_name: None,
            adapter_version: None,
            browser_errors: Vec::new(),
            error_code: None,
            failure_group: None,
            title_vi: None,
            explanation_vi: None,
            title_en: None,
            explanation_en: None,
            evidence: Vec::new(),
            retryable: false,
            user_interaction_required: false,
            browser_reading_available: false,
            suggested_action_vi: None,
            suggested_action_en: None,
            recovery_actions: Vec::new(),
            timestamp_unix: now_unix_secs(),
        }
    }

    pub fn apply_failure(
        &mut self,
        code: SourceErrorCode,
        stage: &str,
        can_open_browser: BrowserFallbackAvailability,
    ) {
        let desc = describe_error_code(code);
        self.error_code = Some(code);
        self.failure_group = Some(desc.group);
        self.failed_stage = Some(stage.to_owned());
        self.title_vi = Some(desc.title_vi.to_owned());
        self.explanation_vi = Some(desc.explanation_vi.to_owned());
        self.title_en = Some(desc.title_en.to_owned());
        self.explanation_en = Some(desc.explanation_en.to_owned());
        self.suggested_action_vi = Some(desc.suggested_action_vi.to_owned());
        self.suggested_action_en = Some(desc.suggested_action_en.to_owned());
        self.retryable = desc.retryable;
        self.user_interaction_required = desc.user_interaction_required;
        self.browser_reading_available =
            matches!(can_open_browser, BrowserFallbackAvailability::Available)
                && code != SourceErrorCode::InvalidUrl
                && code != SourceErrorCode::RequestCancelled;
        self.recovery_actions = desc.actions;
        if !self.browser_reading_available {
            self.recovery_actions.retain(|a| {
                !matches!(
                    a,
                    RecoveryActionKind::OpenBrowserReadingMode
                        | RecoveryActionKind::OpenOriginalWebsite
                        | RecoveryActionKind::SignInViaBrowser
                        | RecoveryActionKind::CompleteVerification
                )
            });
        }
        self.timestamp_unix = now_unix_secs();
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub enum BrowserFallbackAvailability {
    Available,
    Unavailable,
}

const SENSITIVE_QUERY_KEYS: &[&str] = &[
    "token",
    "access_token",
    "refresh_token",
    "id_token",
    "auth",
    "authorization",
    "key",
    "api_key",
    "apikey",
    "secret",
    "sig",
    "signature",
    "x-amz-signature",
    "x-amz-credential",
    "x-amz-security-token",
    "x-goog-signature",
    "x-goog-credential",
    "hdnts",
    "policy",
    "session",
    "sessionid",
    "session_id",
    "phpsessid",
    "cookie",
    "password",
    "passwd",
    "pwd",
    "jwt",
    "code",
    "ticket",
    "hash",
];

#[must_use]
pub fn log_domain(url: &Url) -> String {
    url.host_str()
        .map_or_else(|| "unknown".to_owned(), crate::profile::normalize_host_key)
}

#[must_use]
pub fn log_domain_str(raw: &str) -> String {
    Url::parse(raw.trim()).map_or_else(|_| "unknown".to_owned(), |u| log_domain(&u))
}

#[must_use]
pub fn redact_error_for_log(err: &dyn std::fmt::Display) -> String {
    let raw = err.to_string();
    let mut out = String::with_capacity(raw.len());
    let mut rest = raw.as_str();
    while let Some(pos) = rest.find("http://").or_else(|| rest.find("https://")) {
        out.push_str(&rest[..pos]);
        let after = &rest[pos..];
        let end = after
            .find(|c: char| c.is_whitespace() || matches!(c, '"' | '\'' | ')' | ']' | '>' | ','))
            .unwrap_or(after.len());
        let candidate = &after[..end];
        out.push_str(&log_domain_str(candidate));
        rest = &after[end..];
    }
    out.push_str(rest);
    out
}

#[must_use]
pub fn redact_url_for_diagnostics(raw: &str) -> String {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return String::new();
    }
    let Ok(mut parsed) = Url::parse(trimmed) else {
        return redact_raw_text_fallback(trimmed);
    };
    if !parsed.username().is_empty() || parsed.password().is_some() {
        let _ = parsed.set_username("redacted");
        let _ = parsed.set_password(Some("redacted"));
    }
    let has_sensitive = parsed
        .query_pairs()
        .any(|(k, _)| is_sensitive_param_key(&k));
    if has_sensitive {
        let pairs: Vec<(String, String)> = parsed
            .query_pairs()
            .map(|(k, v)| {
                let key = k.into_owned();
                if is_sensitive_param_key(&key) {
                    (key, "[REDACTED]".to_owned())
                } else {
                    (key, v.into_owned())
                }
            })
            .collect();
        parsed.query_pairs_mut().clear().extend_pairs(pairs);
    }
    parsed.into()
}

fn is_sensitive_param_key(key: &str) -> bool {
    let lower = key.to_ascii_lowercase();
    SENSITIVE_QUERY_KEYS.contains(&lower.as_str())
        || lower.ends_with("_token")
        || lower.ends_with("_secret")
        || lower.ends_with("_key")
        || lower.ends_with("_sig")
}

fn redact_raw_text_fallback(raw: &str) -> String {
    let mut out = String::with_capacity(raw.len());
    let mut rest = raw;
    while let Some(scheme_pos) = rest.find("://") {
        let after_scheme = scheme_pos + 3;
        out.push_str(&rest[..after_scheme]);
        let tail = &rest[after_scheme..];
        let delim = tail.find('/').unwrap_or(tail.len());
        let auth = &tail[..delim];
        if let Some(at_pos) = auth.rfind('@') {
            out.push_str("***@");
            out.push_str(&auth[at_pos + 1..]);
        } else {
            out.push_str(auth);
        }
        rest = &tail[delim..];
    }
    out.push_str(rest);
    out
}

#[must_use]
pub fn describe_error_code(code: SourceErrorCode) -> ErrorCodeDescriptor {
    match code {
        SourceErrorCode::InvalidUrl
        | SourceErrorCode::UnsupportedWebsite
        | SourceErrorCode::NotAComicPage
        | SourceErrorCode::SourceDetectionFailed => describe_detection_code(code),
        SourceErrorCode::ChapterNotFound
        | SourceErrorCode::ChapterContentNotLoaded
        | SourceErrorCode::JavascriptRenderRequired
        | SourceErrorCode::BrowserEngineUnavailable => describe_loading_code(code),
        SourceErrorCode::LoginRequired
        | SourceErrorCode::SessionExpired
        | SourceErrorCode::VerificationRequired
        | SourceErrorCode::AccessDenied
        | SourceErrorCode::GeoRestriction
        | SourceErrorCode::PaywallOrSubscriptionRequired
        | SourceErrorCode::DrmProtectedContent
        | SourceErrorCode::ExtractionNotPermitted => describe_access_code(code),
        SourceErrorCode::UnsupportedApiFormat
        | SourceErrorCode::UnsupportedImageFormat
        | SourceErrorCode::ImageDecodeFailed
        | SourceErrorCode::ImageRequestFailed
        | SourceErrorCode::ImageSourceChanged => describe_media_and_format_code(code),
        SourceErrorCode::RateLimited
        | SourceErrorCode::NetworkTimeout
        | SourceErrorCode::ServerError
        | SourceErrorCode::AdapterOutdated
        | SourceErrorCode::AdapterExecutionFailed
        | SourceErrorCode::RequestCancelled
        | SourceErrorCode::UnknownSourceError => describe_network_and_adapter_code(code),
    }
}

fn describe_detection_code(code: SourceErrorCode) -> ErrorCodeDescriptor {
    match code {
        SourceErrorCode::InvalidUrl => ErrorCodeDescriptor {
            group: FailureCategoryGroup::SourceDetection,
            title_vi: "Liên kết không hợp lệ",
            explanation_vi: "Đường dẫn bạn nhập không đúng định dạng URL công khai (http:// hoặc https://) hoặc trỏ tới địa chỉ nội bộ bị chặn.",
            title_en: "Invalid URL",
            explanation_en: "The submitted link is not a valid public http:// or https:// URL.",
            suggested_action_vi: "Kiểm tra lại đường dẫn đầy đủ bắt đầu bằng https:// rồi thử lại.",
            suggested_action_en: "Check the full URL starting with https:// and try again.",
            retryable: false,
            user_interaction_required: false,
            actions: vec![RecoveryActionKind::ExportDiagnostics],
        },
        SourceErrorCode::UnsupportedWebsite => ErrorCodeDescriptor {
            group: FailureCategoryGroup::SourceDetection,
            title_vi: "Trang web hoặc loại tài nguyên chưa được hỗ trợ",
            explanation_vi: "Gt-Maga không hỗ trợ mở trực tiếp loại liên kết này (ví dụ URL ảnh đơn lẻ hoặc trang web ngoài cấu trúc truyện tranh).",
            title_en: "Unsupported website or resource",
            explanation_en: "Gt-Maga cannot open this resource directly as a comic series, chapter, or catalog page.",
            suggested_action_vi: "Dán link trang thông tin truyện, trang đọc chương hoặc mở trên trình duyệt.",
            suggested_action_en: "Paste the series detail, chapter, or catalog URL instead, or open it in a browser.",
            retryable: false,
            user_interaction_required: false,
            actions: vec![
                RecoveryActionKind::OpenOriginalWebsite,
                RecoveryActionKind::ExportDiagnostics,
            ],
        },
        SourceErrorCode::NotAComicPage => ErrorCodeDescriptor {
            group: FailureCategoryGroup::SourceDetection,
            title_vi: "Trang này không phải trang truyện tranh",
            explanation_vi: "Trang web phản hồi bình thường nhưng nội dung là bài viết, tin tức, tài liệu hoặc trang web thông thường chứ không có chương hay danh sách truyện.",
            title_en: "Not a comic page",
            explanation_en: "The webpage loaded cleanly, but it contains general web content rather than comic chapters or series data.",
            suggested_action_vi: "Mở đúng trang chi tiết truyện hoặc trang đọc chương từ trình duyệt rồi dán lại link.",
            suggested_action_en: "Open the actual series or chapter page in your browser and paste that link.",
            retryable: false,
            user_interaction_required: false,
            actions: vec![
                RecoveryActionKind::OpenOriginalWebsite,
                RecoveryActionKind::ExportDiagnostics,
            ],
        },
        _ => ErrorCodeDescriptor {
            group: FailureCategoryGroup::SourceDetection,
            title_vi: "Không nhận diện được cấu trúc nguồn truyện",
            explanation_vi: "Đã tải được phản hồi từ trang web nhưng không tìm thấy đủ dấu hiệu của danh mục truyện, trang giới thiệu hoặc trình đọc chương.",
            title_en: "Source detection failed",
            explanation_en: "The webpage was inspected, but insufficient structural signals were found to identify a comic series, chapter, or catalog.",
            suggested_action_vi: "Thử mở trên trình duyệt hoặc kiểm tra chi tiết chẩn đoán để xem những gì đã được quét.",
            suggested_action_en: "Try opening the page in a browser or inspect the diagnostic details.",
            retryable: true,
            user_interaction_required: false,
            actions: vec![
                RecoveryActionKind::Retry,
                RecoveryActionKind::OpenBrowserReadingMode,
                RecoveryActionKind::ExportDiagnostics,
            ],
        },
    }
}

fn describe_loading_code(code: SourceErrorCode) -> ErrorCodeDescriptor {
    match code {
        SourceErrorCode::ChapterNotFound => ErrorCodeDescriptor {
            group: FailureCategoryGroup::ChapterIdentification,
            title_vi: "Không tìm thấy chương truyện",
            explanation_vi: "Máy chủ báo chương này không tồn tại hoặc đã bị gỡ bỏ (HTTP 404/410).",
            title_en: "Chapter not found",
            explanation_en: "The upstream website reported that this chapter does not exist or has been removed.",
            suggested_action_vi: "Làm mới danh sách chương ở trang chi tiết truyện hoặc kiểm tra trên trang gốc.",
            suggested_action_en: "Refresh the series chapter list or verify the link on the original website.",
            retryable: false,
            user_interaction_required: false,
            actions: vec![
                RecoveryActionKind::OpenOriginalWebsite,
                RecoveryActionKind::ExportDiagnostics,
            ],
        },
        SourceErrorCode::JavascriptRenderRequired => ErrorCodeDescriptor {
            group: FailureCategoryGroup::ContentLoading,
            title_vi: "Cần trình duyệt hỗ trợ JavaScript",
            explanation_vi: "Trang web này tải ảnh chương bằng JavaScript sau khi mở trang. Mã HTML ban đầu chưa chứa các trang truyện thật.",
            title_en: "JavaScript rendering required",
            explanation_en: "This website loads chapter images dynamically using JavaScript. The initial HTML does not contain the actual comic pages.",
            suggested_action_vi: "Bật WebView nền trong Cài đặt -> Nguồn truyện hoặc dùng chế độ đọc qua trình duyệt.",
            suggested_action_en: "Open in browser-based reading mode or enable Offscreen WebView fallback in Settings.",
            retryable: true,
            user_interaction_required: false,
            actions: vec![
                RecoveryActionKind::OpenBrowserReadingMode,
                RecoveryActionKind::Retry,
                RecoveryActionKind::ExportDiagnostics,
            ],
        },
        SourceErrorCode::BrowserEngineUnavailable => ErrorCodeDescriptor {
            group: FailureCategoryGroup::ContentLoading,
            title_vi: "Không khả dụng WebView nền trên thiết bị này",
            explanation_vi: "Trang web yêu cầu chạy JavaScript để hiển thị nội dung, nhưng không thể khởi tạo Android WebView nền trên thiết bị này.",
            title_en: "Browser rendering engine unavailable",
            explanation_en: "JavaScript rendering is required for this source, but Android WebView rendering is unavailable on this device.",
            suggested_action_vi: "Mở trực tiếp chương truyện bằng chế độ đọc qua trình duyệt hệ thống.",
            suggested_action_en: "Open this page in browser-based reading mode.",
            retryable: false,
            user_interaction_required: true,
            actions: vec![
                RecoveryActionKind::OpenBrowserReadingMode,
                RecoveryActionKind::ExportDiagnostics,
            ],
        },
        _ => ErrorCodeDescriptor {
            group: FailureCategoryGroup::ContentLoading,
            title_vi: "Nội dung chương chưa được tải đầy đủ",
            explanation_vi: "Đã nhận diện đây là trang đọc chương nhưng trình đọc trên trang chưa nạp danh sách ảnh sau khi chờ và cuộn trang.",
            title_en: "Chapter content not loaded",
            explanation_en: "The page was identified as a chapter reader, yet no readable page images finished loading.",
            suggested_action_vi: "Thử tải lại hoặc mở trực tiếp ở chế độ đọc qua trình duyệt.",
            suggested_action_en: "Retry loading or switch to browser-based reading mode.",
            retryable: true,
            user_interaction_required: false,
            actions: vec![
                RecoveryActionKind::Retry,
                RecoveryActionKind::OpenBrowserReadingMode,
                RecoveryActionKind::ExportDiagnostics,
            ],
        },
    }
}

fn describe_access_code(code: SourceErrorCode) -> ErrorCodeDescriptor {
    match code {
        SourceErrorCode::LoginRequired => ErrorCodeDescriptor {
            group: FailureCategoryGroup::AccessPermission,
            title_vi: "Yêu cầu đăng nhập tài khoản",
            explanation_vi: "Chương hoặc trang truyện này yêu cầu tài khoản thành viên. Gt-Maga hiện chưa có phiên đăng nhập hợp lệ cho trang này.",
            title_en: "Login required",
            explanation_en: "This chapter requires an authenticated account. Gt-Maga cannot access its content using the current session.",
            suggested_action_vi: "Đăng nhập bằng tài khoản của bạn thông qua trang web gốc.",
            suggested_action_en: "Sign in through the website and then retry loading.",
            retryable: true,
            user_interaction_required: true,
            actions: vec![
                RecoveryActionKind::SignInViaBrowser,
                RecoveryActionKind::Retry,
                RecoveryActionKind::OpenOriginalWebsite,
            ],
        },
        SourceErrorCode::SessionExpired => ErrorCodeDescriptor {
            group: FailureCategoryGroup::AccessPermission,
            title_vi: "Phiên đăng nhập đã hết hạn",
            explanation_vi: "Cookie hoặc phiên đăng nhập trước đó không còn hiệu lực hoặc đã bị trang web chuyển hướng về trang đăng nhập.",
            title_en: "Session expired",
            explanation_en: "Your previously authorized session has expired or was redirected to a login prompt.",
            suggested_action_vi: "Đăng nhập lại qua trình duyệt để làm mới phiên truy cập.",
            suggested_action_en: "Sign in again via browser to refresh your session.",
            retryable: true,
            user_interaction_required: true,
            actions: vec![
                RecoveryActionKind::SignInViaBrowser,
                RecoveryActionKind::Retry,
            ],
        },
        SourceErrorCode::VerificationRequired => ErrorCodeDescriptor {
            group: FailureCategoryGroup::AccessPermission,
            title_vi: "Cần xác minh bảo mật thủ công",
            explanation_vi: "Trang web yêu cầu bước xác minh người dùng (CAPTCHA / Turnstile / kiểm tra trình duyệt) trước khi cho phép đọc tiếp.",
            title_en: "Verification required",
            explanation_en: "The website requires an additional human verification step before continuing.",
            suggested_action_vi: "Mở cửa sổ xác minh để tự hoàn tất kiểm tra, sau đó Gt-Maga sẽ tự thử tải lại.",
            suggested_action_en: "Complete verification manually in the browser window, then retry.",
            retryable: true,
            user_interaction_required: true,
            actions: vec![
                RecoveryActionKind::CompleteVerification,
                RecoveryActionKind::OpenOriginalWebsite,
                RecoveryActionKind::ExportDiagnostics,
            ],
        },
        _ => describe_restriction_and_drm_code(code),
    }
}

fn describe_restriction_and_drm_code(code: SourceErrorCode) -> ErrorCodeDescriptor {
    match code {
        SourceErrorCode::GeoRestriction => ErrorCodeDescriptor {
            group: FailureCategoryGroup::AccessPermission,
            title_vi: "Bị giới hạn theo khu vực địa lý",
            explanation_vi: "Trang web hoặc nhà phát hành giới hạn quyền truy cập nội dung tại khu vực mạng hiện tại (HTTP 451 / thông báo giới hạn vùng).",
            title_en: "Geographic restriction",
            explanation_en: "This website restricts access to this comic or chapter in your current network region.",
            suggested_action_vi: "Kiểm tra cài đặt Proxy / DNS mã hóa (DoH) hợp lệ trong ứng dụng hoặc mở trang gốc.",
            suggested_action_en: "Review your in-app Proxy/DNS settings or open the original website.",
            retryable: false,
            user_interaction_required: true,
            actions: vec![
                RecoveryActionKind::ConfigureNetworkOrProxy,
                RecoveryActionKind::OpenOriginalWebsite,
                RecoveryActionKind::ExportDiagnostics,
            ],
        },
        SourceErrorCode::PaywallOrSubscriptionRequired => ErrorCodeDescriptor {
            group: FailureCategoryGroup::AccessPermission,
            title_vi: "Nội dung trả phí hoặc yêu cầu gói hội viên",
            explanation_vi: "Chương này yêu cầu mua bằng xu/vé hoặc tài khoản đang có gói VIP/đăng ký hợp lệ. Tài khoản hiện tại chưa có quyền truy cập.",
            title_en: "Subscription or purchase required",
            explanation_en: "This chapter requires an active subscription or purchase. The current session does not have access.",
            suggested_action_vi: "Mở trang web gốc để đăng nhập, mua chương hoặc đăng ký gói hội viên.",
            suggested_action_en: "Open the original website to sign in or unlock access.",
            retryable: false,
            user_interaction_required: true,
            actions: vec![
                RecoveryActionKind::OpenOriginalWebsite,
                RecoveryActionKind::SignInViaBrowser,
                RecoveryActionKind::ExportDiagnostics,
            ],
        },
        SourceErrorCode::DrmProtectedContent => ErrorCodeDescriptor {
            group: FailureCategoryGroup::AccessPermission,
            title_vi: "Nội dung được bảo vệ chống trích xuất (DRM)",
            explanation_vi: "Trang web sử dụng cơ chế bảo vệ hiển thị (ví dụ IMGX / canvas taint / mã hóa trình đọc) không cho phép trích xuất ảnh gốc trực tiếp.",
            title_en: "DRM-protected content",
            explanation_en: "This website uses content protection that prevents native image extraction. Gt-Maga cannot extract these protected images.",
            suggested_action_vi: "Đọc chương này trực tiếp trên trang web gốc bằng trình duyệt.",
            suggested_action_en: "Read through the original website in your browser.",
            retryable: false,
            user_interaction_required: true,
            actions: vec![
                RecoveryActionKind::OpenOriginalWebsite,
                RecoveryActionKind::ExportDiagnostics,
            ],
        },
        SourceErrorCode::ExtractionNotPermitted => ErrorCodeDescriptor {
            group: FailureCategoryGroup::AccessPermission,
            title_vi: "Nguồn không cho phép trích xuất tự động",
            explanation_vi: "Chính sách truy cập hoặc phản hồi từ trang web không cho phép trích xuất ảnh trực tiếp bên ngoài trình duyệt.",
            title_en: "Extraction not permitted",
            explanation_en: "The source does not permit automated image extraction outside an authorized browser view.",
            suggested_action_vi: "Sử dụng chế độ đọc qua trình duyệt hoặc mở trang gốc.",
            suggested_action_en: "Read directly through the original website.",
            retryable: false,
            user_interaction_required: true,
            actions: vec![
                RecoveryActionKind::OpenBrowserReadingMode,
                RecoveryActionKind::ExportDiagnostics,
            ],
        },
        _ => ErrorCodeDescriptor {
            group: FailureCategoryGroup::AccessPermission,
            title_vi: "Trang web từ chối quyền truy cập",
            explanation_vi: "Máy chủ trả về lỗi từ chối truy cập (HTTP 403) cho yêu cầu hiện tại.",
            title_en: "Access denied",
            explanation_en: "The upstream website denied access to this resource (HTTP 403).",
            suggested_action_vi: "Thử hoàn tất xác minh trình duyệt, kiểm tra mạng/Proxy hoặc mở trực tiếp trang web.",
            suggested_action_en: "Try browser verification, review network settings, or open the original website.",
            retryable: true,
            user_interaction_required: true,
            actions: vec![
                RecoveryActionKind::CompleteVerification,
                RecoveryActionKind::OpenOriginalWebsite,
                RecoveryActionKind::ConfigureNetworkOrProxy,
            ],
        },
    }
}

fn describe_media_and_format_code(code: SourceErrorCode) -> ErrorCodeDescriptor {
    match code {
        SourceErrorCode::UnsupportedApiFormat => ErrorCodeDescriptor {
            group: FailureCategoryGroup::UnsupportedFormat,
            title_vi: "Định dạng dữ liệu API chưa được hỗ trợ",
            explanation_vi: "Trang web trả về dữ liệu ở định dạng nhị phân (như protobuf) hoặc cấu trúc API mà bộ đọc hiện tại chưa giải mã được.",
            title_en: "Unsupported API data format",
            explanation_en: "The website returned data in a format that the current adapter cannot interpret.",
            suggested_action_vi: "Sử dụng chế độ đọc qua trình duyệt hoặc xuất báo cáo chẩn đoán.",
            suggested_action_en: "Use browser-based reading or export diagnostics for this source.",
            retryable: false,
            user_interaction_required: false,
            actions: vec![
                RecoveryActionKind::OpenBrowserReadingMode,
                RecoveryActionKind::ExportDiagnostics,
            ],
        },
        SourceErrorCode::UnsupportedImageFormat => ErrorCodeDescriptor {
            group: FailureCategoryGroup::UnsupportedFormat,
            title_vi: "Định dạng ảnh không được hỗ trợ",
            explanation_vi: "Máy chủ ảnh trả về tệp không phải ảnh truyện hợp lệ (ví dụ trang HTML báo lỗi, SVG hoặc kiểu MIME không hỗ trợ).",
            title_en: "Unsupported image format",
            explanation_en: "The image endpoint returned an unsupported MIME type or non-image payload.",
            suggested_action_vi: "Thử tải lại chương hoặc mở trang gốc trên trình duyệt.",
            suggested_action_en: "Retry loading the chapter or open the original website.",
            retryable: true,
            user_interaction_required: false,
            actions: vec![
                RecoveryActionKind::Retry,
                RecoveryActionKind::OpenBrowserReadingMode,
            ],
        },
        SourceErrorCode::ImageDecodeFailed => ErrorCodeDescriptor {
            group: FailureCategoryGroup::ImageExtraction,
            title_vi: "Dữ liệu ảnh bị hỏng hoặc không đầy đủ",
            explanation_vi: "Tệp ảnh tải về bị rỗng, cắt cụt phần đầu/đuôi hoặc có kích thước bất thường (như ảnh 1x1).",
            title_en: "Image decode/validation failed",
            explanation_en: "The downloaded image payload was empty, truncated, corrupted, or smaller than a comic page.",
            suggested_action_vi: "Nhấn Thử lại để tải lại từ máy chủ dự phòng hoặc mở qua trình duyệt.",
            suggested_action_en: "Retry to fall back to backup mirrors or open in a browser.",
            retryable: true,
            user_interaction_required: false,
            actions: vec![
                RecoveryActionKind::Retry,
                RecoveryActionKind::OpenBrowserReadingMode,
            ],
        },
        SourceErrorCode::ImageSourceChanged => ErrorCodeDescriptor {
            group: FailureCategoryGroup::ImageExtraction,
            title_vi: "Đường dẫn ảnh đã hết hạn hoặc bị đổi (CDN)",
            explanation_vi: "Liên kết ảnh trên CDN có chữ ký tạm thời đã hết hạn hoặc bị chặn hotlink (HTTP 403/410).",
            title_en: "Image source expired or changed",
            explanation_en: "The CDN image URL expired, moved, or rejected direct fetching (HTTP 403/410).",
            suggested_action_vi: "Tải lại chương để làm mới danh sách liên kết ảnh từ trang nguồn.",
            suggested_action_en: "Reload the chapter to refresh image URLs from the source page.",
            retryable: true,
            user_interaction_required: false,
            actions: vec![
                RecoveryActionKind::Retry,
                RecoveryActionKind::OpenOriginalWebsite,
            ],
        },
        _ => ErrorCodeDescriptor {
            group: FailureCategoryGroup::ImageExtraction,
            title_vi: "Tải ảnh chương thất bại",
            explanation_vi: "Không thể tải xuống một hoặc nhiều trang ảnh từ máy chủ CDN của nguồn truyện.",
            title_en: "Image request failed",
            explanation_en: "Failed to download chapter image bytes from the upstream image server.",
            suggested_action_vi: "Kiểm tra kết nối mạng/Proxy rồi thử tải lại trang.",
            suggested_action_en: "Check network/proxy connectivity and retry.",
            retryable: true,
            user_interaction_required: false,
            actions: vec![
                RecoveryActionKind::Retry,
                RecoveryActionKind::ConfigureNetworkOrProxy,
            ],
        },
    }
}

fn describe_network_and_adapter_code(code: SourceErrorCode) -> ErrorCodeDescriptor {
    match code {
        SourceErrorCode::RateLimited => ErrorCodeDescriptor {
            group: FailureCategoryGroup::Network,
            title_vi: "Trang web đang giới hạn tần suất (HTTP 429)",
            explanation_vi: "Máy chủ tạm thời chặn bớt yêu cầu vì gửi quá nhanh liên tiếp. Ứng dụng đã áp dụng thời gian chờ làm mát cho tên miền này.",
            title_en: "Rate limited by website (HTTP 429)",
            explanation_en: "The website temporarily throttled requests (HTTP 429 Too Many Requests).",
            suggested_action_vi: "Đợi 10–30 giây rồi nhấn Thử lại hoặc giảm số kết nối song song trong Cài đặt.",
            suggested_action_en: "Wait briefly and retry, or lower max concurrent connections per host.",
            retryable: true,
            user_interaction_required: false,
            actions: vec![
                RecoveryActionKind::Retry,
                RecoveryActionKind::OpenOriginalWebsite,
            ],
        },
        SourceErrorCode::NetworkTimeout => ErrorCodeDescriptor {
            group: FailureCategoryGroup::Network,
            title_vi: "Hết thời gian kết nối tới trang web",
            explanation_vi: "Trang nguồn hoặc CDN phản hồi quá chậm và vượt quá giới hạn chờ mạng.",
            title_en: "Network request timed out",
            explanation_en: "The remote website or image CDN took too long to respond.",
            suggested_action_vi: "Thử lại hoặc kiểm tra DNS/Proxy trong Cài đặt -> Mạng.",
            suggested_action_en: "Retry or inspect your DNS/Proxy settings in Settings -> Network.",
            retryable: true,
            user_interaction_required: false,
            actions: vec![
                RecoveryActionKind::Retry,
                RecoveryActionKind::ConfigureNetworkOrProxy,
            ],
        },
        SourceErrorCode::ServerError => ErrorCodeDescriptor {
            group: FailureCategoryGroup::Network,
            title_vi: "Máy chủ trang truyện đang gặp sự cố (5xx)",
            explanation_vi: "Trang web nguồn trả về lỗi máy chủ nội bộ hoặc đang quá tải/bảo trì.",
            title_en: "Upstream server error",
            explanation_en: "The comic website returned an upstream 5xx server error.",
            suggested_action_vi: "Chờ vài phút cho máy chủ ổn định rồi thử lại.",
            suggested_action_en: "Wait a moment for the upstream server to recover and retry.",
            retryable: true,
            user_interaction_required: false,
            actions: vec![
                RecoveryActionKind::Retry,
                RecoveryActionKind::OpenOriginalWebsite,
            ],
        },
        SourceErrorCode::AdapterOutdated => ErrorCodeDescriptor {
            group: FailureCategoryGroup::SourceDetection,
            title_vi: "Bộ đọc chuyên biệt có thể đã lỗi thời",
            explanation_vi: "Trang web dường như đã đổi bố cục HTML hoặc cấu trúc API so với phiên bản bộ chuyển đổi hiện tại.",
            title_en: "Site adapter appears outdated",
            explanation_en: "The website layout or API response changed beyond what the current adapter supports.",
            suggested_action_vi: "Thử mở trên trình duyệt hoặc xuất báo cáo chẩn đoán để cập nhật bộ nguồn.",
            suggested_action_en: "Use browser-based reading or export diagnostics so the adapter can be updated.",
            retryable: false,
            user_interaction_required: false,
            actions: vec![
                RecoveryActionKind::OpenBrowserReadingMode,
                RecoveryActionKind::ExportDiagnostics,
            ],
        },
        SourceErrorCode::AdapterExecutionFailed => ErrorCodeDescriptor {
            group: FailureCategoryGroup::Network,
            title_vi: "Bộ xử lý nguồn gặp lỗi thực thi nội bộ",
            explanation_vi: "Bộ chuyển đổi của trang này gặp lỗi xử lý bất ngờ nhưng đã được cô lập an toàn để không ảnh hưởng toàn bộ ứng dụng.",
            title_en: "Site adapter execution failed",
            explanation_en: "A site-specific adapter encountered an unexpected execution failure that was safely isolated.",
            suggested_action_vi: "Thử lại hoặc xuất báo cáo chẩn đoán.",
            suggested_action_en: "Retry or export the sanitized diagnostic report.",
            retryable: true,
            user_interaction_required: false,
            actions: vec![
                RecoveryActionKind::Retry,
                RecoveryActionKind::OpenBrowserReadingMode,
                RecoveryActionKind::ExportDiagnostics,
            ],
        },
        SourceErrorCode::RequestCancelled => describe_request_cancelled_code(),
        _ => ErrorCodeDescriptor {
            group: FailureCategoryGroup::Network,
            title_vi: "Lỗi nguồn chưa xác định được nguyên nhân cụ thể",
            explanation_vi: "Quá trình đọc nguồn thất bại nhưng phản hồi hiện có chưa đủ dữ kiện để kết luận nguyên nhân chắc chắn.",
            title_en: "Unknown source error",
            explanation_en: "The operation failed, and available evidence is insufficient to pinpoint a more specific cause.",
            suggested_action_vi: "Kiểm tra kết nối, thử mở qua trình duyệt hoặc sao chép chi tiết chẩn đoán.",
            suggested_action_en: "Retry, try browser-based reading, or inspect/export diagnostic details.",
            retryable: true,
            user_interaction_required: false,
            actions: vec![
                RecoveryActionKind::Retry,
                RecoveryActionKind::OpenBrowserReadingMode,
                RecoveryActionKind::ExportDiagnostics,
            ],
        },
    }
}

fn describe_request_cancelled_code() -> ErrorCodeDescriptor {
    ErrorCodeDescriptor {
        group: FailureCategoryGroup::Network,
        title_vi: "Tải chương bị gián đoạn",
        explanation_vi: "Yêu cầu tải trước đó đã bị hủy giữa chừng do chuyển trang hoặc hệ thống tạm dừng tác vụ nền.",
        title_en: "Chapter load interrupted",
        explanation_en: "The in-flight request was cancelled before finishing.",
        suggested_action_vi: "Nhấn Thử lại để tải lại chương này.",
        suggested_action_en: "Tap Retry to reload this chapter.",
        retryable: true,
        user_interaction_required: false,
        actions: vec![RecoveryActionKind::Retry],
    }
}

pub const MAX_FAILURE_REPORT_BYTES: usize = 8 * 1024;

pub const MAX_FAILURE_REPORTS: usize = 200;

pub const MAX_FAILURE_REPORTS_TOTAL_BYTES: usize = 2 * 1024 * 1024;

const DEFAULT_SECRET_QUERY_KEYS: &[&str] = &[
    "token",
    "access_token",
    "refresh_token",
    "auth",
    "auth_token",
    "signature",
    "sig",
    "key",
    "api_key",
    "apikey",
    "password",
    "passwd",
    "pwd",
    "session",
    "session_id",
    "sess",
    "sid",
    "secret",
    "cookie",
    "jwt",
    "nonce",
    "hash",
    "expires",
    "x-amz-signature",
    "x-amz-credential",
    "x-amz-security-token",
];

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
#[non_exhaustive]
pub enum ReasonCode {
    NoCandidates,
    AcceptanceFailed,
    RenderUnknown,
    CanvasUnreadable,
    ProtectedContent,
    GatedLogin,
    GatedCaptcha,
    Blocked,
    GeoRestricted,
    RateLimited,
    Timeout,
    Network,
}

impl ReasonCode {
    #[must_use]
    pub const fn all() -> &'static [Self] {
        &[
            Self::NoCandidates,
            Self::AcceptanceFailed,
            Self::RenderUnknown,
            Self::CanvasUnreadable,
            Self::ProtectedContent,
            Self::GatedLogin,
            Self::GatedCaptcha,
            Self::Blocked,
            Self::GeoRestricted,
            Self::RateLimited,
            Self::Timeout,
            Self::Network,
        ]
    }

    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::NoCandidates => "NO_CANDIDATES",
            Self::AcceptanceFailed => "ACCEPTANCE_FAILED",
            Self::RenderUnknown => "RENDER_UNKNOWN",
            Self::CanvasUnreadable => "CANVAS_UNREADABLE",
            Self::ProtectedContent => "PROTECTED_CONTENT",
            Self::GatedLogin => "GATED_LOGIN",
            Self::GatedCaptcha => "GATED_CAPTCHA",
            Self::Blocked => "BLOCKED",
            Self::GeoRestricted => "GEO_RESTRICTED",
            Self::RateLimited => "RATE_LIMITED",
            Self::Timeout => "TIMEOUT",
            Self::Network => "NETWORK",
        }
    }

    #[must_use]
    pub const fn from_source_error(code: SourceErrorCode) -> Self {
        match code {
            SourceErrorCode::InvalidUrl
            | SourceErrorCode::UnsupportedWebsite
            | SourceErrorCode::NotAComicPage
            | SourceErrorCode::SourceDetectionFailed
            | SourceErrorCode::ChapterNotFound
            | SourceErrorCode::ChapterContentNotLoaded => Self::NoCandidates,
            SourceErrorCode::UnsupportedApiFormat
            | SourceErrorCode::UnsupportedImageFormat
            | SourceErrorCode::ImageDecodeFailed
            | SourceErrorCode::AdapterOutdated
            | SourceErrorCode::AdapterExecutionFailed => Self::AcceptanceFailed,
            SourceErrorCode::JavascriptRenderRequired
            | SourceErrorCode::BrowserEngineUnavailable => Self::RenderUnknown,
            SourceErrorCode::DrmProtectedContent | SourceErrorCode::ExtractionNotPermitted => {
                Self::ProtectedContent
            }
            SourceErrorCode::LoginRequired | SourceErrorCode::SessionExpired => Self::GatedLogin,
            SourceErrorCode::VerificationRequired => Self::GatedCaptcha,
            SourceErrorCode::AccessDenied | SourceErrorCode::PaywallOrSubscriptionRequired => {
                Self::Blocked
            }
            SourceErrorCode::GeoRestriction => Self::GeoRestricted,
            SourceErrorCode::RateLimited => Self::RateLimited,
            SourceErrorCode::NetworkTimeout => Self::Timeout,
            SourceErrorCode::ImageRequestFailed
            | SourceErrorCode::ImageSourceChanged
            | SourceErrorCode::ServerError
            | SourceErrorCode::RequestCancelled
            | SourceErrorCode::UnknownSourceError => Self::Network,
        }
    }
}

#[must_use]
pub fn mask_url_secrets(raw_url: &str, extra_secret_keys: &[&str]) -> String {
    let Ok(mut parsed) = url::Url::parse(raw_url.trim()) else {
        return "[invalid-url]".to_owned();
    };
    let _ = parsed.set_username("");
    let _ = parsed.set_password(None);
    parsed.set_fragment(None);

    let Some(raw_query) = parsed.query().map(str::to_owned) else {
        return parsed.into();
    };
    let mut masked_pairs = Vec::new();
    for seg in raw_query.split('&') {
        if seg.is_empty() {
            continue;
        }
        if let Some((k, v)) = seg.split_once('=') {
            let lk = k.to_ascii_lowercase();
            let is_secret = DEFAULT_SECRET_QUERY_KEYS.contains(&lk.as_str())
                || lk.contains("token")
                || lk.contains("secret")
                || lk.contains("passwd")
                || lk.contains("password")
                || lk.contains("signature")
                || lk.contains("session")
                || extra_secret_keys
                    .iter()
                    .any(|ek| ek.eq_ignore_ascii_case(k));
            if is_secret {
                masked_pairs.push(format!("{k}=[REDACTED]"));
            } else {
                masked_pairs.push(format!("{k}={v}"));
            }
        } else {
            masked_pairs.push(seg.to_owned());
        }
    }
    if masked_pairs.is_empty() {
        parsed.set_query(None);
    } else {
        parsed.set_query(Some(&masked_pairs.join("&")));
    }
    parsed.into()
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FailureAttemptTrace {
    pub layer_or_adapter: String,
    pub outcome: String,
    pub duration_ms: u64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AlternationRoundTrace {
    pub round: u8,
    pub render_kind: String,
    pub outcome: String,
    pub duration_ms: u64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FailureReport {
    pub id: String,
    pub timestamp: i64,
    pub url_masked: String,
    pub url_kind: String,
    pub render_kind: String,
    pub attempts: Vec<FailureAttemptTrace>,
    pub alternation_rounds: Vec<AlternationRoundTrace>,
    pub reason_code: ReasonCode,
    pub pipeline_version: u32,
    pub app_version: String,
}

impl FailureReport {
    #[must_use]
    #[expect(
        clippy::too_many_arguments,
        reason = "direct constructor mapping all required R11 Part 15 FailureReport fields"
    )]
    pub fn from_diagnostic(
        id: impl Into<String>,
        raw_url: &str,
        report: &SourceDiagnosticReport,
        render_kind: &str,
        reason_override: Option<ReasonCode>,
        pipeline_version: u32,
        app_version: impl Into<String>,
        now_unix: i64,
    ) -> Self {
        let reason_code = reason_override.unwrap_or_else(|| {
            ReasonCode::from_source_error(
                report
                    .error_code
                    .unwrap_or(SourceErrorCode::UnknownSourceError),
            )
        });
        let attempts = report
            .strategies_attempted
            .iter()
            .take(24)
            .map(|t| FailureAttemptTrace {
                layer_or_adapter: t
                    .adapter_id
                    .clone()
                    .unwrap_or_else(|| format!("{:?}", t.strategy)),
                outcome: t.outcome.chars().take(96).collect(),
                duration_ms: t.duration_ms,
            })
            .collect();
        Self {
            id: id.into(),
            timestamp: now_unix,
            url_masked: mask_url_secrets(raw_url, &[]),
            url_kind: format!("{:?}", report.detected_page_type),
            render_kind: render_kind.to_owned(),
            attempts,
            alternation_rounds: Vec::new(),
            reason_code,
            pipeline_version,
            app_version: app_version.into(),
        }
    }

    #[must_use]
    pub fn to_capped_json(&self) -> String {
        let mut copy = self.clone();
        copy.url_masked = copy.url_masked.chars().take(1024).collect();
        if let Ok(json) = serde_json::to_string(&copy)
            && json.len() <= MAX_FAILURE_REPORT_BYTES
        {
            return json;
        }
        while !copy.attempts.is_empty() || !copy.alternation_rounds.is_empty() {
            if copy.attempts.is_empty() {
                copy.alternation_rounds.pop();
            } else {
                copy.attempts.pop();
            }
            if let Ok(json) = serde_json::to_string(&copy)
                && json.len() <= MAX_FAILURE_REPORT_BYTES
            {
                return json;
            }
        }
        serde_json::to_string(&copy).unwrap_or_else(|_| "{}".to_owned())
    }
}

#[cfg(test)]
mod reason_code_and_report_tests {
    use super::*;

    #[test]
    fn all_28_source_error_codes_map_to_one_of_12_reason_codes() {
        let all_src = SourceErrorCode::all();
        assert_eq!(
            all_src.len(),
            28,
            "expected all 28 SourceErrorCode variants"
        );
        assert_eq!(
            ReasonCode::all().len(),
            12,
            "expected exact 12 ReasonCode variants"
        );
        for code in all_src {
            let mapped = ReasonCode::from_source_error(*code);
            assert!(
                ReasonCode::all().contains(&mapped),
                "mapped reason code must belong to canonical 12-code set"
            );
        }
    }

    #[test]
    fn mask_url_secrets_redacts_sensitive_params_and_preserves_safe_params() {
        let raw = "https://alice:secretpw@reader.example.invalid/ch/42?page=3&token=abc123&signature=deadbeef&key=xyz&password=p1&session=s1&lang=ja#frag";
        let masked = mask_url_secrets(raw, &["custom_auth"]);
        assert!(
            masked.contains("page=3") && masked.contains("lang=ja"),
            "non-secret parameters must stay readable: {masked}"
        );
        for secret in [
            "abc123", "deadbeef", "xyz", "p1", "s1", "alice", "secretpw", "#frag",
        ] {
            assert!(
                !masked.contains(secret),
                "secret value `{secret}` must be redacted from masked URL: {masked}"
            );
        }
        assert!(
            masked.contains("token=%5BREDACTED%5D") || masked.contains("token=[REDACTED]"),
            "token parameter must be marked redacted: {masked}"
        );
    }

    #[test]
    fn failure_report_capped_json_never_exceeds_8kb() {
        let mut r = FailureReport {
            id: "rep-1".to_owned(),
            timestamp: 1_700_000_000,
            url_masked: mask_url_secrets("https://reader.example.invalid/read/1?token=secret", &[]),
            url_kind: "ChapterPage".to_owned(),
            render_kind: "canvas".to_owned(),
            attempts: (0..200)
                .map(|i| FailureAttemptTrace {
                    layer_or_adapter: format!("layer_{i}"),
                    outcome: "x".repeat(80),
                    duration_ms: 100,
                })
                .collect(),
            alternation_rounds: Vec::new(),
            reason_code: ReasonCode::CanvasUnreadable,
            pipeline_version: 1,
            app_version: "1.0.0-release-beta".to_owned(),
        };
        let json = r.to_capped_json();
        assert!(
            json.len() <= MAX_FAILURE_REPORT_BYTES,
            "capped failure report must stay <= 8 KiB (got {})",
            json.len()
        );
        assert!(
            !json.contains("secret"),
            "failure report JSON must never contain raw secret token"
        );
        r.attempts.clear();
        assert!(
            r.to_capped_json().contains("CANVAS_UNREADABLE"),
            "reason code must serialize as SCREAMING_SNAKE_CASE"
        );
    }
}
