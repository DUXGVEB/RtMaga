//! Database operations for `manga`, `chapter`, and `local_comic_chapter` tables.

use std::collections::{HashMap, HashSet};

use mangacore::{ChapterRef, Manga};
use sqlx::{FromRow, QueryBuilder, Sqlite};

use crate::error::AppError;
use crate::repo::{Database, now_unix_secs};

/// Action for hiding or unhiding a manga from normal library listings.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
#[non_exhaustive]
pub(crate) enum HideAction {
    Hide,
    Unhide,
}

/// Persisted manga record.
#[derive(Debug, Clone, FromRow)]
pub(crate) struct MangaRow {
    pub(crate) id: i64,
    pub(crate) url: String,
    pub(crate) site: String,
    pub(crate) title: String,
    pub(crate) cover_url: Option<String>,
    pub(crate) latest_chapter_name: Option<String>,
    pub(crate) has_new: i64,
    pub(crate) checked_at: Option<i64>,
    pub(crate) reader_mode_override: Option<String>,
    pub(crate) reader_settings_json: Option<String>,
    pub(crate) detected_webtoon: i64,
    pub(crate) detected_layout: Option<String>,
    pub(crate) hidden: i64,
    pub(crate) source_id: Option<String>,
    pub(crate) canonical_url: Option<String>,
    pub(crate) alt_titles_json: Option<String>,
    pub(crate) original_title: Option<String>,
    pub(crate) authors_json: Option<String>,
    pub(crate) artists_json: Option<String>,
    pub(crate) description: Option<String>,
    pub(crate) genres_json: Option<String>,
    pub(crate) tags_json: Option<String>,
    pub(crate) status: Option<String>,
    pub(crate) language: Option<String>,
    pub(crate) available_languages_json: Option<String>,
    pub(crate) age_rating: Option<String>,
    pub(crate) scanlation_group: Option<String>,
    #[cfg_attr(
        not(test),
        expect(dead_code, reason = "populated by SQLx FromRow and verified in tests")
    )]
    pub(crate) created_at: Option<i64>,
    pub(crate) local_dir: Option<String>,
    pub(crate) download_status: String,
    pub(crate) external_ratings_json: Option<String>,
}

/// Lightweight manga projection used for title/alias matching during `.tachibk` backup imports.
#[derive(Debug, Clone, FromRow)]
pub(crate) struct MangaMatchCandidate {
    pub(crate) id: i64,
    pub(crate) site: String,
    pub(crate) title: String,
    pub(crate) original_title: Option<String>,
    pub(crate) alt_titles_json: Option<String>,
    pub(crate) has_local_files: i64,
}

/// Series metadata scraped during a URL import, stored with the manga row.
#[derive(Debug, Clone, Copy, Default)]
pub(crate) struct OfflineMangaDetails<'a> {
    pub(crate) alt_titles: &'a [String],
    pub(crate) description: Option<&'a str>,
    pub(crate) ratings_json: Option<&'a str>,
}

/// Persisted chapter record belonging to a manga.
#[derive(Debug, Clone, FromRow)]
pub(crate) struct ChapterRow {
    pub(crate) url: String,
    pub(crate) name: String,
    pub(crate) number: Option<f64>,
    pub(crate) idx: i64,
    pub(crate) read: i64,
    pub(crate) volume: Option<String>,
    pub(crate) published_at: Option<String>,
    pub(crate) language: Option<String>,
    pub(crate) source_id: Option<String>,
    pub(crate) access_state: String,
    pub(crate) scanlation_group: Option<String>,
    pub(crate) wait_free_at: Option<String>,
    pub(crate) local_dir: Option<String>,
    pub(crate) download_status: String,
    pub(crate) page_count: i64,
    pub(crate) download_error: Option<String>,
}

fn json_vec_opt(items: &[String]) -> Option<String> {
    let mut seen = HashSet::with_capacity(items.len());
    let mut compact: Vec<&str> = Vec::with_capacity(items.len());
    for item in items {
        let trimmed = item.trim();
        if trimmed.is_empty() {
            continue;
        }
        if seen.insert(trimmed.to_lowercase()) {
            compact.push(trimmed);
        }
    }
    if compact.is_empty() {
        None
    } else {
        serde_json::to_string(&compact).ok()
    }
}

fn trimmed_opt(value: Option<&str>) -> Option<&str> {
    value.map(str::trim).filter(|s| !s.is_empty())
}

struct PreparedMangaMeta<'a> {
    site: String,
    cover: Option<&'a str>,
    latest_url: Option<&'a str>,
    latest_name: Option<&'a str>,
    alt_titles_json: Option<String>,
    authors_json: Option<String>,
    artists_json: Option<String>,
    genres_json: Option<String>,
    tags_json: Option<String>,
    avail_langs_json: Option<String>,
    description: Option<&'a str>,
    age_rating: Option<&'a str>,
    scanlation_group: Option<&'a str>,
}

impl<'a> PreparedMangaMeta<'a> {
    fn from_manga(manga: &'a Manga) -> Self {
        let latest = manga.chapters.last();
        Self {
            site: manga.site.as_storage_key(),
            cover: manga.cover.as_ref().map(url::Url::as_str),
            latest_url: latest.map(|c| c.url.as_str()),
            latest_name: latest.map(|c| c.name.as_str()),
            alt_titles_json: json_vec_opt(&manga.alt_titles),
            authors_json: json_vec_opt(&manga.authors),
            artists_json: json_vec_opt(&manga.artists),
            genres_json: json_vec_opt(&mangacore::sanitize_tag_list(&manga.genres)),
            tags_json: json_vec_opt(&mangacore::sanitize_tag_list(&manga.tags)),
            avail_langs_json: json_vec_opt(&manga.available_languages),
            description: trimmed_opt(manga.description.as_deref()),
            age_rating: trimmed_opt(manga.age_rating.as_deref()),
            scanlation_group: trimmed_opt(manga.scanlation_group.as_deref()),
        }
    }
}

impl Database {
    /// Inserts or updates a manga and synchronizes its chapter list while preserving read flags.
    ///
    /// # Errors
    ///
    /// Returns [`AppError::Db`] on SQLite failure.
    #[expect(dead_code, reason = "used in tests")]
    pub(crate) async fn upsert_manga(&self, manga: &Manga) -> Result<i64, AppError> {
        self.upsert_manga_with_id(None, manga).await
    }

