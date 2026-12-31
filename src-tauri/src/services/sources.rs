use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, LazyLock};
use std::time::Duration;

use dashmap::DashSet;
use mangacore::{
    CancellationToken, CatalogFilterQuery, CatalogPage, CmsKind, HttpClient, ImageFetchOptions,
    Manga, RequestPriority, ScrapeError, SiteFilterSchema, SiteReachability, UpdatedWithinFilter,
    apply_page_to_template, browse_or_filter_cms, browse_or_search_with_profile,
    detect_site_structure, merge_filter_schemas, normalize_host_key, normalize_source_root,
    normalize_url, parse::filters::extract_filter_schema_from_html,
    parse::meta::detect_adult_signals, rewrite_domain_override, try_rest_manga_v5_catalog_fallback,
};
use serde::Serialize;
use tauri::ipc::Channel;
use tokio::sync::{Semaphore, watch};
use tokio::task::JoinSet;
use url::Url;

static CATALOG_PREFETCH_GEN: AtomicU64 = AtomicU64::new(0);
static CATALOG_PREFETCH_TX: LazyLock<watch::Sender<u64>> = LazyLock::new(|| {
    let (tx, _rx) = watch::channel(0_u64);
    tx
});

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
static AUTO_SOURCE_SEM: LazyLock<Semaphore> = LazyLock::new(|| Semaphore::new(1));
static AUTO_SOURCE_IN_FLIGHT: LazyLock<DashSet<String>> = LazyLock::new(DashSet::new);
const SOURCE_BROWSE_HARD_DEADLINE_SECS: u64 = 24;
const FILTER_SCHEMA_HARD_DEADLINE_SECS: u64 = 15;

pub(crate) fn bump_catalog_prefetch_gen() -> u64 {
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

use crate::cache::catalog::CatalogCache;
use crate::cache::image::CacheEntryMeta;
use crate::cache::{CoverHydrationTarget, ImageCache};
use crate::error::AppError;
use crate::image_proxy::encode_cover_token;
use crate::repo::Database;
use crate::repo::sources::{
    SavedSourceRow, SourcePlacement, UpdateSavedSource, UpsertSavedSource, VisibilityFilter,
    VisibilityPatch,
};
use crate::services::library::{CatalogEntryView, CatalogPageView, NavLinkView, PaginationView};
use crate::state::AppState;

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

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct SourceSearchGroupView {
    pub source: SavedSourceView,
    pub entries: Vec<CatalogEntryView>,
    pub error: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct MultiSourceSearchResponse {
    pub query: String,
    pub groups: Vec<SourceSearchGroupView>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(tag = "event", rename_all = "camelCase")]
#[non_exhaustive]
pub(crate) enum SourceSearchStreamEvent {
    Started {
        query: String,
        total: usize,
    },
    Group {
        group: Box<SourceSearchGroupView>,
        done: usize,
        total: usize,
    },
    Finished {
        query: String,
        total: usize,
    },
}

#[derive(Debug, Clone)]
pub(crate) struct AutoRecordDeps {
    pub db: Database,
    pub http: HttpClient,
    pub images: ImageCache,
    pub max_mb: u32,
}

pub(crate) async fn collect_source_icon_targets(state: &AppState) -> Vec<CoverHydrationTarget> {
    let mut targets = Vec::new();
    if let Ok(sources) = state.db.list_saved_sources(VisibilityFilter::All).await {
        for src in sources {
            if let Some(ref raw_icon) = src.icon_url
                && let Ok(icon_url) = Url::parse(raw_icon)
                && matches!(icon_url.scheme(), "http" | "https")
            {
                let referer = Url::parse(&src.base_url).unwrap_or_else(|_| icon_url.clone());
                let host = referer
                    .host_str()
                    .map(|h| h.trim_start_matches("www.").to_ascii_lowercase());
                targets.push(CoverHydrationTarget {
                    cover_url: icon_url,
                    referer,
                    site: host,
                    manga_id: None,
                });
            }
        }
    }
    targets
}

async fn learned_search_template(state: &AppState, host: &str) -> Option<String> {
    mangacore::ProfileStore::get_by_host(&state.profiles, host)
        .await
        .ok()
        .flatten()
        .and_then(|p| p.search_url_template)
}

async fn load_known_schema_for_url(
    state: &AppState,
    saved: Option<&SavedSourceRow>,
    host: &str,
) -> SiteFilterSchema {
    let mut base = SiteFilterSchema::default();
    if let Some(s) = saved
        && let Some(ref raw) = s.filter_schema_json
        && let Ok(parsed) = serde_json::from_str::<SiteFilterSchema>(raw)
    {
        base = merge_filter_schemas(Some(&base), parsed);
    }
    if let Ok(Some(host_cached)) = state.db.get_host_filter_schema(host).await {
        base = merge_filter_schemas(Some(&base), host_cached);
    }
    base
}

pub(crate) fn reject_if_source_blocked(raw: &str) -> Result<(), AppError> {
    if mangacore::url_gate_source::gate(raw) == 0 {
        return Err(AppError::InvalidUrl {
            message: mangacore::url_gate_source::BLOCKED_MESSAGE.to_owned(),
        });
    }
    Ok(())
}

async fn resolve_filtered_catalog_url(
    state: &Arc<AppState>,
    parsed_url: &Url,
    matched_source: Option<&SavedSourceRow>,
    host: &str,
    filter_query: &CatalogFilterQuery,
    target_page: u32,
) -> Result<CatalogPage, AppError> {
    let (kind, parser_ref, search_tmpl, filter_base) = if let Some(saved) = matched_source {
        (
            CmsKind::from_storage_str(&saved.source_kind),
            saved.parser_ref.clone(),
            saved.search_template.clone(),
            Url::parse(&saved.base_url).unwrap_or_else(|_| parsed_url.clone()),
        )
    } else {
        (
            CmsKind::UniversalHeuristic,
            None,
            learned_search_template(state, host).await,
            normalize_source_root(parsed_url.as_str()).unwrap_or_else(|_| parsed_url.clone()),
        )
    };
    let known_schema = load_known_schema_for_url(state, matched_source, host).await;
    match browse_or_filter_cms(
        state.registry.http(),
        kind,
        &filter_base,
        Some(parsed_url),
        parser_ref.as_deref(),
        search_tmpl.as_deref(),
        Some(&known_schema),
        filter_query,
        target_page,
    )
    .await
    {
        Ok(c) => Ok(c),
        Err(err)
            if should_try_tier3_catalog_fallback(&err, kind)
                || (state.registry.http().has_active_clearance_for(parsed_url)
                    && matches!(err, mangacore::ScrapeError::Blocked { .. })) =>
        {
            try_tier3_catalog_fallback_filtered(
                state,
                kind,
                &filter_base,
                Some(parsed_url),
                search_tmpl.as_deref(),
                &known_schema,
                filter_query,
                target_page,
            )
            .await
            .unwrap_or_else(|t3_err| {
                if matches!(t3_err, mangacore::ScrapeError::Blocked { .. }) {
                    Err(AppError::from(t3_err))
                } else {
                    Err(AppError::from(err))
                }
            })
        }
        Err(err) => Err(AppError::from(err)),
    }
}

fn extract_url_search_query(url: &Url) -> Option<String> {
    url.query_pairs().find_map(|(k, v)| {
        let trimmed = v.trim();
        if !trimmed.is_empty()
            && matches!(
                k.to_ascii_lowercase().as_str(),
                "q" | "keyword" | "s" | "search" | "key" | "word" | "title"
            )
        {
            Some(trimmed.to_owned())
        } else {
            None
        }
    })
}

async fn try_layer0_catalog_for_url(
    state: &AppState,
    parsed_url: &Url,
    filter_query: &CatalogFilterQuery,
    target_page: u32,
) -> Option<CatalogPage> {
    let mut effective = filter_query.clone();
    if effective.query.is_none() {
        effective.query = extract_url_search_query(parsed_url);
    }
    let page_num = if target_page > 1 {
        target_page
    } else {
        mangacore::extract_page_number_from_url(parsed_url).unwrap_or(1)
    };
    crate::services::api_sources::resolve_catalog_layer0(
        state,
        parsed_url,
        (!effective.is_empty()).then_some(&effective),
        page_num,
    )
    .await
}

#[expect(
    clippy::fn_params_excessive_bools,
    reason = "handles cached catalog browsing, pagination jumps, and dynamic filter pushdown"
)]
pub(crate) async fn browse_catalog_url(
    state: &Arc<AppState>,
    raw_url: &str,
    filters: Option<CatalogFilterQuery>,
    page: u32,
    force_refresh: bool,
) -> Result<CatalogPageView, AppError> {
    let started = std::time::Instant::now();
    let res = tokio::time::timeout(
        Duration::from_secs(SOURCE_BROWSE_HARD_DEADLINE_SECS),
        Box::pin(browse_catalog_url_inner(
            state,
            raw_url,
            filters,
            page,
            force_refresh,
        )),
    )
    .await
    .map_err(|_| AppError::Timeout {
        timeout_secs: SOURCE_BROWSE_HARD_DEADLINE_SECS,
        message: "Catalog browse timed out (24s).".to_owned(),
    })?;
    if let Ok(ref view) = res {
        tracing::info!(
            target = %mangacore::redact_url_for_diagnostics(&view.url),
            elapsed_ms = started.elapsed().as_millis(),
            entries = view.entries.len(),
            page = view.pagination.current_page,
            "browse_catalog_url completed"
        );
    }
    res
}

