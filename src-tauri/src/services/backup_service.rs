use std::borrow::Cow;
use std::collections::{HashMap, HashSet};
use std::fs::File;
use std::io::{BufReader, BufWriter, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, LazyLock};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};
use sqlx::{Connection, FromRow};
use tauri::ipc::Channel;
use tauri::{AppHandle, Emitter, Manager};
use url::Url;

use crate::cache::image::CoverHydrationTarget;
use crate::error::AppError;
use crate::repo::{Database, now_unix_secs};
use crate::services::app_release::CURRENT_APP_VERSION;
use crate::services::rtmaga_codec::RTMAGA_MIME_TYPE;
use crate::services::rtmaga_codec::{
    BLOCK_MANGA, BLOCK_PREFS, BLOCK_TRACKERS, BackupBlockSelection, BackupHistoryPointer,
    BackupMangaEntry, BackupMeta, BackupPrefs, BackupTrackerEntry, CodecError, DecodedRtmagaBackup,
    DeltaChapter, DictInterner, RtmagaPayload, STREAM_CHUNK_BYTES, decode_backup_from_reader,
    format_backup_filename, write_encoded_to,
};
#[cfg(test)]
use crate::services::rtmaga_codec::{RTMAGA_HEADER_LEN, decode_backup, encode_backup};
use crate::settings::Settings;
use crate::state::AppState;

const MAX_RTMAGA_FILE_BYTES: u64 = 24 + (32 * 1024 * 1024);

static IMPORT_BG_GEN: LazyLock<Arc<AtomicU64>> = LazyLock::new(|| Arc::new(AtomicU64::new(0)));

#[derive(Debug)]
pub(crate) struct TempFileGuard {
    path: PathBuf,
    armed: bool,
}

impl TempFileGuard {
    pub(crate) fn new(path: PathBuf) -> Self {
        Self { path, armed: true }
    }

    pub(crate) fn path(&self) -> &Path {
        &self.path
    }

    pub(crate) fn disarm(&mut self) {
        self.armed = false;
    }
}

