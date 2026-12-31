use thiserror::Error;
use url::Url;

use crate::diagnostics::SourceErrorCode;

#[derive(Debug, Clone)]
pub struct ClassifiedFailureDetail {
    pub code: SourceErrorCode,
    pub url: String,
    pub host: Option<String>,
    pub status: Option<u16>,
    pub stage: String,
    pub detail: String,
    pub evidence: Vec<String>,
}

#[derive(Debug, Error)]
#[non_exhaustive]
pub enum ScrapeError {
    #[error("invalid url: {0}")]
    InvalidUrl(String),

    #[error("blocked address: {0}")]
    DisallowedHost(String),

    #[error("unsupported source ({host}): {url}")]
    UnsupportedSource { host: String, url: Url },

    #[error("request timed out after {timeout_secs}s: {url}")]
    Timeout { url: Url, timeout_secs: u64 },

    #[error("dns resolution failed for {host} ({url}): {detail}")]
    DnsFailure {
        host: String,
        url: String,
        detail: String,
    },

    #[error("tls connection failed for {host} ({url}): {detail}")]
    TlsFailure {
        host: String,
        url: String,
        detail: String,
    },

    #[error("network request failed: {0}")]
    Network(#[from] reqwest::Error),

    #[error("rate limited by {url}")]
    RateLimited {
        url: String,
        retry_after_secs: Option<u64>,
    },

    #[error("access restricted ({status}) for {host} at {url}: {detail}")]
    AccessRestricted {
        host: String,
        url: String,
        status: u16,
        detail: String,
    },

    #[error("{service} api failure at {url}: {detail}")]
    ApiFailure {
        service: String,
        url: String,
        status: Option<u16>,
        detail: String,
    },

    #[error("http {status} while fetching {url}")]
    HttpStatus { status: u16, url: Url },

    #[error("site requires manual verification: {host}")]
    Blocked { host: String, url: Url },

    #[error("content display protection active on {host} ({url}): {detail}")]
    ContentProtected {
        host: String,
        url: String,
        detail: String,
    },

    #[error("could not recognize manga content at {url}: {reason}")]
    NotRecognized { url: Url, reason: &'static str },

    #[error("missing required metadata at {url}: {detail}")]
    MissingMetadata { url: String, detail: String },

    #[error("no readable images found at {url}")]
    MissingImages { url: Url },

    #[error("invalid image format from {url}: {detail}")]
    InvalidImageFormat { url: Url, detail: String },

    #[error("corrupted response data: {detail}")]
    CorruptedData { detail: String },

    #[error("headless browser error: {0}")]
    Headless(String),

    #[error("proxy error: {0}")]
    Proxy(String),

    #[error("request cancelled")]
    Cancelled,

    #[error("{0}")]
    Classified(Box<ClassifiedFailureDetail>),
}

impl std::fmt::Display for ClassifiedFailureDetail {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}", self.detail)
    }
}

impl ScrapeError {
    #[must_use]
    pub fn classified(detail: ClassifiedFailureDetail) -> Self {
        Self::Classified(Box::new(detail))
    }

    #[must_use]
    pub fn error_code(&self) -> SourceErrorCode {
        match self {
            Self::InvalidUrl(_) | Self::DisallowedHost(_) => SourceErrorCode::InvalidUrl,
            Self::UnsupportedSource { .. } => SourceErrorCode::UnsupportedWebsite,
            Self::Timeout { .. } => SourceErrorCode::NetworkTimeout,
            Self::DnsFailure { .. } | Self::TlsFailure { .. } | Self::Network(_) => {
                SourceErrorCode::UnknownSourceError
            }
            Self::Cancelled => SourceErrorCode::RequestCancelled,
            Self::Proxy(_) => SourceErrorCode::AccessDenied,
            Self::RateLimited { .. } => SourceErrorCode::RateLimited,
            Self::AccessRestricted { status, .. } => match *status {
                401 => SourceErrorCode::LoginRequired,
                402 => SourceErrorCode::PaywallOrSubscriptionRequired,
                451 => SourceErrorCode::GeoRestriction,
                _ => SourceErrorCode::AccessDenied,
            },
            Self::ApiFailure { status, .. } => match *status {
                Some(429) => SourceErrorCode::RateLimited,
                Some(401) => SourceErrorCode::LoginRequired,
                Some(403) => SourceErrorCode::AccessDenied,
                Some(404) => SourceErrorCode::ChapterNotFound,
                Some(s) if s >= 500 => SourceErrorCode::ServerError,
                _ => SourceErrorCode::UnsupportedApiFormat,
            },
            Self::HttpStatus { status, .. } => match *status {
                401 => SourceErrorCode::LoginRequired,
                402 => SourceErrorCode::PaywallOrSubscriptionRequired,
                403 => SourceErrorCode::AccessDenied,
                404 | 410 => SourceErrorCode::ChapterNotFound,
                429 => SourceErrorCode::RateLimited,
                451 => SourceErrorCode::GeoRestriction,
                s if s >= 500 => SourceErrorCode::ServerError,
                _ => SourceErrorCode::UnknownSourceError,
            },
            Self::Blocked { .. } => SourceErrorCode::VerificationRequired,
            Self::ContentProtected { .. } => SourceErrorCode::DrmProtectedContent,
            Self::NotRecognized { .. } | Self::MissingMetadata { .. } => {
                SourceErrorCode::SourceDetectionFailed
            }
            Self::MissingImages { .. } => SourceErrorCode::ChapterContentNotLoaded,
            Self::InvalidImageFormat { .. } => SourceErrorCode::UnsupportedImageFormat,
            Self::CorruptedData { .. } => SourceErrorCode::ImageDecodeFailed,
            Self::Headless(msg) => {
                let lower = msg.to_ascii_lowercase();
                if lower.contains("executable")
                    || lower.contains("disabled")
                    || lower.contains("unavailable")
                {
                    SourceErrorCode::BrowserEngineUnavailable
                } else {
                    SourceErrorCode::ChapterContentNotLoaded
                }
            }
            Self::Classified(boxed) => boxed.code,
        }
    }

    #[must_use]
    pub fn classified_detail(&self) -> Option<&ClassifiedFailureDetail> {
        match self {
            Self::Classified(boxed) => Some(boxed),
            _ => None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cancelled_maps_to_request_cancelled_code() {
        assert_eq!(
            ScrapeError::Cancelled.error_code(),
            SourceErrorCode::RequestCancelled
        );
    }
}
