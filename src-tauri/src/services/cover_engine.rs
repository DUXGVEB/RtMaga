use std::sync::Arc;
use std::time::Instant;

use dashmap::DashMap;
use mangacore::cover_engine::{
    ANILIST_MIN_WIDTH, CoverResolveOutcome, CoverResolveRequest, CoverUrlPolicy,
    NOT_FOUND_RETRY_SECS, ResolvedCoverImage, ResolvedCoverOrigin, is_offline_series,
    resolve_anilist_upgrade_with, resolve_series_cover_with,
};
use mangacore::url_manga::rating_sources::{
    ANILIST_GRAPHQL_ENDPOINT, AniListRateLimiter, shared_anilist_limiter,
};
use mangacore::{CancellationToken, with_auth_sessions};
use serde::Serialize;
use tauri::{AppHandle, Emitter};
use tokio::sync::Semaphore;

use crate::cache::ImageCache;
use crate::cache::image::CacheEntryMeta;
use crate::image_proxy::encode_cover_token;
use crate::repo::manga::MangaRow;
use crate::repo::now_unix_secs;
use crate::state::AppState;

pub(crate) const EVENT_COVERS_UPDATED: &str = "library://covers-updated";
const MAX_CONCURRENT_COVER_SERIES: usize = 2;

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct CoverUpdatedEvent {
    pub manga_id: i64,
    pub cover_token: Option<String>,
    pub pending: bool,
}

#[derive(Debug)]
pub(crate) struct CoverEngineManager {
    semaphore: Arc<Semaphore>,
    battery_saver_sem: Arc<Semaphore>,
    pending: DashMap<i64, Instant>,
}

impl CoverEngineManager {
    pub(crate) fn new() -> Self {
        Self {
            semaphore: Arc::new(Semaphore::new(MAX_CONCURRENT_COVER_SERIES)),
            battery_saver_sem: Arc::new(Semaphore::new(1)),
            pending: DashMap::new(),
        }
    }

    pub(crate) fn is_pending(&self, manga_id: i64) -> bool {
        self.pending.contains_key(&manga_id)
    }

    fn try_mark_pending(&self, manga_id: i64) -> bool {
        match self.pending.entry(manga_id) {
            dashmap::mapref::entry::Entry::Occupied(_) => false,
            dashmap::mapref::entry::Entry::Vacant(vacant) => {
                vacant.insert(Instant::now());
                true
            }
        }
    }

    fn clear_pending(&self, manga_id: i64) {
        self.pending.remove(&manga_id);
    }
}

struct PendingCoverGuard {
    state: Arc<AppState>,
    manga_id: i64,
}

impl Drop for PendingCoverGuard {
    fn drop(&mut self) {
        self.state.cover_engine.clear_pending(self.manga_id);
    }
}

pub(crate) fn is_user_custom_cover(row: &MangaRow) -> bool {
    if row
        .cover_source
        .as_deref()
        .is_some_and(|s| s.eq_ignore_ascii_case("user"))
    {
        return true;
    }
    row.cover_url
        .as_deref()
        .is_some_and(|u| u.contains("cover_custom_") || u.contains("/cover/custom/"))
}

pub(crate) fn should_run_cover_engine(row: &MangaRow, now_secs: i64) -> bool {
    if is_offline_series(&row.url, &row.site) {
        return false;
    }
    if is_user_custom_cover(row) {
        return false;
    }
    let has_cover = row
        .cover_url
        .as_deref()
        .map(str::trim)
        .is_some_and(|s| !s.is_empty());
    let src = row.cover_source.as_deref().map(str::trim);
    if has_cover {
        if src.is_some_and(|s| {
            s.eq_ignore_ascii_case("anilist")
                || s.eq_ignore_ascii_case("existing_hd")
                || s.eq_ignore_ascii_case("url_hd")
        }) {
            return false;
        }
        if src.is_some_and(|s| s.eq_ignore_ascii_case("url_checked"))
            && row
                .cover_checked_at
                .is_some_and(|ts| now_secs.saturating_sub(ts) < NOT_FOUND_RETRY_SECS)
        {
            return false;
        }
        return true;
    }
    if src.is_some_and(|s| s.eq_ignore_ascii_case("not_found"))
        && row
            .cover_checked_at
            .is_some_and(|ts| now_secs.saturating_sub(ts) < NOT_FOUND_RETRY_SECS)
    {
        return false;
    }
    true
}