    /// Inserts or updates a manga (targeting `known_id` directly when refreshing an existing entry,
    /// otherwise matching by stable `source_id`, `canonical_url`, or normalized `url` without ever
    /// merging distinct manga by title similarity) and synchronizes its chapter list while
    /// preserving read flags.
    ///
    /// # Errors
    ///
    /// Returns [`AppError::Db`] on SQLite failure.
    pub(crate) async fn upsert_manga_with_id(
        &self,
        known_id: Option<i64>,
        manga: &Manga,
    ) -> Result<i64, AppError> {
        let now = now_unix_secs();
        let canonical = manga
            .canonical_url
            .as_ref()
            .map_or(manga.url.as_str(), url::Url::as_str);

        let mut tx = self.pool().begin().await?;
        let existing_id = Self::find_existing_manga_id(&mut tx, known_id, manga, canonical).await?;

        let stored_urls: Vec<(String,)> = if let Some(id) = existing_id {
            sqlx::query_as("SELECT url FROM chapter WHERE manga_id = ?")
                .bind(id)
                .fetch_all(&mut *tx)
                .await?
        } else {
            Vec::new()
        };
        let is_single_chapter_fallback =
            existing_id.is_some() && manga.chapters.len() == 1 && stored_urls.len() > 1;

        let manga_id = Self::write_manga_row(
            &mut tx,
            existing_id,
            is_single_chapter_fallback,
            manga,
            canonical,
            now,
        )
        .await?;

        Self::sync_upserted_chapters(&mut tx, manga_id, existing_id, manga, &stored_urls).await?;

        tx.commit().await?;
        Ok(manga_id)
    }

