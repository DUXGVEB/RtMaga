use std::collections::HashSet;
use std::io::Cursor;
use std::sync::OnceLock;
use std::time::Duration;

use image::codecs::jpeg::JpegEncoder;
use image::imageops::FilterType;
use image::{DynamicImage, ExtendedColorType, ImageReader};
use regex::Regex;
use reqwest::Client;
use reqwest::header::{ACCEPT, REFERER, USER_AGENT};
use unicode_normalization::UnicodeNormalization;
use url::Url;

use crate::http::{CancellationToken, validate_public_http_url};
use crate::resolver::{DetectedImageFormat, inspect_image_bytes};
use crate::url_manga::UA;
use crate::url_manga::rating_sources::{
    ANILIST_GRAPHQL_ENDPOINT, AniListCoverCandidate, AniListError, AniListRateLimiter,
    search_anilist_manga_covers, shared_anilist_limiter,
};

pub const COVER_PREVIEW_WIDTH: u32 = 360;
pub const ANILIST_MIN_WIDTH: u32 = 400;
pub const NOT_FOUND_RETRY_SECS: i64 = 7 * 86_400;

const PREVIEW_DOWNSCALE_MIN_WIDTH: u32 = 1080;
const PREVIEW_JPEG_QUALITY: u8 = 70;
const MAX_COVER_DOWNLOAD_BYTES: usize = 15 * 1024 * 1024;
const MAX_ANILIST_TITLE_QUERIES: usize = 4;
const COVER_DOWNLOAD_TIMEOUT: Duration = Duration::from_secs(12);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub enum CoverKind {
    Compressed,
    Original,
}

#[derive(Debug, Clone)]
pub struct CoverOutput {
    pub kind: CoverKind,
    pub bytes: Vec<u8>,
    pub content_type: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub enum AniListMatchOutcome<'a> {
    Matched(&'a AniListCoverCandidate),
    NoMatch,
    Ambiguous,
}

#[derive(Debug, Clone)]
pub struct CoverResolveRequest {
    pub series_url: String,
    pub site: String,
    pub titles: Vec<String>,
    pub source_cover_url: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub enum ResolvedCoverOrigin {
    AniList,
    UrlImage,
}

#[derive(Debug, Clone)]
pub struct ResolvedCoverImage {
    pub origin: ResolvedCoverOrigin,
    pub source_url: String,
    pub bytes: Vec<u8>,
    pub content_type: String,
    pub ext: &'static str,
    pub width: u32,
    pub height: u32,
}

#[derive(Debug, Clone)]
#[non_exhaustive]
pub enum CoverResolveOutcome {
    Resolved(ResolvedCoverImage),
    NotFound,
    NetworkError,
    SkippedOffline,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub enum CoverUrlPolicy {
    PublicOnly,
    AllowLocalhostForTest,
}

#[derive(Debug)]
enum CoverFetchResult {
    Ok(ResolvedCoverImage),
    NotFoundOrInvalid,
    NetworkError,
    Cancelled,
}

fn is_passthrough_mime(content_type: &str) -> bool {
    matches!(
        content_type.trim().to_ascii_lowercase().as_str(),
        "image/gif" | "image/svg+xml" | "image/x-icon" | "image/vnd.microsoft.icon"
    )
}

fn dims(bytes: &[u8]) -> Result<(u32, u32), String> {
    let reader = ImageReader::new(Cursor::new(bytes))
        .with_guessed_format()
        .map_err(|e| e.to_string())?;
    let (w, h) = reader.into_dimensions().map_err(|e| e.to_string())?;
    if w == 0 || h == 0 {
        return Err("image has zero dimensions".to_owned());
    }
    Ok((w, h))
}

fn decode(bytes: &[u8]) -> Result<DynamicImage, String> {
    ImageReader::new(Cursor::new(bytes))
        .with_guessed_format()
        .map_err(|e| e.to_string())?
        .decode()
        .map_err(|e| e.to_string())
}

fn downscale_width(img: &DynamicImage, target_w: u32) -> DynamicImage {
    if target_w == 0 || target_w >= img.width() {
        return img.clone();
    }
    let h_u64 = (u64::from(img.height()) * u64::from(target_w)) / u64::from(img.width().max(1));
    let h = u32::try_from(h_u64.max(1)).unwrap_or(1);
    img.resize_exact(target_w, h, FilterType::Triangle)
}

fn encode_jpeg(img: &DynamicImage, quality: u8) -> Result<Vec<u8>, String> {
    let rgb = img.to_rgb8();
    let mut out = Vec::new();
    JpegEncoder::new_with_quality(&mut out, quality)
        .encode(
            rgb.as_raw(),
            rgb.width(),
            rgb.height(),
            ExtendedColorType::Rgb8,
        )
        .map_err(|e| e.to_string())?;
    Ok(out)
}

pub fn make_preview(bytes: &[u8], declared_content_type: &str) -> Result<CoverOutput, String> {
    let canonical_mime = declared_content_type.trim().to_owned();
    if is_passthrough_mime(&canonical_mime) {
        return Ok(CoverOutput {
            kind: CoverKind::Original,
            bytes: bytes.to_vec(),
            content_type: canonical_mime,
        });
    }
    let (w, h) = dims(bytes)?;
    if w < PREVIEW_DOWNSCALE_MIN_WIDTH || u64::from(w).saturating_mul(u64::from(h)) > 40_000_000 {
        return Ok(CoverOutput {
            kind: CoverKind::Original,
            bytes: bytes.to_vec(),
            content_type: canonical_mime,
        });
    }
    let img = decode(bytes)?;
    let encoded = encode_jpeg(
        &downscale_width(&img, COVER_PREVIEW_WIDTH),
        PREVIEW_JPEG_QUALITY,
    )?;
    Ok(CoverOutput {
        kind: CoverKind::Compressed,
        bytes: encoded,
        content_type: "image/jpeg".to_owned(),
    })
}

fn strip_cover_title_noise(raw: &str) -> String {
    static LEAD_NOISE: OnceLock<Regex> = OnceLock::new();
    let trimmed = raw.trim();
    let re = LEAD_NOISE.get_or_init(|| {
        Regex::new(r"(?i)^(?:đọc truyện tranh|đọc truyện|doc truyen tranh|doc truyen|truyện tranh|truyen tranh|truyện|truyen|อ่านมังงะ\s*เรื่อง|อ่านมังงะ|อ่านการ์ตูน|read|manga)\s+")
            .expect("valid static title noise regex")
    });
    let stripped = re.replace(trimmed, "").trim().to_owned();
    if stripped.chars().count() >= 2 {
        stripped
    } else {
        trimmed.to_owned()
    }
}

pub fn normalize_cover_title(raw: &str) -> String {
    let folded: String = raw
        .nfkc()
        .map(|ch| match ch {
            '\u{2018}' | '\u{2019}' | '\u{02BC}' | '\u{FF07}' => '\'',
            '\u{201C}' | '\u{201D}' => '"',
            '\u{2010}'..='\u{2015}' | '\u{2212}' => '-',
            other => other,
        })
        .collect();
    folded
        .to_lowercase()
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
}

fn canonical_cover_title_key(raw: &str) -> String {
    normalize_cover_title(raw)
        .chars()
        .filter(|ch| ch.is_alphanumeric())
        .collect()
}

fn match_unique_candidate<'a, F>(
    candidates: &'a [AniListCoverCandidate],
    predicate: F,
) -> AniListMatchOutcome<'a>
where
    F: Fn(&AniListCoverCandidate) -> bool,
{
    let mut matched: Option<&'a AniListCoverCandidate> = None;
    let mut seen_ids = HashSet::new();
    for cand in candidates {
        if !seen_ids.insert(cand.id) {
            continue;
        }
        if predicate(cand) {
            if matched.is_some() {
                return AniListMatchOutcome::Ambiguous;
            }
            matched = Some(cand);
        }
    }
    match matched {
        Some(cand) => AniListMatchOutcome::Matched(cand),
        None => AniListMatchOutcome::NoMatch,
    }
}

pub fn select_exact_anilist_match<'a>(
    series_titles: &[String],
    candidates: &'a [AniListCoverCandidate],
) -> AniListMatchOutcome<'a> {
    let mut wanted_exact = HashSet::new();
    let mut wanted_canon = HashSet::new();
    for raw in series_titles {
        for variant in [raw.as_str(), &strip_cover_title_noise(raw)] {
            let exact = normalize_cover_title(variant);
            if !exact.is_empty() {
                wanted_exact.insert(exact);
            }
            let canon = canonical_cover_title_key(variant);
            if !canon.is_empty() {
                wanted_canon.insert(canon);
            }
        }
    }
    if wanted_exact.is_empty() && wanted_canon.is_empty() {
        return AniListMatchOutcome::NoMatch;
    }
    let exact_outcome = match_unique_candidate(candidates, |cand| {
        cand.titles.iter().any(|t| {
            let norm = normalize_cover_title(t);
            !norm.is_empty() && wanted_exact.contains(&norm)
        })
    });
    if exact_outcome != AniListMatchOutcome::NoMatch {
        return exact_outcome;
    }
    match_unique_candidate(candidates, |cand| {
        cand.titles.iter().any(|t| {
            let canon = canonical_cover_title_key(t);
            !canon.is_empty() && wanted_canon.contains(&canon)
        })
    })
}

