//! Hidden SQLite-backed [`mangacore::RecipeStore`] (R10, UP12, Migration 0018).
//!
//! Strictly `pub(crate)` — never exposed to Tauri IPC commands, frontend DTOs, backups, or LAN sync.

use async_trait::async_trait;
use mangacore::{
    AdaptiveLayer, PIPELINE_VERSION, RECIPE_DELETE_FAILURE_THRESHOLD, Recipe, RecipeRenderKind,
    RecipeStore, RecipeUrlKind, ScrapeError, normalize_host_scope, registrable_domain,
    template_matches_url,
};
use sqlx::FromRow;
use url::Url;

use crate::repo::Database;

#[derive(Debug, Clone, FromRow)]
struct RecipeRow {
    id: String,
    domain: String,
    host_scope: String,
    url_kind: String,
    url_template: String,
    winning_layer: String,
    render_kind: String,
    adapter_id: Option<String>,
    rules_blob: Vec<u8>,
    probes_blob: Vec<u8>,
    confidence: f64,
    sample_count: i64,
    created_at: i64,
    last_verified_at: i64,
    consecutive_failures: i64,
    inherited: i64,
    pipeline_version: i64,
}

impl RecipeRow {
    fn into_recipe(self) -> Option<Recipe> {
        let url_kind = RecipeUrlKind::from_storage_str(&self.url_kind)?;
        let winning_layer = AdaptiveLayer::from_storage_str(&self.winning_layer)
            .unwrap_or(AdaptiveLayer::L1StaticHtml);
        #[expect(
            clippy::as_conversions,
            clippy::cast_possible_truncation,
            reason = "confidence is clamped to 0.0..=1.0 before f64 -> f32 narrowing"
        )]
        let confidence = self.confidence.clamp(0.0, 1.0) as f32;

        Some(Recipe {
            id: self.id,
            domain: self.domain,
            host_scope: self.host_scope,
            url_kind,
            url_template: self.url_template,
            winning_layer,
            render_kind: RecipeRenderKind::from_storage_str(&self.render_kind),
            adapter_id: self.adapter_id,
            rules: Recipe::decode_rules_blob(&self.rules_blob),
            probes: Recipe::decode_probes_blob(&self.probes_blob),
            confidence,
            sample_count: u32::try_from(self.sample_count).unwrap_or(1),
            created_at: self.created_at,
            last_verified_at: self.last_verified_at,
            consecutive_failures: u32::try_from(self.consecutive_failures).unwrap_or(0),
            inherited: self.inherited != 0,
            pipeline_version: u32::try_from(self.pipeline_version).unwrap_or(1),
        })
    }
}

/// Persistent SQLite [`RecipeStore`] storing rules & probes as BLOBs in `recipe`.
#[derive(Debug, Clone)]
pub(crate) struct SqliteRecipeStore {
    db: Database,
}

impl SqliteRecipeStore {
    /// Creates a new [`SqliteRecipeStore`] over `db`.
    pub(crate) fn new(db: Database) -> Self {
        Self { db }
    }
}

fn db_err(err: &sqlx::Error) -> ScrapeError {
    ScrapeError::CorruptedData {
        detail: format!("recipe sqlite error: {err}"),
    }
}

#[async_trait]
impl RecipeStore for SqliteRecipeStore {
    async fn lookup_best(
        &self,
        url: &Url,
        url_kind: RecipeUrlKind,
    ) -> Result<Option<Recipe>, ScrapeError> {
        let scope = normalize_host_scope(url.host_str().unwrap_or(""));
        if scope.is_empty() {
            return Ok(None);
        }
        let rows: Vec<RecipeRow> = sqlx::query_as(
            "SELECT id, domain, host_scope, url_kind, url_template, winning_layer, render_kind,
                    adapter_id, rules_blob, probes_blob, confidence, sample_count, created_at,
                    last_verified_at, consecutive_failures, inherited, pipeline_version
             FROM recipe
             WHERE host_scope = ? AND url_kind = ?
             ORDER BY inherited ASC, confidence DESC, last_verified_at DESC",
        )
        .bind(&scope)
        .bind(url_kind.as_storage_str())
        .fetch_all(self.db.pool())
        .await
        .map_err(|e| db_err(&e))?;

        let mut best: Option<(u8, Recipe)> = None;
        for row in rows {
            let Some(r) = row.into_recipe() else {
                continue;
            };
            let tier = if r.url_template != "*" && template_matches_url(&r.url_template, url) {
                3_u8
            } else if r.url_template == "*" {
                2_u8
            } else {
                1_u8
            };
            let take = match best.as_ref() {
                None => true,
                Some((bt, br)) => {
                    tier > *bt
                        || (tier == *bt
                            && (!r.inherited && br.inherited || r.confidence > br.confidence))
                }
            };
            if take {
                best = Some((tier, r));
            }
        }
        Ok(best.map(|(_, r)| r))
    }

