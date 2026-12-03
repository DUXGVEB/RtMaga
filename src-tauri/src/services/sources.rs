//! Saved source onboarding, catalog browsing, dynamic per-website filter discovery,
//! parallel multi-source search, and supplemental visibility isolation.

use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, LazyLock};
use std::time::Duration;

use mangacore::{
    CancellationToken, CatalogFilterQuery, CatalogPage, CmsKind, HttpClient, JpPortalEngine, Manga,
    RequestPriority, Resolved, SiteFilterSchema, browse_or_filter_cms, browse_or_search_cms,
    default_filter_schema_for_adapter, detect_site_structure, jp_portal_catalog,
    match_builtin_adapter_id, merge_filter_schemas, normalize_source_root, normalize_url,
    parse::filters::extract_filter_schema_from_html, parse::meta::detect_adult_signals,
};
use serde::Serialize;
use tauri::ipc::Channel;
use tokio::sync::{Semaphore, watch};
use tokio::task::JoinSet;
use url::Url;

/// Monotonic generation counter cancelling obsolete background catalog next-page prefetches
/// whenever the user browses a different source/page, changes filters, edits sources, or starts
/// a new search.
static CATALOG_PREFETCH_GEN: AtomicU64 = AtomicU64::new(0);
static CATALOG_PREFETCH_TX: LazyLock<watch::Sender<u64>> = LazyLock::new(|| {
    let (tx, _rx) = watch::channel(0_u64);
    tx
});

/// Per-visibility-scope generation counters cancelling superseded multi-source searches so rapid
/// query changes abort in-flight upstream requests instead of saturating connections.
static MULTI_SEARCH_MAIN_GEN: AtomicU64 = AtomicU64::new(0);
static MULTI_SEARCH_MAIN_TX: LazyLock<watch::Sender<u64>> = LazyLock::new(|| {
    let (tx, _rx) = watch::channel(0_u64);
    tx
});
static MULTI_SEARCH_SUPP_GEN: AtomicU64 = AtomicU64::new(0);
static MULTI_SEARCH_SUPP_TX: LazyLock<watch::Sender<u64>> = LazyLock::new(|| {
    let (tx, _rx) = watch::channel(0_u64);
    tx
});
static MULTI_SEARCH_ALL_GEN: AtomicU64 = AtomicU64::new(0);
static MULTI_SEARCH_ALL_TX: LazyLock<watch::Sender<u64>> = LazyLock::new(|| {
    let (tx, _rx) = watch::channel(0_u64);
    tx
});

fn bump_catalog_prefetch_gen() -> u64 {
    let next = CATALOG_PREFETCH_GEN.fetch_add(1, Ordering::AcqRel) + 1;
    let _ = CATALOG_PREFETCH_TX.send(next);
    next
}

fn multi_search_scope_channel(
    filter: VisibilityFilter,
) -> (&'static AtomicU64, &'static watch::Sender<u64>) {
    match filter {
        VisibilityFilter::MainOnly => (&MULTI_SEARCH_MAIN_GEN, &MULTI_SEARCH_MAIN_TX),
        VisibilityFilter::SupplementalOnly => (&MULTI_SEARCH_SUPP_GEN, &MULTI_SEARCH_SUPP_TX),
        VisibilityFilter::All => (&MULTI_SEARCH_ALL_GEN, &MULTI_SEARCH_ALL_TX),
    }
}

use crate::cache::ImageCache;
use crate::cache::catalog::CatalogCache;
use crate::cache::image::CacheEntryMeta;
use crate::error::AppError;
use crate::image_proxy::encode_cover_token;
use crate::repo::Database;
use crate::repo::sources::{
    SavedSourceRow, SourcePlacement, UpdateSavedSource, UpsertSavedSource, VisibilityFilter,
    VisibilityPatch,
};
use crate::services::library::{
    CatalogEntryView, CatalogPageView, enrich_and_cache_catalog_view, map_catalog_view,
};
use crate::state::AppState;

/// Source item rendered in the UI Sources list or Settings -> Supplemental Sources.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct SavedSourceView {
    pub id: i64,
    pub source_key: String,
    pub display_name: String,
    pub base_url: String,
    pub source_kind: String,
    pub parser_ref: Option<String>,
    pub search_template: Option<String>,
    pub icon_token: Option<String>,
    pub is_enabled: bool,
    pub is_supplemental: bool,
    pub manual_visibility: bool,
    pub created_at: i64,
    pub updated_at: i64,
    pub filter_schema: SiteFilterSchema,
}

/// Per-source search results group in a multi-source parallel keyword search.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct SourceSearchGroupView {
    pub source: SavedSourceView,
    pub entries: Vec<CatalogEntryView>,
    pub error: Option<String>,
}

/// Aggregated response for parallel keyword search across enabled saved sources.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct MultiSourceSearchResponse {
    pub query: String,
    pub groups: Vec<SourceSearchGroupView>,
}

/// Incremental streaming event emitted per source during multi-source keyword search.
#[derive(Debug, Clone, Serialize)]
#[serde(tag = "event", rename_all = "camelCase")]
#[non_exhaustive]
pub(crate) enum SourceSearchStreamEvent {
    /// Emitted once immediately before spawning per-source search tasks.
    Started { query: String, total: usize },
    /// Emitted as soon as an individual source finishes (or times out/errors).
    Group {
        group: Box<SourceSearchGroupView>,
        done: usize,
        total: usize,
    },
    /// Emitted once all sources have completed.
    Finished { query: String, total: usize },
}