pub fn is_offline_series(series_url: &str, site: &str) -> bool {
    let site_low = site.trim().to_ascii_lowercase();
    if site_low.starts_with("local:") {
        return true;
    }
    let trimmed = series_url.trim();
    if trimmed.is_empty()
        || trimmed.starts_with("offline-manga://")
        || trimmed.starts_with("local-comic://")
    {
        return true;
    }
    match Url::parse(trimmed) {
        Ok(parsed) => {
            !matches!(parsed.scheme(), "http" | "https")
                || parsed
                    .host_str()
                    .is_some_and(|h| h.eq_ignore_ascii_case("local.comic"))
        }
        Err(_) => true,
    }
}

fn extension_for_format(format: DetectedImageFormat) -> &'static str {
    match format {
        DetectedImageFormat::Png => "png",
        DetectedImageFormat::Webp => "webp",
        DetectedImageFormat::Gif => "gif",
        DetectedImageFormat::Avif => "avif",
        DetectedImageFormat::Bmp => "bmp",
        DetectedImageFormat::Jpeg => "jpg",
    }
}

fn collect_search_queries(titles: &[String]) -> Vec<String> {
    let mut seen = HashSet::new();
    let mut queries = Vec::new();
    for raw in titles {
        let cleaned = strip_cover_title_noise(raw);
        let trimmed = cleaned.trim();
        let key = canonical_cover_title_key(trimmed);
        if trimmed.is_empty() || key.is_empty() || !seen.insert(key) {
            continue;
        }
        queries.push(trimmed.to_owned());
        if queries.len() >= MAX_ANILIST_TITLE_QUERIES {
            break;
        }
    }
    queries
}

