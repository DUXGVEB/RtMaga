//! Unified async [`SourceProvider`] trait, canonical brand-agnostic DTOs, SSRF-safe HTTP
//! transport abstraction, and shared payload normalizers across all extension runtimes.

use std::collections::BTreeMap;
use std::time::Duration;

use async_trait::async_trait;
use mangacore::http::validate_public_http_url;
use mangacore::{ChapterAccessState, ProxyConfig};
use reqwest::header::{ACCEPT, HeaderMap, HeaderName, HeaderValue, REFERER, USER_AGENT};
use serde::{Deserialize, Serialize};
use url::Url;

use crate::services::extensions::ExtensionError;

/// Maximum response body accepted from any sandboxed extension HTTP request (8 MiB).
pub(crate) const MAX_RUNTIME_HTTP_RESPONSE_BYTES: usize = 8 * 1024 * 1024;

/// Maximum number of HTTP redirects followed by sandboxed extension HTTP requests.
const MAX_RUNTIME_HTTP_REDIRECTS: usize = 5;

/// Network connect timeout for sandboxed extension HTTP requests.
const RUNTIME_HTTP_CONNECT_TIMEOUT: Duration = Duration::from_secs(8);

/// Total network request timeout for sandboxed extension HTTP requests.
const RUNTIME_HTTP_REQUEST_TIMEOUT: Duration = Duration::from_secs(20);

/// Maximum number of catalog/search items returned in a single page to bound memory usage.
const MAX_CATALOG_ITEMS: usize = 200;

/// Maximum number of chapters returned in a single query to bound memory usage.
const MAX_CHAPTER_ITEMS: usize = 10_000;

/// Maximum number of pages returned in a single chapter query to bound memory usage.
const MAX_PAGE_ITEMS: usize = 1_000;

/// A single catalog or search entry returned by an installed extension.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct ExtensionCatalogItem {
    /// Stable extension-scoped identifier or canonical URL for the title.
    pub id: String,
    /// Canonical title URL or extension resource identifier.
    pub url: String,
    /// Display title.
    pub title: String,
    /// Optional validated HTTP(S) cover image URL.
    pub cover_url: Option<String>,
    /// Optional latest chapter label.
    pub latest_chapter: Option<String>,
    /// Optional publication status label (e.g. `"ongoing"`, `"completed"`).
    pub status: Option<String>,
    /// Optional genre/tag labels.
    #[serde(default)]
    pub genres: Vec<String>,
    /// Optional content age rating (e.g. `"safe"`, `"suggestive"`, `"18+"`).
    pub age_rating: Option<String>,
    /// Optional credited scanlation group or publisher label.
    pub scanlation_group: Option<String>,
}

/// Paginated catalog or search response returned by an installed extension.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct ExtensionCatalogPage {
    /// Ordered entries on this page.
    pub items: Vec<ExtensionCatalogItem>,
    /// 1-based page number.
    pub page: u32,
    /// Whether another page is available.
    pub has_next: bool,
    /// Optional total page count when reported by the extension.
    pub total_pages: Option<u32>,
}

/// Detailed series metadata returned by an installed extension.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct ExtensionMangaDetails {
    /// Stable extension-scoped series identifier.
    pub id: String,
    /// Canonical series URL or extension resource identifier.
    pub url: String,
    /// Primary display title.
    pub title: String,
    /// Alternative or localized titles.
    #[serde(default)]
    pub alt_titles: Vec<String>,
    /// Author credits.
    #[serde(default)]
    pub authors: Vec<String>,
    /// Artist credits.
    #[serde(default)]
    pub artists: Vec<String>,
    /// Synopsis or description text.
    pub description: Option<String>,
    /// Optional validated HTTP(S) cover image URL.
    pub cover_url: Option<String>,
    /// Publication status label.
    pub status: Option<String>,
    /// Genre labels.
    #[serde(default)]
    pub genres: Vec<String>,
    /// Additional theme/content tags.
    #[serde(default)]
    pub tags: Vec<String>,
    /// Primary language code.
    pub language: Option<String>,
    /// Content age rating reported by the extension.
    pub age_rating: Option<String>,
    /// Primary scanlation group or publisher/imprint credited for the series.
    pub scanlation_group: Option<String>,
}