#[expect(
    clippy::fn_params_excessive_bools,
    reason = "handles cached catalog browsing, pagination jumps, and dynamic filter pushdown"
)]
async fn browse_catalog_url_inner(
    state: &Arc<AppState>,
    raw_url: &str,
    filters: Option<CatalogFilterQuery>,
    page: u32,
    force_refresh: bool,
) -> Result<CatalogPageView, AppError> {
    bump_catalog_prefetch_gen();
    let effective_input = rewrite_raw_url_if_mirrored(state, raw_url).await;
    reject_if_source_blocked(&effective_input)?;
    let parsed_url = normalize_url(&effective_input).map_err(AppError::from)?;
    let filter_query = filters.unwrap_or_default();
    let target_page = page.max(1);
    let filter_sig = serde_json::to_string(&filter_query).unwrap_or_default();
    let cache_key = format!("url:{}|p:{target_page}|f:{filter_sig}", parsed_url.as_str());

    if !force_refresh && let Some(cached) = state.catalogs.get(&cache_key).await {
        return Ok(cached);
    }

    let host = parsed_url.host_str().unwrap_or("");
    let matched_source = state
        .db
        .find_matching_saved_source(None, Some(host))
        .await
        .ok()
        .flatten();

    let mut cat = if let Some(layer0_cat) =
        try_layer0_catalog_for_url(state, &parsed_url, &filter_query, target_page).await
    {
        layer0_cat
    } else if filter_query.is_empty() {
        let concrete_url = if target_page > 1
            && let Some(tmpl) = mangacore::template_from_numbered_url(&parsed_url)
            && let Some(jumped) = apply_page_to_template(&tmpl, target_page)
        {
            jumped
        } else {
            parsed_url.clone()
        };
        let policy = state.current_settings().await.headless_policy();
        match Box::pin(state.registry.resolve_catalog(
            concrete_url.as_str(),
            policy,
            RequestPriority::Foreground,
        ))
        .await
        {
            Ok(cat) => cat,
            Err(err) => {
                clear_expired_login_if_needed(state, &parsed_url, &err).await;
                return Err(AppError::from(err));
            }
        }
    } else {
        Box::pin(resolve_filtered_catalog_url(
            state,
            &parsed_url,
            matched_source.as_ref(),
            host,
            &filter_query,
            target_page,
        ))
        .await?
    };

    if cat.pagination.current_page <= 1 && target_page > 1 {
        cat.pagination.current_page = target_page;
    }
    if cat.query.is_none() {
        cat.query = extract_url_search_query(&parsed_url);
    }

    if let Some(ref saved) = matched_source
        && (cat.site_name.trim().is_empty() || cat.site_name == cat.site.as_storage_key())
    {
        cat.site_name.clone_from(&saved.display_name);
    }

    state.engine_tune.record_stopped_engine(
        cat.url.as_str(),
        mangacore::engine_tune::EngineKind::Source,
        mangacore::engine_tune::StoppedEngine::SourceGenericHtml,
    );
    cat = apply_saved_source_domain_rule(state, cat).await;

    let view = enrich_and_cache_catalog_view(
        state,
        cat,
        matched_source.as_ref().map(|s| s.id),
        Some(cache_key),
    )
    .await;
    Ok(view)
}

pub(crate) async fn open_manual_verification(
    state: &AppState,
    raw_url: &str,
) -> Result<(), AppError> {
    let url = normalize_url(raw_url)?;
    state.registry.open_manual_verification(&url).await?;
    state.catalogs.invalidate_all();
    bump_catalog_prefetch_gen();
    Ok(())
}

pub(crate) async fn enrich_and_cache_catalog_view(
    state: &Arc<AppState>,
    mut cat: CatalogPage,
    explicit_source_id: Option<i64>,
    cache_key: Option<String>,
) -> CatalogPageView {
    let host = cat.url.host_str().unwrap_or("").to_owned();
    let matched_source = if let Some(sid) = explicit_source_id {
        state.db.get_saved_source_by_id(sid).await.ok().flatten()
    } else {
        state
            .db
            .find_matching_saved_source(None, Some(&host))
            .await
            .ok()
            .flatten()
    };

    if !host.is_empty()
        && let Ok(Some(cached_host)) = state.db.get_host_filter_schema(&host).await
    {
        cat.filter_schema = merge_filter_schemas(Some(&cached_host), cat.filter_schema);
    }

    let resolved_source_id = if let Some(ref saved) = matched_source {
        if let Some(ref raw_json) = saved.filter_schema_json
            && let Ok(stored_src) = serde_json::from_str::<SiteFilterSchema>(raw_json)
        {
            cat.filter_schema = merge_filter_schemas(Some(&stored_src), cat.filter_schema);
        }
        Some(saved.id)
    } else {
        explicit_source_id
    };

    if !host.is_empty() || resolved_source_id.is_some() {
        let db = state.db.clone();
        let host_owned = host.clone();
        let schema_to_save = cat.filter_schema.clone();
        let sid_to_save = matched_source.as_ref().map(|s| s.id);
        tokio::spawn(async move {
            if !host_owned.is_empty() {
                let _ = db
                    .merge_host_filter_schema(&host_owned, &schema_to_save)
                    .await;
            }
            if let Some(sid) = sid_to_save {
                let _ = db
                    .merge_saved_source_filter_schema(sid, &schema_to_save)
                    .await;
            }
        });
    }

    let next_to_prefetch = cat.pagination.next_url.clone();
    let view = map_catalog_view(cat, resolved_source_id, &state.proxy_key);

    let url_cache_key = format!(
        "url:{}|p:{}|f:{}",
        view.url,
        view.pagination.current_page,
        serde_json::to_string(&CatalogFilterQuery::default()).unwrap_or_default()
    );
    if let Some(key) = cache_key {
        state.catalogs.insert(key, view.clone()).await;
    } else {
        state.catalogs.insert(url_cache_key, view.clone()).await;
    }

    if let Some(next_url) = next_to_prefetch {
        spawn_next_catalog_page_prefetch(Arc::clone(state), next_url, resolved_source_id);
    }

    view
}

pub(crate) async fn rewrite_raw_url_if_mirrored(state: &AppState, raw_url: &str) -> String {
    let Ok(parsed) = normalize_url(raw_url) else {
        return raw_url.to_owned();
    };
    let Some(host) = parsed.host_str() else {
        return raw_url.to_owned();
    };
    let Ok(Some(saved)) = state.db.find_matching_saved_source(None, Some(host)).await else {
        return raw_url.to_owned();
    };
    let Ok(mirror_base) = Url::parse(&saved.base_url) else {
        return raw_url.to_owned();
    };
    if mirror_base
        .host_str()
        .is_some_and(|mh| normalize_host_key(mh) != normalize_host_key(host))
    {
        return rewrite_domain_override(&parsed, &mirror_base).into();
    }
    raw_url.to_owned()
}

