//! SQLite repository operations for `saved_source` and `site_filter_cache`.

use mangacore::{SiteFilterSchema, merge_filter_schemas};
use serde::{Deserialize, Serialize};
use sqlx::FromRow;

use crate::error::AppError;
use crate::repo::{Database, now_unix_secs};

/// Controls which visibility bucket of saved sources to query.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
#[non_exhaustive]
pub(crate) enum VisibilityFilter {
    /// Standard sources displayed in the primary Sources screen (`is_supplemental = 0`).
    #[default]
    MainOnly,
    /// Discreet supplemental sources managed inside Settings (`is_supplemental = 1`).
    SupplementalOnly,
    /// All saved sources regardless of visibility bucket.
    All,
}

/// Controls automatic vs user-pinned visibility when onboarding or recording a source.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
#[non_exhaustive]
pub(crate) enum SourcePlacement {
    /// Classify from detected signals (`is_supplemental = 1` when adult signals appear),
    /// while respecting an existing `manual_visibility = 1` pin.
    #[default]
    Auto,
    /// Pin the source to the primary Sources view (`manual_visibility = 1`, `is_supplemental = 0`).
    ForceMain,
    /// Pin the source to Settings -> Supplemental Sources (`manual_visibility = 1`, `is_supplemental = 1`).
    ForceSupplemental,
}

/// Visibility patch action when manually editing a saved source.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
#[non_exhaustive]
pub(crate) enum VisibilityPatch {
    /// Leave visibility and manual pin untouched.
    #[default]
    Unchanged,
    /// Move into the primary Sources view and lock manual visibility.
    MoveToMain,
    /// Move into Settings -> Supplemental Sources and lock manual visibility.
    MoveToSupplemental,
}

/// Persisted record in `saved_source`.
#[derive(Debug, Clone, FromRow)]
pub(crate) struct SavedSourceRow {
    pub id: i64,
    pub source_key: String,
    pub display_name: String,
    pub base_url: String,
    pub source_kind: String,
    pub parser_ref: Option<String>,
    pub search_template: Option<String>,
    pub icon_url: Option<String>,
    pub is_enabled: i64,
    pub is_supplemental: i64,
    pub manual_visibility: i64,
    pub created_at: i64,
    pub updated_at: i64,
    pub filter_schema_json: Option<String>,
}

/// Input payload for upserting a discovered or manually added source.
#[derive(Debug, Clone)]
pub(crate) struct UpsertSavedSource<'a> {
    pub source_key: &'a str,
    pub display_name: &'a str,
    pub base_url: &'a str,
    pub source_kind: &'a str,
    pub parser_ref: Option<&'a str>,
    pub search_template: Option<&'a str>,
    pub icon_url: Option<&'a str>,
    pub detected_adult: bool,
    pub placement: SourcePlacement,
    pub prefer_new_name: bool,
    pub filter_schema: Option<&'a SiteFilterSchema>,
}

/// Input patch payload for updating an existing [`SavedSourceRow`].
#[derive(Debug, Clone, Default)]
pub(crate) struct UpdateSavedSource<'a> {
    pub display_name: Option<&'a str>,
    pub base_url: Option<&'a str>,
    pub is_enabled: Option<bool>,
    pub visibility: VisibilityPatch,
}

impl Database {
    /// Lists saved sources filtered by [`VisibilityFilter`], newest added first.
    ///
    /// # Errors
    ///
    /// Returns [`AppError::Db`] on SQLite query failure.
    pub(crate) async fn list_saved_sources(
        &self,
        filter: VisibilityFilter,
    ) -> Result<Vec<SavedSourceRow>, AppError> {
        let rows = match filter {
            VisibilityFilter::MainOnly => {
                sqlx::query_as::<_, SavedSourceRow>(
                    "SELECT * FROM saved_source WHERE is_supplemental = 0 ORDER BY created_at DESC, id DESC",
                )
                .fetch_all(self.pool())
                .await?
            }
            VisibilityFilter::SupplementalOnly => {
                sqlx::query_as::<_, SavedSourceRow>(
                    "SELECT * FROM saved_source WHERE is_supplemental = 1 ORDER BY created_at DESC, id DESC",
                )
                .fetch_all(self.pool())
                .await?
            }
            VisibilityFilter::All => {
                sqlx::query_as::<_, SavedSourceRow>(
                    "SELECT * FROM saved_source ORDER BY created_at DESC, id DESC",
                )
                .fetch_all(self.pool())
                .await?
            }
        };
        Ok(rows)
    }