/// Chapter listing entry returned by an installed extension.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct ExtensionChapterEntry {
    /// Stable extension-scoped chapter identifier.
    pub id: String,
    /// Canonical chapter URL or extension resource identifier.
    pub url: String,
    /// Display chapter label.
    pub name: String,
    /// Optional parsed numeric chapter index (supports fractional chapters).
    pub number: Option<f64>,
    /// Optional volume label.
    pub volume: Option<String>,
    /// Optional release date or timestamp label.
    pub published_at: Option<String>,
    /// Optional chapter language code.
    pub language: Option<String>,
    /// Chapter access state (`free`, `wait_free`, or `locked`).
    #[serde(default)]
    pub access_state: ChapterAccessState,
    /// Optional scanlation group credited for this chapter.
    pub scanlation_group: Option<String>,
    /// Optional timestamp or label indicating when a `wait_free` chapter unlocks.
    pub wait_free_at: Option<String>,
}

/// Resolved media page returned by an installed extension for a chapter.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct ExtensionPageItem {
    /// 0-based ordered page index.
    pub index: usize,
    /// Validated HTTP(S) media URL.
    pub url: String,
    /// Optional HTTP request headers required to fetch this media asset.
    #[serde(default)]
    pub headers: BTreeMap<String, String>,
    /// Optional `Referer` header URL.
    pub referer: Option<String>,
    /// Optional MIME hint (e.g. `"image/webp"`, `"image/jpeg"`).
    pub mime_hint: Option<String>,
}

/// HTTP method allowed for sandboxed extension network requests.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum SandboxedHttpMethod {
    Get,
    Post,
}

/// Outbound HTTP request initiated by an extension runtime.
#[derive(Debug, Clone)]
pub(crate) struct SandboxedHttpRequest {
    /// Request method.
    pub method: SandboxedHttpMethod,
    /// Target HTTP(S) URL.
    pub url: String,
    /// Optional request headers (hop-by-hop and host headers are filtered).
    pub headers: BTreeMap<String, String>,
    /// Optional UTF-8/binary POST body.
    pub body: Option<Vec<u8>>,
}

/// Bounded response returned by a [`SandboxedHttpTransport`].
#[derive(Debug, Clone)]
pub(crate) struct SandboxedHttpResponse {
    /// HTTP status code.
    pub status: u16,
    /// Final resolved URL after safe redirects.
    pub final_url: String,
    /// Response body bytes (guaranteed `<= MAX_RUNTIME_HTTP_RESPONSE_BYTES`).
    pub body: Vec<u8>,
}

/// Async transport abstraction enabling SSRF-enforced live requests and deterministic offline tests.
#[async_trait]
pub(crate) trait SandboxedHttpTransport: Send + Sync + std::fmt::Debug {
    /// Sends a single bounded, SSRF-validated HTTP request.
    ///
    /// # Errors
    ///
    /// Returns [`ExtensionError::InvalidOrUnsupported`] for disallowed or malformed URLs and
    /// [`ExtensionError::Network`] on transport or remote HTTP errors.
    async fn send(
        &self,
        request: SandboxedHttpRequest,
    ) -> Result<SandboxedHttpResponse, ExtensionError>;
}

/// Production fail-closed HTTP transport enforcing public-host SSRF validation and proxy routing.
#[derive(Debug, Clone)]
pub(crate) struct LiveHttpTransport {
    proxy_cfg: ProxyConfig,
}

impl LiveHttpTransport {
    /// Creates a new fail-closed HTTP transport honoring the active [`ProxyConfig`].
    #[must_use]
    pub(crate) fn new(proxy_cfg: ProxyConfig) -> Self {
        Self { proxy_cfg }
    }
}

