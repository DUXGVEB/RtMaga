use mangacore::ai_translate::MAX_GLOSSARY_TERMS_PER_MANGA;
use mangacore::ai_translate::glossary::{GlossaryEntry, GlossaryLockState};
use mangacore::ai_translate::ner::EntityType;
use sqlx::FromRow;

use crate::error::AppError;
use crate::repo::{Database, now_unix_secs};

const MAX_AI_CACHE_ROWS: i64 = 600;

#[derive(Debug, Clone, FromRow)]
pub(crate) struct AiPageOcrCacheRow {
    pub dialogue_json: String,
}

#[derive(Debug, Clone, FromRow)]
pub(crate) struct AiGlossaryRow {
    pub term_src: String,
    pub term_dst: Option<String>,
    pub aliases_json: String,
    pub reading: Option<String>,
    pub entity_type: String,
    pub locked: i64,
    pub user_edited: i64,
}

#[derive(Debug, Clone, FromRow)]
pub(crate) struct AiMangaPrefsRow {
    pub source_lang: String,
    pub target_lang: Option<String>,
    pub reading_direction: String,
}

impl Database {
    pub(crate) async fn get_ai_ocr_cache(
        &self,
        page_hash: &str,
    ) -> Result<Option<AiPageOcrCacheRow>, AppError> {
        sqlx::query_as::<_, AiPageOcrCacheRow>(
            "SELECT dialogue_json
             FROM ai_page_ocr_cache
             WHERE page_hash = ?
             LIMIT 1",
        )
        .bind(page_hash)
        .fetch_optional(self.pool())
        .await
        .map_err(AppError::from)
    }

    pub(crate) async fn upsert_ai_ocr_cache(
        &self,
        page_hash: &str,
        script: &str,
        detected_lang: &str,
        image_width: u32,
        image_height: u32,
        dialogue_json: &str,
    ) -> Result<(), AppError> {
        let now = now_unix_secs();
        sqlx::query(
            "INSERT INTO ai_page_ocr_cache
                (page_hash, script, detected_lang, image_width, image_height, dialogue_json, updated_at)
             VALUES (?, ?, ?, ?, ?, ?, ?)
             ON CONFLICT(page_hash) DO UPDATE SET
                script = excluded.script,
                detected_lang = excluded.detected_lang,
                image_width = excluded.image_width,
                image_height = excluded.image_height,
                dialogue_json = excluded.dialogue_json,
                updated_at = excluded.updated_at",
        )
        .bind(page_hash)
        .bind(script)
        .bind(detected_lang)
        .bind(i64::from(image_width))
        .bind(i64::from(image_height))
        .bind(dialogue_json)
        .bind(now)
        .execute(self.pool())
        .await?;

        let _ = sqlx::query(
            "DELETE FROM ai_page_ocr_cache
             WHERE page_hash IN (
                SELECT page_hash FROM ai_page_ocr_cache
                ORDER BY updated_at DESC
                LIMIT -1 OFFSET ?
             )",
        )
        .bind(MAX_AI_CACHE_ROWS)
        .execute(self.pool())
        .await;
        Ok(())
    }

    pub(crate) async fn get_ai_translation_cache(
        &self,
        page_hash: &str,
        engine_key: &str,
        target_lang: &str,
        style_key: &str,
    ) -> Result<Option<String>, AppError> {
        let row: Option<(String,)> = sqlx::query_as(
            "SELECT render_json
             FROM ai_page_translation_cache
             WHERE page_hash = ? AND engine_key = ? AND target_lang = ? AND style_key = ?
             LIMIT 1",
        )
        .bind(page_hash)
        .bind(engine_key)
        .bind(target_lang)
        .bind(style_key)
        .fetch_optional(self.pool())
        .await?;
        Ok(row.map(|(v,)| v))
    }

    pub(crate) async fn upsert_ai_translation_cache(
        &self,
        page_hash: &str,
        engine_key: &str,
        target_lang: &str,
        style_key: &str,
        render_json: &str,
    ) -> Result<(), AppError> {
        let now = now_unix_secs();
        sqlx::query(
            "INSERT INTO ai_page_translation_cache
                (page_hash, engine_key, target_lang, style_key, render_json, updated_at)
             VALUES (?, ?, ?, ?, ?, ?)
             ON CONFLICT(page_hash, engine_key, target_lang, style_key) DO UPDATE SET
                render_json = excluded.render_json,
                updated_at = excluded.updated_at",
        )
        .bind(page_hash)
        .bind(engine_key)
        .bind(target_lang)
        .bind(style_key)
        .bind(render_json)
        .bind(now)
        .execute(self.pool())
        .await?;

        let _ = sqlx::query(
            "DELETE FROM ai_page_translation_cache
             WHERE rowid IN (
                SELECT rowid FROM ai_page_translation_cache
                ORDER BY updated_at DESC
                LIMIT -1 OFFSET ?
             )",
        )
        .bind(MAX_AI_CACHE_ROWS)
        .execute(self.pool())
        .await;
        Ok(())
    }