impl Drop for TempFileGuard {
    fn drop(&mut self) {
        if self.armed {
            let _ = std::fs::remove_file(&self.path);
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
#[non_exhaustive]
pub(crate) enum BackupImportMode {
    #[default]
    SmartMerge,
    Overwrite,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum BackupFileOrigin {
    UserFile,
    TempStaging,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct BackupProgressEvent {
    pub stage: String,
    pub percent: u8,
    pub current: usize,
    pub total: usize,
    pub detail: String,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct BackupExportResult {
    pub saved: bool,
    pub cancelled: bool,
    pub file_name: String,
    pub display_path: Option<String>,
    pub file_size_bytes: u64,
    pub compressed_bytes: usize,
    pub uncompressed_bytes: usize,
    pub manga_count: usize,
    pub tracker_count: usize,
    pub included_prefs: bool,
    pub timestamp_ms: i64,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
#[expect(
    clippy::struct_excessive_bools,
    reason = "JSON preview DTO carrying independent block presence flags for Svelte UI"
)]
pub(crate) struct BackupPreviewView {
    pub file_path: String,
    pub file_name: String,
    pub file_size_bytes: u64,
    pub compressed_bytes: usize,
    pub uncompressed_bytes: usize,
    pub format_version: u16,
    pub timestamp_ms: i64,
    pub app_version: String,
    pub device_name: String,
    pub checksum_hex: String,
    pub manga_count: usize,
    pub interacted_chapter_count: usize,
    pub tracker_count: usize,
    pub source_count: usize,
    pub category_count: usize,
    pub has_manga: bool,
    pub has_trackers: bool,
    pub has_prefs: bool,
    pub is_temp_file: bool,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct BackupImportReport {
    pub mode: BackupImportMode,
    pub added_manga: usize,
    pub merged_manga: usize,
    pub merged_chapters: usize,
    pub restored_bookmarks: usize,
    pub restored_trackers: usize,
    pub restored_prefs: bool,
}

#[derive(Debug, FromRow)]
struct DbMangaExportRow {
    id: i64,
    url: String,
    site: String,
    title: String,
    cover_url: Option<String>,
    source_cover_url: Option<String>,
    latest_chapter_url: Option<String>,
    latest_chapter_name: Option<String>,
    reader_mode_override: Option<String>,
    reader_settings_json: Option<String>,
    detected_webtoon: i64,
    detected_layout: Option<String>,
    hidden: i64,
    source_id: Option<String>,
    canonical_url: Option<String>,
    authors_json: Option<String>,
    artists_json: Option<String>,
    alt_titles_json: Option<String>,
    original_title: Option<String>,
    available_languages_json: Option<String>,
    age_rating: Option<String>,
    scanlation_group: Option<String>,
    external_ratings_json: Option<String>,
    description: Option<String>,
    genres_json: Option<String>,
    tags_json: Option<String>,
    status: Option<String>,
    language: Option<String>,
    created_at: Option<i64>,
    bookmarked: i64,
    bookmarked_at: Option<i64>,
}

#[derive(Debug, FromRow)]
struct DbHistoryExportRow {
    manga_id: i64,
    chapter_url: String,
    chapter_name: String,
    scroll_ratio: f64,
    page_index: i64,
    read_at: i64,
}

#[derive(Debug, FromRow)]
struct DbReadChapterExportRow {
    manga_id: i64,
    url: String,
}

#[derive(Debug, FromRow)]
struct DbExistingMangaKeyRow {
    id: i64,
    site: String,
    url: String,
    canonical_url: Option<String>,
    source_id: Option<String>,
}

#[derive(Debug, FromRow)]
struct DbLocalHistoryRow {
    chapter_url: String,
    scroll_ratio: f64,
    page_index: i64,
    read_at: i64,
}

impl From<CodecError> for AppError {
    fn from(err: CodecError) -> Self {
        match err {
            CodecError::UnsupportedVersion { .. } | CodecError::UnsupportedFlags { .. } => {
                Self::UnsupportedFormat {
                    message: err.to_string(),
                }
            }
            CodecError::EncryptedUnsupported => Self::EncryptedArchive {
                message: err.to_string(),
            },
            CodecError::EncodeFailed(message) => Self::Internal { message },
            _ => Self::CorruptedData {
                message: err.to_string(),
            },
        }
    }
}

fn now_unix_ms() -> i64 {
    let millis = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_millis();
    i64::try_from(millis).unwrap_or(i64::MAX)
}

fn secs_to_ms(secs: i64) -> i64 {
    secs.saturating_mul(1000)
}

fn ms_to_secs(ms: i64) -> i64 {
    if ms <= 0 { 0 } else { ms / 1000 }
}

fn emit_progress(
    channel: Option<&Channel<BackupProgressEvent>>,
    stage: &str,
    percent: u8,
    current: usize,
    total: usize,
    detail: impl Into<String>,
) {
    if let Some(ch) = channel {
        let _ = ch.send(BackupProgressEvent {
            stage: stage.to_owned(),
            percent: percent.min(100),
            current,
            total,
            detail: detail.into(),
        });
    }
}

fn parse_json_str_vec(raw: Option<String>) -> Vec<String> {
    raw.and_then(|s| serde_json::from_str::<Vec<String>>(&s).ok())
        .unwrap_or_default()
}

fn json_vec_opt(items: &[String]) -> Option<String> {
    let mut seen = HashSet::with_capacity(items.len());
    let mut compact: Vec<&str> = Vec::with_capacity(items.len());
    for item in items {
        let trimmed = item.trim();
        if trimmed.is_empty() {
            continue;
        }
        if seen.insert(trimmed.to_ascii_lowercase()) {
            compact.push(trimmed);
        }
    }
    if compact.is_empty() {
        None
    } else {
        serde_json::to_string(&compact).ok()
    }
}

fn norm_site_key(raw: &str) -> String {
    let lowered = raw.trim().to_ascii_lowercase();
    let stripped = lowered
        .strip_prefix("generic:")
        .or_else(|| lowered.strip_prefix("host:"))
        .unwrap_or(&lowered);
    stripped.trim_start_matches("www.").to_owned()
}

fn norm_url_key(raw: &str) -> &str {
    raw.trim().trim_end_matches('/')
}

fn norm_canonical_url_key(raw: &str) -> String {
    let trimmed = raw.trim();
    if let Ok(mut parsed) = Url::parse(trimmed)
        && matches!(parsed.scheme(), "http" | "https")
    {
        parsed.set_fragment(None);
        if let Some(host) = parsed.host_str() {
            let bare = host.trim_start_matches("www.").to_ascii_lowercase();
            let _ = parsed.set_host(Some(&bare));
        }
        let path = parsed.path().trim_end_matches('/').to_owned();
        parsed.set_path(&path);
        return parsed.as_str().trim_end_matches('/').to_owned();
    }
    norm_url_key(trimmed).to_owned()
}

fn is_valid_backup_url(raw: &str) -> bool {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return false;
    }
    let lower = trimmed.to_ascii_lowercase();
    if lower.starts_with("data:") || lower.starts_with("javascript:") || lower.starts_with("file:")
    {
        return false;
    }
    if crate::services::comics::is_local_comic_url(trimmed)
        || crate::services::comics::is_tachibk_url(trimmed)
    {
        return true;
    }
    Url::parse(trimmed).is_ok_and(|u| mangacore::http::validate_public_http_url(&u).is_ok())
}

fn is_public_http_cover_url(raw: &str) -> bool {
    let trimmed = raw.trim();
    !trimmed.is_empty()
        && trimmed.len() <= 2048
        && Url::parse(trimmed).is_ok_and(|u| mangacore::http::validate_public_http_url(&u).is_ok())
}

fn is_valid_cover_url(raw: &str) -> bool {
    let trimmed = raw.trim();
    if trimmed.is_empty() || trimmed.len() > 2048 {
        return false;
    }
    if trimmed.to_ascii_lowercase().starts_with("data:") {
        return false;
    }
    is_valid_backup_url(trimmed)
}

fn canonical_backup_source_key(base_url: &str) -> Option<String> {
    let parsed = Url::parse(base_url.trim()).ok()?;
    let host = parsed.host_str()?;
    let bare = mangacore::normalize_host_key(host);
    (!bare.is_empty()).then(|| format!("host:{bare}"))
}

fn sanitize_ratio(raw: f64) -> f64 {
    if raw.is_finite() {
        raw.clamp(0.0, 1.0)
    } else {
        0.0
    }
}

fn derive_fallback_chapter_name(chapter_url: &str) -> String {
    let trimmed = norm_url_key(chapter_url);
    if let Some(num) = mangacore::extract_chapter_number(trimmed) {
        if (num.fract()).abs() < f32::EPSILON {
            return format!("Chapter {}", num.trunc());
        }
        return format!("Chapter {num}");
    }
    trimmed
        .rsplit('/')
        .find(|seg| !seg.trim().is_empty())
        .map_or_else(|| "Chapter".to_owned(), str::to_owned)
}

#[expect(
    clippy::too_many_lines,
    reason = "sequential multi-block SQLite snapshot assembly with string interning and delta chapter compaction"
)]
pub(crate) async fn build_payload_from_db(
    db: &Database,
    device_name: &str,
    selection: BackupBlockSelection,
    progress: Option<&Channel<BackupProgressEvent>>,
) -> Result<RtmagaPayload, AppError> {
    if !selection.any_selected() {
        return Err(AppError::InvalidUrl {
            message: "select at least one backup block to export".to_owned(),
        });
    }

    let exported_at_ms = now_unix_ms();
    emit_progress(progress, "reading_db", 10, 0, 100, "Reading local database");

    let mut interner = DictInterner::new();
    let mut manga_entries = Vec::new();

    if selection.manga {
        let rows: Vec<DbMangaExportRow> = sqlx::query_as(
            "SELECT
                m.id, m.url, m.site, m.title, m.cover_url, m.source_cover_url,
                m.latest_chapter_url, m.latest_chapter_name,
                m.reader_mode_override, m.reader_settings_json,
                m.detected_webtoon, m.detected_layout, m.hidden, m.source_id, m.canonical_url,
                m.authors_json, m.artists_json, m.alt_titles_json, m.original_title,
                m.available_languages_json, m.age_rating, m.scanlation_group,
                m.external_ratings_json, m.description,
                m.genres_json, m.tags_json, m.status, m.language, m.created_at,
                CASE WHEN b.manga_id IS NOT NULL THEN 1 ELSE 0 END AS bookmarked,
                b.created_at AS bookmarked_at
             FROM manga m
             LEFT JOIN bookmark b ON b.manga_id = m.id
             ORDER BY m.id ASC",
        )
        .fetch_all(db.pool())
        .await?;

        let history_rows: Vec<DbHistoryExportRow> = sqlx::query_as(
            "SELECT manga_id, chapter_url, chapter_name, scroll_ratio, page_index, read_at FROM history",
        )
        .fetch_all(db.pool())
        .await?;
        let mut history_by_manga: HashMap<i64, DbHistoryExportRow> =
            HashMap::with_capacity(history_rows.len());
        for h in history_rows {
            history_by_manga.insert(h.manga_id, h);
        }

        let read_rows: Vec<DbReadChapterExportRow> = sqlx::query_as(
            "SELECT manga_id, url FROM chapter WHERE read = 1 ORDER BY manga_id ASC, idx ASC",
        )
        .fetch_all(db.pool())
        .await?;
        let mut read_by_manga: HashMap<i64, Vec<String>> = HashMap::new();
        for ch in read_rows {
            read_by_manga.entry(ch.manga_id).or_default().push(ch.url);
        }

        let total_rows = rows.len();
        manga_entries.reserve(total_rows);

        for (idx, row) in rows.into_iter().enumerate() {
            let source_idx = interner.intern_source(&row.site);
            let genres = parse_json_str_vec(row.genres_json);
            let tags = parse_json_str_vec(row.tags_json);
            let genre_indices: Vec<u32> = genres
                .iter()
                .filter(|g| !g.trim().is_empty())
                .map(|g| interner.intern_category(g))
                .collect();
            let tag_indices: Vec<u32> = tags
                .iter()
                .filter(|t| !t.trim().is_empty())
                .map(|t| interner.intern_category(t))
                .collect();

            let hist_row = history_by_manga.remove(&row.id);
            let read_urls = read_by_manga.remove(&row.id).unwrap_or_default();

            let mut delta_chapters: Vec<DeltaChapter> =
                Vec::with_capacity(read_urls.len() + usize::from(hist_row.is_some()));
            let mut seen_norm_keys: HashSet<String> = HashSet::with_capacity(read_urls.len() + 1);

            for r_url in read_urls {
                let norm = norm_url_key(&r_url).to_owned();
                if !seen_norm_keys.insert(norm.clone()) {
                    continue;
                }
                let (last_page, last_read_at_ms) = match hist_row.as_ref() {
                    Some(h) if norm_url_key(&h.chapter_url) == norm => {
                        (h.page_index.max(0), secs_to_ms(h.read_at))
                    }
                    _ => (0, 0),
                };
                delta_chapters.push(DeltaChapter(r_url, true, last_page, last_read_at_ms));
            }

            let history_ptr = hist_row.map(|h| {
                let norm = norm_url_key(&h.chapter_url).to_owned();
                let read_ms = secs_to_ms(h.read_at);
                let page = h.page_index.max(0);
                if seen_norm_keys.insert(norm) {
                    delta_chapters.push(DeltaChapter(h.chapter_url.clone(), false, page, read_ms));
                }
                BackupHistoryPointer {
                    chapter_key: h.chapter_url,
                    chapter_name: h.chapter_name,
                    scroll_ratio: sanitize_ratio(h.scroll_ratio),
                    last_page_read: page,
                    last_read_at_ms: read_ms,
                }
            });

            let cover_url = row
                .cover_url
                .as_deref()
                .filter(|u| is_public_http_cover_url(u))
                .or_else(|| {
                    row.source_cover_url
                        .as_deref()
                        .filter(|u| is_public_http_cover_url(u))
                })
                .or_else(|| row.cover_url.as_deref().filter(|u| is_valid_cover_url(u)))
                .map(|u| u.trim().to_owned());

            let detected_layout = row
                .detected_layout
                .filter(|s| matches!(s.as_str(), "manga" | "webtoon"))
                .or_else(|| (row.detected_webtoon != 0).then(|| "webtoon".to_owned()));
            let detected_webtoon =
                detected_layout.as_deref() == Some("webtoon") || row.detected_webtoon != 0;

            manga_entries.push(BackupMangaEntry {
                source_idx,
                url: row.url,
                canonical_url: row.canonical_url,
                source_id: row.source_id,
                title: row.title,
                cover_url,
                latest_chapter_url: row.latest_chapter_url,
                latest_chapter_name: row.latest_chapter_name,
                bookmarked: row.bookmarked != 0,
                bookmarked_at_ms: row.bookmarked_at.map(secs_to_ms),
                hidden: row.hidden != 0,
                reader_mode_override: row.reader_mode_override,
                reader_settings_json: row.reader_settings_json,
                detected_webtoon,
                detected_layout,
                genre_indices,
                tag_indices,
                authors: parse_json_str_vec(row.authors_json),
                artists: parse_json_str_vec(row.artists_json),
                alt_titles: parse_json_str_vec(row.alt_titles_json),
                original_title: row.original_title,
                available_languages: parse_json_str_vec(row.available_languages_json),
                age_rating: row.age_rating,
                scanlation_group: row.scanlation_group,
                external_ratings_json: row.external_ratings_json,
                description: row.description,
                status: row.status,
                language: row.language,
                created_at_ms: row.created_at.map(secs_to_ms),
                chapters: delta_chapters,
                history: history_ptr,
            });

            if total_rows > 0 && (idx + 1 == total_rows || (idx + 1) % 100 == 0) {
                let pct = 10_u8.saturating_add(
                    u8::try_from(((idx + 1) * 35) / total_rows.max(1)).unwrap_or(35),
                );
                emit_progress(
                    progress,
                    "reading_db",
                    pct,
                    idx + 1,
                    total_rows,
                    format!("Packed {} / {} titles", idx + 1, total_rows),
                );
            }
        }
    }

    let mut trackers = Vec::new();
    if selection.trackers {
        let saved = db
            .list_saved_sources(crate::repo::sources::VisibilityFilter::All)
            .await?;
        let mut seen_keys: HashSet<String> = HashSet::with_capacity(saved.len());
        let mut seen_bases: HashSet<String> = HashSet::with_capacity(saved.len());
        trackers.reserve(saved.len());
        for s in saved {
            let base_clean = s.base_url.trim().trim_end_matches('/').to_owned();
            if base_clean.is_empty() {
                continue;
            }
            let icon_url = s
                .icon_url
                .filter(|u| is_valid_cover_url(u))
                .map(|u| u.trim().to_owned());
            let canonical_key = canonical_backup_source_key(&base_clean).unwrap_or(s.source_key);
            let norm_base = norm_canonical_url_key(&base_clean);
            if !seen_keys.insert(canonical_key.clone()) || !seen_bases.insert(norm_base) {
                continue;
            }
            trackers.push(BackupTrackerEntry {
                source_key: canonical_key,
                display_name: s.display_name,
                base_url: base_clean,
                source_kind: String::new(),
                parser_ref: None,
                search_template: None,
                icon_url,
                is_enabled: s.is_enabled != 0,
                is_supplemental: s.is_supplemental != 0,
                manual_visibility: s.manual_visibility != 0,
            });
        }
    }

    let prefs = if selection.prefs {
        let safe_settings = db.load_settings().await?.sanitized_for_backup();
        let settings_json =
            serde_json::to_string(&safe_settings).map_err(|e| AppError::Internal {
                message: format!("failed to serialize sanitized settings: {e}"),
            })?;
        Some(BackupPrefs { settings_json })
    } else {
        None
    };

    emit_progress(
        progress,
        "encoding",
        55,
        0,
        100,
        "Compressing binary archive",
    );

    Ok(RtmagaPayload {
        meta: BackupMeta {
            app_version: CURRENT_APP_VERSION.to_owned(),
            device_name: device_name.to_owned(),
            exported_at_ms,
            blocks_mask: selection.to_mask(),
        },
        dict: interner.finish(),
        manga: manga_entries,
        trackers,
        prefs,
    })
}

#[expect(
    clippy::too_many_lines,
    reason = "single atomic BEGIN IMMEDIATE import transaction reconciling manga, delta chapters, bookmarks, trackers, and prefs"
)]
pub(crate) async fn apply_backup_to_db(
    db: &Database,
    decoded: &DecodedRtmagaBackup,
    mode: BackupImportMode,
    progress: Option<&Channel<BackupProgressEvent>>,
) -> Result<BackupImportReport, AppError> {
    let payload = &decoded.payload;
    let mask = payload.meta.blocks_mask;
    let import_manga = (mask & BLOCK_MANGA) != 0 || !payload.manga.is_empty();
    let import_trackers = (mask & BLOCK_TRACKERS) != 0 || !payload.trackers.is_empty();
    let import_prefs = (mask & BLOCK_PREFS) != 0 && payload.prefs.is_some();

    let mut report = BackupImportReport {
        mode,
        ..BackupImportReport::default()
    };
    let now = now_unix_secs();

    emit_progress(
        progress,
        "importing_db",
        45,
        0,
        payload.manga.len(),
        "Starting atomic database transaction",
    );

    let mut conn = db.pool().acquire().await?;
    let mut tx = conn.begin_with(Cow::Borrowed("BEGIN IMMEDIATE")).await?;

    if mode == BackupImportMode::Overwrite {
        if import_manga {
            sqlx::query("DELETE FROM manga").execute(&mut *tx).await?;
            sqlx::query("DELETE FROM image_cache WHERE is_cover = 0 OR manga_id IS NOT NULL")
                .execute(&mut *tx)
                .await?;
            sqlx::query("DELETE FROM extraction_job")
                .execute(&mut *tx)
                .await?;
            sqlx::query("DELETE FROM notification")
                .execute(&mut *tx)
                .await?;
            sqlx::query("DELETE FROM ai_page_translation_cache")
                .execute(&mut *tx)
                .await?;
            sqlx::query("DELETE FROM ai_manga_glossary")
                .execute(&mut *tx)
                .await?;
            sqlx::query("DELETE FROM ai_manga_prefs")
                .execute(&mut *tx)
                .await?;
            sqlx::query("UPDATE reader_session SET active = 0 WHERE id = 1")
                .execute(&mut *tx)
                .await?;
            sqlx::query(
                "DELETE FROM settings WHERE key IN ('last_reading_destination_v1', 'metadata_missing_manga_ids_v1')",
            )
            .execute(&mut *tx)
            .await?;
        }
        if import_trackers {
            sqlx::query("DELETE FROM saved_source")
                .execute(&mut *tx)
                .await?;
        }
    }

    if import_manga {
        let existing_rows: Vec<DbExistingMangaKeyRow> =
            sqlx::query_as("SELECT id, site, url, canonical_url, source_id FROM manga")
                .fetch_all(&mut *tx)
                .await?;
        let mut by_composite: HashMap<(String, String), i64> =
            HashMap::with_capacity(existing_rows.len() * 2);
        let mut by_url: HashMap<String, i64> = HashMap::with_capacity(existing_rows.len() * 2);
        let mut by_canon_url: HashMap<String, i64> =
            HashMap::with_capacity(existing_rows.len() * 2);
        let mut by_source_id: HashMap<(String, String), i64> =
            HashMap::with_capacity(existing_rows.len());
        for row in existing_rows {
            let site_key = norm_site_key(&row.site);
            let norm_u = norm_url_key(&row.url).to_owned();
            let canon_u = norm_canonical_url_key(&row.url);
            by_composite.insert((site_key.clone(), norm_u.clone()), row.id);
            by_url.insert(norm_u, row.id);
            by_canon_url.entry(canon_u).or_insert(row.id);
            if let Some(sid) = row
                .source_id
                .as_deref()
                .map(str::trim)
                .filter(|s| !s.is_empty())
            {
                by_source_id
                    .entry((site_key.clone(), sid.to_owned()))
                    .or_insert(row.id);
            }
            if let Some(canon) = row.canonical_url.as_deref() {
                let norm_c = norm_url_key(canon);
                if !norm_c.is_empty() {
                    by_composite
                        .entry((site_key, norm_c.to_owned()))
                        .or_insert(row.id);
                    by_url.entry(norm_c.to_owned()).or_insert(row.id);
                    by_canon_url
                        .entry(norm_canonical_url_key(canon))
                        .or_insert(row.id);
                }
            }
        }

        let total_manga = payload.manga.len();
        for (idx, entry) in payload.manga.iter().enumerate() {
            let Some(raw_source) = usize::try_from(entry.source_idx)
                .ok()
                .and_then(|i| payload.dict.sources.get(i))
            else {
                continue;
            };
            let site_clean = raw_source.trim();
            let url_clean = entry.url.trim();
            if site_clean.is_empty()
                || entry.title.trim().is_empty()
                || !is_valid_backup_url(url_clean)
            {
                continue;
            }

            let site_key = norm_site_key(site_clean);
            let url_key = norm_url_key(url_clean).to_owned();
            let canon_url_key = norm_canonical_url_key(url_clean);
            let canon_clean = entry
                .canonical_url
                .as_deref()
                .map(str::trim)
                .filter(|u| is_valid_backup_url(u));
            let source_id_clean = entry
                .source_id
                .as_deref()
                .map(str::trim)
                .filter(|s| !s.is_empty());

            let matched_id = by_composite
                .get(&(site_key.clone(), url_key.clone()))
                .copied()
                .or_else(|| {
                    canon_clean.and_then(|c| {
                        by_composite
                            .get(&(site_key.clone(), norm_url_key(c).to_owned()))
                            .copied()
                    })
                })
                .or_else(|| by_url.get(&url_key).copied())
                .or_else(|| canon_clean.and_then(|c| by_url.get(norm_url_key(c)).copied()))
                .or_else(|| by_canon_url.get(&canon_url_key).copied())
                .or_else(|| {
                    canon_clean.and_then(|c| by_canon_url.get(&norm_canonical_url_key(c)).copied())
                })
                .or_else(|| {
                    source_id_clean
                        .and_then(|sid| by_source_id.get(&(site_key.clone(), sid.to_owned())))
                        .copied()
                });

            let cover_clean = entry
                .cover_url
                .as_deref()
                .map(str::trim)
                .filter(|u| is_valid_cover_url(u));
            let source_cover_clean = cover_clean.filter(|u| is_public_http_cover_url(u));
            let latest_url_clean = entry
                .latest_chapter_url
                .as_deref()
                .map(str::trim)
                .filter(|u| is_valid_backup_url(u));
            let latest_name_clean = entry
                .latest_chapter_name
                .as_deref()
                .map(str::trim)
                .filter(|s| !s.is_empty());

            let resolved_genres: Vec<String> = entry
                .genre_indices
                .iter()
                .filter_map(|&i| {
                    usize::try_from(i)
                        .ok()
                        .and_then(|u| payload.dict.categories.get(u))
                })
                .cloned()
                .collect();
            let resolved_tags: Vec<String> = entry
                .tag_indices
                .iter()
                .filter_map(|&i| {
                    usize::try_from(i)
                        .ok()
                        .and_then(|u| payload.dict.categories.get(u))
                })
                .cloned()
                .collect();

            let genres_json = json_vec_opt(&resolved_genres);
            let tags_json = json_vec_opt(&resolved_tags);
            let authors_json = json_vec_opt(&entry.authors);
            let artists_json = json_vec_opt(&entry.artists);
            let alt_titles_json = json_vec_opt(&entry.alt_titles);
            let available_languages_json = json_vec_opt(&entry.available_languages);
            let original_title_clean = entry
                .original_title
                .as_deref()
                .map(str::trim)
                .filter(|s| !s.is_empty());
            let age_rating_clean = entry
                .age_rating
                .as_deref()
                .map(str::trim)
                .filter(|s| !s.is_empty());
            let scanlation_group_clean = entry
                .scanlation_group
                .as_deref()
                .map(str::trim)
                .filter(|s| !s.is_empty());
            let external_ratings_clean = entry
                .external_ratings_json
                .as_deref()
                .map(str::trim)
                .filter(|s| !s.is_empty() && serde_json::from_str::<serde_json::Value>(s).is_ok());
            let created_secs = entry.created_at_ms.map_or(now, ms_to_secs);
            let incoming_layout = entry
                .detected_layout
                .as_deref()
                .and_then(|raw| match raw.trim().to_ascii_lowercase().as_str() {
                    "manga" => Some("manga"),
                    "webtoon" => Some("webtoon"),
                    _ => None,
                })
                .or_else(|| entry.detected_webtoon.then_some("webtoon"));
            let incoming_webtoon =
                i64::from(incoming_layout == Some("webtoon") || entry.detected_webtoon);
            let clean_reader_override = entry
                .reader_mode_override
                .as_deref()
                .map(str::trim)
                .filter(|m| matches!(*m, "vertical_strip" | "vertical_grouped"));

            let manga_id = if let Some(existing_id) = matched_id {
                sqlx::query(
                    "UPDATE manga
                     SET cover_url = COALESCE(NULLIF(TRIM(cover_url), ''), ?),
                         source_cover_url = COALESCE(NULLIF(TRIM(source_cover_url), ''), ?),
                         latest_chapter_url = COALESCE(latest_chapter_url, ?),
                         latest_chapter_name = COALESCE(latest_chapter_name, ?),
                         source_id = COALESCE(source_id, ?),
                         canonical_url = COALESCE(canonical_url, ?),
                         authors_json = COALESCE(authors_json, ?),
                         artists_json = COALESCE(artists_json, ?),
                         alt_titles_json = COALESCE(alt_titles_json, ?),
                         original_title = COALESCE(original_title, ?),
                         available_languages_json = COALESCE(available_languages_json, ?),
                         age_rating = COALESCE(age_rating, ?),
                         scanlation_group = COALESCE(scanlation_group, ?),
                         external_ratings_json = COALESCE(external_ratings_json, ?),
                         description = COALESCE(description, ?),
                         genres_json = COALESCE(genres_json, ?),
                         tags_json = COALESCE(tags_json, ?),
                         status = COALESCE(status, ?),
                         language = COALESCE(language, ?),
                         reader_mode_override = COALESCE(reader_mode_override, ?),
                         reader_settings_json = COALESCE(reader_settings_json, ?),
                         detected_layout = COALESCE(detected_layout, ?),
                         detected_webtoon = CASE
                             WHEN COALESCE(detected_layout, ?) = 'webtoon' THEN 1
                             WHEN COALESCE(detected_layout, ?) = 'manga' THEN 0
                             ELSE MAX(detected_webtoon, ?)
                         END
                     WHERE id = ?",
                )
                .bind(cover_clean)
                .bind(source_cover_clean)
                .bind(latest_url_clean)
                .bind(latest_name_clean)
                .bind(source_id_clean)
                .bind(canon_clean)
                .bind(authors_json.as_deref())
                .bind(artists_json.as_deref())
                .bind(alt_titles_json.as_deref())
                .bind(original_title_clean)
                .bind(available_languages_json.as_deref())
                .bind(age_rating_clean)
                .bind(scanlation_group_clean)
                .bind(external_ratings_clean)
                .bind(entry.description.as_deref())
                .bind(genres_json.as_deref())
                .bind(tags_json.as_deref())
                .bind(entry.status.as_deref())
                .bind(entry.language.as_deref())
                .bind(clean_reader_override)
                .bind(entry.reader_settings_json.as_deref())
                .bind(incoming_layout)
                .bind(incoming_layout)
                .bind(incoming_layout)
                .bind(incoming_webtoon)
                .bind(existing_id)
                .execute(&mut *tx)
                .await?;
                report.merged_manga += 1;
                existing_id
            } else {
                let res = sqlx::query(
                    "INSERT INTO manga
                        (url, site, title, cover_url, source_cover_url, latest_chapter_url, latest_chapter_name,
                         has_new, reader_mode_override, reader_settings_json, detected_webtoon,
                         detected_layout,
                         hidden, source_id, canonical_url, authors_json, artists_json,
                         alt_titles_json, original_title, available_languages_json, age_rating,
                         scanlation_group, external_ratings_json, description,
                         genres_json, tags_json, status, language, created_at, updated_at)
                     VALUES (?, ?, ?, ?, ?, ?, ?, 0, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?)",
                )
                .bind(url_clean)
                .bind(site_clean)
                .bind(entry.title.trim())
                .bind(cover_clean)
                .bind(source_cover_clean)
                .bind(latest_url_clean)
                .bind(latest_name_clean)
                .bind(clean_reader_override)
                .bind(entry.reader_settings_json.as_deref())
                .bind(incoming_webtoon)
                .bind(incoming_layout)
                .bind(i64::from(entry.hidden))
                .bind(source_id_clean)
                .bind(canon_clean)
                .bind(authors_json.as_deref())
                .bind(artists_json.as_deref())
                .bind(alt_titles_json.as_deref())
                .bind(original_title_clean)
                .bind(available_languages_json.as_deref())
                .bind(age_rating_clean)
                .bind(scanlation_group_clean)
                .bind(external_ratings_clean)
                .bind(entry.description.as_deref())
                .bind(genres_json.as_deref())
                .bind(tags_json.as_deref())
                .bind(entry.status.as_deref())
                .bind(entry.language.as_deref())
                .bind(created_secs)
                .bind(now)
                .execute(&mut *tx)
                .await?;
                let new_id = res.last_insert_rowid();
                by_composite.insert((site_key.clone(), url_key.clone()), new_id);
                by_url.insert(url_key, new_id);
                by_canon_url.insert(canon_url_key, new_id);
                if let Some(sid) = source_id_clean {
                    by_source_id.insert((site_key.clone(), sid.to_owned()), new_id);
                }
                if let Some(c) = canon_clean {
                    let norm_c = norm_url_key(c).to_owned();
                    by_composite.insert((site_key, norm_c.clone()), new_id);
                    by_url.insert(norm_c, new_id);
                    by_canon_url.insert(norm_canonical_url_key(c), new_id);
                }
                report.added_manga += 1;
                new_id
            };

            if entry.bookmarked {
                let bm_secs = entry.bookmarked_at_ms.map_or(now, ms_to_secs);
                let bm_res = sqlx::query(
                    "INSERT INTO bookmark (manga_id, created_at) VALUES (?, ?)
                     ON CONFLICT(manga_id) DO NOTHING",
                )
                .bind(manga_id)
                .bind(bm_secs)
                .execute(&mut *tx)
                .await?;
                if bm_res.rows_affected() > 0 {
                    report.restored_bookmarks += 1;
                }
            }

            let merged_ch_count =
                merge_delta_chapters_and_history(&mut tx, manga_id, entry).await?;
            report.merged_chapters += merged_ch_count;

            if total_manga > 0 && (idx + 1 == total_manga || (idx + 1) % 50 == 0) {
                let pct = 45_u8.saturating_add(
                    u8::try_from(((idx + 1) * 45) / total_manga.max(1)).unwrap_or(45),
                );
                emit_progress(
                    progress,
                    "importing_db",
                    pct,
                    idx + 1,
                    total_manga,
                    format!("Merged {} / {} titles", idx + 1, total_manga),
                );
            }
        }
    }

    if import_trackers {
        let mut seen_tracker_keys: HashSet<String> = HashSet::with_capacity(payload.trackers.len());
        let mut seen_tracker_bases: HashSet<String> =
            HashSet::with_capacity(payload.trackers.len());
        for tr in &payload.trackers {
            let base = tr.base_url.trim().trim_end_matches('/');
            let name = tr.display_name.trim();
            if name.is_empty() || !is_valid_backup_url(base) {
                continue;
            }
            let Some(key) = canonical_backup_source_key(base) else {
                continue;
            };
            let norm_base = norm_canonical_url_key(base);
            if !seen_tracker_keys.insert(key.clone()) || !seen_tracker_bases.insert(norm_base) {
                continue;
            }
            let icon = tr
                .icon_url
                .as_deref()
                .map(str::trim)
                .filter(|u| is_valid_cover_url(u));
            let existing_id: Option<i64> = sqlx::query_scalar(
                "SELECT id FROM saved_source
                 WHERE source_key = ? OR RTRIM(base_url, '/') = RTRIM(?, '/')
                 LIMIT 1",
            )
            .bind(&key)
            .bind(base)
            .fetch_optional(&mut *tx)
            .await?;

            if let Some(id) = existing_id {
                let conflicting_base: Option<i64> = sqlx::query_scalar(
                    "SELECT id FROM saved_source
                     WHERE id <> ? AND RTRIM(base_url, '/') = RTRIM(?, '/')
                     LIMIT 1",
                )
                .bind(id)
                .bind(base)
                .fetch_optional(&mut *tx)
                .await?;
                if conflicting_base.is_some() {
                    sqlx::query(
                        "UPDATE saved_source
                         SET display_name = ?,
                             icon_url = COALESCE(?, icon_url),
                             is_enabled = ?,
                             is_supplemental = ?,
                             manual_visibility = ?,
                             updated_at = ?
                         WHERE id = ?",
                    )
                    .bind(name)
                    .bind(icon)
                    .bind(i64::from(tr.is_enabled))
                    .bind(i64::from(tr.is_supplemental))
                    .bind(i64::from(tr.manual_visibility))
                    .bind(now)
                    .bind(id)
                    .execute(&mut *tx)
                    .await?;
                } else {
                    sqlx::query(
                        "UPDATE saved_source
                         SET source_key = CASE
                                 WHEN EXISTS (SELECT 1 FROM saved_source WHERE id <> ? AND source_key = ?)
                                 THEN source_key
                                 ELSE ?
                             END,
                             display_name = ?,
                             base_url = ?,
                             icon_url = COALESCE(?, icon_url),
                             is_enabled = ?,
                             is_supplemental = ?,
                             manual_visibility = ?,
                             updated_at = ?
                         WHERE id = ?",
                    )
                    .bind(id)
                    .bind(&key)
                    .bind(&key)
                    .bind(name)
                    .bind(base)
                    .bind(icon)
                    .bind(i64::from(tr.is_enabled))
                    .bind(i64::from(tr.is_supplemental))
                    .bind(i64::from(tr.manual_visibility))
                    .bind(now)
                    .bind(id)
                    .execute(&mut *tx)
                    .await?;
                }
            } else {
                sqlx::query(
                    "INSERT INTO saved_source
                        (source_key, display_name, base_url, source_kind, parser_ref, search_template,
                         icon_url, is_enabled, is_supplemental, manual_visibility, created_at, updated_at)
                     VALUES (?, ?, ?, 'unknown', NULL, NULL, ?, ?, ?, ?, ?, ?)",
                )
                .bind(&key)
                .bind(name)
                .bind(base)
                .bind(icon)
                .bind(i64::from(tr.is_enabled))
                .bind(i64::from(tr.is_supplemental))
                .bind(i64::from(tr.manual_visibility))
                .bind(now)
                .bind(now)
                .execute(&mut *tx)
                .await?;
            }
            report.restored_trackers += 1;
        }
    }

    if import_prefs && let Some(ref prefs) = payload.prefs {
        let parsed = serde_json::from_str::<Settings>(&prefs.settings_json)
            .map_err(|e| AppError::CorruptedData {
                message: format!("invalid preferences block in backup: {e}"),
            })?
            .sanitized_for_backup();
        let clean_json = serde_json::to_string(&parsed).map_err(|e| AppError::Internal {
            message: format!("failed to re-serialize restored settings: {e}"),
        })?;
        sqlx::query(
            "INSERT INTO settings (key, value) VALUES ('app_settings_v1', ?)
             ON CONFLICT(key) DO UPDATE SET value = excluded.value",
        )
        .bind(clean_json)
        .execute(&mut *tx)
        .await?;
        report.restored_prefs = true;
    }

    tx.commit().await?;
    emit_progress(progress, "done", 100, 100, 100, "Backup restore complete");
    Ok(report)
}

async fn merge_delta_chapters_and_history(
    tx: &mut sqlx::Transaction<'_, sqlx::Sqlite>,
    manga_id: i64,
    entry: &BackupMangaEntry,
) -> Result<usize, AppError> {
    let (merged_chapters, best_delta_progress) = merge_delta_chapters(tx, manga_id, entry).await?;
    reconcile_manga_history(tx, manga_id, entry, best_delta_progress).await?;
    Ok(merged_chapters)
}

async fn merge_delta_chapters<'a>(
    tx: &mut sqlx::Transaction<'_, sqlx::Sqlite>,
    manga_id: i64,
    entry: &'a BackupMangaEntry,
) -> Result<(usize, Option<(&'a str, i64, i64)>), AppError> {
    let mut next_idx: i64 =
        sqlx::query_scalar::<_, Option<i64>>("SELECT MAX(idx) FROM chapter WHERE manga_id = ?")
            .bind(manga_id)
            .fetch_one(&mut **tx)
            .await?
            .map_or(0, |m| m + 1);

    let mut merged_chapters = 0_usize;
    let mut best_delta_progress: Option<(&'a str, i64, i64)> = None;
    let mut seen_chapter_norms: HashSet<String> = HashSet::with_capacity(entry.chapters.len());

    for DeltaChapter(ch_key, is_read, last_page, last_read_ms) in &entry.chapters {
        let trimmed_key = ch_key.trim();
        if !is_valid_backup_url(trimmed_key) {
            continue;
        }
        let norm_ch = norm_url_key(trimmed_key).to_owned();
        if !seen_chapter_norms.insert(norm_ch) {
            continue;
        }
        let read_flag = i64::from(*is_read);
        let existing_read: Option<i64> = sqlx::query_scalar(
            "SELECT read FROM chapter
             WHERE manga_id = ? AND RTRIM(url, '/') = RTRIM(?, '/')
             LIMIT 1",
        )
        .bind(manga_id)
        .bind(trimmed_key)
        .fetch_optional(&mut **tx)
        .await?;

        if let Some(prev_read) = existing_read {
            if read_flag > prev_read {
                sqlx::query(
                    "UPDATE chapter
                     SET read = ?
                     WHERE manga_id = ? AND RTRIM(url, '/') = RTRIM(?, '/')",
                )
                .bind(read_flag)
                .bind(manga_id)
                .bind(trimmed_key)
                .execute(&mut **tx)
                .await?;
                merged_chapters += 1;
            }
        } else {
            let fallback_name = entry
                .history
                .as_ref()
                .filter(|h| norm_url_key(&h.chapter_key) == norm_url_key(trimmed_key))
                .map_or_else(
                    || derive_fallback_chapter_name(trimmed_key),
                    |h| h.chapter_name.clone(),
                );
            sqlx::query(
                "INSERT INTO chapter (manga_id, url, name, idx, read)
                 VALUES (?, ?, ?, ?, ?)
                 ON CONFLICT(manga_id, url) DO UPDATE SET read = MAX(chapter.read, excluded.read)",
            )
            .bind(manga_id)
            .bind(trimmed_key)
            .bind(fallback_name)
            .bind(next_idx)
            .bind(read_flag)
            .execute(&mut **tx)
            .await?;
            next_idx += 1;
            merged_chapters += 1;
        }

        let page_clamped = (*last_page).max(0);
        let read_secs = ms_to_secs(*last_read_ms);
        if page_clamped > 0 || read_secs > 0 {
            let replace_best = match best_delta_progress {
                None => true,
                Some((_, best_page, best_secs)) => {
                    read_secs > best_secs || (read_secs == best_secs && page_clamped > best_page)
                }
            };
            if replace_best {
                best_delta_progress = Some((trimmed_key, page_clamped, read_secs));
            }
        }
    }

    if let Some(ref hist) = entry.history
        && ensure_history_chapter_row(tx, manga_id, hist, next_idx).await?
    {
        merged_chapters += 1;
    }

    Ok((merged_chapters, best_delta_progress))
}

async fn ensure_history_chapter_row(
    tx: &mut sqlx::Transaction<'_, sqlx::Sqlite>,
    manga_id: i64,
    hist: &BackupHistoryPointer,
    next_idx: i64,
) -> Result<bool, AppError> {
    let trimmed_hist = hist.chapter_key.trim();
    if !is_valid_backup_url(trimmed_hist) {
        return Ok(false);
    }
    let exists_in_ch: Option<i64> = sqlx::query_scalar(
        "SELECT 1 FROM chapter WHERE manga_id = ? AND RTRIM(url, '/') = RTRIM(?, '/') LIMIT 1",
    )
    .bind(manga_id)
    .bind(trimmed_hist)
    .fetch_optional(&mut **tx)
    .await?;
    if exists_in_ch.is_some() {
        return Ok(false);
    }
    let ch_name = if hist.chapter_name.trim().is_empty() {
        derive_fallback_chapter_name(trimmed_hist)
    } else {
        hist.chapter_name.trim().to_owned()
    };
    let res = sqlx::query(
        "INSERT INTO chapter (manga_id, url, name, idx, read)
         VALUES (?, ?, ?, ?, 0)
         ON CONFLICT(manga_id, url) DO NOTHING",
    )
    .bind(manga_id)
    .bind(trimmed_hist)
    .bind(ch_name)
    .bind(next_idx)
    .execute(&mut **tx)
    .await?;
    Ok(res.rows_affected() > 0)
}

async fn reconcile_manga_history(
    tx: &mut sqlx::Transaction<'_, sqlx::Sqlite>,
    manga_id: i64,
    entry: &BackupMangaEntry,
    best_delta_progress: Option<(&str, i64, i64)>,
) -> Result<(), AppError> {
    let incoming_hist = entry
        .history
        .as_ref()
        .filter(|h| is_valid_backup_url(&h.chapter_key))
        .map(|h| {
            let mut page = h.last_page_read.max(0);
            let mut read_secs = ms_to_secs(h.last_read_at_ms);
            if let Some((dk, dp, ds)) = best_delta_progress
                && norm_url_key(dk) == norm_url_key(&h.chapter_key)
            {
                page = page.max(dp);
                read_secs = read_secs.max(ds);
            }
            (
                h.chapter_key.trim().to_owned(),
                h.chapter_name.trim().to_owned(),
                sanitize_ratio(h.scroll_ratio),
                page,
                read_secs,
            )
        })
        .or_else(|| {
            best_delta_progress
                .map(|(k, p, s)| (k.to_owned(), derive_fallback_chapter_name(k), 0.0_f64, p, s))
        });

    let Some((inc_url, inc_name, inc_ratio, inc_page, inc_read_secs)) = incoming_hist else {
        return Ok(());
    };

    let local_hist: Option<DbLocalHistoryRow> = sqlx::query_as(
        "SELECT chapter_url, scroll_ratio, page_index, read_at FROM history WHERE manga_id = ?",
    )
    .bind(manga_id)
    .fetch_optional(&mut **tx)
    .await?;

    match local_hist {
        None => {
            sqlx::query(
                "INSERT INTO history (manga_id, chapter_url, chapter_name, scroll_ratio, page_index, read_at)
                 VALUES (?, ?, ?, ?, ?, ?)",
            )
            .bind(manga_id)
            .bind(&inc_url)
            .bind(&inc_name)
            .bind(inc_ratio)
            .bind(inc_page)
            .bind(inc_read_secs.max(1))
            .execute(&mut **tx)
            .await?;
        }
        Some(local) if norm_url_key(&local.chapter_url) == norm_url_key(&inc_url) => {
            sqlx::query(
                "UPDATE history
                 SET scroll_ratio = ?, page_index = ?, read_at = ?
                 WHERE manga_id = ?",
            )
            .bind(local.scroll_ratio.max(inc_ratio))
            .bind(local.page_index.max(inc_page))
            .bind(local.read_at.max(inc_read_secs))
            .bind(manga_id)
            .execute(&mut **tx)
            .await?;
        }
        Some(local)
            if inc_read_secs > local.read_at
                || (inc_read_secs == local.read_at && inc_page > local.page_index) =>
        {
            sqlx::query(
                "UPDATE history
                 SET chapter_url = ?, chapter_name = ?, scroll_ratio = ?, page_index = ?, read_at = ?
                 WHERE manga_id = ?",
            )
            .bind(&inc_url)
            .bind(&inc_name)
            .bind(inc_ratio)
            .bind(inc_page)
            .bind(local.read_at.max(inc_read_secs))
            .bind(manga_id)
            .execute(&mut **tx)
            .await?;
        }
        Some(_) => {}
    }

    Ok(())
}

fn decode_rtmaga_file_streaming(file_path: &Path) -> Result<(DecodedRtmagaBackup, u64), AppError> {
    let meta = std::fs::metadata(file_path).map_err(|e| AppError::NotFound {
        message: format!("cannot read backup file: {e}"),
    })?;
    if !meta.is_file() {
        return Err(AppError::UnsupportedFormat {
            message: "selected backup path is not a file".to_owned(),
        });
    }
    let file_size_bytes = meta.len();
    if file_size_bytes > MAX_RTMAGA_FILE_BYTES {
        return Err(AppError::CorruptedData {
            message: format!(
                "backup file exceeds maximum allowed size ({file_size_bytes} > {MAX_RTMAGA_FILE_BYTES} bytes)"
            ),
        });
    }
    let file = File::open(file_path).map_err(|e| AppError::NotFound {
        message: format!("failed to open backup file: {e}"),
    })?;
    let mut reader = BufReader::with_capacity(STREAM_CHUNK_BYTES, file);
    let decoded = decode_backup_from_reader(&mut reader)?;
    Ok((decoded, file_size_bytes))
}

pub(crate) async fn preview_rtmaga_file(
    file_path: PathBuf,
    display_name: Option<String>,
    origin: BackupFileOrigin,
) -> Result<BackupPreviewView, AppError> {
    let is_temp_file = matches!(origin, BackupFileOrigin::TempStaging);
    tokio::task::spawn_blocking(move || {
        let mut temp_guard = is_temp_file.then(|| TempFileGuard::new(file_path.clone()));
        let (decoded, file_size_bytes) = decode_rtmaga_file_streaming(&file_path)?;
        let interacted_chapter_count: usize =
            decoded.payload.manga.iter().map(|m| m.chapters.len()).sum();
        let file_name = display_name
            .filter(|s| !s.trim().is_empty())
            .or_else(|| {
                file_path
                    .file_name()
                    .and_then(|n| n.to_str())
                    .map(str::to_owned)
            })
            .unwrap_or_else(|| "backup.rtmaga".to_owned());
        let mask = decoded.payload.meta.blocks_mask;

        if let Some(guard) = temp_guard.as_mut() {
            guard.disarm();
        }

        Ok(BackupPreviewView {
            file_path: file_path.to_string_lossy().into_owned(),
            file_name,
            file_size_bytes,
            compressed_bytes: decoded.compressed_bytes,
            uncompressed_bytes: decoded.uncompressed_bytes,
            format_version: decoded.header.version,
            timestamp_ms: decoded.header.timestamp_ms,
            app_version: decoded.payload.meta.app_version,
            device_name: decoded.payload.meta.device_name,
            checksum_hex: format!("{:08x}", decoded.header.checksum),
            manga_count: decoded.payload.manga.len(),
            interacted_chapter_count,
            tracker_count: decoded.payload.trackers.len(),
            source_count: decoded.payload.dict.sources.len(),
            category_count: decoded.payload.dict.categories.len(),
            has_manga: (mask & BLOCK_MANGA) != 0 || !decoded.payload.manga.is_empty(),
            has_trackers: (mask & BLOCK_TRACKERS) != 0 || !decoded.payload.trackers.is_empty(),
            has_prefs: (mask & BLOCK_PREFS) != 0 && decoded.payload.prefs.is_some(),
            is_temp_file,
        })
    })
    .await
    .map_err(|e| AppError::Internal {
        message: format!("backup preview worker panicked: {e}"),
    })?
}

pub(crate) async fn export_rtmaga_interactive(
    app: &AppHandle,
    state: &AppState,
    selection: BackupBlockSelection,
    progress: Channel<BackupProgressEvent>,
) -> Result<BackupExportResult, AppError> {
    let custom_name = state.current_settings().await.device.custom_name;
    let device_name =
        crate::android_env::resolve_display_device_name(Some(app), custom_name.as_deref());
    let payload =
        build_payload_from_db(&state.db, &device_name, selection, Some(&progress)).await?;

    export_rtmaga_android(app, state, payload, progress).await
}

async fn export_rtmaga_android(
    app: &AppHandle,
    state: &AppState,
    payload: RtmagaPayload,
    progress: Channel<BackupProgressEvent>,
) -> Result<BackupExportResult, AppError> {
    let file_name = format_backup_filename(payload.meta.exported_at_ms);
    let manga_count = payload.manga.len();
    let tracker_count = payload.trackers.len();
    let included_prefs = payload.prefs.is_some();
    let timestamp_ms = payload.meta.exported_at_ms;

    let cache_dir = app
        .path()
        .app_cache_dir()
        .unwrap_or_else(|_| state.data_dir.join("tmp"));
    let nonce: u64 = rand::random();
    let tmp_path = cache_dir.join(format!("rtmaga_export_{nonce:016x}.rtmaga"));
    let _export_guard = TempFileGuard::new(tmp_path.clone());

    let tmp_for_write = tmp_path.clone();
    let (compressed_bytes, uncompressed_bytes, file_size_bytes) =
        tokio::task::spawn_blocking(move || -> Result<(usize, usize, u64), AppError> {
            let mut inner_guard = TempFileGuard::new(tmp_for_write);
            if let Some(parent) = inner_guard.path().parent() {
                std::fs::create_dir_all(parent).map_err(|e| AppError::Internal {
                    message: format!("failed to prepare temp backup dir: {e}"),
                })?;
            }
            let (comp, uncomp) = {
                let file = File::create(inner_guard.path()).map_err(|e| AppError::Internal {
                    message: format!("failed to create temp backup file: {e}"),
                })?;
                let mut writer = BufWriter::with_capacity(STREAM_CHUNK_BYTES, file);
                let (_hdr, comp, uncomp) = write_encoded_to(&payload, &mut writer)?;
                writer.flush().map_err(|e| AppError::Internal {
                    message: format!("failed to flush temp backup file: {e}"),
                })?;
                (comp, uncomp)
            };
            let len = std::fs::metadata(inner_guard.path()).map_or(0, |m| m.len());
            inner_guard.disarm();
            Ok((comp, uncomp, len))
        })
        .await
        .map_err(|e| AppError::Internal {
            message: format!("backup write worker failed: {e}"),
        })??;

    emit_progress(
        Some(&progress),
        "saving",
        85,
        85,
        100,
        "Opening Android file saver",
    );
    let app_handle = app.clone();
    let tmp_path_arg = tmp_path.clone();
    let file_name_arg = file_name.clone();
    let reply = tokio::task::spawn_blocking(move || {
        crate::android_env::export_backup_saf(
            &app_handle,
            &tmp_path_arg,
            &file_name_arg,
            RTMAGA_MIME_TYPE,
        )
    })
    .await
    .map_err(|e| AppError::Internal {
        message: format!("Android SAF export worker failed: {e}"),
    })??;

    if reply.cancelled {
        return Ok(BackupExportResult {
            saved: false,
            cancelled: true,
            file_name,
            display_path: None,
            file_size_bytes: 0,
            compressed_bytes,
            uncompressed_bytes,
            manga_count,
            tracker_count,
            included_prefs,
            timestamp_ms,
        });
    }

    emit_progress(Some(&progress), "done", 100, 100, 100, "Backup exported");
    Ok(BackupExportResult {
        saved: true,
        cancelled: false,
        file_name,
        display_path: reply.uri,
        file_size_bytes,
        compressed_bytes,
        uncompressed_bytes,
        manga_count,
        tracker_count,
        included_prefs,
        timestamp_ms,
    })
}

#[cfg(test)]
fn write_backup_atomically_to_path(
    dest_path: &Path,
    payload: &RtmagaPayload,
) -> Result<(usize, usize, u64), AppError> {
    if let Some(parent) = dest_path.parent() {
        std::fs::create_dir_all(parent).map_err(|e| AppError::Internal {
            message: format!("failed to prepare destination folder: {e}"),
        })?;
    }
    let nonce: u64 = rand::random();
    let tmp_path = dest_path.with_extension(format!("rtmaga.tmp.{nonce:08x}"));
    let mut temp_guard = TempFileGuard::new(tmp_path);
    let (comp, uncomp) = {
        let file = File::create(temp_guard.path()).map_err(|e| AppError::Internal {
            message: format!("failed to create backup file: {e}"),
        })?;
        let mut writer = BufWriter::with_capacity(STREAM_CHUNK_BYTES, file);
        let (_hdr, comp, uncomp) = write_encoded_to(payload, &mut writer)?;
        writer.flush().map_err(|e| AppError::Internal {
            message: format!("failed to flush backup file: {e}"),
        })?;
        (comp, uncomp)
    };
    std::fs::rename(temp_guard.path(), dest_path).map_err(|err| AppError::Internal {
        message: format!("failed to commit backup file: {err}"),
    })?;
    temp_guard.disarm();
    let size = std::fs::metadata(dest_path).map_or(0, |m| m.len());
    Ok((comp, uncomp, size))
}

pub(crate) async fn pick_and_preview_rtmaga(
    app: &AppHandle,
) -> Result<Option<BackupPreviewView>, AppError> {
    let app_handle = app.clone();
    let picked =
        tokio::task::spawn_blocking(move || crate::android_env::pick_backup_saf(&app_handle))
            .await
            .map_err(|e| AppError::Internal {
                message: format!("Android SAF picker worker failed: {e}"),
            })??;
    if picked.cancelled {
        return Ok(None);
    }
    let Some(temp_path) = picked.path else {
        return Ok(None);
    };
    let path_buf = PathBuf::from(&temp_path);
    match preview_rtmaga_file(
        path_buf.clone(),
        picked.display_name,
        BackupFileOrigin::TempStaging,
    )
    .await
    {
        Ok(view) => Ok(Some(view)),
        Err(err) => {
            let _ = tokio::fs::remove_file(&path_buf).await;
            Err(err)
        }
    }
}

pub(crate) async fn import_rtmaga_file(
    app: &AppHandle,
    state: &Arc<AppState>,
    file_path: &Path,
    mode: BackupImportMode,
    origin: BackupFileOrigin,
    progress: Channel<BackupProgressEvent>,
) -> Result<BackupImportReport, AppError> {
    let is_temp_file = matches!(origin, BackupFileOrigin::TempStaging);
    let mut temp_guard = is_temp_file.then(|| TempFileGuard::new(file_path.to_path_buf()));

    emit_progress(
        Some(&progress),
        "validating",
        15,
        0,
        100,
        "Validating magic, version, and CRC32 checksum",
    );

    let path_for_read = file_path.to_path_buf();
    let decoded = tokio::task::spawn_blocking(move || -> Result<DecodedRtmagaBackup, AppError> {
        let (decoded, _size) = decode_rtmaga_file_streaming(&path_for_read)?;
        Ok(decoded)
    })
    .await
    .map_err(|e| AppError::Internal {
        message: format!("backup decode worker failed: {e}"),
    })??;

    let bg_gen = IMPORT_BG_GEN
        .fetch_add(1, Ordering::AcqRel)
        .saturating_add(1);
    let overwrites_manga = mode == BackupImportMode::Overwrite
        && ((decoded.payload.meta.blocks_mask & BLOCK_MANGA) != 0
            || !decoded.payload.manga.is_empty());

    if overwrites_manga {
        crate::services::url_manga::cancel_all_chapter_loads(state).await;
    }
    let report = match apply_backup_to_db(&state.db, &decoded, mode, Some(&progress)).await {
        Ok(rep) => rep,
        Err(err) => {
            if !matches!(
                err,
                AppError::CorruptedData { .. }
                    | AppError::UnsupportedFormat { .. }
                    | AppError::EncryptedArchive { .. }
            ) && let Some(guard) = temp_guard.as_mut()
            {
                guard.disarm();
            }
            return Err(err);
        }
    };
    if overwrites_manga {
        let _ = state.images.clear_all_chapter_pages().await;
        crate::services::url_manga::startup_cleanup(state).await;
    }

    state.catalogs.invalidate_all();

    queue_rtmaga_cover_hydration(app, state, &decoded.payload, bg_gen).await;
    let series_urls: Vec<Url> = decoded
        .payload
        .manga
        .iter()
        .filter_map(|entry| {
            Url::parse(entry.url.trim())
                .ok()
                .filter(|u| matches!(u.scheme(), "http" | "https"))
        })
        .collect();
    crate::services::sources::ensure_sources_for_backup_urls(
        state,
        series_urls,
        &IMPORT_BG_GEN,
        bg_gen,
    )
    .await;

    if report.restored_prefs
        && let Ok(reloaded) = state.db.load_settings().await
    {
        {
            let mut guard = state.settings.write().await;
            *guard = reloaded.clone();
        }
        state
            .max_cache_mb
            .store(reloaded.cache.max_mb, Ordering::Relaxed);
        state.registry.http().set_doh_config(reloaded.doh.clone());
        state
            .registry
            .http()
            .set_proxy_config(reloaded.proxy.clone());
        state.rebuild_url_manga_client(&reloaded.doh, &reloaded.proxy);
        crate::image_proxy::clear_all_retry_caches();
        state
            .registry
            .http()
            .set_max_conn_per_host(usize::from(reloaded.sources.max_conn_per_host));
        state
            .registry
            .http()
            .set_speed_limit_kbps(reloaded.sources.speed_limit_kbps);
        crate::services::updater::restart_background_loop(app.clone(), Arc::clone(state)).await;
        let _ = app.emit("settings://changed", &reloaded);
    }

    Ok(report)
}

#[derive(Debug, Clone)]
struct MissingCoverRecoveryTarget {
    manga_id: i64,
    series_url: Url,
    site: Option<String>,
}

#[derive(Debug, FromRow)]
struct ExistingCoverRow {
    id: i64,
    site: String,
    url: String,
    cover_url: Option<String>,
    source_cover_url: Option<String>,
}

#[derive(Debug, Clone)]
struct ExistingCoverInfo {
    id: i64,
    cover_url: Option<String>,
    source_cover_url: Option<String>,
}

const MAX_IMPORT_COVER_RECOVERIES: usize = 30;
const IMPORT_COVER_HYDRATION_CONCURRENCY: usize = 2;

#[expect(
    clippy::too_many_lines,
    reason = "queues direct cover hydration and bounded background cover recovery for imported titles"
)]
async fn queue_rtmaga_cover_hydration(
    app: &AppHandle,
    state: &Arc<AppState>,
    payload: &RtmagaPayload,
    bg_gen: u64,
) {
    let mut targets: Vec<CoverHydrationTarget> =
        Vec::with_capacity(payload.manga.len() + payload.trackers.len());
    let mut recovery_targets: Vec<MissingCoverRecoveryTarget> = Vec::new();
    let mut seen_recovery_ids: HashSet<i64> = HashSet::new();

    let existing_rows: Vec<ExistingCoverRow> =
        sqlx::query_as("SELECT id, site, url, cover_url, source_cover_url FROM manga")
            .fetch_all(state.db.pool())
            .await
            .unwrap_or_default();
    let mut info_by_key: HashMap<(String, String), ExistingCoverInfo> =
        HashMap::with_capacity(existing_rows.len());
    let mut info_by_url: HashMap<String, ExistingCoverInfo> =
        HashMap::with_capacity(existing_rows.len());
    for row in existing_rows {
        let norm_u = norm_url_key(&row.url).to_owned();
        let info = ExistingCoverInfo {
            id: row.id,
            cover_url: row.cover_url,
            source_cover_url: row.source_cover_url,
        };
        info_by_key.insert((norm_site_key(&row.site), norm_u.clone()), info.clone());
        info_by_url.entry(norm_u).or_insert(info);
    }

    for entry in &payload.manga {
        let site = usize::try_from(entry.source_idx)
            .ok()
            .and_then(|i| payload.dict.sources.get(i))
            .map(|s| s.trim().to_owned())
            .filter(|s| !s.is_empty());
        let norm_entry_url = norm_url_key(&entry.url).to_owned();
        let db_info = site
            .as_deref()
            .and_then(|s| info_by_key.get(&(norm_site_key(s), norm_entry_url.clone())))
            .or_else(|| info_by_url.get(&norm_entry_url));
        let manga_id = db_info.map(|info| info.id);
        let db_cover = db_info
            .and_then(|info| info.cover_url.as_deref())
            .map(str::trim);
        let db_source_cover = db_info
            .and_then(|info| info.source_cover_url.as_deref())
            .map(str::trim);

        let entry_cover = entry.cover_url.as_deref().map(str::trim);
        let effective_http_cover = entry_cover
            .filter(|u| is_public_http_cover_url(u))
            .or_else(|| db_cover.filter(|u| is_public_http_cover_url(u)))
            .or_else(|| db_source_cover.filter(|u| is_public_http_cover_url(u)));

        if let Some(raw_cover) = effective_http_cover
            && let Ok(cover_url) = Url::parse(raw_cover)
        {
            let referer = Url::parse(entry.url.trim())
                .ok()
                .filter(|u| mangacore::http::validate_public_http_url(u).is_ok())
                .unwrap_or_else(|| cover_url.clone());
            targets.push(CoverHydrationTarget {
                cover_url,
                referer,
                site,
                manga_id,
            });
            continue;
        }

        let has_valid_local_cover = match db_cover {
            Some(c) if crate::services::url_manga::is_offline_manga_url(c) => {
                crate::services::url_manga::read_offline_image(&state.data_dir, c)
                    .await
                    .is_some()
            }
            Some(c)
                if crate::services::comics::is_local_comic_url(c)
                    || crate::services::comics::is_tachibk_url(c) =>
            {
                true
            }
            _ => false,
        };
        if !has_valid_local_cover
            && let Some(mid) = manga_id
            && recovery_targets.len() < MAX_IMPORT_COVER_RECOVERIES
            && seen_recovery_ids.insert(mid)
            && let Ok(series_url) = Url::parse(entry.url.trim())
            && mangacore::http::validate_public_http_url(&series_url).is_ok()
        {
            recovery_targets.push(MissingCoverRecoveryTarget {
                manga_id: mid,
                series_url,
                site,
            });
        }
    }

    for tr in &payload.trackers {
        let Some(raw_icon) = tr.icon_url.as_deref().map(str::trim) else {
            continue;
        };
        let Ok(icon_url) = Url::parse(raw_icon) else {
            continue;
        };
        if mangacore::http::validate_public_http_url(&icon_url).is_err() {
            continue;
        }
        let referer = Url::parse(tr.base_url.trim())
            .ok()
            .filter(|u| mangacore::http::validate_public_http_url(u).is_ok())
            .unwrap_or_else(|| icon_url.clone());
        let site = referer
            .host_str()
            .map(|h| h.trim_start_matches("www.").to_ascii_lowercase());
        targets.push(CoverHydrationTarget {
            cover_url: icon_url,
            referer,
            site,
            manga_id: None,
        });
    }

    state.images.spawn_throttled_cover_hydration(
        state.registry.http().clone(),
        targets,
        Some((Arc::clone(&IMPORT_BG_GEN), bg_gen)),
        Duration::from_millis(600),
        Duration::from_millis(90),
        IMPORT_COVER_HYDRATION_CONCURRENCY,
    );

    if !recovery_targets.is_empty() {
        spawn_missing_cover_recovery(app.clone(), Arc::clone(state), recovery_targets, bg_gen);
    }
}

