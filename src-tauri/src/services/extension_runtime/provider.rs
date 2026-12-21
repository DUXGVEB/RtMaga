use std::collections::BTreeMap;
use std::time::Duration;

use async_trait::async_trait;
use mangacore::http::validate_public_http_url;
use mangacore::{ChapterAccessState, ProxyConfig};
use reqwest::header::{ACCEPT, HeaderMap, HeaderName, HeaderValue, USER_AGENT};
use serde::{Deserialize, Serialize};
use url::Url;

use crate::services::extensions::ExtensionError;

pub(crate) const MAX_RUNTIME_HTTP_RESPONSE_BYTES: usize = 8 * 1024 * 1024;

const MAX_RUNTIME_HTTP_REDIRECTS: usize = 5;

const RUNTIME_HTTP_CONNECT_TIMEOUT: Duration = Duration::from_secs(8);

const RUNTIME_HTTP_REQUEST_TIMEOUT: Duration = Duration::from_secs(20);

const MAX_CATALOG_ITEMS: usize = 200;

const MAX_CHAPTER_ITEMS: usize = 10_000;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct ExtensionCatalogItem {
    pub id: String,
    pub url: String,
    pub title: String,
    pub cover_url: Option<String>,
    pub latest_chapter: Option<String>,
    pub status: Option<String>,
    #[serde(default)]
    pub genres: Vec<String>,
    pub age_rating: Option<String>,
    pub scanlation_group: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct ExtensionCatalogPage {
    pub items: Vec<ExtensionCatalogItem>,
    pub page: u32,
    pub has_next: bool,
    pub total_pages: Option<u32>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct ExtensionMangaDetails {
    pub id: String,
    pub url: String,
    pub title: String,
    #[serde(default)]
    pub alt_titles: Vec<String>,
    #[serde(default)]
    pub authors: Vec<String>,
    #[serde(default)]
    pub artists: Vec<String>,
    pub description: Option<String>,
    pub cover_url: Option<String>,
    pub status: Option<String>,
    #[serde(default)]
    pub genres: Vec<String>,
    #[serde(default)]
    pub tags: Vec<String>,
    pub language: Option<String>,
    pub age_rating: Option<String>,
    pub scanlation_group: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct ExtensionChapterEntry {
    pub id: String,
    pub url: String,
    pub name: String,
    pub number: Option<f64>,
    pub volume: Option<String>,
    pub published_at: Option<String>,
    pub language: Option<String>,
    #[serde(default)]
    pub access_state: ChapterAccessState,
    pub scanlation_group: Option<String>,
    pub wait_free_at: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum SandboxedHttpMethod {
    Get,
    Post,
}

#[derive(Debug, Clone)]
pub(crate) struct SandboxedHttpRequest {
    pub method: SandboxedHttpMethod,
    pub url: String,
    pub headers: BTreeMap<String, String>,
    pub body: Option<Vec<u8>>,
}

#[derive(Debug, Clone)]
pub(crate) struct SandboxedHttpResponse {
    pub status: u16,
    pub final_url: String,
    pub body: Vec<u8>,
}

#[async_trait]
pub(crate) trait SandboxedHttpTransport: Send + Sync + std::fmt::Debug {
    async fn send(
        &self,
        request: SandboxedHttpRequest,
    ) -> Result<SandboxedHttpResponse, ExtensionError>;
}

#[derive(Debug, Clone)]
pub(crate) struct LiveHttpTransport {
    proxy_cfg: ProxyConfig,
}

impl LiveHttpTransport {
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

#[async_trait]
pub(crate) trait SourceProvider: Send + Sync + std::fmt::Debug {
    fn runtime_kind(&self) -> &'static str;

    async fn catalog(&self, page: u32) -> Result<ExtensionCatalogPage, ExtensionError>;

    async fn search(&self, query: &str, page: u32) -> Result<ExtensionCatalogPage, ExtensionError>;

    async fn manga_details(
        &self,
        manga_id_or_url: &str,
    ) -> Result<ExtensionMangaDetails, ExtensionError>;

    async fn chapters(
        &self,
        manga_id_or_url: &str,
    ) -> Result<Vec<ExtensionChapterEntry>, ExtensionError>;

    async fn unload(&self) -> Result<(), ExtensionError> {
        Ok(())
    }
}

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
