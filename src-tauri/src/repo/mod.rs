pub(crate) mod ai_translate;
pub(crate) mod bookmark;
pub(crate) mod diagnostics;
pub(crate) mod domain_rules;
pub(crate) mod extraction_jobs;
pub(crate) mod history;
pub(crate) mod host_clearance;
pub(crate) mod host_login;
pub(crate) mod manga;
pub(crate) mod notification;
pub(crate) mod session;
pub(crate) mod settings;
pub(crate) mod site_profiles;
pub(crate) mod sources;
pub(crate) mod structural_rules;
pub(crate) mod url_discovery;
pub(crate) mod url_extension_history;

use std::path::{Path, PathBuf};
use std::time::Duration;

use sha2::{Digest, Sha384};
use sqlx::SqlitePool;
use sqlx::migrate::Migrator;
use sqlx::sqlite::{SqliteConnectOptions, SqliteJournalMode, SqlitePoolOptions, SqliteSynchronous};

use crate::error::AppError;

static MIGRATOR: Migrator = sqlx::migrate!("./migrations");

#[derive(Debug, Clone)]
pub(crate) struct Database {
    pool: SqlitePool,
    db_path: Option<PathBuf>,
}

impl Database {
    pub(crate) async fn open(path: &Path) -> Result<Self, AppError> {
        if let Some(parent) = path.parent() {
            tokio::fs::create_dir_all(parent)
                .await
                .map_err(|e| AppError::Db {
                    message: format!("failed to create db directory: {e}"),
                })?;
        }

        let opts = SqliteConnectOptions::new()
            .filename(path)
            .create_if_missing(true)
            .foreign_keys(true)
            .busy_timeout(Duration::from_secs(5))
            .journal_mode(SqliteJournalMode::Wal)
            .synchronous(SqliteSynchronous::Normal);

        let pool = SqlitePoolOptions::new()
            .max_connections(8)
            .connect_with(opts)
            .await?;

        Self::migrate_and_wrap(pool, Some(path.to_path_buf())).await
    }

    #[cfg(test)]
    pub(crate) async fn open_in_memory() -> Result<Self, AppError> {
        use std::str::FromStr;
        let opts = SqliteConnectOptions::from_str("sqlite::memory:")
            .expect("static sqlite memory url is valid")
            .foreign_keys(true);

        let pool = SqlitePoolOptions::new()
            .max_connections(1)
            .connect_with(opts)
            .await?;

        Self::migrate_and_wrap(pool, None).await
    }

    async fn migrate_and_wrap(
        pool: SqlitePool,
        db_path: Option<PathBuf>,
    ) -> Result<Self, AppError> {
        Self::reconcile_line_ending_checksums(&pool).await?;
        MIGRATOR.run(&pool).await.map_err(|e| AppError::Db {
            message: format!("migration failed: {e}"),
        })?;
        Self::canonicalize_legacy_source_keys(&pool).await?;
        Self::purge_ready_extraction_notifications(&pool).await?;
        Ok(Self { pool, db_path })
    }

    async fn canonicalize_legacy_source_keys(pool: &SqlitePool) -> Result<(), AppError> {
        const MARKER_KEY: &str = "source_key_canon_v1";
        let already: Option<(String,)> =
            sqlx::query_as("SELECT value FROM settings WHERE key = ? LIMIT 1")
                .bind(MARKER_KEY)
                .fetch_optional(pool)
                .await?;
        if already.is_some() {
            return Ok(());
        }

        let sources: Vec<(i64, String, String)> =
            sqlx::query_as("SELECT id, source_key, base_url FROM saved_source")
                .fetch_all(pool)
                .await?;
        for (id, current_key, base_url) in sources {
            if let Ok(parsed) = url::Url::parse(base_url.trim())
                && let Some(host) = parsed.host_str()
            {
                let bare = mangacore::normalize_host_key(host);
                if bare.is_empty() {
                    continue;
                }
                let canonical = format!("host:{bare}");
                if canonical != current_key {
                    let _ = sqlx::query(
                        "UPDATE OR IGNORE saved_source SET source_key = ? WHERE id = ?",
                    )
                    .bind(&canonical)
                    .bind(id)
                    .execute(pool)
                    .await?;
                }
            }
        }

        let manga_rows: Vec<(i64, String, String)> =
            sqlx::query_as("SELECT id, site, url FROM manga")
                .fetch_all(pool)
                .await?;
        for (id, site, url) in manga_rows {
            if site.starts_with("generic:") || site.starts_with("local:") {
                continue;
            }
            if let Ok(parsed) = url::Url::parse(url.trim())
                && let Some(host) = parsed.host_str()
            {
                let bare = mangacore::normalize_host_key(host);
                if !bare.is_empty() {
                    let canonical = format!("generic:{bare}");
                    sqlx::query("UPDATE manga SET site = ? WHERE id = ?")
                        .bind(&canonical)
                        .bind(id)
                        .execute(pool)
                        .await?;
                }
            }
        }

        sqlx::query("INSERT OR REPLACE INTO settings (key, value) VALUES (?, '1')")
            .bind(MARKER_KEY)
            .execute(pool)
            .await?;
        Ok(())
    }