    /// Loads a single saved source by numeric primary key.
    ///
    /// # Errors
    ///
    /// Returns [`AppError::Db`] on SQLite failure.
    pub(crate) async fn get_saved_source_by_id(
        &self,
        id: i64,
    ) -> Result<Option<SavedSourceRow>, AppError> {
        let row = sqlx::query_as::<_, SavedSourceRow>("SELECT * FROM saved_source WHERE id = ?")
            .bind(id)
            .fetch_optional(self.pool())
            .await?;
        Ok(row)
    }

    /// Finds an enabled saved source matching `source_key`, `parser_ref`, or normalized hostname
    /// so domain mirror overrides apply transparently during resolution.
    ///
    /// # Errors
    ///
    /// Returns [`AppError::Db`] on SQLite failure.
    pub(crate) async fn find_matching_saved_source(
        &self,
        source_key: Option<&str>,
        host: Option<&str>,
    ) -> Result<Option<SavedSourceRow>, AppError> {
        if let Some(sk) = source_key.map(str::trim).filter(|s| !s.is_empty())
            && let Some(row) = sqlx::query_as::<_, SavedSourceRow>(
                "SELECT * FROM saved_source WHERE is_enabled = 1 AND (source_key = ? OR parser_ref = ?) LIMIT 1",
            )
            .bind(sk)
            .bind(sk)
            .fetch_optional(self.pool())
            .await?
        {
            return Ok(Some(row));
        }

        if let Some(h) = host.map(str::trim).filter(|s| !s.is_empty()) {
            let bare = normalize_host_key(h);
            let all = self.list_saved_sources(VisibilityFilter::All).await?;
            for row in all {
                if row.is_enabled == 0 {
                    continue;
                }
                if let Ok(parsed) = url::Url::parse(&row.base_url)
                    && let Some(rh) = parsed.host_str()
                {
                    let rbare = normalize_host_key(rh);
                    if rbare == bare {
                        return Ok(Some(row));
                    }
                }
            }
        }

        Ok(None)
    }

    /// Inserts or updates a saved source record while respecting user-pinned visibility (`manual_visibility`),
    /// user-customized mirror domains (`base_url`), and cumulative dynamic [`SiteFilterSchema`] discovery.
    ///
    /// # Errors
    ///
    /// Returns [`AppError::Db`] on SQLite failure.
    pub(crate) async fn upsert_discovered_source(
        &self,
        input: &UpsertSavedSource<'_>,
    ) -> Result<SavedSourceRow, AppError> {
        let now = now_unix_secs();
        let base_norm = input.base_url.trim().trim_end_matches('/');
        let mut tx = self.pool().begin().await?;

        let existing = sqlx::query_as::<_, SavedSourceRow>(
            "SELECT * FROM saved_source
             WHERE source_key = ? OR RTRIM(base_url, '/') = RTRIM(?, '/')
             LIMIT 1",
        )
        .bind(input.source_key)
        .bind(base_norm)
        .fetch_optional(&mut *tx)
        .await?;

        let row = if let Some(prev) = existing {
            Self::update_existing_saved_source(&mut tx, &prev, input, base_norm, now).await?
        } else {
            Self::insert_new_saved_source(&mut tx, input, base_norm, now).await?
        };

        tx.commit().await?;
        Ok(row)
    }