async fn download_cover_candidate(
    client: &Client,
    raw_url: &str,
    referer: Option<&str>,
    origin: ResolvedCoverOrigin,
    url_policy: CoverUrlPolicy,
    cancel: &CancellationToken,
) -> CoverFetchResult {
    if cancel.is_cancelled() {
        return CoverFetchResult::Cancelled;
    }
    let trimmed = raw_url.trim();
    let Ok(parsed) = Url::parse(trimmed) else {
        return CoverFetchResult::NotFoundOrInvalid;
    };
    if !matches!(parsed.scheme(), "http" | "https") {
        return CoverFetchResult::NotFoundOrInvalid;
    }
    if url_policy == CoverUrlPolicy::PublicOnly && validate_public_http_url(&parsed).is_err() {
        return CoverFetchResult::NotFoundOrInvalid;
    }
    let mut req = client
        .get(parsed.as_str())
        .header(USER_AGENT, UA)
        .header(ACCEPT, "image/avif,image/webp,image/*,*/*;q=0.8")
        .timeout(COVER_DOWNLOAD_TIMEOUT);
    if let Some(rf) = referer.map(str::trim).filter(|s| !s.is_empty()) {
        req = req.header(REFERER, rf);
    }
    let resp = tokio::select! {
        biased;
        () = cancel.cancelled() => return CoverFetchResult::Cancelled,
        res = req.send() => match res {
            Ok(r) => r,
            Err(_) => return CoverFetchResult::NetworkError,
        },
    };
    let status = resp.status();
    if status.as_u16() == 429 || status.is_server_error() || status.as_u16() == 408 {
        return CoverFetchResult::NetworkError;
    }
    if !status.is_success() {
        return CoverFetchResult::NotFoundOrInvalid;
    }
    if resp
        .content_length()
        .is_some_and(|len| len > u64::try_from(MAX_COVER_DOWNLOAD_BYTES).unwrap_or(u64::MAX))
    {
        return CoverFetchResult::NotFoundOrInvalid;
    }
    let bytes = tokio::select! {
        biased;
        () = cancel.cancelled() => return CoverFetchResult::Cancelled,
        res = resp.bytes() => match res {
            Ok(b) => b,
            Err(_) => return CoverFetchResult::NetworkError,
        },
    };
    if bytes.is_empty() || bytes.len() > MAX_COVER_DOWNLOAD_BYTES {
        return CoverFetchResult::NotFoundOrInvalid;
    }
    let Ok(info) = inspect_image_bytes(&bytes) else {
        return CoverFetchResult::NotFoundOrInvalid;
    };
    if info.width == 0 || info.height == 0 {
        return CoverFetchResult::NotFoundOrInvalid;
    }
    CoverFetchResult::Ok(ResolvedCoverImage {
        origin,
        source_url: parsed.to_string(),
        bytes: bytes.to_vec(),
        content_type: info.format.mime_type().to_owned(),
        ext: extension_for_format(info.format),
        width: info.width,
        height: info.height,
    })
}

async fn lookup_anilist_cover_url(
    client: &Client,
    anilist_endpoint: &str,
    titles: &[String],
    limiter: &AniListRateLimiter,
    cancel: &CancellationToken,
) -> (Option<String>, bool, bool) {
    let queries = collect_search_queries(titles);
    let mut had_network_error = false;
    for query in queries {
        if cancel.is_cancelled() {
            return (None, true, true);
        }
        match search_anilist_manga_covers(client, anilist_endpoint, &query, limiter, cancel).await {
            Ok(candidates) => match select_exact_anilist_match(titles, &candidates) {
                AniListMatchOutcome::Matched(cand) => {
                    return (cand.cover_extra_large.clone(), false, false);
                }
                AniListMatchOutcome::Ambiguous => {
                    return (None, false, false);
                }
                AniListMatchOutcome::NoMatch => {}
            },
            Err(AniListError::Cancelled) => return (None, true, true),
            Err(
                AniListError::Network(_) | AniListError::HttpStatus(_) | AniListError::Parse(_),
            ) => {
                had_network_error = true;
                break;
            }
        }
    }
    (None, had_network_error, false)
}

fn pick_larger_cover(
    anilist_small: Option<ResolvedCoverImage>,
    url_image: Option<ResolvedCoverImage>,
) -> Option<ResolvedCoverImage> {
    match (anilist_small, url_image) {
        (Some(ani), Some(url_img)) => {
            let ani_pixels = u64::from(ani.width).saturating_mul(u64::from(ani.height));
            let url_pixels = u64::from(url_img.width).saturating_mul(u64::from(url_img.height));
            if url_pixels > ani_pixels {
                Some(url_img)
            } else {
                Some(ani)
            }
        }
        (Some(ani), None) => Some(ani),
        (None, Some(url_img)) => Some(url_img),
        (None, None) => None,
    }
}

pub async fn resolve_series_cover_with(
    client: &Client,
    req: &CoverResolveRequest,
    anilist_endpoint: &str,
    limiter: &AniListRateLimiter,
    url_policy: CoverUrlPolicy,
    cancel: &CancellationToken,
) -> CoverResolveOutcome {
    if is_offline_series(&req.series_url, &req.site) {
        return CoverResolveOutcome::SkippedOffline;
    }

    let (anilist_url, mut anilist_net_err, cancelled) =
        lookup_anilist_cover_url(client, anilist_endpoint, &req.titles, limiter, cancel).await;
    if cancelled {
        return CoverResolveOutcome::NetworkError;
    }

    let mut anilist_small: Option<ResolvedCoverImage> = None;
    if let Some(ani_url) = anilist_url {
        match download_cover_candidate(
            client,
            &ani_url,
            None,
            ResolvedCoverOrigin::AniList,
            url_policy,
            cancel,
        )
        .await
        {
            CoverFetchResult::Ok(img) => {
                if img.width >= ANILIST_MIN_WIDTH {
                    return CoverResolveOutcome::Resolved(img);
                }
                anilist_small = Some(img);
            }
            CoverFetchResult::NetworkError => {
                anilist_net_err = true;
            }
            CoverFetchResult::Cancelled => {
                return CoverResolveOutcome::NetworkError;
            }
            CoverFetchResult::NotFoundOrInvalid => {}
        }
    }

    let mut url_net_err = false;
    let mut url_image: Option<ResolvedCoverImage> = None;
    if let Some(raw_url) = req
        .source_cover_url
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
        match download_cover_candidate(
            client,
            raw_url,
            Some(&req.series_url),
            ResolvedCoverOrigin::UrlImage,
            url_policy,
            cancel,
        )
        .await
        {
            CoverFetchResult::Ok(img) => {
                url_image = Some(img);
            }
            CoverFetchResult::NetworkError => {
                url_net_err = true;
            }
            CoverFetchResult::Cancelled => {
                return CoverResolveOutcome::NetworkError;
            }
            CoverFetchResult::NotFoundOrInvalid => {}
        }
    }

    if let Some(chosen) = pick_larger_cover(anilist_small, url_image) {
        return CoverResolveOutcome::Resolved(chosen);
    }
    if anilist_net_err || url_net_err {
        CoverResolveOutcome::NetworkError
    } else {
        CoverResolveOutcome::NotFound
    }
}