/// Detached runtime dependencies for zero-latency background source recording.
#[derive(Debug, Clone)]
pub(crate) struct AutoRecordDeps {
    pub db: Database,
    pub http: HttpClient,
    pub images: ImageCache,
    pub max_mb: u32,
}

/// Returns built-in baseline [`SiteFilterSchema`] for known first-party adapters.
pub(crate) fn default_schema_for_host_or_parser(
    host: Option<&str>,
    parser_ref: Option<&str>,
) -> SiteFilterSchema {
    let base = default_filter_schema_for_adapter(parser_ref, host);
    if base.tags.is_empty()
        && base.filter_endpoint.is_none()
        && (parser_ref == Some("moetruyen")
            || host.is_some_and(|h| {
                mangacore::source::moetruyen::is_moetruyen_host(&h.to_ascii_lowercase())
            }))
        && let Ok(url) = Url::parse(&format!("https://{}", host.unwrap_or("moetruyen.net")))
    {
        return mangacore::source::moetruyen::moetruyen_filter_schema(&url, None);
    }
    base
}

/// Lists saved sources filtered by visibility bucket (`main_only`, `supplemental_only`, `all`).
///
/// # Errors
///
/// Returns [`AppError::Db`] on SQLite failure.
pub(crate) async fn list_saved_sources(
    state: &AppState,
    filter: VisibilityFilter,
) -> Result<Vec<SavedSourceView>, AppError> {
    let rows = state.db.list_saved_sources(filter).await?;
    Ok(rows
        .into_iter()
        .map(|row| map_saved_source_view(row, &state.proxy_key))
        .collect())
}

/// Probes `raw_url` using structure-first CMS classification + dynamic filter discovery + favicon caching,
/// and saves the source into SQLite.
///
/// # Errors
///
/// Returns [`AppError`] on invalid/disallowed URL or SQLite failure.
pub(crate) async fn add_saved_source(
    state: &AppState,
    raw_url: &str,
    custom_name: Option<&str>,
    placement: SourcePlacement,
) -> Result<SavedSourceView, AppError> {
    let http = state.registry.http();
    let outcome = detect_site_structure(http, raw_url)
        .await
        .map_err(AppError::from)?;
    let max_mb = state.current_settings().await.cache.max_mb;

    let chosen_icon = resolve_and_cache_icon(
        http,
        &state.images,
        &outcome.icon_candidates,
        &outcome.base_url,
        max_mb,
    )
    .await;

    if let Some(h) = outcome.base_url.host_str() {
        let _ = state
            .db
            .merge_host_filter_schema(h, &outcome.filter_schema)
            .await;
    }

    let display_name = custom_name
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or(outcome.display_name.as_str());
    let source_key = build_source_key(
        outcome.kind,
        outcome.parser_ref.as_deref(),
        &outcome.base_url,
    );
    let saved = state
        .db
        .upsert_discovered_source(&UpsertSavedSource {
            source_key: &source_key,
            display_name,
            base_url: outcome.base_url.as_str(),
            source_kind: outcome.kind.as_storage_str(),
            parser_ref: outcome.parser_ref.as_deref(),
            search_template: outcome.search_template.as_deref(),
            icon_url: chosen_icon.as_deref(),
            detected_adult: outcome.adult_detected,
            placement,
            prefer_new_name: custom_name.is_some_and(|s| !s.trim().is_empty()),
            filter_schema: Some(&outcome.filter_schema),
        })
        .await?;

    Ok(map_saved_source_view(saved, &state.proxy_key))
}

/// Updates user-editable source metadata (name, mirror `base_url`, enabled flag, or Main/Supplemental placement).
///
/// # Errors
///
/// Returns [`AppError`] on invalid mirror URL, missing source, or SQLite failure.
pub(crate) async fn update_saved_source(
    state: &AppState,
    id: i64,
    display_name: Option<&str>,
    base_url: Option<&str>,
    is_enabled: Option<bool>,
    visibility: VisibilityPatch,
) -> Result<SavedSourceView, AppError> {
    let row = state
        .db
        .update_saved_source(
            id,
            &UpdateSavedSource {
                display_name,
                base_url,
                is_enabled,
                visibility,
            },
        )
        .await?;
    state.catalogs.invalidate_all();
    bump_catalog_prefetch_gen();
    Ok(map_saved_source_view(row, &state.proxy_key))
}

/// Deletes a saved source by ID.
///
/// # Errors
///
/// Returns [`AppError::Db`] on SQLite failure.
pub(crate) async fn delete_saved_source(state: &AppState, id: i64) -> Result<(), AppError> {
    state.catalogs.invalidate_all();
    bump_catalog_prefetch_gen();
    state.db.delete_saved_source(id).await
}