    async fn reconcile_line_ending_checksums(pool: &SqlitePool) -> Result<(), AppError> {
        let has_table: Option<(i64,)> = sqlx::query_as(
            "SELECT 1 FROM sqlite_master WHERE type = 'table' AND name = '_sqlx_migrations' LIMIT 1",
        )
        .fetch_optional(pool)
        .await?;
        if has_table.is_none() {
            return Ok(());
        }

        let applied: Vec<(i64, Vec<u8>)> = sqlx::query_as(
            "SELECT version, checksum FROM _sqlx_migrations WHERE success = 1 ORDER BY version",
        )
        .fetch_all(pool)
        .await?;

        for (version, stored_checksum) in applied {
            let Some(migration) = MIGRATOR.iter().find(|m| m.version == version) else {
                continue;
            };
            let expected = migration.checksum.as_ref();
            if stored_checksum.as_slice() == expected {
                continue;
            }

            let lf_sql = migration.sql.replace("\r\n", "\n");
            let crlf_sql = lf_sql.replace('\n', "\r\n");
            let lf_digest = Sha384::digest(lf_sql.as_bytes());
            let crlf_digest = Sha384::digest(crlf_sql.as_bytes());

            if stored_checksum.as_slice() == lf_digest.as_slice()
                || stored_checksum.as_slice() == crlf_digest.as_slice()
            {
                sqlx::query("UPDATE _sqlx_migrations SET checksum = ? WHERE version = ?")
                    .bind(expected)
                    .bind(version)
                    .execute(pool)
                    .await?;
            }
        }

        Ok(())
    }

    pub(crate) fn pool(&self) -> &SqlitePool {
        &self.pool
    }

    pub(crate) async fn checkpoint_wal_truncate(&self) {
        let _ = sqlx::query("PRAGMA wal_checkpoint(TRUNCATE)")
            .execute(&self.pool)
            .await;
        let _ = sqlx::query("PRAGMA optimize").execute(&self.pool).await;
    }

    pub(crate) async fn checkpoint_and_backup(&self) -> Result<Option<PathBuf>, AppError> {
        sqlx::query("PRAGMA wal_checkpoint(TRUNCATE)")
            .execute(&self.pool)
            .await?;

        let backup_path = if let Some(path) = self.db_path.as_ref() {
            if tokio::fs::try_exists(path).await.unwrap_or(false) {
                let bak = path.with_extension("db.pre-update.bak");
                let tmp = path.with_extension("db.pre-update.bak.tmp");
                tokio::fs::copy(path, &tmp)
                    .await
                    .map_err(|e| AppError::Db {
                        message: format!("failed to copy pre-update database backup: {e}"),
                    })?;
                if let Err(err) = tokio::fs::rename(&tmp, &bak).await {
                    let _ = tokio::fs::remove_file(&tmp).await;
                    return Err(AppError::Db {
                        message: format!("failed to commit pre-update database backup: {err}"),
                    });
                }
                Some(bak)
            } else {
                None
            }
        } else {
            None
        };

        Ok(backup_path)
    }

    #[cfg(test)]
    pub(crate) async fn close(&self) {
        self.pool.close().await;
    }
}

pub(crate) fn now_unix_secs() -> i64 {
    let secs = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs();
    i64::try_from(secs).unwrap_or(i64::MAX)
}

#[cfg(test)]
mod tests {
    use mangacore::{ChapterRef, Manga, SiteId};
    use url::Url;

    use super::*;
    use crate::settings::{Settings, Theme};

    fn ch(url: &str, name: &str, number: Option<f32>) -> ChapterRef {
        ChapterRef::simple(Url::parse(url).unwrap(), name.to_owned(), number)
    }

    #[tokio::test]
    async fn round_trips_manga_history_and_settings() {
        let db = Database::open_in_memory().await.unwrap();
        let manga = Manga::minimal(
            Url::parse("https://example.com/series/demo-1").unwrap(),
            SiteId::generic("example.com"),
            "Demo Manga".to_owned(),
            Some(Url::parse("https://cdn.example.com/demo.jpg").unwrap()),
            vec![
                ch(
                    "https://example.com/series/demo-1-chap-1",
                    "Chapter 1",
                    Some(1.0),
                ),
                ch(
                    "https://example.com/series/demo-1-chap-2",
                    "Chapter 2",
                    Some(2.0),
                ),
            ],
        );

        let id = db.upsert_manga(&manga).await.unwrap();
        let loaded = db.get_manga_by_id(id).await.unwrap().unwrap();
        assert_eq!(loaded.title, "Demo Manga");

        let chaps = db.list_chapters(id).await.unwrap();
        assert_eq!(chaps.len(), 2);

        db.save_history(
            id,
            "https://example.com/series/demo-1-chap-1",
            "Chapter 1",
            0.42,
            3,
        )
        .await
        .unwrap();

        let hist = db.list_history().await.unwrap();
        assert_eq!(hist.len(), 1);
        assert_eq!(hist[0].manga_id, id);
        assert_eq!(hist[0].page_index, 3);

        let last_dest = db.get_last_reading_destination().await.unwrap().unwrap();
        assert_eq!(last_dest.manga_id, id);
        assert_eq!(last_dest.page_index, 3);

        let s = Settings {
            theme: Theme::Dark,
            ..Settings::default()
        };
        db.save_settings(&s).await.unwrap();
        assert_eq!(db.load_settings().await.unwrap().theme, Theme::Dark);

        db.mark_chapter_read(id, "https://example.com/series/demo-1-chap-1")
            .await
            .unwrap();
        let mut updated = manga;
        updated.chapters[1].url =
            Url::parse("https://example.com/series/demo-1-chap-2-fixed").unwrap();
        db.upsert_manga(&updated).await.unwrap();
        let after = db.list_chapters(id).await.unwrap();
        assert_eq!(after.len(), 2, "stale chapter slug must be pruned");
        assert_eq!(after[0].read, 1, "existing read flag must be preserved");
        assert_eq!(
            after[1].url,
            "https://example.com/series/demo-1-chap-2-fixed"
        );

        db.save_history(
            id,
            "https://example.com/series/demo-1-chap-1",
            "Chapter 1",
            f64::NAN,
            -5,
        )
        .await
        .unwrap();
        let progress = db.get_history_for_manga(id).await.unwrap().unwrap();
        assert!((progress.scroll_ratio - 0.0).abs() < f64::EPSILON);
        assert_eq!(progress.page_index, 0);

        let same = db.record_update_check(id, &updated).await.unwrap();
        assert!(
            same.is_empty(),
            "known latest chapter must not flag has_new"
        );

        updated.chapters.push(ch(
            "https://example.com/series/demo-1-chap-3",
            "Chapter 3",
            Some(3.0),
        ));
        updated.chapters.push(ch(
            "https://example.com/series/demo-1-chap-4",
            "Chapter 4",
            Some(4.0),
        ));
        let discovered = db.record_update_check(id, &updated).await.unwrap();
        assert_eq!(discovered.len(), 2);
        assert_eq!(discovered[0].name, "Chapter 3");
        assert_eq!(discovered[1].name, "Chapter 4");
    }

