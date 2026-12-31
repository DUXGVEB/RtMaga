use mangacore::url_manga::rating_sources::ExternalRating;
use mangacore::{ChapterAccessState, SiteFilterSchema, UrlKind};
use serde::Serialize;

use crate::error::AppError;
use crate::image_proxy::encode_cover_token;
use crate::repo::bookmark::{BookmarkEntryRow, BookmarkSort};
use crate::repo::history::{HistoryEntryRow, HistoryProgressRow, LastReadingDestination};
use crate::repo::manga::{ChapterRow, HideAction, MangaRow};
use crate::repo::notification::NotificationRow;
use crate::settings::ReaderSettings;
use crate::state::AppState;

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct ChapterRefView {
    pub url: String,
    pub name: String,
    pub number: Option<f64>,
    pub idx: i64,
    pub read: bool,
    pub volume: Option<String>,
    pub published_at: Option<String>,
    pub language: Option<String>,
    pub source_id: Option<String>,
    pub access_state: ChapterAccessState,
    pub scanlation_group: Option<String>,
    pub wait_free_at: Option<String>,
    pub download_status: String,
    pub page_count: i64,
    pub download_error: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct ProgressView {
    pub chapter_url: String,
    pub chapter_name: String,
    pub scroll_ratio: f64,
    pub page_index: i64,
    pub read_at: i64,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
#[expect(
    clippy::struct_excessive_bools,
    reason = "JSON view DTO carrying independent UI status flags for Svelte"
)]
pub(crate) struct MangaView {
    pub id: i64,
    pub url: String,
    pub site: String,
    pub title: String,
    pub cover_token: Option<String>,
    pub cover_pending: bool,
    pub has_new: bool,
    pub bookmarked: bool,
    pub hidden: bool,
    pub unread_count: i64,
    pub is_completed: bool,
    pub reader_mode_override: Option<String>,
    pub reader_settings: Option<ReaderSettings>,
    pub detected_webtoon: bool,
    pub detected_layout: Option<String>,
    pub latest_chapter_name: Option<String>,
    pub source_id: Option<String>,
    pub canonical_url: Option<String>,
    pub alt_titles: Vec<String>,
    pub original_title: Option<String>,
    pub authors: Vec<String>,
    pub artists: Vec<String>,
    pub description: Option<String>,
    pub genres: Vec<String>,
    pub tags: Vec<String>,
    pub status: Option<String>,
    pub language: Option<String>,
    pub available_languages: Vec<String>,
    pub age_rating: Option<String>,
    pub scanlation_group: Option<String>,
    pub download_status: String,
    pub metadata_missing: bool,
    pub external_ratings: Vec<ExternalRating>,
    pub chapters: Vec<ChapterRefView>,
    pub progress: Option<ProgressView>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct StorageOverviewView {
    pub total_bytes: u64,
    pub manga_count: u64,
    pub source_count: u64,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct StorageMangaItemView {
    pub manga_id: i64,
    pub title: String,
    pub site: String,
    pub cover_token: Option<String>,
    pub bytes: u64,
    pub bookmarked: bool,
    pub in_history: bool,
    pub hidden: bool,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct StorageSourceItemView {
    pub id: i64,
    pub display_name: String,
    pub base_url: String,
    pub icon_token: Option<String>,
    pub manga_count: u64,
    pub is_supplemental: bool,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct HiddenMangaView {
    pub id: i64,
    pub url: String,
    pub site: String,
    pub title: String,
    pub cover_token: Option<String>,
    pub latest_chapter_name: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct CatalogEntryView {
    pub url: String,
    pub title: String,
    pub alt_titles: Vec<String>,
    pub cover_token: Option<String>,
    pub latest_chapter: Option<String>,
    pub status: Option<String>,
    pub genres: Vec<String>,
    pub source_id: Option<String>,
    pub chapter_count: Option<u32>,
    pub updated_at: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct NavLinkView {
    pub label: String,
    pub url: String,
    pub kind: UrlKind,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct PaginationView {
    pub current_page: u32,
    pub total_pages: Option<u32>,
    pub prev_url: Option<String>,
    pub next_url: Option<String>,
    pub page_url_template: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct CatalogPageView {
    pub url: String,
    pub site: String,
    pub site_name: String,
    pub title: String,
    pub url_kind: UrlKind,
    pub query: Option<String>,
    pub entries: Vec<CatalogEntryView>,
    pub categories: Vec<NavLinkView>,
    pub pagination: PaginationView,
    pub filter_schema: SiteFilterSchema,
    pub source_id: Option<i64>,
    pub search_url_template: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
#[expect(
    clippy::struct_excessive_bools,
    reason = "JSON view DTO carrying independent UI status flags for Svelte"
)]
pub(crate) struct HistoryItemView {
    pub manga_id: i64,
    pub manga_url: String,
    pub site: String,
    pub title: String,
    pub cover_token: Option<String>,
    pub cover_pending: bool,
    pub chapter_url: String,
    pub chapter_name: String,
    pub scroll_ratio: f64,
    pub page_index: i64,
    pub read_at: i64,
    pub added_at: i64,
    pub latest_chapter_url: Option<String>,
    pub latest_chapter_name: Option<String>,
    pub has_new: bool,
    pub bookmarked: bool,
    pub total_chapters: i64,
    pub unread_count: i64,
    pub is_completed: bool,
    pub current_chapter_idx: Option<i64>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
#[expect(
    clippy::struct_excessive_bools,
    reason = "JSON view DTO carrying independent UI status flags for Svelte"
)]
pub(crate) struct BookmarkItemView {
    pub manga_id: i64,
    pub manga_url: String,
    pub site: String,
    pub title: String,
    pub cover_token: Option<String>,
    pub cover_pending: bool,
    pub bookmarked_at: i64,
    pub latest_chapter_url: Option<String>,
    pub latest_chapter_name: Option<String>,
    pub has_new: bool,
    pub total_chapters: i64,
    pub unread_count: i64,
    pub is_completed: bool,
    pub chapter_url: Option<String>,
    pub chapter_name: Option<String>,
    pub scroll_ratio: Option<f64>,
    pub page_index: Option<i64>,
    pub read_at: Option<i64>,
    pub current_chapter_idx: Option<i64>,
    pub reader_mode_override: Option<String>,
    pub detected_webtoon: bool,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct NotificationItemView {
    pub id: i64,
    pub manga_id: i64,
    pub manga_title: String,
    pub cover_token: Option<String>,
    pub chapter_range: String,
    pub latest_chapter_url: String,
    pub chapter_count: i64,
    pub read: bool,
    pub created_at: i64,
    pub kind: String,
    pub chapter_key: Option<String>,
    pub chapter_name: Option<String>,
    pub status: String,
    pub error_code: Option<String>,
    pub can_open_webview: bool,
    pub priority: i64,
    pub detail_json: Option<String>,
}

pub(crate) async fn find_library_manga_by_url(
    state: &AppState,
    raw_url: &str,
) -> Result<Option<MangaView>, AppError> {
    crate::services::url_manga::find_manga_by_url(state, raw_url).await
}

pub(crate) async fn get_manga(state: &AppState, manga_id: i64) -> Result<MangaView, AppError> {
    let _row = state
        .db
        .get_manga_by_id(manga_id)
        .await?
        .ok_or_else(|| AppError::NotFound {
            message: format!("manga {manga_id} not found"),
        })?;
    build_manga_view(state, manga_id).await
}

pub(crate) async fn save_progress(
    state: &AppState,
    manga_id: i64,
    chapter_url: &str,
    chapter_name: &str,
    scroll_ratio: f64,
    page_index: i64,
) -> Result<(), AppError> {
    state
        .db
        .save_history(
            manga_id,
            chapter_url,
            chapter_name,
            scroll_ratio,
            page_index,
        )
        .await
}

pub(crate) async fn get_last_reading_destination(
    state: &AppState,
) -> Result<Option<LastReadingDestination>, AppError> {
    state.db.get_last_reading_destination().await
}

pub(crate) async fn toggle_bookmark(state: &AppState, manga_id: i64) -> Result<bool, AppError> {
    state.db.toggle_bookmark(manga_id).await
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum CoverPendingState {
    Pending,
    Idle,
}

impl CoverPendingState {
    const fn is_pending(self) -> bool {
        matches!(self, Self::Pending)
    }
}

pub(crate) async fn list_bookmarks(
    state: &AppState,
    sort: BookmarkSort,
) -> Result<Vec<BookmarkItemView>, AppError> {
    let rows = state.db.list_bookmarks(sort).await?;
    Ok(rows
        .into_iter()
        .map(|row| {
            let pending = if state.cover_engine.is_pending(row.manga_id) {
                CoverPendingState::Pending
            } else {
                CoverPendingState::Idle
            };
            map_bookmark_row(row, &state.proxy_key, pending)
        })
        .collect())
}

pub(crate) async fn set_manga_reader_settings(
    state: &AppState,
    manga_id: i64,
    reader_settings: Option<ReaderSettings>,
) -> Result<Option<ReaderSettings>, AppError> {
    let clean = reader_settings.map(ReaderSettings::sanitized);
    let json = match clean.as_ref() {
        Some(rs) => Some(serde_json::to_string(rs).map_err(|e| AppError::Internal {
            message: format!("failed to serialize per-manga reader settings: {e}"),
        })?),
        None => None,
    };
    state
        .db
        .set_manga_reader_settings(manga_id, json.as_deref())
        .await?;
    Ok(clean)
}

pub(crate) async fn mark_manga_detected_webtoon(
    state: &AppState,
    manga_id: i64,
) -> Result<(), AppError> {
    state.db.mark_manga_detected_webtoon(manga_id).await
}

pub(crate) async fn set_manga_hidden(
    state: &AppState,
    manga_id: i64,
    action: HideAction,
) -> Result<bool, AppError> {
    state.db.set_manga_hidden(manga_id, action).await
}

pub(crate) async fn list_hidden_manga(state: &AppState) -> Result<Vec<HiddenMangaView>, AppError> {
    let rows = state.db.list_hidden_manga().await?;
    Ok(rows
        .into_iter()
        .map(|row| {
            let cover_token = row.cover_url.as_deref().map(|c| {
                encode_cover_token(c, &row.url, Some(row.id), Some(&row.site), &state.proxy_key)
            });
            HiddenMangaView {
                id: row.id,
                url: row.url,
                site: row.site,
                title: row.title,
                cover_token,
                latest_chapter_name: row.latest_chapter_name,
            }
        })
        .collect())
}

pub(crate) async fn delete_manga_permanently(
    state: &AppState,
    manga_id: i64,
) -> Result<(), AppError> {
    crate::services::url_manga::delete_manga_data(state, manga_id).await
}

fn measure_offline_cover_bytes(data_dir: &std::path::Path, local_dir: Option<&str>) -> u64 {
    let Some(dir) = local_dir.map(str::trim).filter(|s| !s.is_empty()) else {
        return 0;
    };
    let manga_path = crate::services::url_manga::offline_root(data_dir).join(dir);
    let Ok(entries) = std::fs::read_dir(&manga_path) else {
        return 0;
    };
    let mut total = 0_u64;
    for entry in entries.flatten() {
        if let Ok(meta) = entry.metadata()
            && meta.is_file()
        {
            total = total.saturating_add(meta.len());
        }
    }
    total
}

#[derive(Debug, sqlx::FromRow)]
struct StorageMangaDbRow {
    id: i64,
    url: String,
    site: String,
    title: String,
    cover_url: Option<String>,
    local_dir: Option<String>,
    hidden: i64,
    bookmarked: i64,
    in_history: i64,
    cover_bytes: i64,
    local_comic_bytes: i64,
}

pub(crate) async fn list_storage_manga(
    state: &AppState,
) -> Result<Vec<StorageMangaItemView>, AppError> {
    let rows: Vec<StorageMangaDbRow> = sqlx::query_as(
        "SELECT
            m.id,
            m.url,
            m.site,
            m.title,
            COALESCE(NULLIF(TRIM(m.cover_url), ''), NULLIF(TRIM(m.source_cover_url), '')) AS cover_url,
            m.local_dir,
            m.hidden,
            CASE WHEN b.manga_id IS NOT NULL THEN 1 ELSE 0 END AS bookmarked,
            CASE WHEN h.manga_id IS NOT NULL THEN 1 ELSE 0 END AS in_history,
            COALESCE((SELECT SUM(ic.size) FROM image_cache ic WHERE ic.manga_id = m.id), 0) AS cover_bytes,
            COALESCE((SELECT SUM(lc.file_size) FROM local_comic_chapter lc WHERE lc.manga_id = m.id), 0) AS local_comic_bytes
         FROM manga m
         LEFT JOIN bookmark b ON b.manga_id = m.id
         LEFT JOIN history h ON h.manga_id = m.id
         ORDER BY m.updated_at DESC, m.id DESC",
    )
    .fetch_all(state.db.pool())
    .await?;

    let data_dir = state.data_dir.clone();
    let local_dirs: Vec<(i64, Option<String>)> =
        rows.iter().map(|r| (r.id, r.local_dir.clone())).collect();
    let offline_cover_sizes = tokio::task::spawn_blocking(move || {
        let mut map = std::collections::HashMap::with_capacity(local_dirs.len());
        for (id, dir) in local_dirs {
            let bytes = measure_offline_cover_bytes(&data_dir, dir.as_deref());
            if bytes > 0 {
                map.insert(id, bytes);
            }
        }
        map
    })
    .await
    .unwrap_or_default();

    let mut out: Vec<StorageMangaItemView> = rows
        .into_iter()
        .map(|row| {
            let cover_token = row.cover_url.as_deref().map(|c| {
                encode_cover_token(c, &row.url, Some(row.id), Some(&row.site), &state.proxy_key)
            });
            let cover_b = u64::try_from(row.cover_bytes.max(0)).unwrap_or(0);
            let comic_b = u64::try_from(row.local_comic_bytes.max(0)).unwrap_or(0);
            let offline_cov_b = offline_cover_sizes.get(&row.id).copied().unwrap_or(0);
            StorageMangaItemView {
                manga_id: row.id,
                title: row.title,
                site: row.site,
                cover_token,
                bytes: cover_b
                    .saturating_add(comic_b)
                    .saturating_add(offline_cov_b),
                bookmarked: row.bookmarked != 0,
                in_history: row.in_history != 0,
                hidden: row.hidden != 0,
            }
        })
        .collect();
    out.sort_by_key(|item| std::cmp::Reverse(item.bytes));
    Ok(out)
}

pub(crate) async fn list_storage_sources(
    state: &AppState,
) -> Result<Vec<StorageSourceItemView>, AppError> {
    let sources = state
        .db
        .list_saved_sources(crate::repo::sources::VisibilityFilter::All)
        .await?;
    let manga_sites: Vec<(String, String)> = sqlx::query_as("SELECT site, url FROM manga")
        .fetch_all(state.db.pool())
        .await?;
    let mut count_by_host: std::collections::HashMap<String, u64> =
        std::collections::HashMap::new();
    for (site, url) in manga_sites {
        let host = url::Url::parse(url.trim())
            .ok()
            .and_then(|u| u.host_str().map(mangacore::normalize_host_key))
            .filter(|h| !h.is_empty())
            .unwrap_or_else(|| {
                let s = site.trim();
                let stripped = s
                    .strip_prefix("generic:")
                    .or_else(|| s.strip_prefix("host:"))
                    .unwrap_or(s);
                mangacore::normalize_host_key(stripped)
            });
        if !host.is_empty() {
            *count_by_host.entry(host).or_insert(0) += 1;
        }
    }

    Ok(sources
        .into_iter()
        .map(|src| {
            let host = url::Url::parse(&src.base_url)
                .ok()
                .and_then(|u| u.host_str().map(mangacore::normalize_host_key))
                .unwrap_or_default();
            let manga_count = count_by_host.get(&host).copied().unwrap_or(0);
            let icon_token = src.icon_url.as_deref().map(|icon| {
                let site_ref = (!host.is_empty()).then_some(host.as_str());
                encode_cover_token(icon, &src.base_url, None, site_ref, &state.proxy_key)
            });
            StorageSourceItemView {
                id: src.id,
                display_name: src.display_name,
                base_url: src.base_url,
                icon_token,
                manga_count,
                is_supplemental: src.is_supplemental != 0,
            }
        })
        .collect())
}

pub(crate) async fn storage_overview(state: &AppState) -> Result<StorageOverviewView, AppError> {
    let manga_items = list_storage_manga(state).await?;
    let source_count: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM saved_source")
        .fetch_one(state.db.pool())
        .await?;
    let source_icon_bytes: i64 =
        sqlx::query_scalar("SELECT COALESCE(SUM(size), 0) FROM image_cache WHERE manga_id IS NULL")
            .fetch_one(state.db.pool())
            .await?;
    let manga_bytes: u64 = manga_items
        .iter()
        .fold(0_u64, |acc, item| acc.saturating_add(item.bytes));
    let total_bytes =
        manga_bytes.saturating_add(u64::try_from(source_icon_bytes.max(0)).unwrap_or(0));
    Ok(StorageOverviewView {
        total_bytes,
        manga_count: u64::try_from(manga_items.len()).unwrap_or(0),
        source_count: u64::try_from(source_count.max(0)).unwrap_or(0),
    })
}

pub(crate) async fn clear_all_library_manga(
    app: &tauri::AppHandle,
    state: &std::sync::Arc<AppState>,
) -> Result<StorageOverviewView, AppError> {
    let ids: Vec<(i64,)> = sqlx::query_as("SELECT id FROM manga")
        .fetch_all(state.db.pool())
        .await?;
    for (id,) in ids {
        crate::services::extraction_jobs::cancel_prefetch_jobs_for_manga(app, state, id).await;
        let _ = crate::services::url_manga::delete_manga_data(state, id).await;
    }
    let _ = state.images.clear_all_chapter_pages().await;
    crate::services::url_manga::purge_all_transient_offline_chapters(state).await;
    let _ = sqlx::query("DELETE FROM notification")
        .execute(state.db.pool())
        .await;
    let _ = sqlx::query("DELETE FROM extraction_job")
        .execute(state.db.pool())
        .await;
    state.db.checkpoint_wal_truncate().await;
    storage_overview(state).await
}

pub(crate) async fn clear_all_saved_sources(
    state: &AppState,
) -> Result<StorageOverviewView, AppError> {
    let rows = state
        .db
        .list_saved_sources(crate::repo::sources::VisibilityFilter::All)
        .await?;
    state.catalogs.invalidate_all();
    crate::services::sources::bump_catalog_prefetch_gen();
    sqlx::query("DELETE FROM saved_source")
        .execute(state.db.pool())
        .await?;
    for row in rows {
        if let Some(ref icon_url) = row.icon_url {
            let _ = state.images.remove_cover_if_unreferenced(icon_url).await;
        }
    }
    state.db.checkpoint_wal_truncate().await;
    storage_overview(state).await
}

pub(crate) async fn list_notifications(
    state: &AppState,
) -> Result<Vec<NotificationItemView>, AppError> {
    let rows = state.db.list_notifications().await?;
    Ok(rows
        .into_iter()
        .map(|row| map_notification_row(row, &state.proxy_key))
        .collect())
}

pub(crate) async fn mark_notification_read(state: &AppState, id: i64) -> Result<(), AppError> {
    state.db.mark_notification_read(id).await
}

pub(crate) async fn mark_all_notifications_read(state: &AppState) -> Result<(), AppError> {
    state.db.mark_all_notifications_read().await
}

pub(crate) async fn delete_notification(state: &AppState, id: i64) -> Result<(), AppError> {
    state.db.delete_notification(id).await
}

pub(crate) async fn clear_notifications(state: &AppState) -> Result<(), AppError> {
    state.db.clear_notifications().await
}

pub(crate) async fn mark_read(
    state: &AppState,
    manga_id: i64,
    chapter_url: &str,
) -> Result<(), AppError> {
    state.db.mark_chapter_read(manga_id, chapter_url).await
}

pub(crate) async fn list_history(state: &AppState) -> Result<Vec<HistoryItemView>, AppError> {
    let rows = state.db.list_history().await?;
    Ok(rows
        .into_iter()
        .map(|row| {
            let pending = if state.cover_engine.is_pending(row.manga_id) {
                CoverPendingState::Pending
            } else {
                CoverPendingState::Idle
            };
            map_history_row(row, &state.proxy_key, pending)
        })
        .collect())
}

pub(crate) async fn remove_history(state: &AppState, manga_id: i64) -> Result<(), AppError> {
    state.db.remove_history(manga_id).await
}

pub(crate) async fn clear_history(state: &AppState) -> Result<(), AppError> {
    state.db.clear_history().await
}

async fn build_manga_view(state: &AppState, manga_id: i64) -> Result<MangaView, AppError> {
    let (row_opt, chapters, progress, bookmarked, (unread_count, is_completed), metadata_missing) =
        tokio::try_join!(
            state.db.get_manga_by_id(manga_id),
            state.db.list_chapters(manga_id),
            state.db.get_history_for_manga(manga_id),
            state.db.is_bookmarked(manga_id),
            state.db.get_manga_read_summary(manga_id),
            crate::services::url_manga::is_manga_metadata_missing(state, manga_id),
        )?;
    let row = row_opt.ok_or_else(|| AppError::NotFound {
        message: format!("manga {manga_id} not found"),
    })?;

    let cover_pending = state.cover_engine.is_pending(manga_id);
    Ok(map_manga_view(
        row,
        chapters,
        progress,
        MangaViewFlags {
            bookmarked,
            unread_count,
            is_completed,
            metadata_missing,
            cover_pending,
        },
        &state.proxy_key,
    ))
}

#[derive(Clone, Copy)]
#[expect(
    clippy::struct_excessive_bools,
    reason = "internal helper bundling boolean view flags from DB and cover engine"
)]
struct MangaViewFlags {
    bookmarked: bool,
    unread_count: i64,
    is_completed: bool,
    metadata_missing: bool,
    cover_pending: bool,
}

fn parse_json_vec(raw: Option<String>) -> Vec<String> {
    raw.and_then(|s| serde_json::from_str::<Vec<String>>(&s).ok())
        .unwrap_or_default()
}

fn map_manga_view(
    row: MangaRow,
    chapters: Vec<ChapterRow>,
    progress: Option<HistoryProgressRow>,
    flags: MangaViewFlags,
    proxy_key: &[u8; 32],
) -> MangaView {
    let MangaViewFlags {
        bookmarked,
        unread_count,
        is_completed,
        metadata_missing,
        cover_pending,
    } = flags;
    let cover_token = row
        .cover_url
        .as_deref()
        .map(|c| encode_cover_token(c, &row.url, Some(row.id), Some(&row.site), proxy_key));

    let reader_settings = row
        .reader_settings_json
        .as_deref()
        .and_then(|raw| serde_json::from_str::<ReaderSettings>(raw).ok())
        .map(ReaderSettings::sanitized);

    let detected_layout = row
        .detected_layout
        .filter(|s| matches!(s.as_str(), "manga" | "webtoon"))
        .or_else(|| (row.detected_webtoon != 0).then(|| "webtoon".to_owned()));
    let detected_webtoon =
        detected_layout.as_deref() == Some("webtoon") || row.detected_webtoon != 0;

    MangaView {
        id: row.id,
        url: row.url,
        site: row.site,
        title: row.title,
        cover_token,
        cover_pending,
        has_new: row.has_new != 0,
        bookmarked,
        hidden: row.hidden != 0,
        unread_count,
        is_completed,
        reader_mode_override: row
            .reader_mode_override
            .filter(|m| matches!(m.as_str(), "vertical_strip" | "vertical_grouped")),
        reader_settings,
        detected_webtoon,
        detected_layout,
        latest_chapter_name: row.latest_chapter_name,
        source_id: row.source_id,
        canonical_url: row.canonical_url,
        alt_titles: parse_json_vec(row.alt_titles_json),
        original_title: row.original_title,
        authors: parse_json_vec(row.authors_json),
        artists: parse_json_vec(row.artists_json),
        description: row.description,
        genres: mangacore::sanitize_tag_list(&parse_json_vec(row.genres_json)),
        tags: mangacore::sanitize_tag_list(&parse_json_vec(row.tags_json)),
        status: row.status,
        language: row.language,
        available_languages: parse_json_vec(row.available_languages_json),
        age_rating: row.age_rating,
        scanlation_group: row.scanlation_group,
        download_status: row.download_status,
        metadata_missing,
        external_ratings: row
            .external_ratings_json
            .as_deref()
            .and_then(|j| serde_json::from_str(j).ok())
            .unwrap_or_default(),
        chapters: chapters
            .into_iter()
            .map(|c| ChapterRefView {
                url: c.url,
                name: c.name,
                number: c.number,
                idx: c.idx,
                read: c.read != 0,
                volume: c.volume,
                published_at: c.published_at,
                language: c.language,
                source_id: c.source_id,
                access_state: ChapterAccessState::from_storage_str(&c.access_state),
                scanlation_group: c.scanlation_group,
                wait_free_at: c.wait_free_at,
                download_status: c.download_status,
                page_count: c.page_count,
                download_error: c.download_error,
            })
            .collect(),
        progress: progress.map(|p| ProgressView {
            chapter_url: p.chapter_url,
            chapter_name: p.chapter_name,
            scroll_ratio: p.scroll_ratio,
            page_index: p.page_index,
            read_at: p.read_at,
        }),
    }
}

fn map_history_row(
    row: HistoryEntryRow,
    proxy_key: &[u8; 32],
    cover_pending: CoverPendingState,
) -> HistoryItemView {
    let cover_token = row.cover_url.as_deref().map(|c| {
        encode_cover_token(
            c,
            &row.manga_url,
            Some(row.manga_id),
            Some(&row.site),
            proxy_key,
        )
    });

    HistoryItemView {
        manga_id: row.manga_id,
        manga_url: row.manga_url,
        site: row.site,
        title: row.title,
        cover_token,
        cover_pending: cover_pending.is_pending(),
        chapter_url: row.chapter_url,
        chapter_name: row.chapter_name,
        scroll_ratio: row.scroll_ratio,
        page_index: row.page_index,
        read_at: row.read_at,
        added_at: row.added_at,
        latest_chapter_url: row.latest_chapter_url,
        latest_chapter_name: row.latest_chapter_name,
        has_new: row.has_new != 0,
        bookmarked: row.bookmarked != 0,
        total_chapters: row.total_chapters,
        unread_count: row.unread_count,
        is_completed: row.is_completed != 0,
        current_chapter_idx: row.current_chapter_idx,
    }
}

fn map_bookmark_row(
    row: BookmarkEntryRow,
    proxy_key: &[u8; 32],
    cover_pending: CoverPendingState,
) -> BookmarkItemView {
    let cover_token = row.cover_url.as_deref().map(|c| {
        encode_cover_token(
            c,
            &row.manga_url,
            Some(row.manga_id),
            Some(&row.site),
            proxy_key,
        )
    });

    BookmarkItemView {
        manga_id: row.manga_id,
        manga_url: row.manga_url,
        site: row.site,
        title: row.title,
        cover_token,
        cover_pending: cover_pending.is_pending(),
        bookmarked_at: row.bookmarked_at,
        latest_chapter_url: row.latest_chapter_url,
        latest_chapter_name: row.latest_chapter_name,
        has_new: row.has_new != 0,
        total_chapters: row.total_chapters,
        unread_count: row.unread_count,
        is_completed: row.is_completed != 0,
        chapter_url: row.chapter_url,
        chapter_name: row.chapter_name,
        scroll_ratio: row.scroll_ratio,
        page_index: row.page_index,
        read_at: row.read_at,
        current_chapter_idx: row.current_chapter_idx,
        reader_mode_override: row
            .reader_mode_override
            .filter(|m| matches!(m.as_str(), "vertical_strip" | "vertical_grouped")),
        detected_webtoon: row.detected_webtoon != 0,
    }
}

fn map_notification_row(row: NotificationRow, proxy_key: &[u8; 32]) -> NotificationItemView {
    let cover_token = row
        .cover_url
        .as_deref()
        .map(|c| encode_cover_token(c, &row.manga_url, Some(row.manga_id), None, proxy_key));

    NotificationItemView {
        id: row.id,
        manga_id: row.manga_id,
        manga_title: row.manga_title,
        cover_token,
        chapter_range: row.chapter_range,
        latest_chapter_url: row.latest_chapter_url,
        chapter_count: row.chapter_count,
        read: row.read != 0,
        created_at: row.created_at,
        kind: row.kind,
        chapter_key: row.chapter_key,
        chapter_name: row.chapter_name,
        status: row.status,
        error_code: row.error_code,
        can_open_webview: row.can_open_webview != 0,
        priority: row.priority,
        detail_json: row.detail_json,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::cache::ImageCache;
    use crate::repo::Database;
    use crate::repo::manga::OfflineMangaDetails;
    use crate::repo::site_profiles::SqliteProfileStore;
    use crate::repo::sources::{SourcePlacement, UpsertSavedSource};
    use crate::settings::Settings;

    async fn mk_test_state() -> (std::sync::Arc<AppState>, std::path::PathBuf) {
        let dir =
            std::env::temp_dir().join(format!("rtmaga_library_storage_{}", rand::random::<u64>()));
        std::fs::create_dir_all(&dir).expect("create test dir");
        let db = Database::open_in_memory().await.expect("open in-memory db");
        let profiles = SqliteProfileStore::new(db.clone());
        let registry = mangacore::Registry::new().expect("create registry");
        let images = ImageCache::new(dir.join("cache"), db.clone())
            .await
            .expect("create image cache");
        let state = AppState::new(
            dir.clone(),
            db,
            profiles,
            registry,
            images,
            Settings::default(),
            [9_u8; 32],
        );
        (state, dir)
    }

    #[tokio::test]
    async fn clear_all_saved_sources_removes_sources_but_keeps_manga_and_metadata() {
        let (state, dir) = mk_test_state().await;
        let _ = state
            .db
            .upsert_discovered_source(&UpsertSavedSource {
                source_key: "host:demo.example.org",
                display_name: "Demo Source",
                base_url: "https://demo.example.org",
                source_kind: "unknown",
                parser_ref: None,
                search_template: None,
                icon_url: None,
                detected_adult: false,
                placement: SourcePlacement::Auto,
                prefer_new_name: true,
                filter_schema: None,
            })
            .await
            .expect("seed source");

        let ratings = r#"[{"source":"MAL","score":8.5}]"#;
        let manga_id = state
            .db
            .upsert_offline_manga(
                "https://demo.example.org/series/one",
                "generic:demo.example.org",
                "Demo One",
                Some("https://cdn.example.org/one.webp"),
                &["Drama".to_owned()],
                &OfflineMangaDetails {
                    alt_titles: &[],
                    description: Some("Kept when source cleaned"),
                    ratings_json: Some(ratings),
                    source_cover_url: Some("https://cdn.example.org/one.webp"),
                },
                "demo_one",
                "none",
                &[],
            )
            .await
            .expect("seed manga");
        let _ = state.db.toggle_bookmark(manga_id).await.expect("bookmark");
        state
            .db
            .save_history(
                manga_id,
                "https://demo.example.org/series/one/ch-1",
                "Ch 1",
                0.5,
                5,
            )
            .await
            .expect("history");

        let before = storage_overview(&state).await.expect("overview before");
        assert_eq!(before.manga_count, 1);
        assert_eq!(before.source_count, 1);
        let manga_list = list_storage_manga(&state).await.expect("list manga");
        assert_eq!(manga_list.len(), 1);
        assert!(manga_list[0].bookmarked);
        assert!(manga_list[0].in_history);
        let source_list = list_storage_sources(&state).await.expect("list sources");
        assert_eq!(source_list.len(), 1);
        assert_eq!(source_list[0].manga_count, 1);

        let after = clear_all_saved_sources(&state)
            .await
            .expect("clear all saved sources");
        assert_eq!(after.source_count, 0, "all saved sources removed");
        assert_eq!(
            after.manga_count, 1,
            "manga preserved after clearing sources"
        );

        let remaining_sources = list_storage_sources(&state).await.expect("sources after");
        assert_eq!(remaining_sources.len(), 0);
        let kept = state
            .db
            .get_manga_by_id(manga_id)
            .await
            .expect("query kept manga")
            .expect("manga must remain in db");
        assert_eq!(kept.external_ratings_json.as_deref(), Some(ratings));
        assert!(state.db.is_bookmarked(manga_id).await.expect("bm kept"));
        assert!(
            state
                .db
                .get_history_for_manga(manga_id)
                .await
                .expect("hist kept")
                .is_some()
        );
        let _ = std::fs::remove_dir_all(&dir);
    }
}
