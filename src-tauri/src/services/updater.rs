use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, LazyLock, Mutex};
use std::time::{Duration, Instant};

use mangacore::{
    CancellationToken, UrlKind, classify_update_error, extract_chapter_number,
    normalize_source_root, parse_catalog_html, should_skip_by_adaptive_cadence,
};
use rand::Rng;
use serde::Serialize;
use tauri::{AppHandle, Emitter};
use tokio::sync::{Semaphore, watch};
use tokio::task::JoinSet;
use tracing::{debug, info, warn};
use url::Url;

use crate::error::AppError;
use crate::repo::Database;
use crate::repo::manga::{MangaRow, UpdateMetaPatch};
use crate::repo::notification::UpdateErrorSummaryEntry;
use crate::repo::now_unix_secs;
use crate::services::api_sources::ApiSourceService;
use crate::services::url_manga::{
    UpdaterWebViewAccess, refresh_manga_for_updater, refresh_manga_for_updater_headless,
};
use crate::settings::{CompletedCheckPolicy, Language, Settings};
use crate::state::AppState;

const MAX_CONCURRENT_UPDATE_HOSTS: usize = 4;
const MAX_CONCURRENT_BG_HOSTS: usize = 2;
const BG_MAX_TITLES_NORMAL: i64 = 20;
const BG_MAX_TITLES_BATTERY_SAVER: i64 = 10;
const BG_TIME_BUDGET_NORMAL_SECS: u64 = 90;
const BG_TIME_BUDGET_BATTERY_SAVER_SECS: u64 = 45;
const FEED_FIRST_MIN_BUCKET: usize = 4;

static BG_CANCEL_TOKEN: LazyLock<Mutex<Option<CancellationToken>>> =
    LazyLock::new(|| Mutex::new(None));

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum CheckScope {
    Scheduled,
    ManualNow,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct FoundUpdate {
    pub manga_id: i64,
    pub title: String,
    pub latest: String,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct UpdateProgress {
    pub done: usize,
    pub total: usize,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct UpdateSummary {
    pub checked: usize,
    pub found: Vec<FoundUpdate>,
    pub cancelled: bool,
}

#[derive(Debug, Clone, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct BackgroundUpdateJsonSummary {
    pub checked: usize,
    pub found_count: usize,
    pub first_title: String,
    pub first_latest: String,
    pub first_manga_id: i64,
    pub language: String,
    pub notify_enabled: bool,
}

pub(crate) fn cancel_update_check(app: &AppHandle, state: &AppState) -> u64 {
    let next = state
        .update_cancel_gen
        .fetch_add(1, Ordering::AcqRel)
        .saturating_add(1);
    let _ = state.update_cancel_tx.send_replace(next);
    let _ = app.emit("updates://progress", UpdateProgress { done: 0, total: 0 });
    next
}

pub(crate) fn cancel_background_update_check_headless() {
    if let Ok(guard) = BG_CANCEL_TOKEN.lock()
        && let Some(ref tok) = *guard
    {
        tok.cancel();
    }
}

async fn wait_for_update_cancel(cancel_rx: &mut watch::Receiver<u64>, expected_gen: u64) {
    loop {
        if *cancel_rx.borrow() != expected_gen {
            return;
        }
        if cancel_rx.changed().await.is_err() {
            return;
        }
    }
}

pub(crate) async fn restart_background_loop(app: AppHandle, state: Arc<AppState>) {
    let mut handle_guard = state.update_task.lock().await;
    if let Some(prev) = handle_guard.take() {
        prev.abort();
    }

    let settings = state.current_settings().await;
    if !settings.updates.enabled {
        debug!("background update checker disabled");
        return;
    }

    let effective_hours = if settings.is_battery_saver_active() {
        settings.updates.interval_hours.max(6)
    } else {
        settings.updates.interval_hours
    };
    let interval = Duration::from_secs(u64::from(effective_hours) * 3600);
    let task_state = Arc::clone(&state);
    let task = tokio::spawn(async move {
        tokio::time::sleep(Duration::from_secs(25)).await;

        let mut ticker = tokio::time::interval(interval);
        loop {
            ticker.tick().await;
            if let Err(err) = run_update_check(&app, &task_state, CheckScope::Scheduled).await {
                warn!(%err, "scheduled chapter update check failed");
            }
        }
    });

    *handle_guard = Some(task);
}

struct RunGuard<'a>(&'a std::sync::atomic::AtomicBool);

impl Drop for RunGuard<'_> {
    fn drop(&mut self) {
        self.0.store(false, Ordering::Release);
    }
}