pub(crate) fn map_catalog_view(
    cat: CatalogPage,
    source_id: Option<i64>,
    proxy_key: &[u8; 32],
) -> CatalogPageView {
    let site_key = cat.site.as_storage_key();
    let referer = cat.url.as_str();
    let entries =
        cat.entries
            .into_iter()
            .map(|entry| {
                let cover_token = entry.cover.as_ref().map(|c| {
                    encode_cover_token(c.as_str(), referer, None, Some(&site_key), proxy_key)
                });
                CatalogEntryView {
                    url: entry.url.into(),
                    title: entry.title,
                    alt_titles: entry.alt_titles,
                    cover_token,
                    latest_chapter: entry.latest_chapter,
                    status: entry.status,
                    genres: entry.genres,
                    source_id: entry.source_id,
                    chapter_count: entry.chapter_count,
                    updated_at: entry.updated_at,
                }
            })
            .collect();

    let categories = cat
        .categories
        .into_iter()
        .map(|nav| NavLinkView {
            label: nav.label,
            url: nav.url.into(),
            kind: nav.kind,
        })
        .collect();

    CatalogPageView {
        url: cat.url.into(),
        site: site_key,
        site_name: cat.site_name,
        title: cat.title,
        url_kind: cat.url_kind,
        query: cat.query,
        entries,
        categories,
        pagination: PaginationView {
            current_page: cat.pagination.current_page,
            total_pages: cat.pagination.total_pages,
            prev_url: cat.pagination.prev_url.map(Into::into),
            next_url: cat.pagination.next_url.map(Into::into),
            page_url_template: cat.pagination.page_url_template,
        },
        filter_schema: cat.filter_schema,
        source_id,
        search_url_template: cat.search_url_template,
    }
}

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

async fn try_add_local_debug_source(
    state: &AppState,
    raw_url: &str,
    custom_name: Option<&str>,
    placement: SourcePlacement,
) -> Result<Option<SavedSourceView>, AppError> {
    if !cfg!(debug_assertions) {
        return Ok(None);
    }
    let Ok(parsed) = Url::parse(raw_url.trim()) else {
        return Ok(None);
    };
    if !matches!(parsed.host_str(), Some("10.0.2.2" | "127.0.0.1")) {
        return Ok(None);
    }
    let clean_base = parsed.as_str().trim_end_matches('/').to_owned();
    let slug: String = parsed
        .path()
        .trim_matches('/')
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() {
                c.to_ascii_lowercase()
            } else {
                '_'
            }
        })
        .collect();
    let source_key = format!(
        "local_debug:{}:{}",
        parsed.port().unwrap_or(80),
        if slug.is_empty() {
            "root"
        } else {
            slug.as_str()
        }
    );
    let display = custom_name
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map_or_else(
            || {
                if slug.is_empty() {
                    "Local Test Source".to_owned()
                } else {
                    slug.clone()
                }
            },
            str::to_owned,
        );
    let row = state
        .db
        .upsert_discovered_source(&UpsertSavedSource {
            source_key: &source_key,
            display_name: &display,
            base_url: &clean_base,
            source_kind: CmsKind::UniversalHeuristic.as_storage_str(),
            parser_ref: None,
            search_template: Some(&format!("{clean_base}/search?q={{query}}")),
            icon_url: None,
            detected_adult: false,
            placement,
            prefer_new_name: true,
            filter_schema: None,
        })
        .await?;
    Ok(Some(map_saved_source_view(row, &state.proxy_key)))
}

pub(crate) async fn add_saved_source(
    state: &AppState,
    raw_url: &str,
    custom_name: Option<&str>,
    placement: SourcePlacement,
) -> Result<SavedSourceView, AppError> {
    let started = std::time::Instant::now();
    let res = tokio::time::timeout(
        Duration::from_secs(SOURCE_BROWSE_HARD_DEADLINE_SECS),
        add_saved_source_inner(state, raw_url, custom_name, placement),
    )
    .await
    .map_err(|_| AppError::Timeout {
        timeout_secs: SOURCE_BROWSE_HARD_DEADLINE_SECS,
        message: "Adding source timed out (24s).".to_owned(),
    })?;
    if let Ok(ref view) = res {
        tracing::info!(
            source_id = view.id,
            target = %mangacore::redact_url_for_diagnostics(&view.base_url),
            elapsed_ms = started.elapsed().as_millis(),
            kind = %view.source_kind,
            "add_saved_source completed"
        );
    }
    res
}

async fn add_saved_source_inner(
    state: &AppState,
    raw_url: &str,
    custom_name: Option<&str>,
    placement: SourcePlacement,
) -> Result<SavedSourceView, AppError> {
    reject_if_source_blocked(raw_url)?;
    if let Some(local) = try_add_local_debug_source(state, raw_url, custom_name, placement).await? {
        return Ok(local);
    }
    let http = state.registry.http();
    let outcome = detect_site_structure(http, raw_url)
        .await
        .map_err(AppError::from)?;

    let max_mb = state.current_settings().await.cache.max_mb;

    let cached_icon = if outcome.reachability == SiteReachability::Unreachable {
        None
    } else {
        outcome
            .icon_candidates
            .iter()
            .take(4)
            .find(|c| state.images.has_cached_url(c.as_str()))
            .map(|c| c.as_str().to_owned())
    };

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
            icon_url: cached_icon.as_deref(),
            detected_adult: outcome.adult_detected,
            placement,
            prefer_new_name: custom_name.is_some_and(|s| !s.trim().is_empty()),
            filter_schema: Some(&outcome.filter_schema),
        })
        .await?;

    if let Some(host_owned) = outcome.base_url.host_str().map(str::to_owned) {
        let bg_db = state.db.clone();
        let schema_clone = outcome.filter_schema.clone();
        tokio::spawn(async move {
            let _ = bg_db
                .merge_host_filter_schema(&host_owned, &schema_clone)
                .await;
        });
    }

    if let Some(mut initial_cat) = outcome.initial_catalog {
        if initial_cat.site_name.trim().is_empty()
            || initial_cat.site_name == initial_cat.site.as_storage_key()
        {
            initial_cat.site_name.clone_from(&saved.display_name);
        }
        initial_cat.filter_schema =
            merge_filter_schemas(Some(&outcome.filter_schema), initial_cat.filter_schema);
        let empty_filters = CatalogFilterQuery::default();
        let src_key = CatalogCache::source_key(saved.id, 1, &empty_filters);
        let url_key = CatalogCache::url_key(initial_cat.url.as_str(), 1, &empty_filters);
        let view = map_catalog_view(initial_cat, Some(saved.id), &state.proxy_key);
        state.catalogs.insert(src_key, view.clone()).await;
        state.catalogs.insert(url_key, view).await;
    }

    if cached_icon.is_none()
        && saved.icon_url.is_none()
        && outcome.reachability != SiteReachability::Unreachable
        && !outcome.icon_candidates.is_empty()
    {
        let bg_http = http.with_default_priority(RequestPriority::Background);
        let bg_images = state.images.clone();
        let bg_db = state.db.clone();
        let bg_candidates = outcome.icon_candidates;
        let bg_base = outcome.base_url;
        let saved_id = saved.id;
        tokio::spawn(async move {
            if let Some(icon) =
                resolve_and_cache_icon(&bg_http, &bg_images, &bg_candidates, &bg_base, max_mb).await
            {
                let _ = bg_db
                    .set_saved_source_icon_if_missing(saved_id, &icon)
                    .await;
            }
        });
    }

    Ok(map_saved_source_view(saved, &state.proxy_key))
}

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

pub(crate) async fn delete_saved_source(state: &AppState, id: i64) -> Result<(), AppError> {
    let icon_url = state
        .db
        .get_saved_source_by_id(id)
        .await?
        .and_then(|s| s.icon_url);
    state.catalogs.invalidate_all();
    bump_catalog_prefetch_gen();
    state.db.delete_saved_source(id).await?;
    if let Some(ref url) = icon_url {
        let _ = state.images.remove_cover_if_unreferenced(url).await;
    }
    Ok(())
}