#[async_trait]
impl SandboxedHttpTransport for LiveHttpTransport {
    async fn send(
        &self,
        request: SandboxedHttpRequest,
    ) -> Result<SandboxedHttpResponse, ExtensionError> {
        let url = Url::parse(request.url.trim()).map_err(|_| {
            ExtensionError::invalid(
                "Extension requested an invalid URL.",
                Some("URL parse error".to_owned()),
            )
        })?;
        validate_public_http_url(&url)?;

        let client = build_sandboxed_http_client(&url, &self.proxy_cfg)?;
        let mut req_builder = match request.method {
            SandboxedHttpMethod::Get => client.get(url.clone()),
            SandboxedHttpMethod::Post => {
                let b = client.post(url.clone());
                if let Some(body) = request.body {
                    b.body(body)
                } else {
                    b
                }
            }
        };

        let mut header_map = HeaderMap::new();
        header_map.insert(
            ACCEPT,
            HeaderValue::from_static("application/json, text/html, */*;q=0.8"),
        );
        for (raw_name, raw_val) in &request.headers {
            let trimmed_name = raw_name.trim();
            if trimmed_name.eq_ignore_ascii_case("host")
                || trimmed_name.eq_ignore_ascii_case("connection")
                || trimmed_name.eq_ignore_ascii_case("content-length")
                || trimmed_name.eq_ignore_ascii_case("proxy-authorization")
            {
                continue;
            }
            if let (Ok(name), Ok(val)) = (
                HeaderName::from_bytes(trimmed_name.as_bytes()),
                HeaderValue::from_str(raw_val.trim()),
            ) {
                header_map.insert(name, val);
            }
        }
        if !header_map.contains_key(USER_AGENT)
            && let Ok(ua) = HeaderValue::from_str(mangacore::http::DEFAULT_USER_AGENT)
        {
            header_map.insert(USER_AGENT, ua);
        }
        req_builder = req_builder.headers(header_map);

        let mut resp = req_builder
            .send()
            .await
            .map_err(|e| ExtensionError::Network {
                message: format!("Extension request failed: {e}"),
            })?;

        let final_url = resp.url().clone();
        validate_public_http_url(&final_url)?;

        let status = resp.status().as_u16();
        if let Some(len) = resp.content_length() {
            let max_u64 = u64::try_from(MAX_RUNTIME_HTTP_RESPONSE_BYTES).unwrap_or(u64::MAX);
            if len > max_u64 {
                return Err(ExtensionError::invalid(
                    "Extension response exceeded the maximum allowed size (8 MiB).",
                    None,
                ));
            }
        }

        let mut body = Vec::new();
        while let Some(chunk) = resp.chunk().await.map_err(|e| ExtensionError::Network {
            message: format!("Extension response download failed: {e}"),
        })? {
            if body.len().saturating_add(chunk.len()) > MAX_RUNTIME_HTTP_RESPONSE_BYTES {
                return Err(ExtensionError::invalid(
                    "Extension response exceeded the maximum allowed size (8 MiB).",
                    None,
                ));
            }
            body.extend_from_slice(&chunk);
        }

        Ok(SandboxedHttpResponse {
            status,
            final_url: final_url.to_string(),
            body,
        })
    }
}