async fn probe_html_filter_schema(
    http: &HttpClient,
    base_url: &Url,
    kind: Option<CmsKind>,
) -> Option<SiteFilterSchema> {
    let mut candidates = vec![base_url.clone()];
    if base_url
        .host_str()
        .is_some_and(|h| mangacore::source::moetruyen::is_moetruyen_host(&h.to_ascii_lowercase()))
        && let Ok(manga_url) = base_url.join("/manga")
    {
        candidates.insert(0, manga_url);
    }
    let mut combined = SiteFilterSchema::default();
    for target in candidates {
        let Ok(Ok(page)) =
            tokio::time::timeout(Duration::from_secs(6), http.fetch_html(&target)).await
        else {
            continue;
        };
        let extracted = extract_filter_schema_from_html(&page.html, &page.final_url, kind);
        combined = merge_filter_schemas(Some(&combined), extracted);
        if !combined.tags.is_empty() {
            return Some(combined);
        }
    }
    (!combined.tags.is_empty() || !combined.extra_axes.is_empty()).then_some(combined)
}

/// Returns (and lazily discovers if not yet cached) the dynamic per-website [`SiteFilterSchema`]
/// for either a saved `source_id` or an arbitrary pasted `raw_url` so the multi-tag filter bar
/// is ready as soon as the user selects a source or types a website link.
///
/// # Errors
///
/// Returns [`AppError`] on invalid URL or network failure when probing an unseen website.
pub(crate) async fn get_web_filter_schema(
    state: &AppState,
    source_id: Option<i64>,
    raw_url: Option<&str>,
) -> Result<SiteFilterSchema, AppError> {
    if let Some(sid) = source_id {
        let row =
            state
                .db
                .get_saved_source_by_id(sid)
                .await?
                .ok_or_else(|| AppError::NotFound {
                    message: format!("saved source {sid} not found"),
                })?;
        let view = map_saved_source_view(row.clone(), &state.proxy_key);
        if !view.filter_schema.tags.is_empty() {
            return Ok(view.filter_schema);
        }
        let mut discovered = view.filter_schema.clone();
        if let Ok(outcome) = detect_site_structure(state.registry.http(), &row.base_url).await {
            discovered = merge_filter_schemas(Some(&discovered), outcome.filter_schema);
        }
        if discovered.tags.is_empty()
            && let Ok(base_parsed) = Url::parse(&row.base_url)
        {
            let kind = Some(CmsKind::from_storage_str(&row.source_kind));
            if let Some(probed) =
                probe_html_filter_schema(state.registry.http(), &base_parsed, kind).await
            {
                discovered = merge_filter_schemas(Some(&discovered), probed);
            }
        }
        if !discovered.tags.is_empty() || !discovered.extra_axes.is_empty() {
            let merged = state
                .db
                .merge_saved_source_filter_schema(sid, &discovered)
                .await?;
            if let Ok(parsed) = Url::parse(&row.base_url)
                && let Some(h) = parsed.host_str()
            {
                let _ = state.db.merge_host_filter_schema(h, &merged).await;
            }
            return Ok(merge_filter_schemas(Some(&view.filter_schema), merged));
        }
        return Ok(discovered);
    }

    let Some(url_str) = raw_url.map(str::trim).filter(|s| !s.is_empty()) else {
        return Ok(SiteFilterSchema::default());
    };
    let parsed = normalize_url(url_str).map_err(AppError::from)?;
    let host = parsed.host_str().unwrap_or("");
    let mut schema = default_schema_for_host_or_parser(Some(host), None);

    if let Ok(Some(saved)) = state.db.find_matching_saved_source(None, Some(host)).await
        && let Some(ref json) = saved.filter_schema_json
        && let Ok(s) = serde_json::from_str::<SiteFilterSchema>(json)
    {
        schema = merge_filter_schemas(Some(&schema), s);
    }
    if let Ok(Some(cached)) = state.db.get_host_filter_schema(host).await {
        schema = merge_filter_schemas(Some(&schema), cached);
    }
    if !schema.tags.is_empty() {
        return Ok(schema);
    }

    if let Ok(outcome) = detect_site_structure(state.registry.http(), parsed.as_str()).await {
        schema = merge_filter_schemas(Some(&schema), outcome.filter_schema);
    }
    if schema.tags.is_empty()
        && let Some(probed) = probe_html_filter_schema(state.registry.http(), &parsed, None).await
    {
        schema = merge_filter_schemas(Some(&schema), probed);
    }
    if !schema.tags.is_empty() || !schema.extra_axes.is_empty() {
        let merged = state.db.merge_host_filter_schema(host, &schema).await?;
        return Ok(merge_filter_schemas(Some(&schema), merged));
    }

    Ok(schema)
}

/// Browses, searches, or applies multi-tag/chapter/recency filters against a single saved source,
/// backed by RAM `CatalogCache` and next-page prefetching.
///
/// # Errors
///
/// Returns [`AppError`] when the source does not exist or upstream resolution fails.
#[expect(
    clippy::fn_params_excessive_bools,
    reason = "force_refresh flag bypasses RAM CatalogCache on explicit user refresh"
)]
pub(crate) async fn browse_saved_source(
    state: &Arc<AppState>,
    source_id: i64,
    query: Option<&str>,
    filters: Option<CatalogFilterQuery>,
    page: u32,
    force_refresh: bool,
) -> Result<CatalogPageView, AppError> {
    bump_catalog_prefetch_gen();
    let row = state
        .db
        .get_saved_source_by_id(source_id)
        .await?
        .ok_or_else(|| AppError::NotFound {
            message: format!("saved source {source_id} not found"),
        })?;
    let base_url = Url::parse(&row.base_url).map_err(|e| AppError::InvalidUrl {
        message: e.to_string(),
    })?;
    let kind = CmsKind::from_storage_str(&row.source_kind);
    let target_page = page.max(1);

    let mut effective_filters = filters.unwrap_or_default().normalized();
    if let Some(q) = query.map(str::trim).filter(|s| !s.is_empty()) {
        effective_filters.query = Some(q.to_owned());
    }
    effective_filters = effective_filters.normalized();

    let cache_key = CatalogCache::source_key(source_id, target_page, &effective_filters);
    if !force_refresh && let Some(cached) = state.catalogs.get(&cache_key).await {
        return Ok(cached);
    }

    let known_schema = build_saved_source_schema(&row);
    let mut cat = browse_or_filter_cms(
        state.registry.http(),
        kind,
        &base_url,
        None,
        row.parser_ref.as_deref(),
        row.search_template.as_deref(),
        Some(&known_schema),
        &effective_filters,
        target_page,
    )
    .await
    .map_err(AppError::from)?;

    if cat.site_name.trim().is_empty() || cat.site_name == cat.site.as_storage_key() {
        cat.site_name.clone_from(&row.display_name);
    }

    Ok(enrich_and_cache_catalog_view(state, cat, Some(source_id), Some(cache_key)).await)
}

