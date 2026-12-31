use std::collections::HashSet;

use mangacore::ChapterRef;
use mangacore::pipeline::constants::NOTIFICATION_LIST_MAX;
use sqlx::FromRow;

use crate::error::AppError;
use crate::repo::manga::MangaRow;
use crate::repo::{Database, now_unix_secs};

fn max_stored_notifications() -> i64 {
    i64::try_from(NOTIFICATION_LIST_MAX).unwrap_or(100)
}

#[derive(Debug, Clone, FromRow)]
pub(crate) struct NotificationRow {
    pub id: i64,
    pub manga_id: i64,
    pub manga_title: String,
    pub cover_url: Option<String>,
    pub manga_url: String,
    pub chapter_range: String,
    pub latest_chapter_url: String,
    pub chapter_count: i64,
    pub read: i64,
    pub created_at: i64,
    pub kind: String,
    pub chapter_key: Option<String>,
    pub chapter_name: Option<String>,
    pub status: String,
    pub error_code: Option<String>,
    pub can_open_webview: i64,
    pub priority: i64,
    pub detail_json: Option<String>,
}

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct UpdateErrorSummaryEntry {
    pub manga_id: i64,
    pub title: String,
    pub error_code: String,
    pub domain: String,
}

#[derive(Debug, Clone)]
pub(crate) struct ChapterExtractionNotification<'a> {
    pub manga_id: i64,
    pub manga_title: &'a str,
    pub cover_url: Option<&'a str>,
    pub manga_url: &'a str,
    pub chapter_key: &'a str,
    pub chapter_name: &'a str,
    pub chapter_url: &'a str,
    pub status: &'a str,
    pub error_code: Option<&'a str>,
    pub can_open_webview: i64,
}

pub(crate) fn format_chapter_range(chapters: &[ChapterRef]) -> String {
    let Some(first) = chapters.first() else {
        return String::new();
    };
    if chapters.len() == 1 {
        let trimmed = first.name.trim();
        if !trimmed.is_empty() {
            return trimmed.to_owned();
        }
        return first
            .number
            .map_or_else(|| "New Chapter".to_owned(), format_chapter_number);
    }

    let Some(last) = chapters.last() else {
        return first.name.trim().to_owned();
    };

    let first_num = first
        .number
        .or_else(|| mangacore::extract_chapter_number(&first.name));
    let last_num = last
        .number
        .or_else(|| mangacore::extract_chapter_number(&last.name));

    if let (Some(a), Some(b)) = (first_num, last_num) {
        let low = a.min(b);
        let high = a.max(b);
        if (low - high).abs() < f32::EPSILON {
            return format_chapter_number(low);
        }
        return format!(
            "{}–{}",
            format_chapter_number(low),
            format_chapter_number(high)
        );
    }

    let a_name = first.name.trim();
    let b_name = last.name.trim();
    if a_name.is_empty() || b_name.is_empty() || a_name == b_name {
        format!("{} chapters", chapters.len())
    } else {
        format!("{a_name} – {b_name}")
    }
}

fn format_chapter_number(n: f32) -> String {
    let rounded = n.round();
    if (n - rounded).abs() < 1e-4 {
        format!("{rounded:.0}")
    } else {
        let formatted = format!("{n:.2}");
        formatted
            .trim_end_matches('0')
            .trim_end_matches('.')
            .to_owned()
    }
}

fn split_range_bounds(range: &str) -> (String, String) {
    let trimmed = range.trim();
    if let Some((a, b)) = trimmed
        .split_once(" – ")
        .or_else(|| trimmed.split_once('–'))
    {
        return (a.trim().to_owned(), b.trim().to_owned());
    }
    (trimmed.to_owned(), trimmed.to_owned())
}