    #[expect(
        clippy::fn_params_excessive_bools,
        reason = "internal helper taking a single fallback guard flag"
    )]
    async fn write_manga_row(
        tx: &mut sqlx::Transaction<'_, sqlx::Sqlite>,
        existing_id: Option<i64>,
        is_single_chapter_fallback: bool,
        manga: &Manga,
        canonical: &str,
        now: i64,
    ) -> Result<i64, AppError> {
        let meta = PreparedMangaMeta::from_manga(manga);

        if let Some(id) = existing_id {
            if is_single_chapter_fallback {
                sqlx::query(
                    "UPDATE manga
                     SET cover_url = COALESCE(?, cover_url),
                         source_id = COALESCE(?, source_id),
                         canonical_url = COALESCE(?, canonical_url),
                         age_rating = COALESCE(?, age_rating),
                         scanlation_group = COALESCE(?, scanlation_group),
                         updated_at = ?
                     WHERE id = ?",
                )
                .bind(meta.cover)
                .bind(manga.source_id.as_deref())
                .bind(canonical)
                .bind(meta.age_rating)
                .bind(meta.scanlation_group)
                .bind(now)
                .bind(id)
                .execute(&mut **tx)
                .await?;
            } else {
                sqlx::query(
                    "UPDATE manga SET site = ?, title = ?, cover_url = COALESCE(?, cover_url),
                     latest_chapter_url = COALESCE(?, latest_chapter_url),
                     latest_chapter_name = COALESCE(?, latest_chapter_name),
                     source_id = COALESCE(?, source_id), canonical_url = COALESCE(?, canonical_url),
                     alt_titles_json = COALESCE(?, alt_titles_json), original_title = COALESCE(?, original_title),
                     authors_json = COALESCE(?, authors_json), artists_json = COALESCE(?, artists_json),
                     description = COALESCE(?, description), genres_json = COALESCE(?, genres_json),
                     tags_json = COALESCE(?, tags_json), status = COALESCE(?, status),
                     language = COALESCE(?, language),
                     available_languages_json = COALESCE(?, available_languages_json),
                     age_rating = COALESCE(?, age_rating),
                     scanlation_group = COALESCE(?, scanlation_group),
                     created_at = COALESCE(created_at, ?), updated_at = ?
                     WHERE id = ?",
                )
                .bind(&meta.site).bind(&manga.title).bind(meta.cover).bind(meta.latest_url)
                .bind(meta.latest_name).bind(manga.source_id.as_deref()).bind(canonical)
                .bind(meta.alt_titles_json.as_deref()).bind(manga.original_title.as_deref())
                .bind(meta.authors_json.as_deref()).bind(meta.artists_json.as_deref())
                .bind(meta.description).bind(meta.genres_json.as_deref())
                .bind(meta.tags_json.as_deref()).bind(manga.status.as_deref())
                .bind(manga.language.as_deref()).bind(meta.avail_langs_json.as_deref())
                .bind(meta.age_rating).bind(meta.scanlation_group)
                .bind(now).bind(now).bind(id)
                .execute(&mut **tx)
                .await?;
            }
            return Ok(id);
        }

        Self::insert_manga_row(tx, manga, &meta, canonical, now).await
    }

    async fn insert_manga_row(
        tx: &mut sqlx::Transaction<'_, sqlx::Sqlite>,
        manga: &Manga,
        meta: &PreparedMangaMeta<'_>,
        canonical: &str,
        now: i64,
    ) -> Result<i64, AppError> {
        let res = sqlx::query(
            "INSERT INTO manga
                (url, site, title, cover_url, latest_chapter_url, latest_chapter_name, has_new,
                 source_id, canonical_url, alt_titles_json, original_title, authors_json,
                 artists_json, description, genres_json, tags_json, status, language,
                 available_languages_json, age_rating, scanlation_group, created_at, updated_at)
             VALUES (?, ?, ?, ?, ?, ?, 0, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?)",
        )
        .bind(manga.url.as_str())
        .bind(&meta.site)
        .bind(&manga.title)
        .bind(meta.cover)
        .bind(meta.latest_url)
        .bind(meta.latest_name)
        .bind(manga.source_id.as_deref())
        .bind(canonical)
        .bind(meta.alt_titles_json.as_deref())
        .bind(manga.original_title.as_deref())
        .bind(meta.authors_json.as_deref())
        .bind(meta.artists_json.as_deref())
        .bind(meta.description)
        .bind(meta.genres_json.as_deref())
        .bind(meta.tags_json.as_deref())
        .bind(manga.status.as_deref())
        .bind(manga.language.as_deref())
        .bind(meta.avail_langs_json.as_deref())
        .bind(meta.age_rating)
        .bind(meta.scanlation_group)
        .bind(now)
        .bind(now)
        .execute(&mut **tx)
        .await?;
        Ok(res.last_insert_rowid())
    }

    async fn find_existing_manga_id(
        tx: &mut sqlx::Transaction<'_, sqlx::Sqlite>,
        known_id: Option<i64>,
        manga: &Manga,
        canonical: &str,
    ) -> Result<Option<i64>, AppError> {
        if let Some(id) = known_id {
            return Ok(
                sqlx::query_as::<_, (i64,)>("SELECT id FROM manga WHERE id = ?")
                    .bind(id)
                    .fetch_optional(&mut **tx)
                    .await?
                    .map(|(found,)| found),
            );
        }
        if let Some(sid) = manga.source_id.as_deref().filter(|s| !s.is_empty())
            && let Some((found,)) =
                sqlx::query_as::<_, (i64,)>("SELECT id FROM manga WHERE source_id = ? LIMIT 1")
                    .bind(sid)
                    .fetch_optional(&mut **tx)
                    .await?
        {
            return Ok(Some(found));
        }
        let found = sqlx::query_as::<_, (i64,)>(
            "SELECT id FROM manga
             WHERE RTRIM(url, '/') = RTRIM(?, '/')
                OR RTRIM(COALESCE(canonical_url, ''), '/') = RTRIM(?, '/')
             LIMIT 1",
        )
        .bind(manga.url.as_str())
        .bind(canonical)
        .fetch_optional(&mut **tx)
        .await?
        .map(|(id,)| id);
        Ok(found)
    }

    #[expect(
        clippy::too_many_lines,
        reason = "transactional batched chapter upsert with trailing-slash reconciliation and stale pruning"
    )]
    async fn sync_upserted_chapters(
        tx: &mut sqlx::Transaction<'_, sqlx::Sqlite>,
        manga_id: i64,
        existing_id: Option<i64>,
        manga: &Manga,
        stored_urls: &[(String,)],
    ) -> Result<(), AppError> {
        let is_single_chapter_fallback =
            existing_id.is_some() && manga.chapters.len() == 1 && stored_urls.len() > 1;

        if is_single_chapter_fallback {
            if let Some(ch) = manga.chapters.first() {
                let norm = ch.url.as_str().trim_end_matches('/');
                let already = stored_urls
                    .iter()
                    .any(|(u,)| u.trim_end_matches('/') == norm);
                if !already {
                    let next_idx = i64::try_from(stored_urls.len()).unwrap_or(i64::MAX);
                    let scan_group = ch
                        .scanlation_group
                        .as_deref()
                        .map(str::trim)
                        .filter(|s| !s.is_empty());
                    let wait_free_at = ch
                        .wait_free_at
                        .as_deref()
                        .map(str::trim)
                        .filter(|s| !s.is_empty());
                    sqlx::query(
                        "INSERT INTO chapter
                            (manga_id, url, name, number, idx, read, volume, published_at, language,
                             source_id, access_state, scanlation_group, wait_free_at)
                         VALUES (?, ?, ?, ?, ?, 0, ?, ?, ?, ?, ?, ?, ?)
                         ON CONFLICT(manga_id, url) DO NOTHING",
                    )
                    .bind(manga_id)
                    .bind(ch.url.as_str())
                    .bind(&ch.name)
                    .bind(ch.number.map(f64::from))
                    .bind(next_idx)
                    .bind(ch.volume.as_deref())
                    .bind(ch.published_at.as_deref())
                    .bind(ch.language.as_deref())
                    .bind(ch.source_id.as_deref())
                    .bind(ch.access_state.as_str())
                    .bind(scan_group)
                    .bind(wait_free_at)
                    .execute(&mut **tx)
                    .await?;
                }
            }
            return Ok(());
        }

        // Reconcile any trailing-slash URL renames in-place first so existing `read` flags survive
        // exact `(manga_id, url)` conflict matching in the batched multi-row upsert below.
        if !stored_urls.is_empty() {
            let mut by_norm: HashMap<&str, &str> = HashMap::with_capacity(stored_urls.len());
            for (stored,) in stored_urls {
                by_norm.insert(stored.trim_end_matches('/'), stored.as_str());
            }
            for ch in &manga.chapters {
                let fresh = ch.url.as_str();
                let norm = fresh.trim_end_matches('/');
                if let Some(&old_exact) = by_norm.get(norm)
                    && old_exact != fresh
                {
                    let _ = sqlx::query(
                        "UPDATE OR IGNORE chapter SET url = ? WHERE manga_id = ? AND url = ?",
                    )
                    .bind(fresh)
                    .bind(manga_id)
                    .bind(old_exact)
                    .execute(&mut **tx)
                    .await?;
                }
            }
        }

        // Batch-upsert chapters in chunks of 70 rows (910 SQLite bind variables per statement)
        // so 1,000+ chapter manga persist in milliseconds while preserving `chapter.read`.
        let indexed: Vec<(i64, &ChapterRef)> = manga
            .chapters
            .iter()
            .enumerate()
            .map(|(i, ch)| (i64::try_from(i).unwrap_or(i64::MAX), ch))
            .collect();

        for chunk in indexed.chunks(70) {
            let mut qb: QueryBuilder<'_, Sqlite> = QueryBuilder::new(
                "INSERT INTO chapter \
                 (manga_id, url, name, number, idx, read, volume, published_at, language, \
                  source_id, access_state, scanlation_group, wait_free_at) ",
            );
            qb.push_values(chunk, |mut b, (idx, ch)| {
                let scan_group = ch
                    .scanlation_group
                    .as_deref()
                    .map(str::trim)
                    .filter(|s| !s.is_empty());
                let wait_free_at = ch
                    .wait_free_at
                    .as_deref()
                    .map(str::trim)
                    .filter(|s| !s.is_empty());
                b.push_bind(manga_id)
                    .push_bind(ch.url.as_str())
                    .push_bind(&ch.name)
                    .push_bind(ch.number.map(f64::from))
                    .push_bind(*idx)
                    .push_bind(0_i64)
                    .push_bind(ch.volume.as_deref())
                    .push_bind(ch.published_at.as_deref())
                    .push_bind(ch.language.as_deref())
                    .push_bind(ch.source_id.as_deref())
                    .push_bind(ch.access_state.as_str())
                    .push_bind(scan_group)
                    .push_bind(wait_free_at);
            });
            qb.push(
                " ON CONFLICT(manga_id, url) DO UPDATE SET \
                    name = excluded.name, \
                    number = excluded.number, \
                    idx = excluded.idx, \
                    volume = COALESCE(excluded.volume, chapter.volume), \
                    published_at = COALESCE(excluded.published_at, chapter.published_at), \
                    language = COALESCE(excluded.language, chapter.language), \
                    source_id = COALESCE(excluded.source_id, chapter.source_id), \
                    access_state = excluded.access_state, \
                    scanlation_group = COALESCE(excluded.scanlation_group, chapter.scanlation_group), \
                    wait_free_at = CASE \
                        WHEN excluded.access_state = 'free' THEN NULL \
                        ELSE COALESCE(excluded.wait_free_at, chapter.wait_free_at) \
                    END",
            );
            qb.build().execute(&mut **tx).await?;
        }

        // Prune stale unread chapter rows if a site renamed or removed old chapter slugs on a
        // full listing. Never prune read chapters (protects user read history), and skip pruning
        // when the fresh scrape shrinks an established series by more than half (indicates a
        // partial/paginated/rate-limited fetch rather than genuine deletions).
        if manga.chapters.len() > 1 {
            let valid_norms: HashSet<&str> = manga
                .chapters
                .iter()
                .map(|c| c.url.as_str().trim_end_matches('/'))
                .collect();
            let current_rows: Vec<(String, i64)> =
                sqlx::query_as("SELECT url, read FROM chapter WHERE manga_id = ?")
                    .bind(manga_id)
                    .fetch_all(&mut **tx)
                    .await?;
            let existing_count = current_rows.len();
            let looks_truncated =
                existing_count >= 10 && manga.chapters.len().saturating_mul(2) < existing_count;
            if !looks_truncated {
                for (stored_url, read_flag) in current_rows {
                    if read_flag == 0 && !valid_norms.contains(stored_url.trim_end_matches('/')) {
                        sqlx::query("DELETE FROM chapter WHERE manga_id = ? AND url = ?")
                            .bind(manga_id)
                            .bind(&stored_url)
                            .execute(&mut **tx)
                            .await?;
                    }
                }
            }
        }

        Ok(())
    }

    /// Loads a manga row by its numeric primary key.
    ///
    /// # Errors
    ///
    /// Returns [`AppError::Db`] on SQLite failure.
    pub(crate) async fn get_manga_by_id(&self, id: i64) -> Result<Option<MangaRow>, AppError> {
        let row = sqlx::query_as::<_, MangaRow>("SELECT * FROM manga WHERE id = ?")
            .bind(id)
            .fetch_optional(self.pool())
            .await?;
        Ok(row)
    }

    /// Finds the manga ID owning a given chapter URL.
    ///
    /// # Errors
    ///
    /// Returns [`AppError::Db`] on SQLite failure.
    #[expect(dead_code, reason = "used in tests")]
    pub(crate) async fn find_manga_id_by_chapter_url(
        &self,
        chapter_url: &str,
    ) -> Result<Option<i64>, AppError> {
        let row: Option<(i64,)> = sqlx::query_as(
            "SELECT manga_id FROM chapter WHERE RTRIM(url, '/') = RTRIM(?, '/') LIMIT 1",
        )
        .bind(chapter_url)
        .fetch_optional(self.pool())
        .await?;
        Ok(row.map(|(id,)| id))
    }

    /// Lists all chapters for `manga_id` in ascending reading order (`idx ASC`).
    ///
    /// # Errors
    ///
    /// Returns [`AppError::Db`] on SQLite failure.
    pub(crate) async fn list_chapters(&self, manga_id: i64) -> Result<Vec<ChapterRow>, AppError> {
        let rows = sqlx::query_as::<_, ChapterRow>(
            "SELECT * FROM chapter WHERE manga_id = ? ORDER BY idx ASC",
        )
        .bind(manga_id)
        .fetch_all(self.pool())
        .await?;
        Ok(rows)
    }

    /// Marks a specific chapter as read and clears `has_new` if it was the latest chapter.
    ///
    /// # Errors
    ///
    /// Returns [`AppError::Db`] on SQLite failure.
    pub(crate) async fn mark_chapter_read(
        &self,
        manga_id: i64,
        chapter_url: &str,
    ) -> Result<(), AppError> {
        sqlx::query(
            "UPDATE chapter SET read = 1 WHERE manga_id = ? AND RTRIM(url, '/') = RTRIM(?, '/')",
        )
        .bind(manga_id)
        .bind(chapter_url)
        .execute(self.pool())
        .await?;

        sqlx::query(
            "UPDATE manga SET has_new = 0 WHERE id = ? AND RTRIM(latest_chapter_url, '/') = RTRIM(?, '/')",
        )
        .bind(manga_id)
        .bind(chapter_url)
        .execute(self.pool())
        .await?;
        Ok(())
    }

    /// Clears the `has_new` badge for a manga once the user opens its page.
    ///
    /// # Errors
    ///
    /// Returns [`AppError::Db`] on SQLite failure.
    #[expect(dead_code, reason = "used in tests")]
    pub(crate) async fn clear_has_new(&self, manga_id: i64) -> Result<(), AppError> {
        sqlx::query("UPDATE manga SET has_new = 0 WHERE id = ?")
            .bind(manga_id)
            .execute(self.pool())
            .await?;
        Ok(())
    }

    /// Sets or clears the per-manga manual reader mode override
    /// (`None`, `"vertical_strip"`, or `"vertical_grouped"`; unknown or legacy values clear it).
    ///
    /// # Errors
    ///
    /// Returns [`AppError::Db`] on SQLite failure.
    pub(crate) async fn set_manga_reader_override(
        &self,
        manga_id: i64,
        override_mode: Option<&str>,
    ) -> Result<(), AppError> {
        let clean = override_mode.and_then(|raw| match raw.trim() {
            "vertical_strip" | "vertical_grouped" | "horizontal" => Some(raw.trim()),
            _ => None,
        });
        sqlx::query("UPDATE manga SET reader_mode_override = ? WHERE id = ?")
            .bind(clean)
            .bind(manga_id)
            .execute(self.pool())
            .await?;
        Ok(())
    }

    /// Persists or clears the full per-manga [`crate::settings::ReaderSettings`] JSON snapshot.
    ///
    /// Clearing (`None`) also resets the legacy `reader_mode_override` column so the manga
    /// cleanly falls back to the global reader settings.
    ///
    /// # Errors
    ///
    /// Returns [`AppError::Db`] on SQLite failure.
    pub(crate) async fn set_manga_reader_settings(
        &self,
        manga_id: i64,
        settings_json: Option<&str>,
    ) -> Result<(), AppError> {
        if settings_json.is_some() {
            sqlx::query("UPDATE manga SET reader_settings_json = ? WHERE id = ?")
                .bind(settings_json)
                .bind(manga_id)
                .execute(self.pool())
                .await?;
        } else {
            sqlx::query(
                "UPDATE manga SET reader_settings_json = NULL, reader_mode_override = NULL WHERE id = ?",
            )
            .bind(manga_id)
            .execute(self.pool())
            .await?;
        }
        Ok(())
    }

    /// Persists the passive Webtoon / Long-Strip detection verdict for a manga.
    ///
    /// # Errors
    ///
    /// Returns [`AppError::Db`] on SQLite failure.
    pub(crate) async fn mark_manga_detected_webtoon(&self, manga_id: i64) -> Result<(), AppError> {
        self.set_manga_detected_layout(manga_id, Some("webtoon"))
            .await
    }

    /// Persists the multi-signal layout classification (`Some("manga")`, `Some("webtoon")`, or
    /// `None` for undecided) while keeping the legacy `detected_webtoon` flag synchronized.
    ///
    /// # Errors
    ///
    /// Returns [`AppError::Db`] on SQLite failure.
    pub(crate) async fn set_manga_detected_layout(
        &self,
        manga_id: i64,
        layout: Option<&str>,
    ) -> Result<(), AppError> {
        let normalized = layout.and_then(|raw| match raw.trim().to_ascii_lowercase().as_str() {
            "manga" => Some("manga"),
            "webtoon" => Some("webtoon"),
            _ => None,
        });
        let is_webtoon = i64::from(normalized == Some("webtoon"));
        sqlx::query("UPDATE manga SET detected_layout = ?, detected_webtoon = ? WHERE id = ?")
            .bind(normalized)
            .bind(is_webtoon)
            .bind(manga_id)
            .execute(self.pool())
            .await?;
        Ok(())
    }

    /// Updates the persisted cover URL reference for a manga (e.g. when set from a reader page).
    ///
    /// # Errors
    ///
    /// Returns [`AppError::Db`] on SQLite failure.
    pub(crate) async fn set_manga_cover_url(
        &self,
        manga_id: i64,
        cover_url: &str,
    ) -> Result<(), AppError> {
        let now = now_unix_secs();
        sqlx::query("UPDATE manga SET cover_url = ?, updated_at = ? WHERE id = ?")
            .bind(cover_url.trim())
            .bind(now)
            .bind(manga_id)
            .execute(self.pool())
            .await?;
        Ok(())
    }

    /// Lists manga eligible for background update checks: **bookmarked manga first**,
    /// followed by remaining reading-history manga, deduplicated by manga ID.
    /// Local comic imports (`site LIKE 'local:%'`) are excluded from remote polling.
    ///
    /// # Errors
    ///
    /// Returns [`AppError::Db`] on SQLite failure.
    pub(crate) async fn list_targets_for_updates(&self) -> Result<Vec<MangaRow>, AppError> {
        let rows = sqlx::query_as::<_, MangaRow>(
            "SELECT m.*
             FROM manga m
             LEFT JOIN bookmark b ON b.manga_id = m.id
             LEFT JOIN history h ON h.manga_id = m.id
             WHERE m.hidden = 0
               AND m.site NOT LIKE 'local:%'
               AND (b.manga_id IS NOT NULL OR h.manga_id IS NOT NULL)
             ORDER BY
                CASE WHEN b.manga_id IS NOT NULL THEN 0 ELSE 1 END ASC,
                COALESCE(h.read_at, b.created_at, m.updated_at) DESC",
        )
        .fetch_all(self.pool())
        .await?;
        Ok(rows)
    }

    /// Lists all non-hidden manga with local-file presence flags for title/alias reconciliation.
    ///
    /// # Errors
    ///
    /// Returns [`AppError::Db`] on SQLite failure.
    pub(crate) async fn list_manga_match_candidates(
        &self,
    ) -> Result<Vec<MangaMatchCandidate>, AppError> {
        let rows = sqlx::query_as::<_, MangaMatchCandidate>(
            "SELECT
                m.id,
                m.site,
                m.title,
                m.original_title,
                m.alt_titles_json,
                CASE WHEN EXISTS (
                    SELECT 1 FROM local_comic_chapter lcc WHERE lcc.manga_id = m.id
                ) THEN 1 ELSE 0 END AS has_local_files
             FROM manga m
             WHERE m.hidden = 0",
        )
        .fetch_all(self.pool())
        .await?;
        Ok(rows)
    }

    /// Finds a manga ID by its `source_id` (used for grouping imported local comic chapters).
    ///
    /// # Errors
    ///
    /// Returns [`AppError::Db`] on SQLite failure.
    pub(crate) async fn find_manga_id_by_source_id(
        &self,
        source_id: &str,
    ) -> Result<Option<i64>, AppError> {
        let row: Option<(i64,)> =
            sqlx::query_as("SELECT id FROM manga WHERE source_id = ? LIMIT 1")
                .bind(source_id)
                .fetch_optional(self.pool())
                .await?;
        Ok(row.map(|(id,)| id))
    }

    /// Looks up an existing local manga's `(id, updated_at)` by exact or canonical URL
    /// (ignoring trailing slash differences) for instant local-first opening from Browse/Search.
    ///
    /// # Errors
    ///
    /// Returns [`AppError::Db`] on SQLite failure.
    #[expect(dead_code, reason = "used in tests")]
    pub(crate) async fn find_manga_id_and_updated_by_url(
        &self,
        url: &str,
    ) -> Result<Option<(i64, i64)>, AppError> {
        let row: Option<(i64, i64)> = sqlx::query_as(
            "SELECT id, updated_at FROM manga
             WHERE RTRIM(url, '/') = RTRIM(?, '/')
                OR RTRIM(COALESCE(canonical_url, ''), '/') = RTRIM(?, '/')
             LIMIT 1",
        )
        .bind(url)
        .bind(url)
        .fetch_optional(self.pool())
        .await?;
        Ok(row)
    }

    /// Inserts or updates a local comic chapter index row in `local_comic_chapter`.
    ///
    /// # Errors
    ///
    /// Returns [`AppError::Db`] on SQLite failure.
    pub(crate) async fn upsert_local_comic_chapter(
        &self,
        manga_id: i64,
        chapter_url: &str,
        source_format: &str,
        rel_path: &str,
        page_entries_json: &str,
        file_size: i64,
    ) -> Result<(), AppError> {
        let now = now_unix_secs();
        sqlx::query(
            "INSERT INTO local_comic_chapter
                (manga_id, chapter_url, source_format, rel_path, page_entries_json, file_size, created_at)
             VALUES (?, ?, ?, ?, ?, ?, ?)
             ON CONFLICT(chapter_url) DO UPDATE SET
                manga_id = excluded.manga_id,
                source_format = excluded.source_format,
                rel_path = excluded.rel_path,
                page_entries_json = excluded.page_entries_json,
                file_size = excluded.file_size",
        )
        .bind(manga_id)
        .bind(chapter_url)
        .bind(source_format)
        .bind(rel_path)
        .bind(page_entries_json)
        .bind(file_size)
        .bind(now)
        .execute(self.pool())
        .await?;
        Ok(())
    }

    /// Looks up the stored local comic chapter `(manga_id, source_format, rel_path, page_entries_json)`
    /// by `chapter_url`.
    ///
    /// # Errors
    ///
    /// Returns [`AppError::Db`] on SQLite failure.
    pub(crate) async fn get_local_comic_chapter_by_url(
        &self,
        chapter_url: &str,
    ) -> Result<Option<(i64, String, String, String)>, AppError> {
        let row: Option<(i64, String, String, String)> = sqlx::query_as(
            "SELECT manga_id, source_format, rel_path, page_entries_json
             FROM local_comic_chapter
             WHERE chapter_url = ?
             LIMIT 1",
        )
        .bind(chapter_url)
        .fetch_optional(self.pool())
        .await?;
        Ok(row)
    }

    /// Lists all relative local comic storage paths owned by `manga_id` for disk cleanup on permanent delete.
    ///
    /// # Errors
    ///
    /// Returns [`AppError::Db`] on SQLite failure.
    pub(crate) async fn list_local_comic_rel_paths_for_manga(
        &self,
        manga_id: i64,
    ) -> Result<Vec<String>, AppError> {
        let rows: Vec<(String,)> =
            sqlx::query_as("SELECT rel_path FROM local_comic_chapter WHERE manga_id = ?")
                .bind(manga_id)
                .fetch_all(self.pool())
                .await?;
        Ok(rows.into_iter().map(|(p,)| p).collect())
    }

    #[expect(
        clippy::type_complexity,
        reason = "internal tuple for offline chapter batching"
    )]
    #[expect(clippy::too_many_arguments, reason = "offline manga batch upsert")]
    pub(crate) async fn upsert_offline_manga(
        &self,
        url: &str,
        site: &str,
        title: &str,
        cover_url: Option<&str>,
        tags: &[String],
        details: &OfflineMangaDetails<'_>,
        local_dir: &str,
        download_status: &str,
        chapters: &[(String, String, Option<f64>, String, String, i64)],
    ) -> Result<i64, AppError> {
        let now = now_unix_secs();
        let tags_json = json_vec_opt(tags);
        let alt_titles_json = json_vec_opt(details.alt_titles);
        let description = trimmed_opt(details.description);
        let ratings_json = details.ratings_json;
        let latest = chapters.last().map(|(_, n, _, _, _, _)| n.as_str());
        let mut tx = self.pool().begin().await?;
        let existing_id: Option<i64> = sqlx::query_scalar("SELECT id FROM manga WHERE url = ?")
            .bind(url)
            .fetch_optional(&mut *tx)
            .await?;
        let manga_id = if let Some(id) = existing_id {
            sqlx::query(
                "UPDATE manga SET title = ?, cover_url = COALESCE(?, cover_url), tags_json = COALESCE(?, tags_json), alt_titles_json = COALESCE(?, alt_titles_json), description = COALESCE(?, description), external_ratings_json = COALESCE(?, external_ratings_json), latest_chapter_name = COALESCE(?, latest_chapter_name), local_dir = ?, download_status = ?, updated_at = ? WHERE id = ?",
            )
            .bind(title)
            .bind(cover_url)
            .bind(&tags_json)
            .bind(&alt_titles_json)
            .bind(description)
            .bind(ratings_json)
            .bind(latest)
            .bind(local_dir)
            .bind(download_status)
            .bind(now)
            .bind(id)
            .execute(&mut *tx)
            .await?;
            id
        } else {
            let res = sqlx::query(
                "INSERT INTO manga (url, site, title, cover_url, latest_chapter_name, tags_json, alt_titles_json, description, external_ratings_json, local_dir, download_status, created_at, updated_at) VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?)",
            )
            .bind(url)
            .bind(site)
            .bind(title)
            .bind(cover_url)
            .bind(latest)
            .bind(&tags_json)
            .bind(&alt_titles_json)
            .bind(description)
            .bind(ratings_json)
            .bind(local_dir)
            .bind(download_status)
            .bind(now)
            .bind(now)
            .execute(&mut *tx)
            .await?;
            res.last_insert_rowid()
        };

        for (idx, (ch_url, name, num, ch_dir, status, pages)) in chapters.iter().enumerate() {
            let idx_i64 = i64::try_from(idx).unwrap_or(0);
            sqlx::query(
                "INSERT INTO chapter (manga_id, url, name, number, idx, local_dir, download_status, page_count)
                 VALUES (?, ?, ?, ?, ?, ?, ?, ?)
                 ON CONFLICT(manga_id, url) DO UPDATE SET
                    name = excluded.name,
                    number = COALESCE(excluded.number, chapter.number),
                    idx = excluded.idx,
                    local_dir = COALESCE(chapter.local_dir, excluded.local_dir),
                    download_status = CASE WHEN chapter.download_status IN ('done', 'downloading') THEN chapter.download_status ELSE excluded.download_status END,
                    page_count = CASE WHEN chapter.download_status = 'done' THEN chapter.page_count ELSE excluded.page_count END",
            )
            .bind(manga_id)
            .bind(ch_url)
            .bind(name)
            .bind(num)
            .bind(idx_i64)
            .bind(ch_dir)
            .bind(status)
            .bind(pages)
            .execute(&mut *tx)
            .await?;
        }
        tx.commit().await?;
        Ok(manga_id)
    }

    pub(crate) async fn update_manga_download_status(
        &self,
        manga_id: i64,
        download_status: &str,
    ) -> Result<(), AppError> {
        sqlx::query("UPDATE manga SET download_status = ?, updated_at = ? WHERE id = ?")
            .bind(download_status)
            .bind(now_unix_secs())
            .bind(manga_id)
            .execute(self.pool())
            .await?;
        Ok(())
    }

    pub(crate) async fn update_chapter_download_state(
        &self,
        manga_id: i64,
        chapter_url: &str,
        download_status: &str,
        page_count: i64,
        download_error: Option<&str>,
    ) -> Result<(), AppError> {
        sqlx::query(
            "UPDATE chapter SET download_status = ?, page_count = ?, download_error = ? WHERE manga_id = ? AND url = ?",
        )
        .bind(download_status)
        .bind(page_count)
        .bind(download_error)
        .bind(manga_id)
        .bind(chapter_url)
        .execute(self.pool())
        .await?;
        Ok(())
    }

    /// Stores the stable on-disk directory name of a chapter (idempotent).
    pub(crate) async fn set_chapter_local_dir(
        &self,
        manga_id: i64,
        chapter_url: &str,
        local_dir: &str,
    ) -> Result<(), AppError> {
        sqlx::query(
            "UPDATE chapter SET local_dir = ? WHERE manga_id = ? AND url = ? AND local_dir IS NULL",
        )
        .bind(local_dir)
        .bind(manga_id)
        .bind(chapter_url)
        .execute(self.pool())
        .await?;
        Ok(())
    }

    /// `(done, failed, total)` chapter counts of a manga.
    pub(crate) async fn chapter_download_counts(
        &self,
        manga_id: i64,
    ) -> Result<(i64, i64, i64), AppError> {
        let row: (Option<i64>, Option<i64>, i64) = sqlx::query_as(
            "SELECT SUM(download_status = 'done'), SUM(download_status = 'failed'), COUNT(*) FROM chapter WHERE manga_id = ?",
        )
        .bind(manga_id)
        .fetch_one(self.pool())
        .await?;
        Ok((row.0.unwrap_or(0), row.1.unwrap_or(0), row.2))
    }

    /// Recomputes `manga.download_status` from its chapters (`None` = every
    /// offline manga): `downloading` while any chapter loads, `done` when all
    /// chapters are stored, `partial` when some are, else `none`.
    pub(crate) async fn refresh_manga_download_status(
        &self,
        manga_id: Option<i64>,
    ) -> Result<(), AppError> {
        sqlx::query(
            "UPDATE manga SET download_status = CASE
                WHEN EXISTS (SELECT 1 FROM chapter c WHERE c.manga_id = manga.id AND c.download_status = 'downloading') THEN 'downloading'
                WHEN EXISTS (SELECT 1 FROM chapter c WHERE c.manga_id = manga.id)
                     AND NOT EXISTS (SELECT 1 FROM chapter c WHERE c.manga_id = manga.id AND c.download_status <> 'done') THEN 'done'
                WHEN EXISTS (SELECT 1 FROM chapter c WHERE c.manga_id = manga.id AND c.download_status = 'done') THEN 'partial'
                ELSE 'none' END
             WHERE local_dir IS NOT NULL AND (?1 IS NULL OR id = ?1)",
        )
        .bind(manga_id)
        .execute(self.pool())
        .await?;
        Ok(())
    }

    /// A chapter left `downloading` by a killed process holds no usable data.
    pub(crate) async fn reset_stale_downloads(&self) -> Result<(), AppError> {
        sqlx::query("UPDATE chapter SET download_status = 'pending' WHERE download_status = 'downloading'")
            .execute(self.pool())
            .await?;
        Ok(())
    }

    /// Chapter directory names referenced by a manga (`local_dir` not null).
    pub(crate) async fn list_chapter_local_dirs(
        &self,
        manga_id: i64,
    ) -> Result<Vec<String>, AppError> {
        let rows: Vec<(String,)> = sqlx::query_as(
            "SELECT local_dir FROM chapter WHERE manga_id = ? AND local_dir IS NOT NULL",
        )
        .bind(manga_id)
        .fetch_all(self.pool())
        .await?;
        Ok(rows.into_iter().map(|(d,)| d).collect())
    }

    /// `(manga_id, manga_dir)` of every offline manga.
    pub(crate) async fn list_offline_manga_dirs(&self) -> Result<Vec<(i64, String)>, AppError> {
        Ok(
            sqlx::query_as("SELECT id, local_dir FROM manga WHERE local_dir IS NOT NULL")
                .fetch_all(self.pool())
                .await?,
        )
    }

    pub(crate) async fn get_chapter_by_url(
        &self,
        manga_id: i64,
        chapter_url: &str,
    ) -> Result<Option<ChapterRow>, AppError> {
        let row =
            sqlx::query_as::<_, ChapterRow>("SELECT * FROM chapter WHERE manga_id = ? AND url = ?")
                .bind(manga_id)
                .bind(chapter_url)
                .fetch_optional(self.pool())
                .await?;
        Ok(row)
    }

    /// Records the result of checking a manga for new chapters.
    /// Returns all genuinely newly discovered chapters (in ascending chapter order).
    ///
    /// # Errors
    ///
    /// Returns [`AppError::Db`] on SQLite failure.
    pub(crate) async fn record_update_check(
        &self,
        manga_id: i64,
        fresh: &Manga,
    ) -> Result<Vec<ChapterRef>, AppError> {
        let now = now_unix_secs();
        let existing_urls: HashSet<String> =
            sqlx::query_as::<_, (String,)>("SELECT url FROM chapter WHERE manga_id = ?")
                .bind(manga_id)
                .fetch_all(self.pool())
                .await?
                .into_iter()
                .map(|(u,)| u.trim_end_matches('/').to_owned())
                .collect();

        let _ = self.upsert_manga_with_id(Some(manga_id), fresh).await?;

        let newly_discovered: Vec<ChapterRef> = if existing_urls.is_empty() {
            Vec::new()
        } else {
            fresh
                .chapters
                .iter()
                .filter(|ch| !existing_urls.contains(ch.url.as_str().trim_end_matches('/')))
                .cloned()
                .collect()
        };

        if newly_discovered.is_empty() {
            sqlx::query("UPDATE manga SET checked_at = ? WHERE id = ?")
                .bind(now)
                .bind(manga_id)
                .execute(self.pool())
                .await?;
        } else {
            sqlx::query("UPDATE manga SET has_new = 1, checked_at = ? WHERE id = ?")
                .bind(now)
                .bind(manga_id)
                .execute(self.pool())
                .await?;
        }

        Ok(newly_discovered)
    }

    /// Hides or restores a manga in normal Home/History/Bookmarks listings.
    ///
    /// # Errors
    ///
    /// Returns [`AppError::Db`] on SQLite failure.
    pub(crate) async fn set_manga_hidden(
        &self,
        manga_id: i64,
        action: HideAction,
    ) -> Result<bool, AppError> {
        let val: i64 = match action {
            HideAction::Hide => 1,
            HideAction::Unhide => 0,
        };
        sqlx::query("UPDATE manga SET hidden = ? WHERE id = ?")
            .bind(val)
            .bind(manga_id)
            .execute(self.pool())
            .await?;
        if action == HideAction::Hide {
            sqlx::query("UPDATE reader_session SET active = 0 WHERE id = 1 AND manga_id = ?")
                .bind(manga_id)
                .execute(self.pool())
                .await?;
        }
        Ok(val == 1)
    }

    /// Lists all hidden manga so the user can restore or permanently delete them.
    ///
    /// # Errors
    ///
    /// Returns [`AppError::Db`] on SQLite failure.
    pub(crate) async fn list_hidden_manga(&self) -> Result<Vec<MangaRow>, AppError> {
        let rows = sqlx::query_as::<_, MangaRow>(
            "SELECT * FROM manga WHERE hidden = 1 ORDER BY updated_at DESC",
        )
        .fetch_all(self.pool())
        .await?;
        Ok(rows)
    }

    /// Permanently deletes a manga and all dependent SQLite records (`chapter`, `history`,
    /// `bookmark`, `notification`, `notified_chapter`) and clears dangling session pointers.
    ///
    /// # Errors
    ///
    /// Returns [`AppError::Db`] on SQLite failure.
    pub(crate) async fn delete_manga_permanently(&self, manga_id: i64) -> Result<(), AppError> {
        let mut tx = self.pool().begin().await?;
        sqlx::query("DELETE FROM manga WHERE id = ?")
            .bind(manga_id)
            .execute(&mut *tx)
            .await?;
        sqlx::query("UPDATE reader_session SET active = 0 WHERE id = 1 AND manga_id = ?")
            .bind(manga_id)
            .execute(&mut *tx)
            .await?;
        tx.commit().await?;
        Ok(())
    }

    /// Returns whether a manga is completed (latest chapter read and `has_new == 0`)
    /// along with its total unread chapter count.
    ///
    /// # Errors
    ///
    /// Returns [`AppError::Db`] on SQLite failure.
    pub(crate) async fn get_manga_read_summary(
        &self,
        manga_id: i64,
    ) -> Result<(i64, bool), AppError> {
        let row: Option<(i64, i64)> = sqlx::query_as(
            "SELECT
                (SELECT COUNT(*) FROM chapter c WHERE c.manga_id = m.id AND c.read = 0) AS unread_count,
                CASE WHEN m.has_new = 0
                     AND m.latest_chapter_url IS NOT NULL
                     AND EXISTS (
                         SELECT 1 FROM chapter c
                         WHERE c.manga_id = m.id
                           AND RTRIM(c.url, '/') = RTRIM(m.latest_chapter_url, '/')
                           AND c.read = 1
                     ) THEN 1 ELSE 0 END AS is_completed
             FROM manga m WHERE m.id = ?",
        )
        .bind(manga_id)
        .fetch_optional(self.pool())
        .await?;
        Ok(row.map_or((0, false), |(unread, completed)| (unread, completed != 0)))
    }

    /// Deletes cached manga records that are NOT in reading history, bookmarks, or hidden
    /// and haven't been updated for `max_age_days`, returning their IDs for disk cache cleanup.
    ///
    /// # Errors
    ///
    /// Returns [`AppError::Db`] on SQLite failure.
    pub(crate) async fn prune_stale_manga(&self, max_age_days: i64) -> Result<Vec<i64>, AppError> {
        let cutoff = now_unix_secs().saturating_sub(max_age_days.saturating_mul(86_400));
        let stale_ids: Vec<(i64,)> = sqlx::query_as(
            "SELECT id FROM manga
             WHERE updated_at < ?
               AND hidden = 0
               AND id NOT IN (SELECT manga_id FROM history)
               AND id NOT IN (SELECT manga_id FROM bookmark)
               AND local_dir IS NULL
               AND site NOT LIKE 'local:%'",
        )
        .bind(cutoff)
        .fetch_all(self.pool())
        .await?;

        if stale_ids.is_empty() {
            return Ok(Vec::new());
        }

        sqlx::query(
            "DELETE FROM manga
             WHERE updated_at < ?
               AND hidden = 0
               AND id NOT IN (SELECT manga_id FROM history)
               AND id NOT IN (SELECT manga_id FROM bookmark)
               AND local_dir IS NULL
               AND site NOT LIKE 'local:%'",
        )
        .bind(cutoff)
        .execute(self.pool())
        .await?;

        Ok(stale_ids.into_iter().map(|(id,)| id).collect())
    }
}

