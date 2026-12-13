// Copyright (c) 2025-2026 RtMaga (DUXGVEB). Source-available, not Open Source.
// See LICENSE and COPYRIGHT.md in the repository root for permitted uses and restrictions.

//! SQLite persistence for user-marked fallback sources (`source_fallback`, exported in `.rtmaga`)
//! and lazy content-signal mirror suggestions (`mirror_suggestion`, excluded from export/sync).

use serde::Serialize;

use crate::error::AppError;
use crate::repo::{Database, now_unix_secs};

/// User-marked fallback source link persisted in `source_fallback` (A11).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, sqlx::FromRow)]
#[serde(rename_all = "camelCase")]
pub(crate) struct SourceFallbackRow {
    pub source_key: String,
    pub fallback_source_key: String,
    pub created_at: i64,
}

/// Computed mirror suggestion awaiting user confirmation in `mirror_suggestion` (A11, 12.5).
#[derive(Debug, Clone, PartialEq, Serialize, sqlx::FromRow)]
#[serde(rename_all = "camelCase")]
pub(crate) struct MirrorSuggestionRow {
    pub source_a: String,
    pub source_b: String,
    pub score: f64,
    pub signals_json: String,
    pub status: String,
    pub updated_at: i64,
}

fn canonical_pair(a: &str, b: &str) -> (String, String) {
    let na = a.trim().to_ascii_lowercase();
    let nb = b.trim().to_ascii_lowercase();
    if na <= nb { (na, nb) } else { (nb, na) }
}

impl Database {
    /// Lists user-marked fallback sources, optionally filtered by primary `source_key`.
    pub(crate) async fn list_source_fallbacks(
        &self,
        source_key: Option<&str>,
    ) -> Result<Vec<SourceFallbackRow>, AppError> {
        let rows = if let Some(sk) = source_key.map(str::trim).filter(|s| !s.is_empty()) {
            sqlx::query_as::<_, SourceFallbackRow>(
                "SELECT source_key, fallback_source_key, created_at
                 FROM source_fallback
                 WHERE source_key = ?
                 ORDER BY created_at DESC",
            )
            .bind(sk)
            .fetch_all(self.pool())
            .await?
        } else {
            sqlx::query_as::<_, SourceFallbackRow>(
                "SELECT source_key, fallback_source_key, created_at
                 FROM source_fallback
                 ORDER BY source_key ASC, created_at DESC",
            )
            .fetch_all(self.pool())
            .await?
        };
        Ok(rows)
    }

    /// Marks `fallback_source_key` as a user-confirmed fallback for `source_key`.
    pub(crate) async fn set_source_fallback(
        &self,
        source_key: &str,
        fallback_source_key: &str,
    ) -> Result<(), AppError> {
        let primary = source_key.trim();
        let fallback = fallback_source_key.trim();
        if primary.is_empty() || fallback.is_empty() || primary.eq_ignore_ascii_case(fallback) {
            return Err(AppError::InvalidUrl {
                message: "primary and fallback source keys must be distinct non-empty keys"
                    .to_owned(),
            });
        }
        let now = now_unix_secs();
        sqlx::query(
            "INSERT INTO source_fallback (source_key, fallback_source_key, created_at)
             VALUES (?, ?, ?)
             ON CONFLICT(source_key, fallback_source_key) DO UPDATE SET created_at = excluded.created_at",
        )
        .bind(primary)
        .bind(fallback)
        .bind(now)
        .execute(self.pool())
        .await?;
        Ok(())
    }

    /// Removes a user-marked fallback link.
    pub(crate) async fn remove_source_fallback(
        &self,
        source_key: &str,
        fallback_source_key: &str,
    ) -> Result<u64, AppError> {
        let res = sqlx::query(
            "DELETE FROM source_fallback WHERE source_key = ? AND fallback_source_key = ?",
        )
        .bind(source_key.trim())
        .bind(fallback_source_key.trim())
        .execute(self.pool())
        .await?;
        Ok(res.rows_affected())
    }

    /// Lists pending mirror suggestions ordered by descending content similarity score.
    pub(crate) async fn list_pending_mirror_suggestions(
        &self,
    ) -> Result<Vec<MirrorSuggestionRow>, AppError> {
        let rows = sqlx::query_as::<_, MirrorSuggestionRow>(
            "SELECT source_a, source_b, score, signals_json, status, updated_at
             FROM mirror_suggestion
             WHERE status = 'pending'
             ORDER BY score DESC, updated_at DESC",
        )
        .fetch_all(self.pool())
        .await?;
        Ok(rows)
    }