fn merge_chapter_ranges(existing_range: &str, new_range: &str) -> String {
    let existing = existing_range.trim();
    let fresh = new_range.trim();
    if existing.is_empty() {
        return fresh.to_owned();
    }
    if fresh.is_empty() || existing == fresh {
        return existing.to_owned();
    }
    let (start_a, end_a) = split_range_bounds(existing);
    let (start_b, end_b) = split_range_bounds(fresh);
    if let (Some(a), Some(b)) = (
        mangacore::extract_chapter_number(&start_a).or_else(|| start_a.parse::<f32>().ok()),
        mangacore::extract_chapter_number(&end_b).or_else(|| end_b.parse::<f32>().ok()),
    ) {
        let existing_high = mangacore::extract_chapter_number(&end_a)
            .or_else(|| end_a.parse::<f32>().ok())
            .unwrap_or(a);
        let fresh_low = mangacore::extract_chapter_number(&start_b)
            .or_else(|| start_b.parse::<f32>().ok())
            .unwrap_or(b);
        let low = a.min(existing_high).min(fresh_low).min(b);
        let high = a.max(existing_high).max(fresh_low).max(b);
        if (low - high).abs() < f32::EPSILON {
            return format_chapter_number(low);
        }
        return format!(
            "{}–{}",
            format_chapter_number(low),
            format_chapter_number(high)
        );
    }
    if start_a == end_b {
        start_a
    } else {
        format!("{start_a} – {end_b}")
    }
}

impl Database {
    pub(crate) async fn filter_unnotified_chapters(
        &self,
        manga_id: i64,
        discovered: &[ChapterRef],
    ) -> Result<Vec<ChapterRef>, AppError> {
        if discovered.is_empty() {
            return Ok(Vec::new());
        }

        let already: HashSet<String> = sqlx::query_as::<_, (String,)>(
            "SELECT chapter_url FROM notified_chapter WHERE manga_id = ?",
        )
        .bind(manga_id)
        .fetch_all(self.pool())
        .await?
        .into_iter()
        .map(|(u,)| u.trim_end_matches('/').to_owned())
        .collect();

        Ok(discovered
            .iter()
            .filter(|ch| !already.contains(ch.url.as_str().trim_end_matches('/')))
            .cloned()
            .collect())
    }

    async fn prune_excess_notifications(
        tx: &mut sqlx::Transaction<'_, sqlx::Sqlite>,
    ) -> Result<(), AppError> {
        sqlx::query(
            "DELETE FROM notification
             WHERE id NOT IN (
                 SELECT id FROM notification ORDER BY priority DESC, read ASC, created_at DESC, id DESC LIMIT ?
             )",
        )
        .bind(max_stored_notifications())
        .execute(&mut **tx)
        .await?;
        Ok(())
    }

    async fn upsert_chapter_update_row(
        tx: &mut sqlx::Transaction<'_, sqlx::Sqlite>,
        manga: &MangaRow,
        chapter_range: &str,
        latest_url: &str,
        chapter_count: i64,
        now: i64,
    ) -> Result<(i64, String, i64), AppError> {
        let existing: Option<(i64, String, i64, i64)> = sqlx::query_as(
            "SELECT id, chapter_range, chapter_count, read
             FROM notification
             WHERE manga_id = ? AND kind = 'chapter_update'
             ORDER BY created_at DESC, id DESC
             LIMIT 1",
        )
        .bind(manga.id)
        .fetch_optional(&mut **tx)
        .await?;

        if let Some((id, prev_range, prev_count, prev_read)) = existing {
            let (merged_range, merged_count) = if prev_read == 0 {
                (
                    merge_chapter_ranges(&prev_range, chapter_range),
                    prev_count.saturating_add(chapter_count),
                )
            } else {
                (chapter_range.to_owned(), chapter_count)
            };
            sqlx::query(
                "UPDATE notification
                 SET manga_title = ?, cover_url = ?, manga_url = ?, chapter_range = ?,
                     latest_chapter_url = ?, chapter_count = ?, read = 0, created_at = ?
                 WHERE id = ?",
            )
            .bind(&manga.title)
            .bind(manga.cover_url.as_deref())
            .bind(&manga.url)
            .bind(&merged_range)
            .bind(latest_url)
            .bind(merged_count)
            .bind(now)
            .bind(id)
            .execute(&mut **tx)
            .await?;
            sqlx::query(
                "DELETE FROM notification WHERE manga_id = ? AND kind = 'chapter_update' AND id != ?",
            )
            .bind(manga.id)
            .bind(id)
            .execute(&mut **tx)
            .await?;
            return Ok((id, merged_range, merged_count));
        }

        let res = sqlx::query(
            "INSERT INTO notification
                (manga_id, manga_title, cover_url, manga_url, chapter_range, latest_chapter_url, chapter_count, read, created_at, kind)
             VALUES (?, ?, ?, ?, ?, ?, ?, 0, ?, 'chapter_update')",
        )
        .bind(manga.id)
        .bind(&manga.title)
        .bind(manga.cover_url.as_deref())
        .bind(&manga.url)
        .bind(chapter_range)
        .bind(latest_url)
        .bind(chapter_count)
        .bind(now)
        .execute(&mut **tx)
        .await?;
        Ok((
            res.last_insert_rowid(),
            chapter_range.to_owned(),
            chapter_count,
        ))
    }

