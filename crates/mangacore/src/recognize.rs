use std::time::{SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};
use url::Url;

use crate::diagnostics::{
    BrowserFallbackAvailability, ExtractionStrategyKind, SourceDiagnosticReport, SourceErrorCode,
    describe_error_code, redact_url_for_diagnostics,
};
use crate::error::ScrapeError;
use crate::http::normalize_url;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
#[non_exhaustive]
pub enum UrlKind {
    WebsiteHome,
    CatalogPage,
    SearchPage,
    MangaDetail,
    ChapterPage,
    ImageUrl,
    ApiEndpoint,
    RedirectedUrl,
    LoginPage,
    VerificationPage,
    PaywallPage,
    NotAComicPage,
    #[default]
    UnsupportedUrl,
    InvalidUrl,
    BlockedOrRestricted,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
#[non_exhaustive]
pub enum RecognitionStatus {
    WebsiteIdentified,
    PageTypeIdentified,
    MangaIdentified,
    CatalogIdentified,
    SearchResultsExtracted,
    ChapterIdentified,
    ImageResourcesExtracted,
    WebsiteSupportedButPageUnrecognized,
    UnsupportedWebsite,
    InvalidUrl,
    NetworkFailure,
    Cancelled,
    DnsFailure,
    TlsFailure,
    ApiFailure,
    RateLimited,
    HttpError,
    ParsingFailure,
    MissingMetadata,
    ImageExtractionFailure,
    AccessRestricted,
    VerificationRequired,
    ContentProtected,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RecognitionDiagnostic {
    pub status: RecognitionStatus,
    pub url_kind: UrlKind,
    pub website: Option<String>,
    pub adapter: Option<String>,
    pub submitted_url: String,
    pub resolved_url: Option<String>,
    pub stage: String,
    pub http_status: Option<u16>,
    pub detail: String,
    pub suggested_action: Option<String>,
    #[serde(default)]
    pub confidence: f32,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub report: Option<SourceDiagnosticReport>,
    pub timestamp_unix: i64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PreFetchClassification {
    pub normalized_url: Url,
    pub url_kind: UrlKind,
    pub adapter_id: Option<&'static str>,
    pub website: String,
}

#[must_use]
pub fn now_unix_secs() -> i64 {
    i64::try_from(
        SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap_or_default()
            .as_secs(),
    )
    .unwrap_or(0)
}

pub fn classify_url_pre_fetch(
    raw: &str,
) -> Result<PreFetchClassification, Box<RecognitionDiagnostic>> {
    let submitted = raw.trim().to_owned();
    let redacted = redact_url_for_diagnostics(&submitted);
    let normalized = match normalize_url(&submitted) {
        Ok(u) => u,
        Err(err) => {
            let mut report = SourceDiagnosticReport::start(&redacted, UrlKind::InvalidUrl, None);
            report.evidence.push(err.to_string());
            report.apply_failure(
                SourceErrorCode::InvalidUrl,
                "url_validation",
                BrowserFallbackAvailability::Unavailable,
            );
            return Err(Box::new(RecognitionDiagnostic {
                status: RecognitionStatus::InvalidUrl,
                url_kind: UrlKind::InvalidUrl,
                website: None,
                adapter: None,
                submitted_url: redacted,
                resolved_url: None,
                stage: "url_validation".to_owned(),
                http_status: None,
                detail: err.to_string(),
                suggested_action: Some(
                    "Enter a complete public http:// or https:// manga website URL.".to_owned(),
                ),
                confidence: 0.0,
                report: Some(report),
                timestamp_unix: now_unix_secs(),
            }));
        }
    };

    let host = normalized
        .host_str()
        .unwrap_or("unknown")
        .to_ascii_lowercase();
    let (adapter_id, website, url_kind) = classify_normalized_url(&normalized, &host);

    Ok(PreFetchClassification {
        normalized_url: normalized,
        url_kind,
        adapter_id,
        website,
    })
}

#[must_use]
pub fn classify_normalized_url(
    url: &Url,
    host_lower: &str,
) -> (Option<&'static str>, String, UrlKind) {
    let site = host_lower.trim_start_matches("www.").to_owned();
    if is_direct_image_url(url) {
        return (None, site, UrlKind::ImageUrl);
    }

    let kind = classify_generic_url_kind(url);
    (None, site, kind)
}

fn is_direct_image_url(url: &Url) -> bool {
    let path_lower = url.path().to_ascii_lowercase();
    [".jpg", ".jpeg", ".png", ".webp", ".avif", ".gif", ".bmp"]
        .iter()
        .any(|ext| path_lower.ends_with(ext))
}

fn classify_generic_url_kind(url: &Url) -> UrlKind {
    let raw_path = url.path().trim_matches('/').to_ascii_lowercase();
    let hash_route_path = if raw_path.is_empty() {
        url.fragment()
            .and_then(|frag| {
                frag.strip_prefix("!/")
                    .or_else(|| frag.strip_prefix('/'))
                    .map(|route| route.split('?').next().unwrap_or(route))
            })
            .map(|r| r.trim_matches('/').to_ascii_lowercase())
            .filter(|r| !r.is_empty())
    } else {
        None
    };
    let path = hash_route_path.as_deref().unwrap_or(raw_path.as_str());
    let has_search_query = url.query_pairs().any(|(k, v)| {
        let key = k.to_ascii_lowercase();
        !v.trim().is_empty() && matches!(key.as_str(), "q" | "s" | "search" | "keyword" | "query")
    });

    if path.starts_with("api/") || path == "api" || path.starts_with("graphql") {
        return UrlKind::ApiEndpoint;
    }
    if has_search_query || path.contains("search") || path.contains("tim-kiem") {
        return UrlKind::SearchPage;
    }
    if path.is_empty() {
        return UrlKind::WebsiteHome;
    }

    let segments: Vec<&str> = path.split('/').filter(|s| !s.is_empty()).collect();
    if segments.iter().any(|seg| {
        matches!(
            *seg,
            "login" | "signin" | "sign-in" | "dang-nhap" | "auth" | "oauth"
        )
    }) {
        return UrlKind::LoginPage;
    }
    if path.contains("cdn-cgi/challenge")
        || segments
            .iter()
            .any(|seg| matches!(*seg, "captcha" | "challenge" | "verify"))
    {
        return UrlKind::VerificationPage;
    }

    let has_chapter_query = url.query_pairs().any(|(k, v)| {
        let key = k.to_ascii_lowercase();
        !v.trim().is_empty()
            && matches!(
                key.as_str(),
                "chapter" | "chap" | "ch" | "ep" | "episode" | "chuong"
            )
    });
    if has_chapter_query
        || segments
            .iter()
            .any(|seg| is_chapter_segment(seg, segments.len()))
    {
        return UrlKind::ChapterPage;
    }

    if is_catalog_segments(&segments) {
        return UrlKind::CatalogPage;
    }

    UrlKind::MangaDetail
}

fn is_chapter_segment(seg: &str, seg_count: usize) -> bool {
    if seg.starts_with("chapterlist")
        || seg.starts_with("chapter-list")
        || seg.starts_with("chapter_list")
    {
        return false;
    }
    if seg == "chapters" && seg_count == 1 {
        return false;
    }
    seg.starts_with("chap")
        || seg.starts_with("chuong")
        || seg.starts_with("episode")
        || seg.contains("-chap-")
        || seg.contains("-chapter-")
        || seg.contains("-chuong-")
        || matches!(seg, "read" | "viewer")
}

fn is_single_segment_catalog_slug(seg: &str) -> bool {
    matches!(
        seg,
        "manga"
            | "mangas"
            | "comic"
            | "comics"
            | "series"
            | "titles"
            | "books"
            | "book"
            | "booklist"
            | "mangalist"
            | "comiclist"
            | "webtoon"
            | "webtoons"
            | "toon"
            | "toons"
            | "manhwa"
            | "manhua"
            | "truyen-tranh"
            | "truyen"
            | "truyen-tranh-moi"
            | "truyen-moi"
            | "truyen-tranh-hot"
            | "truyen-tranh-full"
            | "truyen-moi-cap-nhat"
            | "truyen-full"
            | "truyen-hot"
            | "tim-truyen"
            | "tim-truyen-nang-cao"
            | "trang-chu"
            | "home"
            | "home-page"
            | "xep-hang"
            | "latest"
            | "latest-updates"
            | "latest-releases"
            | "updates"
            | "releases"
            | "new-releases"
            | "popular"
            | "trending"
            | "ranking"
            | "rankings"
            | "browse"
            | "catalog"
            | "directory"
            | "library"
            | "archive"
            | "discover"
            | "explore"
            | "genres"
            | "the-loai"
            | "danh-sach"
            | "new"
            | "newest"
            | "recent"
            | "completed"
            | "ongoing"
            | "hot"
            | "top"
            | "top-manga"
            | "list"
            | "all"
            | "weekly"
            | "daily"
            | "best"
            | "free"
            | "oneshot"
            | "yomikiri"
            | "shuku"
            | "fenlei"
            | "leibie"
            | "mulu"
            | "paihang"
            | "gengxin"
            | "works"
            | "serial"
            | "rensai"
            | "ichiran"
            | "shinchaku"
            | "magazine"
    )
}

fn is_catalog_segments(segments: &[&str]) -> bool {
    if segments.len() == 1 && is_single_segment_catalog_slug(segments[0]) {
        return true;
    }
    if segments.len() == 2
        && matches!(
            segments[0],
            "en" | "vi" | "zh" | "zh-cn" | "zh-tw" | "ja" | "jp" | "ko" | "kr"
        )
        && is_single_segment_catalog_slug(segments[1])
    {
        return true;
    }
    segments.first().is_some_and(|first| {
        matches!(
            *first,
            "category"
                | "categories"
                | "genre"
                | "genres"
                | "tag"
                | "tags"
                | "the-loai"
                | "tim-truyen"
                | "danh-sach"
                | "danh-muc"
                | "fenlei"
                | "leibie"
                | "theme"
                | "themes"
                | "genero"
                | "generos"
                | "categorie"
                | "kategori"
                | "label"
                | "magazine"
                | "collection"
                | "author"
                | "authors"
                | "artist"
                | "artists"
                | "tac-gia"
                | "nhom-dich"
                | "group"
                | "scanlator"
                | "ranking"
                | "rankings"
                | "xep-hang"
                | "browse"
                | "list"
                | "status"
                | "year"
                | "type"
                | "sort"
        )
    })
}

#[must_use]
pub fn diagnostic_from_error(
    err: &ScrapeError,
    submitted_url: &str,
    resolved_url: Option<&Url>,
    url_kind: UrlKind,
    website: Option<&str>,
    adapter: Option<&str>,
    stage: &str,
) -> RecognitionDiagnostic {
    let (status, effective_kind, http_status, suggested_action) =
        classify_error_fields(err, url_kind, adapter);

    let redacted_submitted = redact_url_for_diagnostics(submitted_url);
    let redacted_resolved = resolved_url.map(|u| redact_url_for_diagnostics(u.as_str()));

    let mut report = SourceDiagnosticReport::start(
        &redacted_submitted,
        effective_kind,
        website.map(str::to_owned),
    );
    report.final_url.clone_from(&redacted_resolved);
    report.http_status = http_status;
    report.adapter_name = adapter.map(str::to_owned);
    if let Some(a) = adapter {
        report.selected_strategy = Some(if a == "generic_headless" {
            ExtractionStrategyKind::BrowserRendering
        } else if a == "generic" {
            ExtractionStrategyKind::NativeHtml
        } else {
            ExtractionStrategyKind::SiteAdapter
        });
    }
    if let Some(detail) = err.classified_detail() {
        report.evidence.clone_from(&detail.evidence);
    } else {
        report.evidence.push(err.to_string());
    }
    let browser_avail = if matches!(
        err,
        ScrapeError::InvalidUrl(_) | ScrapeError::DisallowedHost(_)
    ) {
        BrowserFallbackAvailability::Unavailable
    } else {
        BrowserFallbackAvailability::Available
    };
    report.apply_failure(err.error_code(), stage, browser_avail);

    RecognitionDiagnostic {
        status,
        url_kind: effective_kind,
        website: website.map(str::to_owned),
        adapter: adapter.map(str::to_owned),
        submitted_url: redacted_submitted,
        resolved_url: redacted_resolved,
        stage: stage.to_owned(),
        http_status,
        detail: err.to_string(),
        suggested_action,
        confidence: report.detection_confidence,
        report: Some(report),
        timestamp_unix: now_unix_secs(),
    }
}

#[expect(
    clippy::too_many_lines,
    reason = "maps every ScrapeError variant to a structured recognition status"
)]
fn classify_error_fields(
    err: &ScrapeError,
    url_kind: UrlKind,
    adapter: Option<&str>,
) -> (RecognitionStatus, UrlKind, Option<u16>, Option<String>) {
    match err {
        ScrapeError::Classified(boxed) => classify_classified_detail(boxed.code, boxed.status, url_kind, adapter),
        ScrapeError::InvalidUrl(_) | ScrapeError::DisallowedHost(_) => (
            RecognitionStatus::InvalidUrl,
            UrlKind::InvalidUrl,
            None,
            Some("Check the URL format and make sure it points to a public website.".to_owned()),
        ),
        ScrapeError::UnsupportedSource { .. } => (
            RecognitionStatus::UnsupportedWebsite,
            UrlKind::UnsupportedUrl,
            None,
            Some("Verify the link points to a supported manga website or catalog page.".to_owned()),
        ),
        ScrapeError::DnsFailure { .. } => (
            RecognitionStatus::DnsFailure,
            url_kind,
            None,
            Some("Check your DNS connection or try switching the in-app Encrypted DNS (DoH) provider in Settings -> Network.".to_owned()),
        ),
        ScrapeError::TlsFailure { .. } => (
            RecognitionStatus::TlsFailure,
            url_kind,
            None,
            Some("TLS handshake failed or was reset by the network/ISP. Try enabling an in-app Proxy or WARP tunnel in Settings -> Network.".to_owned()),
        ),
        ScrapeError::Timeout { .. } | ScrapeError::Network(_) | ScrapeError::Proxy(_) => (
            RecognitionStatus::NetworkFailure,
            url_kind,
            None,
            Some("Verify internet connectivity, DNS, or proxy configuration and retry.".to_owned()),
        ),
        ScrapeError::RateLimited { retry_after_secs, .. } => (
            RecognitionStatus::RateLimited,
            UrlKind::BlockedOrRestricted,
            Some(429),
            Some(retry_after_secs.map_or_else(
                || "The website rate-limited requests. Wait a moment before retrying.".to_owned(),
                |secs| format!("The website rate-limited requests. Wait about {secs}s before retrying."),
            )),
        ),
        ScrapeError::AccessRestricted { status, .. } => (
            RecognitionStatus::AccessRestricted,
            UrlKind::BlockedOrRestricted,
            Some(*status),
            Some("This website explicitly restricts automated access to this resource.".to_owned()),
        ),
        ScrapeError::Blocked { .. } => (
            RecognitionStatus::VerificationRequired,
            UrlKind::BlockedOrRestricted,
            Some(403),
            Some("This website requires interactive human verification before access.".to_owned()),
        ),
        ScrapeError::ContentProtected { .. } => (
            RecognitionStatus::ContentProtected,
            UrlKind::BlockedOrRestricted,
            None,
            Some("This chapter uses browser-only display protection. Open it directly in your external browser.".to_owned()),
        ),
        ScrapeError::ApiFailure { status, .. } => (
            RecognitionStatus::ApiFailure,
            url_kind,
            *status,
            Some("The website's API returned an error or changed schema. Retry later or check diagnostics.".to_owned()),
        ),
        ScrapeError::HttpStatus { status, .. } => (
            RecognitionStatus::HttpError,
            url_kind,
            Some(*status),
            Some(format!("The website returned HTTP {status}. Verify the page exists and is publicly accessible.")),
        ),
        ScrapeError::MissingMetadata { .. } => (
            RecognitionStatus::MissingMetadata,
            url_kind,
            None,
            Some("The page was reached, but required manga metadata could not be extracted.".to_owned()),
        ),
        ScrapeError::MissingImages { .. } | ScrapeError::InvalidImageFormat { .. } => (
            RecognitionStatus::ImageExtractionFailure,
            url_kind,
            None,
            Some("No readable chapter page images were exposed by this page.".to_owned()),
        ),
        ScrapeError::Cancelled => (
            RecognitionStatus::Cancelled,
            url_kind,
            None,
            Some("Request was cancelled before completion.".to_owned()),
        ),
        ScrapeError::NotRecognized { .. }
        | ScrapeError::CorruptedData { .. }
        | ScrapeError::Headless(_) => {
            let st = if adapter.is_some_and(|a| a != "generic") {
                RecognitionStatus::WebsiteSupportedButPageUnrecognized
            } else {
                RecognitionStatus::ParsingFailure
            };
            (
                st,
                url_kind,
                None,
                Some("Try opening the website's catalog or an individual manga detail page.".to_owned()),
            )
        }
    }
}

fn classify_classified_detail(
    code: SourceErrorCode,
    status_opt: Option<u16>,
    url_kind: UrlKind,
    adapter: Option<&str>,
) -> (RecognitionStatus, UrlKind, Option<u16>, Option<String>) {
    let desc = describe_error_code(code);
    let status = status_for_error_code(code, adapter);
    let kind = match code {
        SourceErrorCode::LoginRequired | SourceErrorCode::SessionExpired => UrlKind::LoginPage,
        SourceErrorCode::VerificationRequired => UrlKind::VerificationPage,
        SourceErrorCode::PaywallOrSubscriptionRequired => UrlKind::PaywallPage,
        SourceErrorCode::NotAComicPage => UrlKind::NotAComicPage,
        SourceErrorCode::InvalidUrl => UrlKind::InvalidUrl,
        SourceErrorCode::UnsupportedWebsite => UrlKind::UnsupportedUrl,
        SourceErrorCode::AccessDenied
        | SourceErrorCode::GeoRestriction
        | SourceErrorCode::DrmProtectedContent
        | SourceErrorCode::ExtractionNotPermitted => UrlKind::BlockedOrRestricted,
        _ => url_kind,
    };
    (
        status,
        kind,
        status_opt,
        Some(desc.suggested_action_en.to_owned()),
    )
}

fn status_for_error_code(code: SourceErrorCode, adapter: Option<&str>) -> RecognitionStatus {
    match code {
        SourceErrorCode::InvalidUrl => RecognitionStatus::InvalidUrl,
        SourceErrorCode::UnsupportedWebsite => RecognitionStatus::UnsupportedWebsite,
        SourceErrorCode::NotAComicPage
        | SourceErrorCode::SourceDetectionFailed
        | SourceErrorCode::AdapterOutdated
        | SourceErrorCode::AdapterExecutionFailed
        | SourceErrorCode::UnsupportedApiFormat => {
            if adapter.is_some_and(|a| a != "generic" && a != "generic_headless") {
                RecognitionStatus::WebsiteSupportedButPageUnrecognized
            } else {
                RecognitionStatus::ParsingFailure
            }
        }
        SourceErrorCode::ChapterNotFound | SourceErrorCode::ServerError => {
            RecognitionStatus::HttpError
        }
        SourceErrorCode::ChapterContentNotLoaded
        | SourceErrorCode::JavascriptRenderRequired
        | SourceErrorCode::BrowserEngineUnavailable
        | SourceErrorCode::UnsupportedImageFormat
        | SourceErrorCode::ImageDecodeFailed
        | SourceErrorCode::ImageRequestFailed
        | SourceErrorCode::ImageSourceChanged => RecognitionStatus::ImageExtractionFailure,
        SourceErrorCode::LoginRequired
        | SourceErrorCode::SessionExpired
        | SourceErrorCode::AccessDenied
        | SourceErrorCode::GeoRestriction
        | SourceErrorCode::PaywallOrSubscriptionRequired
        | SourceErrorCode::ExtractionNotPermitted => RecognitionStatus::AccessRestricted,
        SourceErrorCode::VerificationRequired => RecognitionStatus::VerificationRequired,
        SourceErrorCode::DrmProtectedContent => RecognitionStatus::ContentProtected,
        SourceErrorCode::RateLimited => RecognitionStatus::RateLimited,
        SourceErrorCode::RequestCancelled => RecognitionStatus::Cancelled,
        SourceErrorCode::NetworkTimeout | SourceErrorCode::UnknownSourceError => {
            RecognitionStatus::NetworkFailure
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn classifies_spa_hash_routes_and_expanded_catalog_paths() {
        let ch = classify_url_pre_fetch("https://spa.example/#/manga/sky-blade/chapter-2")
            .expect("valid spa chapter url");
        assert_eq!(ch.url_kind, UrlKind::ChapterPage);

        let detail = classify_url_pre_fetch("https://spa.example/#/manga/sky-blade")
            .expect("valid spa detail url");
        assert_eq!(detail.url_kind, UrlKind::MangaDetail);

        for catalog_url in [
            "https://spa.example/#/browse",
            "https://site.example/browse",
            "https://site.example/ranking/weekly",
            "https://site.example/trending",
            "https://site.example/updates",
            "https://site.example/completed",
            "https://site.example/author/creator-a",
        ] {
            let pre = classify_url_pre_fetch(catalog_url).expect("valid catalog url");
            assert_eq!(
                pre.url_kind,
                UrlKind::CatalogPage,
                "expected CatalogPage for {catalog_url}"
            );
        }
    }
}