    pub(crate) async fn prune_stale_ai_cache_schema(&self, schema_version: u8) -> u64 {
        let pattern = format!("%\"v\":{schema_version},%");
        let r1 = sqlx::query("DELETE FROM ai_page_translation_cache WHERE render_json NOT LIKE ?")
            .bind(&pattern)
            .execute(self.pool())
            .await
            .map_or(0, |r| r.rows_affected());
        let r2 = sqlx::query("DELETE FROM ai_page_ocr_cache WHERE dialogue_json NOT LIKE ?")
            .bind(&pattern)
            .execute(self.pool())
            .await
            .map_or(0, |r| r.rows_affected());
        r1.saturating_add(r2)
    }

    pub(crate) async fn clear_ai_translation_cache(&self) -> Result<u64, AppError> {
        let r1 = sqlx::query("DELETE FROM ai_page_translation_cache")
            .execute(self.pool())
            .await?;
        let r2 = sqlx::query("DELETE FROM ai_page_ocr_cache")
            .execute(self.pool())
            .await?;
        let _ = sqlx::query("PRAGMA wal_checkpoint(TRUNCATE)")
            .execute(self.pool())
            .await;
        Ok(r1.rows_affected().saturating_add(r2.rows_affected()))
    }

    pub(crate) async fn list_ai_manga_glossary_entries(
        &self,
        manga_id: i64,
    ) -> Result<Vec<GlossaryEntry>, AppError> {
        let rows = sqlx::query_as::<_, AiGlossaryRow>(
            "SELECT term_src, term_dst, aliases_json, reading, entity_type, locked, user_edited
             FROM ai_manga_glossary
             WHERE manga_id = ?
             ORDER BY locked DESC, user_edited DESC, updated_at DESC",
        )
        .bind(manga_id)
        .fetch_all(self.pool())
        .await?;

        let series_id = manga_id.to_string();
        Ok(rows
            .into_iter()
            .map(|row| {
                let aliases: Vec<String> =
                    serde_json::from_str(&row.aliases_json).unwrap_or_default();
                GlossaryEntry {
                    series_id: series_id.clone(),
                    source: row.term_src,
                    aliases,
                    reading: row.reading,
                    target: row.term_dst,
                    entity_type: EntityType::from_storage_str(&row.entity_type),
                    locked: row.locked != 0,
                    user_edited: row.user_edited != 0,
                }
            })
            .collect())
    }

    pub(crate) async fn list_ai_manga_glossary_deleted(
        &self,
        manga_id: i64,
    ) -> Result<Vec<String>, AppError> {
        let rows: Vec<(String,)> = sqlx::query_as(
            "SELECT term_src
             FROM ai_manga_glossary_deleted
             WHERE manga_id = ?",
        )
        .bind(manga_id)
        .fetch_all(self.pool())
        .await?;
        Ok(rows.into_iter().map(|(s,)| s).collect())
    }

