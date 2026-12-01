//! SQLite repository operations for `extension_repos` and `installed_extensions`.

use sqlx::FromRow;

use crate::error::AppError;
use crate::repo::{Database, now_unix_secs};

/// Persisted record in `extension_repos`.
#[derive(Debug, Clone, FromRow)]
pub(crate) struct ExtensionRepoRow {
    pub id: i64,
    pub name: String,
    pub repo_url: String,
    pub format_family: String,
    pub etag: Option<String>,
    pub last_synced_at: Option<i64>,
    pub enabled: i64,
    pub created_at: i64,
    pub index_json: Option<String>,
}

/// Persisted record in `installed_extensions`.
#[derive(Debug, Clone, FromRow)]
pub(crate) struct InstalledExtensionRow {
    pub id: i64,
    pub repo_id: Option<i64>,
    pub name: String,
    pub version: String,
    pub language: String,
    pub source_url: Option<String>,
    pub package_path: Option<String>,
    pub runtime_kind: String,
    pub manifest_json: String,
    pub enabled: i64,
    pub installed_at: i64,
}

/// Input payload for inserting or updating an extension repository.
#[derive(Debug, Clone)]
pub(crate) struct UpsertExtensionRepo<'a> {
    pub name: &'a str,
    pub repo_url: &'a str,
    pub format_family: &'a str,
    pub etag: Option<&'a str>,
    pub last_synced_at: Option<i64>,
    pub enabled: bool,
    pub index_json: Option<&'a str>,
}

/// Input payload for inserting or updating an installed extension record.
#[derive(Debug, Clone)]
pub(crate) struct UpsertInstalledExtension<'a> {
    pub repo_id: Option<i64>,
    pub name: &'a str,
    pub version: &'a str,
    pub language: &'a str,
    pub source_url: Option<&'a str>,
    pub package_path: Option<&'a str>,
    pub runtime_kind: &'a str,
    pub manifest_json: &'a str,
    pub enabled: bool,
}

impl Database {
    /// Lists all configured extension repositories, newest first.
    ///
    /// # Errors
    ///
    /// Returns [`AppError::Db`] on SQLite query failure.
    pub(crate) async fn list_extension_repos(&self) -> Result<Vec<ExtensionRepoRow>, AppError> {
        let rows = sqlx::query_as::<_, ExtensionRepoRow>(
            "SELECT id, name, repo_url, format_family, etag, last_synced_at, enabled, created_at, index_json
             FROM extension_repos
             ORDER BY created_at DESC, id DESC",
        )
        .fetch_all(self.pool())
        .await?;
        Ok(rows)
    }

    /// Loads a single extension repository by numeric primary key.
    ///
    /// # Errors
    ///
    /// Returns [`AppError::Db`] on SQLite query failure.
    pub(crate) async fn get_extension_repo_by_id(
        &self,
        id: i64,
    ) -> Result<Option<ExtensionRepoRow>, AppError> {
        let row = sqlx::query_as::<_, ExtensionRepoRow>(
            "SELECT id, name, repo_url, format_family, etag, last_synced_at, enabled, created_at, index_json
             FROM extension_repos
             WHERE id = ?",
        )
        .bind(id)
        .fetch_optional(self.pool())
        .await?;
        Ok(row)
    }

    /// Inserts a new extension repository or updates an existing repository matching `repo_url`.
    ///
    /// # Errors
    ///
    /// Returns [`AppError::Db`] on SQLite query failure.
    pub(crate) async fn upsert_extension_repo(
        &self,
        input: &UpsertExtensionRepo<'_>,
    ) -> Result<ExtensionRepoRow, AppError> {
        let now = now_unix_secs();
        let synced = input.last_synced_at.unwrap_or(now);
        let enabled = i64::from(input.enabled);
        let clean_name = input.name.trim();
        let clean_url = input.repo_url.trim();

        sqlx::query(
            "INSERT INTO extension_repos
                (name, repo_url, format_family, etag, last_synced_at, enabled, created_at, index_json)
             VALUES (?, ?, ?, ?, ?, ?, ?, ?)
             ON CONFLICT(repo_url) DO UPDATE SET
                name = excluded.name,
                format_family = excluded.format_family,
                etag = COALESCE(excluded.etag, extension_repos.etag),
                last_synced_at = excluded.last_synced_at,
                enabled = excluded.enabled,
                index_json = COALESCE(excluded.index_json, extension_repos.index_json)",
        )
        .bind(clean_name)
        .bind(clean_url)
        .bind(input.format_family)
        .bind(input.etag)
        .bind(synced)
        .bind(enabled)
        .bind(now)
        .bind(input.index_json)
        .execute(self.pool())
        .await?;

        sqlx::query_as::<_, ExtensionRepoRow>(
            "SELECT id, name, repo_url, format_family, etag, last_synced_at, enabled, created_at, index_json
             FROM extension_repos
             WHERE repo_url = ?
             LIMIT 1",
        )
        .bind(clean_url)
        .fetch_one(self.pool())
        .await
        .map_err(AppError::from)
    }