fn spawn_missing_cover_recovery(
    app: AppHandle,
    state: Arc<AppState>,
    targets: Vec<MissingCoverRecoveryTarget>,
    bg_gen: u64,
) {
    tokio::spawn(async move {
        tokio::time::sleep(Duration::from_millis(1500)).await;
        for target in targets {
            if IMPORT_BG_GEN.load(Ordering::Acquire) != bg_gen {
                break;
            }
            let _ = tokio::time::timeout(
                Duration::from_secs(12),
                recover_single_manga_cover(&app, &state, &target),
            )
            .await;
            if IMPORT_BG_GEN.load(Ordering::Acquire) != bg_gen {
                break;
            }
            tokio::time::sleep(Duration::from_millis(180)).await;
        }
    });
}

async fn recover_single_manga_cover(
    app: &AppHandle,
    state: &AppState,
    target: &MissingCoverRecoveryTarget,
) {
    let Ok(client) = state.url_manga_client() else {
        return;
    };
    let cancel = mangacore::CancellationToken::new();
    let Ok((html, final_url)) = mangacore::url_manga::fetch_html_with_url(
        &client,
        target.series_url.as_str(),
        target.series_url.as_str(),
        &cancel,
    )
    .await
    else {
        return;
    };
    let candidates =
        mangacore::url_manga::meta::extract_cover_candidates_from_html(&html, &final_url);
    let http = state.registry.http();
    let opts = mangacore::ImageFetchOptions {
        priority: mangacore::RequestPriority::Background,
        max_retries: Some(1),
        timeout: Some(std::time::Duration::from_secs(8)),
    };
    for raw_cand in candidates.into_iter().take(4) {
        let Ok(cover_url) = Url::parse(raw_cand.trim()) else {
            continue;
        };
        if mangacore::http::validate_public_http_url(&cover_url).is_err() {
            continue;
        }
        let Ok(fetched) = http
            .fetch_image_with_options(&cover_url, Some(&final_url), opts)
            .await
        else {
            continue;
        };
        if fetched.bytes.is_empty() || mangacore::inspect_image_bytes(&fetched.bytes).is_err() {
            continue;
        }
        let cover_str = cover_url.as_str();
        let cache_key = crate::cache::ImageCache::key_for_url(cover_str);
        let _ = state
            .images
            .put_cover(
                &cache_key,
                &fetched.bytes,
                &fetched.content_type,
                crate::cache::image::CacheEntryMeta {
                    site: target.site.as_deref(),
                    manga_id: Some(target.manga_id),
                    is_cover: true,
                    chapter_url: None,
                },
            )
            .await;
        if state
            .db
            .update_manga_recovered_cover(target.manga_id, cover_str, Some(cover_str))
            .await
            .is_ok()
        {
            let token = crate::image_proxy::encode_cover_token(
                cover_str,
                final_url.as_str(),
                Some(target.manga_id),
                target.site.as_deref(),
                &state.proxy_key,
            );
            let _ = app.emit(
                crate::services::cover_engine::EVENT_COVERS_UPDATED,
                crate::services::cover_engine::CoverUpdatedEvent {
                    manga_id: target.manga_id,
                    cover_token: Some(token),
                    pending: false,
                },
            );
        }
        break;
    }
}