async fn wait_until_gen_superseded(rx: &mut watch::Receiver<u64>, expected: u64) {
    loop {
        if *rx.borrow() != expected {
            return;
        }
        if rx.changed().await.is_err() {
            return;
        }
    }
}

/// Returns `true` only when `url` represents an unfiltered source catalog/pagination page
/// (no search/tag/category path segments and no filter query params beyond `page`/`offset`).
///
/// Used to prevent next-page prefetch of filtered pages from overwriting the unfiltered
/// `src:{sid}|p:{page}|f:...` RAM cache entry.
pub(crate) fn is_unfiltered_catalog_url(url: &Url) -> bool {
    let path_low = url.path().to_ascii_lowercase();
    if [
        "/tim-kiem",
        "/tim-truyen-nang-cao",
        "/the-loai/",
        "/genre/",
        "/genres/",
        "/manga-genre/",
        "/tag/",
        "/tags/",
        "/category/",
        "/danh-muc/",
        "/search",
    ]
    .iter()
    .any(|seg| path_low.contains(seg))
    {
        return false;
    }
    url.query_pairs().all(|(k, v)| {
        v.trim().is_empty()
            || matches!(k.to_ascii_lowercase().as_str(), "page" | "paged" | "offset")
    })
}

/// Spawns a low-priority background prefetch of `next_url` into `state.catalogs` so clicking
/// "Next Page" renders instantaneously without competing with visible cover image streams.
///
/// Automatically aborts immediately if a newer catalog navigation, source edit/delete, or search
/// supersedes this prefetch generation.
pub(crate) fn spawn_next_catalog_page_prefetch(
    state: Arc<AppState>,
    next_url: Url,
    source_id: Option<i64>,
) {
    let my_gen = bump_catalog_prefetch_gen();
    let mut cancel_rx = CATALOG_PREFETCH_TX.subscribe();
    let empty_filters = CatalogFilterQuery::default();
    let expected_page = mangacore::extract_page_number_from_url(&next_url).unwrap_or(2);
    let url_key = CatalogCache::url_key(next_url.as_str(), expected_page, &empty_filters);
    let allow_source_cache = is_unfiltered_catalog_url(&next_url);
    let src_expected_key = if allow_source_cache {
        source_id.map(|sid| CatalogCache::source_key(sid, expected_page, &empty_filters))
    } else {
        None
    };

    tokio::spawn(async move {
        // Yield briefly so the active page's IPC response and visible `<img>` requests go first,
        // aborting immediately if a newer catalog navigation supersedes this prefetch.
        let prefetch_work = async {
            tokio::time::sleep(Duration::from_millis(320)).await;
            if CATALOG_PREFETCH_GEN.load(Ordering::Acquire) != my_gen {
                return;
            }
            if state.catalogs.get(&url_key).await.is_some() {
                return;
            }
            if let Some(ref sk) = src_expected_key
                && state.catalogs.get(sk).await.is_some()
            {
                return;
            }
            let policy = state.current_settings().await.headless_policy();
            if CATALOG_PREFETCH_GEN.load(Ordering::Acquire) != my_gen {
                return;
            }
            if let Ok(Resolved::Catalog(cat)) = state
                .registry
                .resolve_with_priority(next_url.as_str(), policy, RequestPriority::Prefetch)
                .await
            {
                if CATALOG_PREFETCH_GEN.load(Ordering::Acquire) != my_gen {
                    return;
                }
                let host = cat.url.host_str().unwrap_or("").to_owned();
                let mut merged_cat = *cat;
                let base_schema = default_schema_for_host_or_parser(Some(&host), None);
                merged_cat.filter_schema =
                    merge_filter_schemas(Some(&base_schema), merged_cat.filter_schema);
                if let Ok(Some(cached_host)) = state.db.get_host_filter_schema(&host).await {
                    merged_cat.filter_schema =
                        merge_filter_schemas(Some(&cached_host), merged_cat.filter_schema);
                }
                let actual_page = merged_cat.pagination.current_page;
                let final_is_unfiltered = is_unfiltered_catalog_url(&merged_cat.url);
                let actual_key =
                    CatalogCache::url_key(merged_cat.url.as_str(), actual_page, &empty_filters);
                let view = map_catalog_view(merged_cat, source_id, &state.proxy_key);
                state
                    .catalogs
                    .insert(actual_key.clone(), view.clone())
                    .await;
                if actual_key != url_key {
                    state.catalogs.insert(url_key, view.clone()).await;
                }
                // Populate `src:{sid}|p:{page}|f:...` keys ONLY for genuinely unfiltered pages
                // so filtered tag/search pages never poison the unfiltered source cache.
                if allow_source_cache
                    && final_is_unfiltered
                    && let Some(sid) = source_id
                {
                    let src_actual_key = CatalogCache::source_key(sid, actual_page, &empty_filters);
                    state.catalogs.insert(src_actual_key, view.clone()).await;
                    if actual_page != expected_page
                        && let Some(sk) = src_expected_key
                    {
                        state.catalogs.insert(sk, view).await;
                    }
                }
            }
        };

        tokio::select! {
            biased;
            () = wait_until_gen_superseded(&mut cancel_rx, my_gen) => {}
            () = prefetch_work => {}
        }
    });
}