    async fn update_existing_saved_source(
        tx: &mut sqlx::Transaction<'_, sqlx::Sqlite>,
        prev: &SavedSourceRow,
        input: &UpsertSavedSource<'_>,
        base_norm: &str,
        now: i64,
    ) -> Result<SavedSourceRow, AppError> {
        let (next_supp, next_manual) = compute_visibility_update(
            prev.is_supplemental,
            prev.manual_visibility,
            input.detected_adult,
            input.placement,
        );
        let next_name = if input.prefer_new_name || prev.display_name.trim().is_empty() {
            input.display_name.trim()
        } else {
            prev.display_name.as_str()
        };
        let next_base = if input.placement == SourcePlacement::Auto {
            prev.base_url.as_str()
        } else {
            base_norm
        };
        let next_parser = input.parser_ref.or(prev.parser_ref.as_deref());
        let next_search = input.search_template.or(prev.search_template.as_deref());
        let next_icon = input.icon_url.or(prev.icon_url.as_deref());

        let merged_schema_json =
            merge_optional_schema_json(prev.filter_schema_json.as_deref(), input.filter_schema);

        sqlx::query(
            "UPDATE saved_source
             SET display_name = ?,
                 base_url = ?,
                 source_kind = ?,
                 parser_ref = ?,
                 search_template = ?,
                 icon_url = ?,
                 is_supplemental = ?,
                 manual_visibility = ?,
                 filter_schema_json = COALESCE(?, filter_schema_json),
                 updated_at = ?
             WHERE id = ?",
        )
        .bind(next_name)
        .bind(next_base)
        .bind(input.source_kind)
        .bind(next_parser)
        .bind(next_search)
        .bind(next_icon)
        .bind(next_supp)
        .bind(next_manual)
        .bind(merged_schema_json.as_deref())
        .bind(now)
        .bind(prev.id)
        .execute(&mut **tx)
        .await?;

        sqlx::query_as::<_, SavedSourceRow>("SELECT * FROM saved_source WHERE id = ?")
            .bind(prev.id)
            .fetch_one(&mut **tx)
            .await
            .map_err(AppError::from)
    }

    async fn insert_new_saved_source(
        tx: &mut sqlx::Transaction<'_, sqlx::Sqlite>,
        input: &UpsertSavedSource<'_>,
        base_norm: &str,
        now: i64,
    ) -> Result<SavedSourceRow, AppError> {
        let (is_supp, manual_vis) = match input.placement {
            SourcePlacement::ForceMain => (0_i64, 1_i64),
            SourcePlacement::ForceSupplemental => (1_i64, 1_i64),
            SourcePlacement::Auto => (i64::from(input.detected_adult), 0_i64),
        };
        let schema_json = input
            .filter_schema
            .filter(|s| !s.tags.is_empty() || !s.extra_axes.is_empty())
            .and_then(|s| serde_json::to_string(s).ok());

        let res = sqlx::query(
            "INSERT INTO saved_source
                (source_key, display_name, base_url, source_kind, parser_ref,
                 search_template, icon_url, is_enabled, is_supplemental, manual_visibility,
                 filter_schema_json, created_at, updated_at)
             VALUES (?, ?, ?, ?, ?, ?, ?, 1, ?, ?, ?, ?, ?)",
        )
        .bind(input.source_key)
        .bind(input.display_name.trim())
        .bind(base_norm)
        .bind(input.source_kind)
        .bind(input.parser_ref)
        .bind(input.search_template)
        .bind(input.icon_url)
        .bind(is_supp)
        .bind(manual_vis)
        .bind(schema_json.as_deref())
        .bind(now)
        .bind(now)
        .execute(&mut **tx)
        .await?;

        sqlx::query_as::<_, SavedSourceRow>("SELECT * FROM saved_source WHERE id = ?")
            .bind(res.last_insert_rowid())
            .fetch_one(&mut **tx)
            .await
            .map_err(AppError::from)
    }