    /// Updates synchronization metadata for an existing extension repository after a refresh.
    ///
    /// # Errors
    ///
    /// Returns [`AppError::NotFound`] if the repository does not exist or [`AppError::Db`] on SQLite failure.
    pub(crate) async fn update_extension_repo_sync(
        &self,
        id: i64,
        name: Option<&str>,
        format_family: &str,
        etag: Option<&str>,
        last_synced_at: i64,
        index_json: Option<&str>,
    ) -> Result<ExtensionRepoRow, AppError> {
        let updated = sqlx::query(
            "UPDATE extension_repos
             SET name = COALESCE(?, name),
                 format_family = ?,
                 etag = COALESCE(?, etag),
                 last_synced_at = ?,
                 index_json = COALESCE(?, index_json)
             WHERE id = ?",
        )
        .bind(name.map(str::trim).filter(|s| !s.is_empty()))
        .bind(format_family)
        .bind(etag)
        .bind(last_synced_at)
        .bind(index_json)
        .bind(id)
        .execute(self.pool())
        .await?;

        if updated.rows_affected() == 0 {
            return Err(AppError::NotFound {
                message: format!("extension repository {id} not found"),
            });
        }

        self.get_extension_repo_by_id(id)
            .await?
            .ok_or_else(|| AppError::NotFound {
                message: format!("extension repository {id} not found"),
            })
    }

    /// Deletes an extension repository by ID.
    ///
    /// # Errors
    ///
    /// Returns [`AppError::Db`] on SQLite failure.
    pub(crate) async fn delete_extension_repo(&self, id: i64) -> Result<bool, AppError> {
        let res = sqlx::query("DELETE FROM extension_repos WHERE id = ?")
            .bind(id)
            .execute(self.pool())
            .await?;
        Ok(res.rows_affected() > 0)
    }

    /// Lists all installed extensions, newest first.
    ///
    /// # Errors
    ///
    /// Returns [`AppError::Db`] on SQLite query failure.
    pub(crate) async fn list_installed_extensions(
        &self,
    ) -> Result<Vec<InstalledExtensionRow>, AppError> {
        let rows = sqlx::query_as::<_, InstalledExtensionRow>(
            "SELECT id, repo_id, name, version, language, source_url, package_path,
                    runtime_kind, manifest_json, enabled, installed_at
             FROM installed_extensions
             ORDER BY installed_at DESC, id DESC",
        )
        .fetch_all(self.pool())
        .await?;
        Ok(rows)
    }

    /// Loads a single installed extension by numeric primary key.
    ///
    /// # Errors
    ///
    /// Returns [`AppError::Db`] on SQLite query failure.
    pub(crate) async fn get_installed_extension_by_id(
        &self,
        id: i64,
    ) -> Result<Option<InstalledExtensionRow>, AppError> {
        let row = sqlx::query_as::<_, InstalledExtensionRow>(
            "SELECT id, repo_id, name, version, language, source_url, package_path,
                    runtime_kind, manifest_json, enabled, installed_at
             FROM installed_extensions
             WHERE id = ?",
        )
        .bind(id)
        .fetch_optional(self.pool())
        .await?;
        Ok(row)
    }