const MULTI_SEARCH_CONCURRENCY: usize = 6;
const MULTI_SEARCH_SOURCE_TIMEOUT: Duration = Duration::from_secs(8);

/// Searches in parallel (capped at 6 concurrent requests, 8s timeout each) across all enabled
/// saved sources inside the requested visibility bucket, streaming each source's results as soon
/// as it finishes via `on_event`.
///
/// # Errors
///
/// Returns [`AppError::InvalidUrl`] if `query` is empty or [`AppError::Db`] on SQLite failure.
pub(crate) async fn search_across_sources_stream(
    state: &Arc<AppState>,
    query: &str,
    filter: VisibilityFilter,
    on_event: Channel<SourceSearchStreamEvent>,
) -> Result<MultiSourceSearchResponse, AppError> {
    search_across_sources_inner(state, query, filter, Some(on_event)).await
}

/// Searches in parallel (capped at 6 concurrent requests, 8s timeout each) across all enabled
/// saved sources inside the requested visibility bucket.
///
/// # Errors
///
/// Returns [`AppError::InvalidUrl`] if `query` is empty or [`AppError::Db`] on SQLite failure.
pub(crate) async fn search_across_sources(
    state: &Arc<AppState>,
    query: &str,
    filter: VisibilityFilter,
) -> Result<MultiSourceSearchResponse, AppError> {
    search_across_sources_inner(state, query, filter, None).await
}

#[expect(
    clippy::too_many_lines,
    reason = "coordinates scope cancellation, bounded JoinSet streaming, and deterministic result ordering"
)]
async fn search_across_sources_inner(
    state: &Arc<AppState>,
    query: &str,
    filter: VisibilityFilter,
    on_event: Option<Channel<SourceSearchStreamEvent>>,
) -> Result<MultiSourceSearchResponse, AppError> {
    let clean_q = query.trim();
    if clean_q.is_empty() {
        return Err(AppError::InvalidUrl {
            message: "search keyword must not be empty".to_owned(),
        });
    }

    bump_catalog_prefetch_gen();
    let (scope_gen, scope_tx) = multi_search_scope_channel(filter);
    let my_gen = scope_gen.fetch_add(1, Ordering::AcqRel) + 1;
    let _ = scope_tx.send(my_gen);
    let mut cancel_rx = scope_tx.subscribe();
    let cancel_token = CancellationToken::new();

    let sources: Vec<SavedSourceRow> = state
        .db
        .list_saved_sources(filter)
        .await?
        .into_iter()
        .filter(|s| s.is_enabled != 0)
        .collect();

    let total = sources.len();
    if let Some(ref ch) = on_event {
        let _ = ch.send(SourceSearchStreamEvent::Started {
            query: clean_q.to_owned(),
            total,
        });
    }

    if sources.is_empty() {
        if let Some(ref ch) = on_event {
            let _ = ch.send(SourceSearchStreamEvent::Finished {
                query: clean_q.to_owned(),
                total: 0,
            });
        }
        return Ok(MultiSourceSearchResponse {
            query: clean_q.to_owned(),
            groups: Vec::new(),
        });
    }

    let sem = Arc::new(Semaphore::new(MULTI_SEARCH_CONCURRENCY));
    let mut set = JoinSet::new();

    for (idx, row) in sources.into_iter().enumerate() {
        let permit_sem = Arc::clone(&sem);
        let state_ref = Arc::clone(state);
        let q_owned = clean_q.to_owned();
        let task_cancel = cancel_token.clone();
        set.spawn(async move {
            let Ok(_permit) = permit_sem.acquire().await else {
                return (
                    idx,
                    SourceSearchGroupView {
                        source: map_saved_source_view(row, &state_ref.proxy_key),
                        entries: Vec::new(),
                        error: Some("cancelled".to_owned()),
                    },
                );
            };
            let group = search_single_source(&state_ref, row, &q_owned, task_cancel).await;
            (idx, group)
        });
    }

    let mut ordered: Vec<(usize, SourceSearchGroupView)> = Vec::with_capacity(total);
    let mut done = 0_usize;
    loop {
        let next = tokio::select! {
            biased;
            () = wait_until_gen_superseded(&mut cancel_rx, my_gen) => {
                cancel_token.cancel();
                set.abort_all();
                break;
            }
            res = set.join_next() => res,
        };
        let Some(res) = next else {
            break;
        };
        if let Ok((idx, group)) = res {
            done += 1;
            if let Some(ref ch) = on_event {
                let _ = ch.send(SourceSearchStreamEvent::Group {
                    group: Box::new(group.clone()),
                    done,
                    total,
                });
            }
            ordered.push((idx, group));
        }
    }
    ordered.sort_by(|a, b| {
        let a_has = !a.1.entries.is_empty();
        let b_has = !b.1.entries.is_empty();
        b_has.cmp(&a_has).then_with(|| a.0.cmp(&b.0))
    });

    if let Some(ref ch) = on_event {
        let _ = ch.send(SourceSearchStreamEvent::Finished {
            query: clean_q.to_owned(),
            total,
        });
    }

    Ok(MultiSourceSearchResponse {
        query: clean_q.to_owned(),
        groups: ordered.into_iter().map(|(_, g)| g).collect(),
    })
}