fn build_sandboxed_http_client(
    url: &Url,
    proxy_cfg: &ProxyConfig,
) -> Result<reqwest::Client, ExtensionError> {
    let redirect_policy = reqwest::redirect::Policy::custom(|attempt| {
        if attempt.previous().len() >= MAX_RUNTIME_HTTP_REDIRECTS {
            return attempt.error("too many redirects");
        }
        if let Err(err) = validate_public_http_url(attempt.url()) {
            return attempt.error(err.to_string());
        }
        attempt.follow()
    });

    let mut builder = reqwest::Client::builder()
        .user_agent(mangacore::http::DEFAULT_USER_AGENT)
        .connect_timeout(RUNTIME_HTTP_CONNECT_TIMEOUT)
        .timeout(RUNTIME_HTTP_REQUEST_TIMEOUT)
        .redirect(redirect_policy);

    let mut proxy_applied = false;
    if let Some((endpoint, allow_fallback)) = proxy_cfg.resolve_for_url(url) {
        match endpoint.sanitized_url() {
            Ok(proxy_url) => {
                let mut proxy =
                    reqwest::Proxy::all(&proxy_url).map_err(|e| ExtensionError::Network {
                        message: format!("Invalid proxy configuration: {e}"),
                    })?;
                if let Some(user) = endpoint.username.as_deref().map(str::trim)
                    && !user.is_empty()
                {
                    proxy = proxy.basic_auth(user, endpoint.password.as_deref().unwrap_or(""));
                }
                builder = builder.proxy(proxy);
                proxy_applied = true;
            }
            Err(err) if !allow_fallback => {
                return Err(ExtensionError::Network {
                    message: format!("Configured proxy is invalid: {err}"),
                });
            }
            Err(_) => {}
        }
    }

    if !proxy_applied {
        builder = builder.no_proxy();
    }

    builder.build().map_err(|e| ExtensionError::Internal {
        message: format!("failed to build extension HTTP client: {e}"),
    })
}

/// Unified async interface implemented by all 5 sandboxed extension runtime adapters.
#[async_trait]
pub(crate) trait SourceProvider: Send + Sync + std::fmt::Debug {
    /// Returns the internal runtime identifier constant for this provider.
    fn runtime_kind(&self) -> &'static str;

    /// Fetches a paginated catalog listing (`page` is 1-based).
    ///
    /// # Errors
    ///
    /// Returns [`ExtensionError`] on runtime failure, unsupported host OS, malformed output, or
    /// network error.
    async fn catalog(&self, page: u32) -> Result<ExtensionCatalogPage, ExtensionError>;

    /// Searches titles by keyword (`page` is 1-based).
    ///
    /// # Errors
    ///
    /// Returns [`ExtensionError`] on runtime failure, unsupported host OS, malformed output, or
    /// network error.
    async fn search(&self, query: &str, page: u32) -> Result<ExtensionCatalogPage, ExtensionError>;

    /// Fetches rich metadata (including `age_rating` and `scanlation_group`) for a title.
    ///
    /// # Errors
    ///
    /// Returns [`ExtensionError`] on runtime failure, unsupported host OS, malformed output, or
    /// network error.
    async fn manga_details(
        &self,
        manga_id_or_url: &str,
    ) -> Result<ExtensionMangaDetails, ExtensionError>;

    /// Fetches the chapter listing (including [`ChapterAccessState`]) for a title.
    ///
    /// # Errors
    ///
    /// Returns [`ExtensionError`] on runtime failure, unsupported host OS, malformed output, or
    /// network error.
    async fn chapters(
        &self,
        manga_id_or_url: &str,
    ) -> Result<Vec<ExtensionChapterEntry>, ExtensionError>;

    /// Resolves ordered media pages for a chapter.
    ///
    /// # Errors
    ///
    /// Returns [`ExtensionError`] on runtime failure, unsupported host OS, malformed output, or
    /// network error.
    async fn pages(
        &self,
        chapter_id_or_url: &str,
    ) -> Result<Vec<ExtensionPageItem>, ExtensionError>;

    /// Releases any runtime-held memory, handles, or temporary caches.
    ///
    /// # Errors
    ///
    /// Returns [`ExtensionError`] if cleanup encounters an unexpected error.
    async fn unload(&self) -> Result<(), ExtensionError> {
        Ok(())
    }
}

/// Validates and resolves an optional HTTP(S) URL against an optional `base_url`.
pub(crate) fn sanitize_http_url(raw: &str, base_url: Option<&Url>) -> Option<String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return None;
    }
    let parsed = Url::parse(trimmed)
        .ok()
        .or_else(|| base_url.and_then(|base| base.join(trimmed).ok()))?;
    if matches!(parsed.scheme(), "http" | "https") {
        Some(parsed.to_string())
    } else {
        None
    }
}

