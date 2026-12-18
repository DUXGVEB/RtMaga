//! Background periodic checker for new chapters on manga in reading history.

use std::collections::HashMap;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::Duration;

use rand::Rng;
use serde::Serialize;
use tauri::{AppHandle, Emitter};
use tokio::sync::{Semaphore, watch};
use tokio::task::JoinSet;
use tracing::{debug, info, warn};
use url::Url;

use crate::error::AppError;
use crate::repo::manga::MangaRow;
use crate::repo::now_unix_secs;
use crate::settings::Language;
use crate::state::AppState;

/// Minimum interval (seconds) between automatic re-checks of the same manga.
const MIN_RECHECK_COOLDOWN_SECS: i64 = 3600;

/// Maximum distinct remote hosts checked concurrently during a background update sweep.
const MAX_CONCURRENT_UPDATE_HOSTS: usize = 3;

/// Controls whether a check skips recently checked manga or forces checking all history items.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum CheckScope {
    /// Background tick: skip manga checked within the last hour.
    Scheduled,
    /// User pressed "Check now": check every manga currently in reading history.
    ManualNow,
}

/// Newly discovered chapter info emitted to the UI.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct FoundUpdate {
    pub manga_id: i64,
    pub title: String,
    pub latest: String,
}

/// Progress update emitted while checking multiple manga.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct UpdateProgress {
    pub done: usize,
    pub total: usize,
}

/// Summary returned to the caller of `check_updates_now`.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct UpdateSummary {
    pub checked: usize,
    pub found: Vec<FoundUpdate>,
    pub cancelled: bool,
}

/// Immediately cancels any active manual or scheduled chapter-update check.
pub(crate) fn cancel_update_check(app: &AppHandle, state: &AppState) -> u64 {
    let next = state
        .update_cancel_gen
        .fetch_add(1, Ordering::AcqRel)
        .saturating_add(1);
    let _ = state.update_cancel_tx.send_replace(next);
    let _ = app.emit("updates://progress", UpdateProgress { done: 0, total: 0 });
    next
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

/// Spawns or restarts the background update loop according to current [`crate::settings::Settings`].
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

    let interval = Duration::from_secs(u64::from(settings.updates.interval_hours) * 3600);
    let task_state = Arc::clone(&state);
    let task = tokio::spawn(async move {
        // Brief startup delay so the window paints before any background network activity.
        tokio::time::sleep(Duration::from_secs(12)).await;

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

/// Checks eligible bookmarked and reading-history manga across up to 3 distinct hosts
/// concurrently (polite jitter between consecutive requests to the same host), strictly at
/// [`RequestPriority::Background`] and with headless browser rendering disabled.
///
/// # Errors
///
/// Returns [`AppError::Db`] if reading history cannot be queried.
#[expect(
    clippy::too_many_lines,
    reason = "runs multi-host update check with cancellation guard, per-host bucket scheduling, and progress emissions"
)]
pub(crate) async fn run_update_check(
    app: &AppHandle,
    state: &Arc<AppState>,
    scope: CheckScope,
) -> Result<UpdateSummary, AppError> {
    if state
        .update_check_running
        .compare_exchange(false, true, Ordering::AcqRel, Ordering::Acquire)
        .is_err()
    {
        debug!("chapter update check already in progress, skipping overlapping run");
        return Ok(UpdateSummary {
            checked: 0,
            found: Vec::new(),
            cancelled: false,
        });
    }
    let _guard = RunGuard(&state.update_check_running);
    let run_gen = state.update_cancel_gen.load(Ordering::Acquire);
    let mut cancel_rx = state.update_cancel_tx.subscribe();

    let settings = state.current_settings().await;
    let now = now_unix_secs();

    let candidates = state.db.list_targets_for_updates().await?;
    let targets: Vec<MangaRow> = candidates
        .into_iter()
        .filter(|m| {
            scope == CheckScope::ManualNow
                || m.checked_at
                    .is_none_or(|ts| now.saturating_sub(ts) >= MIN_RECHECK_COOLDOWN_SECS)
        })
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

    // Partition targets by host while preserving bookmark-first priority within each host bucket.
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

    let host_sem = Arc::new(Semaphore::new(MAX_CONCURRENT_UPDATE_HOSTS));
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
        set.spawn(async move {
            let mut sem_cancel_rx = task_cancel_rx.clone();
            let permit = tokio::select! {
                biased;
                () = wait_for_update_cancel(&mut sem_cancel_rx, run_gen) => return (Vec::new(), 0_usize),
                res = sem.acquire() => match res {
                    Ok(p) => p,
                    Err(_) => return (Vec::new(), 0_usize),
                }
            };
            let _permit = permit;
            check_host_bucket(
                &app_clone,
                &state_ref,
                bucket,
                &done_ref,
                total,
                task_cancel_rx,
                run_gen,
            )
            .await
        });
    }

    let mut found = Vec::new();
    let mut created_notifications = 0_usize;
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
                if let Ok((host_found, host_notifs)) = res {
                    found.extend(host_found);
                    created_notifications += host_notifs;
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
        checked: total,
        found,
        cancelled: false,
    })
}