async fn probe_html_filter_schema(
    state: &AppState,
    base_url: &Url,
    kind: Option<CmsKind>,
) -> Option<SiteFilterSchema> {
    let http = state.registry.http();
    let mut candidates = vec![base_url.clone()];
    for path in [
        "/browse", "/genres", "/filter", "/explore", "/manga", "/tags",
    ] {
        if let Ok(u) = base_url.join(path)
            && !candidates.iter().any(|c| c.as_str() == u.as_str())
        {
            candidates.push(u);
        }
    }

    let mut combined = SiteFilterSchema::default();
    let mut spa_probe_urls: Vec<Url> = Vec::new();
    let sem = Arc::new(Semaphore::new(4));
    let mut set = JoinSet::new();
    for target in candidates {
        let sem_c = Arc::clone(&sem);
        let http_c = http.clone();
        set.spawn(async move {
            let Ok(_permit) = sem_c.acquire().await else {
                return None;
            };
            tokio::time::timeout(
                Duration::from_secs(4),
                http_c.fetch_html_with_priority(&target, RequestPriority::Foreground),
            )
            .await
            .ok()
            .and_then(Result::ok)
        });
    }
    while let Some(joined) = set.join_next().await {
        let Ok(Some(page)) = joined else {
            continue;
        };
        let extracted = extract_filter_schema_from_html(&page.html, &page.final_url, kind);
        let had_json_tags = !extracted.tags.is_empty() && !extracted.has_routable_tags();
        combined = merge_filter_schemas(Some(&combined), extracted);
        if had_json_tags
            && !spa_probe_urls
                .iter()
                .any(|u| u.as_str() == page.final_url.as_str())
        {
            if page.final_url.path().contains("genre") || page.final_url.path().contains("tag") {
                spa_probe_urls.insert(0, page.final_url);
            } else {
                spa_probe_urls.push(page.final_url);
            }
        }
        if !combined.tags.is_empty() && combined.has_routable_tags() {
            set.abort_all();
            return Some(combined);
        }
    }

    if !combined.has_routable_tags()
        && state.current_settings().await.headless_policy() == mangacore::HeadlessPolicy::Enabled
    {
        if spa_probe_urls.is_empty() {
            spa_probe_urls.push(base_url.clone());
        }
        if let Some(target) = spa_probe_urls.into_iter().next()
            && let Ok(Ok((html, final_url))) = tokio::time::timeout(
                Duration::from_secs(12),
                state.registry.fetch_tier3_html(&target),
            )
            .await
        {
            let rendered = extract_filter_schema_from_html(&html, &final_url, kind);
            combined = merge_filter_schemas(Some(&combined), rendered);
            if !combined.tags.is_empty() && combined.has_routable_tags() {
                return Some(combined);
            }
        }
    }

    (!combined.tags.is_empty() || !combined.extra_axes.is_empty()).then_some(combined)
}

pub(crate) async fn get_web_filter_schema(
    state: &AppState,
    source_id: Option<i64>,
    raw_url: Option<&str>,
) -> Result<SiteFilterSchema, AppError> {
    tokio::time::timeout(
        Duration::from_secs(FILTER_SCHEMA_HARD_DEADLINE_SECS),
        get_web_filter_schema_inner(state, source_id, raw_url),
    )
    .await
    .unwrap_or_else(|_| Ok(SiteFilterSchema::default()))
}

async fn get_web_filter_schema_inner(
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
        if !view.filter_schema.tags.is_empty() && view.filter_schema.has_routable_tags() {
            return Ok(view.filter_schema);
        }
        let mut discovered = view.filter_schema.clone();
        if (discovered.tags.is_empty() || !discovered.has_routable_tags())
            && let Ok(base_parsed) = Url::parse(&row.base_url)
        {
            let kind = Some(CmsKind::from_storage_str(&row.source_kind));
            if let Some(probed) = probe_html_filter_schema(state, &base_parsed, kind).await {
                discovered = merge_filter_schemas(Some(&discovered), probed);
            }
        }
        if (discovered.tags.is_empty() || row.source_kind == "browser_only")
            && let Ok(outcome) = detect_site_structure(state.registry.http(), &row.base_url).await
        {
            if (row.source_kind == "browser_only" && outcome.kind != CmsKind::BrowserOnly)
                || (row.search_template.is_none() && outcome.search_template.is_some())
            {
                let upgraded =
                    (outcome.kind != CmsKind::BrowserOnly).then_some(outcome.kind.as_storage_str());
                let _ = state
                    .db
                    .heal_saved_source_discovery(sid, upgraded, outcome.search_template.as_deref())
                    .await;
            }
            discovered = merge_filter_schemas(Some(&discovered), outcome.filter_schema);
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
    let mut schema = SiteFilterSchema::default();

    if let Ok(Some(saved)) = state.db.find_matching_saved_source(None, Some(host)).await
        && let Some(ref json) = saved.filter_schema_json
        && let Ok(s) = serde_json::from_str::<SiteFilterSchema>(json)
    {
        schema = merge_filter_schemas(Some(&schema), s);
    }
    if let Ok(Some(cached)) = state.db.get_host_filter_schema(host).await {
        schema = merge_filter_schemas(Some(&schema), cached);
    }
    if !schema.tags.is_empty() && schema.has_routable_tags() {
        return Ok(schema);
    }

    if (schema.tags.is_empty() || !schema.has_routable_tags())
        && let Some(probed) = probe_html_filter_schema(state, &parsed, None).await
    {
        schema = merge_filter_schemas(Some(&schema), probed);
    }
    if schema.tags.is_empty()
        && let Ok(outcome) = detect_site_structure(state.registry.http(), parsed.as_str()).await
    {
        schema = merge_filter_schemas(Some(&schema), outcome.filter_schema);
    }
    if !schema.tags.is_empty() || !schema.extra_axes.is_empty() {
        let merged = state.db.merge_host_filter_schema(host, &schema).await?;
        return Ok(merge_filter_schemas(Some(&schema), merged));
    }

    Ok(schema)
}

#[expect(
    clippy::fn_params_excessive_bools,
    reason = "force_refresh flag bypasses RAM CatalogCache and self-heals stale browser_only sources"
)]
pub(crate) async fn browse_saved_source(
    state: &Arc<AppState>,
    source_id: i64,
    query: Option<&str>,
    filters: Option<CatalogFilterQuery>,
    page: u32,
    force_refresh: bool,
) -> Result<CatalogPageView, AppError> {
    let started = std::time::Instant::now();
    let res = tokio::time::timeout(
        Duration::from_secs(SOURCE_BROWSE_HARD_DEADLINE_SECS),
        Box::pin(browse_saved_source_inner(
            state,
            source_id,
            query,
            filters,
            page,
            force_refresh,
        )),
    )
    .await
    .map_err(|_| AppError::Timeout {
        timeout_secs: SOURCE_BROWSE_HARD_DEADLINE_SECS,
        message: "Source browse timed out (24s).".to_owned(),
    })?;
    if let Ok(ref view) = res {
        tracing::info!(
            source_id,
            target = %mangacore::redact_url_for_diagnostics(&view.url),
            elapsed_ms = started.elapsed().as_millis(),
            entries = view.entries.len(),
            page = view.pagination.current_page,
            "browse_saved_source completed"
        );
    }
    res
}