/// Extracts the first non-empty string field from `obj` matching any of `keys`.
pub(crate) fn json_str(
    obj: &serde_json::Map<String, serde_json::Value>,
    keys: &[&str],
) -> Option<String> {
    for key in keys {
        if let Some(val) = obj.get(*key) {
            match val {
                serde_json::Value::String(s) => {
                    let trimmed = s.trim();
                    if !trimmed.is_empty() {
                        return Some(trimmed.to_owned());
                    }
                }
                serde_json::Value::Number(n) => {
                    return Some(n.to_string());
                }
                _ => {}
            }
        }
    }
    None
}

/// Extracts a string list from either an array of strings or a comma-separated string.
pub(crate) fn json_string_list(
    obj: &serde_json::Map<String, serde_json::Value>,
    keys: &[&str],
) -> Vec<String> {
    for key in keys {
        if let Some(val) = obj.get(*key) {
            match val {
                serde_json::Value::Array(arr) => {
                    let items: Vec<String> = arr
                        .iter()
                        .filter_map(|v| {
                            v.as_str()
                                .map(str::trim)
                                .filter(|s| !s.is_empty())
                                .map(str::to_owned)
                                .or_else(|| {
                                    v.as_object()
                                        .and_then(|o| json_str(o, &["name", "label", "title"]))
                                })
                        })
                        .take(64)
                        .collect();
                    if !items.is_empty() {
                        return items;
                    }
                }
                serde_json::Value::String(s) => {
                    let items: Vec<String> = s
                        .split(',')
                        .map(str::trim)
                        .filter(|part| !part.is_empty())
                        .map(str::to_owned)
                        .take(64)
                        .collect();
                    if !items.is_empty() {
                        return items;
                    }
                }
                _ => {}
            }
        }
    }
    Vec::new()
}

/// Normalizes a JSON chapter object into a [`ChapterAccessState`].
#[must_use]
pub(crate) fn parse_chapter_access_state(
    obj: &serde_json::Map<String, serde_json::Value>,
) -> ChapterAccessState {
    if let Some(raw) = json_str(
        obj,
        &[
            "accessState",
            "access_state",
            "access",
            "lockState",
            "lock_state",
            "availability",
        ],
    ) {
        return ChapterAccessState::from_storage_str(&raw);
    }
    if obj
        .get("waitFree")
        .or_else(|| obj.get("wait_free"))
        .and_then(serde_json::Value::as_bool)
        .unwrap_or(false)
        || obj
            .get("waitFreeAt")
            .or_else(|| obj.get("wait_free_at"))
            .and_then(serde_json::Value::as_str)
            .is_some_and(|s| !s.trim().is_empty())
    {
        return ChapterAccessState::WaitFree;
    }
    if obj
        .get("locked")
        .or_else(|| obj.get("isLocked"))
        .or_else(|| obj.get("paid"))
        .or_else(|| obj.get("isPaid"))
        .or_else(|| obj.get("vip"))
        .and_then(serde_json::Value::as_bool)
        .unwrap_or(false)
    {
        return ChapterAccessState::Locked;
    }
    if obj
        .get("isFree")
        .or_else(|| obj.get("free"))
        .and_then(serde_json::Value::as_bool)
        == Some(false)
    {
        return ChapterAccessState::Locked;
    }
    ChapterAccessState::Free
}