    pub(crate) async fn upsert_ai_manga_glossary_entry(
        &self,
        manga_id: i64,
        entry: &GlossaryEntry,
    ) -> Result<(), AppError> {
        let now = now_unix_secs();
        let cap = i64::try_from(MAX_GLOSSARY_TERMS_PER_MANGA).unwrap_or(250);
        let aliases_json =
            serde_json::to_string(&entry.aliases).unwrap_or_else(|_| "[]".to_owned());

        let _ = sqlx::query(
            "DELETE FROM ai_manga_glossary_deleted WHERE manga_id = ? AND term_src = ?",
        )
        .bind(manga_id)
        .bind(&entry.source)
        .execute(self.pool())
        .await;

        sqlx::query(
            "INSERT INTO ai_manga_glossary (
                manga_id, term_src, term_dst, aliases_json, reading, entity_type, locked, user_edited, updated_at
             )
             VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?)
             ON CONFLICT(manga_id, term_src) DO UPDATE SET
                term_dst = excluded.term_dst,
                aliases_json = excluded.aliases_json,
                reading = excluded.reading,
                entity_type = excluded.entity_type,
                locked = excluded.locked,
                user_edited = excluded.user_edited,
                updated_at = excluded.updated_at",
        )
        .bind(manga_id)
        .bind(&entry.source)
        .bind(entry.target.as_deref())
        .bind(&aliases_json)
        .bind(entry.reading.as_deref())
        .bind(entry.entity_type.as_storage_str())
        .bind(i64::from(entry.locked))
        .bind(i64::from(entry.user_edited))
        .bind(now)
        .execute(self.pool())
        .await?;

        let _ = sqlx::query(
            "DELETE FROM ai_manga_glossary
             WHERE manga_id = ? AND locked = 0 AND term_src IN (
                SELECT term_src FROM ai_manga_glossary
                WHERE manga_id = ?
                ORDER BY locked DESC, user_edited DESC, updated_at DESC
                LIMIT -1 OFFSET ?
             )",
        )
        .bind(manga_id)
        .bind(manga_id)
        .bind(cap)
        .execute(self.pool())
        .await;
        Ok(())
    }

    pub(crate) async fn set_ai_manga_glossary_locked(
        &self,
        manga_id: i64,
        term_src: &str,
        lock_state: GlossaryLockState,
    ) -> Result<(), AppError> {
        let locked_val = match lock_state {
            GlossaryLockState::Locked => 1_i64,
            GlossaryLockState::Unlocked => 0_i64,
            GlossaryLockState::Preserve | _ => return Ok(()),
        };
        let now = now_unix_secs();
        sqlx::query(
            "UPDATE ai_manga_glossary
             SET locked = ?, user_edited = 1, updated_at = ?
             WHERE manga_id = ? AND term_src = ?",
        )
        .bind(locked_val)
        .bind(now)
        .bind(manga_id)
        .bind(term_src)
        .execute(self.pool())
        .await?;
        Ok(())
    }

    pub(crate) async fn insert_ai_discovered_glossary_entries(
        &self,
        manga_id: i64,
        entries: &[GlossaryEntry],
    ) -> Result<(), AppError> {
        if entries.is_empty() {
            return Ok(());
        }
        let now = now_unix_secs();
        for entry in entries {
            let aliases_json =
                serde_json::to_string(&entry.aliases).unwrap_or_else(|_| "[]".to_owned());
            let _ = sqlx::query(
                "INSERT OR IGNORE INTO ai_manga_glossary (
                    manga_id, term_src, term_dst, aliases_json, reading, entity_type, locked, user_edited, updated_at
                 )
                 SELECT ?, ?, ?, ?, ?, ?, 0, 0, ?
                 WHERE NOT EXISTS (
                    SELECT 1 FROM ai_manga_glossary_deleted
                    WHERE manga_id = ? AND term_src = ?
                 )",
            )
            .bind(manga_id)
            .bind(&entry.source)
            .bind(entry.target.as_deref())
            .bind(&aliases_json)
            .bind(entry.reading.as_deref())
            .bind(entry.entity_type.as_storage_str())
            .bind(now)
            .bind(manga_id)
            .bind(&entry.source)
            .execute(self.pool())
            .await;
        }
        Ok(())
    }

    pub(crate) async fn delete_ai_manga_glossary(
        &self,
        manga_id: i64,
        term_src: &str,
    ) -> Result<(), AppError> {
        let now = now_unix_secs();
        sqlx::query("DELETE FROM ai_manga_glossary WHERE manga_id = ? AND term_src = ?")
            .bind(manga_id)
            .bind(term_src)
            .execute(self.pool())
            .await?;
        sqlx::query(
            "INSERT INTO ai_manga_glossary_deleted (manga_id, term_src, deleted_at)
             VALUES (?, ?, ?)
             ON CONFLICT(manga_id, term_src) DO UPDATE SET deleted_at = excluded.deleted_at",
        )
        .bind(manga_id)
        .bind(term_src)
        .bind(now)
        .execute(self.pool())
        .await?;
        Ok(())
    }

    pub(crate) async fn get_ai_manga_prefs(
        &self,
        manga_id: i64,
    ) -> Result<Option<AiMangaPrefsRow>, AppError> {
        sqlx::query_as::<_, AiMangaPrefsRow>(
            "SELECT source_lang, target_lang, reading_direction
             FROM ai_manga_prefs
             WHERE manga_id = ?
             LIMIT 1",
        )
        .bind(manga_id)
        .fetch_optional(self.pool())
        .await
        .map_err(AppError::from)
    }

    pub(crate) async fn upsert_ai_manga_prefs(
        &self,
        manga_id: i64,
        source_lang: &str,
        target_lang: Option<&str>,
        reading_direction: &str,
    ) -> Result<(), AppError> {
        let now = now_unix_secs();
        sqlx::query(
            "INSERT INTO ai_manga_prefs (manga_id, source_lang, target_lang, reading_direction, updated_at)
             VALUES (?, ?, ?, ?, ?)
             ON CONFLICT(manga_id) DO UPDATE SET
                source_lang = excluded.source_lang,
                target_lang = excluded.target_lang,
                reading_direction = excluded.reading_direction,
                updated_at = excluded.updated_at",
        )
        .bind(manga_id)
        .bind(source_lang)
        .bind(target_lang)
        .bind(reading_direction)
        .bind(now)
        .execute(self.pool())
        .await?;
        Ok(())
    }
}