async fn search_single_source(
    state: &AppState,
    row: SavedSourceRow,
    query: &str,
    cancel: CancellationToken,
) -> SourceSearchGroupView {
    let source_id = row.id;
    let view = map_saved_source_view(row.clone(), &state.proxy_key);
    let Ok(base_url) = Url::parse(&row.base_url) else {
        return SourceSearchGroupView {
            source: view,
            entries: Vec::new(),
            error: Some("invalid base url".to_owned()),
        };
    };
    let kind = CmsKind::from_storage_str(&row.source_kind);
    let http = state.registry.http().with_cancellation(cancel);
    let fut = browse_or_search_cms(
        &http,
        kind,
        &base_url,
        row.parser_ref.as_deref(),
        row.search_template.as_deref(),
        Some(query),
        1,
    );

    match tokio::time::timeout(MULTI_SEARCH_SOURCE_TIMEOUT, fut).await {
        Ok(Ok(cat)) => {
            let mapped = map_catalog_view(cat, Some(source_id), &state.proxy_key);
            SourceSearchGroupView {
                source: view,
                entries: mapped.entries,
                error: None,
            }
        }
        Ok(Err(err)) => SourceSearchGroupView {
            source: view,
            entries: Vec::new(),
            error: Some(err.to_string()),
        },
        Err(_) => SourceSearchGroupView {
            source: view,
            entries: Vec::new(),
            error: Some("timeout (8s)".to_owned()),
        },
    }
}

struct AutoSourceRecord {
    url: Url,
    site_label: String,
    source_key_hint: String,
    search_tmpl: Option<String>,
    adult_hint: bool,
    initial_schema: Option<SiteFilterSchema>,
}

/// Spawns non-blocking background source recording when a manga is resolved.
pub(crate) fn spawn_auto_record_from_manga(deps: AutoRecordDeps, url: Url, manga: &Manga) {
    if crate::services::comics::is_local_comic_url(url.as_str())
        || crate::services::comics::is_local_site(&manga.site.as_storage_key())
    {
        return;
    }
    let record = AutoSourceRecord {
        adult_hint: detect_adult_signals(&url, "", &manga.genres, &manga.tags),
        site_label: infer_site_label(&url, manga.site.as_storage_key().as_str()),
        source_key_hint: manga.site.as_storage_key(),
        search_tmpl: None,
        url,
        initial_schema: None,
    };
    tokio::spawn(async move {
        auto_record_source_task(deps, record).await;
    });
}

/// Spawns non-blocking background source recording when a catalog/homepage URL is resolved.
pub(crate) fn spawn_auto_record_from_catalog(deps: AutoRecordDeps, url: Url, cat: &CatalogPage) {
    let mut all_genres: Vec<String> = Vec::new();
    for entry in cat.entries.iter().take(12) {
        all_genres.extend(entry.genres.iter().cloned());
    }
    let adult_hint = detect_adult_signals(&url, "", &all_genres, &[]);
    let site_label = if cat.site_name.trim().is_empty() {
        infer_site_label(&url, cat.site.as_storage_key().as_str())
    } else {
        cat.site_name.clone()
    };
    let record = AutoSourceRecord {
        url,
        site_label,
        source_key_hint: cat.site.as_storage_key(),
        search_tmpl: cat.search_url_template.clone(),
        adult_hint,
        initial_schema: Some(cat.filter_schema.clone()),
    };
    tokio::spawn(async move {
        auto_record_source_task(deps, record).await;
    });
}