/// Normalizes a JSON value returned by any runtime into an [`ExtensionCatalogPage`].
///
/// # Errors
///
/// Returns [`ExtensionError::InvalidOrUnsupported`] if the payload is not a JSON array or object
/// containing catalog items.
pub(crate) fn normalize_catalog_page(
    value: &serde_json::Value,
    page: u32,
    base_url: Option<&Url>,
) -> Result<ExtensionCatalogPage, ExtensionError> {
    let (raw_items, has_next, total_pages) = match value {
        serde_json::Value::Array(arr) => (arr.as_slice(), false, None),
        serde_json::Value::Object(obj) => {
            let items = [
                "items", "metas", "results", "entries", "manga", "mangas", "novels", "data",
                "catalog",
            ]
            .into_iter()
            .find_map(|key| obj.get(key).and_then(serde_json::Value::as_array))
            .map_or(&[][..], Vec::as_slice);
            let has_next = obj
                .get("hasNext")
                .or_else(|| obj.get("has_next"))
                .or_else(|| obj.get("hasMore"))
                .or_else(|| obj.get("hasNextPage"))
                .and_then(serde_json::Value::as_bool)
                .unwrap_or(false);
            let total_pages = obj
                .get("totalPages")
                .or_else(|| obj.get("total_pages"))
                .and_then(serde_json::Value::as_u64)
                .and_then(|v| u32::try_from(v).ok());
            (items, has_next, total_pages)
        }
        _ => {
            return Err(ExtensionError::invalid(
                "Extension returned an unrecognized catalog format.",
                None,
            ));
        }
    };

    let mut items = Vec::with_capacity(raw_items.len().min(MAX_CATALOG_ITEMS));
    for raw in raw_items.iter().take(MAX_CATALOG_ITEMS) {
        let Some(obj) = raw.as_object() else {
            continue;
        };
        let Some(title) = json_str(obj, &["title", "name", "displayName"]) else {
            continue;
        };
        let raw_id = json_str(obj, &["id", "slug", "key", "url", "path", "link"])
            .unwrap_or_else(|| title.clone());
        let raw_url =
            json_str(obj, &["url", "link", "href", "path"]).unwrap_or_else(|| raw_id.clone());
        let resolved_url = sanitize_http_url(&raw_url, base_url).unwrap_or(raw_url);
        let cover_url = json_str(
            obj,
            &[
                "coverUrl",
                "cover_url",
                "cover",
                "poster",
                "thumbnail",
                "image",
                "img",
            ],
        )
        .and_then(|u| sanitize_http_url(&u, base_url));

        items.push(ExtensionCatalogItem {
            id: raw_id,
            url: resolved_url,
            title,
            cover_url,
            latest_chapter: json_str(obj, &["latestChapter", "latest_chapter", "latest"]),
            status: json_str(obj, &["status", "publicationStatus"]),
            genres: json_string_list(obj, &["genres", "tags", "categories"]),
            age_rating: json_str(
                obj,
                &[
                    "ageRating",
                    "age_rating",
                    "contentRating",
                    "content_rating",
                    "rating",
                ],
            ),
            scanlation_group: json_str(
                obj,
                &[
                    "scanlationGroup",
                    "scanlation_group",
                    "group",
                    "publisher",
                    "translator",
                ],
            ),
        });
    }

    Ok(ExtensionCatalogPage {
        items,
        page: page.max(1),
        has_next,
        total_pages,
    })
}