pub async fn resolve_anilist_upgrade_with(
    client: &Client,
    req: &CoverResolveRequest,
    existing_dims: (u32, u32),
    anilist_endpoint: &str,
    limiter: &AniListRateLimiter,
    url_policy: CoverUrlPolicy,
    cancel: &CancellationToken,
) -> CoverResolveOutcome {
    if is_offline_series(&req.series_url, &req.site) {
        return CoverResolveOutcome::SkippedOffline;
    }

    let (anilist_url, anilist_net_err, cancelled) =
        lookup_anilist_cover_url(client, anilist_endpoint, &req.titles, limiter, cancel).await;
    if cancelled {
        return CoverResolveOutcome::NetworkError;
    }

    if let Some(ani_url) = anilist_url {
        match download_cover_candidate(
            client,
            &ani_url,
            None,
            ResolvedCoverOrigin::AniList,
            url_policy,
            cancel,
        )
        .await
        {
            CoverFetchResult::Ok(img) => {
                let ani_pixels = u64::from(img.width).saturating_mul(u64::from(img.height));
                let cur_pixels =
                    u64::from(existing_dims.0).saturating_mul(u64::from(existing_dims.1));
                if ani_pixels > cur_pixels {
                    return CoverResolveOutcome::Resolved(img);
                }
                return CoverResolveOutcome::NotFound;
            }
            CoverFetchResult::NetworkError | CoverFetchResult::Cancelled => {
                return CoverResolveOutcome::NetworkError;
            }
            CoverFetchResult::NotFoundOrInvalid => {
                return CoverResolveOutcome::NotFound;
            }
        }
    }

    if anilist_net_err {
        CoverResolveOutcome::NetworkError
    } else {
        CoverResolveOutcome::NotFound
    }
}

pub async fn resolve_series_cover(
    client: &Client,
    req: &CoverResolveRequest,
    cancel: &CancellationToken,
) -> CoverResolveOutcome {
    resolve_series_cover_with(
        client,
        req,
        ANILIST_GRAPHQL_ENDPOINT,
        shared_anilist_limiter(),
        CoverUrlPolicy::PublicOnly,
        cancel,
    )
    .await
}

#[cfg(test)]
mod tests {
    use std::collections::HashMap;
    use std::sync::Arc;
    use std::sync::atomic::{AtomicUsize, Ordering};

    use image::{ImageBuffer, Rgb};
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    use tokio::net::TcpListener;
    use tokio::sync::Mutex;

    use super::*;

    fn make_png(w: u32, h: u32) -> Vec<u8> {
        let img: ImageBuffer<Rgb<u8>, Vec<u8>> = ImageBuffer::from_fn(w, h, |x, y| {
            Rgb([
                u8::try_from(x % 256).unwrap_or(0),
                u8::try_from(y % 256).unwrap_or(0),
                128,
            ])
        });
        let mut out = Vec::new();
        DynamicImage::ImageRgb8(img)
            .write_to(&mut Cursor::new(&mut out), image::ImageFormat::Png)
            .expect("encode test png");
        out
    }

    #[derive(Clone)]
    struct MockReply {
        status: u16,
        content_type: &'static str,
        extra_headers: Vec<(&'static str, String)>,
        body: Vec<u8>,
    }

    struct MockServer {
        base_url: String,
        hits: Arc<Mutex<HashMap<String, usize>>>,
        handle: tokio::task::JoinHandle<()>,
    }

    impl MockServer {
        async fn start<F>(handler: F) -> Self
        where
            F: Fn(&str, usize) -> MockReply + Send + Sync + 'static,
        {
            let listener = TcpListener::bind("127.0.0.1:0")
                .await
                .expect("bind mock server");
            let addr = listener.local_addr().expect("local addr");
            let hits: Arc<Mutex<HashMap<String, usize>>> = Arc::new(Mutex::new(HashMap::new()));
            let hits_clone = Arc::clone(&hits);
            let handler = Arc::new(handler);
            let handle = tokio::spawn(async move {
                while let Ok((mut stream, _)) = listener.accept().await {
                    let hits_inner = Arc::clone(&hits_clone);
                    let handler_inner = Arc::clone(&handler);
                    tokio::spawn(async move {
                        let mut buf = vec![0_u8; 8192];
                        let n = stream.read(&mut buf).await.unwrap_or(0);
                        let req_str = String::from_utf8_lossy(&buf[..n]);
                        let path = req_str
                            .lines()
                            .next()
                            .and_then(|line| line.split_whitespace().nth(1))
                            .unwrap_or("/")
                            .to_owned();
                        let count = {
                            let mut guard = hits_inner.lock().await;
                            let entry = guard.entry(path.clone()).or_insert(0);
                            *entry += 1;
                            *entry
                        };
                        let reply = handler_inner(&path, count);
                        let reason = match reply.status {
                            200 => "OK",
                            404 => "Not Found",
                            429 => "Too Many Requests",
                            500 => "Internal Server Error",
                            _ => "Status",
                        };
                        let mut head = format!(
                            "HTTP/1.1 {} {reason}\r\nContent-Type: {}\r\nContent-Length: {}\r\nConnection: close\r\n",
                            reply.status,
                            reply.content_type,
                            reply.body.len()
                        );
                        for (k, v) in reply.extra_headers {
                            use std::fmt::Write as _;
                            let _ = write!(head, "{k}: {v}\r\n");
                        }
                        head.push_str("\r\n");
                        let _ = stream.write_all(head.as_bytes()).await;
                        let _ = stream.write_all(&reply.body).await;
                    });
                }
            });
            Self {
                base_url: format!("http://{addr}"),
                hits,
                handle,
            }
        }

        async fn hit_count(&self, path: &str) -> usize {
            self.hits.lock().await.get(path).copied().unwrap_or(0)
        }
    }

    impl Drop for MockServer {
        fn drop(&mut self) {
            self.handle.abort();
        }
    }

    fn json_ok(body: String) -> MockReply {
        MockReply {
            status: 200,
            content_type: "application/json",
            extra_headers: Vec::new(),
            body: body.into_bytes(),
        }
    }

