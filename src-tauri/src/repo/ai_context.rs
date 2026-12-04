//! Repository methods for v4.1.0 series AI context, character glossary, and Tier 2/3 AI caches.

use crate::error::AppError;
use crate::repo::Database;
use crate::services::ai::{GlossaryEntryView, SeriesContextView};

/// Maximum number of persisted Tier 2 OCR page rows kept in SQLite (LRU by `updated_at`).
const MAX_AI_OCR_CACHE_ROWS: i64 = 500;
/// Maximum number of persisted Tier 3 translation rows kept in SQLite (LRU by `updated_at`).
const MAX_AI_TRANSLATION_CACHE_ROWS: i64 = 500;

fn now_unix_secs() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| i64::try_from(d.as_secs()).unwrap_or(i64::MAX))
}

impl Database {
    /// Fetches the persisted Tier 1 AI context for `series_id`, if any.
    ///
    /// # Errors
    ///
    /// Returns [`AppError::Db`] on SQLite query failure.
    pub(crate) async fn get_series_ai_context(
        &self,
        series_id: i64,
    ) -> Result<Option<SeriesContextView>, AppError> {
        let row: Option<(i64, String, i64, i64)> = sqlx::query_as(
            "SELECT series_id, main_context, context_locked, updated_at
             FROM series_ai_context
             WHERE series_id = ?1",
        )
        .bind(series_id)
        .fetch_optional(&self.pool)
        .await?;

        Ok(row.map(
            |(sid, main_context, context_locked, updated_at)| SeriesContextView {
                series_id: sid,
                main_context,
                context_locked: context_locked != 0,
                updated_at,
            },
        ))
    }