fn is_completed_status(status: Option<&str>) -> bool {
    let Some(raw) = status.map(str::trim).filter(|s| !s.is_empty()) else {
        return false;
    };
    let low = raw.to_lowercase();
    matches!(
        low.as_str(),
        "completed"
            | "complete"
            | "finished"
            | "ended"
            | "hoàn thành"
            | "hoan thanh"
            | "đã hoàn thành"
            | "完结"
            | "完結"
            | "완결"
            | "завершён"
            | "завершен"
            | "จบแล้ว"
    )
}

fn should_check_target(manga: &MangaRow, scope: CheckScope, settings: &Settings, now: i64) -> bool {
    if scope == CheckScope::ManualNow {
        return true;
    }
    if settings.updates.completed_policy == CompletedCheckPolicy::Skip
        && is_completed_status(manga.status.as_deref())
    {
        return false;
    }
    let base_interval = i64::from(settings.updates.interval_hours) * 3600;
    !should_skip_by_adaptive_cadence(
        manga.last_new_chapter_at,
        manga.checked_at,
        now,
        base_interval,
    )
}

fn group_targets_by_host(targets: Vec<MangaRow>) -> (Vec<String>, HashMap<String, Vec<MangaRow>>) {
    let mut host_order: Vec<String> = Vec::new();
    let mut by_host: HashMap<String, Vec<MangaRow>> = HashMap::new();
    for row in targets {
        let host = Url::parse(&row.url)
            .ok()
            .and_then(|u| {
                u.host_str()
                    .map(|h| h.trim_start_matches("www.").to_ascii_lowercase())
            })
            .unwrap_or_else(|| row.site.clone());
        if !by_host.contains_key(&host) {
            host_order.push(host.clone());
        }
        by_host.entry(host).or_default().push(row);
    }
    (host_order, by_host)
}

async fn try_feed_first_host_precheck(
    state: &AppState,
    bucket: Vec<MangaRow>,
    done_counter: &AtomicUsize,
    total: usize,
    app: &AppHandle,
) -> (Vec<MangaRow>, usize) {
    if bucket.len() < FEED_FIRST_MIN_BUCKET {
        return (bucket, 0);
    }
    let Some(first_url) = bucket.first().map(|m| m.url.as_str()) else {
        return (bucket, 0);
    };
    let Ok(root_url) = normalize_source_root(first_url) else {
        return (bucket, 0);
    };
    let Ok(Ok(page)) = tokio::time::timeout(
        Duration::from_secs(6),
        state.registry.http().fetch_html(&root_url),
    )
    .await
    else {
        return (bucket, 0);
    };
    let Ok(catalog) = parse_catalog_html(&page.html, &page.final_url, UrlKind::WebsiteHome) else {
        return (bucket, 0);
    };
    let mut feed_latest: HashMap<String, f64> = HashMap::new();
    for entry in catalog.entries {
        let latest_num = entry
            .latest_chapter
            .as_deref()
            .and_then(extract_chapter_number)
            .map(f64::from)
            .or_else(|| entry.chapter_count.map(f64::from));
        if let Some(num) = latest_num {
            let key = entry.url.as_str().trim_end_matches('/').to_owned();
            feed_latest.insert(key, num);
        }
    }
    if feed_latest.is_empty() {
        return (bucket, 0);
    }

    let mut remaining = Vec::with_capacity(bucket.len());
    let mut skipped_count = 0_usize;
    for row in bucket {
        let key = row.url.trim().trim_end_matches('/');
        if let Some(&feed_num) = feed_latest.get(key)
            && let Ok((_, Some(known_max), _)) =
                state.db.load_existing_chapter_baseline(row.id).await
            && feed_num <= known_max + 1e-6
        {
            let _ = state
                .db
                .touch_update_checked_only(row.id, &UpdateMetaPatch::default())
                .await;
            skipped_count += 1;
            continue;
        }
        remaining.push(row);
    }
    if skipped_count > 0 {
        let done = done_counter.fetch_add(skipped_count, Ordering::Relaxed) + skipped_count;
        let _ = app.emit("updates://progress", UpdateProgress { done, total });
    }
    (remaining, skipped_count)
}