#[expect(
    clippy::fn_params_excessive_bools,
    clippy::too_many_lines,
    reason = "force_refresh flag bypasses RAM CatalogCache and self-heals stale browser_only sources"
)]
async fn browse_saved_source_inner(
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

    let host = base_url.host_str().unwrap_or("");
    let mut known_schema = load_known_schema_for_url(state, Some(&row), host).await;
    let learned_profile = match base_url.host_str() {
        Some(h) => mangacore::ProfileStore::get_by_host(&state.profiles, h)
            .await
            .ok()
            .flatten(),
        None => None,
    };
    let has_extra_filters = !effective_filters.include_tags.is_empty()
        || !effective_filters.exclude_tags.is_empty()
        || effective_filters.min_chapters.is_some()
        || effective_filters.updated_within != UpdatedWithinFilter::Any
        || !effective_filters.extra.is_empty();
    if has_extra_filters
        && (known_schema.tags.is_empty() || !known_schema.has_routable_tags())
        && let Ok(refreshed) = get_web_filter_schema(state, Some(source_id), None).await
    {
        known_schema = merge_filter_schemas(Some(&known_schema), refreshed);
    }
    let effective_search_tmpl = learned_profile
        .as_ref()
        .and_then(|p| p.search_url_template.as_deref())
        .or(row.search_template.as_deref());

    let mut used_tier3 = false;
    let policy = state.current_settings().await.headless_policy();
    let prefer_tier3 = kind == CmsKind::BrowserOnly && policy == mangacore::HeadlessPolicy::Enabled;

    let mut cat = if let Some(layer0_cat) = crate::services::api_sources::resolve_catalog_layer0(
        state,
        &base_url,
        (!effective_filters.is_empty()).then_some(&effective_filters),
        target_page,
    )
    .await
    {
        layer0_cat
    } else if prefer_tier3 {
        if let Ok(Some(api_cat)) = tokio::time::timeout(
            Duration::from_millis(1800),
            try_rest_manga_v5_catalog_fallback(
                state.registry.http(),
                &base_url,
                effective_filters.query.as_deref(),
                (!effective_filters.is_empty()).then_some(&effective_filters),
                target_page,
            ),
        )
        .await
        {
            api_cat
        } else {
            match try_tier3_catalog_fallback_filtered(
                state,
                kind,
                &base_url,
                None,
                effective_search_tmpl,
                &known_schema,
                &effective_filters,
                target_page,
            )
            .await
            {
                Ok(Ok(c)) => {
                    used_tier3 = true;
                    c
                }
                Ok(Err(app_err)) => return Err(app_err),
                Err(err)
                    if matches!(err, mangacore::ScrapeError::Blocked { .. })
                        || is_auth_or_paywall_error(&err) =>
                {
                    clear_expired_login_if_needed(state, &base_url, &err).await;
                    return Err(AppError::from(err));
                }
                Err(_) => match browse_or_filter_cms(
                    state.registry.http(),
                    kind,
                    &base_url,
                    None,
                    row.parser_ref.as_deref(),
                    effective_search_tmpl,
                    Some(&known_schema),
                    &effective_filters,
                    target_page,
                )
                .await
                {
                    Ok(c) => c,
                    Err(err) => {
                        clear_expired_login_if_needed(state, &base_url, &err).await;
                        return Err(AppError::from(err));
                    }
                },
            }
        }
    } else if !has_extra_filters
        && learned_profile
            .as_ref()
            .is_some_and(|p| p.catalog_api_template.is_some())
    {
        browse_or_search_with_profile(
            state.registry.http(),
            learned_profile.as_ref(),
            kind,
            &base_url,
            effective_search_tmpl,
            effective_filters.query.as_deref(),
            target_page,
        )
        .await
        .map_err(AppError::from)?
    } else {
        match browse_or_filter_cms(
            state.registry.http(),
            kind,
            &base_url,
            None,
            row.parser_ref.as_deref(),
            effective_search_tmpl,
            Some(&known_schema),
            &effective_filters,
            target_page,
        )
        .await
        {
            Ok(c) => c,
            Err(err)
                if should_try_tier3_catalog_fallback(&err, kind)
                    || (state.registry.http().has_active_clearance_for(&base_url)
                        && matches!(err, mangacore::ScrapeError::Blocked { .. })) =>
            {
                match try_tier3_catalog_fallback_filtered(
                    state,
                    kind,
                    &base_url,
                    None,
                    effective_search_tmpl,
                    &known_schema,
                    &effective_filters,
                    target_page,
                )
                .await
                {
                    Ok(Ok(c)) => {
                        used_tier3 = true;
                        c
                    }
                    Ok(Err(app_err)) => return Err(app_err),
                    Err(t3_err)
                        if matches!(t3_err, mangacore::ScrapeError::Blocked { .. })
                            || is_auth_or_paywall_error(&t3_err) =>
                    {
                        clear_expired_login_if_needed(state, &base_url, &t3_err).await;
                        return Err(AppError::from(t3_err));
                    }
                    Err(_) => {
                        clear_expired_login_if_needed(state, &base_url, &err).await;
                        return Err(AppError::from(err));
                    }
                }
            }
            Err(err) => {
                clear_expired_login_if_needed(state, &base_url, &err).await;
                return Err(AppError::from(err));
            }
        }
    };

    let upgraded_kind =
        if used_tier3 && effective_filters.is_empty() && kind != CmsKind::BrowserOnly {
            Some(CmsKind::BrowserOnly.as_storage_str())
        } else if !used_tier3 && kind == CmsKind::BrowserOnly {
            if cat
                .search_url_template
                .as_deref()
                .is_some_and(|t| t.contains("/tim-truyen?keyword="))
            {
                Some(CmsKind::WpComics.as_storage_str())
            } else {
                Some(CmsKind::UniversalHeuristic.as_storage_str())
            }
        } else {
            None
        };

    if upgraded_kind.is_some()
        || (row.search_template.is_none() && cat.search_url_template.is_some())
    {
        let search_tmpl = cat.search_url_template.clone();
        let db = state.db.clone();
        tokio::spawn(async move {
            let _ = db
                .heal_saved_source_discovery(source_id, upgraded_kind, search_tmpl.as_deref())
                .await;
        });
    }

    if cat.site_name.trim().is_empty() || cat.site_name == cat.site.as_storage_key() {
        cat.site_name.clone_from(&row.display_name);
    }

    let stopped = if used_tier3 {
        mangacore::engine_tune::StoppedEngine::SourceWebViewDom
    } else if !has_extra_filters
        && learned_profile
            .as_ref()
            .is_some_and(|p| p.catalog_api_template.is_some())
    {
        mangacore::engine_tune::StoppedEngine::SourceCatalogApi
    } else if matches!(
        kind,
        CmsKind::Madara
            | CmsKind::MangaThemesia
            | CmsKind::WpComics
            | CmsKind::FlatGallery
            | CmsKind::FoolSlide
    ) {
        mangacore::engine_tune::StoppedEngine::SourceCmsHtml
    } else {
        mangacore::engine_tune::StoppedEngine::SourceGenericHtml
    };
    state.engine_tune.record_stopped_engine(
        cat.url.as_str(),
        mangacore::engine_tune::EngineKind::Source,
        stopped,
    );
    cat = apply_saved_source_domain_rule(state, cat).await;

    Ok(enrich_and_cache_catalog_view(state, cat, Some(source_id), Some(cache_key)).await)
}

async fn apply_saved_source_domain_rule(
    state: &Arc<AppState>,
    mut cat: mangacore::CatalogPage,
) -> mangacore::CatalogPage {
    let Some(rule) = crate::services::engine_tune::load_effective_rule(
        state,
        cat.url.as_str(),
        mangacore::engine_tune::EngineKind::Source,
        crate::services::engine_tune::CanvasScopeMode::NormalDomain,
    )
    .await
    else {
        return cat;
    };
    if rule.active_level == 0 && rule.active_filter.is_none() {
        return cat;
    }
    let needs_tier3 =
        rule.stopped_engine == mangacore::engine_tune::StoppedEngine::SourceWebViewDom;
    let mut html = if needs_tier3 {
        String::new()
    } else {
        match state.registry.http().fetch_html(&cat.url).await {
            Ok(page) => page.html,
            Err(_) => String::new(),
        }
    };
    if html.is_empty()
        && (needs_tier3
            || state.current_settings().await.headless_policy()
                == mangacore::HeadlessPolicy::Enabled)
        && let Ok(Ok((rendered_html, _final_url))) = tokio::time::timeout(
            Duration::from_secs(14),
            state.registry.fetch_tier3_html(&cat.url),
        )
        .await
    {
        html = rendered_html;
    }
    if let Some(ref filter) = rule.active_filter
        && !html.is_empty()
    {
        let base_snap = mangacore::engine_tune::snapshot_from_catalog_page(&cat);
        let applied =
            mangacore::engine_tune::apply_source_filter_rule(&html, &cat.url, filter, &base_snap);
        cat = mangacore::engine_tune::catalog_page_from_snapshot(&html, &cat.url, &applied, &cat);
    }
    if rule.active_level != 0 {
        let pool = mangacore::engine_tune::build_source_level_pool(&html, &cat.url, &cat.entries);
        cat.entries = mangacore::engine_tune::apply_source_level(&pool, rule.active_level);
    }
    cat
}

