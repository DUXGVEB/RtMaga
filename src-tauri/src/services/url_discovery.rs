use std::collections::{HashMap, HashSet};
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Duration;

use mangacore::url_extension::ExtractedExtensionSource;
use mangacore::url_manga::discover::{
    CanvasStatus, DISCOVER_CACHE_TTL_SECS, DiscoverCandidateInput, MAX_CHAPTER_CANVAS_PROBES,
    MAX_DISCOVER_PROBE_CANDIDATES, MIN_TITLE_MATCH_SCORE, ProbePolicy, ProbeState,
    UrlSuggestionItem, canonicalize_discovery_url, discovery_url_sha256, expand_query_titles,
    filter_url_suggestions, is_valid_discovery_query, probe_series_candidate, score_title_match,
    should_fire_canonical_wave, sort_url_suggestions,
};
use mangacore::url_manga::meta::extract_chapter_number_str;
use mangacore::{
    CancellationToken, CmsKind, ProfileStore, UrlKind, browse_or_search_with_profile,
    parse_catalog_html,
};
use serde::Serialize;
use tauri::ipc::Channel;
use tokio::sync::Semaphore;
use tokio::task::JoinSet;
use url::Url;

use crate::error::AppError;
use crate::image_proxy::encode_cover_token;
use crate::repo::sources::{SavedSourceRow, VisibilityFilter};
use crate::repo::url_discovery::UpsertDiscoveryProbe;
use crate::services::url_manga::get_host_read_mode;
use crate::state::AppState;

static URL_DISCOVER_GEN: AtomicU64 = AtomicU64::new(0);
const DISCOVER_SOURCE_CONCURRENCY: usize = 8;
const DISCOVER_PROBE_CONCURRENCY: usize = 8;
const DISCOVER_SOURCE_TIMEOUT_SECS: u64 = 5;
const DISCOVER_SOURCE_VPN_TIMEOUT_SECS: u64 = 8;
const DISCOVER_HARD_DEADLINE_SECS: u64 = 25;