    pub(crate) async fn record_chapter_notification(
        &self,
        manga: &MangaRow,
        discovered: &[ChapterRef],
    ) -> Result<Option<NotificationRow>, AppError> {
        let fresh = self
            .filter_unnotified_chapters(manga.id, discovered)
            .await?;
        if fresh.is_empty() {
            return Ok(None);
        }

        let now = now_unix_secs();
        let chapter_range = format_chapter_range(&fresh);
        let latest_url = fresh
            .last()
            .map_or_else(|| manga.url.clone(), |c| c.url.as_str().to_owned());
        let chapter_count = i64::try_from(fresh.len()).unwrap_or(i64::MAX);

        let mut tx = self.pool().begin().await?;
        for ch in &fresh {
            sqlx::query(
                "INSERT INTO notified_chapter (manga_id, chapter_url, notified_at)
                 VALUES (?, ?, ?)
                 ON CONFLICT(manga_id, chapter_url) DO NOTHING",
            )
            .bind(manga.id)
            .bind(ch.url.as_str().trim_end_matches('/'))
            .bind(now)
            .execute(&mut *tx)
            .await?;
        }

        let (row_id, final_range, final_count) = Self::upsert_chapter_update_row(
            &mut tx,
            manga,
            &chapter_range,
            &latest_url,
            chapter_count,
            now,
        )
        .await?;
        Self::prune_excess_notifications(&mut tx).await?;
        tx.commit().await?;

        Ok(Some(NotificationRow {
            id: row_id,
            manga_id: manga.id,
            manga_title: manga.title.clone(),
            cover_url: manga.cover_url.clone(),
            manga_url: manga.url.clone(),
            chapter_range: final_range,
            latest_chapter_url: latest_url,
            chapter_count: final_count,
            read: 0,
            created_at: now,
            kind: "chapter_update".to_owned(),
            chapter_key: None,
            chapter_name: None,
            status: "ready".to_owned(),
            error_code: None,
            can_open_webview: 0,
            priority: 0,
            detail_json: None,
        }))
    }

    pub(crate) async fn upsert_update_action_required(
        &self,
        manga: &MangaRow,
        error_code: &str,
    ) -> Result<i64, AppError> {
        let now = now_unix_secs();
        let mut tx = self.pool().begin().await?;
        let existing: Option<(i64,)> = sqlx::query_as(
            "SELECT id FROM notification
             WHERE manga_id = ? AND kind = 'update_action_required'
             ORDER BY created_at DESC, id DESC
             LIMIT 1",
        )
        .bind(manga.id)
        .fetch_optional(&mut *tx)
        .await?;

        let row_id = if let Some((id,)) = existing {
            sqlx::query(
                "UPDATE notification
                 SET manga_title = ?, cover_url = ?, manga_url = ?, chapter_range = ?,
                     latest_chapter_url = ?, chapter_count = 1, read = 0, created_at = ?,
                     status = 'action_required', error_code = ?, can_open_webview = 1,
                     priority = 1, detail_json = NULL
                 WHERE id = ?",
            )
            .bind(&manga.title)
            .bind(manga.cover_url.as_deref())
            .bind(&manga.url)
            .bind(error_code)
            .bind(&manga.url)
            .bind(now)
            .bind(error_code)
            .bind(id)
            .execute(&mut *tx)
            .await?;
            sqlx::query(
                "DELETE FROM notification
                 WHERE manga_id = ? AND kind = 'update_action_required' AND id != ?",
            )
            .bind(manga.id)
            .bind(id)
            .execute(&mut *tx)
            .await?;
            id
        } else {
            let res = sqlx::query(
                "INSERT INTO notification
                    (manga_id, manga_title, cover_url, manga_url, chapter_range, latest_chapter_url,
                     chapter_count, read, created_at, kind, status, error_code, can_open_webview, priority)
                 VALUES (?, ?, ?, ?, ?, ?, 1, 0, ?, 'update_action_required', 'action_required', ?, 1, 1)",
            )
            .bind(manga.id)
            .bind(&manga.title)
            .bind(manga.cover_url.as_deref())
            .bind(&manga.url)
            .bind(error_code)
            .bind(&manga.url)
            .bind(now)
            .bind(error_code)
            .execute(&mut *tx)
            .await?;
            res.last_insert_rowid()
        };
        Self::prune_excess_notifications(&mut tx).await?;
        tx.commit().await?;
        Ok(row_id)
    }