    /// Inserts or updates an installed extension, matching existing entries by `source_url`
    /// (when present) or by `(name, language, runtime_kind)`.
    ///
    /// # Errors
    ///
    /// Returns [`AppError::Db`] on SQLite failure.
    pub(crate) async fn upsert_installed_extension(
        &self,
        input: &UpsertInstalledExtension<'_>,
    ) -> Result<InstalledExtensionRow, AppError> {
        let now = now_unix_secs();
        let clean_name = input.name.trim();
        let clean_version = input.version.trim();
        let clean_lang = input.language.trim();
        let clean_source = input.source_url.map(str::trim).filter(|s| !s.is_empty());
        let enabled = i64::from(input.enabled);
        let mut tx = self.pool().begin().await?;

        let existing = if let Some(src_url) = clean_source {
            sqlx::query_as::<_, InstalledExtensionRow>(
                "SELECT id, repo_id, name, version, language, source_url, package_path,
                        runtime_kind, manifest_json, enabled, installed_at
                 FROM installed_extensions
                 WHERE source_url = ?
                 LIMIT 1",
            )
            .bind(src_url)
            .fetch_optional(&mut *tx)
            .await?
        } else {
            sqlx::query_as::<_, InstalledExtensionRow>(
                "SELECT id, repo_id, name, version, language, source_url, package_path,
                        runtime_kind, manifest_json, enabled, installed_at
                 FROM installed_extensions
                 WHERE LOWER(name) = LOWER(?) AND LOWER(language) = LOWER(?) AND runtime_kind = ?
                 LIMIT 1",
            )
            .bind(clean_name)
            .bind(clean_lang)
            .bind(input.runtime_kind)
            .fetch_optional(&mut *tx)
            .await?
        };

        let row_id = if let Some(prev) = existing {
            sqlx::query(
                "UPDATE installed_extensions
                 SET repo_id = COALESCE(?, repo_id),
                     name = ?,
                     version = ?,
                     language = ?,
                     source_url = COALESCE(?, source_url),
                     package_path = COALESCE(?, package_path),
                     runtime_kind = ?,
                     manifest_json = ?,
                     enabled = ?,
                     installed_at = ?
                 WHERE id = ?",
            )
            .bind(input.repo_id)
            .bind(clean_name)
            .bind(clean_version)
            .bind(clean_lang)
            .bind(clean_source)
            .bind(input.package_path)
            .bind(input.runtime_kind)
            .bind(input.manifest_json)
            .bind(enabled)
            .bind(now)
            .bind(prev.id)
            .execute(&mut *tx)
            .await?;
            prev.id
        } else {
            let res = sqlx::query(
                "INSERT INTO installed_extensions
                    (repo_id, name, version, language, source_url, package_path,
                     runtime_kind, manifest_json, enabled, installed_at)
                 VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?)",
            )
            .bind(input.repo_id)
            .bind(clean_name)
            .bind(clean_version)
            .bind(clean_lang)
            .bind(clean_source)
            .bind(input.package_path)
            .bind(input.runtime_kind)
            .bind(input.manifest_json)
            .bind(enabled)
            .bind(now)
            .execute(&mut *tx)
            .await?;
            res.last_insert_rowid()
        };

        let saved = sqlx::query_as::<_, InstalledExtensionRow>(
            "SELECT id, repo_id, name, version, language, source_url, package_path,
                    runtime_kind, manifest_json, enabled, installed_at
             FROM installed_extensions
             WHERE id = ?",
        )
        .bind(row_id)
        .fetch_one(&mut *tx)
        .await?;

