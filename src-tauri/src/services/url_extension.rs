use std::collections::HashSet;
use std::time::Duration;

use mangacore::http::validate_public_http_url;
use mangacore::{
    CmsKind, DohConfig, ExtensionFormatKind, ExtractedExtensionSource, MAX_AMBIGUOUS_PROBE_BYTES,
    MAX_INDEX_BYTES, MAX_REPO_PROBE_CANDIDATES, MAX_SUB_INDEX_HOPS, ParsedExtensionPayload,
    ProxyConfig, UrlExtensionError, UrlRouteDecision, build_doh_resolver, classify_source_bar_url,
    deduplicate_extracted_sources, discover_index_urls_from_html, infer_repo_label_from_url,
    normalize_url, parse_extension_bytes, redact_url_for_diagnostics, repo_probe_urls,
    rewrite_code_host_to_raw, sibling_index_probe_urls, unwrap_embedded_extension_url,
};
use reqwest::header::{ACCEPT, CONTENT_TYPE, ETAG, IF_NONE_MATCH};
use serde::{Deserialize, Serialize};
use tracing::warn;
use url::Url;

use crate::error::AppError;
use crate::repo::diagnostics::redact_sensitive;
use crate::repo::sources::{SourcePlacement, UpsertSavedSource, VisibilityFilter};
use crate::repo::url_extension_history::{
    UpsertUrlExtensionHistory, UrlExtensionHistoryRow, UrlExtensionHistorySummaryRow,
};
use crate::services::sources::{
    SavedSourceView, add_saved_source, build_source_key, bump_catalog_prefetch_gen,
    map_saved_source_view, reject_if_source_blocked,
};
use crate::state::AppState;