fn collect_series_titles(row: &MangaRow) -> Vec<String> {
    let mut titles = Vec::new();
    let trimmed_title = row.title.trim();
    if !trimmed_title.is_empty() {
        titles.push(trimmed_title.to_owned());
    }
    if let Some(orig) = row
        .original_title
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
        titles.push(orig.to_owned());
    }
    if let Some(raw_alts) = row.alt_titles_json.as_deref()
        && let Ok(parsed) = serde_json::from_str::<Vec<String>>(raw_alts)
    {
        for alt in parsed {
            let trimmed = alt.trim();
            if !trimmed.is_empty() {
                titles.push(trimmed.to_owned());
            }
        }
    }
    titles
}

fn encode_existing_cover_token(state: &AppState, row: &MangaRow) -> Option<String> {
    row.cover_url
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(|cover| {
            encode_cover_token(
                cover,
                &row.url,
                Some(row.id),
                Some(&row.site),
                &state.proxy_key,
            )
        })
}

async fn inspect_existing_cover_dims(state: &AppState, row: &MangaRow) -> Option<(u32, u32)> {
    let uri = row
        .cover_url
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())?;
    let bytes = if crate::services::url_manga::is_offline_manga_url(uri) {
        crate::services::url_manga::read_offline_image(&state.data_dir, uri)
            .await
            .map(|(b, _)| b)?
    } else {
        let key = ImageCache::key_for_url(uri);
        let meta = CacheEntryMeta {
            site: Some(&row.site),
            manga_id: Some(row.id),
            is_cover: true,
            chapter_url: None,
        };
        state
            .images
            .get_cover_original(&key, meta)
            .await
            .map(|hit| hit.bytes.to_vec())?
    };
    let info = mangacore::inspect_image_bytes(&bytes).ok()?;
    (info.width > 0 && info.height > 0).then_some((info.width, info.height))
}

async fn persist_cover_and_encode(
    state: &AppState,
    manga_id: i64,
    img: &ResolvedCoverImage,
) -> Option<String> {
    let Ok(Some(latest)) = state.db.get_manga_by_id(manga_id).await else {
        return None;
    };
    if is_user_custom_cover(&latest) {
        return encode_existing_cover_token(state, &latest);
    }
    let Ok(cover_uri) = crate::services::url_manga::persist_resolved_cover_bytes(
        state,
        &latest,
        &img.bytes,
        &img.content_type,
        img.ext,
    )
    .await
    else {
        return None;
    };
    let source_tag = match img.origin {
        ResolvedCoverOrigin::AniList => "anilist",
        ResolvedCoverOrigin::UrlImage | _ => {
            if img.width >= ANILIST_MIN_WIDTH {
                "url_hd"
            } else {
                "url_checked"
            }
        }
    };
    match state
        .db
        .save_resolved_manga_cover(manga_id, &cover_uri, source_tag)
        .await
    {
        Ok(true) => Some(encode_cover_token(
            &cover_uri,
            &latest.url,
            Some(manga_id),
            Some(&latest.site),
            &state.proxy_key,
        )),
        Ok(false) => {
            if let Ok(Some(updated)) = state.db.get_manga_by_id(manga_id).await {
                encode_existing_cover_token(state, &updated)
            } else {
                None
            }
        }
        Err(_) => None,
    }
}