#[expect(
    clippy::too_many_lines,
    reason = "runs multi-host update check with Feed-First precheck, cancellation guard, Battery Saver caps, and grouped notifications"
)]
pub(crate) async fn run_update_check(
    app: &AppHandle,
    state: &Arc<AppState>,
    scope: CheckScope,
) -> Result<UpdateSummary, AppError> {
    let mut acquired = false;
    for _ in 0..10 {
        if state
            .update_check_running
            .compare_exchange(false, true, Ordering::AcqRel, Ordering::Acquire)
            .is_ok()
        {
            acquired = true;
            break;
        }
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    if !acquired {
        debug!("chapter update check already in progress, skipping overlapping run");
        return Ok(UpdateSummary {
            checked: 0,
            found: Vec::new(),
            cancelled: true,
        });
    }
    let _guard = RunGuard(&state.update_check_running);
    let run_gen = state.update_cancel_gen.load(Ordering::Acquire);
    let mut cancel_rx = state.update_cancel_tx.subscribe();

    let settings = state.current_settings().await;
    let battery_saver = settings.is_battery_saver_active();
    let now = now_unix_secs();

    let candidates = state.db.list_targets_for_updates().await?;
    let targets: Vec<MangaRow> = candidates
        .into_iter()
        .filter(|m| should_check_target(m, scope, &settings, now))
        .collect();

    let total = targets.len();
    if total == 0 {
        let _ = app.emit("updates://progress", UpdateProgress { done: 0, total: 0 });
        return Ok(UpdateSummary {
            checked: 0,
            found: Vec::new(),
            cancelled: false,
        });
    }

    let _ = app.emit("updates://progress", UpdateProgress { done: 0, total });
    let (host_order, mut by_host) = group_targets_by_host(targets);
    let max_hosts = if scope == CheckScope::ManualNow {
        if battery_saver {
            2
        } else {
            MAX_CONCURRENT_UPDATE_HOSTS
        }
    } else if battery_saver {
        1
    } else {
        MAX_CONCURRENT_UPDATE_HOSTS
    };
    let host_sem = Arc::new(Semaphore::new(max_hosts));
    let done_counter = Arc::new(AtomicUsize::new(0));
    let mut set = JoinSet::new();

    for host in host_order {
        let Some(bucket) = by_host.remove(&host) else {
            continue;
        };
        let sem = Arc::clone(&host_sem);
        let state_ref = Arc::clone(state);
        let app_clone = app.clone();
        let done_ref = Arc::clone(&done_counter);
        let task_cancel_rx = cancel_rx.clone();
        let jitter_range = if scope == CheckScope::ManualNow {
            80_u64..=160_u64
        } else if battery_saver {
            1500_u64..=2500_u64
        } else {
            500_u64..=1000_u64
        };
        set.spawn(async move {
            let mut sem_cancel_rx = task_cancel_rx.clone();
            let permit = tokio::select! {
                biased;
                () = wait_for_update_cancel(&mut sem_cancel_rx, run_gen) => {
                    return BucketOutcome::default();
                }
                res = sem.acquire() => match res {
                    Ok(p) => p,
                    Err(_) => return BucketOutcome::default(),
                }
            };
            let _permit = permit;
            let (filtered_bucket, skipped_ok) =
                try_feed_first_host_precheck(&state_ref, bucket, &done_ref, total, &app_clone)
                    .await;
            let mut outcome = check_host_bucket(
                &app_clone,
                &state_ref,
                filtered_bucket,
                &done_ref,
                total,
                jitter_range,
                task_cancel_rx,
                run_gen,
            )
            .await;
            outcome.succeeded += skipped_ok;
            outcome
        });
    }

    let mut found = Vec::new();
    let mut created_notifications = 0_usize;
    let mut merged_errors: Vec<UpdateErrorSummaryEntry> = Vec::new();
    let mut succeeded_total = 0_usize;
    let mut cancelled = false;
    loop {
        tokio::select! {
            biased;
            () = wait_for_update_cancel(&mut cancel_rx, run_gen) => {
                set.abort_all();
                cancelled = true;
                break;
            }
            next = set.join_next() => {
                let Some(res) = next else {
                    break;
                };
                if let Ok(outcome) = res {
                    found.extend(outcome.found);
                    created_notifications += outcome.created_notifications;
                    merged_errors.extend(outcome.merged_errors);
                    succeeded_total += outcome.succeeded;
                }
            }
        }
    }

    if cancelled || state.update_cancel_gen.load(Ordering::Acquire) != run_gen {
        let _ = app.emit("updates://progress", UpdateProgress { done: 0, total: 0 });
        return Ok(UpdateSummary {
            checked: done_counter.load(Ordering::Relaxed),
            found: Vec::new(),
            cancelled: true,
        });
    }

    if !merged_errors.is_empty()
        && state
            .db
            .upsert_update_error_summary(&merged_errors)
            .await
            .ok()
            .flatten()
            .is_some()
    {
        created_notifications += 1;
    }

    let _ = app.emit("updates://progress", UpdateProgress { done: total, total });

    if created_notifications > 0 {
        let _ = app.emit("notifications://updated", created_notifications);
    }

    if !found.is_empty() {
        let _ = app.emit("updates://found", &found);
        if settings.updates.notify_windows {
            send_os_notification(app, &found, settings.language);
        }
    }

    Ok(UpdateSummary {
        checked: succeeded_total,
        found,
        cancelled: false,
    })
}

#[derive(Default)]
struct BucketOutcome {
    found: Vec<FoundUpdate>,
    created_notifications: usize,
    merged_errors: Vec<UpdateErrorSummaryEntry>,
    succeeded: usize,
}

#[expect(
    clippy::too_many_arguments,
    clippy::too_many_lines,
    reason = "sequential per-host update loop with jitter, cancellation, action-required alerts, and grouped error collection"
)]
async fn check_host_bucket(
    app: &AppHandle,
    state: &AppState,
    bucket: Vec<MangaRow>,
    done_counter: &AtomicUsize,
    total: usize,
    jitter_range: std::ops::RangeInclusive<u64>,
    mut cancel_rx: watch::Receiver<u64>,
    run_gen: u64,
) -> BucketOutcome {
    let mut out = BucketOutcome::default();
    let webview_access = UpdaterWebViewAccess::Foreground(app.clone());
    let bucket_len = bucket.len();
    let mut iter = bucket.into_iter().enumerate();

    while let Some((idx, manga_row)) = iter.next() {
        if *cancel_rx.borrow() != run_gen {
            break;
        }
        if idx > 0 {
            let jitter_ms = rand::thread_rng().gen_range(jitter_range.clone());
            tokio::select! {
                biased;
                () = wait_for_update_cancel(&mut cancel_rx, run_gen) => break,
                () = tokio::time::sleep(Duration::from_millis(jitter_ms)) => {}
            }
        }

        let cancel_tok = CancellationToken::new();
        let resolved_opt = tokio::select! {
            biased;
            () = wait_for_update_cancel(&mut cancel_rx, run_gen) => {
                cancel_tok.cancel();
                break;
            }
            res = refresh_manga_for_updater(state, &manga_row, &webview_access, &cancel_tok) => res,
        };

        if *cancel_rx.borrow() != run_gen {
            break;
        }

        let mut halt_host_bucket = false;
        let mut halt_code = "";
        match resolved_opt {
            Ok(discovered) if !discovered.is_empty() => {
                let notif = state
                    .db
                    .record_chapter_notification(&manga_row, &discovered)
                    .await
                    .ok()
                    .flatten();
                let range_label = notif.as_ref().map_or_else(
                    || crate::repo::notification::format_chapter_range(&discovered),
                    |n| n.chapter_range.clone(),
                );
                if notif.is_some() {
                    out.created_notifications += 1;
                }
                info!(
                    title = %manga_row.title,
                    chapters = %range_label,
                    count = discovered.len(),
                    "discovered new chapter(s)"
                );
                out.succeeded += 1;
                out.found.push(FoundUpdate {
                    manga_id: manga_row.id,
                    title: manga_row.title,
                    latest: range_label,
                });
            }
            Ok(_) => {
                out.succeeded += 1;
            }
            Err(mangacore::url_manga::UrlMangaError::Cancelled) => break,
            Err(err) => {
                let err_kind = classify_update_error(&err);
                let domain = mangacore::log_domain_str(&manga_row.url);
                warn!(
                    domain = %domain,
                    error_kind = err_kind.code(),
                    err = %mangacore::redact_error_for_log(&err),
                    "chapter update check failed"
                );
                if err_kind.requires_user_action() {
                    if state
                        .db
                        .upsert_update_action_required(&manga_row, err_kind.code())
                        .await
                        .is_ok()
                    {
                        out.created_notifications += 1;
                    }
                } else {
                    out.merged_errors.push(UpdateErrorSummaryEntry {
                        manga_id: manga_row.id,
                        title: manga_row.title.clone(),
                        error_code: err_kind.code().to_owned(),
                        domain,
                    });
                }
                if err_kind.aborts_host_bucket() {
                    halt_host_bucket = true;
                    halt_code = err_kind.code();
                }
            }
        }

        if halt_host_bucket {
            for (_, skipped_row) in iter {
                out.merged_errors.push(UpdateErrorSummaryEntry {
                    manga_id: skipped_row.id,
                    title: skipped_row.title,
                    error_code: halt_code.to_owned(),
                    domain: mangacore::log_domain_str(&skipped_row.url),
                });
            }
            let remaining = bucket_len.saturating_sub(idx);
            let done = done_counter.fetch_add(remaining, Ordering::Relaxed) + remaining;
            let _ = app.emit("updates://progress", UpdateProgress { done, total });
            break;
        }

        let done = done_counter.fetch_add(1, Ordering::Relaxed) + 1;
        let _ = app.emit("updates://progress", UpdateProgress { done, total });
    }

    out
}