    fn png_ok(bytes: Vec<u8>) -> MockReply {
        MockReply {
            status: 200,
            content_type: "image/png",
            extra_headers: Vec::new(),
            body: bytes,
        }
    }

    #[test]
    fn large_cover_compresses_preview_and_never_enlarges_small() {
        let large = make_png(1200, 1600);
        let preview = make_preview(&large, "image/png").expect("preview");
        assert_eq!(
            preview.kind,
            CoverKind::Compressed,
            "large cover downscales"
        );
        assert_eq!(preview.content_type, "image/jpeg", "preview uses jpeg");
        let (pw, ph) = dims(&preview.bytes).expect("preview dims");
        assert_eq!(pw, 360, "preview width matches COVER_PREVIEW_WIDTH");
        assert_eq!(ph, 480, "preview preserves aspect ratio");

        let small = make_png(300, 420);
        let small_preview = make_preview(&small, "image/png").expect("small preview");
        assert_eq!(
            small_preview.kind,
            CoverKind::Original,
            "small cover is never enlarged"
        );
        assert_eq!(small_preview.bytes, small, "small cover bytes stay intact");
    }

    #[test]
    fn passthrough_svg_and_gif_untouched() {
        let svg = b"<svg xmlns=\"http://www.w3.org/2000/svg\"></svg>";
        let p = make_preview(svg, "image/svg+xml").expect("svg preview");
        assert_eq!(p.kind, CoverKind::Original, "svg passes through");
        assert_eq!(p.bytes, svg, "svg bytes preserved");

        let gif = b"GIF89a";
        let g = make_preview(gif, "image/gif").expect("gif preview");
        assert_eq!(g.kind, CoverKind::Original, "gif passes through");
        assert_eq!(g.bytes, gif, "gif bytes preserved");
    }

    #[test]
    fn normalize_and_exact_match_rejects_fuzzy_and_ambiguous() {
        assert_eq!(
            normalize_cover_title("  Solo\u{3000}Leveling’s  —  Arc  "),
            "solo leveling's - arc",
            "NFKC, smart punctuation, lowercase, and whitespace collapse apply"
        );

        let cands = vec![AniListCoverCandidate {
            id: 1,
            titles: vec![
                "Star Blade".to_owned(),
                "星刃".to_owned(),
                "Star Blade Zero".to_owned(),
            ],
            cover_extra_large: Some("https://example.com/a.png".to_owned()),
        }];
        assert!(
            matches!(
                select_exact_anilist_match(&["Star Blade Chronicles".to_owned()], &cands),
                AniListMatchOutcome::NoMatch
            ),
            "fuzzy or partial title must not match"
        );
        assert!(
            matches!(
                select_exact_anilist_match(&["星刃".to_owned()], &cands),
                AniListMatchOutcome::Matched(c) if c.id == 1
            ),
            "exact native title must match"
        );

        let ambiguous = vec![
            AniListCoverCandidate {
                id: 10,
                titles: vec!["Twin Title".to_owned()],
                cover_extra_large: Some("https://example.com/10.png".to_owned()),
            },
            AniListCoverCandidate {
                id: 11,
                titles: vec!["twin   title".to_owned()],
                cover_extra_large: Some("https://example.com/11.png".to_owned()),
            },
        ];
        assert_eq!(
            select_exact_anilist_match(&["Twin Title".to_owned()], &ambiguous),
            AniListMatchOutcome::Ambiguous,
            "multiple distinct series with same normalized title must reject"
        );
    }

    #[test]
    fn exact_match_strips_site_noise_and_folds_punctuation_without_fuzzy_matching() {
        let cands = vec![AniListCoverCandidate {
            id: 42,
            titles: vec![
                "Starlight's Oath in the Silver City.".to_owned(),
                "白銀都市の星光の誓い".to_owned(),
            ],
            cover_extra_large: Some("https://example.com/42.png".to_owned()),
        }];
        assert!(
            matches!(
                select_exact_anilist_match(
                    &["Truyện Starlights Oath In The Silver City".to_owned()],
                    &cands
                ),
                AniListMatchOutcome::Matched(c) if c.id == 42
            ),
            "site prefix and apostrophe/period differences must match exact normalized series"
        );
        assert!(
            matches!(
                select_exact_anilist_match(
                    &["Truyện Starlights Oath In The Silver City Chronicles".to_owned()],
                    &cands
                ),
                AniListMatchOutcome::NoMatch
            ),
            "extra word must still be rejected with zero fuzzy matching"
        );
        let queries =
            collect_search_queries(&["Truyện Starlights Oath In The Silver City".to_owned()]);
        assert_eq!(
            queries.first().map(String::as_str),
            Some("Starlights Oath In The Silver City"),
            "AniList search query must strip leading Truyện prefix first"
        );
    }

    #[tokio::test]
    async fn anilist_wide_cover_wins_without_downloading_url_image() {
        let wide_png = make_png(460, 650);
        let url_png = make_png(900, 1200);
        let base_holder = Arc::new(std::sync::OnceLock::<String>::new());
        let base_for_handler = Arc::clone(&base_holder);
        let server = MockServer::start(move |path, _| match path {
            "/graphql" => {
                let b = base_for_handler.get().expect("base url");
                json_ok(format!(
                    r#"{{"data":{{"Page":{{"media":[{{"id":101,"title":{{"romaji":"Skyward Blade","english":null,"native":null}},"synonyms":[],"coverImage":{{"extraLarge":"{b}/ani-wide.png"}}}}]}}}}}}"#
                ))
            }
            "/ani-wide.png" => png_ok(wide_png.clone()),
            "/url-cover.png" => png_ok(url_png.clone()),
            _ => MockReply {
                status: 404,
                content_type: "text/plain",
                extra_headers: Vec::new(),
                body: Vec::new(),
            },
        })
        .await;
        let _ = base_holder.set(server.base_url.clone());

        let client = Client::new();
        let limiter = AniListRateLimiter::new(30, Duration::from_secs(60));
        let req = CoverResolveRequest {
            series_url: "https://example.com/manga/skyward-blade".to_owned(),
            site: "generic:example.com".to_owned(),
            titles: vec!["Skyward Blade".to_owned()],
            source_cover_url: Some(format!("{}/url-cover.png", server.base_url)),
        };
        let outcome = resolve_series_cover_with(
            &client,
            &req,
            &format!("{}/graphql", server.base_url),
            &limiter,
            CoverUrlPolicy::AllowLocalhostForTest,
            &CancellationToken::new(),
        )
        .await;
        match outcome {
            CoverResolveOutcome::Resolved(img) => {
                assert_eq!(img.origin, ResolvedCoverOrigin::AniList, "picks AniList");
                assert_eq!(img.width, 460, "keeps AniList width");
            }
            other => panic!("expected Resolved AniList, got {other:?}"),
        }
        assert_eq!(
            server.hit_count("/url-cover.png").await,
            0,
            "URL image must not be downloaded when AniList width >= 400px"
        );
    }