    #[tokio::test]
    async fn bookmarks_priority_and_notification_deduplication_work() {
        use crate::repo::bookmark::BookmarkSort;

        let db = Database::open_in_memory().await.unwrap();
        let hist_only = Manga::minimal(
            Url::parse("https://example.com/series/hist-only").unwrap(),
            SiteId::generic("example.com"),
            "Alpha History".to_owned(),
            None,
            vec![ch(
                "https://example.com/series/hist-only-1",
                "Chapter 1",
                Some(1.0),
            )],
        );
        let bookmarked = Manga::minimal(
            Url::parse("https://example.com/series/fav-manga").unwrap(),
            SiteId::generic("example.com"),
            "Beta Bookmark".to_owned(),
            None,
            vec![ch(
                "https://example.com/series/fav-119",
                "Chapter 119",
                Some(119.0),
            )],
        );

        let id_hist = db.upsert_manga(&hist_only).await.unwrap();
        let id_fav = db.upsert_manga(&bookmarked).await.unwrap();
        db.save_history(
            id_hist,
            "https://example.com/series/hist-only-1",
            "Chapter 1",
            0.2,
            1,
        )
        .await
        .unwrap();

        assert!(db.toggle_bookmark(id_fav).await.unwrap());
        assert!(db.is_bookmarked(id_fav).await.unwrap());
        assert_eq!(
            db.list_bookmarks(BookmarkSort::Newest).await.unwrap().len(),
            1
        );

        let targets = db.list_targets_for_updates().await.unwrap();
        assert_eq!(targets.len(), 2);
        assert_eq!(targets[0].id, id_fav);
        assert_eq!(targets[1].id, id_hist);

        let fresh_chaps: Vec<ChapterRef> = (120..=125)
            .map(|n| {
                ChapterRef::simple(
                    Url::parse(&format!("https://example.com/series/fav-{n}")).unwrap(),
                    format!("Chapter {n}"),
                    Some(f32::from(u8::try_from(n).unwrap())),
                )
            })
            .collect();
        let row = db.get_manga_by_id(id_fav).await.unwrap().unwrap();
        let notif = db
            .record_chapter_notification(&row, &fresh_chaps)
            .await
            .unwrap()
            .expect("first discovery must create notification");
        assert_eq!(notif.chapter_range, "120–125");
        assert_eq!(notif.chapter_count, 6);

        let dup = db
            .record_chapter_notification(&row, &fresh_chaps)
            .await
            .unwrap();
        assert!(
            dup.is_none(),
            "already notified chapters must be deduplicated"
        );
        assert_eq!(db.list_notifications().await.unwrap().len(), 1);

        db.mark_notification_read(notif.id).await.unwrap();
        assert_eq!(db.list_notifications().await.unwrap()[0].read, 1);

        db.mark_manga_detected_webtoon(id_fav).await.unwrap();
        let updated_row = db.get_manga_by_id(id_fav).await.unwrap().unwrap();
        assert_eq!(updated_row.detected_webtoon, 1);
    }

    #[tokio::test]
    async fn pre_update_checkpoint_and_backup_preserves_history() {
        let dir =
            std::env::temp_dir().join(format!("rtmaga_db_update_test_{}", rand::random::<u64>()));
        let db_path = dir.join("rtmaga.db");

        let db = Database::open(&db_path).await.unwrap();
        let manga = Manga::minimal(
            Url::parse("https://example.com/series/backup-demo").unwrap(),
            SiteId::generic("example.com"),
            "Backup Demo".to_owned(),
            None,
            vec![ch(
                "https://example.com/series/backup-demo-chap-1",
                "Chapter 1",
                Some(1.0),
            )],
        );
        let id = db.upsert_manga(&manga).await.unwrap();
        db.save_history(
            id,
            "https://example.com/series/backup-demo-chap-1",
            "Chapter 1",
            0.75,
            4,
        )
        .await
        .unwrap();

        let backup = db
            .checkpoint_and_backup()
            .await
            .unwrap()
            .expect("backup file must be created");
        db.close().await;
        assert!(backup.exists(), "backup file must exist on disk");

        let reopened = Database::open(&backup).await.unwrap();
        let hist = reopened.list_history().await.unwrap();
        assert_eq!(hist.len(), 1);
        assert_eq!(hist[0].title, "Backup Demo");
        assert!((hist[0].scroll_ratio - 0.75).abs() < 1e-6);

        reopened.close().await;
        drop(reopened);
        let _ = tokio::fs::remove_dir_all(&dir).await;
    }