pub(crate) async fn discard_temp_backup_file(app: &AppHandle, raw_path: &str) {
    let candidate = PathBuf::from(raw_path);
    let Ok(cache_dir) = app.path().app_cache_dir() else {
        return;
    };
    let Ok(canon_cache) = tokio::fs::canonicalize(&cache_dir).await else {
        return;
    };
    let Ok(canon_file) = tokio::fs::canonicalize(&candidate).await else {
        return;
    };
    if canon_file.starts_with(&canon_cache)
        && canon_file
            .file_name()
            .and_then(|n| n.to_str())
            .is_some_and(|n| n.starts_with("rtmaga_import_"))
    {
        let _ = tokio::fs::remove_file(&canon_file).await;
    }
}

#[cfg(test)]
pub(crate) async fn export_backup_bytes_from_db(
    db: &Database,
    device_name: &str,
    selection: BackupBlockSelection,
) -> Result<Vec<u8>, AppError> {
    let payload = build_payload_from_db(db, device_name, selection, None).await?;
    let (bytes, _) = encode_backup(&payload)?;
    Ok(bytes)
}

#[cfg(test)]
pub(crate) async fn import_backup_bytes_into_db(
    db: &Database,
    bytes: &[u8],
    mode: BackupImportMode,
) -> Result<BackupImportReport, AppError> {
    let decoded = decode_backup(bytes)?;
    apply_backup_to_db(db, &decoded, mode, None).await
}