    #[tokio::test]
    async fn anilist_small_vs_url_larger_picks_url() {
        let ani_png = make_png(300, 420);
        let url_png = make_png(500, 700);
        let base_holder = Arc::new(std::sync::OnceLock::<String>::new());
        let base_for_handler = Arc::clone(&base_holder);
        let server = MockServer::start(move |path, _| match path {
            "/graphql" => {
                let b = base_for_handler.get().expect("base url");
                json_ok(format!(
                    r#"{{"data":{{"Page":{{"media":[{{"id":202,"title":{{"romaji":"Small Ani","english":null,"native":null}},"synonyms":[],"coverImage":{{"extraLarge":"{b}/ani-small.png"}}}}]}}}}}}"#
                ))
            }
            "/ani-small.png" => png_ok(ani_png.clone()),
            "/url-big.png" => png_ok(url_png.clone()),
            _ => MockReply {
                status: 404,
                content_type: "text/plain",
                extra_headers: Vec::new(),
                body: Vec::new(),
            },
        })
        .await;
        let _ = base_holder.set(server.base_url.clone());

        let client = Client::new();
        let limiter = AniListRateLimiter::new(30, Duration::from_secs(60));
        let req = CoverResolveRequest {
            series_url: "https://example.com/manga/small-ani".to_owned(),
            site: "generic:example.com".to_owned(),
            titles: vec!["Small Ani".to_owned()],
            source_cover_url: Some(format!("{}/url-big.png", server.base_url)),
        };
        let outcome = resolve_series_cover_with(
            &client,
            &req,
            &format!("{}/graphql", server.base_url),
            &limiter,
            CoverUrlPolicy::AllowLocalhostForTest,
            &CancellationToken::new(),
        )
        .await;
        match outcome {
            CoverResolveOutcome::Resolved(img) => {
                assert_eq!(img.origin, ResolvedCoverOrigin::UrlImage, "larger URL wins");
                assert_eq!((img.width, img.height), (500, 700), "keeps URL dimensions");
            }
            other => panic!("expected Resolved URL image, got {other:?}"),
        }
    }

    #[tokio::test]
    async fn anilist_small_vs_url_smaller_and_tie_picks_anilist() {
        let ani_png = make_png(300, 400);
        let url_smaller = make_png(250, 350);
        let url_tie = make_png(200, 600);
        let base_holder = Arc::new(std::sync::OnceLock::<String>::new());
        let base_for_handler = Arc::clone(&base_holder);
        let server = MockServer::start(move |path, _| match path {
            "/graphql" => {
                let b = base_for_handler.get().expect("base url");
                json_ok(format!(
                    r#"{{"data":{{"Page":{{"media":[{{"id":303,"title":{{"romaji":"Tiny Duel","english":null,"native":null}},"synonyms":[],"coverImage":{{"extraLarge":"{b}/ani.png"}}}}]}}}}}}"#
                ))
            }
            "/ani.png" => png_ok(ani_png.clone()),
            "/url-smaller.png" => png_ok(url_smaller.clone()),
            "/url-tie.png" => png_ok(url_tie.clone()),
            _ => MockReply {
                status: 404,
                content_type: "text/plain",
                extra_headers: Vec::new(),
                body: Vec::new(),
            },
        })
        .await;
        let _ = base_holder.set(server.base_url.clone());

        let client = Client::new();
        let limiter = AniListRateLimiter::new(30, Duration::from_secs(60));
        for url_path in ["/url-smaller.png", "/url-tie.png"] {
            let req = CoverResolveRequest {
                series_url: "https://example.com/manga/tiny-duel".to_owned(),
                site: "generic:example.com".to_owned(),
                titles: vec!["Tiny Duel".to_owned()],
                source_cover_url: Some(format!("{}{url_path}", server.base_url)),
            };
            let outcome = resolve_series_cover_with(
                &client,
                &req,
                &format!("{}/graphql", server.base_url),
                &limiter,
                CoverUrlPolicy::AllowLocalhostForTest,
                &CancellationToken::new(),
            )
            .await;
            match outcome {
                CoverResolveOutcome::Resolved(img) => {
                    assert_eq!(
                        img.origin,
                        ResolvedCoverOrigin::AniList,
                        "AniList wins when URL has fewer or equal pixels ({url_path})"
                    );
                }
                other => panic!("expected AniList for {url_path}, got {other:?}"),
            }
        }
    }