    pub(crate) async fn clear_update_action_required_for_manga(
        &self,
        manga_id: i64,
    ) -> Result<(), AppError> {
        sqlx::query(
            "DELETE FROM notification WHERE manga_id = ? AND kind = 'update_action_required'",
        )
        .bind(manga_id)
        .execute(self.pool())
        .await?;
        Ok(())
    }

    pub(crate) async fn upsert_update_error_summary(
        &self,
        entries: &[UpdateErrorSummaryEntry],
    ) -> Result<Option<i64>, AppError> {
        let Some(first) = entries.first() else {
            return Ok(None);
        };
        let now = now_unix_secs();
        let detail_json = serde_json::to_string(entries).unwrap_or_else(|_| "[]".to_owned());
        let count = i64::try_from(entries.len()).unwrap_or(i64::MAX);
        let first_url = sqlx::query_as::<_, (String, Option<String>)>(
            "SELECT url, cover_url FROM manga WHERE id = ?",
        )
        .bind(first.manga_id)
        .fetch_optional(self.pool())
        .await?
        .unwrap_or_else(|| (String::new(), None));

        let mut tx = self.pool().begin().await?;
        sqlx::query("DELETE FROM notification WHERE kind = 'update_error_summary'")
            .execute(&mut *tx)
            .await?;
        let res = sqlx::query(
            "INSERT INTO notification
                (manga_id, manga_title, cover_url, manga_url, chapter_range, latest_chapter_url,
                 chapter_count, read, created_at, kind, status, error_code, can_open_webview, priority, detail_json)
             VALUES (?, ?, ?, ?, ?, ?, ?, 0, ?, 'update_error_summary', 'failed', ?, 0, 0, ?)",
        )
        .bind(first.manga_id)
        .bind(&first.title)
        .bind(first_url.1.as_deref())
        .bind(&first_url.0)
        .bind(&first.error_code)
        .bind(&first_url.0)
        .bind(count)
        .bind(now)
        .bind(&first.error_code)
        .bind(&detail_json)
        .execute(&mut *tx)
        .await?;
        Self::prune_excess_notifications(&mut tx).await?;
        tx.commit().await?;
        Ok(Some(res.last_insert_rowid()))
    }