fn is_auth_or_paywall_error(err: &mangacore::ScrapeError) -> bool {
    matches!(
        err,
        mangacore::ScrapeError::Classified(detail)
            if matches!(
                detail.code,
                mangacore::SourceErrorCode::LoginRequired
                    | mangacore::SourceErrorCode::SessionExpired
                    | mangacore::SourceErrorCode::PaywallOrSubscriptionRequired
            )
    )
}

async fn clear_expired_login_if_needed(state: &AppState, url: &Url, err: &mangacore::ScrapeError) {
    let is_auth_err = matches!(
        err,
        mangacore::ScrapeError::Classified(detail)
            if matches!(
                detail.code,
                mangacore::SourceErrorCode::LoginRequired
                    | mangacore::SourceErrorCode::SessionExpired
            )
    );
    if !is_auth_err {
        return;
    }
    if state.registry.http().has_active_login_session_for(url)
        && let Some(host) = url.host_str()
    {
        state.registry.http().clear_login_session(host);
        let _ = state.db.delete_host_login_session(host).await;
    }
}

fn should_try_tier3_catalog_fallback(err: &mangacore::ScrapeError, kind: CmsKind) -> bool {
    if is_auth_or_paywall_error(err) {
        return false;
    }
    kind == CmsKind::BrowserOnly
        || matches!(
            err,
            mangacore::ScrapeError::NotRecognized { .. }
                | mangacore::ScrapeError::TlsFailure { .. }
                | mangacore::ScrapeError::Blocked { .. }
                | mangacore::ScrapeError::HttpStatus {
                    status: 403 | 503,
                    ..
                }
        )
}

