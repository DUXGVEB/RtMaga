use std::path::{Path, PathBuf};
use std::sync::{Arc, PoisonError, RwLock as StdRwLock};
use std::time::{Duration, SystemTime};

use mangacore::pipeline::api_source::client::ApiRetryTiming;
use mangacore::pipeline::{
    API_USER_AGENT, ApiAdapterKind, ApiChapterResult, ApiSourceError, ApiSourceLayer,
    Layer0ChapterOutcome, Layer0SeriesOutcome, LocalHostPolicy, normalize_api_host,
    parse_retry_after_secs, validate_decoded_image_bytes,
};
use mangacore::{
    CancellationToken, CatalogFilterQuery, CatalogPage, LearnedApiTemplates, ProfileStore,
    fetch_rest_manga_v5_catalog_from_api,
};
use reqwest::Client;
use reqwest::header::{ACCEPT, HeaderName, HeaderValue, USER_AGENT};
use tokio::sync::Semaphore;
use url::Url;

use crate::error::AppError;
use crate::state::AppState;

const API_IMAGE_MAX_CONCURRENCY: usize = 8;
const API_IMAGE_TIMEOUT_SECS: u64 = 8;
const API_CHAPTER_HARD_DEADLINE_SECS: u64 = 24;

#[derive(Debug)]
struct LoadedApiLayer {
    mtime: Option<SystemTime>,
    layer: Arc<ApiSourceLayer>,
}

#[derive(Debug)]
pub(crate) struct ApiSourceService {
    config_path: PathBuf,
    loaded: StdRwLock<LoadedApiLayer>,
}

impl ApiSourceService {
    pub(crate) fn new(config_path: PathBuf) -> Self {
        let initial = Self::load_from_disk(&config_path);
        Self {
            config_path,
            loaded: StdRwLock::new(initial),
        }
    }

    fn policy() -> LocalHostPolicy {
        if cfg!(debug_assertions) {
            LocalHostPolicy::AllowLocal
        } else {
            LocalHostPolicy::PublicOnly
        }
    }

    fn file_mtime(path: &Path) -> Option<SystemTime> {
        std::fs::metadata(path).ok().and_then(|m| m.modified().ok())
    }

    fn load_from_disk(path: &Path) -> LoadedApiLayer {
        let mtime = Self::file_mtime(path);
        let layer = match std::fs::read_to_string(path) {
            Ok(raw) => Arc::new(ApiSourceLayer::from_json_str(
                &raw,
                Self::policy(),
                ApiRetryTiming::Production,
            )),
            Err(err) if err.kind() == std::io::ErrorKind::NotFound => {
                Arc::new(ApiSourceLayer::default())
            }
            Err(err) => {
                tracing::warn!(error = %err, "failed to read api_sources.json; starting with empty layer 0");
                Arc::new(ApiSourceLayer::default())
            }
        };
        LoadedApiLayer { mtime, layer }
    }

    pub(crate) fn current_layer(&self) -> Arc<ApiSourceLayer> {
        let disk_mtime = Self::file_mtime(&self.config_path);
        {
            let guard = self.loaded.read().unwrap_or_else(PoisonError::into_inner);
            if guard.mtime == disk_mtime {
                return Arc::clone(&guard.layer);
            }
        }
        let reloaded = Self::load_from_disk(&self.config_path);
        let layer = Arc::clone(&reloaded.layer);
        let mut guard = self.loaded.write().unwrap_or_else(PoisonError::into_inner);
        *guard = reloaded;
        layer
    }
}

async fn lookup_saved_recipe(state: &AppState, raw_url: &str) -> Option<LearnedApiTemplates> {
    let parsed = Url::parse(raw_url.trim()).ok()?;
    let host = normalize_api_host(parsed.host_str()?);
    if host.is_empty() {
        return None;
    }
    state
        .profiles
        .get_by_host(&host)
        .await
        .ok()
        .flatten()
        .and_then(|p| p.api_template)
}

pub(crate) async fn resolve_catalog_layer0(
    state: &AppState,
    site_url: &Url,
    filters: Option<&CatalogFilterQuery>,
    page_num: u32,
) -> Option<CatalogPage> {
    let host = site_url.host_str().map(normalize_api_host)?;
    if host.is_empty() {
        return None;
    }
    let layer = state.api_sources.current_layer();
    let src = layer.registry().get_exact(&host)?;
    if src.adapter_type != ApiAdapterKind::RestMangaV5 {
        return None;
    }
    let query = filters
        .and_then(|f| f.query.as_deref())
        .map(str::trim)
        .filter(|s| !s.is_empty());
    fetch_rest_manga_v5_catalog_from_api(
        state.registry.http(),
        &src.api_base,
        site_url,
        src.extra.cover_base_url.as_deref(),
        query,
        filters,
        page_num,
    )
    .await
}

