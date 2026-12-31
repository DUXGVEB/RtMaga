use mangacore::engine_tune::{DomainEngineRule, EngineKind, StoppedEngine, normalize_rule_domain};
use mangacore::log_domain_str;
use tracing::warn;

use crate::error::AppError;
use crate::repo::{Database, now_unix_secs};

impl Database {
    pub(crate) async fn load_domain_engine_rule(
        &self,
        raw_domain: &str,
        kind: EngineKind,
    ) -> Result<Option<DomainEngineRule>, AppError> {
        let domain = normalize_rule_domain(raw_domain);
        if domain.is_empty() {
            return Ok(None);
        }
        let row: Option<(String, String)> = sqlx::query_as(
            "SELECT rule_json, checksum FROM domain_extraction_rules WHERE domain = ?1 AND kind = ?2",
        )
        .bind(&domain)
        .bind(kind.as_storage_str())
        .fetch_optional(&self.pool)
        .await?;

        let Some((rule_json, stored_checksum)) = row else {
            return Ok(None);
        };

        let parsed = serde_json::from_str::<DomainEngineRule>(&rule_json);
        match parsed {
            Ok(rule) if rule.compute_checksum() == stored_checksum && rule.kind == kind => {
                Ok(Some(rule))
            }
            _ => {
                warn!(
                    host = %log_domain_str(&domain),
                    kind = kind.as_storage_str(),
                    "corrupted domain extraction rule detected; falling back to default engine"
                );
                let _ = sqlx::query(
                    "DELETE FROM domain_extraction_rules WHERE domain = ?1 AND kind = ?2",
                )
                .bind(&domain)
                .bind(kind.as_storage_str())
                .execute(&self.pool)
                .await;
                Ok(None)
            }
        }
    }

    pub(crate) async fn save_domain_engine_rule_atomic(
        &self,
        rule: &DomainEngineRule,
    ) -> Result<(), AppError> {
        let domain = normalize_rule_domain(&rule.domain);
        if domain.is_empty() {
            return Err(AppError::InvalidUrl {
                message: "domain is empty".to_owned(),
            });
        }
        let mut normalized = rule.clone();
        normalized.domain = domain.clone();
        normalized.updated_at = now_unix_secs();
        let rule_json = serde_json::to_string(&normalized).map_err(|e| AppError::Internal {
            message: format!("failed to serialize domain rule: {e}"),
        })?;
        let checksum = normalized.compute_checksum();

        let mut tx = self.pool.begin().await?;
        sqlx::query(
            "INSERT INTO domain_extraction_rules (domain, kind, rule_json, checksum, updated_at)
             VALUES (?1, ?2, ?3, ?4, ?5)
             ON CONFLICT(domain, kind) DO UPDATE SET
               rule_json = excluded.rule_json,
               checksum = excluded.checksum,
               updated_at = excluded.updated_at",
        )
        .bind(&domain)
        .bind(normalized.kind.as_storage_str())
        .bind(&rule_json)
        .bind(&checksum)
        .bind(normalized.updated_at)
        .execute(&mut *tx)
        .await?;
        tx.commit().await?;
        Ok(())
    }

    pub(crate) async fn record_engine_tune_journal_start(
        &self,
        task_id: i64,
        raw_domain: &str,
        kind: EngineKind,
        action: &str,
        temp_dir: &str,
    ) -> Result<(), AppError> {
        let domain = normalize_rule_domain(raw_domain);
        let now = now_unix_secs();
        sqlx::query(
            "INSERT OR REPLACE INTO engine_tune_journal (task_id, domain, kind, action, state, temp_dir, updated_at)
             VALUES (?1, ?2, ?3, ?4, 'running', ?5, ?6)",
        )
        .bind(task_id)
        .bind(&domain)
        .bind(kind.as_storage_str())
        .bind(action)
        .bind(temp_dir)
        .bind(now)
        .execute(&self.pool)
        .await?;
        Ok(())
    }

    pub(crate) async fn finish_engine_tune_journal(
        &self,
        task_id: i64,
        state: &str,
    ) -> Result<(), AppError> {
        let now = now_unix_secs();
        sqlx::query(
            "UPDATE engine_tune_journal SET state = ?1, updated_at = ?2 WHERE task_id = ?3",
        )
        .bind(state)
        .bind(now)
        .bind(task_id)
        .execute(&self.pool)
        .await?;
        Ok(())
    }

    pub(crate) async fn recover_interrupted_engine_tune_tasks(
        &self,
    ) -> Result<Vec<Option<String>>, AppError> {
        let rows: Vec<(Option<String>,)> =
            sqlx::query_as("SELECT temp_dir FROM engine_tune_journal WHERE state = 'running'")
                .fetch_all(&self.pool)
                .await?;

        if rows.is_empty() {
            return Ok(Vec::new());
        }
        let now = now_unix_secs();
        let mut tx = self.pool.begin().await?;
        sqlx::query(
            "UPDATE engine_tune_journal SET state = 'interrupted', updated_at = ?1 WHERE state = 'running'",
        )
        .bind(now)
        .execute(&mut *tx)
        .await?;
        tx.commit().await?;

        Ok(rows.into_iter().map(|(temp_dir,)| temp_dir).collect())
    }

