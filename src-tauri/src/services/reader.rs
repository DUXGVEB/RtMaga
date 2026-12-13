//! Chapter loading, obsolete-scrape cancellation, neighbor-chapter fallback from SQLite,
//! and image token signing.

use std::sync::atomic::Ordering;
use std::sync::{Arc, LazyLock};

use async_trait::async_trait;
use bytes::Bytes;
use mangacore::{
    CancellationToken, ChapterAccessState, RequestPriority, ScrapeError, SourceDiagnosticReport,
    SourceErrorCode, StreamedCanvasPage, Tier3PageSink, UrlKind, canvas_page_cache_uri,
    normalize_url, redact_url_for_diagnostics,
};
use serde::{Deserialize, Serialize};
use tauri::ipc::Channel;
use tauri::{AppHandle, Manager};
use tokio::sync::Semaphore;

use crate::cache::ImageCache;
use crate::cache::image::{CacheEntryMeta, compress_cover_thumbnail};
use crate::error::AppError;
use crate::image_proxy::{
    encode_canvas_page_token, encode_cover_token, encode_page_token,
    prefetch_page_token_for_generation, resolve_image_bytes,
};
use crate::repo::diagnostics::NewDiagnosticLog;
use crate::repo::manga::ChapterRow;
use crate::state::AppState;

/// Bounds background leading-page pre-warming for prefetched next chapters.
static NEXT_CHAPTER_WARM_SEM: LazyLock<Semaphore> = LazyLock::new(|| Semaphore::new(2));

/// Number of leading pages pre-warmed into RAM/disk when prefetching the next chapter.
const NEXT_CHAPTER_WARM_PAGES: usize = 4;

/// Hard upper bound for a single chapter scrape (headroom beyond 60s MIXED/UNKNOWN alternation).
const CHAPTER_FETCH_TIMEOUT: std::time::Duration = std::time::Duration::from_secs(65);

async fn resolve_mirrored_chapter_url(state: &AppState, url: &url::Url) -> url::Url {
    // A11: no hardcoded mirror family rewrites; only match user-saved host entries.
    let Some(host) = url.host_str() else {
        return url.clone();
    };
    let Ok(Some(saved)) = state.db.find_matching_saved_source(None, Some(host)).await else {
        return url.clone();
    };
    let Ok(mirror_base) = url::Url::parse(&saved.base_url) else {
        return url.clone();
    };
    if mirror_base
        .host_str()
        .is_some_and(|mh| mangacore::normalize_host_key(mh) != mangacore::normalize_host_key(host))
    {
        return mangacore::rewrite_domain_override(url, &mirror_base);
    }
    url.clone()
}

/// Outcome returned when saving a reader page image directly to Pictures/Gallery.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct SavedImageOutcome {
    pub saved_path: String,
    pub file_name: String,
    pub bytes: u64,
}

/// Outcome returned after persisting a reader page as the manga's new cover.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct SetCoverOutcome {
    pub manga_id: i64,
    pub cover_token: String,
}

/// Priority distinguishing user-initiated chapter loads (which cancel older obsolete scrapes)
/// from background next-chapter prefetches.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Deserialize)]
#[serde(rename_all = "snake_case")]
#[non_exhaustive]
pub(crate) enum ChapterLoadPriority {
    /// Active chapter requested directly by the user.
    #[default]
    Primary,
    /// Speculative prefetch for seamless auto-append reading.
    Prefetch,
}

/// Incremental events streamed to the Reader UI while loading a chapter (used for Tier 3
/// sliding-window Canvas extraction so pages appear as soon as each WebP hits disk cache).
#[derive(Debug, Clone, Serialize)]
#[serde(tag = "event", rename_all = "camelCase")]
#[non_exhaustive]
pub(crate) enum ChapterLoadEvent {
    /// Emitted once chapter loading starts for `url`.
    Started { url: String },
    /// Emitted immediately as each Tier 3 Canvas WebP page is written to local disk cache.
    #[serde(rename_all = "camelCase")]
    PageReady {
        page_index: usize,
        total_pages_hint: Option<usize>,
        image_token: String,
    },
    /// Emitted once chapter resolution completes (possibly with `partial: true` on 50s timeout).
    Completed {
        chapter: Box<ChapterView>,
        partial: bool,
    },
    /// Emitted if chapter loading fails before returning pages.
    Failed { message: String },
}

/// [`Tier3PageSink`] that writes each streamed Canvas WebP page straight into [`ImageCache`],
/// signs a cache-only `img://` token, emits [`ChapterLoadEvent::PageReady`], and drops the byte
/// buffer immediately to keep peak RAM minimal.
struct ImageCachePageSink {
    state: Arc<AppState>,
    chapter_url: url::Url,
    manga_id: Option<i64>,
    site_for_cache: Option<String>,
    on_event: Option<Channel<ChapterLoadEvent>>,
}

impl std::fmt::Debug for ImageCachePageSink {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ImageCachePageSink")
            .field("chapter_url", &self.chapter_url)
            .field("manga_id", &self.manga_id)
            .field("site_for_cache", &self.site_for_cache)
            .field("has_stream", &self.on_event.is_some())
            .finish_non_exhaustive()
    }
}