    #[tokio::test]
    async fn completed_hide_delete_and_crash_recovery_work() {
        use crate::repo::manga::HideAction;

        let db = Database::open_in_memory().await.unwrap();
        let mut series = Manga::minimal(
            Url::parse("https://example.com/series/complete-demo").unwrap(),
            SiteId::generic("example.com"),
            "Complete Demo".to_owned(),
            None,
            vec![
                ch(
                    "https://example.com/series/complete-demo-1",
                    "Chapter 1",
                    Some(1.0),
                ),
                ch(
                    "https://example.com/series/complete-demo-2",
                    "Chapter 2",
                    Some(2.0),
                ),
            ],
        );

        let id = db.upsert_manga(&series).await.unwrap();
        db.save_history(
            id,
            "https://example.com/series/complete-demo-2",
            "Chapter 2",
            0.9,
            10,
        )
        .await
        .unwrap();
        db.mark_chapter_read(id, "https://example.com/series/complete-demo-2")
            .await
            .unwrap();

        let hist = db.list_history().await.unwrap();
        assert_eq!(hist.len(), 1);
        assert_eq!(hist[0].is_completed, 1);
        assert_eq!(hist[0].unread_count, 1);

        series.chapters.push(ch(
            "https://example.com/series/complete-demo-3",
            "Chapter 3",
            Some(3.0),
        ));
        let fresh = db.record_update_check(id, &series).await.unwrap();
        assert_eq!(fresh.len(), 1);
        let hist_after = db.list_history().await.unwrap();
        assert_eq!(
            hist_after[0].is_completed, 0,
            "new chapter must move completed manga back to active"
        );

        db.upsert_reader_session(
            id,
            "https://example.com/series/complete-demo-2",
            "Chapter 2",
            0.55,
            6,
            "horizontal",
        )
        .await
        .unwrap();
        let rec = db.get_crash_recovery_session().await.unwrap().unwrap();
        assert_eq!(rec.manga_id, id);
        assert_eq!(rec.page_index, 6);
        assert_eq!(
            rec.reading_mode, "vertical",
            "legacy horizontal mode normalizes to vertical"
        );

        db.set_manga_hidden(id, HideAction::Hide).await.unwrap();
        assert!(db.list_history().await.unwrap().is_empty());
        assert_eq!(db.list_hidden_manga().await.unwrap().len(), 1);
        db.set_manga_hidden(id, HideAction::Unhide).await.unwrap();
        assert_eq!(db.list_history().await.unwrap().len(), 1);

        db.delete_manga_permanently(id).await.unwrap();
        assert!(db.get_manga_by_id(id).await.unwrap().is_none());
        assert!(db.get_crash_recovery_session().await.unwrap().is_none());
    }

    #[tokio::test]
    async fn diagnostic_redaction_strips_secrets() {
        use crate::repo::diagnostics::{NewDiagnosticLog, redact_sensitive};

        let db = Database::open_in_memory().await.unwrap();
        let redacted = redact_sensitive(
            "failed via socks5://alice:s3cr3t@proxy.example.com:1080?token=abc123&password=xyz",
        );
        assert!(
            !redacted.contains("s3cr3t"),
            "password in URL must be redacted"
        );
        assert!(!redacted.contains("abc123"), "token must be redacted");
        assert!(
            !redacted.contains("xyz"),
            "password query param must be redacted"
        );

        let first_id = db
            .record_diagnostic_log(&NewDiagnosticLog {
                level: "error".to_owned(),
                category: "timeout".to_owned(),
                message: "Timed out".to_owned(),
                detail: Some("token=secret999".to_owned()),
                source: Some("example.com".to_owned()),
                ..NewDiagnosticLog::default()
            })
            .await
            .unwrap();
        let dup_id = db
            .record_diagnostic_log(&NewDiagnosticLog {
                level: "error".to_owned(),
                category: "timeout".to_owned(),
                message: "Timed out".to_owned(),
                detail: None,
                source: Some("example.com".to_owned()),
                ..NewDiagnosticLog::default()
            })
            .await
            .unwrap();
        assert_eq!(first_id, dup_id);
        let logs = db.list_diagnostic_logs(10).await.unwrap();
        assert_eq!(logs.len(), 1);
        assert!(
            !logs[0]
                .detail
                .as_deref()
                .unwrap_or("")
                .contains("secret999")
        );
        db.record_diagnostic_log(&NewDiagnosticLog {
            level: "error".to_owned(),
            category: "timeout".to_owned(),
            message: "Connection reset".to_owned(),
            ..NewDiagnosticLog::default()
        })
        .await
        .unwrap();
        assert_eq!(db.list_diagnostic_logs(10).await.unwrap().len(), 2);
    }