fn source_timeout_for_state(state: &AppState) -> Duration {
    if state.is_vpn_active() {
        Duration::from_secs(DISCOVER_SOURCE_VPN_TIMEOUT_SECS)
    } else {
        Duration::from_secs(DISCOVER_SOURCE_TIMEOUT_SECS)
    }
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct UrlSuggestionView {
    pub url: String,
    pub canonical_url: String,
    pub title: String,
    pub host: String,
    pub source_name: String,
    pub cover_token: Option<String>,
    pub chapter_count: u32,
    pub effective_chapters: u32,
    pub chapter_count_estimated: bool,
    pub latest_chapter_label: Option<String>,
    pub canvas_status: CanvasStatus,
    pub title_score: f32,
    pub probe_state: ProbeState,
    pub probe_latency_ms: u32,
    pub already_in_library: bool,
    pub library_manga_id: Option<i64>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct UrlDiscoveryResponse {
    pub query: String,
    pub expanded_titles: Vec<String>,
    pub items: Vec<UrlSuggestionView>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(
    tag = "event",
    rename_all = "camelCase",
    rename_all_fields = "camelCase"
)]
#[non_exhaustive]
pub(crate) enum UrlDiscoveryStreamEvent {
    Started {
        query: String,
        expanded_titles: Vec<String>,
        total_sources: usize,
    },
    Upsert {
        items: Vec<UrlSuggestionView>,
        done_sources: usize,
        total_sources: usize,
    },
    Finished {
        total_items: usize,
        verified_items: usize,
    },
}

fn is_debug_local_host(raw: &str) -> bool {
    if !cfg!(debug_assertions) {
        return false;
    }
    Url::parse(raw.trim())
        .ok()
        .and_then(|u| u.host_str().map(str::to_owned))
        .is_some_and(|h| h == "10.0.2.2" || h == "127.0.0.1")
}

fn policy_for_url(raw: &str) -> ProbePolicy {
    if is_debug_local_host(raw) {
        ProbePolicy::AllowLocalTest
    } else {
        ProbePolicy::PublicOnly
    }
}

fn to_suggestion_view(item: UrlSuggestionItem, proxy_key: &[u8; 32]) -> UrlSuggestionView {
    let cover_token = item.cover_url.as_deref().map(|cov| {
        encode_cover_token(
            cov,
            &item.canonical_url,
            item.library_manga_id,
            Some(item.host.as_str()),
            proxy_key,
        )
    });
    UrlSuggestionView {
        url: item.url,
        canonical_url: item.canonical_url,
        title: item.title,
        host: item.host,
        source_name: item.source_name,
        cover_token,
        chapter_count: item.chapter_count,
        effective_chapters: item.effective_chapters,
        chapter_count_estimated: item.chapter_count_estimated,
        latest_chapter_label: item.latest_chapter_label,
        canvas_status: item.canvas_status,
        title_score: item.title_score,
        probe_state: item.probe_state,
        probe_latency_ms: item.probe_latency_ms,
        already_in_library: item.already_in_library,
        library_manga_id: item.library_manga_id,
    }
}

pub(crate) async fn cancel_manga_url_discovery(state: &AppState) {
    URL_DISCOVER_GEN.fetch_add(1, Ordering::AcqRel);
    let mut guard = state.url_discover_cancel.lock().await;
    if let Some(tok) = guard.take() {
        tok.cancel();
    }
}

fn host_canvas_hint_for_url(state: &AppState, raw_url: &str) -> CanvasStatus {
    if get_host_read_mode(state, raw_url).as_deref() == Some("webview") {
        CanvasStatus::CanvasConfirmed
    } else {
        CanvasStatus::Unknown
    }
}

async fn harvest_local_candidates(
    state: &AppState,
    raw_query: &str,
    alt_titles: &[String],
) -> Vec<UrlSuggestionItem> {
    let Ok(rows) = state.db.list_local_manga_for_discovery().await else {
        return Vec::new();
    };
    let mut out = Vec::new();
    for row in rows {
        let target_url = row.canonical_url.as_deref().unwrap_or(row.url.as_str());
        if target_url.starts_with("local-comic://") || target_url.starts_with("offline-manga://") {
            continue;
        }
        let score = score_title_match(raw_query, alt_titles, &row.title);
        if score < MIN_TITLE_MATCH_SCORE {
            continue;
        }
        let policy = policy_for_url(target_url);
        let Some(canonical) = canonicalize_discovery_url(target_url, policy) else {
            continue;
        };
        let host = canonical.host_str().unwrap_or("web").to_owned();
        let ch_count = u32::try_from(row.chapter_count.max(0)).unwrap_or(0);
        if ch_count == 0 {
            continue;
        }
        out.push(UrlSuggestionItem {
            url: canonical.to_string(),
            canonical_url: canonical.to_string(),
            title: row.title,
            host,
            source_name: row.site,
            cover_url: row.cover_url,
            chapter_count: ch_count,
            effective_chapters: ch_count,
            chapter_count_estimated: false,
            latest_chapter_label: row.latest_chapter_name,
            canvas_status: host_canvas_hint_for_url(state, canonical.as_str()),
            title_score: score,
            probe_state: ProbeState::Verified,
            probe_latency_ms: 1,
            already_in_library: true,
            library_manga_id: Some(row.id),
        });
    }
    out
}

fn encode_query_component(raw: &str) -> String {
    url::form_urlencoded::byte_serialize(raw.trim().as_bytes()).collect()
}

async fn search_debug_local_source(
    state: &AppState,
    base_url: &Url,
    source_name: &str,
    query: &str,
    cancel: &CancellationToken,
) -> Vec<DiscoverCandidateInput> {
    let Ok(client) = state.url_manga_client() else {
        return Vec::new();
    };
    let encoded = encode_query_component(query);
    let trimmed = base_url.as_str().trim_end_matches('/');
    let search_url = format!("{trimmed}/search?q={encoded}");
    let fut = client
        .get(&search_url)
        .timeout(source_timeout_for_state(state))
        .send();
    let selected = tokio::select! {
        biased;
        () = cancel.cancelled() => return Vec::new(),
        r = fut => r,
    };
    let Ok(resp) = selected else {
        return Vec::new();
    };
    if !resp.status().is_success() {
        return Vec::new();
    }
    let Ok(html) = resp.text().await else {
        return Vec::new();
    };
    let Ok(page_url) = Url::parse(&search_url) else {
        return Vec::new();
    };
    let Ok(parsed) = parse_catalog_html(&html, &page_url, UrlKind::SearchPage) else {
        return Vec::new();
    };
    parsed
        .entries
        .into_iter()
        .map(|e| DiscoverCandidateInput {
            url: e.url.to_string(),
            title: e.title,
            source_name: source_name.to_owned(),
            cover_url: e.cover.map(|u| u.to_string()),
            latest_chapter_label: e.latest_chapter,
            host_canvas_hint: host_canvas_hint_for_url(state, e.url.as_str()),
            already_in_library: false,
            library_manga_id: None,
        })
        .collect()
}

async fn search_source_for_candidates(
    state: &AppState,
    row: &SavedSourceRow,
    query: &str,
    cancel: &CancellationToken,
) -> Vec<DiscoverCandidateInput> {
    let Ok(base_url) = Url::parse(&row.base_url) else {
        return Vec::new();
    };
    if is_debug_local_host(base_url.as_str()) {
        return search_debug_local_source(state, &base_url, &row.display_name, query, cancel).await;
    }
    let kind = CmsKind::from_storage_str(&row.source_kind);
    let profile = match base_url.host_str() {
        Some(h) => ProfileStore::get_by_host(&state.profiles, h)
            .await
            .ok()
            .flatten(),
        None => None,
    };
    let http = state.registry.http().with_cancellation(cancel.clone());
    let fut = browse_or_search_with_profile(
        &http,
        profile.as_ref(),
        kind,
        &base_url,
        row.search_template.as_deref(),
        Some(query),
        1,
    );
    let Ok(Ok(cat)) = tokio::time::timeout(source_timeout_for_state(state), fut).await else {
        return Vec::new();
    };
    cat.entries
        .into_iter()
        .map(|entry| DiscoverCandidateInput {
            url: entry.url.to_string(),
            title: entry.title,
            source_name: row.display_name.clone(),
            cover_url: entry.cover.map(|u| u.to_string()),
            latest_chapter_label: entry.latest_chapter,
            host_canvas_hint: host_canvas_hint_for_url(state, entry.url.as_str()),
            already_in_library: false,
            library_manga_id: None,
        })
        .collect()
}

async fn load_extension_fallback_sources(
    state: &AppState,
    existing_hosts: &HashSet<String>,
) -> Vec<SavedSourceRow> {
    let Ok(summaries) = state.db.list_url_extension_history().await else {
        return Vec::new();
    };
    let mut rows = Vec::new();
    for summary in summaries.into_iter().take(4) {
        let Ok(Some(full)) = state.db.get_url_extension_history_by_id(summary.id).await else {
            continue;
        };
        let Ok(extracted) =
            serde_json::from_str::<Vec<ExtractedExtensionSource>>(&full.sources_json)
        else {
            continue;
        };
        for src in extracted {
            if rows.len() >= 8 {
                break;
            }
            let host_key = src.host.to_ascii_lowercase();
            if existing_hosts.contains(&host_key) || src.is_nsfw {
                continue;
            }
            rows.push(SavedSourceRow {
                id: 0,
                source_key: format!("ext:{host_key}"),
                display_name: src.display_name,
                base_url: src.base_url,
                source_kind: CmsKind::UniversalHeuristic.as_storage_str().to_owned(),
                parser_ref: None,
                search_template: None,
                icon_url: src.icon_url,
                is_enabled: 1,
                is_supplemental: 0,
                manual_visibility: 0,
                filter_schema_json: None,
                created_at: 0,
                updated_at: 0,
            });
        }
    }
    rows
}

async fn harvest_custom_search_candidates(
    state: &AppState,
    query: &str,
    cancel: &CancellationToken,
) -> Vec<DiscoverCandidateInput> {
    let settings = state.current_settings().await;
    let Some(endpoint) = settings.url_discovery.custom_search_endpoint else {
        return Vec::new();
    };
    let Ok(client) = state.url_manga_client() else {
        return Vec::new();
    };
    let encoded_q = encode_query_component(query);
    let req_url = if endpoint.contains("{query}") {
        endpoint.replace("{query}", &encoded_q)
    } else if endpoint.contains('?') {
        format!("{endpoint}&q={encoded_q}")
    } else {
        format!("{endpoint}?q={encoded_q}")
    };
    let mut builder = client
        .get(&req_url)
        .timeout(source_timeout_for_state(state));
    if let Some(key) = settings.url_discovery.custom_search_api_key {
        builder = builder.header("Authorization", format!("Bearer {key}"));
    }
    let selected = tokio::select! {
        biased;
        () = cancel.cancelled() => return Vec::new(),
        r = builder.send() => r,
    };
    let Ok(resp) = selected else {
        return Vec::new();
    };
    if !resp.status().is_success() {
        return Vec::new();
    }
    let Ok(val) = resp.json::<serde_json::Value>().await else {
        return Vec::new();
    };
    let items = val
        .get("results")
        .and_then(serde_json::Value::as_array)
        .or_else(|| val.get("items").and_then(serde_json::Value::as_array));
    let Some(arr) = items else {
        return Vec::new();
    };
    arr.iter()
        .take(12)
        .filter_map(|item| {
            let link = item
                .get("url")
                .or_else(|| item.get("link"))
                .and_then(serde_json::Value::as_str)?;
            let title = item
                .get("title")
                .and_then(serde_json::Value::as_str)
                .unwrap_or("")
                .to_owned();
            let host = Url::parse(link)
                .ok()
                .and_then(|u| u.host_str().map(str::to_owned))
                .unwrap_or_else(|| "web".to_owned());
            Some(DiscoverCandidateInput {
                url: link.to_owned(),
                title,
                source_name: host,
                cover_url: None,
                latest_chapter_label: None,
                host_canvas_hint: host_canvas_hint_for_url(state, link),
                already_in_library: false,
                library_manga_id: None,
            })
        })
        .collect()
}

async fn fan_out_source_search(
    state: &Arc<AppState>,
    sources: Vec<SavedSourceRow>,
    query: &str,
    cancel: &CancellationToken,
) -> Vec<DiscoverCandidateInput> {
    let sem = Arc::new(Semaphore::new(DISCOVER_SOURCE_CONCURRENCY));
    let mut set = JoinSet::new();
    for row in sources {
        let permit_sem = Arc::clone(&sem);
        let st = Arc::clone(state);
        let q = query.to_owned();
        let tok = cancel.clone();
        set.spawn(async move {
            let Ok(_permit) = permit_sem.acquire().await else {
                return Vec::new();
            };
            Box::pin(search_source_for_candidates(&st, &row, &q, &tok)).await
        });
    }
    let mut collected = Vec::new();
    while let Some(res) = set.join_next().await {
        if cancel.is_cancelled() {
            set.abort_all();
            break;
        }
        if let Ok(items) = res {
            collected.extend(items);
        }
    }
    collected
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum ChapterProbeFlag {
    Skip,
    Probe,
}

async fn probe_single_candidate_with_cache(
    state: &AppState,
    client: &reqwest::Client,
    cand: &DiscoverCandidateInput,
    raw_query: &str,
    alt_titles: &[String],
    chapter_probe: ChapterProbeFlag,
    cancel: &CancellationToken,
) -> Option<UrlSuggestionItem> {
    let policy = policy_for_url(&cand.url);
    let canonical = canonicalize_discovery_url(&cand.url, policy)?;
    let url_hash = discovery_url_sha256(canonical.as_str());
    let title_score = score_title_match(raw_query, alt_titles, &cand.title);
    if let Ok(Some(cached)) = state.db.get_url_discovery_probe(&url_hash).await {
        let ch_count = u32::try_from(cached.chapter_count.max(0)).unwrap_or(0);
        let eff = u32::try_from(cached.effective_chapters.max(0)).unwrap_or(0);
        if eff > 0 && title_score >= MIN_TITLE_MATCH_SCORE {
            return Some(UrlSuggestionItem {
                url: cached.canonical_url.clone(),
                canonical_url: cached.canonical_url,
                title: cand.title.clone(),
                host: cached.host,
                source_name: cand.source_name.clone(),
                cover_url: cand.cover_url.clone(),
                chapter_count: ch_count,
                effective_chapters: eff,
                chapter_count_estimated: cached.chapter_count_estimated != 0,
                latest_chapter_label: cached.latest_chapter_label,
                canvas_status: CanvasStatus::from_storage_str(&cached.canvas_status),
                title_score,
                probe_state: ProbeState::Verified,
                probe_latency_ms: u32::try_from(cached.probe_latency_ms.max(0)).unwrap_or(0),
                already_in_library: cand.already_in_library,
                library_manga_id: cand.library_manga_id,
            });
        }
    }

    let probed = probe_series_candidate(
        client,
        cand,
        raw_query,
        alt_titles,
        policy,
        chapter_probe == ChapterProbeFlag::Probe,
        cancel,
    )
    .await?;
    let probed_hash = discovery_url_sha256(&probed.canonical_url);
    let _ = state
        .db
        .upsert_url_discovery_probe(&UpsertDiscoveryProbe {
            url_sha256: &probed_hash,
            canonical_url: &probed.canonical_url,
            host: &probed.host,
            chapter_count: probed.chapter_count,
            effective_chapters: probed.effective_chapters,
            chapter_count_estimated: probed.chapter_count_estimated,
            latest_chapter_label: probed.latest_chapter_label.as_deref(),
            canvas_status: probed.canvas_status.as_storage_str(),
            probe_latency_ms: probed.probe_latency_ms,
            ttl_secs: DISCOVER_CACHE_TTL_SECS,
        })
        .await;
    Some(probed)
}

fn prepare_ranked_probe_queue(
    raw_candidates: Vec<DiscoverCandidateInput>,
    seen_urls: &mut HashSet<String>,
    raw_query: &str,
    alt_titles: &[String],
) -> Vec<DiscoverCandidateInput> {
    let mut scored: Vec<(f32, u32, DiscoverCandidateInput)> = Vec::new();
    for cand in raw_candidates {
        if mangacore::url_gate_manga::gate(&cand.url) == 0 {
            continue;
        }
        let policy = policy_for_url(&cand.url);
        let Some(canonical) = canonicalize_discovery_url(&cand.url, policy) else {
            continue;
        };
        if !seen_urls.insert(canonical.to_string()) {
            continue;
        }
        let score = if cand.title.trim().is_empty() {
            MIN_TITLE_MATCH_SCORE
        } else {
            score_title_match(raw_query, alt_titles, &cand.title)
        };
        if score < MIN_TITLE_MATCH_SCORE {
            continue;
        }
        let chap_hint = cand
            .latest_chapter_label
            .as_deref()
            .and_then(extract_chapter_number_str)
            .and_then(|v| {
                if v.is_finite() && v > 0.0 && v <= 50_000.0 {
                    #[expect(
                        clippy::as_conversions,
                        clippy::cast_possible_truncation,
                        clippy::cast_sign_loss,
                        reason = "bounded positive chapter hint <= 50000"
                    )]
                    Some(v.floor() as u32)
                } else {
                    None
                }
            })
            .unwrap_or(0);
        scored.push((score, chap_hint, cand));
    }
    scored.sort_by(|a, b| b.0.total_cmp(&a.0).then_with(|| b.1.cmp(&a.1)));
    scored
        .into_iter()
        .take(MAX_DISCOVER_PROBE_CANDIDATES)
        .map(|(_, _, c)| c)
        .collect()
}

struct ProbeWaveContext<'a> {
    state: &'a Arc<AppState>,
    client: &'a reqwest::Client,
    clean_q: &'a str,
    alt_titles: &'a [String],
    total_sources: usize,
    non_canvas_only: bool,
    cancel: &'a CancellationToken,
    on_event: &'a Channel<UrlDiscoveryStreamEvent>,
}

