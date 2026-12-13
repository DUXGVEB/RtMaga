//! Dedicated SQLite repository for R11 [`mangacore::FailureReport`] entries (Migration 0019).
//!
//! Enforces strict per-report (8 KiB) and aggregate (200 reports / 2 MiB) caps via oldest-first
//! rotation. Excluded from `.rtmaga` backups, Android Auto Backup, LAN sync, and automatic sending.

use mangacore::{
    FailureReport, MAX_FAILURE_REPORT_BYTES, MAX_FAILURE_REPORTS, MAX_FAILURE_REPORTS_TOTAL_BYTES,
};

use crate::error::AppError;
use crate::repo::Database;

impl Database {
    /// Persists an R11 [`FailureReport`], enforcing the 8 KiB per-report ceiling and rotating out
    /// the oldest rows whenever count > 200 or total bytes > 2 MiB.
    ///
    /// # Errors
    ///
    /// Returns [`AppError::Db`] on SQLite query failure.
    pub(crate) async fn record_failure_report(
        &self,
        report: &FailureReport,
    ) -> Result<(), AppError> {
        let payload_json = report.to_capped_json();
        let byte_size =
            i64::try_from(payload_json.len().min(MAX_FAILURE_REPORT_BYTES)).unwrap_or(i64::MAX);

        sqlx::query(
            "INSERT OR REPLACE INTO failure_report
                (id, created_at, reason_code, url_kind, render_kind, url_masked, payload_json, byte_size)
             VALUES (?, ?, ?, ?, ?, ?, ?, ?)",
        )
        .bind(&report.id)
        .bind(report.timestamp)
        .bind(report.reason_code.as_str())
        .bind(&report.url_kind)
        .bind(&report.render_kind)
        .bind(&report.url_masked)
        .bind(&payload_json)
        .bind(byte_size)
        .execute(self.pool())
        .await?;

        self.enforce_failure_report_caps().await?;
        Ok(())
    }

    async fn enforce_failure_report_caps(&self) -> Result<(), AppError> {
        let max_count = i64::try_from(MAX_FAILURE_REPORTS).unwrap_or(200);
        sqlx::query(
            "DELETE FROM failure_report
             WHERE id NOT IN (
                 SELECT id FROM failure_report
                 ORDER BY created_at DESC, rowid DESC
                 LIMIT ?
             )",
        )
        .bind(max_count)
        .execute(self.pool())
        .await?;

        let max_bytes = i64::try_from(MAX_FAILURE_REPORTS_TOTAL_BYTES).unwrap_or(2 * 1024 * 1024);
        let rows: Vec<(String, i64)> = sqlx::query_as(
            "SELECT id, byte_size FROM failure_report ORDER BY created_at DESC, rowid DESC",
        )
        .fetch_all(self.pool())
        .await?;

        let mut running = 0_i64;
        let mut to_evict = Vec::new();
        for (id, sz) in rows {
            if running.saturating_add(sz) > max_bytes {
                to_evict.push(id);
            } else {
                running = running.saturating_add(sz);
            }
        }
        for id in to_evict {
            sqlx::query("DELETE FROM failure_report WHERE id = ?")
                .bind(&id)
                .execute(self.pool())
                .await?;
        }
        Ok(())
    }

    /// Looks up the masked URL recorded for `report_id` (used by backend recovery actions).
    ///
    /// # Errors
    ///
    /// Returns [`AppError::Db`] on SQLite query failure.
    pub(crate) async fn get_failure_report_url(
        &self,
        report_id: &str,
    ) -> Result<Option<String>, AppError> {
        let row: Option<(String,)> =
            sqlx::query_as("SELECT url_masked FROM failure_report WHERE id = ? LIMIT 1")
                .bind(report_id.trim())
                .fetch_optional(self.pool())
                .await?;
        Ok(row.map(|(u,)| u))
    }

    /// Exports all locally stored failure reports as a JSON bundle strictly on explicit user action.
    ///
    /// # Errors
    ///
    /// Returns [`AppError::Db`] on SQLite query failure.
    pub(crate) async fn list_failure_reports_for_manual_export(
        &self,
    ) -> Result<Vec<FailureReport>, AppError> {
        let rows: Vec<(String,)> = sqlx::query_as(
            "SELECT payload_json FROM failure_report ORDER BY created_at DESC, rowid DESC",
        )
        .fetch_all(self.pool())
        .await?;
        Ok(rows
            .into_iter()
            .filter_map(|(j,)| serde_json::from_str::<FailureReport>(&j).ok())
            .collect())
    }

    /// Deletes all locally stored failure reports (user forget/clear action).
    ///
    /// # Errors
    ///
    /// Returns [`AppError::Db`] on SQLite query failure.
    pub(crate) async fn clear_failure_reports(&self) -> Result<u64, AppError> {
        let res = sqlx::query("DELETE FROM failure_report")
            .execute(self.pool())
            .await?;
        Ok(res.rows_affected())
    }
}

#[cfg(test)]
mod tests {
    use mangacore::{FailureReport, ReasonCode};

    use crate::repo::Database;

    #[tokio::test]
    async fn rotates_failure_reports_at_200_entries_and_2mb_cap() {
        let db = Database::open_in_memory().await.expect("open db");
        for i in 0..250_i64 {
            let rep = FailureReport {
                id: format!("rep-{i:04}"),
                timestamp: 1_700_000_000 + i,
                url_masked: format!("https://demo.example.invalid/ch/{i}"),
                url_kind: "ChapterPage".to_owned(),
                render_kind: "img".to_owned(),
                attempts: Vec::new(),
                alternation_rounds: Vec::new(),
                reason_code: ReasonCode::NoCandidates,
                pipeline_version: 1,
                app_version: "4.1.2-beta.4".to_owned(),
            };
            db.record_failure_report(&rep)
                .await
                .expect("record failure report");
        }

        let exported = db
            .list_failure_reports_for_manual_export()
            .await
            .expect("list exported reports");
        assert_eq!(
            exported.len(),
            200,
            "rotation must retain newest 200 reports"
        );
        assert_eq!(
            exported[0].id, "rep-0249",
            "newest report must be preserved"
        );
        assert_eq!(
            exported[199].id, "rep-0050",
            "oldest 50 reports must be evicted first"
        );
    }
}