    #[tokio::test]
    async fn no_match_and_ambiguous_reject_anilist_and_use_url() {
        let ani_png = make_png(600, 900);
        let url_png = make_png(320, 460);
        let base_holder = Arc::new(std::sync::OnceLock::<String>::new());
        let base_for_handler = Arc::clone(&base_holder);
        let server = MockServer::start(move |path, _| match path {
            "/graphql-nomatch" => {
                let b = base_for_handler.get().expect("base url");
                json_ok(format!(
                    r#"{{"data":{{"Page":{{"media":[{{"id":1,"title":{{"romaji":"Unrelated Story","english":null,"native":null}},"synonyms":[],"coverImage":{{"extraLarge":"{b}/ani.png"}}}}]}}}}}}"#
                ))
            }
            "/graphql-ambiguous" => {
                let b = base_for_handler.get().expect("base url");
                json_ok(format!(
                    r#"{{"data":{{"Page":{{"media":[{{"id":1,"title":{{"romaji":"Duplicate Name","english":null,"native":null}},"synonyms":[],"coverImage":{{"extraLarge":"{b}/ani.png"}}}},{{"id":2,"title":{{"romaji":"Duplicate Name","english":null,"native":null}},"synonyms":[],"coverImage":{{"extraLarge":"{b}/ani.png"}}}}]}}}}}}"#
                ))
            }
            "/ani.png" => png_ok(ani_png.clone()),
            "/url.png" => png_ok(url_png.clone()),
            _ => MockReply {
                status: 404,
                content_type: "text/plain",
                extra_headers: Vec::new(),
                body: Vec::new(),
            },
        })
        .await;
        let _ = base_holder.set(server.base_url.clone());

        let client = Client::new();
        let limiter = AniListRateLimiter::new(30, Duration::from_secs(60));

        let no_match_req = CoverResolveRequest {
            series_url: "https://example.com/manga/missing".to_owned(),
            site: "generic:example.com".to_owned(),
            titles: vec!["Duplicate Name".to_owned()],
            source_cover_url: Some(format!("{}/url.png", server.base_url)),
        };
        let r1 = resolve_series_cover_with(
            &client,
            &no_match_req,
            &format!("{}/graphql-nomatch", server.base_url),
            &limiter,
            CoverUrlPolicy::AllowLocalhostForTest,
            &CancellationToken::new(),
        )
        .await;
        assert!(
            matches!(r1, CoverResolveOutcome::Resolved(ref img) if img.origin == ResolvedCoverOrigin::UrlImage),
            "no match must fall back to URL image"
        );

        let r2 = resolve_series_cover_with(
            &client,
            &no_match_req,
            &format!("{}/graphql-ambiguous", server.base_url),
            &limiter,
            CoverUrlPolicy::AllowLocalhostForTest,
            &CancellationToken::new(),
        )
        .await;
        assert!(
            matches!(r2, CoverResolveOutcome::Resolved(ref img) if img.origin == ResolvedCoverOrigin::UrlImage),
            "ambiguous AniList match must reject AniList and fall back to URL image"
        );
        assert_eq!(
            server.hit_count("/ani.png").await,
            0,
            "rejected AniList cover must never be downloaded"
        );
    }

    #[tokio::test]
    async fn anilist_429_waits_retry_after_and_retries_once() {
        let wide_png = make_png(480, 680);
        let attempts = Arc::new(AtomicUsize::new(0));
        let attempts_clone = Arc::clone(&attempts);
        let base_holder = Arc::new(std::sync::OnceLock::<String>::new());
        let base_for_handler = Arc::clone(&base_holder);
        let server = MockServer::start(move |path, _| match path {
            "/graphql" => {
                let n = attempts_clone.fetch_add(1, Ordering::SeqCst);
                if n == 0 {
                    MockReply {
                        status: 429,
                        content_type: "application/json",
                        extra_headers: vec![("Retry-After", "1".to_owned())],
                        body: b"{\"errors\":[{\"status\":429}]}".to_vec(),
                    }
                } else {
                    let b = base_for_handler.get().expect("base url");
                    json_ok(format!(
                        r#"{{"data":{{"Page":{{"media":[{{"id":429,"title":{{"romaji":"Rate Retry","english":null,"native":null}},"synonyms":[],"coverImage":{{"extraLarge":"{b}/ani-429.png"}}}}]}}}}}}"#
                    ))
                }
            }
            "/ani-429.png" => png_ok(wide_png.clone()),
            _ => MockReply {
                status: 404,
                content_type: "text/plain",
                extra_headers: Vec::new(),
                body: Vec::new(),
            },
        })
        .await;
        let _ = base_holder.set(server.base_url.clone());

        let client = Client::new();
        let limiter = AniListRateLimiter::new(30, Duration::from_secs(60));
        let started = std::time::Instant::now();
        let req = CoverResolveRequest {
            series_url: "https://example.com/manga/rate-retry".to_owned(),
            site: "generic:example.com".to_owned(),
            titles: vec!["Rate Retry".to_owned()],
            source_cover_url: None,
        };
        let outcome = resolve_series_cover_with(
            &client,
            &req,
            &format!("{}/graphql", server.base_url),
            &limiter,
            CoverUrlPolicy::AllowLocalhostForTest,
            &CancellationToken::new(),
        )
        .await;
        assert!(
            started.elapsed() >= Duration::from_millis(850),
            "429 handler must wait for Retry-After before retrying"
        );
        assert_eq!(
            attempts.load(Ordering::SeqCst),
            2,
            "429 must retry exactly once"
        );
        assert!(
            matches!(outcome, CoverResolveOutcome::Resolved(ref img) if img.origin == ResolvedCoverOrigin::AniList),
            "retry after 429 must succeed with AniList cover"
        );
    }