    pub(crate) async fn upsert_chapter_extraction_notification(
        &self,
        item: &ChapterExtractionNotification<'_>,
    ) -> Result<i64, AppError> {
        if item.status == "ready" {
            sqlx::query(
                "DELETE FROM notification
                 WHERE manga_id = ? AND kind = 'chapter_extraction' AND status = 'ready'",
            )
            .bind(item.manga_id)
            .execute(self.pool())
            .await?;
            return Ok(0);
        }

        let now = now_unix_secs();
        let mut tx = self.pool().begin().await?;
        let existing: Option<(i64, Option<String>, String, i64, i64)> = sqlx::query_as(
            "SELECT id, chapter_key, chapter_range, chapter_count, read
             FROM notification
             WHERE manga_id = ? AND kind = 'chapter_extraction' AND status = ?
             ORDER BY created_at DESC, id DESC
             LIMIT 1",
        )
        .bind(item.manga_id)
        .bind(item.status)
        .fetch_optional(&mut *tx)
        .await?;

        let row_id = if let Some((id, prev_key, prev_range, prev_count, prev_read)) = existing {
            let same_chapter = prev_key.as_deref() == Some(item.chapter_key);
            let (merged_range, merged_count) = if prev_read == 0 && !same_chapter {
                (
                    merge_chapter_ranges(&prev_range, item.chapter_name),
                    prev_count.saturating_add(1),
                )
            } else {
                (item.chapter_name.to_owned(), 1)
            };
            sqlx::query(
                "UPDATE notification
                 SET manga_title = ?, cover_url = ?, manga_url = ?, chapter_range = ?,
                     chapter_key = ?, chapter_name = ?, latest_chapter_url = ?, chapter_count = ?,
                     status = ?, error_code = ?, can_open_webview = ?, read = 0, created_at = ?
                 WHERE id = ?",
            )
            .bind(item.manga_title)
            .bind(item.cover_url)
            .bind(item.manga_url)
            .bind(&merged_range)
            .bind(item.chapter_key)
            .bind(item.chapter_name)
            .bind(item.chapter_url)
            .bind(merged_count)
            .bind(item.status)
            .bind(item.error_code)
            .bind(item.can_open_webview)
            .bind(now)
            .bind(id)
            .execute(&mut *tx)
            .await?;
            sqlx::query(
                "DELETE FROM notification
                 WHERE manga_id = ? AND kind = 'chapter_extraction' AND status = ? AND id != ?",
            )
            .bind(item.manga_id)
            .bind(item.status)
            .bind(id)
            .execute(&mut *tx)
            .await?;
            id
        } else {
            let res = sqlx::query(
                "INSERT INTO notification
                    (manga_id, manga_title, cover_url, manga_url, chapter_range, latest_chapter_url,
                     chapter_count, read, created_at, kind, chapter_key, chapter_name, status, error_code, can_open_webview)
                 VALUES (?, ?, ?, ?, ?, ?, 1, 0, ?, 'chapter_extraction', ?, ?, ?, ?, ?)",
            )
            .bind(item.manga_id)
            .bind(item.manga_title)
            .bind(item.cover_url)
            .bind(item.manga_url)
            .bind(item.chapter_name)
            .bind(item.chapter_url)
            .bind(now)
            .bind(item.chapter_key)
            .bind(item.chapter_name)
            .bind(item.status)
            .bind(item.error_code)
            .bind(item.can_open_webview)
            .execute(&mut *tx)
            .await?;
            res.last_insert_rowid()
        };

        Self::prune_excess_notifications(&mut tx).await?;
        tx.commit().await?;
        Ok(row_id)
    }

    pub(crate) async fn purge_ready_extraction_notifications(
        pool: &sqlx::SqlitePool,
    ) -> Result<(), AppError> {
        sqlx::query(
            "DELETE FROM notification WHERE kind = 'chapter_extraction' AND status = 'ready'",
        )
        .execute(pool)
        .await?;
        Ok(())
    }

    pub(crate) async fn list_notifications(&self) -> Result<Vec<NotificationRow>, AppError> {
        let rows = sqlx::query_as::<_, NotificationRow>(
            "SELECT n.*
             FROM notification n
             INNER JOIN manga m ON m.id = n.manga_id
             WHERE m.hidden = 0
               AND NOT (n.kind = 'chapter_extraction' AND n.status = 'ready')
             ORDER BY n.priority DESC, n.read ASC, n.created_at DESC, n.id DESC
             LIMIT ?",
        )
        .bind(max_stored_notifications())
        .fetch_all(self.pool())
        .await?;
        Ok(rows)
    }

    pub(crate) async fn mark_notification_read(&self, id: i64) -> Result<(), AppError> {
        sqlx::query("UPDATE notification SET read = 1 WHERE id = ?")
            .bind(id)
            .execute(self.pool())
            .await?;
        Ok(())
    }

    pub(crate) async fn mark_all_notifications_read(&self) -> Result<(), AppError> {
        sqlx::query("UPDATE notification SET read = 1 WHERE read = 0")
            .execute(self.pool())
            .await?;
        Ok(())
    }

    pub(crate) async fn delete_notification(&self, id: i64) -> Result<(), AppError> {
        sqlx::query("DELETE FROM notification WHERE id = ?")
            .bind(id)
            .execute(self.pool())
            .await?;
        Ok(())
    }

    pub(crate) async fn clear_notifications(&self) -> Result<(), AppError> {
        sqlx::query("DELETE FROM notification")
            .execute(self.pool())
            .await?;
        Ok(())
    }
}