#[cfg(test)]
mod tests {
    use mangacore::{ChapterRef, Manga, SiteId};
    use url::Url;

    use super::*;
    use crate::repo::sources::{SourcePlacement, UpsertSavedSource};

    fn mk_chapter(url: &str, name: &str, num: f32) -> ChapterRef {
        ChapterRef::simple(
            Url::parse(url).expect("valid test url"),
            name.to_owned(),
            Some(num),
        )
    }

    fn mk_test_series() -> Manga {
        Manga::minimal(
            Url::parse("https://example.com/series/starlight").expect("valid url"),
            SiteId::generic("example.com"),
            "Starlight Chronicle".to_owned(),
            Some(Url::parse("https://cdn.example.com/starlight-cover.jpg").expect("valid cover")),
            vec![
                mk_chapter(
                    "https://example.com/series/starlight/ch-1",
                    "Chapter 1",
                    1.0,
                ),
                mk_chapter(
                    "https://example.com/series/starlight/ch-2",
                    "Chapter 2",
                    2.0,
                ),
                mk_chapter(
                    "https://example.com/series/starlight/ch-3",
                    "Chapter 3",
                    3.0,
                ),
            ],
        )
    }

    async fn seed_source_backup_db(series: &Manga) -> Database {
        let db_src = Database::open_in_memory().await.expect("open src db");
        let src_manga_id = db_src.upsert_manga(series).await.expect("upsert src manga");
        db_src
            .mark_chapter_read(src_manga_id, "https://example.com/series/starlight/ch-1")
            .await
            .expect("mark ch1 read");
        db_src
            .save_history(
                src_manga_id,
                "https://example.com/series/starlight/ch-2",
                "Chapter 2",
                0.65,
                14,
            )
            .await
            .expect("save src history");
        assert!(
            db_src
                .toggle_bookmark(src_manga_id)
                .await
                .expect("bookmark"),
            "source manga should be bookmarked"
        );

        let mut sensitive_settings = Settings::default();
        sensitive_settings.proxy.default_proxy.username = Some("secret-user".to_owned());
        sensitive_settings.proxy.default_proxy.password = Some("top-secret-pass".to_owned());
        sensitive_settings.doh.custom_profile_id = Some("acct-12345".to_owned());
        db_src
            .save_settings(&sensitive_settings)
            .await
            .expect("save sensitive settings");

        let _ = db_src
            .upsert_discovered_source(&UpsertSavedSource {
                source_key: "example.com",
                display_name: "Example Comics",
                base_url: "https://example.com",
                source_kind: "universal_heuristic",
                parser_ref: None,
                search_template: None,
                icon_url: None,
                detected_adult: false,
                placement: SourcePlacement::Auto,
                prefer_new_name: true,
                filter_schema: None,
            })
            .await
            .expect("upsert source");
        db_src
    }