    #[tokio::test]
    async fn both_fail_distinguishes_not_found_from_network_error() {
        let server = MockServer::start(move |path, _| match path {
            "/graphql-empty" => json_ok(r#"{"data":{"Page":{"media":[]}}}"#.to_owned()),
            "/graphql-500" => MockReply {
                status: 500,
                content_type: "text/plain",
                extra_headers: Vec::new(),
                body: Vec::new(),
            },
            _ => MockReply {
                status: 404,
                content_type: "text/plain",
                extra_headers: Vec::new(),
                body: Vec::new(),
            },
        })
        .await;

        let client = Client::new();
        let limiter = AniListRateLimiter::new(30, Duration::from_secs(60));
        let req = CoverResolveRequest {
            series_url: "https://example.com/manga/both-fail".to_owned(),
            site: "generic:example.com".to_owned(),
            titles: vec!["Missing Everywhere".to_owned()],
            source_cover_url: Some(format!("{}/missing.png", server.base_url)),
        };

        let not_found = resolve_series_cover_with(
            &client,
            &req,
            &format!("{}/graphql-empty", server.base_url),
            &limiter,
            CoverUrlPolicy::AllowLocalhostForTest,
            &CancellationToken::new(),
        )
        .await;
        assert!(
            matches!(not_found, CoverResolveOutcome::NotFound),
            "no AniList match plus 404 URL image must yield NotFound"
        );

        let net_err = resolve_series_cover_with(
            &client,
            &req,
            &format!("{}/graphql-500", server.base_url),
            &limiter,
            CoverUrlPolicy::AllowLocalhostForTest,
            &CancellationToken::new(),
        )
        .await;
        assert!(
            matches!(net_err, CoverResolveOutcome::NetworkError),
            "upstream 500 when both fail must yield NetworkError and not save not_found"
        );
    }

    #[tokio::test]
    async fn offline_series_performs_zero_network_lookups() {
        let server = MockServer::start(move |_, _| json_ok("{}".to_owned())).await;
        let client = Client::new();
        let limiter = AniListRateLimiter::new(30, Duration::from_secs(60));
        let req = CoverResolveRequest {
            series_url: "http://local.comic/series/demo".to_owned(),
            site: "local:cbz".to_owned(),
            titles: vec!["Local Archive".to_owned()],
            source_cover_url: Some(format!("{}/cover.png", server.base_url)),
        };
        let outcome = resolve_series_cover_with(
            &client,
            &req,
            &format!("{}/graphql", server.base_url),
            &limiter,
            CoverUrlPolicy::AllowLocalhostForTest,
            &CancellationToken::new(),
        )
        .await;
        assert!(
            matches!(outcome, CoverResolveOutcome::SkippedOffline),
            "offline manga must be skipped without network lookup"
        );
        assert_eq!(
            server.hit_count("/graphql").await,
            0,
            "offline manga must not call AniList"
        );
        assert_eq!(
            server.hit_count("/cover.png").await,
            0,
            "offline manga must not download URL cover"
        );
    }

    #[tokio::test]
    async fn low_res_upgrade_queries_manga_and_oneshot_only_and_refuses_downgrade() {
        let hd_png = make_png(460, 650);
        let tiny_png = make_png(200, 280);
        let captured_query = Arc::new(Mutex::new(String::new()));
        let captured_query_srv = Arc::clone(&captured_query);
        let listener = TcpListener::bind("127.0.0.1:0").await.expect("bind");
        let addr = listener.local_addr().expect("addr");
        let base = format!("http://{addr}");
        let base_srv = base.clone();
        let srv = tokio::spawn(async move {
            while let Ok((mut stream, _)) = listener.accept().await {
                let b = base_srv.clone();
                let hd = hd_png.clone();
                let tiny = tiny_png.clone();
                let cap = Arc::clone(&captured_query_srv);
                tokio::spawn(async move {
                    let mut buf = vec![0_u8; 8192];
                    let n = stream.read(&mut buf).await.unwrap_or(0);
                    let req = String::from_utf8_lossy(&buf[..n]).into_owned();
                    let path = req
                        .lines()
                        .next()
                        .and_then(|line| line.split_whitespace().nth(1))
                        .unwrap_or("/")
                        .to_owned();
                    if path.starts_with("/graphql")
                        && let Some((_, body)) = req.split_once("\r\n\r\n")
                    {
                        *cap.lock().await = body.to_owned();
                    }
                    let reply = match path.as_str() {
                        "/graphql-hd" => json_ok(format!(
                            r#"{{"data":{{"Page":{{"media":[{{"id":701,"title":{{"romaji":"Starlight's Oath.","english":null,"native":null}},"synonyms":[],"coverImage":{{"extraLarge":"{b}/hd.png"}}}}]}}}}}}"#
                        )),
                        "/graphql-tiny" => json_ok(format!(
                            r#"{{"data":{{"Page":{{"media":[{{"id":702,"title":{{"romaji":"Starlight's Oath.","english":null,"native":null}},"synonyms":[],"coverImage":{{"extraLarge":"{b}/tiny.png"}}}}]}}}}}}"#
                        )),
                        "/hd.png" => png_ok(hd),
                        "/tiny.png" => png_ok(tiny),
                        _ => MockReply {
                            status: 404,
                            content_type: "text/plain",
                            extra_headers: Vec::new(),
                            body: Vec::new(),
                        },
                    };
                    let head = format!(
                        "HTTP/1.1 {} OK\r\nContent-Type: {}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                        reply.status,
                        reply.content_type,
                        reply.body.len()
                    );
                    let _ = stream.write_all(head.as_bytes()).await;
                    let _ = stream.write_all(&reply.body).await;
                });
            }
        });

        let client = Client::new();
        let limiter = AniListRateLimiter::new(30, Duration::from_secs(60));
        let req = CoverResolveRequest {
            series_url: "https://example.com/series/starlight-oath".to_owned(),
            site: "generic:example.com".to_owned(),
            titles: vec!["Truyện Starlights Oath".to_owned()],
            source_cover_url: None,
        };

        let upgraded = resolve_anilist_upgrade_with(
            &client,
            &req,
            (262, 349),
            &format!("{base}/graphql-hd"),
            &limiter,
            CoverUrlPolicy::AllowLocalhostForTest,
            &CancellationToken::new(),
        )
        .await;
        assert!(
            matches!(upgraded, CoverResolveOutcome::Resolved(ref img) if img.width == 460 && img.height == 650),
            "larger AniList cover must upgrade existing low-res cover"
        );
        let body = captured_query.lock().await.clone();
        assert!(
            body.contains("type:MANGA,format_in:[MANGA,ONE_SHOT]"),
            "AniList cover query must exclude NOVEL format collisions, got {body}"
        );

        let rejected = resolve_anilist_upgrade_with(
            &client,
            &req,
            (262, 349),
            &format!("{base}/graphql-tiny"),
            &limiter,
            CoverUrlPolicy::AllowLocalhostForTest,
            &CancellationToken::new(),
        )
        .await;
        assert!(
            matches!(rejected, CoverResolveOutcome::NotFound),
            "smaller AniList cover must never downgrade existing cover"
        );

        srv.abort();
    }
}
