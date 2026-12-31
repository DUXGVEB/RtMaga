use sqlx::FromRow;

use crate::error::AppError;
use crate::repo::{Database, now_unix_secs};

#[derive(Debug, Clone, FromRow)]
pub(crate) struct UrlExtensionHistoryRow {
    pub id: i64,
    pub label: String,
    pub input_url: String,
    pub resolved_index_url: String,
    pub format_kind: String,
    pub etag: Option<String>,
    pub sources_json: String,
    pub last_fetched_at: i64,
}

#[derive(Debug, Clone, FromRow)]
pub(crate) struct UrlExtensionHistorySummaryRow {
    pub id: i64,
    pub label: String,
    pub input_url: String,
    pub resolved_index_url: String,
    pub format_kind: String,
    pub source_count: i64,
    pub last_fetched_at: i64,
    pub created_at: i64,
}

#[derive(Debug, Clone)]
pub(crate) struct UpsertUrlExtensionHistory<'a> {
    pub label: &'a str,
    pub input_url: &'a str,
    pub resolved_index_url: &'a str,
    pub format_kind: &'a str,
    pub etag: Option<&'a str>,
    pub source_count: i64,
    pub sources_json: &'a str,
}

impl Database {
    pub(crate) async fn list_url_extension_history(
        &self,
    ) -> Result<Vec<UrlExtensionHistorySummaryRow>, AppError> {
        sqlx::query_as::<_, UrlExtensionHistorySummaryRow>(
            "SELECT id, label, input_url, resolved_index_url, format_kind, source_count, last_fetched_at, created_at
             FROM url_extension_history
             ORDER BY last_fetched_at DESC, id DESC",
        )
        .fetch_all(self.pool())
        .await
        .map_err(AppError::from)
    }

    pub(crate) async fn get_url_extension_history_by_id(
        &self,
        id: i64,
    ) -> Result<Option<UrlExtensionHistoryRow>, AppError> {
        sqlx::query_as::<_, UrlExtensionHistoryRow>(
            "SELECT id, label, input_url, resolved_index_url, format_kind, etag, sources_json, last_fetched_at
             FROM url_extension_history
             WHERE id = ?",
        )
        .bind(id)
        .fetch_optional(self.pool())
        .await
        .map_err(AppError::from)
    }

    pub(crate) async fn get_url_extension_history_by_input_url(
        &self,
        input_url: &str,
    ) -> Result<Option<UrlExtensionHistoryRow>, AppError> {
        sqlx::query_as::<_, UrlExtensionHistoryRow>(
            "SELECT id, label, input_url, resolved_index_url, format_kind, etag, sources_json, last_fetched_at
             FROM url_extension_history
             WHERE input_url = ?",
        )
        .bind(input_url)
        .fetch_optional(self.pool())
        .await
        .map_err(AppError::from)
    }

    pub(crate) async fn upsert_url_extension_history(
        &self,
        input: &UpsertUrlExtensionHistory<'_>,
    ) -> Result<UrlExtensionHistoryRow, AppError> {
        let now = now_unix_secs();
        sqlx::query(
            "INSERT INTO url_extension_history
                (label, input_url, resolved_index_url, format_kind, etag, source_count, sources_json, last_fetched_at, created_at)
             VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?)
             ON CONFLICT(input_url) DO UPDATE SET
                label = excluded.label,
                resolved_index_url = excluded.resolved_index_url,
                format_kind = excluded.format_kind,
                etag = excluded.etag,
                source_count = excluded.source_count,
                sources_json = excluded.sources_json,
                last_fetched_at = excluded.last_fetched_at",
        )
        .bind(input.label)
        .bind(input.input_url)
        .bind(input.resolved_index_url)
        .bind(input.format_kind)
        .bind(input.etag)
        .bind(input.source_count)
        .bind(input.sources_json)
        .bind(now)
        .bind(now)
        .execute(self.pool())
        .await?;

        self.get_url_extension_history_by_input_url(input.input_url)
            .await?
            .ok_or_else(|| AppError::Db {
                message: "url_extension_history row missing after upsert".to_owned(),
            })
    }

    pub(crate) async fn touch_url_extension_history_fetched(
        &self,
        id: i64,
        etag: Option<&str>,
    ) -> Result<Option<UrlExtensionHistoryRow>, AppError> {
        let now = now_unix_secs();
        let res = sqlx::query(
            "UPDATE url_extension_history
             SET last_fetched_at = ?, etag = COALESCE(?, etag)
             WHERE id = ?",
        )
        .bind(now)
        .bind(etag)
        .bind(id)
        .execute(self.pool())
        .await?;

        if res.rows_affected() == 0 {
            return Ok(None);
        }
        self.get_url_extension_history_by_id(id).await
    }

    pub(crate) async fn delete_url_extension_history(&self, id: i64) -> Result<bool, AppError> {
        let res = sqlx::query("DELETE FROM url_extension_history WHERE id = ?")
            .bind(id)
            .execute(self.pool())
            .await?;
        Ok(res.rows_affected() > 0)
    }
}