#[expect(clippy::too_many_lines, reason = "host bucket update check")]
async fn check_host_bucket(
    app: &AppHandle,
    state: &AppState,
    bucket: Vec<MangaRow>,
    done_counter: &AtomicUsize,
    total: usize,
    mut cancel_rx: watch::Receiver<u64>,
    run_gen: u64,
) -> (Vec<FoundUpdate>, usize) {
    let mut found = Vec::new();
    let mut created_notifications = 0_usize;

    let bucket_len = bucket.len();
    for (idx, manga_row) in bucket.into_iter().enumerate() {
        if *cancel_rx.borrow() != run_gen {
            break;
        }
        if idx > 0 {
            let jitter_ms = rand::thread_rng().gen_range(600_u64..=1200_u64);
            tokio::select! {
                biased;
                () = wait_for_update_cancel(&mut cancel_rx, run_gen) => break,
                () = tokio::time::sleep(Duration::from_millis(jitter_ms)) => {}
            }
        }

        let effective_url =
            crate::services::library::rewrite_raw_url_if_mirrored(state, &manga_row.url).await;

        let offline_root = crate::services::url_manga::offline_root(&state.data_dir);
        let tmp_dir = offline_root.join(format!(".upd_{}", manga_row.id));
        let cancel_tok = mangacore::CancellationToken::new();
        let resolved_opt = tokio::select! {
            biased;
            () = wait_for_update_cancel(&mut cancel_rx, run_gen) => break,
            res = mangacore::url_manga::meta::lay_thong_tin_truyen(
                &state.url_manga_client,
                &effective_url,
                &offline_root,
                &tmp_dir,
                &mangacore::url_manga::NoopWebViewBridge,
                &cancel_tok,
                false,
            ) => res,
        };
        let _ = std::fs::remove_dir_all(&tmp_dir);

        if *cancel_rx.borrow() != run_gen {
            break;
        }

        let mut halt_host_bucket = false;
        match resolved_opt {
            Ok(info) => {
                if let Ok(parsed_url) = url::Url::parse(&info.url) {
                    let mut fresh = mangacore::Manga::minimal(
                        parsed_url,
                        mangacore::SiteId::Generic(manga_row.site.clone()),
                        info.tieu_de,
                        None,
                        Vec::new(),
                    );
                    fresh.chapters = info
                        .chuong
                        .into_iter()
                        .filter_map(|c| {
                            url::Url::parse(&c.url).ok().map(|u| {
                                let num = c.so.and_then(|v| v.to_string().parse::<f32>().ok());
                                mangacore::ChapterRef::simple(u, c.ten, num)
                            })
                        })
                        .collect();
                    if let Ok(discovered) = state.db.record_update_check(manga_row.id, &fresh).await
                        && !discovered.is_empty()
                    {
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
                            created_notifications += 1;
                        }

                        info!(
                            title = %manga_row.title,
                            chapters = %range_label,
                            count = discovered.len(),
                            "discovered new chapter(s)"
                        );
                        found.push(FoundUpdate {
                            manga_id: manga_row.id,
                            title: manga_row.title,
                            latest: range_label,
                        });
                    }
                }
            }
            Err(err) => {
                if matches!(
                    err,
                    mangacore::url_manga::UrlMangaError::LoginRequired(_)
                        | mangacore::url_manga::UrlMangaError::PaidContent(_)
                ) {
                    warn!(
                        domain = %mangacore::log_domain_str(&effective_url),
                        err = %mangacore::redact_error_for_log(&err),
                        remaining = bucket_len.saturating_sub(idx + 1),
                        "host rate-limited or blocked during update check; aborting remaining bucket titles"
                    );
                    halt_host_bucket = true;
                } else {
                    warn!(
                        domain = %mangacore::log_domain_str(&effective_url),
                        err = %mangacore::redact_error_for_log(&err),
                        "failed to check manga for updates"
                    );
                }
            }
        }

        if halt_host_bucket {
            let remaining = bucket_len.saturating_sub(idx);
            let done = done_counter.fetch_add(remaining, Ordering::Relaxed) + remaining;
            let _ = app.emit("updates://progress", UpdateProgress { done, total });
            break;
        }

        let done = done_counter.fetch_add(1, Ordering::Relaxed) + 1;
        let _ = app.emit("updates://progress", UpdateProgress { done, total });
    }

    (found, created_notifications)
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