#[async_trait]
impl Tier3PageSink for ImageCachePageSink {
    async fn on_canvas_page(&self, page: StreamedCanvasPage) -> Result<(), ScrapeError> {
        let uri = canvas_page_cache_uri(&self.chapter_url, page.page_index);
        let cache_key = ImageCache::key_for_url(&uri);
        let max_mb = self.state.max_cache_mb.load(Ordering::Relaxed);
        let meta = CacheEntryMeta {
            site: self.site_for_cache.as_deref(),
            manga_id: self.manga_id,
            is_cover: false,
            chapter_url: Some(self.chapter_url.as_str()),
        };
        self.state
            .images
            .put(&cache_key, &page.webp_bytes, &page.mime_type, max_mb, meta)
            .await;
        let token = encode_canvas_page_token(
            &uri,
            self.chapter_url.as_str(),
            self.manga_id,
            self.site_for_cache.as_deref(),
            Some(self.chapter_url.as_str()),
            &self.state.proxy_key,
        );
        if let Some(ref channel) = self.on_event {
            let _ = channel.send(ChapterLoadEvent::PageReady {
                page_index: page.page_index,
                total_pages_hint: page.total_hint,
                image_token: token,
            });
        }
        Ok(())
    }
}

/// Resolved chapter payload delivered to the Svelte vertical reader.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct ChapterView {
    pub url: String,
    pub name: String,
    pub images: Vec<String>,
    pub prev: Option<String>,
    pub next: Option<String>,
    pub prev_free: Option<String>,
    pub next_free: Option<String>,
    pub manga_id: Option<i64>,
    pub access_state: ChapterAccessState,
    pub wait_free_at: Option<String>,
    pub scanlation_group: Option<String>,
    pub lock_reason: Option<String>,
}

/// Local database metadata and free-chapter navigation neighbors for a target chapter URL.
#[derive(Debug, Clone, Default)]
struct StoredChapterContext {
    manga_id: Option<i64>,
    site_for_cache: Option<String>,
    display_name: Option<String>,
    prev: Option<String>,
    next: Option<String>,
    prev_free: Option<String>,
    next_free: Option<String>,
    access_state: ChapterAccessState,
    wait_free_at: Option<String>,
    scanlation_group: Option<String>,
}

fn find_neighbor_free_urls(
    chapters: &[ChapterRow],
    pos: usize,
) -> (Option<String>, Option<String>) {
    let prev_free = chapters
        .get(..pos)
        .and_then(|head| {
            head.iter().rev().find(|c| {
                ChapterAccessState::from_storage_str(&c.access_state) == ChapterAccessState::Free
            })
        })
        .map(|c| c.url.clone());

    let next_free = chapters
        .get(pos.saturating_add(1)..)
        .and_then(|tail| {
            tail.iter().find(|c| {
                ChapterAccessState::from_storage_str(&c.access_state) == ChapterAccessState::Free
            })
        })
        .map(|c| c.url.clone());

    (prev_free, next_free)
}

async fn load_stored_chapter_context(
    state: &AppState,
    chapter_url: &str,
    known_manga_id: Option<i64>,
    fallback_host: Option<String>,
) -> Result<StoredChapterContext, AppError> {
    let manga_id = match known_manga_id {
        Some(id) => Some(id),
        None => state.db.find_manga_id_by_chapter_url(chapter_url).await?,
    };

    let mut ctx = StoredChapterContext {
        manga_id,
        site_for_cache: fallback_host,
        ..StoredChapterContext::default()
    };

    if let Some(id) = manga_id {
        let (chapters, manga_row) =
            tokio::try_join!(state.db.list_chapters(id), state.db.get_manga_by_id(id))?;
        let target_norm = chapter_url.trim_end_matches('/');
        if let Some(pos) = chapters
            .iter()
            .position(|c| c.url.trim_end_matches('/') == target_norm)
        {
            let row = &chapters[pos];
            ctx.display_name = Some(row.name.clone());
            ctx.access_state = ChapterAccessState::from_storage_str(&row.access_state);
            ctx.wait_free_at.clone_from(&row.wait_free_at);
            ctx.scanlation_group.clone_from(&row.scanlation_group);
            if pos > 0 {
                ctx.prev = Some(chapters[pos - 1].url.clone());
            }
            if pos + 1 < chapters.len() {
                ctx.next = Some(chapters[pos + 1].url.clone());
            }
            let (prev_free, next_free) = find_neighbor_free_urls(&chapters, pos);
            ctx.prev_free = prev_free;
            ctx.next_free = next_free;
        }
        if let Some(site) = manga_row.map(|m| m.site) {
            ctx.site_for_cache = Some(site);
        }
    }

    Ok(ctx)
}

fn is_paywall_diagnostic(report: &SourceDiagnosticReport) -> bool {
    report.detected_page_type == UrlKind::PaywallPage
        || report.error_code == Some(SourceErrorCode::PaywallOrSubscriptionRequired)
}

fn is_paywall_or_locked_failure(
    err: &ScrapeError,
    report: &SourceDiagnosticReport,
    stored_state: ChapterAccessState,
) -> bool {
    if is_paywall_diagnostic(report) {
        return true;
    }
    let code = report.error_code.unwrap_or_else(|| err.error_code());
    if code == SourceErrorCode::PaywallOrSubscriptionRequired {
        return true;
    }
    stored_state.is_restricted()
        && matches!(
            code,
            SourceErrorCode::ChapterContentNotLoaded
                | SourceErrorCode::AccessDenied
                | SourceErrorCode::LoginRequired
                | SourceErrorCode::DrmProtectedContent
        )
}

fn extract_lock_reason(report: &SourceDiagnosticReport) -> Option<String> {
    report
        .explanation_en
        .as_deref()
        .or(report.title_en.as_deref())
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_owned)
}