    /// Inserts or updates the Tier 1 AI context for `series_id`.
    ///
    /// # Errors
    ///
    /// Returns [`AppError::Db`] on SQLite write failure.
    #[expect(
        clippy::fn_params_excessive_bools,
        reason = "boolean flag mirrors SQLite context_locked column"
    )]
    pub(crate) async fn upsert_series_ai_context(
        &self,
        series_id: i64,
        main_context: &str,
        context_locked: bool,
    ) -> Result<SeriesContextView, AppError> {
        let now = now_unix_secs();
        let locked_int: i64 = i64::from(context_locked);
        sqlx::query(
            "INSERT INTO series_ai_context (series_id, main_context, context_locked, updated_at)
             VALUES (?1, ?2, ?3, ?4)
             ON CONFLICT(series_id) DO UPDATE SET
                 main_context = excluded.main_context,
                 context_locked = excluded.context_locked,
                 updated_at = excluded.updated_at",
        )
        .bind(series_id)
        .bind(main_context)
        .bind(locked_int)
        .bind(now)
        .execute(&self.pool)
        .await?;

        Ok(SeriesContextView {
            series_id,
            main_context: main_context.to_owned(),
            context_locked,
            updated_at: now,
        })
    }

    /// Lists character glossary entries for `series_id`.
    ///
    /// # Errors
    ///
    /// Returns [`AppError::Db`] on SQLite query failure.
    #[expect(
        clippy::fn_params_excessive_bools,
        reason = "boolean filter flag for approved glossary entries"
    )]
    pub(crate) async fn list_series_glossary(
        &self,
        series_id: i64,
        approved_only: bool,
    ) -> Result<Vec<GlossaryEntryView>, AppError> {
        type GlossaryRow = (
            i64,
            i64,
            String,
            String,
            String,
            String,
            String,
            String,
            i64,
            i64,
        );
        let rows: Vec<GlossaryRow> = if approved_only {
            sqlx::query_as(
                "SELECT id, series_id, chap_id, char_id, raw_name, translated_name, pronouns, note, approved, updated_at
                 FROM series_glossary
                 WHERE series_id = ?1 AND approved = 1
                 ORDER BY updated_at DESC, id DESC",
            )
            .bind(series_id)
            .fetch_all(&self.pool)
            .await?
        } else {
            sqlx::query_as(
                "SELECT id, series_id, chap_id, char_id, raw_name, translated_name, pronouns, note, approved, updated_at
                 FROM series_glossary
                 WHERE series_id = ?1
                 ORDER BY approved DESC, updated_at DESC, id DESC",
            )
            .bind(series_id)
            .fetch_all(&self.pool)
            .await?
        };

        Ok(rows
            .into_iter()
            .map(
                |(
                    id,
                    sid,
                    chap_id,
                    char_id,
                    raw_name,
                    translated_name,
                    pronouns,
                    note,
                    approved,
                    updated_at,
                )| GlossaryEntryView {
                    id,
                    series_id: sid,
                    chap_id,
                    char_id,
                    raw_name,
                    translated_name,
                    pronouns,
                    note,
                    approved: approved != 0,
                    updated_at,
                },
            )
            .collect())
    }

    /// Inserts or updates a glossary entry for `(series_id, char_id)`.
    ///
    /// # Errors
    ///
    /// Returns [`AppError::Db`] on SQLite write failure.
    #[expect(
        clippy::too_many_arguments,
        clippy::similar_names,
        clippy::fn_params_excessive_bools,
        reason = "mirrors series_glossary columns directly for IPC upsert"
    )]
    pub(crate) async fn upsert_glossary_entry(
        &self,
        series_id: i64,
        chap_id: &str,
        char_id: &str,
        raw_name: &str,
        translated_name: &str,
        pronouns: &str,
        note: &str,
        approved: bool,
    ) -> Result<GlossaryEntryView, AppError> {
        let now = now_unix_secs();
        let approved_int = i64::from(approved);
        sqlx::query(
            "INSERT INTO series_glossary
                (series_id, chap_id, char_id, raw_name, translated_name, pronouns, note, approved, updated_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)
             ON CONFLICT(series_id, char_id) DO UPDATE SET
                chap_id = excluded.chap_id,
                raw_name = excluded.raw_name,
                translated_name = excluded.translated_name,
                pronouns = excluded.pronouns,
                note = excluded.note,
                approved = excluded.approved,
                updated_at = excluded.updated_at",
        )
        .bind(series_id)
        .bind(chap_id)
        .bind(char_id)
        .bind(raw_name)
        .bind(translated_name)
        .bind(pronouns)
        .bind(note)
        .bind(approved_int)
        .bind(now)
        .execute(&self.pool)
        .await?;

        let (id,): (i64,) =
            sqlx::query_as("SELECT id FROM series_glossary WHERE series_id = ?1 AND char_id = ?2")
                .bind(series_id)
                .bind(char_id)
                .fetch_one(&self.pool)
                .await?;

        Ok(GlossaryEntryView {
            id,
            series_id,
            chap_id: chap_id.to_owned(),
            char_id: char_id.to_owned(),
            raw_name: raw_name.to_owned(),
            translated_name: translated_name.to_owned(),
            pronouns: pronouns.to_owned(),
            note: note.to_owned(),
            approved,
            updated_at: now,
        })
    }

    /// Deletes a glossary entry by `(series_id, id)`.
    ///
    /// # Errors
    ///
    /// Returns [`AppError::Db`] on SQLite write failure.
    pub(crate) async fn delete_glossary_entry(
        &self,
        series_id: i64,
        id: i64,
    ) -> Result<bool, AppError> {
        let res = sqlx::query("DELETE FROM series_glossary WHERE series_id = ?1 AND id = ?2")
            .bind(series_id)
            .bind(id)
            .execute(&self.pool)
            .await?;
        Ok(res.rows_affected() > 0)
    }

    /// Reads a Tier 2 OCR cache entry when `(chapter_id, page_index)` matches `image_hash`.
    ///
    /// # Errors
    ///
    /// Returns [`AppError::Db`] on SQLite query failure.
    pub(crate) async fn get_ai_ocr_cache(
        &self,
        chapter_id: &str,
        page_index: i64,
        image_hash: &str,
    ) -> Result<Option<(u32, u32, String)>, AppError> {
        let row: Option<(i64, i64, String)> = sqlx::query_as(
            "SELECT image_width, image_height, bubbles_json
             FROM ai_ocr_cache
             WHERE RTRIM(chapter_id, '/') = RTRIM(?1, '/') AND page_index = ?2 AND image_hash = ?3",
        )
        .bind(chapter_id)
        .bind(page_index)
        .bind(image_hash)
        .fetch_optional(&self.pool)
        .await?;

        if row.is_some() {
            let _ = sqlx::query(
                "UPDATE ai_ocr_cache
                 SET updated_at = ?1
                 WHERE RTRIM(chapter_id, '/') = RTRIM(?2, '/') AND page_index = ?3 AND image_hash = ?4",
            )
            .bind(now_unix_secs())
            .bind(chapter_id)
            .bind(page_index)
            .bind(image_hash)
            .execute(&self.pool)
            .await;
        }

        Ok(row.map(|(w, h, json)| {
            (
                u32::try_from(w).unwrap_or(0),
                u32::try_from(h).unwrap_or(0),
                json,
            )
        }))
    }

    /// Writes or updates a Tier 2 OCR cache entry.
    ///
    /// # Errors
    ///
    /// Returns [`AppError::Db`] on SQLite write failure.
    pub(crate) async fn put_ai_ocr_cache(
        &self,
        chapter_id: &str,
        page_index: i64,
        image_hash: &str,
        image_width: u32,
        image_height: u32,
        bubbles_json: &str,
    ) -> Result<(), AppError> {
        let now = now_unix_secs();
        sqlx::query(
            "INSERT INTO ai_ocr_cache
                (chapter_id, page_index, image_hash, image_width, image_height, bubbles_json, updated_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)
             ON CONFLICT(chapter_id, page_index) DO UPDATE SET
                image_hash = excluded.image_hash,
                image_width = excluded.image_width,
                image_height = excluded.image_height,
                bubbles_json = excluded.bubbles_json,
                updated_at = excluded.updated_at",
        )
        .bind(chapter_id)
        .bind(page_index)
        .bind(image_hash)
        .bind(i64::from(image_width))
        .bind(i64::from(image_height))
        .bind(bubbles_json)
        .bind(now)
        .execute(&self.pool)
        .await?;
        let _ = sqlx::query(
            "DELETE FROM ai_ocr_cache
             WHERE rowid NOT IN (
                 SELECT rowid FROM ai_ocr_cache ORDER BY updated_at DESC LIMIT ?1
             )",
        )
        .bind(MAX_AI_OCR_CACHE_ROWS)
        .execute(&self.pool)
        .await;
        Ok(())
    }

    /// Reads recent cached Tier 2 OCR `bubbles_json` blobs belonging to chapters of `series_id`
    /// so Stream 2 context rescanning can summarize existing dialogue without re-running OCR.
    ///
    /// # Errors
    ///
    /// Returns [`AppError::Db`] on SQLite query failure.
    pub(crate) async fn get_recent_ocr_json_for_series(
        &self,
        series_id: i64,
        limit_pages: i64,
    ) -> Result<Vec<String>, AppError> {
        let rows: Vec<(String,)> = sqlx::query_as(
            "SELECT o.bubbles_json
             FROM ai_ocr_cache o
             INNER JOIN chapter c ON RTRIM(c.url, '/') = RTRIM(o.chapter_id, '/')
             WHERE c.manga_id = ?1
             ORDER BY c.idx ASC, o.page_index ASC
             LIMIT ?2",
        )
        .bind(series_id)
        .bind(limit_pages.max(1))
        .fetch_all(&self.pool)
        .await?;
        Ok(rows.into_iter().map(|(json,)| json).collect())
    }

    /// Reads a Tier 3 translation cache entry.
    ///
    /// # Errors
    ///
    /// Returns [`AppError::Db`] on SQLite query failure.
    pub(crate) async fn get_ai_translation_cache(
        &self,
        page_hash: &str,
        engine_id: &str,
        context_hash: &str,
        target_lang: &str,
    ) -> Result<Option<String>, AppError> {
        let row: Option<(String,)> = sqlx::query_as(
            "SELECT result_json
             FROM ai_translation_cache
             WHERE page_hash = ?1 AND engine_id = ?2 AND context_hash = ?3 AND target_lang = ?4",
        )
        .bind(page_hash)
        .bind(engine_id)
        .bind(context_hash)
        .bind(target_lang)
        .fetch_optional(&self.pool)
        .await?;

        if row.is_some() {
            let _ = sqlx::query(
                "UPDATE ai_translation_cache
                 SET updated_at = ?1
                 WHERE page_hash = ?2 AND engine_id = ?3 AND context_hash = ?4 AND target_lang = ?5",
            )
            .bind(now_unix_secs())
            .bind(page_hash)
            .bind(engine_id)
            .bind(context_hash)
            .bind(target_lang)
            .execute(&self.pool)
            .await;
        }

        Ok(row.map(|(json,)| json))
    }

    /// Writes or updates a Tier 3 translation cache entry.
    ///
    /// # Errors
    ///
    /// Returns [`AppError::Db`] on SQLite write failure.
    pub(crate) async fn put_ai_translation_cache(
        &self,
        page_hash: &str,
        engine_id: &str,
        context_hash: &str,
        target_lang: &str,
        result_json: &str,
    ) -> Result<(), AppError> {
        let now = now_unix_secs();
        sqlx::query(
            "INSERT INTO ai_translation_cache
                (page_hash, engine_id, context_hash, target_lang, result_json, updated_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6)
             ON CONFLICT(page_hash, engine_id, context_hash, target_lang) DO UPDATE SET
                result_json = excluded.result_json,
                updated_at = excluded.updated_at",
        )
        .bind(page_hash)
        .bind(engine_id)
        .bind(context_hash)
        .bind(target_lang)
        .bind(result_json)
        .bind(now)
        .execute(&self.pool)
        .await?;
        let _ = sqlx::query(
            "DELETE FROM ai_translation_cache
             WHERE rowid NOT IN (
                 SELECT rowid FROM ai_translation_cache ORDER BY updated_at DESC LIMIT ?1
             )",
        )
        .bind(MAX_AI_TRANSLATION_CACHE_ROWS)
        .execute(&self.pool)
        .await;
        Ok(())
    }

    /// Purges Tier 2 OCR and Tier 3 translation caches while preserving Tier 1 (`series_ai_context`
    /// and `series_glossary`).
    ///
    /// # Errors
    ///
    /// Returns [`AppError::Db`] on SQLite write failure.
    pub(crate) async fn purge_ai_tier2_and_tier3_caches(&self) -> Result<(), AppError> {
        sqlx::query("DELETE FROM ai_ocr_cache")
            .execute(&self.pool)
            .await?;
        sqlx::query("DELETE FROM ai_translation_cache")
            .execute(&self.pool)
            .await?;
        Ok(())
    }
}