async fn run_probe_wave(
    ctx: &ProbeWaveContext<'_>,
    probe_queue: Vec<DiscoverCandidateInput>,
    by_url: &mut HashMap<String, UrlSuggestionItem>,
) {
    let probe_limiter = Arc::new(Semaphore::new(DISCOVER_PROBE_CONCURRENCY));
    let mut probe_set = JoinSet::new();
    for (idx, cand) in probe_queue.into_iter().enumerate() {
        let permit_sem = Arc::clone(&probe_limiter);
        let st = Arc::clone(ctx.state);
        let cl = ctx.client.clone();
        let q = ctx.clean_q.to_owned();
        let alts = ctx.alt_titles.to_vec();
        let tok = ctx.cancel.clone();
        let chapter_probe = if idx < MAX_CHAPTER_CANVAS_PROBES {
            ChapterProbeFlag::Probe
        } else {
            ChapterProbeFlag::Skip
        };
        probe_set.spawn(async move {
            let Ok(_permit) = permit_sem.acquire().await else {
                return None;
            };
            probe_single_candidate_with_cache(&st, &cl, &cand, &q, &alts, chapter_probe, &tok).await
        });
    }

    while let Some(res) = probe_set.join_next().await {
        if ctx.cancel.is_cancelled() {
            probe_set.abort_all();
            break;
        }
        if let Ok(Some(probed)) = res {
            by_url.insert(probed.canonical_url.clone(), probed);
            let mut snapshot: Vec<UrlSuggestionItem> = by_url.values().cloned().collect();
            sort_url_suggestions(&mut snapshot);
            let filtered = filter_url_suggestions(snapshot, ctx.non_canvas_only);
            let views: Vec<UrlSuggestionView> = filtered
                .into_iter()
                .map(|it| to_suggestion_view(it, &ctx.state.proxy_key))
                .collect();
            let _ = ctx.on_event.send(UrlDiscoveryStreamEvent::Upsert {
                items: views,
                done_sources: ctx.total_sources,
                total_sources: ctx.total_sources,
            });
        }
    }
}