fn build_locked_chapter_view(
    chapter_url: &str,
    fallback_name: Option<&str>,
    fallback_prev: Option<String>,
    fallback_next: Option<String>,
    ctx: &StoredChapterContext,
    access_state: ChapterAccessState,
    lock_reason: Option<String>,
) -> ChapterView {
    let name = ctx
        .display_name
        .clone()
        .or_else(|| {
            fallback_name
                .filter(|s| !s.trim().is_empty())
                .map(str::to_owned)
        })
        .unwrap_or_else(|| chapter_url.to_owned());

    ChapterView {
        url: chapter_url.to_owned(),
        name,
        images: Vec::new(),
        prev: fallback_prev.or_else(|| ctx.prev.clone()),
        next: fallback_next.or_else(|| ctx.next.clone()),
        prev_free: ctx.prev_free.clone(),
        next_free: ctx.next_free.clone(),
        manga_id: ctx.manga_id,
        access_state,
        wait_free_at: ctx.wait_free_at.clone(),
        scanlation_group: ctx.scanlation_group.clone(),
        lock_reason,
    }
}

/// Fetches a chapter's ordered image tokens and neighbor URLs, cancelling obsolete in-flight
/// primary loads if the user switches chapters rapidly.
///
/// # Errors
///
/// Returns [`AppError`] on invalid URL, scraping failure, superseded cancellation, or database error.
pub(crate) async fn get_chapter(
    state: &Arc<AppState>,
    raw_url: &str,
    known_manga_id: Option<i64>,
    priority: ChapterLoadPriority,
) -> Result<ChapterView, AppError> {
    get_chapter_inner(state, raw_url, known_manga_id, priority, None, None).await
}

/// Fetches a chapter while streaming incremental [`ChapterLoadEvent::PageReady`] events over
/// `on_event` whenever Tier 3 sliding-window Canvas extraction produces pages.
///
/// # Errors
///
/// Returns [`AppError`] on invalid URL, scraping failure, superseded cancellation, or database error.
pub(crate) async fn get_chapter_stream(
    state: &Arc<AppState>,
    raw_url: &str,
    known_manga_id: Option<i64>,
    priority: ChapterLoadPriority,
    request_id: Option<u64>,
    on_event: Channel<ChapterLoadEvent>,
) -> Result<ChapterView, AppError> {
    let _ = on_event.send(ChapterLoadEvent::Started {
        url: raw_url.to_owned(),
    });
    match get_chapter_inner(
        state,
        raw_url,
        known_manga_id,
        priority,
        request_id,
        Some(on_event.clone()),
    )
    .await
    {
        Ok(view) => Ok(view),
        Err(err) => {
            let _ = on_event.send(ChapterLoadEvent::Failed {
                message: err.to_string(),
            });
            Err(err)
        }
    }
}

fn advance_chapter_seq(state: &AppState) -> u64 {
    let mut next = 0_u64;
    state.chapter_cancel_tx.send_modify(|seq| {
        *seq = seq.saturating_add(1);
        next = *seq;
        state.chapter_load_seq.store(next, Ordering::Release);
    });
    next
}

struct ActiveChapterAbortGuard {
    state: Arc<AppState>,
    scoped_id: u64,
}

impl Drop for ActiveChapterAbortGuard {
    fn drop(&mut self) {
        if let Ok(mut active) = self.state.active_chapter_abort.lock()
            && active
                .as_ref()
                .is_some_and(|(active_id, _)| *active_id == self.scoped_id)
        {
            *active = None;
        }
    }
}