async fn execute_low_res_upgrade_with(
    state: &AppState,
    manga_id: i64,
    req: &CoverResolveRequest,
    existing_dims: (u32, u32),
    anilist_endpoint: &str,
    limiter: &AniListRateLimiter,
    url_policy: CoverUrlPolicy,
) -> Option<String> {
    let Ok(client) = state.url_manga_client() else {
        return None;
    };
    let outcome = with_auth_sessions(
        state.registry.http().auth_sessions(),
        resolve_anilist_upgrade_with(
            &client,
            req,
            existing_dims,
            anilist_endpoint,
            limiter,
            url_policy,
            &CancellationToken::new(),
        ),
    )
    .await;
    match outcome {
        CoverResolveOutcome::Resolved(img) => persist_cover_and_encode(state, manga_id, &img).await,
        CoverResolveOutcome::NotFound => {
            let _ = state
                .db
                .mark_manga_cover_checked(manga_id, "url_checked")
                .await;
            None
        }
        CoverResolveOutcome::NetworkError | CoverResolveOutcome::SkippedOffline | _ => None,
    }
}

async fn execute_cover_job_with(
    state: &AppState,
    manga_id: i64,
    anilist_endpoint: &str,
    limiter: &AniListRateLimiter,
    url_policy: CoverUrlPolicy,
) -> Option<String> {
    let Ok(Some(fresh)) = state.db.get_manga_by_id(manga_id).await else {
        return None;
    };
    if !should_run_cover_engine(&fresh, now_unix_secs()) {
        return encode_existing_cover_token(state, &fresh);
    }
    let req = CoverResolveRequest {
        series_url: fresh.url.clone(),
        site: fresh.site.clone(),
        titles: collect_series_titles(&fresh),
        source_cover_url: fresh.source_cover_url.clone(),
    };
    if let Some(existing_uri) = fresh
        .cover_url
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
        match inspect_existing_cover_dims(state, &fresh).await {
            Some((w, _)) if w >= ANILIST_MIN_WIDTH => {
                let _ = state
                    .db
                    .mark_manga_cover_checked(manga_id, "existing_hd")
                    .await;
                return None;
            }
            Some(dims) => {
                return execute_low_res_upgrade_with(
                    state,
                    manga_id,
                    &req,
                    dims,
                    anilist_endpoint,
                    limiter,
                    url_policy,
                )
                .await;
            }
            None if !crate::services::url_manga::is_offline_manga_url(existing_uri) => {
                return None;
            }
            None => {}
        }
    }
    let Ok(client) = state.url_manga_client() else {
        return None;
    };
    let outcome = with_auth_sessions(
        state.registry.http().auth_sessions(),
        resolve_series_cover_with(
            &client,
            &req,
            anilist_endpoint,
            limiter,
            url_policy,
            &CancellationToken::new(),
        ),
    )
    .await;

    match outcome {
        CoverResolveOutcome::Resolved(img) => persist_cover_and_encode(state, manga_id, &img).await,
        CoverResolveOutcome::NotFound => {
            let _ = state.db.record_manga_cover_not_found(manga_id).await;
            None
        }
        CoverResolveOutcome::NetworkError | CoverResolveOutcome::SkippedOffline | _ => None,
    }
}

pub(crate) fn enqueue_for_series(app: AppHandle, state: &Arc<AppState>, row: &MangaRow) -> bool {
    let manga_id = row.id;
    if !should_run_cover_engine(row, now_unix_secs()) {
        return false;
    }
    if !state.cover_engine.try_mark_pending(manga_id) {
        return true;
    }
    let had_existing_cover = row
        .cover_url
        .as_deref()
        .map(str::trim)
        .is_some_and(|s| !s.is_empty());
    let state_bg = Arc::clone(state);
    tokio::spawn(async move {
        let guard = PendingCoverGuard {
            state: Arc::clone(&state_bg),
            manga_id,
        };
        let battery_saver = state_bg.current_settings().await.is_battery_saver_active();
        let _battery_permit = if battery_saver {
            let Ok(p) = Arc::clone(&state_bg.cover_engine.battery_saver_sem)
                .acquire_owned()
                .await
            else {
                drop(guard);
                return;
            };
            Some(p)
        } else {
            None
        };
        let Ok(_permit) = Arc::clone(&state_bg.cover_engine.semaphore)
            .acquire_owned()
            .await
        else {
            drop(guard);
            if !had_existing_cover {
                let _ = app.emit(
                    EVENT_COVERS_UPDATED,
                    CoverUpdatedEvent {
                        manga_id,
                        cover_token: None,
                        pending: false,
                    },
                );
            }
            return;
        };
        if battery_saver {
            tokio::time::sleep(std::time::Duration::from_millis(350)).await;
        }
        let cover_token = execute_cover_job_with(
            &state_bg,
            manga_id,
            ANILIST_GRAPHQL_ENDPOINT,
            shared_anilist_limiter(),
            CoverUrlPolicy::PublicOnly,
        )
        .await;
        drop(guard);
        if cover_token.is_some() || !had_existing_cover {
            let _ = app.emit(
                EVENT_COVERS_UPDATED,
                CoverUpdatedEvent {
                    manga_id,
                    cover_token,
                    pending: false,
                },
            );
        }
    });
    true
}