pub(crate) async fn resolve_series_layer0(
    state: &AppState,
    client: &Client,
    raw_url: &str,
    cancel: &CancellationToken,
) -> Layer0SeriesOutcome {
    let layer = state.api_sources.current_layer();
    let recipe = lookup_saved_recipe(state, raw_url).await;
    let outcome = layer
        .resolve_series(client, raw_url, recipe.as_ref(), cancel)
        .await;
    if let Layer0SeriesOutcome::FallbackToChain { ref reason } = outcome {
        tracing::info!(
            target_host = %mangacore::log_domain_str(raw_url),
            reason = %reason,
            "layer 0 api series fallback to existing chain"
        );
    }
    outcome
}

pub(crate) async fn resolve_chapter_layer0(
    state: &AppState,
    client: &Client,
    raw_url: &str,
    cancel: &CancellationToken,
) -> Layer0ChapterOutcome {
    let layer = state.api_sources.current_layer();
    let recipe = lookup_saved_recipe(state, raw_url).await;
    let outcome = layer
        .resolve_chapter(client, raw_url, recipe.as_ref(), cancel)
        .await;
    if let Layer0ChapterOutcome::FallbackToChain { ref reason } = outcome {
        tracing::info!(
            target_host = %mangacore::log_domain_str(raw_url),
            reason = %reason,
            "layer 0 api chapter fallback to existing chain"
        );
    }
    outcome
}

enum PageDownloadStatus {
    Saved(PathBuf),
    Terminal(ApiSourceError),
    Failed,
}

async fn fetch_single_api_page(
    client: &Client,
    img_url: &str,
    page_headers: &std::collections::BTreeMap<String, String>,
    dest_dir: &Path,
    idx: usize,
    cancel: &CancellationToken,
) -> PageDownloadStatus {
    let host = Url::parse(img_url)
        .ok()
        .and_then(|u| u.host_str().map(normalize_api_host))
        .unwrap_or_default();
    for attempt in 0..2_u8 {
        if cancel.is_cancelled() {
            return PageDownloadStatus::Terminal(ApiSourceError::Cancelled);
        }
        let mut req = client
            .get(img_url)
            .header(USER_AGENT, API_USER_AGENT)
            .header(ACCEPT, "image/avif,image/webp,image/apng,image/*,*/*;q=0.8")
            .timeout(Duration::from_secs(API_IMAGE_TIMEOUT_SECS));
        for (k, v) in page_headers {
            if k.eq_ignore_ascii_case("user-agent") || k.eq_ignore_ascii_case("via") {
                continue;
            }
            if let (Ok(name), Ok(val)) = (
                HeaderName::from_bytes(k.as_bytes()),
                HeaderValue::from_str(v),
            ) {
                req = req.header(name, val);
            }
        }
        let Ok(resp) = req.send().await else {
            if attempt == 0 {
                continue;
            }
            return PageDownloadStatus::Failed;
        };
        let status = resp.status().as_u16();
        if status == 401 {
            return PageDownloadStatus::Terminal(ApiSourceError::Unauthorized { host });
        }
        if status == 403 {
            return PageDownloadStatus::Terminal(ApiSourceError::Forbidden { host });
        }
        if status == 429 {
            let retry_after_secs =
                parse_retry_after_secs(resp.headers(), crate::repo::now_unix_secs());
            return PageDownloadStatus::Terminal(ApiSourceError::RateLimited {
                host,
                retry_after_secs,
                attempts: attempt + 1,
            });
        }
        if !resp.status().is_success() {
            if status >= 500 && attempt == 0 {
                continue;
            }
            return PageDownloadStatus::Failed;
        }
        let Ok(bytes) = resp.bytes().await else {
            continue;
        };
        let Some((_, _, ext)) = validate_decoded_image_bytes(&bytes) else {
            continue;
        };
        let file_path = dest_dir.join(format!("{:03}.{ext}", idx + 1));
        if tokio::fs::write(&file_path, &bytes).await.is_ok() {
            return PageDownloadStatus::Saved(file_path);
        }
        return PageDownloadStatus::Failed;
    }
    PageDownloadStatus::Failed
}