#[expect(
    clippy::too_many_lines,
    reason = "coordinates local archive dispatch, locked-chapter short-circuiting, streaming Tier 3 sink, scrape cancellation, and warm prefetch"
)]
async fn get_chapter_inner(
    state: &Arc<AppState>,
    raw_url: &str,
    known_manga_id: Option<i64>,
    priority: ChapterLoadPriority,
    request_id: Option<u64>,
    on_event: Option<Channel<ChapterLoadEvent>>,
) -> Result<ChapterView, AppError> {
    let (chapter_seq, primary_cancel_token, _abort_guard) =
        if priority == ChapterLoadPriority::Primary {
            let mut active = state
                .active_chapter_abort
                .lock()
                .expect("active_chapter_abort lock poisoned");
            // Validate stale request order BEFORE advancing `chapter_load_seq` so an out-of-order
            // IPC call can never cancel or supersede a newer primary chapter scrape.
            if let (Some(req_id), Some((prev_id, _))) = (request_id, active.as_ref())
                && *prev_id > req_id
            {
                return Err(AppError::Cancelled { code: "cancelled" });
            }
            if let Some((_, prev_token)) = active.take() {
                prev_token.cancel();
            }
            let next = advance_chapter_seq(state);
            let token = CancellationToken::new();
            let scoped_id = request_id.unwrap_or(next);
            *active = Some((scoped_id, token.clone()));
            drop(active);
            (
                next,
                Some(token),
                Some(ActiveChapterAbortGuard {
                    state: Arc::clone(state),
                    scoped_id,
                }),
            )
        } else {
            (state.chapter_load_seq.load(Ordering::Acquire), None, None)
        };

    if crate::services::comics::is_tachibk_url(raw_url.trim()) {
        return Err(AppError::NotFound {
            message: "This chapter is a metadata-only entry imported from a .tachibk backup with no local comic files linked yet. Attach local CBZ/CBR/PDF/folder files on the manga page to read offline.".to_owned(),
        });
    }

    if crate::services::comics::is_local_comic_url(raw_url.trim()) {
        let local_url = url::Url::parse(raw_url.trim()).map_err(|e| AppError::InvalidUrl {
            message: format!("invalid local comic chapter URL: {e}"),
        })?;
        let (chapter, manga_id) =
            crate::services::comics::load_local_chapter(state, &local_url).await?;
        let ctx = load_stored_chapter_context(
            state,
            chapter.url.as_str(),
            known_manga_id.or(Some(manga_id)),
            None,
        )
        .await?;
        let view = build_chapter_view_with_context(state, &chapter, &ctx);
        if let Some(ref channel) = on_event {
            let _ = channel.send(ChapterLoadEvent::Completed {
                chapter: Box::new(view.clone()),
                partial: false,
            });
        }
        return Ok(view);
    }

    let url = normalize_url(raw_url)?;
    let fetch_url = resolve_mirrored_chapter_url(state, &url).await;
    let fallback_host = fetch_url
        .host_str()
        .map(|h| h.trim_start_matches("www.").to_ascii_lowercase());
    let ctx =
        load_stored_chapter_context(state, url.as_str(), known_manga_id, fallback_host).await?;

    if ctx.access_state == ChapterAccessState::Locked {
        let view = build_locked_chapter_view(
            url.as_str(),
            None,
            None,
            None,
            &ctx,
            ChapterAccessState::Locked,
            None,
        );
        if let Some(ref channel) = on_event {
            let _ = channel.send(ChapterLoadEvent::Completed {
                chapter: Box::new(view.clone()),
                partial: false,
            });
        }
        return Ok(view);
    }

    let mut partial_extract = false;
    let cached_chapter = if let Some(cached) = state.chapters.get(&fetch_url).await {
        let missing_canvas = cached.images.iter().any(|img| {
            let s = img.url.as_str();
            s.starts_with(mangacore::CANVAS_CACHE_SCHEME_PREFIX) && !state.images.has_cached_url(s)
        });
        if missing_canvas {
            state.chapters.invalidate(&fetch_url).await;
            None
        } else {
            Some(cached)
        }
    } else {
        None
    };
    let chapter = if let Some(cached) = cached_chapter {
        cached
    } else {
        let policy = state.current_settings().await.headless_policy();
        let page_sink: Arc<dyn Tier3PageSink> = Arc::new(ImageCachePageSink {
            state: Arc::clone(state),
            chapter_url: fetch_url.clone(),
            manga_id: ctx.manga_id,
            site_for_cache: ctx.site_for_cache.clone(),
            on_event: on_event.clone(),
        });
        let scrape_res = tokio::time::timeout(
            CHAPTER_FETCH_TIMEOUT,
            fetch_chapter_respecting_cancel(
                state,
                &fetch_url,
                policy,
                priority,
                chapter_seq,
                primary_cancel_token.clone(),
                page_sink,
            ),
        )
        .await
        .map_err(|_| AppError::Timeout {
            message: format!(
                "Chapter load timed out after {}s ({})",
                CHAPTER_FETCH_TIMEOUT.as_secs(),
                fetch_url
            ),
            timeout_secs: CHAPTER_FETCH_TIMEOUT.as_secs(),
        })??;
        let fetched = match scrape_res {
            Ok((c, report)) => {
                partial_extract = report
                    .evidence
                    .iter()
                    .any(|e| e.starts_with("canvas_partial_pages="));
                if c.images.is_empty()
                    && (ctx.access_state.is_restricted() || is_paywall_diagnostic(&report))
                {
                    let effective_state = if ctx.access_state == ChapterAccessState::WaitFree {
                        ChapterAccessState::WaitFree
                    } else {
                        ChapterAccessState::Locked
                    };
                    let view = build_locked_chapter_view(
                        c.url.as_str(),
                        Some(c.name.as_str()),
                        c.prev.as_ref().map(|u| u.as_str().to_owned()),
                        c.next.as_ref().map(|u| u.as_str().to_owned()),
                        &ctx,
                        effective_state,
                        extract_lock_reason(&report),
                    );
                    if let Some(ref channel) = on_event {
                        let _ = channel.send(ChapterLoadEvent::Completed {
                            chapter: Box::new(view.clone()),
                            partial: false,
                        });
                    }
                    return Ok(view);
                }
                Arc::new(c)
            }
            Err(boxed) => {
                let (err, report) = *boxed;
                if matches!(err, mangacore::ScrapeError::Cancelled) {
                    return Err(AppError::Cancelled { code: "cancelled" });
                }
                if is_paywall_or_locked_failure(&err, &report, ctx.access_state) {
                    let effective_state = if ctx.access_state == ChapterAccessState::WaitFree {
                        ChapterAccessState::WaitFree
                    } else {
                        ChapterAccessState::Locked
                    };
                    let view = build_locked_chapter_view(
                        url.as_str(),
                        None,
                        None,
                        None,
                        &ctx,
                        effective_state,
                        extract_lock_reason(&report),
                    );
                    if let Some(ref channel) = on_event {
                        let _ = channel.send(ChapterLoadEvent::Completed {
                            chapter: Box::new(view.clone()),
                            partial: false,
                        });
                    }
                    return Ok(view);
                }
                let detail_json =
                    serde_json::to_string_pretty(&report).unwrap_or_else(|_| err.to_string());
                let r11_code = mangacore::ReasonCode::from_source_error(
                    report.error_code.unwrap_or_else(|| err.error_code()),
                );
                let r11_id = format!(
                    "fr-{}-{}",
                    report.timestamp_unix,
                    state.chapter_load_seq.load(Ordering::Relaxed)
                );
                let r11_attempts: Vec<mangacore::FailureAttemptTrace> = report
                    .strategies_attempted
                    .iter()
                    .map(|a| mangacore::FailureAttemptTrace {
                        layer_or_adapter: a
                            .adapter_id
                            .clone()
                            .unwrap_or_else(|| format!("{:?}", a.strategy).to_ascii_lowercase()),
                        outcome: a.outcome.clone(),
                        duration_ms: a.duration_ms,
                    })
                    .collect();
                let r11_report = mangacore::FailureReport {
                    id: r11_id.clone(),
                    timestamp: report.timestamp_unix,
                    url_masked: mangacore::mask_url_secrets(url.as_str(), &[]),
                    url_kind: "chapter_reader".to_owned(),
                    render_kind: "unknown".to_owned(),
                    attempts: r11_attempts,
                    alternation_rounds: Vec::new(),
                    reason_code: r11_code,
                    pipeline_version: mangacore::PIPELINE_VERSION,
                    app_version: env!("CARGO_PKG_VERSION").to_owned(),
                };
                let _ = state.db.record_failure_report(&r11_report).await;
                let mut app_err = AppError::from_scrape_and_report(&err, report.clone());
                if let AppError::SourceFailure {
                    report: ref mut fe, ..
                } = app_err
                {
                    fe.report_id = Some(r11_id);
                }
                let src = url
                    .host_str()
                    .map(|h| h.trim_start_matches("www.").to_ascii_lowercase());
                let redacted_url = redact_url_for_diagnostics(url.as_str());
                let _ = state
                    .db
                    .record_diagnostic_log(&NewDiagnosticLog {
                        level: "error".to_owned(),
                        category: app_err.category().to_owned(),
                        message: format!("Failed to load chapter pages ({:?})", report.error_code),
                        detail: Some(detail_json),
                        source: src,
                        chapter_url: Some(redacted_url.clone()),
                        failed_url: Some(redacted_url),
                        resolved_url: report.final_url.clone(),
                        http_status: report.http_status.map(i64::from),
                        adapter: report.adapter_name.clone(),
                        parsing_stage: report.failed_stage.clone(),
                        ..NewDiagnosticLog::default()
                    })
                    .await;
                return Err(app_err);
            }
        };
        if !partial_extract && !fetched.images.is_empty() {
            state
                .chapters
                .insert(fetch_url.clone(), Arc::clone(&fetched))
                .await;
        }
        fetched
    };

    let view = build_chapter_view_with_context(state, &chapter, &ctx);
    if let Some(ref channel) = on_event {
        let _ = channel.send(ChapterLoadEvent::Completed {
            chapter: Box::new(view.clone()),
            partial: partial_extract,
        });
    }

    // When prefetching the next chapter, warm its first few page images in the background at
    // Prefetch priority so flipping chapters paints page 1 immediately from RAM, aborting
    // immediately if the user navigates to a newer chapter or leaves the reader.
    if priority == ChapterLoadPriority::Prefetch
        && !view.images.is_empty()
        && state.chapter_load_seq.load(Ordering::Acquire) == chapter_seq
    {
        let tokens: Vec<String> = view
            .images
            .iter()
            .take(NEXT_CHAPTER_WARM_PAGES)
            .cloned()
            .collect();
        let state_ref = Arc::clone(state);
        tokio::spawn(async move {
            let mut cancel_rx = state_ref.chapter_cancel_tx.subscribe();
            let permit = tokio::select! {
                biased;
                () = wait_until_seq_superseded(&mut cancel_rx, chapter_seq) => return,
                res = NEXT_CHAPTER_WARM_SEM.acquire() => match res {
                    Ok(p) => p,
                    Err(_) => return,
                },
            };
            let _permit = permit;
            for tok in tokens {
                if state_ref.chapter_load_seq.load(Ordering::Acquire) != chapter_seq {
                    break;
                }
                prefetch_page_token_for_generation(&state_ref, &tok, chapter_seq).await;
            }
        });
    }

    Ok(view)
}