#[expect(
    clippy::too_many_arguments,
    reason = "reuses exact filtered URL builder for Tier 3 WebView catalog fallback"
)]
async fn try_tier3_catalog_fallback_filtered(
    state: &Arc<AppState>,
    kind: CmsKind,
    base_url: &Url,
    current_url: Option<&Url>,
    search_tmpl: Option<&str>,
    known_schema: &SiteFilterSchema,
    filters: &mangacore::CatalogFilterQuery,
    target_page: u32,
) -> Result<Result<CatalogPage, AppError>, mangacore::ScrapeError> {
    let policy = state.current_settings().await.headless_policy();
    if policy != mangacore::HeadlessPolicy::Enabled {
        return Err(mangacore::ScrapeError::Headless(
            "headless browser policy disabled".to_owned(),
        ));
    }
    let (target_url, unhandled) = mangacore::parse::filters::build_filtered_catalog_url(
        base_url,
        current_url,
        kind,
        None,
        search_tmpl,
        known_schema,
        filters,
        target_page,
    )?;
    let url_kind = if filters
        .query
        .as_deref()
        .is_some_and(|q| !q.trim().is_empty())
    {
        mangacore::UrlKind::SearchPage
    } else {
        mangacore::UrlKind::CatalogPage
    };
    let mut cat = state
        .registry
        .resolve_catalog_tier3_url(&target_url, url_kind)
        .await?;
    cat.filter_schema = merge_filter_schemas(Some(known_schema), cat.filter_schema);
    if unhandled.any() {
        mangacore::parse::filters::filter_entries_client_side(
            &mut cat.entries,
            &cat.filter_schema,
            filters,
            unhandled,
        );
    }
    if cat.pagination.current_page <= 1 && target_page > 1 {
        cat.pagination.current_page = target_page;
    }
    if cat.query.is_none() {
        cat.query = filters
            .query
            .as_deref()
            .map(str::trim)
            .filter(|q| !q.is_empty())
            .map(str::to_owned);
    }
    if cat.search_url_template.is_none()
        && let Some(tmpl) = search_tmpl
    {
        cat.search_url_template = Some(tmpl.to_owned());
    }
    Ok(Ok(cat))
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

pub(crate) fn is_unfiltered_catalog_url(url: &Url) -> bool {
    let path_low = url.path().to_ascii_lowercase();
    if [
        "/tim-kiem",
        "/tim-truyen-nang-cao",
        "/the-loai/",
        "/tim-truyen/",
        "/genre/",
        "/genres/",
        "/manga-genre/",
        "/tag/",
        "/tags/",
        "/category/",
        "/danh-muc/",
        "/fenlei/",
        "/leibie/",
        "/theme/",
        "/themes/",
        "/genero/",
        "/generos/",
        "/categorie/",
        "/kategori/",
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
            if let Ok(cat) = Box::pin(state.registry.resolve_catalog(
                next_url.as_str(),
                policy,
                RequestPriority::Prefetch,
            ))
            .await
            {
                if CATALOG_PREFETCH_GEN.load(Ordering::Acquire) != my_gen {
                    return;
                }
                let host = cat.url.host_str().unwrap_or("").to_owned();
                let mut merged_cat = cat;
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

const MULTI_SEARCH_CONCURRENCY: usize = 8;
const MULTI_SEARCH_SOURCE_TIMEOUT: Duration = Duration::from_secs(10);
const MULTI_SEARCH_SOURCE_VPN_TIMEOUT: Duration = Duration::from_secs(14);
const MULTI_SEARCH_OVERALL_DEADLINE: Duration = Duration::from_secs(24);

pub(crate) fn cancel_saved_sources_search(filter: VisibilityFilter) {
    let (scope_gen, scope_tx) = multi_search_scope_channel(filter);
    let next = scope_gen.fetch_add(1, Ordering::AcqRel) + 1;
    let _ = scope_tx.send(next);
}

pub(crate) async fn search_across_sources_stream(
    state: &Arc<AppState>,
    query: &str,
    filter: VisibilityFilter,
    on_event: Channel<SourceSearchStreamEvent>,
) -> Result<MultiSourceSearchResponse, AppError> {
    search_across_sources_inner(state, query, filter, Some(on_event)).await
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
            let group =
                Box::pin(search_single_source(&state_ref, row, &q_owned, task_cancel)).await;
            (idx, group)
        });
    }

    let mut ordered: Vec<(usize, SourceSearchGroupView)> = Vec::with_capacity(total);
    let mut done = 0_usize;
    let mut superseded = false;
    let overall_deadline = tokio::time::Instant::now() + MULTI_SEARCH_OVERALL_DEADLINE;
    loop {
        let next = tokio::select! {
            biased;
            () = wait_until_gen_superseded(&mut cancel_rx, my_gen) => {
                superseded = true;
                cancel_token.cancel();
                set.abort_all();
                break;
            }
            () = tokio::time::sleep_until(overall_deadline) => {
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
    if superseded {
        return Err(AppError::Cancelled { code: "cancelled" });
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

async fn heal_search_source_kind(
    db: &Database,
    http: &HttpClient,
    source_id: i64,
    base_url: &Url,
    kind: &mut CmsKind,
    effective_search_tmpl: &mut Option<String>,
    learned_profile: Option<&mangacore::SiteProfile>,
) {
    let has_learned = learned_profile.is_some_and(|p| p.search_url_template.is_some());
    if !matches!(*kind, CmsKind::BrowserOnly | CmsKind::Unknown)
        || effective_search_tmpl.is_some()
        || has_learned
    {
        return;
    }
    let Ok(outcome) = detect_site_structure(http, base_url.as_str()).await else {
        return;
    };
    if outcome.kind == *kind && outcome.search_template.is_none() {
        return;
    }
    let upgraded = (outcome.kind != *kind).then_some(outcome.kind.as_storage_str());
    let _ = db
        .heal_saved_source_discovery(source_id, upgraded, outcome.search_template.as_deref())
        .await;
    if outcome.kind != *kind {
        *kind = outcome.kind;
    }
    if effective_search_tmpl.is_none() {
        *effective_search_tmpl = outcome.search_template;
    }
}

fn empty_search_group(source: SavedSourceView, error: String) -> SourceSearchGroupView {
    SourceSearchGroupView {
        source,
        entries: Vec::new(),
        error: Some(error),
    }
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
        return empty_search_group(view, "invalid base url".to_owned());
    };
    let mut kind = CmsKind::from_storage_str(&row.source_kind);
    let learned_profile = match base_url.host_str() {
        Some(h) => mangacore::ProfileStore::get_by_host(&state.profiles, h)
            .await
            .ok()
            .flatten(),
        None => None,
    };
    let http = state.registry.http().with_cancellation(cancel);
    let mut effective_search_tmpl = row.search_template.clone();
    let query_filter = CatalogFilterQuery {
        query: Some(query.to_owned()),
        ..CatalogFilterQuery::default()
    }
    .normalized();
    let cache_key = CatalogCache::source_key(source_id, 1, &query_filter);
    if let Some(cached) = state.catalogs.get(&cache_key).await {
        return SourceSearchGroupView {
            source: view,
            entries: cached.entries,
            error: None,
        };
    }
    let fut = async {
        if let Some(layer0_cat) = crate::services::api_sources::resolve_catalog_layer0(
            state,
            &base_url,
            Some(&query_filter),
            1,
        )
        .await
        {
            return Ok(layer0_cat);
        }
        if matches!(kind, CmsKind::BrowserOnly | CmsKind::Unknown)
            && let Some(api_cat) = try_rest_manga_v5_catalog_fallback(
                &http,
                &base_url,
                Some(query),
                Some(&query_filter),
                1,
            )
            .await
        {
            return Ok(api_cat);
        }
        heal_search_source_kind(
            &state.db,
            &http,
            source_id,
            &base_url,
            &mut kind,
            &mut effective_search_tmpl,
            learned_profile.as_ref(),
        )
        .await;
        browse_or_search_with_profile(
            &http,
            learned_profile.as_ref(),
            kind,
            &base_url,
            effective_search_tmpl.as_deref(),
            Some(query),
            1,
        )
        .await
    };
    let source_timeout = if state.is_vpn_active() {
        MULTI_SEARCH_SOURCE_VPN_TIMEOUT
    } else {
        MULTI_SEARCH_SOURCE_TIMEOUT
    };
    match tokio::time::timeout(source_timeout, Box::pin(fut)).await {
        Ok(Ok(cat)) => {
            let mapped = map_catalog_view(cat, Some(source_id), &state.proxy_key);
            state.catalogs.insert(cache_key, mapped.clone()).await;
            SourceSearchGroupView {
                source: view,
                entries: mapped.entries,
                error: None,
            }
        }
        Ok(Err(err)) => empty_search_group(view, err.to_string()),
        Err(_) => empty_search_group(view, format!("timeout ({}s)", source_timeout.as_secs())),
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

pub(crate) async fn ensure_source_db_only_for_url(
    state: &AppState,
    series_url: &Url,
    tags: &[String],
) -> Option<Url> {
    let Ok(root) = normalize_source_root(series_url.as_str()) else {
        return None;
    };
    let host = root.host_str().map(str::to_owned);
    if let Ok(Some(existing)) = state
        .db
        .find_matching_saved_source(None, host.as_deref())
        .await
    {
        if existing.icon_url.is_some() {
            return None;
        }
    } else {
        let source_key = build_source_key(CmsKind::Unknown, None, &root);
        let label = infer_site_label(&root, "web");
        let adult = detect_adult_signals(series_url, "", &[], tags);
        let _ = state
            .db
            .upsert_discovered_source(&UpsertSavedSource {
                source_key: &source_key,
                display_name: &label,
                base_url: root.as_str(),
                source_kind: CmsKind::Unknown.as_storage_str(),
                parser_ref: None,
                search_template: None,
                icon_url: None,
                detected_adult: adult,
                placement: SourcePlacement::Auto,
                prefer_new_name: false,
                filter_schema: None,
            })
            .await;
    }
    Some(root)
}

pub(crate) async fn ensure_source_for_url_manga(
    state: &AppState,
    series_url: &Url,
    tags: &[String],
) {
    let Some(root) = ensure_source_db_only_for_url(state, series_url, tags).await else {
        return;
    };

    let max_mb = state
        .max_cache_mb
        .load(std::sync::atomic::Ordering::Relaxed);
    let deps = AutoRecordDeps {
        db: state.db.clone(),
        http: state.registry.http().clone(),
        images: state.images.clone(),
        max_mb,
    };
    let record = AutoSourceRecord {
        adult_hint: detect_adult_signals(series_url, "", &[], tags),
        site_label: infer_site_label(&root, "web"),
        source_key_hint: mangacore::SiteId::generic(series_url.host_str().unwrap_or("web"))
            .as_storage_key(),
        search_tmpl: None,
        url: root,
        initial_schema: None,
    };
    tokio::spawn(async move {
        auto_record_source_task(deps, record).await;
    });
}

#[expect(dead_code, reason = "legacy auto-record fn")]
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

#[expect(dead_code, reason = "legacy auto-record fn")]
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

struct InFlightHostGuard(String);

impl Drop for InFlightHostGuard {
    fn drop(&mut self) {
        AUTO_SOURCE_IN_FLIGHT.remove(&self.0);
    }
}

fn collect_unique_backup_roots(urls: Vec<Url>) -> Vec<(String, Url)> {
    let mut unique_roots: Vec<(String, Url)> = Vec::new();
    let mut seen_hosts: std::collections::HashSet<String> = std::collections::HashSet::new();
    for series_url in urls {
        let Ok(root) = normalize_source_root(series_url.as_str()) else {
            continue;
        };
        let Some(host) = root.host_str() else {
            continue;
        };
        let bare = normalize_host_key(host);
        if bare.is_empty() || !seen_hosts.insert(bare.clone()) {
            continue;
        }
        unique_roots.push((bare, root));
    }
    unique_roots
}

pub(crate) async fn ensure_sources_for_backup_urls(
    state: &Arc<AppState>,
    urls: Vec<Url>,
    bg_gen: &Arc<AtomicU64>,
    expected_gen: u64,
) {
    let unique_roots = collect_unique_backup_roots(urls);
    if unique_roots.is_empty() {
        return;
    }

    let existing_rows = state
        .db
        .list_saved_sources(VisibilityFilter::All)
        .await
        .unwrap_or_default();
    let mut existing_by_host: std::collections::HashMap<String, bool> =
        std::collections::HashMap::with_capacity(existing_rows.len());
    for row in existing_rows {
        if let Ok(parsed) = Url::parse(&row.base_url)
            && let Some(h) = parsed.host_str()
        {
            let bare = normalize_host_key(h);
            let has_meta = row.icon_url.is_some() && row.filter_schema_json.is_some();
            existing_by_host
                .entry(bare)
                .and_modify(|v| *v = *v || has_meta)
                .or_insert(has_meta);
        }
    }

    let mut to_enrich: Vec<Url> = Vec::new();
    for (bare, root) in unique_roots {
        match existing_by_host.get(&bare).copied() {
            Some(true) => {}
            Some(false) => {
                if to_enrich.len() < 25 {
                    to_enrich.push(root);
                }
            }
            None => {
                let source_key = build_source_key(CmsKind::Unknown, None, &root);
                let label = infer_site_label(&root, "web");
                let adult = detect_adult_signals(&root, "", &[], &[]);
                let _ = state
                    .db
                    .upsert_discovered_source(&UpsertSavedSource {
                        source_key: &source_key,
                        display_name: &label,
                        base_url: root.as_str(),
                        source_kind: CmsKind::Unknown.as_storage_str(),
                        parser_ref: None,
                        search_template: None,
                        icon_url: None,
                        detected_adult: adult,
                        placement: SourcePlacement::Auto,
                        prefer_new_name: false,
                        filter_schema: None,
                    })
                    .await;
                if to_enrich.len() < 25 {
                    to_enrich.push(root);
                }
            }
        }
    }

    if to_enrich.is_empty() {
        return;
    }

    let deps = AutoRecordDeps {
        db: state.db.clone(),
        http: state.registry.http().clone(),
        images: state.images.clone(),
        max_mb: state.max_cache_mb.load(Ordering::Relaxed),
    };
    let gen_ref = Arc::clone(bg_gen);
    tokio::spawn(async move {
        tokio::time::sleep(Duration::from_millis(1200)).await;
        for root in to_enrich {
            if gen_ref.load(Ordering::Acquire) != expected_gen {
                break;
            }
            let record = AutoSourceRecord {
                site_label: infer_site_label(&root, "web"),
                source_key_hint: mangacore::SiteId::generic(root.host_str().unwrap_or("web"))
                    .as_storage_key(),
                search_tmpl: None,
                adult_hint: detect_adult_signals(&root, "", &[], &[]),
                url: root,
                initial_schema: None,
            };
            auto_record_source_task(deps.clone(), record).await;
            tokio::time::sleep(Duration::from_millis(250)).await;
        }
    });
}

#[expect(
    clippy::too_many_lines,
    reason = "single-flight host-deduplicated background source structure, icon, and filter schema enrichment"
)]
async fn auto_record_source_task(deps: AutoRecordDeps, rec: AutoSourceRecord) {
    let Ok(root) = normalize_source_root(rec.url.as_str()) else {
        return;
    };
    let Some(host_guard_key) = root
        .host_str()
        .map(normalize_host_key)
        .filter(|h| !h.is_empty())
    else {
        return;
    };
    if !AUTO_SOURCE_IN_FLIGHT.insert(host_guard_key.clone()) {
        return;
    }
    let _host_guard = InFlightHostGuard(host_guard_key);
    let Ok(_sem_permit) = AUTO_SOURCE_SEM.acquire().await else {
        return;
    };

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
        reachability,
    ) = match outcome {
        Some(o) => (
            o.kind,
            o.parser_ref,
            o.search_template,
            o.icon_candidates,
            o.adult_detected || rec.adult_hint,
            o.display_name,
            Some(o.filter_schema),
            o.reachability,
        ),
        None => (
            default_kind_from_hint(&rec.source_key_hint, &rec.url),
            None,
            None,
            Vec::new(),
            rec.adult_hint,
            rec.site_label.clone(),
            None,
            SiteReachability::Unreachable,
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

    let chosen_icon = if reachability == SiteReachability::Unreachable {
        None
    } else {
        resolve_and_cache_icon(&bg_http, &deps.images, &icon_candidates, &root, deps.max_mb).await
    };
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

fn is_icon_host_transport_dead(err: &ScrapeError, cand: &Url, base_url: &Url) -> bool {
    let same_host = cand
        .host_str()
        .zip(base_url.host_str())
        .is_some_and(|(a, b)| {
            a.trim_start_matches("www.")
                .eq_ignore_ascii_case(b.trim_start_matches("www."))
        });
    same_host
        && matches!(
            err,
            ScrapeError::TlsFailure { .. }
                | ScrapeError::DnsFailure { .. }
                | ScrapeError::Timeout { .. }
        )
}

fn is_icon_auth_or_challenge_gated(err: &ScrapeError) -> bool {
    matches!(
        err,
        ScrapeError::Blocked { .. }
            | ScrapeError::AccessRestricted { .. }
            | ScrapeError::HttpStatus {
                status: 401 | 403,
                ..
            }
    )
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
    let fetch_opts = ImageFetchOptions {
        priority: RequestPriority::Background,
        max_retries: Some(0),
        timeout: Some(Duration::from_secs(3)),
    };
    let mut gated_fallback: Option<String> = None;

    for cand in candidates.iter().take(4) {
        let key = ImageCache::key_for_url(cand.as_str());
        if images.has_cached_url(cand.as_str()) {
            return Some(cand.as_str().to_owned());
        }
        match tokio::time::timeout(
            Duration::from_secs(3),
            http.fetch_image_with_options(cand, Some(base_url), fetch_opts),
        )
        .await
        {
            Ok(Ok(fetched)) if !fetched.bytes.is_empty() => {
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
            Ok(Err(err)) => {
                if is_icon_auth_or_challenge_gated(&err) && gated_fallback.is_none() {
                    gated_fallback = Some(cand.as_str().to_owned());
                }
                if is_icon_host_transport_dead(&err, cand, base_url) {
                    break;
                }
            }
            Err(_) => {
                let timeout_err = ScrapeError::Timeout {
                    url: cand.clone(),
                    timeout_secs: 3,
                };
                if is_icon_host_transport_dead(&timeout_err, cand, base_url) {
                    break;
                }
            }
            Ok(Ok(_)) => {}
        }
    }

    gated_fallback
}

fn build_saved_source_schema(row: &SavedSourceRow) -> SiteFilterSchema {
    row.filter_schema_json
        .as_deref()
        .and_then(|raw| serde_json::from_str::<SiteFilterSchema>(raw).ok())
        .unwrap_or_default()
}

pub(crate) fn map_saved_source_view(row: SavedSourceRow, proxy_key: &[u8; 32]) -> SavedSourceView {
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

pub(crate) fn build_source_key(
    _kind: CmsKind,
    _parser_ref: Option<&str>,
    base_url: &Url,
) -> String {
    let bare = base_url
        .host_str()
        .map_or_else(|| "unknown".to_owned(), mangacore::normalize_host_key);
    format!("host:{bare}")
}

fn infer_site_label(url: &Url, hint: &str) -> String {
    if let Some(host) = url.host_str() {
        return host.trim_start_matches("www.").to_owned();
    }
    hint.to_owned()
}

fn default_kind_from_hint(_hint: &str, _url: &Url) -> CmsKind {
    CmsKind::UniversalHeuristic
}

#[cfg(test)]
mod tests {
    use url::Url;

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
        use super::is_unfiltered_catalog_url;

        for ok_url in [
            "https://alpha.example.invalid/latest/page-2.html",
            "https://beta.example.invalid/titles?page=2",
            "https://gamma.example.invalid/manga?page=3",
        ] {
            let parsed = Url::parse(ok_url).expect("valid url");
            assert!(
                is_unfiltered_catalog_url(&parsed),
                "unfiltered page URL must be allowed: {ok_url}"
            );
        }

        for filtered_url in [
            "https://alpha.example.invalid/search/page-2.html?category=26&status=-1",
            "https://alpha.example.invalid/genre/action/page-2.html",
            "https://beta.example.invalid/titles?includedTags[]=action&page=2",
            "https://gamma.example.invalid/genres/action?page=2",
            "https://example.invalid/?s=hero&page=2",
        ] {
            let parsed = Url::parse(filtered_url).expect("valid url");
            assert!(
                !is_unfiltered_catalog_url(&parsed),
                "filtered/tag/search URL must never overwrite unfiltered source cache: {filtered_url}"
            );
        }
    }

    #[test]
    fn icon_probe_helpers_stop_on_same_host_transport_and_preserve_gated_only() {
        use mangacore::ScrapeError;

        use super::{is_icon_auth_or_challenge_gated, is_icon_host_transport_dead};

        let base = Url::parse("https://www.site.example.invalid/").expect("valid base");
        let same_host_icon =
            Url::parse("https://site.example.invalid/favicon.ico").expect("valid same icon");
        let cdn_icon =
            Url::parse("https://cdn.other.example.invalid/icon.png").expect("valid cdn icon");

        let tls_err = ScrapeError::TlsFailure {
            host: "site.example.invalid".to_owned(),
            url: same_host_icon.as_str().to_owned(),
            detail: "os error 104".to_owned(),
        };
        let not_found_err = ScrapeError::HttpStatus {
            status: 404,
            url: same_host_icon.clone(),
        };
        let forbidden_err = ScrapeError::HttpStatus {
            status: 403,
            url: same_host_icon.clone(),
        };
        let blocked_err = ScrapeError::Blocked {
            host: "site.example.invalid".to_owned(),
            url: same_host_icon.clone(),
        };
        let restricted_err = ScrapeError::AccessRestricted {
            host: "site.example.invalid".to_owned(),
            url: same_host_icon.as_str().to_owned(),
            status: 401,
            detail: "login required".to_owned(),
        };

        assert!(is_icon_host_transport_dead(
            &tls_err,
            &same_host_icon,
            &base
        ));
        assert!(!is_icon_host_transport_dead(&tls_err, &cdn_icon, &base));
        assert!(!is_icon_host_transport_dead(
            &not_found_err,
            &same_host_icon,
            &base
        ));
        assert!(is_icon_auth_or_challenge_gated(&forbidden_err));
        assert!(is_icon_auth_or_challenge_gated(&blocked_err));
        assert!(is_icon_auth_or_challenge_gated(&restricted_err));
        assert!(!is_icon_auth_or_challenge_gated(&not_found_err));
        assert!(!is_icon_auth_or_challenge_gated(&tls_err));
    }
}