#[cfg(test)]
mod tests {
    use std::io::Cursor;
    use std::time::Duration;

    use image::{DynamicImage, ImageBuffer, Rgb};
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    use tokio::net::TcpListener;

    use super::*;
    use crate::cache::ImageCache;
    use crate::repo::Database;
    use crate::repo::manga::OfflineMangaDetails;
    use crate::repo::site_profiles::SqliteProfileStore;
    use crate::settings::Settings;

    fn make_png(w: u32, h: u32) -> Vec<u8> {
        let img: ImageBuffer<Rgb<u8>, Vec<u8>> = ImageBuffer::from_fn(w, h, |x, y| {
            Rgb([
                u8::try_from(x % 256).unwrap_or(0),
                u8::try_from(y % 256).unwrap_or(0),
                96,
            ])
        });
        let mut out = Vec::new();
        DynamicImage::ImageRgb8(img)
            .write_to(&mut Cursor::new(&mut out), image::ImageFormat::Png)
            .expect("encode png");
        out
    }

    async fn mk_state() -> (Arc<AppState>, std::path::PathBuf) {
        let dir = std::env::temp_dir().join(format!("rtmaga_cover_svc_{}", rand::random::<u64>()));
        std::fs::create_dir_all(&dir).expect("create temp dir");
        let db = Database::open_in_memory().await.expect("open db");
        let profiles = SqliteProfileStore::new(db.clone());
        let registry = mangacore::Registry::new().expect("registry");
        let images = ImageCache::new(dir.join("cache").join("img"), db.clone())
            .await
            .expect("cache");
        let state = AppState::new(
            dir.clone(),
            db,
            profiles,
            registry,
            images,
            Settings::default(),
            [7_u8; 32],
        );
        (state, dir)
    }

    #[tokio::test]
    async fn user_custom_cover_and_saved_cover_and_not_found_cooldown_are_respected() {
        let (state, dir) = mk_state().await;
        let manga_id = state
            .db
            .upsert_offline_manga(
                "https://example.com/series/alpha",
                "generic:example.com",
                "Alpha Blade",
                None,
                &[],
                &OfflineMangaDetails {
                    alt_titles: &[],
                    description: None,
                    ratings_json: None,
                    source_cover_url: Some("https://example.com/c.png"),
                },
                "alpha_01",
                "none",
                &[],
            )
            .await
            .expect("seed manga");

        let row0 = state
            .db
            .get_manga_by_id(manga_id)
            .await
            .expect("load")
            .expect("exists");
        assert!(
            should_run_cover_engine(&row0, now_unix_secs()),
            "new URL series without cover should run cover engine"
        );

        state
            .db
            .record_manga_cover_not_found(manga_id)
            .await
            .expect("save not_found");
        let row_nf = state
            .db
            .get_manga_by_id(manga_id)
            .await
            .expect("load")
            .expect("exists");
        let checked_at = row_nf.cover_checked_at.expect("checked_at saved");
        assert!(
            !should_run_cover_engine(&row_nf, checked_at + 60),
            "not_found must not retry within 7 days"
        );
        assert!(
            should_run_cover_engine(&row_nf, checked_at + NOT_FOUND_RETRY_SECS + 1),
            "not_found must retry after 7 days"
        );

        state
            .db
            .set_manga_user_cover(manga_id, "offline-manga://alpha_01/cover_custom_1.png")
            .await
            .expect("set user cover");
        let saved = state
            .db
            .save_resolved_manga_cover(manga_id, "offline-manga://alpha_01/cover.png", "anilist")
            .await
            .expect("guarded save");
        assert!(!saved, "user-set cover must never be overwritten");
        let row_user = state
            .db
            .get_manga_by_id(manga_id)
            .await
            .expect("load")
            .expect("exists");
        assert!(
            !should_run_cover_engine(&row_user, now_unix_secs() + NOT_FOUND_RETRY_SECS * 2),
            "user-set cover must never rerun cover engine"
        );
        assert_eq!(
            row_user.cover_url.as_deref(),
            Some("offline-manga://alpha_01/cover_custom_1.png"),
            "user-set cover URL stays intact"
        );

        let _ = std::fs::remove_dir_all(&dir);
    }