    async fn seed_target_backup_db(series: &Manga) -> (Database, i64) {
        let db_dst = Database::open_in_memory().await.expect("open dst db");
        let dst_manga_id = db_dst.upsert_manga(series).await.expect("upsert dst manga");
        db_dst
            .mark_chapter_read(dst_manga_id, "https://example.com/series/starlight/ch-3")
            .await
            .expect("mark ch3 read locally");
        db_dst
            .save_history(
                dst_manga_id,
                "https://example.com/series/starlight/ch-2",
                "Chapter 2",
                0.20,
                4,
            )
            .await
            .expect("save dst history");
        (db_dst, dst_manga_id)
    }

    async fn assert_tampered_import_leaves_db_untouched(
        db_dst: &Database,
        dst_manga_id: i64,
        bytes: &[u8],
    ) {
        let mut tampered = bytes.to_vec();
        let tamper_idx = RTMAGA_HEADER_LEN + (tampered.len() - RTMAGA_HEADER_LEN) / 2;
        tampered[tamper_idx] ^= 0x80;

        let err = import_backup_bytes_into_db(db_dst, &tampered, BackupImportMode::SmartMerge)
            .await
            .expect_err("tampered backup must be rejected before DB mutation");
        assert!(
            matches!(err, AppError::CorruptedData { .. }),
            "tampered checksum must yield CorruptedData, got {err:?}"
        );

        let chaps = db_dst
            .list_chapters(dst_manga_id)
            .await
            .expect("list chaps");
        assert_eq!(chaps[0].read, 0, "ch-1 must remain unread");
        assert_eq!(chaps[2].read, 1, "ch-3 must remain read");
        let hist = db_dst
            .get_history_for_manga(dst_manga_id)
            .await
            .expect("get hist")
            .expect("history exists");
        assert_eq!(hist.page_index, 4, "page_index must stay 4");
        assert!(
            !db_dst
                .is_bookmarked(dst_manga_id)
                .await
                .expect("bookmark check"),
            "bookmark must remain false after rejected tamper"
        );
    }