#[expect(
    clippy::too_many_lines,
    reason = "standalone headless WorkManager update runner with bounded batch, wall-clock budget, and grouped error persistence"
)]
pub(crate) async fn run_background_update_check_headless(
    data_dir: PathBuf,
) -> BackgroundUpdateJsonSummary {
    let db_path = data_dir.join("rtmaga.db");
    let Ok(db) = Database::open(&db_path).await else {
        return BackgroundUpdateJsonSummary::default();
    };
    let Ok(settings) = db.load_settings().await else {
        return BackgroundUpdateJsonSummary::default();
    };
    if !settings.updates.enabled {
        return BackgroundUpdateJsonSummary::default();
    }

    let battery_saver = settings.is_battery_saver_active();
    let max_titles = if battery_saver {
        BG_MAX_TITLES_BATTERY_SAVER
    } else {
        BG_MAX_TITLES_NORMAL
    };
    let budget_secs = if battery_saver {
        BG_TIME_BUDGET_BATTERY_SAVER_SECS
    } else {
        BG_TIME_BUDGET_NORMAL_SECS
    };
    let max_hosts = if battery_saver {
        1
    } else {
        MAX_CONCURRENT_BG_HOSTS
    };

    let Ok(candidates) = db.list_targets_for_background_updates(max_titles).await else {
        return BackgroundUpdateJsonSummary::default();
    };
    let now = now_unix_secs();
    let targets: Vec<MangaRow> = candidates
        .into_iter()
        .filter(|m| should_check_target(m, CheckScope::Scheduled, &settings, now))
        .collect();
    if targets.is_empty() {
        return BackgroundUpdateJsonSummary::default();
    }

    let cancel = CancellationToken::new();
    if let Ok(mut guard) = BG_CANCEL_TOKEN.lock() {
        *guard = Some(cancel.clone());
    }
    let Ok(client) =
        mangacore::url_manga::build_http_client_with_network(&settings.doh, &settings.proxy)
    else {
        return BackgroundUpdateJsonSummary::default();
    };
    let api_layer = Arc::new(ApiSourceService::new(data_dir.join("api_sources.json")));
    let (host_order, mut by_host) = group_targets_by_host(targets);
    let host_sem = Arc::new(Semaphore::new(max_hosts));
    let deadline = Instant::now() + Duration::from_secs(budget_secs);
    let mut set = JoinSet::new();

    for host in host_order {
        let Some(bucket) = by_host.remove(&host) else {
            continue;
        };
        let sem = Arc::clone(&host_sem);
        let db_c = db.clone();
        let client_c = client.clone();
        let api_c = Arc::clone(&api_layer);
        let dir_c = data_dir.clone();
        let cancel_c = cancel.clone();
        let jitter_range = if battery_saver {
            1500_u64..=2500_u64
        } else {
            700_u64..=1300_u64
        };
        set.spawn(async move {
            let Ok(_permit) = sem.acquire().await else {
                return (0_usize, Vec::new(), Vec::new());
            };
            let mut checked = 0_usize;
            let mut found = Vec::new();
            let mut errors = Vec::new();
            for (idx, row) in bucket.into_iter().enumerate() {
                if cancel_c.is_cancelled() || Instant::now() >= deadline {
                    break;
                }
                if idx > 0 {
                    let ms = rand::thread_rng().gen_range(jitter_range.clone());
                    tokio::select! {
                        biased;
                        () = cancel_c.cancelled() => break,
                        () = tokio::time::sleep(Duration::from_millis(ms)) => {}
                    }
                }
                checked += 1;
                match refresh_manga_for_updater_headless(
                    &db_c, &client_c, &api_c, &dir_c, &row, &cancel_c,
                )
                .await
                {
                    Ok(discovered) if !discovered.is_empty() => {
                        let notif = db_c
                            .record_chapter_notification(&row, &discovered)
                            .await
                            .ok()
                            .flatten();
                        let range_label = notif.as_ref().map_or_else(
                            || crate::repo::notification::format_chapter_range(&discovered),
                            |n| n.chapter_range.clone(),
                        );
                        found.push(FoundUpdate {
                            manga_id: row.id,
                            title: row.title,
                            latest: range_label,
                        });
                    }
                    Ok(_) => {}
                    Err(mangacore::url_manga::UrlMangaError::Cancelled) => break,
                    Err(err) => {
                        let kind = classify_update_error(&err);
                        if kind.requires_user_action() {
                            let _ = db_c.upsert_update_action_required(&row, kind.code()).await;
                        } else {
                            errors.push(UpdateErrorSummaryEntry {
                                manga_id: row.id,
                                title: row.title,
                                error_code: kind.code().to_owned(),
                                domain: mangacore::log_domain_str(&row.url),
                            });
                        }
                        if kind.aborts_host_bucket() {
                            break;
                        }
                    }
                }
            }
            (checked, found, errors)
        });
    }

    let mut total_checked = 0_usize;
    let mut all_found = Vec::new();
    let mut all_errors = Vec::new();
    while let Some(res) = set.join_next().await {
        if let Ok((c, f, e)) = res {
            total_checked += c;
            all_found.extend(f);
            all_errors.extend(e);
        }
    }
    if !all_errors.is_empty() {
        let _ = db.upsert_update_error_summary(&all_errors).await;
    }
    if let Ok(mut guard) = BG_CANCEL_TOKEN.lock() {
        *guard = None;
    }

    let lang_code = match settings.language {
        Language::En => "en",
        Language::Vi => "vi",
        Language::Zh => "zh",
        Language::Ja => "ja",
        Language::Ru => "ru",
        Language::Ko => "ko",
        Language::Th => "th",
    };
    let (first_title, first_latest, first_manga_id) = all_found.first().map_or_else(
        || (String::new(), String::new(), 0_i64),
        |f| (f.title.clone(), f.latest.clone(), f.manga_id),
    );
    BackgroundUpdateJsonSummary {
        checked: total_checked,
        found_count: all_found.len(),
        first_title,
        first_latest,
        first_manga_id,
        language: lang_code.to_owned(),
        notify_enabled: settings.updates.notify_windows,
    }
}