async fn collect_discovery_candidates(
    state: &Arc<AppState>,
    client: &reqwest::Client,
    saved_sources: &[SavedSourceRow],
    clean_q: &str,
    cancel: &CancellationToken,
) -> (
    Vec<String>,
    Vec<UrlSuggestionItem>,
    Vec<DiscoverCandidateInput>,
) {
    let (expanded, local_items, mut harvested, custom_hits) = tokio::join!(
        expand_query_titles(client, clean_q, cancel),
        harvest_local_candidates(state, clean_q, &[]),
        fan_out_source_search(state, saved_sources.to_vec(), clean_q, cancel),
        harvest_custom_search_candidates(state, clean_q, cancel),
    );
    harvested.extend(custom_hits);

    if !cancel.is_cancelled()
        && let Some(ref canonical_title) = expanded.canonical_title
        && should_fire_canonical_wave(clean_q, canonical_title)
    {
        let extra =
            fan_out_source_search(state, saved_sources.to_vec(), canonical_title, cancel).await;
        harvested.extend(extra);
    }

    if !cancel.is_cancelled() && harvested.len() < 5 {
        let existing_hosts: HashSet<String> = saved_sources
            .iter()
            .filter_map(|s| Url::parse(&s.base_url).ok())
            .filter_map(|u| u.host_str().map(str::to_ascii_lowercase))
            .collect();
        let ext_sources = load_extension_fallback_sources(state, &existing_hosts).await;
        if !ext_sources.is_empty() {
            let ext_hits = fan_out_source_search(state, ext_sources, clean_q, cancel).await;
            harvested.extend(ext_hits);
        }
    }

    (expanded.alt_titles, local_items, harvested)
}