    #[tokio::test]
    async fn scoped_cache_clear_and_settings_reset_preserve_user_data() {
        use crate::cache::ImageCache;
        use crate::cache::image::CacheEntryMeta;
        use crate::settings::SettingsSection;

        let db = Database::open_in_memory().await.unwrap();
        let manga = Manga::minimal(
            Url::parse("https://example.com/series/cache-demo").unwrap(),
            SiteId::generic("example.com"),
            "Cache Demo".to_owned(),
            None,
            vec![ch(
                "https://example.com/series/cache-demo-1",
                "Chapter 1",
                Some(1.0),
            )],
        );
        let id = db.upsert_manga(&manga).await.unwrap();
        db.save_history(
            id,
            "https://example.com/series/cache-demo-1",
            "Chapter 1",
            0.2,
            1,
        )
        .await
        .unwrap();

        let dir =
            std::env::temp_dir().join(format!("rtmaga_scoped_cache_{}", rand::random::<u64>()));
        let cache = ImageCache::new(dir.clone(), db.clone()).await.unwrap();
        let payload = bytes::Bytes::from_static(&[0x89, 0x50, 0x4E, 0x47, 0x00, 0x01]);
        cache
            .put(
                &ImageCache::key_for_url("https://cdn.example.com/1.png"),
                &payload,
                "image/png",
                512,
                CacheEntryMeta {
                    site: Some("example.com"),
                    manga_id: Some(id),
                    ..CacheEntryMeta::default()
                },
            )
            .await;
        cache
            .put(
                &ImageCache::key_for_url("https://cdn.other.example.org/2.png"),
                &payload,
                "image/png",
                512,
                CacheEntryMeta {
                    site: Some("other.example.org"),
                    manga_id: None,
                    ..CacheEntryMeta::default()
                },
            )
            .await;
        assert_eq!(cache.list_by_source().await.unwrap().len(), 2);
        assert_eq!(cache.list_by_manga().await.unwrap().len(), 1);
        let after_manga_clear = cache.clear_by_manga(id).await.unwrap();
        assert_eq!(after_manga_clear.files, 1);
        assert_eq!(
            db.list_history().await.unwrap().len(),
            1,
            "history must survive cache clear"
        );
        let after_src_clear = cache.clear_by_source("other.example.org").await.unwrap();
        assert_eq!(after_src_clear.files, 0);

        let mut s = Settings {
            theme: Theme::Dark,
            ..Settings::default()
        };
        s.sources.speed_limit_kbps = 2048;
        s.reset_section(SettingsSection::Sources);
        assert_eq!(s.sources.speed_limit_kbps, 0);
        assert_eq!(s.theme, Theme::Dark);

        let unattributed_key = ImageCache::key_for_url("https://cdn.example.com/unattributed.png");
        cache
            .put(
                &unattributed_key,
                &payload,
                "image/png",
                512,
                CacheEntryMeta::default(),
            )
            .await;
        let hit = cache
            .get(
                &unattributed_key,
                CacheEntryMeta {
                    site: Some("example.com"),
                    manga_id: Some(id),
                    ..CacheEntryMeta::default()
                },
            )
            .await;
        assert!(hit.is_some());
        assert_eq!(cache.list_by_manga().await.unwrap().len(), 1);

        let _ = tokio::fs::remove_dir_all(&dir).await;
    }

    #[tokio::test]
    async fn single_chapter_fallback_preserves_multi_chapter_metadata_and_read_flags() {
        let db = Database::open_in_memory().await.unwrap();
        let multi = Manga::minimal(
            Url::parse("https://example.com/series/multi-guard").unwrap(),
            SiteId::generic("example.com"),
            "Original Series Title".to_owned(),
            None,
            vec![
                ch(
                    "https://example.com/series/multi-guard/chap-1",
                    "Chapter 1",
                    Some(1.0),
                ),
                ch(
                    "https://example.com/series/multi-guard/chap-2",
                    "Chapter 2",
                    Some(2.0),
                ),
            ],
        );
        let id = db.upsert_manga(&multi).await.unwrap();
        db.mark_chapter_read(id, "https://example.com/series/multi-guard/chap-1")
            .await
            .unwrap();

        let single_fallback = Manga::minimal(
            Url::parse("https://example.com/series/multi-guard").unwrap(),
            SiteId::generic("example.com"),
            "Original Series Title - Chapter 1".to_owned(),
            None,
            vec![ch(
                "https://example.com/series/multi-guard/chap-1/",
                "Chapter 1",
                Some(1.0),
            )],
        );
        db.upsert_manga_with_id(Some(id), &single_fallback)
            .await
            .unwrap();
        let row = db.get_manga_by_id(id).await.unwrap().unwrap();
        assert_eq!(row.title, "Original Series Title");
        assert_eq!(row.latest_chapter_name.as_deref(), Some("Chapter 2"));
        let chaps = db.list_chapters(id).await.unwrap();
        assert_eq!(chaps.len(), 2);
        assert_eq!(
            chaps[0].read, 1,
            "trailing-slash variant must preserve read=1"
        );
    }

    #[tokio::test]
    async fn hidden_isolation_and_last_reading_skip_completed() {
        use crate::repo::manga::HideAction;

        let db = Database::open_in_memory().await.unwrap();
        let active_series = Manga::minimal(
            Url::parse("https://example.com/series/active-guard").unwrap(),
            SiteId::generic("example.com"),
            "Active Guard".to_owned(),
            None,
            vec![
                ch(
                    "https://example.com/series/active-guard/chap-1",
                    "Chapter 1",
                    Some(1.0),
                ),
                ch(
                    "https://example.com/series/active-guard/chap-2",
                    "Chapter 2",
                    Some(2.0),
                ),
            ],
        );
        let id = db.upsert_manga(&active_series).await.unwrap();
        db.save_history(
            id,
            "https://example.com/series/active-guard/chap-1",
            "Chapter 1",
            0.4,
            2,
        )
        .await
        .unwrap();

        let completed_series = Manga::minimal(
            Url::parse("https://example.com/series/done-series").unwrap(),
            SiteId::generic("example.com"),
            "Done Series".to_owned(),
            None,
            vec![ch(
                "https://example.com/series/done-series/chap-1",
                "Chapter 1",
                Some(1.0),
            )],
        );
        let done_id = db.upsert_manga(&completed_series).await.unwrap();
        db.save_history(
            done_id,
            "https://example.com/series/done-series/chap-1",
            "Chapter 1",
            1.0,
            10,
        )
        .await
        .unwrap();
        db.mark_chapter_read(done_id, "https://example.com/series/done-series/chap-1")
            .await
            .unwrap();

        let dest = db.get_last_reading_destination().await.unwrap().unwrap();
        assert_eq!(dest.manga_id, id);

        let row = db.get_manga_by_id(id).await.unwrap().unwrap();
        db.record_chapter_notification(&row, &active_series.chapters[1..])
            .await
            .unwrap();
        db.upsert_reader_session(
            id,
            "https://example.com/series/active-guard/chap-1",
            "Chapter 1",
            0.4,
            2,
            "vertical",
        )
        .await
        .unwrap();
        db.set_manga_hidden(id, HideAction::Hide).await.unwrap();
        assert!(db.get_crash_recovery_session().await.unwrap().is_none());
        assert!(
            db.list_targets_for_updates()
                .await
                .unwrap()
                .iter()
                .all(|m| m.id != id)
        );
        assert!(db.list_notifications().await.unwrap().is_empty());
    }

