use async_trait::async_trait;
use mangacore::pipeline::{
    CanvasMethodHint, StructuralRuleEntry, StructuralRuleKey, StructuralRuleStore,
};
use sqlx::FromRow;

use crate::repo::Database;

#[derive(Debug, Clone, FromRow)]
struct StructuralRuleRow {
    structural_key: String,
    winning_layer: i64,
    canvas_method_hint: Option<String>,
    hit_count: i64,
    updated_at: i64,
}

#[derive(Debug, Clone)]
pub(crate) struct SqliteStructuralRuleStore {
    db: Database,
}

impl SqliteStructuralRuleStore {
    pub(crate) fn new(db: Database) -> Self {
        Self { db }
    }
}

#[async_trait]
impl StructuralRuleStore for SqliteStructuralRuleStore {
    async fn get(&self, key: &StructuralRuleKey) -> Option<StructuralRuleEntry> {
        let row = sqlx::query_as::<_, StructuralRuleRow>(
            "SELECT structural_key, winning_layer, canvas_method_hint, hit_count, updated_at
             FROM structural_rule_cache
             WHERE structural_key = ?
             LIMIT 1",
        )
        .bind(key.as_str())
        .fetch_optional(self.db.pool())
        .await
        .ok()??;
        Some(StructuralRuleEntry {
            structural_key: row.structural_key,
            winning_layer: u8::try_from(row.winning_layer).unwrap_or(1),
            canvas_method_hint: row
                .canvas_method_hint
                .as_deref()
                .and_then(CanvasMethodHint::from_storage_str),
            hit_count: u64::try_from(row.hit_count).unwrap_or(1),
            updated_at: row.updated_at,
        })
    }

    async fn upsert(&self, entry: StructuralRuleEntry) {
        let hint = entry
            .canvas_method_hint
            .map(CanvasMethodHint::as_storage_str);
        let _ = sqlx::query(
            "INSERT INTO structural_rule_cache (structural_key, winning_layer, canvas_method_hint, hit_count, updated_at)
             VALUES (?, ?, ?, ?, ?)
             ON CONFLICT(structural_key) DO UPDATE SET
                winning_layer = excluded.winning_layer,
                canvas_method_hint = excluded.canvas_method_hint,
                hit_count = structural_rule_cache.hit_count + 1,
                updated_at = excluded.updated_at",
        )
        .bind(&entry.structural_key)
        .bind(i64::from(entry.winning_layer))
        .bind(hint)
        .bind(i64::try_from(entry.hit_count).unwrap_or(1))
        .bind(entry.updated_at)
        .execute(self.db.pool())
        .await;
    }

    async fn invalidate(&self, key: &StructuralRuleKey) {
        let _ = sqlx::query("DELETE FROM structural_rule_cache WHERE structural_key = ?")
            .bind(key.as_str())
            .execute(self.db.pool())
            .await;
    }
}