const EXTENSION_CONNECT_TIMEOUT: Duration = Duration::from_secs(4);
const EXTENSION_REQUEST_TIMEOUT: Duration = Duration::from_secs(9);
const EXTENSION_HARD_DEADLINE_SECS: u64 = 26;
const MAX_HTTP_REDIRECTS: usize = 6;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
#[non_exhaustive]
pub(crate) enum ExtensionRefreshMode {
    Cached,
    Refresh,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct ExtractedExtensionSourceView {
    pub base_url: String,
    pub display_name: String,
    pub host: String,
    pub lang: String,
    pub is_nsfw: bool,
    pub icon_url: Option<String>,
    pub already_saved: bool,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct ExtensionHistoryItemView {
    pub id: i64,
    pub label: String,
    pub input_url: String,
    pub resolved_index_url: String,
    pub format_kind: ExtensionFormatKind,
    pub source_count: usize,
    pub last_fetched_at: i64,
    pub created_at: i64,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct ExtensionUrlPreview {
    pub history_id: i64,
    pub label: String,
    pub input_url: String,
    pub resolved_index_url: String,
    pub format_kind: ExtensionFormatKind,
    pub last_fetched_at: i64,
    pub from_cache: bool,
    pub sources: Vec<ExtractedExtensionSourceView>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
#[non_exhaustive]
pub(crate) enum SourceBarSubmitOutcome {
    SavedSource { source: Box<SavedSourceView> },
    ExtensionPreview { preview: ExtensionUrlPreview },
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct SelectedExtensionSourceInput {
    pub base_url: String,
    pub display_name: String,
    pub is_nsfw: bool,
    pub icon_url: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct ImportExtensionSourcesResult {
    pub added_count: usize,
    pub skipped_count: usize,
    pub sources: Vec<SavedSourceView>,
}

#[derive(Debug)]
enum RemoteFetchOutcome {
    NotModified {
        etag: Option<String>,
    },
    Ok {
        final_url: Url,
        bytes: Vec<u8>,
        etag: Option<String>,
        content_type: Option<String>,
    },
}

#[derive(Debug)]
struct ResolvedIndexResult {
    label: String,
    resolved_index_url: Url,
    format_kind: ExtensionFormatKind,
    etag: Option<String>,
    sources: Vec<ExtractedExtensionSource>,
}

fn map_url_ext_error(err: UrlExtensionError) -> AppError {
    match err {
        UrlExtensionError::InvalidUrl(message) => AppError::InvalidUrl { message },
        UrlExtensionError::UnsupportedBinaryPackage => AppError::UnsupportedFormat {
            message: "Direct binary packages are not downloaded. Paste an extension repository index URL instead.".to_owned(),
        },
        UrlExtensionError::PayloadTooLarge => AppError::UnsupportedFormat {
            message: "Extension index exceeds the maximum allowed size.".to_owned(),
        },
        UrlExtensionError::NoExternalUrls { entry_count } => AppError::UnsupportedFormat {
            message: format!(
                "This extension index lists {entry_count} binary packages with no external website URLs."
            ),
        },
        UrlExtensionError::DecompressionFailed(message)
        | UrlExtensionError::MalformedIndex(message) => AppError::UnsupportedFormat { message },
        UrlExtensionError::NoIndexDiscovered => AppError::UnsupportedFormat {
            message: "No extension repository index link was found at this URL.".to_owned(),
        },
        other => AppError::UnsupportedFormat {
            message: other.to_string(),
        },
    }
}

pub(crate) async fn submit_source_or_extension_url(
    state: &AppState,
    raw_url: &str,
    placement: SourcePlacement,
) -> Result<SourceBarSubmitOutcome, AppError> {
    tokio::time::timeout(
        Duration::from_secs(EXTENSION_HARD_DEADLINE_SECS),
        submit_source_or_extension_url_inner(state, raw_url, placement),
    )
    .await
    .map_err(|_| AppError::Timeout {
        timeout_secs: EXTENSION_HARD_DEADLINE_SECS,
        message: "Source or extension resolution timed out.".to_owned(),
    })?
}

async fn submit_source_or_extension_url_inner(
    state: &AppState,
    raw_url: &str,
    placement: SourcePlacement,
) -> Result<SourceBarSubmitOutcome, AppError> {
    let unwrapped = unwrap_embedded_extension_url(raw_url);
    let effective_raw = unwrapped.as_deref().unwrap_or(raw_url);
    reject_if_source_blocked(effective_raw)?;
    let parsed = normalize_url(effective_raw).map_err(AppError::from)?;
    validate_public_http_url(&parsed).map_err(AppError::from)?;

    match classify_source_bar_url(&parsed) {
        UrlRouteDecision::UnsupportedBinaryPackage => Err(map_url_ext_error(
            UrlExtensionError::UnsupportedBinaryPackage,
        )),
        UrlRouteDecision::ExtensionIndexDirect | UrlRouteDecision::ExtensionRepoPage => {
            let preview =
                resolve_extension_url(state, parsed.as_str(), ExtensionRefreshMode::Refresh)
                    .await?;
            Ok(SourceBarSubmitOutcome::ExtensionPreview { preview })
        }
        UrlRouteDecision::AmbiguousWeb => {
            resolve_ambiguous_web_url(state, &parsed, placement).await
        }
        _ => {
            let source = add_saved_source(state, parsed.as_str(), None, placement).await?;
            Ok(SourceBarSubmitOutcome::SavedSource {
                source: Box::new(source),
            })
        }
    }
}

async fn resolve_ambiguous_web_url(
    state: &AppState,
    parsed: &Url,
    placement: SourcePlacement,
) -> Result<SourceBarSubmitOutcome, AppError> {
    let outcome = fetch_remote_bytes(state, parsed, None, MAX_AMBIGUOUS_PROBE_BYTES).await;
    let Ok(RemoteFetchOutcome::Ok {
        final_url,
        bytes,
        etag,
        content_type,
    }) = outcome
    else {
        let source = add_saved_source(state, parsed.as_str(), None, placement).await?;
        return Ok(SourceBarSubmitOutcome::SavedSource {
            source: Box::new(source),
        });
    };

    let looks_html = is_html_response(content_type.as_deref(), &bytes);
    if !looks_html
        && let Ok(resolved) = resolve_payload_bytes(state, parsed, &final_url, &bytes, etag).await
    {
        let preview = persist_and_build_preview(state, parsed.as_str(), resolved).await?;
        return Ok(SourceBarSubmitOutcome::ExtensionPreview { preview });
    }

    if looks_html && let Ok(html) = std::str::from_utf8(&bytes) {
        let discovered = discover_index_urls_from_html(html, &final_url);
        if !discovered.is_empty()
            && let Ok(resolved) = try_resolve_candidate_list(state, parsed, &discovered).await
        {
            let preview = persist_and_build_preview(state, parsed.as_str(), resolved).await?;
            return Ok(SourceBarSubmitOutcome::ExtensionPreview { preview });
        }
        let sibling_probes = sibling_index_probe_urls(&final_url);
        if !sibling_probes.is_empty()
            && let Ok(resolved) = try_resolve_candidate_list(state, parsed, &sibling_probes).await
        {
            let preview = persist_and_build_preview(state, parsed.as_str(), resolved).await?;
            return Ok(SourceBarSubmitOutcome::ExtensionPreview { preview });
        }
    }

    let source = add_saved_source(state, final_url.as_str(), None, placement).await?;
    Ok(SourceBarSubmitOutcome::SavedSource {
        source: Box::new(source),
    })
}

pub(crate) async fn resolve_extension_url(
    state: &AppState,
    raw_url: &str,
    refresh_mode: ExtensionRefreshMode,
) -> Result<ExtensionUrlPreview, AppError> {
    tokio::time::timeout(
        Duration::from_secs(EXTENSION_HARD_DEADLINE_SECS),
        resolve_extension_url_inner(state, raw_url, refresh_mode),
    )
    .await
    .map_err(|_| AppError::Timeout {
        timeout_secs: EXTENSION_HARD_DEADLINE_SECS,
        message: "Extension index resolution timed out.".to_owned(),
    })?
}

async fn resolve_extension_url_inner(
    state: &AppState,
    raw_url: &str,
    refresh_mode: ExtensionRefreshMode,
) -> Result<ExtensionUrlPreview, AppError> {
    let unwrapped = unwrap_embedded_extension_url(raw_url);
    let effective_raw = unwrapped.as_deref().unwrap_or(raw_url);
    let parsed = normalize_url(effective_raw).map_err(AppError::from)?;
    validate_public_http_url(&parsed).map_err(AppError::from)?;

    if classify_source_bar_url(&parsed) == UrlRouteDecision::UnsupportedBinaryPackage {
        return Err(map_url_ext_error(
            UrlExtensionError::UnsupportedBinaryPackage,
        ));
    }

    let input_key = parsed.as_str();
    let existing = state
        .db
        .get_url_extension_history_by_input_url(input_key)
        .await?;

    if refresh_mode == ExtensionRefreshMode::Cached
        && let Some(row) = existing
    {
        return build_preview_from_history_row(state, row, PreviewOrigin::Cache).await;
    }

    let existing_etag = existing.as_ref().and_then(|r| r.etag.as_deref());
    let fetch_target = rewrite_code_host_to_raw(&parsed).unwrap_or_else(|| parsed.clone());

    if classify_source_bar_url(&parsed) == UrlRouteDecision::ExtensionRepoPage
        && rewrite_code_host_to_raw(&parsed).is_none()
    {
        let resolved = resolve_repo_landing_page(state, &parsed).await?;
        return persist_and_build_preview(state, input_key, resolved).await;
    }

    let outcome = fetch_remote_bytes(state, &fetch_target, existing_etag, MAX_INDEX_BYTES).await?;
    match outcome {
        RemoteFetchOutcome::NotModified { etag } => {
            if let Some(prev) = existing {
                let touched = state
                    .db
                    .touch_url_extension_history_fetched(prev.id, etag.as_deref())
                    .await?
                    .unwrap_or(prev);
                return build_preview_from_history_row(state, touched, PreviewOrigin::Cache).await;
            }
            let retry = fetch_remote_bytes(state, &fetch_target, None, MAX_INDEX_BYTES).await?;
            let RemoteFetchOutcome::Ok {
                final_url,
                bytes,
                etag: fresh_etag,
                ..
            } = retry
            else {
                return Err(map_url_ext_error(UrlExtensionError::NoIndexDiscovered));
            };
            let resolved =
                resolve_payload_bytes(state, &parsed, &final_url, &bytes, fresh_etag).await?;
            persist_and_build_preview(state, input_key, resolved).await
        }
        RemoteFetchOutcome::Ok {
            final_url,
            bytes,
            etag,
            content_type,
        } => {
            if is_html_response(content_type.as_deref(), &bytes) {
                let resolved = resolve_html_index_hop(state, &parsed, &final_url, &bytes).await?;
                return persist_and_build_preview(state, input_key, resolved).await;
            }
            let resolved = resolve_payload_bytes(state, &parsed, &final_url, &bytes, etag).await?;
            persist_and_build_preview(state, input_key, resolved).await
        }
    }
}

pub(crate) async fn list_extension_url_history(
    state: &AppState,
) -> Result<Vec<ExtensionHistoryItemView>, AppError> {
    let rows = state.db.list_url_extension_history().await?;
    Ok(rows.into_iter().map(map_history_summary).collect())
}

pub(crate) async fn open_extension_url_history(
    state: &AppState,
    id: i64,
    refresh_mode: ExtensionRefreshMode,
) -> Result<ExtensionUrlPreview, AppError> {
    let row = state
        .db
        .get_url_extension_history_by_id(id)
        .await?
        .ok_or_else(|| AppError::NotFound {
            message: format!("Extension history entry {id} was not found."),
        })?;

    if refresh_mode == ExtensionRefreshMode::Cached {
        return build_preview_from_history_row(state, row, PreviewOrigin::Cache).await;
    }

    let resolved_url = Url::parse(&row.resolved_index_url)
        .or_else(|_| normalize_url(&row.input_url))
        .map_err(|e| AppError::InvalidUrl {
            message: e.to_string(),
        })?;
    let input_url = normalize_url(&row.input_url).unwrap_or_else(|_| resolved_url.clone());

    match fetch_remote_bytes(state, &resolved_url, row.etag.as_deref(), MAX_INDEX_BYTES).await? {
        RemoteFetchOutcome::NotModified { etag } => {
            let touched = state
                .db
                .touch_url_extension_history_fetched(row.id, etag.as_deref())
                .await?
                .unwrap_or(row);
            build_preview_from_history_row(state, touched, PreviewOrigin::Cache).await
        }
        RemoteFetchOutcome::Ok {
            final_url,
            bytes,
            etag,
            content_type,
        } => {
            let resolved = if is_html_response(content_type.as_deref(), &bytes) {
                resolve_html_index_hop(state, &input_url, &final_url, &bytes).await?
            } else {
                resolve_payload_bytes(state, &input_url, &final_url, &bytes, etag).await?
            };
            persist_and_build_preview(state, &row.input_url, resolved).await
        }
    }
}

pub(crate) async fn delete_extension_url_history(
    state: &AppState,
    id: i64,
) -> Result<(), AppError> {
    let deleted = state.db.delete_url_extension_history(id).await?;
    if !deleted {
        return Err(AppError::NotFound {
            message: format!("Extension history entry {id} was not found."),
        });
    }
    Ok(())
}

pub(crate) async fn import_selected_extension_sources(
    state: &AppState,
    entries: Vec<SelectedExtensionSourceInput>,
) -> Result<ImportExtensionSourcesResult, AppError> {
    let mut added_sources: Vec<SavedSourceView> = Vec::new();
    let mut skipped_count = 0usize;

    for entry in entries {
        let Ok(parsed) = normalize_url(&entry.base_url) else {
            skipped_count = skipped_count.saturating_add(1);
            continue;
        };
        if validate_public_http_url(&parsed).is_err() {
            skipped_count = skipped_count.saturating_add(1);
            continue;
        }
        let icon_url = entry
            .icon_url
            .as_deref()
            .and_then(|raw| normalize_url(raw).ok())
            .filter(|u| validate_public_http_url(u).is_ok())
            .map(String::from);

        let clean_name = entry.display_name.trim();
        let fallback_host = parsed.host_str().unwrap_or("Source");
        let display_name = if clean_name.is_empty() {
            fallback_host
        } else {
            clean_name
        };

        let source_key = build_source_key(CmsKind::UniversalHeuristic, None, &parsed);
        let placement = if entry.is_nsfw {
            SourcePlacement::Auto
        } else {
            SourcePlacement::ForceMain
        };

        let saved = state
            .db
            .upsert_discovered_source(&UpsertSavedSource {
                source_key: &source_key,
                display_name,
                base_url: parsed.as_str(),
                source_kind: CmsKind::UniversalHeuristic.as_storage_str(),
                parser_ref: None,
                search_template: None,
                icon_url: icon_url.as_deref(),
                detected_adult: entry.is_nsfw,
                placement,
                prefer_new_name: !clean_name.is_empty(),
                filter_schema: None,
            })
            .await?;

        added_sources.push(map_saved_source_view(saved, &state.proxy_key));
    }

    if !added_sources.is_empty() {
        state.catalogs.invalidate_all();
        bump_catalog_prefetch_gen();
    }

    Ok(ImportExtensionSourcesResult {
        added_count: added_sources.len(),
        skipped_count,
        sources: added_sources,
    })
}

async fn resolve_repo_landing_page(
    state: &AppState,
    repo_url: &Url,
) -> Result<ResolvedIndexResult, AppError> {
    let probes = repo_probe_urls(repo_url);
    if !probes.is_empty()
        && let Ok(found) = try_resolve_candidate_list(state, repo_url, &probes).await
    {
        return Ok(found);
    }

    let outcome = fetch_remote_bytes(state, repo_url, None, MAX_AMBIGUOUS_PROBE_BYTES).await?;
    let RemoteFetchOutcome::Ok {
        final_url, bytes, ..
    } = outcome
    else {
        return Err(map_url_ext_error(UrlExtensionError::NoIndexDiscovered));
    };
    resolve_html_index_hop(state, repo_url, &final_url, &bytes).await
}

async fn resolve_html_index_hop(
    state: &AppState,
    input_url: &Url,
    page_url: &Url,
    html_bytes: &[u8],
) -> Result<ResolvedIndexResult, AppError> {
    let html = std::str::from_utf8(html_bytes).map_err(|_| {
        map_url_ext_error(UrlExtensionError::MalformedIndex(
            "HTML landing page is not valid UTF-8".to_owned(),
        ))
    })?;
    let candidates = discover_index_urls_from_html(html, page_url);
    if candidates.is_empty() {
        return Err(map_url_ext_error(UrlExtensionError::NoIndexDiscovered));
    }
    try_resolve_candidate_list(state, input_url, &candidates).await
}

async fn try_resolve_candidate_list(
    state: &AppState,
    input_url: &Url,
    candidates: &[Url],
) -> Result<ResolvedIndexResult, AppError> {
    let mut last_err: Option<AppError> = None;
    for candidate in candidates.iter().take(MAX_REPO_PROBE_CANDIDATES) {
        match fetch_remote_bytes(state, candidate, None, MAX_INDEX_BYTES).await {
            Ok(RemoteFetchOutcome::Ok {
                final_url,
                bytes,
                etag,
                content_type,
            }) => {
                if is_html_response(content_type.as_deref(), &bytes) {
                    continue;
                }
                match resolve_payload_bytes(state, input_url, &final_url, &bytes, etag).await {
                    Ok(resolved) => return Ok(resolved),
                    Err(err) => last_err = Some(err),
                }
            }
            Ok(RemoteFetchOutcome::NotModified { .. }) => {}
            Err(err) => last_err = Some(err),
        }
    }
    Err(last_err.unwrap_or_else(|| map_url_ext_error(UrlExtensionError::NoIndexDiscovered)))
}

async fn resolve_payload_bytes(
    state: &AppState,
    input_url: &Url,
    index_url: &Url,
    bytes: &[u8],
    etag: Option<String>,
) -> Result<ResolvedIndexResult, AppError> {
    match parse_extension_bytes(bytes, index_url).map_err(map_url_ext_error)? {
        ParsedExtensionPayload::Sources {
            repo_name,
            format_kind,
            sources,
        } => Ok(ResolvedIndexResult {
            label: repo_name.unwrap_or_else(|| infer_repo_label_from_url(input_url)),
            resolved_index_url: index_url.clone(),
            format_kind,
            etag,
            sources,
        }),
        ParsedExtensionPayload::SubIndexUrls { repo_name, urls } => {
            let mut merged: Vec<ExtractedExtensionSource> = Vec::new();
            for raw_sub in urls.into_iter().take(MAX_SUB_INDEX_HOPS) {
                let Ok(sub_url) = normalize_url(&raw_sub) else {
                    continue;
                };
                if validate_public_http_url(&sub_url).is_err() {
                    continue;
                }
                let Ok(RemoteFetchOutcome::Ok {
                    final_url,
                    bytes: sub_bytes,
                    ..
                }) = fetch_remote_bytes(state, &sub_url, None, MAX_INDEX_BYTES).await
                else {
                    warn!(
                        target = %redact_url_for_diagnostics(sub_url.as_str()),
                        "failed to fetch meta-repo sub-index"
                    );
                    continue;
                };
                if let Ok(ParsedExtensionPayload::Sources { sources, .. }) =
                    parse_extension_bytes(&sub_bytes, &final_url)
                {
                    merged.extend(sources);
                }
            }
            let deduped = deduplicate_extracted_sources(merged, Some(index_url));
            if deduped.is_empty() {
                return Err(map_url_ext_error(UrlExtensionError::NoExternalUrls {
                    entry_count: 0,
                }));
            }
            Ok(ResolvedIndexResult {
                label: repo_name.unwrap_or_else(|| infer_repo_label_from_url(input_url)),
                resolved_index_url: index_url.clone(),
                format_kind: ExtensionFormatKind::MetaRepoJson,
                etag,
                sources: deduped,
            })
        }
        ParsedExtensionPayload::NoExternalUrlsInIndex { entry_count, .. } => {
            Err(map_url_ext_error(UrlExtensionError::NoExternalUrls {
                entry_count,
            }))
        }
        _ => Err(map_url_ext_error(UrlExtensionError::NoIndexDiscovered)),
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum PreviewOrigin {
    Fresh,
    Cache,
}

async fn persist_and_build_preview(
    state: &AppState,
    input_url: &str,
    resolved: ResolvedIndexResult,
) -> Result<ExtensionUrlPreview, AppError> {
    let sources_json =
        serde_json::to_string(&resolved.sources).map_err(|e| AppError::Internal {
            message: format!("failed to serialize extracted sources: {e}"),
        })?;
    let source_count = i64::try_from(resolved.sources.len()).unwrap_or(i64::MAX);
    let row = state
        .db
        .upsert_url_extension_history(&UpsertUrlExtensionHistory {
            label: &resolved.label,
            input_url,
            resolved_index_url: resolved.resolved_index_url.as_str(),
            format_kind: resolved.format_kind.as_storage_str(),
            etag: resolved.etag.as_deref(),
            source_count,
            sources_json: &sources_json,
        })
        .await?;
    build_preview_with_sources(state, &row, resolved.sources, PreviewOrigin::Fresh).await
}

async fn build_preview_from_history_row(
    state: &AppState,
    row: UrlExtensionHistoryRow,
    origin: PreviewOrigin,
) -> Result<ExtensionUrlPreview, AppError> {
    let sources: Vec<ExtractedExtensionSource> =
        serde_json::from_str(&row.sources_json).unwrap_or_default();
    build_preview_with_sources(state, &row, sources, origin).await
}

async fn build_preview_with_sources(
    state: &AppState,
    row: &UrlExtensionHistoryRow,
    sources: Vec<ExtractedExtensionSource>,
    origin: PreviewOrigin,
) -> Result<ExtensionUrlPreview, AppError> {
    let saved_rows = state.db.list_saved_sources(VisibilityFilter::All).await?;
    let mut saved_hosts: HashSet<String> = HashSet::with_capacity(saved_rows.len());
    for saved in saved_rows {
        if let Ok(u) = Url::parse(&saved.base_url)
            && let Some(h) = u.host_str()
        {
            saved_hosts.insert(mangacore::normalize_host_key(h));
        }
    }

    let items = sources
        .into_iter()
        .map(|src| {
            let norm_host = mangacore::normalize_host_key(&src.host);
            let already_saved = saved_hosts.contains(&norm_host);
            ExtractedExtensionSourceView {
                base_url: src.base_url,
                display_name: src.display_name,
                host: src.host,
                lang: src.lang,
                is_nsfw: src.is_nsfw,
                icon_url: src.icon_url,
                already_saved,
            }
        })
        .collect();

    Ok(ExtensionUrlPreview {
        history_id: row.id,
        label: row.label.clone(),
        input_url: row.input_url.clone(),
        resolved_index_url: row.resolved_index_url.clone(),
        format_kind: ExtensionFormatKind::from_storage_str(&row.format_kind),
        last_fetched_at: row.last_fetched_at,
        from_cache: origin == PreviewOrigin::Cache,
        sources: items,
    })
}

fn map_history_summary(row: UrlExtensionHistorySummaryRow) -> ExtensionHistoryItemView {
    ExtensionHistoryItemView {
        id: row.id,
        label: row.label,
        input_url: row.input_url,
        resolved_index_url: row.resolved_index_url,
        format_kind: ExtensionFormatKind::from_storage_str(&row.format_kind),
        source_count: usize::try_from(row.source_count).unwrap_or(0),
        last_fetched_at: row.last_fetched_at,
        created_at: row.created_at,
    }
}

fn is_html_response(content_type: Option<&str>, bytes: &[u8]) -> bool {
    if content_type.is_some_and(|ct| {
        let lower = ct.to_ascii_lowercase();
        lower.contains("text/html") || lower.contains("application/xhtml+xml")
    }) {
        return true;
    }
    let Ok(text) = std::str::from_utf8(&bytes[..bytes.len().min(256)]) else {
        return false;
    };
    let lower = text
        .trim_start_matches('\u{feff}')
        .trim_start()
        .to_ascii_lowercase();
    lower.starts_with("<!doctype html") || lower.starts_with("<html")
}

async fn fetch_remote_bytes(
    state: &AppState,
    url: &Url,
    if_none_match: Option<&str>,
    max_bytes: usize,
) -> Result<RemoteFetchOutcome, AppError> {
    validate_public_http_url(url).map_err(AppError::from)?;
    let settings = state.current_settings().await;
    let client = build_extension_http_client(url, &settings.doh, &settings.proxy)?;

    let mut req = client.get(url.clone()).header(
        ACCEPT,
        "application/octet-stream, application/json, text/html;q=0.7, */*;q=0.5",
    );
    if let Some(etag) = if_none_match.map(str::trim).filter(|s| !s.is_empty()) {
        req = req.header(IF_NONE_MATCH, etag);
    }

    let mut resp = req.send().await.map_err(|e| AppError::Network {
        message: format!(
            "Failed to reach extension index: {}",
            redact_sensitive(&e.to_string())
        ),
    })?;

    let resp_etag = resp
        .headers()
        .get(ETAG)
        .and_then(|v| v.to_str().ok())
        .map(str::to_owned);
    let resp_ct = resp
        .headers()
        .get(CONTENT_TYPE)
        .and_then(|v| v.to_str().ok())
        .map(str::to_owned);

    if resp.status() == reqwest::StatusCode::NOT_MODIFIED {
        return Ok(RemoteFetchOutcome::NotModified { etag: resp_etag });
    }
    if !resp.status().is_success() {
        return Err(AppError::HttpError {
            status: resp.status().as_u16(),
            message: format!("Remote server returned HTTP {}.", resp.status().as_u16()),
        });
    }

    let final_url = resp.url().clone();
    validate_public_http_url(&final_url).map_err(AppError::from)?;

    let max_u64 = u64::try_from(max_bytes).unwrap_or(u64::MAX);
    if resp.content_length().is_some_and(|len| len > max_u64) {
        return Err(map_url_ext_error(UrlExtensionError::PayloadTooLarge));
    }

    let mut body = Vec::new();
    while let Some(chunk) = resp.chunk().await.map_err(|e| AppError::Network {
        message: format!(
            "Failed while reading extension index: {}",
            redact_sensitive(&e.to_string())
        ),
    })? {
        if body.len().saturating_add(chunk.len()) > max_bytes {
            return Err(map_url_ext_error(UrlExtensionError::PayloadTooLarge));
        }
        body.extend_from_slice(&chunk);
    }

    Ok(RemoteFetchOutcome::Ok {
        final_url,
        bytes: body,
        etag: resp_etag,
        content_type: resp_ct,
    })
}

fn build_extension_http_client(
    url: &Url,
    doh_cfg: &DohConfig,
    proxy_cfg: &ProxyConfig,
) -> Result<reqwest::Client, AppError> {
    let redirect_policy = reqwest::redirect::Policy::custom(|attempt| {
        if attempt.previous().len() >= MAX_HTTP_REDIRECTS {
            return attempt.error("too many redirects");
        }
        if let Err(err) = validate_public_http_url(attempt.url()) {
            return attempt.error(err.to_string());
        }
        attempt.follow()
    });

    let mut builder = reqwest::Client::builder()
        .user_agent(mangacore::http::DEFAULT_USER_AGENT)
        .connect_timeout(EXTENSION_CONNECT_TIMEOUT)
        .timeout(EXTENSION_REQUEST_TIMEOUT)
        .redirect(redirect_policy);

    let mut using_proxy = false;
    if let Some((endpoint, allow_fallback)) = proxy_cfg.resolve_for_url(url) {
        match endpoint.sanitized_url() {
            Ok(proxy_url) => {
                let mut proxy = reqwest::Proxy::all(&proxy_url).map_err(|e| AppError::Network {
                    message: format!("Invalid proxy configuration: {e}"),
                })?;
                if let Some(user) = endpoint.username.as_deref().map(str::trim)
                    && !user.is_empty()
                {
                    proxy = proxy.basic_auth(user, endpoint.password.as_deref().unwrap_or(""));
                }
                builder = builder.proxy(proxy);
                using_proxy = true;
            }
            Err(err) if !allow_fallback => {
                return Err(AppError::Network {
                    message: format!("Configured proxy is invalid: {err}"),
                });
            }
            Err(_) => {}
        }
    }

    if !using_proxy {
        builder = builder.no_proxy();
        if let Some(resolver) = build_doh_resolver(doh_cfg).map_err(|e| AppError::Network {
            message: format!("Encrypted DNS configuration error: {e}"),
        })? {
            builder = builder.dns_resolver(resolver);
        }
    }

    builder.build().map_err(|e| AppError::Network {
        message: format!("Failed to initialize HTTP client: {e}"),
    })
}