    /// Updates user-editable properties of a saved source (display name, mirror `base_url`,
    /// enabled toggle, or manual Main/Supplemental placement).
    ///
    /// # Errors
    ///
    /// Returns [`AppError::NotFound`] if the source ID does not exist, [`AppError::InvalidUrl`] if
    /// `base_url` is invalid, or [`AppError::Db`] on SQLite failure.
    pub(crate) async fn update_saved_source(
        &self,
        id: i64,
        patch: &UpdateSavedSource<'_>,
    ) -> Result<SavedSourceRow, AppError> {
        let prev = self
            .get_saved_source_by_id(id)
            .await?
            .ok_or_else(|| AppError::NotFound {
                message: format!("saved source {id} not found"),
            })?;

        let next_name = patch
            .display_name
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .unwrap_or(prev.display_name.as_str());

        let next_base = match patch.base_url.map(str::trim).filter(|s| !s.is_empty()) {
            Some(raw) => {
                let norm = mangacore::normalize_source_root(raw).map_err(AppError::from)?;
                norm.as_str().trim_end_matches('/').to_owned()
            }
            None => prev.base_url.clone(),
        };

        let next_enabled = patch.is_enabled.map_or(prev.is_enabled, i64::from);

        let (next_supp, next_manual) = match patch.visibility {
            VisibilityPatch::Unchanged => (prev.is_supplemental, prev.manual_visibility),
            VisibilityPatch::MoveToMain => (0_i64, 1_i64),
            VisibilityPatch::MoveToSupplemental => (1_i64, 1_i64),
        };

        sqlx::query(
            "UPDATE saved_source
             SET display_name = ?, base_url = ?, is_enabled = ?, is_supplemental = ?,
                 manual_visibility = ?, updated_at = ?
             WHERE id = ?",
        )
        .bind(next_name)
        .bind(&next_base)
        .bind(next_enabled)
        .bind(next_supp)
        .bind(next_manual)
        .bind(now_unix_secs())
        .bind(id)
        .execute(self.pool())
        .await?;

        self.get_saved_source_by_id(id)
            .await?
            .ok_or_else(|| AppError::NotFound {
                message: format!("saved source {id} disappeared after update"),
            })
    }

    /// Self-heals stale `browser_only` source kinds or missing `search_template` values after
    /// successful catalog/structure discovery.
    ///
    /// # Errors
    ///
    /// Returns [`AppError::Db`] on SQLite failure.
    pub(crate) async fn heal_saved_source_discovery(
        &self,
        id: i64,
        upgraded_kind: Option<&str>,
        discovered_search_template: Option<&str>,
    ) -> Result<(), AppError> {
        if upgraded_kind.is_none() && discovered_search_template.is_none() {
            return Ok(());
        }
        sqlx::query(
            "UPDATE saved_source
             SET source_kind = CASE
                     WHEN source_kind = 'browser_only' AND ? IS NOT NULL THEN ?
                     ELSE source_kind
                 END,
                 search_template = COALESCE(search_template, ?),
                 updated_at = ?
             WHERE id = ?",
        )
        .bind(upgraded_kind)
        .bind(upgraded_kind)
        .bind(discovered_search_template)
        .bind(now_unix_secs())
        .bind(id)
        .execute(self.pool())
        .await?;
        Ok(())
    }

    /// Deletes a saved source record by ID.
    ///
    /// # Errors
    ///
    /// Returns [`AppError::Db`] on SQLite failure.
    pub(crate) async fn delete_saved_source(&self, id: i64) -> Result<(), AppError> {
        sqlx::query("DELETE FROM saved_source WHERE id = ?")
            .bind(id)
            .execute(self.pool())
            .await?;
        Ok(())
    }

    /// Merges newly discovered tags/filter axes into `saved_source.filter_schema_json`.
    ///
    /// # Errors
    ///
    /// Returns [`AppError::Db`] on SQLite failure.
    pub(crate) async fn merge_saved_source_filter_schema(
        &self,
        id: i64,
        incoming: &SiteFilterSchema,
    ) -> Result<SiteFilterSchema, AppError> {
        let prev = self.get_saved_source_by_id(id).await?;
        let existing_schema = prev
            .as_ref()
            .and_then(|r| r.filter_schema_json.as_deref())
            .and_then(|raw| serde_json::from_str::<SiteFilterSchema>(raw).ok())
            .unwrap_or_default();
        let merged = merge_filter_schemas(Some(&existing_schema), incoming.clone());
        if (!merged.tags.is_empty() || !merged.extra_axes.is_empty())
            && let Ok(json) = serde_json::to_string(&merged)
        {
            sqlx::query(
                "UPDATE saved_source SET filter_schema_json = ?, updated_at = ? WHERE id = ?",
            )
            .bind(&json)
            .bind(now_unix_secs())
            .bind(id)
            .execute(self.pool())
            .await?;
        }
        Ok(merged)
    }