/// Cancels the in-flight primary chapter scrape matching `request_id` (or any active scrape when
/// `request_id` is `None`). Stale cancellation requests with an older ID are ignored so unordered
/// IPC cleanups can never abort a newer primary chapter fetch.
pub(crate) fn cancel_chapter_fetches(state: &AppState, request_id: Option<u64>) {
    let mut active = state
        .active_chapter_abort
        .lock()
        .expect("active_chapter_abort lock poisoned");
    if let Some(target_id) = request_id {
        let matches_active = active
            .as_ref()
            .is_some_and(|(active_id, _)| *active_id == target_id);
        if !matches_active {
            return;
        }
        if let Some((_, token)) = active.take() {
            token.cancel();
        }
        drop(active);
        let _ = advance_chapter_seq(state);
        return;
    }

    if let Some((_, token)) = active.take() {
        token.cancel();
    }
    drop(active);
    let _ = advance_chapter_seq(state);
}

async fn wait_until_seq_superseded(rx: &mut tokio::sync::watch::Receiver<u64>, expected_seq: u64) {
    loop {
        if *rx.borrow() > expected_seq {
            return;
        }
        if rx.changed().await.is_err() {
            return;
        }
    }
}

async fn fetch_chapter_respecting_cancel(
    state: &AppState,
    url: &url::Url,
    policy: mangacore::HeadlessPolicy,
    priority: ChapterLoadPriority,
    my_seq: u64,
    scoped_cancel: Option<CancellationToken>,
    page_sink: Arc<dyn Tier3PageSink>,
) -> Result<
    Result<
        (mangacore::Chapter, mangacore::SourceDiagnosticReport),
        Box<(mangacore::ScrapeError, mangacore::SourceDiagnosticReport)>,
    >,
    AppError,