    async fn start_mock_cover_server(png: Vec<u8>) -> (String, tokio::task::JoinHandle<()>) {
        let listener = TcpListener::bind("127.0.0.1:0").await.expect("bind");
        let addr = listener.local_addr().expect("addr");
        let base = format!("http://{addr}");
        let base_srv = base.clone();
        let srv = tokio::spawn(async move {
            while let Ok((mut stream, _)) = listener.accept().await {
                let b = base_srv.clone();
                let img = png.clone();
                tokio::spawn(async move {
                    let mut buf = vec![0_u8; 4096];
                    let n = stream.read(&mut buf).await.unwrap_or(0);
                    let req = String::from_utf8_lossy(&buf[..n]);
                    let path = req
                        .lines()
                        .next()
                        .and_then(|l| l.split_whitespace().nth(1))
                        .unwrap_or("/");
                    match path {
                        "/ok" => {
                            let body = format!(
                                r#"{{"data":{{"Page":{{"media":[{{"id":77,"title":{{"romaji":"Moon Edge","english":null,"native":null}},"synonyms":[],"coverImage":{{"extraLarge":"{b}/ani.png"}}}}]}}}}}}"#
                            );
                            let resp = format!(
                                "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                                body.len()
                            );
                            let _ = stream.write_all(resp.as_bytes()).await;
                        }
                        "/ani.png" => {
                            let head = format!(
                                "HTTP/1.1 200 OK\r\nContent-Type: image/png\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                                img.len()
                            );
                            let _ = stream.write_all(head.as_bytes()).await;
                            let _ = stream.write_all(&img).await;
                        }
                        _ => {
                            let _ = stream
                                .write_all(b"HTTP/1.1 500 Internal Server Error\r\nContent-Length: 0\r\nConnection: close\r\n\r\n")
                                .await;
                        }
                    }
                });
            }
        });
        (base, srv)
    }