/// Normalizes a JSON value returned by any runtime into [`ExtensionMangaDetails`].
///
/// # Errors
///
/// Returns [`ExtensionError::InvalidOrUnsupported`] if the payload is not a JSON object with a
/// title or identifier.
pub(crate) fn normalize_manga_details(
    value: &serde_json::Value,
    fallback_id: &str,
    base_url: Option<&Url>,
) -> Result<ExtensionMangaDetails, ExtensionError> {
    let root_obj = value.as_object().ok_or_else(|| {
        ExtensionError::invalid("Extension returned an invalid title details payload.", None)
    })?;
    let obj = root_obj
        .get("meta")
        .or_else(|| root_obj.get("manga"))
        .or_else(|| root_obj.get("data"))
        .and_then(serde_json::Value::as_object)
        .unwrap_or(root_obj);

    let title = json_str(obj, &["title", "name", "displayName"]).ok_or_else(|| {
        ExtensionError::invalid("Extension title details payload is missing a title.", None)
    })?;
    let id = json_str(obj, &["id", "slug", "key"]).unwrap_or_else(|| fallback_id.to_owned());
    let raw_url = json_str(obj, &["url", "link", "href"]).unwrap_or_else(|| id.clone());
    let url = sanitize_http_url(&raw_url, base_url).unwrap_or(raw_url);
    let cover_url = json_str(
        obj,
        &[
            "coverUrl",
            "cover_url",
            "cover",
            "poster",
            "thumbnail",
            "image",
        ],
    )
    .and_then(|u| sanitize_http_url(&u, base_url));

    let mut authors = json_string_list(obj, &["authors", "author", "writer", "writers"]);
    if authors.is_empty()
        && let Some(single) = json_str(obj, &["author", "creator"])
    {
        authors.push(single);
    }
    let mut artists = json_string_list(obj, &["artists", "artist", "illustrator"]);
    if artists.is_empty()
        && let Some(single) = json_str(obj, &["artist"])
    {
        artists.push(single);
    }

    let age_rating = json_str(
        obj,
        &[
            "ageRating",
            "age_rating",
            "contentRating",
            "content_rating",
            "maturityRating",
            "rating",
        ],
    )
    .or_else(|| {
        if obj
            .get("nsfw")
            .or_else(|| obj.get("isNsfw"))
            .and_then(serde_json::Value::as_bool)
            == Some(true)
        {
            Some("18+".to_owned())
        } else {
            None
        }
    });

    let scanlation_group = json_str(
        obj,
        &[
            "scanlationGroup",
            "scanlation_group",
            "scanlator",
            "group",
            "publisher",
            "imprint",
            "translator",
        ],
    );

    Ok(ExtensionMangaDetails {
        id,
        url,
        title,
        alt_titles: json_string_list(obj, &["altTitles", "alt_titles", "synonyms", "aliases"]),
        authors,
        artists,
        description: json_str(obj, &["description", "synopsis", "summary", "overview"]),
        cover_url,
        status: json_str(obj, &["status", "publicationStatus"]),
        genres: json_string_list(obj, &["genres", "genre"]),
        tags: json_string_list(obj, &["tags", "themes", "keywords"]),
        language: json_str(obj, &["language", "lang", "locale"]),
        age_rating,
        scanlation_group,
    })
}

/// Normalizes a JSON value returned by any runtime into a vector of [`ExtensionChapterEntry`].
///
/// # Errors
///
/// Returns [`ExtensionError::InvalidOrUnsupported`] if the payload cannot be interpreted as a
/// chapter list.
pub(crate) fn normalize_chapters(
    value: &serde_json::Value,
    base_url: Option<&Url>,
) -> Result<Vec<ExtensionChapterEntry>, ExtensionError> {
    let raw_list = match value {
        serde_json::Value::Array(arr) => arr.as_slice(),
        serde_json::Value::Object(obj) => {
            if let Some(meta) = obj.get("meta").and_then(serde_json::Value::as_object) {
                ["chapters", "videos", "episodes", "items"]
                    .into_iter()
                    .find_map(|key| meta.get(key).and_then(serde_json::Value::as_array))
                    .map_or(&[][..], Vec::as_slice)
            } else {
                ["chapters", "videos", "episodes", "items", "data"]
                    .into_iter()
                    .find_map(|key| obj.get(key).and_then(serde_json::Value::as_array))
                    .map_or(&[][..], Vec::as_slice)
            }
        }
        _ => {
            return Err(ExtensionError::invalid(
                "Extension returned an invalid chapter list format.",
                None,
            ));
        }
    };

    let mut chapters = Vec::with_capacity(raw_list.len().min(MAX_CHAPTER_ITEMS));
    for (idx, raw) in raw_list.iter().take(MAX_CHAPTER_ITEMS).enumerate() {
        let Some(obj) = raw.as_object() else {
            continue;
        };
        let id = json_str(obj, &["id", "key", "slug", "url", "path", "link"])
            .unwrap_or_else(|| format!("ch-{}", idx.saturating_add(1)));
        let raw_url = json_str(obj, &["url", "link", "href", "path"]).unwrap_or_else(|| id.clone());
        let url = sanitize_http_url(&raw_url, base_url).unwrap_or(raw_url);
        let name = json_str(obj, &["name", "title", "label"])
            .unwrap_or_else(|| format!("Chapter {}", idx.saturating_add(1)));
        let number = obj
            .get("number")
            .or_else(|| obj.get("chapterNumber"))
            .or_else(|| obj.get("chapter_number"))
            .or_else(|| obj.get("episode"))
            .and_then(|v| {
                v.as_f64()
                    .or_else(|| v.as_str().and_then(|s| s.trim().parse::<f64>().ok()))
            });

        chapters.push(ExtensionChapterEntry {
            id,
            url,
            name,
            number,
            volume: json_str(obj, &["volume", "vol", "season"]),
            published_at: json_str(
                obj,
                &[
                    "publishedAt",
                    "published_at",
                    "released",
                    "date",
                    "releaseDate",
                ],
            ),
            language: json_str(obj, &["language", "lang"]),
            access_state: parse_chapter_access_state(obj),
            scanlation_group: json_str(
                obj,
                &[
                    "scanlationGroup",
                    "scanlation_group",
                    "scanlator",
                    "group",
                    "publisher",
                ],
            ),
            wait_free_at: json_str(obj, &["waitFreeAt", "wait_free_at", "unlockAt"]),
        });
    }

    Ok(chapters)
}