    /// Loads cached dynamic [`SiteFilterSchema`] for an arbitrary normalized hostname (`site_filter_cache`).
    ///
    /// # Errors
    ///
    /// Returns [`AppError::Db`] on SQLite failure.
    pub(crate) async fn get_host_filter_schema(
        &self,
        host: &str,
    ) -> Result<Option<SiteFilterSchema>, AppError> {
        let bare = normalize_host_key(host);
        if bare.is_empty() {
            return Ok(None);
        }
        let row: Option<(String,)> =
            sqlx::query_as("SELECT schema_json FROM site_filter_cache WHERE host = ? LIMIT 1")
                .bind(&bare)
                .fetch_optional(self.pool())
                .await?;
        Ok(row.and_then(|(raw,)| serde_json::from_str::<SiteFilterSchema>(&raw).ok()))
    }

    /// Merges and persists dynamic [`SiteFilterSchema`] for `host` in `site_filter_cache`.
    ///
    /// # Errors
    ///
    /// Returns [`AppError::Db`] on SQLite failure.
    pub(crate) async fn merge_host_filter_schema(
        &self,
        host: &str,
        incoming: &SiteFilterSchema,
    ) -> Result<SiteFilterSchema, AppError> {
        let bare = normalize_host_key(host);
        if bare.is_empty() {
            return Ok(incoming.clone());
        }
        let existing = self
            .get_host_filter_schema(&bare)
            .await?
            .unwrap_or_default();
        let merged = merge_filter_schemas(Some(&existing), incoming.clone());
        if (!merged.tags.is_empty() || !merged.extra_axes.is_empty())
            && let Ok(json) = serde_json::to_string(&merged)
        {
            sqlx::query(
                "INSERT INTO site_filter_cache (host, schema_json, updated_at)
                 VALUES (?, ?, ?)
                 ON CONFLICT(host) DO UPDATE SET
                    schema_json = excluded.schema_json,
                    updated_at = excluded.updated_at",
            )
            .bind(&bare)
            .bind(&json)
            .bind(now_unix_secs())
            .execute(self.pool())
            .await?;
        }
        Ok(merged)
    }
}

fn normalize_host_key(host: &str) -> String {
    let lower = host.trim().to_ascii_lowercase();
    let without_www = lower.strip_prefix("www.").unwrap_or(&lower);
    without_www
        .strip_prefix("m.")
        .unwrap_or(without_www)
        .to_owned()
}

fn merge_optional_schema_json(
    existing_json: Option<&str>,
    incoming: Option<&SiteFilterSchema>,
) -> Option<String> {
    let inc = incoming?;
    if inc.tags.is_empty() && inc.extra_axes.is_empty() {
        return None;
    }
    let existing = existing_json
        .and_then(|raw| serde_json::from_str::<SiteFilterSchema>(raw).ok())
        .unwrap_or_default();
    let merged = merge_filter_schemas(Some(&existing), inc.clone());
    serde_json::to_string(&merged).ok()
}

#[expect(
    clippy::fn_params_excessive_bools,
    reason = "internal helper mapping detected adult classification flag"
)]
const fn compute_visibility_update(
    prev_supp: i64,
    prev_manual: i64,
    detected_adult: bool,
    placement: SourcePlacement,
) -> (i64, i64) {
    match placement {
        SourcePlacement::ForceMain => (0, 1),
        SourcePlacement::ForceSupplemental => (1, 1),
        SourcePlacement::Auto => {
            if prev_manual != 0 {
                (prev_supp, 1)
            } else if detected_adult {
                (1, 0)
            } else {
                (prev_supp, 0)
            }
        }
    }
}