#[cfg(test)]
mod tests {
    use mangacore::{ChapterAccessState, ChapterRef, Manga, SiteId};
    use url::Url;

    use crate::repo::Database;

    #[tokio::test]
    async fn persists_chapter_access_states_and_series_metadata() {
        let db = Database::open_in_memory().await.expect("open in-memory db");

        let mut ch1 = ChapterRef::simple(
            Url::parse("https://example.com/series/access/ch-1").expect("valid url"),
            "Chapter 1".to_owned(),
            Some(1.0),
        );
        ch1.scanlation_group = Some("Free Scans".to_owned());

        let mut ch2 = ChapterRef::simple(
            Url::parse("https://example.com/series/access/ch-2").expect("valid url"),
            "Chapter 2".to_owned(),
            Some(2.0),
        );
        ch2.access_state = ChapterAccessState::WaitFree;
        ch2.wait_free_at = Some("2026-12-03T12:00:00Z".to_owned());
        ch2.scanlation_group = Some("Official JP".to_owned());

        let mut ch3 = ChapterRef::simple(
            Url::parse("https://example.com/series/access/ch-3").expect("valid url"),
            "Chapter 3".to_owned(),
            Some(3.0),
        );
        ch3.access_state = ChapterAccessState::Locked;

        let mut manga = Manga::minimal(
            Url::parse("https://example.com/series/access").expect("valid url"),
            SiteId::generic("example.com"),
            "Access Test Series".to_owned(),
            None,
            vec![ch1, ch2, ch3],
        );
        manga.age_rating = Some("15+".to_owned());
        manga.scanlation_group = Some("Official Publisher".to_owned());

        let manga_id = db.upsert_manga(&manga).await.expect("upsert manga");
        let row = db
            .get_manga_by_id(manga_id)
            .await
            .expect("query manga")
            .expect("manga exists");
        assert_eq!(
            row.age_rating.as_deref(),
            Some("15+"),
            "manga.age_rating must persist"
        );
        assert_eq!(
            row.scanlation_group.as_deref(),
            Some("Official Publisher"),
            "manga.scanlation_group must persist"
        );

        let chapters = db.list_chapters(manga_id).await.expect("list chapters");
        assert_eq!(chapters.len(), 3, "all three chapters must persist");
        assert_eq!(
            ChapterAccessState::from_storage_str(&chapters[0].access_state),
            ChapterAccessState::Free,
            "chapter 1 must remain free"
        );
        assert_eq!(
            chapters[0].scanlation_group.as_deref(),
            Some("Free Scans"),
            "chapter 1 scanlation_group must persist"
        );
        assert_eq!(
            ChapterAccessState::from_storage_str(&chapters[1].access_state),
            ChapterAccessState::WaitFree,
            "chapter 2 must be wait_free"
        );
        assert_eq!(
            chapters[1].wait_free_at.as_deref(),
            Some("2026-12-03T12:00:00Z"),
            "chapter 2 wait_free_at must persist"
        );
        assert_eq!(
            ChapterAccessState::from_storage_str(&chapters[2].access_state),
            ChapterAccessState::Locked,
            "chapter 3 must be locked"
        );

        // Unlock chapter 2 to Free on refresh and verify wait_free_at clears while scanlation_group stays.
        manga.chapters[1].access_state = ChapterAccessState::Free;
        manga.chapters[1].wait_free_at = None;
        db.upsert_manga(&manga)
            .await
            .expect("re-upsert unlocked chapter");

        let refreshed = db
            .list_chapters(manga_id)
            .await
            .expect("list refreshed chapters");
        assert_eq!(
            ChapterAccessState::from_storage_str(&refreshed[1].access_state),
            ChapterAccessState::Free,
            "chapter 2 must transition to free"
        );
        assert_eq!(
            refreshed[1].wait_free_at, None,
            "wait_free_at must clear once chapter becomes free"
        );
        assert_eq!(
            refreshed[1].scanlation_group.as_deref(),
            Some("Official JP"),
            "chapter 2 scanlation_group must remain preserved"
        );
    }
}