    #[tokio::test]
    async fn export_tamper_fails_without_db_mutation_and_smart_merge_preserves_lww() {
        let series = mk_test_series();
        let db_src = seed_source_backup_db(&series).await;

        let bytes =
            export_backup_bytes_from_db(&db_src, "DesktopRig", BackupBlockSelection::default())
                .await
                .expect("export backup bytes");

        let decoded = decode_backup(&bytes).expect("decode exported backup");
        assert_eq!(decoded.payload.manga.len(), 1, "must export 1 manga");
        assert_eq!(
            decoded.payload.manga[0].chapters.len(),
            2,
            "delta storage must export ONLY interacted chapters (ch-1 read + ch-2 in-progress)"
        );
        let prefs_json = &decoded
            .payload
            .prefs
            .as_ref()
            .expect("prefs block must exist")
            .settings_json;
        assert!(
            !prefs_json.contains("secret-user")
                && !prefs_json.contains("top-secret-pass")
                && !prefs_json.contains("acct-12345"),
            "exported prefs must strip all auth credentials and account IDs"
        );

        let (db_dst, dst_manga_id) = seed_target_backup_db(&series).await;
        assert_tampered_import_leaves_db_untouched(&db_dst, dst_manga_id, &bytes).await;

        let report = import_backup_bytes_into_db(&db_dst, &bytes, BackupImportMode::SmartMerge)
            .await
            .expect("valid Smart Merge must succeed");
        assert_eq!(report.merged_manga, 1, "existing manga must merge by key");
        assert_eq!(report.added_manga, 0, "must not duplicate existing manga");
        assert_eq!(report.restored_bookmarks, 1, "bookmark must be unioned");
        assert_eq!(report.restored_trackers, 1, "saved source must be restored");
        assert!(report.restored_prefs, "sanitized prefs must be restored");

        let chaps_merged = db_dst
            .list_chapters(dst_manga_id)
            .await
            .expect("list merged chaps");
        assert_eq!(chaps_merged[0].read, 1, "ch-1 isRead false || true");
        assert_eq!(chaps_merged[2].read, 1, "ch-3 isRead true || false");
        let hist_merged = db_dst
            .get_history_for_manga(dst_manga_id)
            .await
            .expect("hist merged")
            .expect("hist exists");
        assert_eq!(hist_merged.page_index, 14, "max(4, 14) == 14");
        assert!(
            db_dst.is_bookmarked(dst_manga_id).await.expect("bm merged"),
            "bookmark union"
        );

        db_dst
            .save_history(
                dst_manga_id,
                "https://example.com/series/starlight/ch-2",
                "Chapter 2",
                0.90,
                22,
            )
            .await
            .expect("advance local page to 22");
        let _ = import_backup_bytes_into_db(&db_dst, &bytes, BackupImportMode::SmartMerge)
            .await
            .expect("second Smart Merge must succeed");
        let hist_second = db_dst
            .get_history_for_manga(dst_manga_id)
            .await
            .expect("hist second")
            .expect("hist exists");
        assert_eq!(hist_second.page_index, 22, "max(22, 14) == 22");
    }

    #[tokio::test]
    async fn detected_layout_round_trips_through_rtmaga_backup() {
        let series = mk_test_series();
        let db_src = seed_source_backup_db(&series).await;
        let src_row = db_src
            .get_manga_by_id(1)
            .await
            .expect("query src")
            .expect("src manga exists");
        db_src
            .set_manga_detected_layout(src_row.id, Some("manga"))
            .await
            .expect("set manga detected_layout");

        let bytes =
            export_backup_bytes_from_db(&db_src, "LayoutRig", BackupBlockSelection::default())
                .await
                .expect("export with detected_layout");

        let db_fresh = Database::open_in_memory().await.expect("open fresh db");
        let report = import_backup_bytes_into_db(&db_fresh, &bytes, BackupImportMode::Overwrite)
            .await
            .expect("import into fresh db");
        assert_eq!(report.added_manga, 1, "one manga must be added");
        let restored = db_fresh
            .get_manga_by_id(1)
            .await
            .expect("query restored")
            .expect("restored manga exists");
        assert_eq!(
            restored.detected_layout.as_deref(),
            Some("manga"),
            "detected_layout='manga' must round-trip through .rtmaga backup"
        );
        assert_eq!(
            restored.detected_webtoon, 0,
            "detected_webtoon must remain 0 when detected_layout='manga'"
        );
    }