async fn auto_record_source_task(deps: AutoRecordDeps, rec: AutoSourceRecord) {
    let Ok(root) = normalize_source_root(rec.url.as_str()) else {
        return;
    };

    // Short-circuit for already-known sources so opening manga/catalogs never fires redundant
    // homepage HTML + favicon network probes on every resolve.
    if let Ok(Some(existing)) = deps
        .db
        .find_matching_saved_source(None, root.host_str())
        .await
        && existing.icon_url.is_some()
        && existing.filter_schema_json.is_some()
    {
        if let Some(ref sc) = rec.initial_schema {
            if let Some(h) = root.host_str() {
                let _ = deps.db.merge_host_filter_schema(h, sc).await;
            }
            let _ = deps
                .db
                .merge_saved_source_filter_schema(existing.id, sc)
                .await;
        }
        return;
    }

    let bg_http = deps.http.with_default_priority(RequestPriority::Background);
    let outcome = detect_site_structure(&bg_http, root.as_str()).await.ok();

    let (
        kind,
        parser_ref,
        detected_tmpl,
        icon_candidates,
        detected_adult,
        detected_name,
        detected_schema,
    ) = match outcome {
        Some(o) => (
            o.kind,
            o.parser_ref,
            o.search_template,
            o.icon_candidates,
            o.adult_detected || rec.adult_hint,
            o.display_name,
            Some(o.filter_schema),
        ),
        None => (
            default_kind_from_hint(&rec.source_key_hint, &rec.url),
            None,
            None,
            Vec::new(),
            rec.adult_hint,
            rec.site_label.clone(),
            None,
        ),
    };

    let combined_schema = match (rec.initial_schema, detected_schema) {
        (Some(a), Some(b)) => Some(merge_filter_schemas(Some(&a), b)),
        (Some(a), None) => Some(a),
        (None, Some(b)) => Some(b),
        (None, None) => None,
    };

    if let (Some(h), Some(sc)) = (root.host_str(), combined_schema.as_ref()) {
        let _ = deps.db.merge_host_filter_schema(h, sc).await;
    }

    let chosen_icon =
        resolve_and_cache_icon(&bg_http, &deps.images, &icon_candidates, &root, deps.max_mb).await;
    let source_key = build_source_key(kind, parser_ref.as_deref(), &root);
    let final_name = if detected_name.trim().is_empty() {
        rec.site_label.as_str()
    } else {
        detected_name.as_str()
    };
    let final_search = rec.search_tmpl.or(detected_tmpl);

    let _ = deps
        .db
        .upsert_discovered_source(&UpsertSavedSource {
            source_key: &source_key,
            display_name: final_name,
            base_url: root.as_str(),
            source_kind: kind.as_storage_str(),
            parser_ref: parser_ref.as_deref(),
            search_template: final_search.as_deref(),
            icon_url: chosen_icon.as_deref(),
            detected_adult,
            placement: SourcePlacement::Auto,
            prefer_new_name: false,
            filter_schema: combined_schema.as_ref(),
        })
        .await;
}

async fn resolve_and_cache_icon(
    http: &HttpClient,
    images: &ImageCache,
    candidates: &[Url],
    base_url: &Url,
    max_mb: u32,
) -> Option<String> {
    let site_host = base_url
        .host_str()
        .map(|h| h.trim_start_matches("www.").to_ascii_lowercase());

    for cand in candidates.iter().take(4) {
        let key = ImageCache::key_for_url(cand.as_str());
        if images.has_cached_url(cand.as_str()) {
            return Some(cand.as_str().to_owned());
        }
        let Ok(Ok(fetched)) = tokio::time::timeout(
            Duration::from_secs(4),
            http.fetch_image(cand, Some(base_url)),
        )
        .await
        else {
            continue;
        };
        if !fetched.bytes.is_empty() {
            images
                .put(
                    &key,
                    &fetched.bytes,
                    &fetched.content_type,
                    max_mb,
                    CacheEntryMeta {
                        site: site_host.as_deref(),
                        manga_id: None,
                        is_cover: true,
                        chapter_url: None,
                    },
                )
                .await;
            return Some(cand.as_str().to_owned());
        }
    }

    candidates.first().map(|u| u.as_str().to_owned())
}

fn build_saved_source_schema(row: &SavedSourceRow) -> SiteFilterSchema {
    let host = Url::parse(&row.base_url)
        .ok()
        .and_then(|u| u.host_str().map(str::to_owned));
    let builtin = default_schema_for_host_or_parser(host.as_deref(), row.parser_ref.as_deref());
    match row
        .filter_schema_json
        .as_deref()
        .and_then(|raw| serde_json::from_str::<SiteFilterSchema>(raw).ok())
    {
        Some(stored) => merge_filter_schemas(Some(&builtin), stored),
        None => builtin,
    }
}

fn map_saved_source_view(row: SavedSourceRow, proxy_key: &[u8; 32]) -> SavedSourceView {
    let site_host = Url::parse(&row.base_url).ok().and_then(|u| {
        u.host_str()
            .map(|h| h.trim_start_matches("www.").to_ascii_lowercase())
    });
    let icon_token = row
        .icon_url
        .as_deref()
        .map(|icon| encode_cover_token(icon, &row.base_url, None, site_host.as_deref(), proxy_key));
    let filter_schema = build_saved_source_schema(&row);

    SavedSourceView {
        id: row.id,
        source_key: row.source_key,
        display_name: row.display_name,
        base_url: row.base_url,
        source_kind: row.source_kind,
        parser_ref: row.parser_ref,
        search_template: row.search_template,
        icon_token,
        is_enabled: row.is_enabled != 0,
        is_supplemental: row.is_supplemental != 0,
        manual_visibility: row.manual_visibility != 0,
        created_at: row.created_at,
        updated_at: row.updated_at,
        filter_schema,
    }
}

fn build_source_key(kind: CmsKind, parser_ref: Option<&str>, base_url: &Url) -> String {
    if kind == CmsKind::BuiltInAdapter
        && let Some(id) = parser_ref
    {
        return format!("builtin:{id}");
    }
    let bare = base_url
        .host_str()
        .unwrap_or("unknown")
        .trim_start_matches("www.")
        .to_ascii_lowercase();
    format!("host:{bare}")
}

fn infer_site_label(url: &Url, hint: &str) -> String {
    if let Some(host) = url.host_str() {
        return host.trim_start_matches("www.").to_owned();
    }
    hint.to_owned()
}