/// Normalizes a JSON value returned by any runtime into ordered [`ExtensionPageItem`] entries.
///
/// # Errors
///
/// Returns [`ExtensionError::InvalidOrUnsupported`] if the payload cannot be interpreted as a page
/// or media stream list.
pub(crate) fn normalize_pages(
    value: &serde_json::Value,
    base_url: Option<&Url>,
) -> Result<Vec<ExtensionPageItem>, ExtensionError> {
    let raw_list = match value {
        serde_json::Value::Array(arr) => arr.as_slice(),
        serde_json::Value::Object(obj) => ["pages", "images", "streams", "items", "data"]
            .into_iter()
            .find_map(|key| obj.get(key).and_then(serde_json::Value::as_array))
            .map_or(&[][..], Vec::as_slice),
        _ => {
            return Err(ExtensionError::invalid(
                "Extension returned an invalid page list format.",
                None,
            ));
        }
    };

    let mut pages = Vec::with_capacity(raw_list.len().min(MAX_PAGE_ITEMS));
    for raw in raw_list.iter().take(MAX_PAGE_ITEMS) {
        match raw {
            serde_json::Value::String(raw_url) => {
                if let Some(clean_url) = sanitize_http_url(raw_url, base_url) {
                    pages.push(ExtensionPageItem {
                        index: pages.len(),
                        url: clean_url,
                        headers: BTreeMap::new(),
                        referer: None,
                        mime_hint: None,
                    });
                }
            }
            serde_json::Value::Object(obj) => {
                let Some(raw_url) =
                    json_str(obj, &["url", "imageUrl", "image_url", "src", "href", "uri"])
                else {
                    continue;
                };
                let Some(clean_url) = sanitize_http_url(&raw_url, base_url) else {
                    continue;
                };
                let mut headers = BTreeMap::new();
                if let Some(hdrs) = obj
                    .get("headers")
                    .or_else(|| {
                        obj.get("behaviorHints")
                            .and_then(|b| b.get("proxyHeaders"))
                            .and_then(|p| p.get("request"))
                    })
                    .and_then(serde_json::Value::as_object)
                {
                    for (k, v) in hdrs {
                        if let Some(s) = v.as_str() {
                            headers.insert(k.clone(), s.to_owned());
                        }
                    }
                }
                let referer = json_str(obj, &["referer", "referrer"])
                    .or_else(|| headers.get(REFERER.as_str()).cloned())
                    .or_else(|| headers.get("Referer").cloned())
                    .and_then(|r| sanitize_http_url(&r, base_url));
                let mime_hint = json_str(obj, &["mime", "mimeType", "mime_type", "contentType"]);
                pages.push(ExtensionPageItem {
                    index: pages.len(),
                    url: clean_url,
                    headers,
                    referer,
                    mime_hint,
                });
            }
            _ => {}
        }
    }

    Ok(pages)
}