> {
    if state.chapter_load_seq.load(Ordering::Acquire) > my_seq
        || scoped_cancel
            .as_ref()
            .is_some_and(CancellationToken::is_cancelled)
    {
        return Err(AppError::Cancelled { code: "cancelled" });
    }

    let req_priority = match priority {
        ChapterLoadPriority::Primary => RequestPriority::Foreground,
        ChapterLoadPriority::Prefetch => RequestPriority::Prefetch,
    };
    let mut rx = state.chapter_cancel_tx.subscribe();
    let cancel_token = scoped_cancel.unwrap_or_default();
    let cancel_for_watcher = cancel_token.clone();
    let cancel_for_direct = cancel_token.clone();

    tokio::select! {
        biased;
        () = async move {
            tokio::select! {
                () = wait_until_seq_superseded(&mut rx, my_seq) => {
                    cancel_for_watcher.cancel();
                }
                () = cancel_for_direct.cancelled() => {}
            }
        } => Err(AppError::Cancelled { code: "cancelled" }),
        res = state.registry.chapter_with_stream(
            url,
            policy,
            req_priority,
            Some(cancel_token),
            page_sink,
        ) => Ok(res),
    }
}

fn encode_chapter_page_tokens(
    chapter: &mangacore::Chapter,
    ctx: &StoredChapterContext,
    proxy_key: &[u8; 32],
) -> Vec<String> {
    chapter
        .images
        .iter()
        .map(|img| {
            encode_page_token(
                img,
                ctx.manga_id,
                ctx.site_for_cache.as_deref(),
                Some(chapter.url.as_str()),
                proxy_key,
            )
        })
        .collect()
}

fn build_chapter_view_with_context(
    state: &AppState,
    chapter: &mangacore::Chapter,
    ctx: &StoredChapterContext,
) -> ChapterView {
    let prev = chapter
        .prev
        .as_ref()
        .map(|u| u.as_str().to_owned())
        .or_else(|| ctx.prev.clone());
    let next = chapter
        .next
        .as_ref()
        .map(|u| u.as_str().to_owned())
        .or_else(|| ctx.next.clone());
    let display_name = ctx
        .display_name
        .clone()
        .unwrap_or_else(|| chapter.name.clone());

    let images = encode_chapter_page_tokens(chapter, ctx, &state.proxy_key);

    ChapterView {
        url: chapter.url.as_str().to_owned(),
        name: display_name,
        images,
        prev,
        next,
        prev_free: ctx.prev_free.clone(),
        next_free: ctx.next_free.clone(),
        manga_id: ctx.manga_id,
        access_state: ctx.access_state,
        wait_free_at: ctx.wait_free_at.clone(),
        scanlation_group: ctx.scanlation_group.clone(),
        lock_reason: None,
    }
}

fn infer_image_ext_and_mime(bytes: &[u8], declared_mime: &str) -> (&'static str, &'static str) {
    if let Ok(info) = mangacore::inspect_image_bytes(bytes) {
        return match info.format.mime_type() {
            "image/png" => ("png", "image/png"),
            "image/webp" => ("webp", "image/webp"),
            "image/gif" => ("gif", "image/gif"),
            "image/avif" => ("avif", "image/avif"),
            "image/bmp" => ("bmp", "image/bmp"),
            _ => ("jpg", "image/jpeg"),
        };
    }
    if let Some(kind) = infer::get(bytes) {
        return match kind.mime_type() {
            "image/png" => ("png", "image/png"),
            "image/webp" => ("webp", "image/webp"),
            "image/gif" => ("gif", "image/gif"),
            "image/avif" => ("avif", "image/avif"),
            "image/bmp" => ("bmp", "image/bmp"),
            "image/jpeg" => ("jpg", "image/jpeg"),
            _ => ("bin", "application/octet-stream"),
        };
    }
    let lower = declared_mime.to_ascii_lowercase();
    if lower.contains("png") {
        ("png", "image/png")
    } else if lower.contains("webp") {
        ("webp", "image/webp")
    } else if lower.contains("gif") {
        ("gif", "image/gif")
    } else if lower.contains("avif") {
        ("avif", "image/avif")
    } else {
        ("jpg", "image/jpeg")
    }
}

fn sanitize_slug(raw: &str) -> String {
    let mut out = String::with_capacity(raw.len().min(40));
    let mut prev_sep = false;
    for ch in raw.chars() {
        if ch.is_ascii_alphanumeric() {
            out.push(ch.to_ascii_lowercase());
            prev_sep = false;
        } else if !prev_sep && !out.is_empty() {
            out.push('_');
            prev_sep = true;
        }
        if out.len() >= 40 {
            break;
        }
    }
    let trimmed = out.trim_matches('_');
    if trimmed.is_empty() {
        "rtmaga".to_owned()
    } else {
        trimmed.to_owned()
    }
}