/// Read-only descriptor for a built-in official Japanese free manga portal (generic root URL only).
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(
    not(test),
    expect(
        dead_code,
        reason = "read-only catalog helper exposed for built-in JP portal introspection and unit tests"
    )
)]
pub(crate) struct BuiltinJpPortalView {
    pub id: String,
    pub name: String,
    pub native_name: String,
    pub base_url: String,
    pub engine_group: String,
    pub language: String,
    pub search_template: Option<String>,
}

/// Returns the read-only catalog of all 26 built-in official Japanese free manga portals using
/// generic root domain URLs only (zero hardcoded works or series IDs).
#[cfg_attr(
    not(test),
    expect(
        dead_code,
        reason = "read-only catalog helper exposed for built-in JP portal introspection and unit tests"
    )
)]
pub(crate) fn list_builtin_jp_portals() -> Vec<BuiltinJpPortalView> {
    jp_portal_catalog()
        .iter()
        .map(|portal| BuiltinJpPortalView {
            id: portal.id.to_owned(),
            name: portal.name.to_owned(),
            native_name: portal.native_name.to_owned(),
            base_url: portal.base_url.to_owned(),
            engine_group: match portal.engine {
                JpPortalEngine::GigaViewer => "web_magazine".to_owned(),
                JpPortalEngine::Comici => "comic_portal".to_owned(),
                _ => "official_portal".to_owned(),
            },
            language: portal.language.to_owned(),
            search_template: portal.search_template.map(str::to_owned),
        })
        .collect()
}

fn default_kind_from_hint(_hint: &str, url: &Url) -> CmsKind {
    let host = url.host_str().unwrap_or("").to_ascii_lowercase();
    if match_builtin_adapter_id(&host).is_some() {
        return CmsKind::BuiltInAdapter;
    }
    CmsKind::UniversalHeuristic
}

#[cfg(test)]
mod tests {
    use url::Url;

    use super::list_builtin_jp_portals;

    #[test]
    fn builtin_jp_portals_catalog_exposes_26_generic_root_domains() {
        let portals = list_builtin_jp_portals();
        assert_eq!(
            portals.len(),
            26,
            "must expose all 26 official Japanese portals"
        );
        for portal in portals {
            let parsed = Url::parse(&portal.base_url).expect("valid generic portal URL");
            assert!(
                parsed.path() == "/" || parsed.path() == "/manga/official",
                "portal {} must expose only a generic root domain URL (got {})",
                portal.id,
                portal.base_url
            );
            assert_eq!(
                portal.language, "ja",
                "portal {} language must be 'ja'",
                portal.id
            );
        }
    }

    #[tokio::test]
    async fn catalog_prefetch_generation_signals_cancellation_when_bumped() {
        use super::{CATALOG_PREFETCH_TX, bump_catalog_prefetch_gen, wait_until_gen_superseded};

        let initial_gen = bump_catalog_prefetch_gen();
        let mut rx = CATALOG_PREFETCH_TX.subscribe();
        let waiter = tokio::spawn(async move {
            wait_until_gen_superseded(&mut rx, initial_gen).await;
        });

        let next_gen = bump_catalog_prefetch_gen();
        assert!(
            next_gen > initial_gen,
            "generation counter must advance monotonically"
        );
        tokio::time::timeout(std::time::Duration::from_millis(500), waiter)
            .await
            .expect("stale catalog prefetch watcher must wake promptly on generation bump")
            .expect("watcher task must not panic");
    }

    #[test]
    fn unfiltered_catalog_url_guard_blocks_filtered_prefetch_poisoning() {
        use super::{default_schema_for_host_or_parser, is_unfiltered_catalog_url};

        for ok_url in [
            "https://truyenqq.com.vn/truyen-moi-cap-nhat/trang-2.html",
            "https://mangadex.org/titles?page=2",
            "https://moetruyen.net/manga?page=3",
        ] {
            let parsed = Url::parse(ok_url).expect("valid url");
            assert!(
                is_unfiltered_catalog_url(&parsed),
                "unfiltered page URL must be allowed: {ok_url}"
            );
        }

        for filtered_url in [
            "https://truyenqq.com.vn/tim-kiem-nang-cao/trang-2.html?category=26&status=-1",
            "https://truyenqq.com.vn/the-loai/action-26/trang-2.html",
            "https://mangadex.org/titles?includedTags[]=391b0423-d847-456f-aff0-8b0cfc03066b&page=2",
            "https://moetruyen.net/genres/action?page=2",
            "https://example.com/?s=hero&page=2",
        ] {
            let parsed = Url::parse(filtered_url).expect("valid url");
            assert!(
                !is_unfiltered_catalog_url(&parsed),
                "filtered/tag/search URL must never overwrite unfiltered source cache: {filtered_url}"
            );
        }

        let moe = default_schema_for_host_or_parser(Some("moetruyen.net"), Some("moetruyen"));
        assert_eq!(
            moe.filter_endpoint.as_deref(),
            Some("https://moetruyen.net/manga")
        );
        let md = default_schema_for_host_or_parser(Some("mangadex.org"), Some("mangadex"));
        assert_ne!(md.tags.len(), 0);
        let tqq = default_schema_for_host_or_parser(Some("truyenqq.com.vn"), Some("truyenqq"));
        assert_ne!(tqq.tags.len(), 0);
    }
}
