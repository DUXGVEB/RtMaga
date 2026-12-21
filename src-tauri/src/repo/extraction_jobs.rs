use mangacore::pipeline::{ExtractionJobKind, ExtractionJobState, ExtractionJobSummary};
use sqlx::FromRow;

use crate::error::AppError;
use crate::repo::{Database, now_unix_secs};

#[derive(Debug, Clone, FromRow)]
pub(crate) struct ExtractionJobRow {
    pub job_id: String,
    pub chapter_key: String,
    pub manga_id: i64,
    pub chapter_url: String,
    pub manga_title: String,
    pub chapter_name: String,
    pub kind: String,
    pub state: String,
    pub is_canvas: i64,
    pub pages_saved: i64,
    pub pages_total: Option<i64>,
    pub notify_on_done: i64,
    pub error_code: Option<String>,
    pub status_detail: Option<String>,
    pub created_at: i64,
    pub updated_at: i64,
}

impl ExtractionJobRow {
    pub(crate) fn to_summary(&self) -> ExtractionJobSummary {
        ExtractionJobSummary {
            job_id: self.job_id.clone(),
            chapter_key: self.chapter_key.clone(),
            manga_id: self.manga_id,
            manga_title: self.manga_title.clone(),
            chapter_name: self.chapter_name.clone(),
            kind: ExtractionJobKind::from_db_str(&self.kind),
            state: ExtractionJobState::from_db_str(&self.state),
            is_canvas: self.is_canvas != 0,
            pages_saved: u32::try_from(self.pages_saved.max(0)).unwrap_or(0),
            pages_total: self.pages_total.and_then(|v| u32::try_from(v.max(0)).ok()),
            notify_on_done: self.notify_on_done != 0,
            error_code: self.error_code.clone(),
            status_hint: self.status_detail.clone(),
            created_at: self.created_at,
            updated_at: self.updated_at,
        }
    }
}

#[derive(Debug, Clone)]
pub(crate) struct NewExtractionJob<'a> {
    pub job_id: &'a str,
    pub chapter_key: &'a str,
    pub manga_id: i64,
    pub chapter_url: &'a str,
    pub manga_title: &'a str,
    pub chapter_name: &'a str,
    pub kind: ExtractionJobKind,
}

impl Database {
    pub(crate) async fn insert_extraction_job(
        &self,
        job: &NewExtractionJob<'_>,
    ) -> Result<ExtractionJobRow, AppError> {
        let now = now_unix_secs();
        sqlx::query(
            "INSERT INTO extraction_job
                (job_id, chapter_key, manga_id, chapter_url, manga_title, chapter_name, kind, state,
                 is_canvas, pages_saved, pages_total, notify_on_done, error_code, status_detail, created_at, updated_at)
             VALUES (?, ?, ?, ?, ?, ?, ?, 'queued', 0, 0, NULL, 0, NULL, NULL, ?, ?)",
        )
        .bind(job.job_id)
        .bind(job.chapter_key)
        .bind(job.manga_id)
        .bind(job.chapter_url)
        .bind(job.manga_title)
        .bind(job.chapter_name)
        .bind(job.kind.as_db_str())
        .bind(now)
        .bind(now)
        .execute(self.pool())
        .await?;

        Ok(ExtractionJobRow {
            job_id: job.job_id.to_owned(),
            chapter_key: job.chapter_key.to_owned(),
            manga_id: job.manga_id,
            chapter_url: job.chapter_url.to_owned(),
            manga_title: job.manga_title.to_owned(),
            chapter_name: job.chapter_name.to_owned(),
            kind: job.kind.as_db_str().to_owned(),
            state: ExtractionJobState::Queued.as_db_str().to_owned(),
            is_canvas: 0,
            pages_saved: 0,
            pages_total: None,
            notify_on_done: 0,
            error_code: None,
            status_detail: None,
            created_at: now,
            updated_at: now,
        })
    }

    pub(crate) async fn get_extraction_job(
        &self,
        job_id: &str,
    ) -> Result<Option<ExtractionJobRow>, AppError> {
        let row = sqlx::query_as::<_, ExtractionJobRow>(
            "SELECT * FROM extraction_job WHERE job_id = ? LIMIT 1",
        )
        .bind(job_id)
        .fetch_optional(self.pool())
        .await?;
        Ok(row)
    }