/// Saves a reader page image (reusing the cached disk copy without re-fetching when available)
/// directly to Android `MediaStore` Gallery or Windows Pictures/Downloads.
///
/// # Errors
///
/// Returns [`AppError`] if the image token is invalid, fetching fails, or saving to storage fails.
pub(crate) async fn download_reader_image(
    app: &AppHandle,
    state: &AppState,
    token: &str,
    manga_title: Option<&str>,
    page_index: Option<u32>,
) -> Result<SavedImageOutcome, AppError> {
    let (bytes, declared_mime, _verified) = resolve_image_bytes(state, token).await?;
    let (ext, mime) = infer_image_ext_and_mime(&bytes, &declared_mime);
    let slug = sanitize_slug(manga_title.unwrap_or("rtmaga"));
    let page_num = page_index.map_or(1, |idx| idx.saturating_add(1));
    let ts = crate::repo::now_unix_secs();
    let file_name = format!("{slug}_p{page_num:03}_{ts}.{ext}");
    let byte_len = u64::try_from(bytes.len()).unwrap_or(0);

    let cache_dir = app
        .path()
        .app_cache_dir()
        .unwrap_or_else(|_| state.data_dir.join("tmp"));
    let nonce: u64 = rand::random();
    let tmp_path = cache_dir.join(format!("rtmaga_img_{nonce:016x}.{ext}"));
    let tmp_for_write = tmp_path.clone();
    tokio::task::spawn_blocking(move || -> Result<(), AppError> {
        if let Some(parent) = tmp_for_write.parent() {
            std::fs::create_dir_all(parent).map_err(|e| AppError::Internal {
                message: format!("failed to prepare image cache dir: {e}"),
            })?;
        }
        std::fs::write(&tmp_for_write, &bytes).map_err(|e| AppError::Internal {
            message: format!("failed to stage image for gallery: {e}"),
        })
    })
    .await
    .map_err(|e| AppError::Internal {
        message: format!("image stage worker failed: {e}"),
    })??;

    let app_handle = app.clone();
    let tmp_for_save = tmp_path.clone();
    let file_name_for_save = file_name.clone();
    let res = tokio::task::spawn_blocking(move || {
        crate::android_env::save_image_to_gallery(
            &app_handle,
            &tmp_for_save,
            &file_name_for_save,
            mime,
        )
    })
    .await
    .map_err(|e| AppError::Internal {
        message: format!("gallery save worker failed: {e}"),
    })?;
    let _ = tokio::fs::remove_file(&tmp_path).await;
    let reply = res?;
    Ok(SavedImageOutcome {
        saved_path: reply.saved_path,
        file_name,
        bytes: byte_len,
    })
}

/// Persists a reader page image as the cover for `manga_id`, caching it persistently in the
/// `covers/` bucket so it survives transient chapter page purges, and returns a fresh signed
/// `cover_token` for immediate reactive UI updates.
///
/// # Errors
///
/// Returns [`AppError`] if the manga does not exist, the image token is invalid, or DB update fails.
pub(crate) async fn set_manga_cover_from_page(
    state: &AppState,
    manga_id: i64,
    token: &str,
) -> Result<SetCoverOutcome, AppError> {
    let row = state
        .db
        .get_manga_by_id(manga_id)
        .await?
        .ok_or_else(|| AppError::NotFound {
            message: format!("manga {manga_id} not found"),
        })?;

    let (bytes, declared_mime, verified) = resolve_image_bytes(state, token).await?;
    let (_ext, mime) = infer_image_ext_and_mime(&bytes, &declared_mime);
    let (thumb_bytes, thumb_ct) = compress_cover_thumbnail(Bytes::from(bytes), mime).await;

    let cover_url = if crate::services::comics::is_local_comic_url(&verified.url) {
        let ts = crate::repo::now_unix_secs();
        format!("http://local.comic/cover/custom/{manga_id}/{ts}")
    } else {
        verified.url.clone()
    };

    let cover_key = ImageCache::key_for_url(&cover_url);
    state
        .images
        .put_cover(
            &cover_key,
            &thumb_bytes,
            &thumb_ct,
            CacheEntryMeta {
                site: Some(&row.site),
                manga_id: Some(manga_id),
                is_cover: true,
                chapter_url: None,
            },
        )
        .await;

    state.db.set_manga_cover_url(manga_id, &cover_url).await?;

    let cover_token = encode_cover_token(
        &cover_url,
        &row.url,
        Some(manga_id),
        Some(&row.site),
        &state.proxy_key,
    );

    Ok(SetCoverOutcome {
        manga_id,
        cover_token,
    })
}

#[cfg(test)]
mod tests {
    use mangacore::{
        ChapterAccessState, ScrapeError, SourceDiagnosticReport, SourceErrorCode, UrlKind,
    };
    use url::Url;

    use super::{
        StoredChapterContext, build_locked_chapter_view, find_neighbor_free_urls,
        is_paywall_or_locked_failure, wait_until_seq_superseded,
    };
    use crate::repo::manga::ChapterRow;

    fn mk_row(url: &str, name: &str, idx: i64, access_state: &str) -> ChapterRow {
        ChapterRow {
            url: url.to_owned(),
            name: name.to_owned(),
            number: None,
            idx,
            read: 0,
            volume: None,
            published_at: None,
            language: None,
            source_id: None,
            access_state: access_state.to_owned(),
            scanlation_group: None,
            wait_free_at: None,
        }
    }

    #[test]
    fn finds_nearest_previous_and_next_free_chapters() {
        let rows = vec![
            mk_row("https://example.com/ch-1", "Ch 1", 0, "free"),
            mk_row("https://example.com/ch-2", "Ch 2", 1, "wait_free"),
            mk_row("https://example.com/ch-3", "Ch 3", 2, "locked"),
            mk_row("https://example.com/ch-4", "Ch 4", 3, "locked"),
            mk_row("https://example.com/ch-5", "Ch 5", 4, "free"),
        ];

        let (prev_free, next_free) = find_neighbor_free_urls(&rows, 2);
        assert_eq!(
            prev_free.as_deref(),
            Some("https://example.com/ch-1"),
            "must skip wait_free and resolve nearest previous free chapter"
        );
        assert_eq!(
            next_free.as_deref(),
            Some("https://example.com/ch-5"),
            "must skip locked and resolve nearest next free chapter"
        );

        let (first_prev, first_next) = find_neighbor_free_urls(&rows, 0);
        assert_eq!(
            first_prev, None,
            "first chapter has no previous free chapter"
        );
        assert_eq!(
            first_next.as_deref(),
            Some("https://example.com/ch-5"),
            "first chapter next_free skips intermediate restricted chapters"
        );
    }