    #[tokio::test]
    async fn execute_cover_job_persists_anilist_result_and_does_not_save_network_errors() {
        let (state, dir) = mk_state().await;
        let (base, srv) = start_mock_cover_server(make_png(480, 680)).await;
        let manga_id = state
            .db
            .upsert_offline_manga(
                "https://example.com/series/moon-edge",
                "generic:example.com",
                "Moon Edge",
                None,
                &[],
                &OfflineMangaDetails {
                    alt_titles: &[],
                    description: None,
                    ratings_json: None,
                    source_cover_url: Some(&format!("{base}/err")),
                },
                "moon_edge_01",
                "none",
                &[],
            )
            .await
            .expect("seed");

        let limiter = AniListRateLimiter::new(30, Duration::from_secs(60));
        let err_tok = execute_cover_job_with(
            &state,
            manga_id,
            &format!("{base}/err"),
            &limiter,
            CoverUrlPolicy::AllowLocalhostForTest,
        )
        .await;
        assert!(err_tok.is_none(), "network failure yields no token");
        let after_err = state
            .db
            .get_manga_by_id(manga_id)
            .await
            .expect("load")
            .expect("exists");
        assert!(
            after_err.cover_source.is_none() && after_err.cover_checked_at.is_none(),
            "network errors must not be persisted"
        );

        let ok_tok = execute_cover_job_with(
            &state,
            manga_id,
            &format!("{base}/ok"),
            &limiter,
            CoverUrlPolicy::AllowLocalhostForTest,
        )
        .await;
        assert!(ok_tok.is_some(), "AniList cover resolves and returns token");
        let after_ok = state
            .db
            .get_manga_by_id(manga_id)
            .await
            .expect("load")
            .expect("exists");
        assert_eq!(after_ok.cover_source.as_deref(), Some("anilist"));
        assert!(after_ok.cover_checked_at.is_some());
        assert!(
            after_ok
                .cover_url
                .as_deref()
                .is_some_and(|u| u.starts_with("offline-manga://moon_edge_01/cover.")),
            "resolved cover persists into offline manga folder"
        );

        srv.abort();
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[tokio::test]
    async fn low_res_existing_cover_upgrades_with_fresh_uri_and_hd_existing_cover_skips_network() {
        let (state, dir) = mk_state().await;
        let (base, srv) = start_mock_cover_server(make_png(480, 680)).await;
        let offline_root = dir.join("offline_manga");

        let low_dir = offline_root.join("moon_low_01");
        std::fs::create_dir_all(&low_dir).expect("create low dir");
        std::fs::write(low_dir.join("cover.png"), make_png(262, 349)).expect("write low cover");
        let low_id = state
            .db
            .upsert_offline_manga(
                "https://example.com/series/moon-low",
                "generic:example.com",
                "Truyện Moon Edge",
                Some("offline-manga://moon_low_01/cover.png"),
                &[],
                &OfflineMangaDetails {
                    alt_titles: &[],
                    description: None,
                    ratings_json: None,
                    source_cover_url: None,
                },
                "moon_low_01",
                "none",
                &[],
            )
            .await
            .expect("seed low");

        let limiter = AniListRateLimiter::new(30, Duration::from_secs(60));
        let upgraded_tok = execute_cover_job_with(
            &state,
            low_id,
            &format!("{base}/ok"),
            &limiter,
            CoverUrlPolicy::AllowLocalhostForTest,
        )
        .await;
        assert!(upgraded_tok.is_some(), "low-res cover upgrades via AniList");
        let after_low = state
            .db
            .get_manga_by_id(low_id)
            .await
            .expect("load")
            .expect("exists");
        assert_eq!(after_low.cover_source.as_deref(), Some("anilist"));
        assert_ne!(
            after_low.cover_url.as_deref(),
            Some("offline-manga://moon_low_01/cover.png"),
            "upgraded cover must use a fresh filename to bust WebView HTTP cache"
        );
        assert!(
            !should_run_cover_engine(&after_low, now_unix_secs()),
            "upgraded anilist cover must not rerun"
        );

        let hd_dir = offline_root.join("moon_hd_01");
        std::fs::create_dir_all(&hd_dir).expect("create hd dir");
        std::fs::write(hd_dir.join("cover.png"), make_png(600, 900)).expect("write hd cover");
        let hd_id = state
            .db
            .upsert_offline_manga(
                "https://example.com/series/moon-hd",
                "generic:example.com",
                "Moon Edge",
                Some("offline-manga://moon_hd_01/cover.png"),
                &[],
                &OfflineMangaDetails {
                    alt_titles: &[],
                    description: None,
                    ratings_json: None,
                    source_cover_url: None,
                },
                "moon_hd_01",
                "none",
                &[],
            )
            .await
            .expect("seed hd");

        let hd_tok = execute_cover_job_with(
            &state,
            hd_id,
            &format!("{base}/err"),
            &limiter,
            CoverUrlPolicy::AllowLocalhostForTest,
        )
        .await;
        assert!(hd_tok.is_none(), "existing >=400px cover keeps original");
        let after_hd = state
            .db
            .get_manga_by_id(hd_id)
            .await
            .expect("load")
            .expect("exists");
        assert_eq!(after_hd.cover_source.as_deref(), Some("existing_hd"));
        assert!(
            !should_run_cover_engine(&after_hd, now_unix_secs()),
            "verified HD cover must not recheck"
        );

        srv.abort();
        let _ = std::fs::remove_dir_all(&dir);
    }
}