fn send_os_notification(app: &AppHandle, found: &[FoundUpdate], language: Language) {
    let title = match language {
        Language::En => "RtMaga - New Chapters",
        Language::Vi => "RtMaga - Chương mới",
        Language::Zh => "RtMaga - 新章节",
        Language::Ja => "RtMaga - 新着チャプター",
        Language::Ru => "RtMaga - Новые главы",
        Language::Ko => "RtMaga - 새 챕터",
        Language::Th => "RtMaga - ตอนใหม่",
    };

    let count = found.len();
    let body = if count == 1 {
        format!("{} - {}", found[0].title, found[0].latest)
    } else {
        match language {
            Language::En => format!("{count} manga have new chapters available"),
            Language::Vi => format!("Có {count} truyện vừa ra chương mới"),
            Language::Zh => format!("有 {count} 部漫画更新了新章节"),
            Language::Ja => format!("{count}作品に新しいチャプターがあります"),
            Language::Ru => format!("Новые главы вышли у {count} манг"),
            Language::Ko => format!("{count}개의 만화에 새 챕터가 있습니다"),
            Language::Th => format!("มีตอนใหม่สำหรับมังงะ {count} เรื่อง"),
        }
    };

    let notif_id = i32::try_from(found[0].manga_id.rem_euclid(100_000) + 1000).unwrap_or(1001);
    let handle = app.clone();
    let title_owned = title.to_owned();
    tauri::async_runtime::spawn(async move {
        let sent = tokio::task::spawn_blocking(move || {
            crate::android_env::send_android_notification(&handle, &title_owned, &body, notif_id)
        })
        .await
        .unwrap_or(false);
        if !sent {
            warn!("failed to dispatch Android update notification");
        }
    });
}
