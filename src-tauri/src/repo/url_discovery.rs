use sqlx::FromRow;

use crate::error::AppError;
use crate::repo::{Database, now_unix_secs};

const MAX_PROBE_CACHE_ROWS: i64 = 500;

#[derive(Debug, Clone, FromRow)]
pub(crate) struct UrlDiscoveryProbeRow {
    pub canonical_url: String,
    pub host: String,
    pub chapter_count: i64,
    pub effective_chapters: i64,
    pub chapter_count_estimated: i64,
    pub latest_chapter_label: Option<String>,
    pub canvas_status: String,
    pub probe_latency_ms: i64,
}

#[derive(Debug, Clone, FromRow)]
pub(crate) struct LocalLibraryDiscoveryRow {
    pub id: i64,
    pub url: String,
    pub canonical_url: Option<String>,
    pub title: String,
    pub site: String,
    pub cover_url: Option<String>,
    pub chapter_count: i64,
    pub latest_chapter_name: Option<String>,
}

#[derive(Debug, Clone)]
pub(crate) struct UpsertDiscoveryProbe<'a> {
    pub url_sha256: &'a str,
    pub canonical_url: &'a str,
    pub host: &'a str,
    pub chapter_count: u32,
    pub effective_chapters: u32,
    pub chapter_count_estimated: bool,
    pub latest_chapter_label: Option<&'a str>,
    pub canvas_status: &'a str,
    pub probe_latency_ms: u32,
    pub ttl_secs: i64,
}

impl Database {
    pub(crate) async fn get_url_discovery_probe(
        &self,
        url_sha256: &str,
    ) -> Result<Option<UrlDiscoveryProbeRow>, AppError> {
        let now = now_unix_secs();
        sqlx::query_as::<_, UrlDiscoveryProbeRow>(
            "SELECT canonical_url, host, chapter_count, effective_chapters,
                    chapter_count_estimated, latest_chapter_label, canvas_status,
                    probe_latency_ms
             FROM url_discovery_probe_cache
             WHERE url_sha256 = ? AND expires_at > ?
             LIMIT 1",
        )
        .bind(url_sha256)
        .bind(now)
        .fetch_optional(self.pool())
        .await
        .map_err(AppError::from)
    }

    pub(crate) async fn upsert_url_discovery_probe(
        &self,
        entry: &UpsertDiscoveryProbe<'_>,
    ) -> Result<(), AppError> {
        let now = now_unix_secs();
        let expires_at = now.saturating_add(entry.ttl_secs);
        sqlx::query(
            "INSERT INTO url_discovery_probe_cache
                (url_sha256, canonical_url, host, chapter_count, effective_chapters,
                 chapter_count_estimated, latest_chapter_label, canvas_status,
                 probe_latency_ms, expires_at, updated_at)
             VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?)
             ON CONFLICT(url_sha256) DO UPDATE SET
                canonical_url = excluded.canonical_url,
                host = excluded.host,
                chapter_count = excluded.chapter_count,
                effective_chapters = excluded.effective_chapters,
                chapter_count_estimated = excluded.chapter_count_estimated,
                latest_chapter_label = excluded.latest_chapter_label,
                canvas_status = excluded.canvas_status,
                probe_latency_ms = excluded.probe_latency_ms,
                expires_at = excluded.expires_at,
                updated_at = excluded.updated_at",
        )
        .bind(entry.url_sha256)
        .bind(entry.canonical_url)
        .bind(entry.host)
        .bind(i64::from(entry.chapter_count))
        .bind(i64::from(entry.effective_chapters))
        .bind(i64::from(u8::from(entry.chapter_count_estimated)))
        .bind(entry.latest_chapter_label)
        .bind(entry.canvas_status)
        .bind(i64::from(entry.probe_latency_ms))
        .bind(expires_at)
        .bind(now)
        .execute(self.pool())
        .await?;

        let _ = sqlx::query(
            "DELETE FROM url_discovery_probe_cache
             WHERE url_sha256 IN (
                SELECT url_sha256 FROM url_discovery_probe_cache
                ORDER BY updated_at DESC
                LIMIT -1 OFFSET ?
             )",
        )
        .bind(MAX_PROBE_CACHE_ROWS)
        .execute(self.pool())
        .await;

        Ok(())
    }

    pub(crate) async fn list_local_manga_for_discovery(
        &self,
    ) -> Result<Vec<LocalLibraryDiscoveryRow>, AppError> {
        sqlx::query_as::<_, LocalLibraryDiscoveryRow>(
            "SELECT m.id, m.url, m.canonical_url, m.title, m.site, m.cover_url,
                    COUNT(c.id) AS chapter_count,
                    (SELECT c2.name FROM chapter c2 WHERE c2.manga_id = m.id ORDER BY c2.idx DESC LIMIT 1) AS latest_chapter_name
             FROM manga m
             LEFT JOIN chapter c ON c.manga_id = m.id
             WHERE m.is_hidden = 0
             GROUP BY m.id
             ORDER BY m.updated_at DESC
             LIMIT 200",
        )
        .fetch_all(self.pool())
        .await
        .map_err(AppError::from)
    }
}