pub(crate) async fn download_api_chapter_pages<F>(
    client: &Client,
    chapter: &ApiChapterResult,
    staging_dir: &Path,
    cancel: &CancellationToken,
    on_progress: F,
) -> Result<Vec<PathBuf>, ApiSourceError>
where
    F: Fn(usize, usize) + Send + Sync + 'static,
{
    if chapter.page_urls.is_empty() {
        return Err(ApiSourceError::ExternalOrEmptyChapter {
            external_url: None,
            message: "Chapter contains zero readable pages.".to_owned(),
        });
    }
    tokio::fs::create_dir_all(staging_dir)
        .await
        .map_err(|e| ApiSourceError::FallbackEligible {
            reason: format!("failed to prepare api staging dir: {e}"),
        })?;

    let total = chapter.page_urls.len();
    let sem = Arc::new(Semaphore::new(API_IMAGE_MAX_CONCURRENCY));
    let headers = Arc::new(chapter.page_headers.clone());
    let progress = Arc::new(on_progress);
    let done_counter = Arc::new(std::sync::atomic::AtomicUsize::new(0));
    let mut join_set = tokio::task::JoinSet::new();

    for (idx, img_url) in chapter.page_urls.iter().cloned().enumerate() {
        let client_c = client.clone();
        let sem_c = Arc::clone(&sem);
        let headers_c = Arc::clone(&headers);
        let dir_c = staging_dir.to_path_buf();
        let cancel_c = cancel.clone();
        let progress_c = Arc::clone(&progress);
        let done_c = Arc::clone(&done_counter);
        join_set.spawn(async move {
            let Ok(_permit) = sem_c.acquire().await else {
                return (idx, PageDownloadStatus::Failed);
            };
            let res =
                fetch_single_api_page(&client_c, &img_url, &headers_c, &dir_c, idx, &cancel_c)
                    .await;
            if matches!(res, PageDownloadStatus::Saved(_)) {
                let d = done_c.fetch_add(1, std::sync::atomic::Ordering::AcqRel) + 1;
                progress_c(d, total);
            }
            (idx, res)
        });
    }

    let mut saved: Vec<(usize, PathBuf)> = Vec::with_capacity(total);
    let mut terminal_err: Option<ApiSourceError> = None;
    let deadline =
        tokio::time::Instant::now() + Duration::from_secs(API_CHAPTER_HARD_DEADLINE_SECS);
    loop {
        let joined = match tokio::time::timeout_at(deadline, join_set.join_next()).await {
            Ok(Some(item)) => item,
            Ok(None) => break,
            Err(_) => {
                join_set.abort_all();
                break;
            }
        };
        if let Ok((idx, status)) = joined {
            match status {
                PageDownloadStatus::Saved(p) => saved.push((idx, p)),
                PageDownloadStatus::Terminal(err) => {
                    if terminal_err.is_none() {
                        terminal_err = Some(err);
                    }
                }
                PageDownloadStatus::Failed => {}
            }
        }
    }

    if cancel.is_cancelled() {
        return Err(ApiSourceError::Cancelled);
    }
    if let Some(err) = terminal_err {
        return Err(err);
    }
    if saved.is_empty() {
        return Err(ApiSourceError::FallbackEligible {
            reason: "api page download yielded zero valid images".to_owned(),
        });
    }
    saved.sort_by_key(|(idx, _)| *idx);
    Ok(saved.into_iter().map(|(_, p)| p).collect())
}

pub(crate) fn api_error_to_app_error(err: ApiSourceError) -> AppError {
    match err {
        ApiSourceError::RateLimited {
            host,
            retry_after_secs,
            attempts,
        } => {
            let message = retry_after_secs.map_or_else(
                || format!("API rate limit exceeded on {host} after {attempts} attempts."),
                |secs| {
                    format!(
                        "API rate limit exceeded on {host} after {attempts} attempts (retry after {secs}s)."
                    )
                },
            );
            AppError::RateLimited {
                retry_after_secs,
                message,
            }
        }
        ApiSourceError::Unauthorized { host } => AppError::AccessRestricted {
            host,
            status: 401,
            message: "Authentication required for API source (HTTP 401).".to_owned(),
        },
        ApiSourceError::Forbidden { host } => AppError::AccessRestricted {
            host,
            status: 403,
            message: "Access forbidden by API source (HTTP 403).".to_owned(),
        },
        ApiSourceError::NotFound { host, .. } => AppError::NotFound {
            message: format!("Requested content was not found on {host} (HTTP 404)."),
        },
        ApiSourceError::ExternalOrEmptyChapter {
            external_url,
            message,
        } => {
            let full = match external_url {
                Some(ext) => format!("{message} ({ext})"),
                None => message,
            };
            AppError::MissingImages { message: full }
        }
        ApiSourceError::Cancelled => AppError::Cancelled { code: "CANCELLED" },
        ApiSourceError::FallbackEligible { reason } => AppError::ApiFailure {
            service: "api_source".to_owned(),
            status: None,
            message: reason,
        },
        other => AppError::ApiFailure {
            service: "api_source".to_owned(),
            status: None,
            message: other.to_string(),
        },
    }
}

pub(crate) fn api_error_job_code_and_detail(err: &ApiSourceError) -> (&'static str, String) {
    match err {
        ApiSourceError::RateLimited {
            retry_after_secs,
            attempts,
            ..
        } => {
            let detail = retry_after_secs.map_or_else(
                || format!("Rate limited after {attempts} attempts"),
                |s| format!("Rate limited after {attempts} attempts (retry after {s}s)"),
            );
            ("rate_limited", detail)
        }
        ApiSourceError::Unauthorized { .. } => (
            "auth_required",
            "API requires authentication (401)".to_owned(),
        ),
        ApiSourceError::Forbidden { .. } => {
            ("access_forbidden", "API denied access (403)".to_owned())
        }
        ApiSourceError::NotFound { .. } => ("not_found", "Content not found (404)".to_owned()),
        ApiSourceError::ExternalOrEmptyChapter {
            external_url,
            message,
        } => {
            let detail = match external_url {
                Some(ext) => format!("{message} ({ext})"),
                None => message.clone(),
            };
            ("external_chapter", detail)
        }
        ApiSourceError::Cancelled => ("cancelled", "Cancelled".to_owned()),
        _ => ("api_error", err.to_string()),
    }
}