    /// Stores or refreshes a computed mirror suggestion unless the user already dismissed it.
    #[cfg_attr(
        not(test),
        expect(
            dead_code,
            reason = "invoked by lazy mirror evaluator when comparing saved source catalogs"
        )
    )]
    pub(crate) async fn upsert_mirror_suggestion(
        &self,
        source_a: &str,
        source_b: &str,
        score: f64,
        signals_json: &str,
    ) -> Result<(), AppError> {
        let (a, b) = canonical_pair(source_a, source_b);
        if a.is_empty() || b.is_empty() || a == b {
            return Ok(());
        }
        let now = now_unix_secs();
        sqlx::query(
            "INSERT INTO mirror_suggestion (source_a, source_b, score, signals_json, status, updated_at)
             VALUES (?, ?, ?, ?, 'pending', ?)
             ON CONFLICT(source_a, source_b) DO UPDATE SET
               score = excluded.score,
               signals_json = excluded.signals_json,
               updated_at = excluded.updated_at
             WHERE mirror_suggestion.status != 'dismissed'",
        )
        .bind(a)
        .bind(b)
        .bind(score)
        .bind(signals_json)
        .bind(now)
        .execute(self.pool())
        .await?;
        Ok(())
    }

    /// Confirms a mirror suggestion (marks `accepted` and records bidirectional `source_fallback`
    /// entries — never auto-merges or rewrites URLs silently).
    pub(crate) async fn confirm_mirror_suggestion(
        &self,
        source_a: &str,
        source_b: &str,
    ) -> Result<(), AppError> {
        let (a, b) = canonical_pair(source_a, source_b);
        let now = now_unix_secs();
        sqlx::query(
            "UPDATE mirror_suggestion SET status = 'accepted', updated_at = ?
             WHERE source_a = ? AND source_b = ?",
        )
        .bind(now)
        .bind(&a)
        .bind(&b)
        .execute(self.pool())
        .await?;
        self.set_source_fallback(&a, &b).await?;
        self.set_source_fallback(&b, &a).await?;
        Ok(())
    }

    /// Dismisses a mirror suggestion so it is not surfaced again.
    pub(crate) async fn dismiss_mirror_suggestion(
        &self,
        source_a: &str,
        source_b: &str,
    ) -> Result<(), AppError> {
        let (a, b) = canonical_pair(source_a, source_b);
        let now = now_unix_secs();
        sqlx::query(
            "UPDATE mirror_suggestion SET status = 'dismissed', updated_at = ?
             WHERE source_a = ? AND source_b = ?",
        )
        .bind(now)
        .bind(&a)
        .bind(&b)
        .execute(self.pool())
        .await?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn mirror_suggestion_confirm_creates_fallbacks_and_dismiss_persists() {
        let db = Database::open_in_memory().await.expect("in-memory db");
        db.upsert_mirror_suggestion(
            "host:a.example.invalid",
            "host:b.example.invalid",
            0.91,
            "{}",
        )
        .await
        .expect("upsert");
        let pending = db.list_pending_mirror_suggestions().await.expect("list");
        assert_eq!(pending.len(), 1);
        db.confirm_mirror_suggestion("host:a.example.invalid", "host:b.example.invalid")
            .await
            .expect("confirm");
        let fallbacks = db
            .list_source_fallbacks(Some("host:a.example.invalid"))
            .await
            .expect("fb");
        assert_eq!(fallbacks.len(), 1);
        assert_eq!(fallbacks[0].fallback_source_key, "host:b.example.invalid");

        db.upsert_mirror_suggestion(
            "host:c.example.invalid",
            "host:d.example.invalid",
            0.85,
            "{}",
        )
        .await
        .expect("upsert 2");
        db.dismiss_mirror_suggestion("host:c.example.invalid", "host:d.example.invalid")
            .await
            .expect("dismiss");
        db.upsert_mirror_suggestion(
            "host:c.example.invalid",
            "host:d.example.invalid",
            0.99,
            "{}",
        )
        .await
        .expect("re-upsert dismissed");
        let still_pending = db.list_pending_mirror_suggestions().await.expect("list 2");
        assert!(
            still_pending.is_empty(),
            "dismissed suggestion must not resurface"
        );
    }
}