#[expect(
    clippy::fn_params_excessive_bools,
    clippy::too_many_lines,
    reason = "maps Tauri IPC non_canvas_only filter flag and coordinates live streaming URL discovery waves"
)]
pub(crate) async fn discover_manga_urls_stream(
    state: &Arc<AppState>,
    query: &str,
    non_canvas_only: bool,
    on_event: Channel<UrlDiscoveryStreamEvent>,
) -> Result<UrlDiscoveryResponse, AppError> {
    let clean_q = query.trim();
    if !is_valid_discovery_query(clean_q) {
        return Ok(UrlDiscoveryResponse {
            query: clean_q.to_owned(),
            expanded_titles: Vec::new(),
            items: Vec::new(),
        });
    }

    cancel_manga_url_discovery(state).await;
    let cancel = CancellationToken::new();
    {
        let mut guard = state.url_discover_cancel.lock().await;
        *guard = Some(cancel.clone());
    }
    let discover_deadline_guard = {
        let tok = cancel.clone();
        tokio::spawn(async move {
            tokio::time::sleep(Duration::from_secs(DISCOVER_HARD_DEADLINE_SECS)).await;
            tok.cancel();
        })
    };
    let client = state.url_manga_client()?;

    let saved_sources: Vec<SavedSourceRow> = state
        .db
        .list_saved_sources(VisibilityFilter::All)
        .await?
        .into_iter()
        .filter(|s| s.is_enabled != 0)
        .collect();
    let total_sources = saved_sources.len();

    let _ = on_event.send(UrlDiscoveryStreamEvent::Started {
        query: clean_q.to_owned(),
        expanded_titles: Vec::new(),
        total_sources,
    });

    let (alt_titles, mut local_items, harvested) =
        collect_discovery_candidates(state, &client, &saved_sources, clean_q, &cancel).await;

    let mut seen_urls: HashSet<String> = local_items
        .iter()
        .map(|it| it.canonical_url.clone())
        .collect();
    let probe_queue = prepare_ranked_probe_queue(harvested, &mut seen_urls, clean_q, &alt_titles);

    let mut by_url: HashMap<String, UrlSuggestionItem> = HashMap::new();
    for item in local_items.drain(..) {
        by_url.insert(item.canonical_url.clone(), item);
    }
    for cand in &probe_queue {
        let policy = policy_for_url(&cand.url);
        let Some(canonical) = canonicalize_discovery_url(&cand.url, policy) else {
            continue;
        };
        if by_url.contains_key(canonical.as_str()) {
            continue;
        }
        let hint_num = cand
            .latest_chapter_label
            .as_deref()
            .and_then(extract_chapter_number_str)
            .and_then(|v| {
                if v.is_finite() && v > 0.0 && v <= 50_000.0 {
                    #[expect(
                        clippy::as_conversions,
                        clippy::cast_possible_truncation,
                        clippy::cast_sign_loss,
                        reason = "bounded positive chapter hint <= 50000"
                    )]
                    Some(v.floor() as u32)
                } else {
                    None
                }
            })
            .unwrap_or(0);
        let score = score_title_match(clean_q, &alt_titles, &cand.title);
        let host = canonical.host_str().unwrap_or("web").to_owned();
        by_url.insert(
            canonical.to_string(),
            UrlSuggestionItem {
                url: canonical.to_string(),
                canonical_url: canonical.to_string(),
                title: cand.title.clone(),
                host,
                source_name: cand.source_name.clone(),
                cover_url: cand.cover_url.clone(),
                chapter_count: 0,
                effective_chapters: hint_num,
                chapter_count_estimated: true,
                latest_chapter_label: cand.latest_chapter_label.clone(),
                canvas_status: cand.host_canvas_hint,
                title_score: score,
                probe_state: ProbeState::Queued,
                probe_latency_ms: 0,
                already_in_library: cand.already_in_library,
                library_manga_id: cand.library_manga_id,
            },
        );
    }
    if !by_url.is_empty() {
        let current = filter_url_suggestions(by_url.values().cloned().collect(), non_canvas_only);
        let views: Vec<UrlSuggestionView> = current
            .into_iter()
            .map(|it| to_suggestion_view(it, &state.proxy_key))
            .collect();
        let _ = on_event.send(UrlDiscoveryStreamEvent::Upsert {
            items: views,
            done_sources: total_sources,
            total_sources,
        });
    }

    let wave_ctx = ProbeWaveContext {
        state,
        client: &client,
        clean_q,
        alt_titles: &alt_titles,
        total_sources,
        non_canvas_only,
        cancel: &cancel,
        on_event: &on_event,
    };
    run_probe_wave(&wave_ctx, probe_queue, &mut by_url).await;
    discover_deadline_guard.abort();

    let final_items = filter_url_suggestions(by_url.into_values().collect(), non_canvas_only);
    let verified_count = final_items
        .iter()
        .filter(|it| it.probe_state == ProbeState::Verified)
        .count();
    let views: Vec<UrlSuggestionView> = final_items
        .into_iter()
        .map(|it| to_suggestion_view(it, &state.proxy_key))
        .collect();

    let _ = on_event.send(UrlDiscoveryStreamEvent::Finished {
        total_items: views.len(),
        verified_items: verified_count,
    });

    Ok(UrlDiscoveryResponse {
        query: clean_q.to_owned(),
        expanded_titles: alt_titles,
        items: views,
    })
}