    #[test]
    fn classifies_paywall_and_wait_free_failures_as_locked_state() {
        let url = Url::parse("https://example.com/ch-9").expect("valid test url");
        let missing_err = ScrapeError::MissingImages { url: url.clone() };

        let paywall_report = SourceDiagnosticReport::start(
            url.as_str(),
            UrlKind::PaywallPage,
            Some("example.com".to_owned()),
        );
        assert!(
            is_paywall_or_locked_failure(&missing_err, &paywall_report, ChapterAccessState::Free),
            "PaywallPage diagnostic must produce structured locked state"
        );

        let mut code_report = SourceDiagnosticReport::start(
            url.as_str(),
            UrlKind::ChapterPage,
            Some("example.com".to_owned()),
        );
        code_report.error_code = Some(SourceErrorCode::PaywallOrSubscriptionRequired);
        assert!(
            is_paywall_or_locked_failure(&missing_err, &code_report, ChapterAccessState::Free),
            "PaywallOrSubscriptionRequired error code must produce structured locked state"
        );

        let generic_report = SourceDiagnosticReport::start(
            url.as_str(),
            UrlKind::ChapterPage,
            Some("example.com".to_owned()),
        );
        assert!(
            !is_paywall_or_locked_failure(&missing_err, &generic_report, ChapterAccessState::Free),
            "generic missing-images failure on a free chapter must stay an error"
        );
        assert!(
            is_paywall_or_locked_failure(
                &missing_err,
                &generic_report,
                ChapterAccessState::WaitFree
            ),
            "missing images on a stored wait_free chapter must resolve to structured wait_free lock state"
        );
    }

    #[test]
    fn locked_chapter_view_preserves_navigation_and_metadata() {
        let ctx = StoredChapterContext {
            manga_id: Some(42),
            site_for_cache: Some("example.com".to_owned()),
            display_name: Some("Chapter 10".to_owned()),
            prev: Some("https://example.com/ch-9".to_owned()),
            next: Some("https://example.com/ch-11".to_owned()),
            prev_free: Some("https://example.com/ch-8".to_owned()),
            next_free: Some("https://example.com/ch-12".to_owned()),
            access_state: ChapterAccessState::WaitFree,
            wait_free_at: Some("23h".to_owned()),
            scanlation_group: Some("Official".to_owned()),
        };

        let view = build_locked_chapter_view(
            "https://example.com/ch-10",
            None,
            None,
            None,
            &ctx,
            ChapterAccessState::WaitFree,
            Some("Requires daily wait-free ticket".to_owned()),
        );
        assert!(
            view.images.is_empty(),
            "locked chapter view must contain zero broken image tokens"
        );
        assert_eq!(
            view.access_state,
            ChapterAccessState::WaitFree,
            "access_state must match WaitFree"
        );
        assert_eq!(
            view.prev_free.as_deref(),
            Some("https://example.com/ch-8"),
            "prev_free must be preserved"
        );
        assert_eq!(
            view.next_free.as_deref(),
            Some("https://example.com/ch-12"),
            "next_free must be preserved"
        );
        assert_eq!(
            view.wait_free_at.as_deref(),
            Some("23h"),
            "wait_free_at must be preserved"
        );
        assert_eq!(
            view.lock_reason.as_deref(),
            Some("Requires daily wait-free ticket"),
            "lock_reason must be preserved"
        );
    }

    #[test]
    fn encodes_page_headers_into_signed_chapter_tokens() {
        use mangacore::{Chapter, PageImage};

        use super::encode_chapter_page_tokens;
        use crate::image_proxy::verify_image_token;

        let key = [17_u8; 32];
        let ep_url = Url::parse("https://viewer.example.invalid/viewer/stories/900001")
            .expect("valid synthetic story url");
        let mut page = PageImage::simple(
            Url::parse("https://cdn.example.invalid/demo/p01.jpg").expect("valid synthetic image"),
            Vec::new(),
            ep_url.clone(),
        );
        page.headers
            .insert("X-Requested-With".to_owned(), "viewer-demo".to_owned());

        let chapter = Chapter {
            url: ep_url,
            name: "Episode 1".to_owned(),
            images: vec![page.clone()],
            prev: None,
            next: None,
            manga_url: None,
            is_partial: false,
            has_signed_urls: false,
        };
        let ctx = StoredChapterContext {
            manga_id: Some(77),
            site_for_cache: Some("viewer.example.invalid".to_owned()),
            ..StoredChapterContext::default()
        };

        let tokens = encode_chapter_page_tokens(&chapter, &ctx, &key);
        assert_eq!(tokens.len(), 1, "must produce one signed token per page");
        let verified = verify_image_token(&tokens[0], &key).expect("chapter page token verifies");
        assert_eq!(
            verified.headers, page.headers,
            "reader token registration must forward per-page headers"
        );
        assert_eq!(
            verified.referer,
            page.referer.as_str(),
            "reader token registration must forward page.referer"
        );
    }

    #[tokio::test]
    async fn superseded_chapter_generation_cancels_stale_prefetch_waiters_immediately() {
        let (tx, mut rx) = tokio::sync::watch::channel(1_u64);
        let waiter = tokio::spawn(async move {
            wait_until_seq_superseded(&mut rx, 1).await;
        });

        let _ = tx.send(2);
        tokio::time::timeout(std::time::Duration::from_millis(500), waiter)
            .await
            .expect("stale chapter prefetch watcher must cancel promptly when newer chapter opens")
            .expect("watcher task must not panic");
    }
}