    #[tokio::test]
    async fn fail_fast_streaming_preview_and_temp_file_guard_cleanup_work() {
        let series = mk_test_series();
        let db_src = seed_source_backup_db(&series).await;
        let payload =
            build_payload_from_db(&db_src, "AtomicRig", BackupBlockSelection::default(), None)
                .await
                .expect("build payload");
        let (bytes, _) = encode_backup(&payload).expect("encode backup");

        let dir =
            std::env::temp_dir().join(format!("rtmaga_failfast_backup_{}", rand::random::<u64>()));
        std::fs::create_dir_all(&dir).expect("create temp dir");

        let valid_path = dir.join("valid.rtmaga");
        let (_comp, _uncomp, written_size) =
            write_backup_atomically_to_path(&valid_path, &payload).expect("atomic write succeeds");
        assert!(written_size > 24, "written backup must exceed 24B header");
        let leftover_tmps: Vec<_> = std::fs::read_dir(&dir)
            .expect("read dir")
            .filter_map(Result::ok)
            .filter(|e| e.file_name().to_string_lossy().contains(".tmp."))
            .collect();
        assert!(
            leftover_tmps.is_empty(),
            "atomic backup write must leave no temp files behind"
        );

        let preview = preview_rtmaga_file(valid_path, None, BackupFileOrigin::UserFile)
            .await
            .expect("valid streaming preview must succeed");
        assert_eq!(preview.manga_count, 1, "preview must report 1 manga");

        let trunc_temp = dir.join("rtmaga_import_truncated.rtmaga");
        std::fs::write(&trunc_temp, &bytes[..bytes.len() - 4]).expect("write truncated temp");
        let trunc_err =
            preview_rtmaga_file(trunc_temp.clone(), None, BackupFileOrigin::TempStaging)
                .await
                .expect_err("truncated temp backup must fail");
        assert!(
            matches!(trunc_err, AppError::CorruptedData { .. }),
            "truncated payload must yield CorruptedData, got {trunc_err:?}"
        );
        assert!(
            !trunc_temp.exists(),
            "TempFileGuard must unlink failed truncated temp file after dropping handle"
        );

        let mut corrupt = bytes;
        let last_idx = corrupt.len() - 1;
        corrupt[last_idx] ^= 0xFF;
        let corrupt_temp = dir.join("rtmaga_import_corrupt.rtmaga");
        std::fs::write(&corrupt_temp, &corrupt).expect("write corrupt temp");
        let crc_err =
            preview_rtmaga_file(corrupt_temp.clone(), None, BackupFileOrigin::TempStaging)
                .await
                .expect_err("corrupt CRC32 temp backup must fail");
        assert!(
            matches!(crc_err, AppError::CorruptedData { .. }),
            "CRC mismatch must yield CorruptedData, got {crc_err:?}"
        );
        assert!(
            !corrupt_temp.exists(),
            "TempFileGuard must unlink corrupt temp file immediately"
        );

        let panic_temp = dir.join("panic_cleanup.rtmaga.tmp");
        let panic_path_clone = panic_temp.clone();
        let unwind = std::panic::catch_unwind(move || {
            let _guard = TempFileGuard::new(panic_path_clone.clone());
            let mut file = File::create(&panic_path_clone).expect("create temp file");
            file.write_all(b"partial backup bytes")
                .expect("write partial bytes");
            panic!("simulated write failure panic");
        });
        assert!(unwind.is_err(), "simulated panic must unwind");
        assert!(
            !panic_temp.exists(),
            "TempFileGuard must close open handle first and delete partial temp file on panic"
        );

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[tokio::test]
    async fn export_excludes_learned_profiles_filter_schemas_logs_cache_and_credentials() {
        let db = Database::open_in_memory().await.expect("open in-memory db");
        let now = crate::repo::now_unix_secs();

        sqlx::query(
            "INSERT INTO saved_source
                (source_key, display_name, base_url, source_kind, parser_ref, search_template,
                 filter_schema_json, is_enabled, is_supplemental, manual_visibility, created_at, updated_at)
             VALUES ('family:legacy', 'Demo Source', 'https://demo.example.com', 'legacy_kind', 'legacy_parser',
                     'https://demo.example.com/search?q={query}', '{\"tags\":[\"action\"]}', 1, 0, 0, ?, ?)",
        )
        .bind(now)
        .bind(now)
        .execute(db.pool())
        .await
        .expect("insert saved source with learned fields");

        sqlx::query(
            "INSERT INTO site_profiles
                (host, strategy, selectors_json, lazy_attrs_json, headers_json, referer_policy,
                 api_template, confidence, max_in_flight, stale, relearn_attempts, cooldown_until,
                 consecutive_failures, created_at, updated_at, last_used_at, winning_layer)
             VALUES ('demo.example.com', 'html', '{\"mangaTitle\":\"h1.secret-sel\"}', '[]', '{}',
                     'page', '{\"detail\":null}', 0.95, 4, 0, 0, 0, 0, ?, ?, ?, 'l1_static_html')",
        )
        .bind(now)
        .bind(now)
        .bind(now)
        .execute(db.pool())
        .await
        .expect("insert site_profile");

        sqlx::query(
            "INSERT INTO diagnostic_log (created_at, level, category, message, failed_url)
             VALUES (?, 'error', 'network', 'secret_diag_marker', 'https://demo.example.com/secret?token=abc')",
        )
        .bind(now)
        .execute(db.pool())
        .await
        .expect("insert diagnostic_log");

        sqlx::query(
            "INSERT INTO image_cache (key, content_type, size, last_access)
             VALUES ('cache-secret-key', 'image/png', 1024, ?)",
        )
        .bind(now)
        .execute(db.pool())
        .await
        .expect("insert image_cache");

        let mut settings = Settings::default();
        settings.proxy.default_proxy.username = Some("secret_proxy_user".to_owned());
        settings.proxy.default_proxy.password = Some("secret_proxy_pass".to_owned());
        db.save_settings(&settings).await.expect("save settings");

        let payload =
            build_payload_from_db(&db, "TestDevice", BackupBlockSelection::default(), None)
                .await
                .expect("build backup payload");
        let serialized = serde_json::to_string(&payload).expect("serialize backup payload");

        assert_eq!(payload.trackers.len(), 1, "one user source exported");
        let tr = &payload.trackers[0];
        assert_eq!(
            tr.source_key, "host:demo.example.com",
            "exported key must normalize legacy family prefix to host:<bare>"
        );
        assert!(
            tr.source_kind.is_empty(),
            "source_kind must not be exported"
        );
        assert!(tr.parser_ref.is_none(), "parser_ref must not be exported");
        assert!(
            tr.search_template.is_none(),
            "search_template must not be exported"
        );
        for forbidden in [
            "secret-sel",
            "l1_static_html",
            "legacy_kind",
            "legacy_parser",
            "search?q={query}",
            "secret_diag_marker",
            "cache-secret-key",
            "secret_proxy_user",
            "secret_proxy_pass",
        ] {
            assert!(
                !serialized.contains(forbidden),
                "backup payload must never contain learned/secret token `{forbidden}`"
            );
        }
    }

    #[tokio::test]
    async fn import_handles_legacy_backup_and_discards_learned_source_fields() {
        let db = Database::open_in_memory().await.expect("open in-memory db");
        let payload = RtmagaPayload {
            meta: BackupMeta {
                app_version: "4.1.0".to_owned(),
                device_name: "LegacyPhone".to_owned(),
                exported_at_ms: 1_700_000_000_000,
                blocks_mask: crate::services::rtmaga_codec::BLOCK_TRACKERS,
            },
            dict: crate::services::rtmaga_codec::BackupDict::default(),
            manga: Vec::new(),
            trackers: vec![BackupTrackerEntry {
                source_key: "family:legacy_group".to_owned(),
                display_name: "Legacy Source".to_owned(),
                base_url: "https://www.legacy-mock.example.org".to_owned(),
                source_kind: "legacy_unknown_kind".to_owned(),
                parser_ref: Some("legacy_parser_id".to_owned()),
                search_template: Some("https://www.legacy-mock.example.org/s?q={query}".to_owned()),
                icon_url: None,
                is_enabled: true,
                is_supplemental: false,
                manual_visibility: false,
            }],
            prefs: None,
        };

        let mut encoded = Vec::new();
        crate::services::rtmaga_codec::write_encoded_to(&payload, &mut encoded)
            .expect("encode legacy backup");
        let mut cursor = std::io::Cursor::new(encoded);
        let decoded = crate::services::rtmaga_codec::decode_backup_from_reader(&mut cursor)
            .expect("decode legacy backup");

        let report = apply_backup_to_db(&db, &decoded, BackupImportMode::SmartMerge, None)
            .await
            .expect("import legacy backup");
        assert_eq!(report.restored_trackers, 1, "legacy tracker must restore");

        let rows = db
            .list_saved_sources(crate::repo::sources::VisibilityFilter::All)
            .await
            .expect("list restored sources");
        assert_eq!(rows.len(), 1, "one restored source row");
        assert_eq!(
            rows[0].source_key, "host:legacy-mock.example.org",
            "legacy family key must normalize to canonical host:<bare>"
        );
        assert_eq!(
            rows[0].source_kind, "unknown",
            "restored source_kind must reset to unknown for runtime re-learning"
        );
        assert!(rows[0].parser_ref.is_none(), "parser_ref must be discarded");
        assert!(
            rows[0].search_template.is_none(),
            "search_template must be discarded"
        );
    }

    #[tokio::test]
    async fn offline_manga_cover_round_trips_via_source_cover_url_and_replaces_blank_cover() {
        let src_db = Database::open_in_memory().await.expect("open source db");
        let remote_cover = "https://cdn.example.org/covers/hero-01.webp";
        let series_url = "https://reader.example.org/series/hero-01";
        src_db
            .upsert_offline_manga(
                series_url,
                "generic:reader.example.org",
                "Hero 01",
                Some("offline-manga://hero_01/cover.webp"),
                &[],
                &crate::repo::manga::OfflineMangaDetails {
                    alt_titles: &[],
                    description: None,
                    ratings_json: None,
                    source_cover_url: Some(remote_cover),
                },
                "hero_01",
                "none",
                &[],
            )
            .await
            .expect("seed offline manga");

        let bytes =
            export_backup_bytes_from_db(&src_db, "OfflineRig", BackupBlockSelection::default())
                .await
                .expect("export backup");

        let dst_db = Database::open_in_memory().await.expect("open dest db");
        dst_db
            .upsert_offline_manga(
                series_url,
                "generic:reader.example.org",
                "Hero 01",
                Some("   "),
                &[],
                &crate::repo::manga::OfflineMangaDetails::default(),
                "hero_01",
                "none",
                &[],
            )
            .await
            .expect("seed blank cover row");

        let report = import_backup_bytes_into_db(&dst_db, &bytes, BackupImportMode::SmartMerge)
            .await
            .expect("import backup");
        assert_eq!(report.merged_manga, 1);

        let restored = dst_db
            .find_manga_by_url(series_url)
            .await
            .expect("query restored")
            .expect("manga exists");
        assert_eq!(restored.cover_url.as_deref(), Some(remote_cover));
        assert_eq!(restored.source_cover_url.as_deref(), Some(remote_cover));
    }

    #[tokio::test]
    async fn duplicate_second_import_is_idempotent_in_smart_merge_and_overwrite() {
        let series = mk_test_series();
        let db_src = seed_source_backup_db(&series).await;
        sqlx::query(
            "UPDATE manga SET external_ratings_json = ?, alt_titles_json = ?, age_rating = ? WHERE id = 1",
        )
        .bind(r#"[{"source":"AniList","score":8.8,"url":"https://anilist.co/manga/42"}]"#)
        .bind(r#"["Starlight Alt"]"#)
        .bind("16+")
        .execute(db_src.pool())
        .await
        .expect("seed ratings and alt titles");

        let bytes =
            export_backup_bytes_from_db(&db_src, "DupTestDevice", BackupBlockSelection::default())
                .await
                .expect("export backup");

        let db_dst = Database::open_in_memory().await.expect("open dst db");
        let first = import_backup_bytes_into_db(&db_dst, &bytes, BackupImportMode::SmartMerge)
            .await
            .expect("first smart merge must succeed");
        assert_eq!(first.added_manga, 1, "first import adds 1 manga");
        assert_eq!(first.merged_manga, 0, "first import merges 0");
        assert_eq!(
            first.restored_bookmarks, 1,
            "first import restores 1 bookmark"
        );
        assert_eq!(
            first.merged_chapters, 2,
            "first import inserts 2 interacted chapters"
        );

        let after_first = db_dst
            .find_manga_by_url("https://example.com/series/starlight")
            .await
            .expect("query manga")
            .expect("manga exists");
        assert_eq!(
            after_first.external_ratings_json.as_deref(),
            Some(r#"[{"source":"AniList","score":8.8,"url":"https://anilist.co/manga/42"}]"#),
            "external_ratings_json must round-trip"
        );
        assert_eq!(
            after_first.alt_titles_json.as_deref(),
            Some(r#"["Starlight Alt"]"#),
            "alt_titles must round-trip"
        );
        assert_eq!(after_first.age_rating.as_deref(), Some("16+"));

        let second = import_backup_bytes_into_db(&db_dst, &bytes, BackupImportMode::SmartMerge)
            .await
            .expect("second identical smart merge must succeed cleanly");
        assert_eq!(
            second.added_manga, 0,
            "second import must not duplicate manga"
        );
        assert_eq!(
            second.merged_manga, 1,
            "second import matches existing manga"
        );
        assert_eq!(
            second.merged_chapters, 0,
            "second import has zero chapter state changes"
        );
        assert_eq!(
            second.restored_bookmarks, 0,
            "second import does not double-count bookmark"
        );

        let manga_count: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM manga")
            .fetch_one(db_dst.pool())
            .await
            .expect("count manga");
        let chapter_count: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM chapter")
            .fetch_one(db_dst.pool())
            .await
            .expect("count chapters");
        let source_count: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM saved_source")
            .fetch_one(db_dst.pool())
            .await
            .expect("count sources");
        assert_eq!(manga_count, 1, "exactly 1 manga row after duplicate import");
        assert_eq!(
            chapter_count, 2,
            "exactly 2 chapter rows after duplicate import"
        );
        assert_eq!(
            source_count, 1,
            "exactly 1 saved_source row after duplicate import"
        );

        let ov1 = import_backup_bytes_into_db(&db_dst, &bytes, BackupImportMode::Overwrite)
            .await
            .expect("first overwrite must succeed");
        let ov2 = import_backup_bytes_into_db(&db_dst, &bytes, BackupImportMode::Overwrite)
            .await
            .expect("second overwrite of same file must succeed");
        assert_eq!(ov1.added_manga, 1);
        assert_eq!(ov2.added_manga, 1);
        let manga_count_ov: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM manga")
            .fetch_one(db_dst.pool())
            .await
            .expect("count manga after overwrite");
        assert_eq!(manga_count_ov, 1, "overwrite keeps clean single row");
    }

    fn mk_collision_edge_payload() -> RtmagaPayload {
        let mut interner = DictInterner::new();
        let si = interner.intern_source("generic:example.com");
        RtmagaPayload {
            meta: BackupMeta {
                app_version: "1.0.0".to_owned(),
                device_name: "EdgeDevice".to_owned(),
                exported_at_ms: 1_764_220_800_000,
                blocks_mask: BLOCK_MANGA | BLOCK_TRACKERS,
            },
            dict: interner.finish(),
            manga: vec![BackupMangaEntry {
                source_idx: si,
                url: "https://EXAMPLE.COM/series/alpha".to_owned(),
                canonical_url: None,
                source_id: None,
                title: "Alpha".to_owned(),
                cover_url: Some("https://cdn.example.com/alpha.webp".to_owned()),
                latest_chapter_url: None,
                latest_chapter_name: None,
                bookmarked: true,
                bookmarked_at_ms: Some(1_764_220_000_000),
                hidden: false,
                reader_mode_override: None,
                reader_settings_json: None,
                detected_webtoon: false,
                detected_layout: None,
                genre_indices: vec![],
                tag_indices: vec![],
                authors: vec![],
                artists: vec![],
                alt_titles: vec![],
                original_title: None,
                available_languages: vec![],
                age_rating: None,
                scanlation_group: None,
                external_ratings_json: None,
                description: None,
                status: None,
                language: None,
                created_at_ms: None,
                chapters: vec![],
                history: Some(BackupHistoryPointer {
                    chapter_key: "https://example.com/series/alpha/ch-2".to_owned(),
                    chapter_name: "Chapter 2".to_owned(),
                    scroll_ratio: 0.5,
                    last_page_read: 9,
                    last_read_at_ms: 1_764_220_800_000,
                }),
            }],
            trackers: vec![
                BackupTrackerEntry {
                    source_key: "host:example.com".to_owned(),
                    display_name: "Example Updated".to_owned(),
                    base_url: "https://example.com/".to_owned(),
                    source_kind: String::new(),
                    parser_ref: None,
                    search_template: None,
                    icon_url: None,
                    is_enabled: true,
                    is_supplemental: false,
                    manual_visibility: false,
                },
                BackupTrackerEntry {
                    source_key: "host:example.com".to_owned(),
                    display_name: "Duplicate Tracker".to_owned(),
                    base_url: "https://example.com".to_owned(),
                    source_kind: String::new(),
                    parser_ref: None,
                    search_template: None,
                    icon_url: None,
                    is_enabled: true,
                    is_supplemental: false,
                    manual_visibility: false,
                },
            ],
            prefs: None,
        }
    }

    #[tokio::test]
    async fn import_handles_saved_source_base_url_collision_and_www_url_variants() {
        let db = Database::open_in_memory().await.expect("open db");
        let now = crate::repo::now_unix_secs();

        sqlx::query(
            "INSERT INTO saved_source
                (source_key, display_name, base_url, source_kind, is_enabled,
                 is_supplemental, manual_visibility, created_at, updated_at)
             VALUES ('legacy_custom_key', 'Old Example', 'https://example.com', 'unknown', 1, 0, 0, ?, ?)",
        )
        .bind(now)
        .bind(now)
        .execute(db.pool())
        .await
        .expect("seed conflicting base_url with different source_key");

        let local_series = Manga::minimal(
            Url::parse("https://www.example.com/series/alpha/").expect("valid url"),
            SiteId::generic("www.example.com"),
            "Alpha".to_owned(),
            None,
            vec![mk_chapter(
                "https://www.example.com/series/alpha/ch-1",
                "Ch 1",
                1.0,
            )],
        );
        let _ = db
            .upsert_manga(&local_series)
            .await
            .expect("seed local manga");

        let payload = mk_collision_edge_payload();
        let (bytes, _) = encode_backup(&payload).expect("encode edge payload");
        let report = import_backup_bytes_into_db(&db, &bytes, BackupImportMode::SmartMerge)
            .await
            .expect("import must resolve base_url conflict and www/case URL variants");
        assert_eq!(
            report.added_manga, 0,
            "www/case variant must merge into existing manga"
        );
        assert_eq!(report.merged_manga, 1, "existing manga matched");
        assert_eq!(
            report.restored_trackers, 1,
            "duplicate tracker collapsed to 1"
        );

        let manga_count: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM manga")
            .fetch_one(db.pool())
            .await
            .expect("count manga");
        let source_count: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM saved_source")
            .fetch_one(db.pool())
            .await
            .expect("count sources");
        let hist_ch_exists: Option<i64> = sqlx::query_scalar(
            "SELECT 1 FROM chapter WHERE url = 'https://example.com/series/alpha/ch-2' LIMIT 1",
        )
        .fetch_optional(db.pool())
        .await
        .expect("check history chapter row");
        assert_eq!(manga_count, 1, "no duplicate manga");
        assert_eq!(source_count, 1, "no duplicate saved_source");
        assert!(
            hist_ch_exists.is_some(),
            "history pointer without delta chapters entry must still materialize chapter row"
        );
    }
}