    pub(crate) async fn load_manga_pinned_engine(
        &self,
        manga_id: i64,
        kind: EngineKind,
    ) -> Result<Option<StoppedEngine>, AppError> {
        if !matches!(kind, EngineKind::Manga | EngineKind::Chapter) {
            return Ok(None);
        }
        let row: Option<(String,)> = sqlx::query_as(
            "SELECT stopped_engine FROM manga_pinned_engines WHERE manga_id = ?1 AND kind = ?2 LIMIT 1",
        )
        .bind(manga_id)
        .bind(kind.as_storage_str())
        .fetch_optional(&self.pool)
        .await?;
        Ok(row.map(|(code,)| StoppedEngine::from_code(&code, kind)))
    }

    pub(crate) async fn save_manga_pinned_engine_atomic(
        &self,
        manga_id: i64,
        kind: EngineKind,
        stopped_engine: StoppedEngine,
    ) -> Result<(), AppError> {
        if !matches!(kind, EngineKind::Manga | EngineKind::Chapter) {
            return Err(AppError::Internal {
                message: "unsupported_kind".to_owned(),
            });
        }
        let now = now_unix_secs();
        let mut tx = self.pool.begin().await?;
        sqlx::query(
            "INSERT INTO manga_pinned_engines (manga_id, kind, stopped_engine, updated_at)
             VALUES (?1, ?2, ?3, ?4)
             ON CONFLICT(manga_id, kind) DO UPDATE SET
               stopped_engine = excluded.stopped_engine,
               updated_at = excluded.updated_at",
        )
        .bind(manga_id)
        .bind(kind.as_storage_str())
        .bind(stopped_engine.as_str())
        .bind(now)
        .execute(&mut *tx)
        .await?;
        tx.commit().await?;
        Ok(())
    }

    pub(crate) async fn delete_manga_pinned_engine(
        &self,
        manga_id: i64,
        kind: EngineKind,
    ) -> Result<bool, AppError> {
        if !matches!(kind, EngineKind::Manga | EngineKind::Chapter) {
            return Ok(false);
        }
        let res = sqlx::query("DELETE FROM manga_pinned_engines WHERE manga_id = ?1 AND kind = ?2")
            .bind(manga_id)
            .bind(kind.as_storage_str())
            .execute(&self.pool)
            .await?;
        Ok(res.rows_affected() > 0)
    }
}

#[cfg(test)]
mod tests {
    use mangacore::engine_tune::{EngineKind, StoppedEngine};
    use mangacore::{ChapterRef, Manga, SiteId};
    use url::Url;

    use crate::repo::Database;

    #[tokio::test]
    async fn manga_pinned_engines_are_scoped_per_manga_and_kind_and_restored_on_delete() {
        let db = Database::open_in_memory().await.expect("db");
        let m1 = Manga::minimal(
            Url::parse("https://example.invalid/manga/alpha").expect("url"),
            SiteId::generic("example.invalid"),
            "Alpha".to_owned(),
            None,
            vec![ChapterRef::simple(
                Url::parse("https://example.invalid/manga/alpha/ch-1").expect("url"),
                "Ch 1".to_owned(),
                Some(1.0),
            )],
        );
        let m2 = Manga::minimal(
            Url::parse("https://example.invalid/manga/beta").expect("url"),
            SiteId::generic("example.invalid"),
            "Beta".to_owned(),
            None,
            vec![ChapterRef::simple(
                Url::parse("https://example.invalid/manga/beta/ch-1").expect("url"),
                "Ch 1".to_owned(),
                Some(1.0),
            )],
        );
        let id1 = db.upsert_manga(&m1).await.expect("m1");
        let id2 = db.upsert_manga(&m2).await.expect("m2");

        db.save_manga_pinned_engine_atomic(id1, EngineKind::Manga, StoppedEngine::MangaWebViewDom)
            .await
            .expect("pin m1 manga");
        db.save_manga_pinned_engine_atomic(
            id1,
            EngineKind::Chapter,
            StoppedEngine::ChapterWebViewDom,
        )
        .await
        .expect("pin m1 chapter");

        assert_eq!(
            db.load_manga_pinned_engine(id1, EngineKind::Manga)
                .await
                .expect("load m1 manga"),
            Some(StoppedEngine::MangaWebViewDom)
        );
        assert_eq!(
            db.load_manga_pinned_engine(id2, EngineKind::Manga)
                .await
                .expect("load m2 manga"),
            None,
            "pin on manga 1 must not leak to manga 2 on same domain"
        );
        assert_eq!(
            db.load_manga_pinned_engine(id1, EngineKind::Chapter)
                .await
                .expect("load m1 chapter"),
            Some(StoppedEngine::ChapterWebViewDom)
        );

        assert!(
            db.delete_manga_pinned_engine(id1, EngineKind::Manga)
                .await
                .expect("unpin m1 manga")
        );
        assert_eq!(
            db.load_manga_pinned_engine(id1, EngineKind::Manga)
                .await
                .expect("load m1 manga after undo"),
            None
        );
        assert_eq!(
            db.load_manga_pinned_engine(id1, EngineKind::Chapter)
                .await
                .expect("chapter pin must stay intact"),
            Some(StoppedEngine::ChapterWebViewDom)
        );
    }
}