    fn mk_extraction_notif<'a>(
        row: &'a manga::MangaRow,
        chapter_key: &'a str,
        chapter_name: &'a str,
        chapter_url: &'a str,
        status: &'a str,
        error_code: Option<&'a str>,
    ) -> crate::repo::notification::ChapterExtractionNotification<'a> {
        crate::repo::notification::ChapterExtractionNotification {
            manga_id: row.id,
            manga_title: &row.title,
            cover_url: None,
            manga_url: &row.url,
            chapter_key,
            chapter_name,
            chapter_url,
            status,
            error_code,
            can_open_webview: 0,
        }
    }

    #[tokio::test]
    async fn notifications_merge_per_manga_and_task_and_drop_ready() {
        let db = Database::open_in_memory().await.unwrap();
        let manga = Manga::minimal(
            Url::parse("https://example.com/series/notif-merge").unwrap(),
            SiteId::generic("example.com"),
            "Merge Series".to_owned(),
            None,
            vec![
                ch(
                    "https://example.com/series/notif-merge/c10",
                    "Chapter 10",
                    Some(10.0),
                ),
                ch(
                    "https://example.com/series/notif-merge/c11",
                    "Chapter 11",
                    Some(11.0),
                ),
                ch(
                    "https://example.com/series/notif-merge/c12",
                    "Chapter 12",
                    Some(12.0),
                ),
            ],
        );
        let id = db.upsert_manga(&manga).await.unwrap();
        let row = db.get_manga_by_id(id).await.unwrap().unwrap();

        let batch1 = vec![
            ch(
                "https://example.com/series/notif-merge/c10",
                "Chapter 10",
                Some(10.0),
            ),
            ch(
                "https://example.com/series/notif-merge/c11",
                "Chapter 11",
                Some(11.0),
            ),
        ];
        let batch2 = vec![ch(
            "https://example.com/series/notif-merge/c12",
            "Chapter 12",
            Some(12.0),
        )];
        db.record_chapter_notification(&row, &batch1).await.unwrap();
        db.record_chapter_notification(&row, &batch2).await.unwrap();

        for item in [
            mk_extraction_notif(
                &row,
                "k-ready",
                "Chapter 10",
                "https://example.com/series/notif-merge/c10",
                "ready",
                None,
            ),
            mk_extraction_notif(
                &row,
                "k-fail-1",
                "Chapter 11",
                "https://example.com/series/notif-merge/c11",
                "failed",
                Some("timeout"),
            ),
            mk_extraction_notif(
                &row,
                "k-fail-2",
                "Chapter 12",
                "https://example.com/series/notif-merge/c12",
                "failed",
                Some("timeout"),
            ),
        ] {
            db.upsert_chapter_extraction_notification(&item)
                .await
                .unwrap();
        }

        let list = db.list_notifications().await.unwrap();
        assert_eq!(list.len(), 2);
        let update_item = list.iter().find(|n| n.kind == "chapter_update").unwrap();
        assert_eq!(update_item.chapter_count, 3);
        assert_eq!(update_item.chapter_range, "10–12");
        let fail_item = list
            .iter()
            .find(|n| n.kind == "chapter_extraction" && n.status == "failed")
            .unwrap();
        assert_eq!(fail_item.chapter_count, 2);
        assert!(
            list.iter()
                .all(|n| !(n.kind == "chapter_extraction" && n.status == "ready"))
        );
    }

    #[tokio::test]
    async fn get_last_reading_destination_ignores_removed_history() {
        let db = Database::open_in_memory().await.unwrap();
        let manga = Manga::minimal(
            Url::parse("https://example.com/series/removed-hist").unwrap(),
            SiteId::generic("example.com"),
            "Removed History Series".to_owned(),
            None,
            vec![
                ch(
                    "https://example.com/series/removed-hist/chap-1",
                    "Chapter 1",
                    Some(1.0),
                ),
                ch(
                    "https://example.com/series/removed-hist/chap-2",
                    "Chapter 2",
                    Some(2.0),
                ),
            ],
        );
        let id = db.upsert_manga(&manga).await.unwrap();
        db.save_history(
            id,
            "https://example.com/series/removed-hist/chap-1",
            "Chapter 1",
            0.3,
            2,
        )
        .await
        .unwrap();
        assert_eq!(
            db.get_last_reading_destination()
                .await
                .unwrap()
                .map(|d| d.manga_id),
            Some(id)
        );

        db.remove_history(id).await.unwrap();
        assert!(
            db.get_last_reading_destination().await.unwrap().is_none(),
            "removed history item must not be resurrected by LAST_READING_KEY"
        );
    }

    #[tokio::test]
    async fn source_id_prevents_duplicates_without_merging_similar_titles() {
        let db = Database::open_in_memory().await.unwrap();
        let mut first = Manga::minimal(
            Url::parse("https://example.com/series/alpha-100").unwrap(),
            SiteId::generic("example.com"),
            "Alpha Tale".to_owned(),
            None,
            vec![ch(
                "https://example.com/series/alpha-100-chap-1",
                "Ch 1",
                Some(1.0),
            )],
        );
        first.source_id = Some("example.com:100".to_owned());
        first.authors = vec!["Author A".to_owned()];

        let mut renamed_url = Manga::minimal(
            Url::parse("https://example.com/series/alpha-renamed-100").unwrap(),
            SiteId::generic("example.com"),
            "Alpha Tale".to_owned(),
            None,
            vec![
                ch(
                    "https://example.com/series/alpha-100-chap-1",
                    "Ch 1",
                    Some(1.0),
                ),
                ch(
                    "https://example.com/series/alpha-100-chap-2",
                    "Ch 2",
                    Some(2.0),
                ),
            ],
        );
        renamed_url.source_id = Some("example.com:100".to_owned());

        let mut distinct_same_title = Manga::minimal(
            Url::parse("https://example.com/series/alpha-200").unwrap(),
            SiteId::generic("example.com"),
            "Alpha Tale".to_owned(),
            None,
            vec![ch(
                "https://example.com/series/alpha-200-chap-1",
                "Ch 1",
                Some(1.0),
            )],
        );
        distinct_same_title.source_id = Some("example.com:200".to_owned());

        let id1 = db.upsert_manga(&first).await.unwrap();
        let id2 = db.upsert_manga(&renamed_url).await.unwrap();
        let id3 = db.upsert_manga(&distinct_same_title).await.unwrap();

        assert_eq!(
            id1, id2,
            "same source_id must deduplicate across URL changes"
        );
        assert_ne!(
            id1, id3,
            "different source_id must NOT be merged merely because titles match"
        );
        let stored = db.get_manga_by_id(id1).await.unwrap().unwrap();
        assert_eq!(stored.authors_json.as_deref(), Some("[\"Author A\"]"));
    }

    #[tokio::test]
    async fn proxy_secret_created_at_and_path_scrubbing_work() {
        use crate::repo::diagnostics::scrub_personal_paths;

        let db = Database::open_in_memory().await.unwrap();
        let key1 = db.load_or_init_proxy_secret().await.unwrap();
        let key2 = db.load_or_init_proxy_secret().await.unwrap();
        assert_eq!(
            key1, key2,
            "cover proxy secret must persist across restarts"
        );

        let mut adult_manga = Manga::minimal(
            Url::parse("https://adult-gallery.example/g/1").unwrap(),
            SiteId::generic("adult-gallery.example"),
            "Sample Work".to_owned(),
            None,
            vec![ch(
                "https://adult-gallery.example/g/1/ch-1",
                "Ch 1",
                Some(1.0),
            )],
        );
        adult_manga.tags = vec![
            "Sci-Fi".to_owned(),
            "sci-fi".to_owned(),
            "Action".to_owned(),
        ];
        let adult_id = db.upsert_manga(&adult_manga).await.unwrap();
        let adult_row = db.get_manga_by_id(adult_id).await.unwrap().unwrap();
        assert!(
            adult_row.created_at.is_some(),
            "created_at must populate on insert"
        );
        assert_eq!(
            adult_row.tags_json.as_deref(),
            Some("[\"Sci-Fi\",\"Action\"]"),
            "duplicate tags must compact case-insensitively"
        );

        let scrubbed =
            scrub_personal_paths(r"failed opening C:\Users\{user}\AppData\Local\RtMaga\log.txt");
        assert!(!scrubbed.contains("{user}"));
        assert!(scrubbed.contains("<USER_HOME>\\AppData"));
    }

    #[tokio::test]
    async fn saved_source_visibility_isolation_and_manual_pin_work() {
        use crate::repo::sources::{
            SourcePlacement, UpdateSavedSource, UpsertSavedSource, VisibilityFilter,
            VisibilityPatch,
        };

        let db = Database::open_in_memory().await.unwrap();
        let _main = db
            .upsert_discovered_source(&UpsertSavedSource {
                source_key: "host:main-comics.example",
                display_name: "Main Comics",
                base_url: "https://main-comics.example",
                source_kind: "madara",
                parser_ref: None,
                search_template: None,
                icon_url: None,
                detected_adult: false,
                placement: SourcePlacement::Auto,
                prefer_new_name: false,
                filter_schema: None,
            })
            .await
            .unwrap();

        let supp = db
            .upsert_discovered_source(&UpsertSavedSource {
                source_key: "host:adult-gallery.example",
                display_name: "Adult Gallery",
                base_url: "https://adult-gallery.example",
                source_kind: "flat_gallery",
                parser_ref: None,
                search_template: None,
                icon_url: None,
                detected_adult: true,
                placement: SourcePlacement::Auto,
                prefer_new_name: false,
                filter_schema: None,
            })
            .await
            .unwrap();

        assert_eq!(
            db.list_saved_sources(VisibilityFilter::MainOnly)
                .await
                .unwrap()
                .len(),
            1
        );
        let supp_list = db
            .list_saved_sources(VisibilityFilter::SupplementalOnly)
            .await
            .unwrap();
        assert_eq!(supp_list.len(), 1);
        assert_eq!(supp_list[0].id, supp.id);

        let moved = db
            .update_saved_source(
                supp.id,
                &UpdateSavedSource {
                    display_name: Some("Pinned Gallery"),
                    base_url: Some("https://mirror-gallery.example/sub"),
                    is_enabled: Some(true),
                    visibility: VisibilityPatch::MoveToMain,
                },
            )
            .await
            .unwrap();
        assert_eq!(moved.is_supplemental, 0);
        assert_eq!(moved.manual_visibility, 1);
        assert_eq!(moved.base_url, "https://mirror-gallery.example");

        let re_upserted = db
            .upsert_discovered_source(&UpsertSavedSource {
                source_key: "host:adult-gallery.example",
                display_name: "Other",
                base_url: "https://adult-gallery.example",
                source_kind: "flat_gallery",
                parser_ref: None,
                search_template: None,
                icon_url: None,
                detected_adult: true,
                placement: SourcePlacement::Auto,
                prefer_new_name: false,
                filter_schema: None,
            })
            .await
            .unwrap();
        assert_eq!(
            re_upserted.is_supplemental, 0,
            "manual visibility pin must hold"
        );
        assert_eq!(re_upserted.display_name, "Pinned Gallery");
    }

    #[tokio::test]
    async fn reconciles_crlf_and_lf_migration_checksums_without_data_loss() {
        let dir =
            std::env::temp_dir().join(format!("rtmaga_db_eol_test_{}", rand::random::<u64>()));
        let db_path = dir.join("rtmaga.db");

        let db = Database::open(&db_path).await.unwrap();
        let manga = Manga::minimal(
            Url::parse("https://example.com/series/eol-demo").unwrap(),
            SiteId::generic("example.com"),
            "EOL Upgrade Demo".to_owned(),
            None,
            vec![ch(
                "https://example.com/series/eol-demo-chap-1",
                "Chapter 1",
                Some(1.0),
            )],
        );
        let id = db.upsert_manga(&manga).await.unwrap();
        db.save_history(
            id,
            "https://example.com/series/eol-demo-chap-1",
            "Chapter 1",
            0.88,
            5,
        )
        .await
        .unwrap();

        for migration in MIGRATOR.iter() {
            let crlf_sql = migration.sql.replace("\r\n", "\n").replace('\n', "\r\n");
            let crlf_digest = Sha384::digest(crlf_sql.as_bytes());
            sqlx::query("UPDATE _sqlx_migrations SET checksum = ? WHERE version = ?")
                .bind(crlf_digest.as_slice())
                .bind(migration.version)
                .execute(db.pool())
                .await
                .unwrap();
        }
        db.close().await;

        let reopened_from_crlf = Database::open(&db_path).await.unwrap();
        let hist = reopened_from_crlf.list_history().await.unwrap();
        assert_eq!(hist.len(), 1);
        assert_eq!(hist[0].title, "EOL Upgrade Demo");
        assert_eq!(hist[0].page_index, 5);

        for migration in MIGRATOR.iter() {
            let lf_sql = migration.sql.replace("\r\n", "\n");
            let lf_digest = Sha384::digest(lf_sql.as_bytes());
            sqlx::query("UPDATE _sqlx_migrations SET checksum = ? WHERE version = ?")
                .bind(lf_digest.as_slice())
                .bind(migration.version)
                .execute(reopened_from_crlf.pool())
                .await
                .unwrap();
        }
        reopened_from_crlf.close().await;

        let reopened_from_lf = Database::open(&db_path).await.unwrap();
        assert_eq!(reopened_from_lf.list_history().await.unwrap().len(), 1);
        reopened_from_lf.close().await;

        let _ = tokio::fs::remove_dir_all(&dir).await;
    }

    #[tokio::test]
    async fn rejects_genuinely_tampered_migration_checksum() {
        let dir =
            std::env::temp_dir().join(format!("rtmaga_db_tamper_test_{}", rand::random::<u64>()));
        let db_path = dir.join("rtmaga.db");

        let db = Database::open(&db_path).await.unwrap();
        let bogus_digest = Sha384::digest(b"DROP TABLE manga; -- tampered migration");
        sqlx::query("UPDATE _sqlx_migrations SET checksum = ? WHERE version = 1")
            .bind(bogus_digest.as_slice())
            .execute(db.pool())
            .await
            .unwrap();
        db.close().await;

        let err = Database::open(&db_path)
            .await
            .expect_err("genuinely modified migration checksum must still be rejected");
        assert!(
            err.to_string().contains("migration failed"),
            "unexpected error: {err}"
        );

        let _ = tokio::fs::remove_dir_all(&dir).await;
    }

    #[tokio::test]
    async fn migration_0016_and_canonicalize_legacy_keys_preserve_data_and_stay_empty_on_fresh_db()
    {
        let db = Database::open_in_memory().await.unwrap();

        let initial_sources = db
            .list_saved_sources(crate::repo::sources::VisibilityFilter::All)
            .await
            .unwrap();
        assert!(
            initial_sources.is_empty(),
            "fresh DB must not seed built-in sources"
        );

        sqlx::query("DELETE FROM settings WHERE key = 'source_key_canon_v1'")
            .execute(db.pool())
            .await
            .unwrap();
        sqlx::query(
            "INSERT INTO saved_source (source_key, name, base_url, source_kind, enabled, is_supplemental, created_at, updated_at)
             VALUES ('legacy:alpha', 'Alpha', 'https://www.alpha.example/', 'madara', 1, 0, 100, 100),
                    ('host:beta.example', 'Beta Canonical', 'https://beta.example/', 'unknown', 1, 0, 100, 100),
                    ('legacy:beta_dup', 'Beta Dup', 'https://www.beta.example/', 'unknown', 1, 0, 100, 100)",
        )
        .execute(db.pool())
        .await
        .unwrap();
        sqlx::query(
            "INSERT INTO manga (url, site, title, updated_at)
             VALUES ('https://www.alpha.example/series/1', 'legacy_site', 'Demo', 100)",
        )
        .execute(db.pool())
        .await
        .unwrap();

        Database::canonicalize_legacy_source_keys(db.pool())
            .await
            .unwrap();
        Database::canonicalize_legacy_source_keys(db.pool())
            .await
            .unwrap();

        let alpha_key: (String,) =
            sqlx::query_as("SELECT source_key FROM saved_source WHERE name = 'Alpha'")
                .fetch_one(db.pool())
                .await
                .unwrap();
        assert_eq!(alpha_key.0, "host:alpha.example");

        let beta_dup_key: (String,) =
            sqlx::query_as("SELECT source_key FROM saved_source WHERE name = 'Beta Dup'")
                .fetch_one(db.pool())
                .await
                .unwrap();
        assert_eq!(
            beta_dup_key.0, "legacy:beta_dup",
            "UNIQUE collision must leave duplicate row intact without crashing"
        );

        let manga_site: (String,) = sqlx::query_as("SELECT site FROM manga WHERE title = 'Demo'")
            .fetch_one(db.pool())
            .await
            .unwrap();
        assert_eq!(manga_site.0, "generic:alpha.example");
    }
}