        tx.commit().await?;
        Ok(saved)
    }

    /// Toggles the `enabled` state of an installed extension.
    ///
    /// # Errors
    ///
    /// Returns [`AppError::NotFound`] if the extension ID does not exist or [`AppError::Db`] on SQLite failure.
    #[expect(
        clippy::fn_params_excessive_bools,
        reason = "mirrors explicit boolean enable toggle persisted directly to SQLite"
    )]
    pub(crate) async fn set_installed_extension_enabled(
        &self,
        id: i64,
        enabled: bool,
    ) -> Result<InstalledExtensionRow, AppError> {
        let updated = sqlx::query("UPDATE installed_extensions SET enabled = ? WHERE id = ?")
            .bind(i64::from(enabled))
            .bind(id)
            .execute(self.pool())
            .await?;
        if updated.rows_affected() == 0 {
            return Err(AppError::NotFound {
                message: format!("installed extension {id} not found"),
            });
        }
        self.get_installed_extension_by_id(id)
            .await?
            .ok_or_else(|| AppError::NotFound {
                message: format!("installed extension {id} not found"),
            })
    }

    /// Deletes an installed extension record and returns the removed row so callers can clean up
    /// any locally persisted package file.
    ///
    /// # Errors
    ///
    /// Returns [`AppError::Db`] on SQLite failure.
    pub(crate) async fn delete_installed_extension(
        &self,
        id: i64,
    ) -> Result<Option<InstalledExtensionRow>, AppError> {
        let existing = self.get_installed_extension_by_id(id).await?;
        if existing.is_none() {
            return Ok(None);
        }
        sqlx::query("DELETE FROM installed_extensions WHERE id = ?")
            .bind(id)
            .execute(self.pool())
            .await?;
        Ok(existing)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn round_trips_extension_repos() {
        let db = Database::open_in_memory()
            .await
            .expect("in-memory sqlite migration must succeed");

        let repo = db
            .upsert_extension_repo(&UpsertExtensionRepo {
                name: "Community Index",
                repo_url: "https://extensions.example.com/index.json",
                format_family: "json_repo_index",
                etag: Some("\"etag-v1\""),
                last_synced_at: Some(1_700_000_000),
                enabled: true,
                index_json: Some("{\"extensions\":[]}"),
            })
            .await
            .expect("upsert repo must succeed");
        assert_eq!(repo.name, "Community Index", "repo name must persist");
        assert_eq!(
            repo.etag.as_deref(),
            Some("\"etag-v1\""),
            "repo etag must persist"
        );

        let refreshed = db
            .update_extension_repo_sync(
                repo.id,
                Some("Updated Index"),
                "json_repo_index",
                Some("\"etag-v2\""),
                1_700_000_500,
                Some("{\"extensions\":[{\"name\":\"Sample\"}]}"),
            )
            .await
            .expect("repo refresh update must succeed");
        assert_eq!(
            refreshed.name, "Updated Index",
            "repo name should update on refresh"
        );
        assert_eq!(
            refreshed.etag.as_deref(),
            Some("\"etag-v2\""),
            "repo etag should update on refresh"
        );
        assert_eq!(
            db.list_extension_repos()
                .await
                .expect("list repos must succeed")
                .len(),
            1,
            "single repo should be listed"
        );
    }

    #[tokio::test]
    async fn round_trips_installed_extensions_and_repo_orphan_cleanup() {
        let db = Database::open_in_memory()
            .await
            .expect("in-memory sqlite migration must succeed");

        let repo = db
            .upsert_extension_repo(&UpsertExtensionRepo {
                name: "Community Index",
                repo_url: "https://extensions.example.com/index.json",
                format_family: "json_repo_index",
                etag: None,
                last_synced_at: Some(1_700_000_000),
                enabled: true,
                index_json: None,
            })
            .await
            .expect("upsert repo must succeed");

        let installed = db
            .upsert_installed_extension(&UpsertInstalledExtension {
                repo_id: Some(repo.id),
                name: "Sample Catalog",
                version: "1.2.0",
                language: "en",
                source_url: Some("https://extensions.example.com/sample/manifest.json"),
                package_path: Some("/tmp/sample.json"),
                runtime_kind: "declarative_json",
                manifest_json: "{\"name\":\"Sample Catalog\",\"version\":\"1.2.0\"}",
                enabled: true,
            })
            .await
            .expect("upsert installed extension must succeed");
        assert_eq!(
            installed.repo_id,
            Some(repo.id),
            "installed extension should reference repo"
        );
        assert_eq!(installed.enabled, 1, "extension should default to enabled");

        let disabled = db
            .set_installed_extension_enabled(installed.id, false)
            .await
            .expect("toggle extension enabled must succeed");
        assert_eq!(disabled.enabled, 0, "extension should now be disabled");

        // Re-importing same source_url should update in place rather than duplicate.
        let updated = db
            .upsert_installed_extension(&UpsertInstalledExtension {
                repo_id: Some(repo.id),
                name: "Sample Catalog",
                version: "1.3.0",
                language: "en",
                source_url: Some("https://extensions.example.com/sample/manifest.json"),
                package_path: Some("/tmp/sample-v2.json"),
                runtime_kind: "declarative_json",
                manifest_json: "{\"name\":\"Sample Catalog\",\"version\":\"1.3.0\"}",
                enabled: true,
            })
            .await
            .expect("re-importing extension must update existing row");
        assert_eq!(
            updated.id, installed.id,
            "re-import should update existing extension id"
        );
        assert_eq!(
            updated.version, "1.3.0",
            "re-import should persist new version"
        );
        assert_eq!(
            db.list_installed_extensions()
                .await
                .expect("list installed extensions")
                .len(),
            1,
            "re-import must not duplicate rows"
        );

        // Removing the repository should keep the installed extension with repo_id = NULL.
        assert!(
            db.delete_extension_repo(repo.id)
                .await
                .expect("delete repo must succeed"),
            "repo delete should report true"
        );
        let orphaned = db
            .get_installed_extension_by_id(installed.id)
            .await
            .expect("query extension after repo delete")
            .expect("extension must remain installed after repo removal");
        assert_eq!(
            orphaned.repo_id, None,
            "ON DELETE SET NULL must clear repo_id cleanly"
        );

        let removed = db
            .delete_installed_extension(installed.id)
            .await
            .expect("delete extension must succeed");
        assert!(
            removed.is_some(),
            "delete extension should return removed row"
        );
        assert!(
            db.list_installed_extensions()
                .await
                .expect("list extensions after delete")
                .is_empty(),
            "installed extensions list should be empty after uninstall"
        );
    }
}