    async fn upsert(&self, recipe: &Recipe) -> Result<(), ScrapeError> {
        let rules_blob = recipe.encode_rules_blob()?;
        let probes_blob = recipe.encode_probes_blob()?;
        sqlx::query(
            "INSERT INTO recipe (
                id, domain, host_scope, url_kind, url_template, winning_layer, render_kind,
                adapter_id, rules_blob, probes_blob, confidence, sample_count, created_at,
                last_verified_at, consecutive_failures, inherited, pipeline_version
             ) VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?)
             ON CONFLICT(id) DO UPDATE SET
                winning_layer        = excluded.winning_layer,
                render_kind          = excluded.render_kind,
                adapter_id           = excluded.adapter_id,
                rules_blob           = excluded.rules_blob,
                probes_blob          = excluded.probes_blob,
                confidence           = excluded.confidence,
                sample_count         = excluded.sample_count,
                last_verified_at     = excluded.last_verified_at,
                consecutive_failures = excluded.consecutive_failures,
                inherited            = excluded.inherited,
                pipeline_version     = excluded.pipeline_version",
        )
        .bind(&recipe.id)
        .bind(&recipe.domain)
        .bind(&recipe.host_scope)
        .bind(recipe.url_kind.as_storage_str())
        .bind(&recipe.url_template)
        .bind(recipe.winning_layer.as_str())
        .bind(recipe.render_kind.as_storage_str())
        .bind(&recipe.adapter_id)
        .bind(&rules_blob)
        .bind(&probes_blob)
        .bind(f64::from(recipe.confidence.clamp(0.0, 1.0)))
        .bind(i64::from(recipe.sample_count))
        .bind(recipe.created_at)
        .bind(recipe.last_verified_at)
        .bind(i64::from(recipe.consecutive_failures))
        .bind(i64::from(recipe.inherited))
        .bind(i64::from(recipe.pipeline_version))
        .execute(self.db.pool())
        .await
        .map_err(|e| db_err(&e))?;
        Ok(())
    }

    async fn record_success(&self, recipe_id: &str, now_unix: i64) -> Result<(), ScrapeError> {
        sqlx::query(
            "UPDATE recipe
             SET consecutive_failures = 0,
                 inherited = 0,
                 sample_count = sample_count + 1,
                 last_verified_at = ?,
                 pipeline_version = ?,
                 confidence = MIN(1.0, confidence + 0.05)
             WHERE id = ?",
        )
        .bind(now_unix)
        .bind(i64::from(PIPELINE_VERSION))
        .bind(recipe_id)
        .execute(self.db.pool())
        .await
        .map_err(|e| db_err(&e))?;
        Ok(())
    }

    async fn record_failure_and_prune(
        &self,
        recipe_id: &str,
        _now_unix: i64,
    ) -> Result<bool, ScrapeError> {
        let updated: Option<(i64,)> = sqlx::query_as(
            "UPDATE recipe
             SET consecutive_failures = consecutive_failures + 1
             WHERE id = ?
             RETURNING consecutive_failures",
        )
        .bind(recipe_id)
        .fetch_optional(self.db.pool())
        .await
        .map_err(|e| db_err(&e))?;

        let Some((fails,)) = updated else {
            return Ok(false);
        };
        if fails >= i64::from(RECIPE_DELETE_FAILURE_THRESHOLD) {
            sqlx::query("DELETE FROM recipe WHERE id = ?")
                .bind(recipe_id)
                .execute(self.db.pool())
                .await
                .map_err(|e| db_err(&e))?;
            return Ok(true);
        }
        Ok(false)
    }

    async fn delete_for_domain(&self, domain: &str) -> Result<u64, ScrapeError> {
        let reg = registrable_domain(domain);
        let scope = normalize_host_scope(domain);
        let res = sqlx::query("DELETE FROM recipe WHERE domain = ? OR host_scope = ?")
            .bind(&reg)
            .bind(&scope)
            .execute(self.db.pool())
            .await
            .map_err(|e| db_err(&e))?;
        Ok(res.rows_affected())
    }

    async fn delete_all(&self) -> Result<u64, ScrapeError> {
        let res = sqlx::query("DELETE FROM recipe")
            .execute(self.db.pool())
            .await
            .map_err(|e| db_err(&e))?;
        Ok(res.rows_affected())
    }

    async fn list_for_domain(&self, domain: &str) -> Result<Vec<Recipe>, ScrapeError> {
        let reg = registrable_domain(domain);
        let scope = normalize_host_scope(domain);
        let rows: Vec<RecipeRow> = sqlx::query_as(
            "SELECT id, domain, host_scope, url_kind, url_template, winning_layer, render_kind,
                    adapter_id, rules_blob, probes_blob, confidence, sample_count, created_at,
                    last_verified_at, consecutive_failures, inherited, pipeline_version
             FROM recipe
             WHERE domain = ? OR host_scope = ?",
        )
        .bind(&reg)
        .bind(&scope)
        .fetch_all(self.db.pool())
        .await
        .map_err(|e| db_err(&e))?;
        Ok(rows
            .into_iter()
            .filter_map(RecipeRow::into_recipe)
            .collect())
    }
}