    pub(crate) async fn get_latest_extraction_job_for_chapter(
        &self,
        chapter_key: &str,
    ) -> Result<Option<ExtractionJobRow>, AppError> {
        let row = sqlx::query_as::<_, ExtractionJobRow>(
            "SELECT * FROM extraction_job WHERE chapter_key = ? ORDER BY updated_at DESC, created_at DESC LIMIT 1",
        )
        .bind(chapter_key)
        .fetch_optional(self.pool())
        .await?;
        Ok(row)
    }

    pub(crate) async fn list_active_extraction_jobs(
        &self,
    ) -> Result<Vec<ExtractionJobRow>, AppError> {
        let rows = sqlx::query_as::<_, ExtractionJobRow>(
            "SELECT * FROM extraction_job
             WHERE state IN ('queued', 'running', 'paused')
             ORDER BY CASE WHEN kind = 'explicit' THEN 0 ELSE 1 END, created_at ASC",
        )
        .fetch_all(self.pool())
        .await?;
        Ok(rows)
    }

    pub(crate) async fn update_extraction_job_kind(
        &self,
        job_id: &str,
        kind: ExtractionJobKind,
    ) -> Result<(), AppError> {
        sqlx::query("UPDATE extraction_job SET kind = ?, updated_at = ? WHERE job_id = ?")
            .bind(kind.as_db_str())
            .bind(now_unix_secs())
            .bind(job_id)
            .execute(self.pool())
            .await?;
        Ok(())
    }

    pub(crate) async fn update_extraction_job_state(
        &self,
        job_id: &str,
        state: ExtractionJobState,
        error_code: Option<&str>,
        status_detail: Option<&str>,
    ) -> Result<(), AppError> {
        sqlx::query(
            "UPDATE extraction_job
             SET state = ?, error_code = ?, status_detail = ?, updated_at = ?
             WHERE job_id = ?",
        )
        .bind(state.as_db_str())
        .bind(error_code)
        .bind(status_detail)
        .bind(now_unix_secs())
        .bind(job_id)
        .execute(self.pool())
        .await?;
        Ok(())
    }

    pub(crate) async fn update_extraction_job_progress(
        &self,
        job_id: &str,
        is_canvas: i64,
        pages_saved: u32,
        pages_total: Option<u32>,
        status_detail: Option<&str>,
    ) -> Result<(), AppError> {
        sqlx::query(
            "UPDATE extraction_job
             SET is_canvas = MAX(is_canvas, ?),
                 pages_saved = MAX(pages_saved, ?),
                 pages_total = CASE
                     WHEN ? IS NULL THEN pages_total
                     WHEN pages_total IS NULL THEN ?
                     ELSE MAX(pages_total, ?)
                 END,
                 status_detail = ?,
                 updated_at = ?
             WHERE job_id = ?",
        )
        .bind(is_canvas)
        .bind(i64::from(pages_saved))
        .bind(pages_total.map(i64::from))
        .bind(pages_total.map(i64::from))
        .bind(pages_total.map(i64::from))
        .bind(status_detail)
        .bind(now_unix_secs())
        .bind(job_id)
        .execute(self.pool())
        .await?;
        Ok(())
    }

    pub(crate) async fn set_extraction_job_notify_on_done(
        &self,
        job_id: &str,
        notify_flag: i64,
    ) -> Result<(), AppError> {
        sqlx::query(
            "UPDATE extraction_job SET notify_on_done = ?, updated_at = ? WHERE job_id = ?",
        )
        .bind(notify_flag)
        .bind(now_unix_secs())
        .bind(job_id)
        .execute(self.pool())
        .await?;
        Ok(())
    }

    pub(crate) async fn mark_leftover_jobs_interrupted(
        &self,
    ) -> Result<Vec<ExtractionJobRow>, AppError> {
        let rows = self.list_active_extraction_jobs().await?;
        if rows.is_empty() {
            return Ok(Vec::new());
        }
        let now = now_unix_secs();
        sqlx::query(
            "UPDATE extraction_job
             SET state = 'interrupted',
                 error_code = 'app_restarted',
                 status_detail = 'Interrupted, tap to retry',
                 updated_at = ?
             WHERE state IN ('queued', 'running', 'paused')",
        )
        .bind(now)
        .execute(self.pool())
        .await?;
        Ok(rows)
    }
}
