use std::collections::{HashMap, HashSet};

use mangacore::{ChapterRef, Manga};
use sqlx::{FromRow, QueryBuilder, Sqlite};

use crate::error::AppError;
use crate::repo::{Database, now_unix_secs};

#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
#[non_exhaustive]
pub(crate) enum HideAction {
    Hide,
    Unhide,
}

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
    pub(crate) source_cover_url: Option<String>,
    pub(crate) cover_source: Option<String>,
    pub(crate) cover_checked_at: Option<i64>,
    pub(crate) update_adapter: Option<String>,
    pub(crate) update_sort_dir: Option<String>,
    pub(crate) update_etag: Option<String>,
    pub(crate) update_last_modified: Option<String>,
    pub(crate) last_new_chapter_at: Option<i64>,
}

#[derive(Debug, Clone, Copy, Default)]
pub(crate) struct UpdateMetaPatch<'a> {
    pub(crate) adapter: Option<&'a str>,
    pub(crate) sort_dir: Option<&'a str>,
    pub(crate) etag: Option<&'a str>,
    pub(crate) last_modified: Option<&'a str>,
}

#[derive(Debug, Clone, FromRow)]
pub(crate) struct MangaMatchCandidate {
    pub(crate) id: i64,
    pub(crate) site: String,
    pub(crate) title: String,
    pub(crate) original_title: Option<String>,
    pub(crate) alt_titles_json: Option<String>,
    pub(crate) has_local_files: i64,
}

#[derive(Debug, Clone, Copy, Default)]
pub(crate) struct OfflineMangaDetails<'a> {
    pub(crate) alt_titles: &'a [String],
    pub(crate) description: Option<&'a str>,
    pub(crate) ratings_json: Option<&'a str>,
    pub(crate) source_cover_url: Option<&'a str>,
}

#[derive(Debug, Clone, FromRow, serde::Serialize, serde::Deserialize)]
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

#[derive(Debug, Clone, FromRow, serde::Serialize, serde::Deserialize)]
struct HistoryUndoSnapshotRow {
    chapter_url: String,
    chapter_name: String,
    scroll_ratio: f64,
    page_index: i64,
    read_at: i64,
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
    #[cfg(test)]
    pub(crate) async fn upsert_manga(&self, manga: &Manga) -> Result<i64, AppError> {
        self.upsert_manga_with_id(None, manga).await
    }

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

    pub(crate) async fn get_manga_by_id(&self, id: i64) -> Result<Option<MangaRow>, AppError> {
        let row = sqlx::query_as::<_, MangaRow>("SELECT * FROM manga WHERE id = ?")
            .bind(id)
            .fetch_optional(self.pool())
            .await?;
        Ok(row)
    }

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

    pub(crate) async fn list_chapters(&self, manga_id: i64) -> Result<Vec<ChapterRow>, AppError> {
        let rows = sqlx::query_as::<_, ChapterRow>(
            "SELECT * FROM chapter WHERE manga_id = ? ORDER BY idx ASC",
        )
        .bind(manga_id)
        .fetch_all(self.pool())
        .await?;
        Ok(rows)
    }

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

    pub(crate) async fn record_webview_chapter_visit(
        &self,
        manga_id: i64,
        chapter_url: &str,
        chapter_name: &str,
        chapter_number: Option<f64>,
        local_dir: &str,
    ) -> Result<(), AppError> {
        let now = now_unix_secs();
        let existing: Option<(String, String)> = sqlx::query_as(
            "SELECT url, name FROM chapter
             WHERE manga_id = ? AND RTRIM(url, '/') = RTRIM(?, '/')
             LIMIT 1",
        )
        .bind(manga_id)
        .bind(chapter_url)
        .fetch_optional(self.pool())
        .await?;

        if let Some((stored_url, stored_name)) = existing {
            let chapter_host = url::Url::parse(chapter_url)
                .ok()
                .and_then(|u| u.host_str().map(str::to_ascii_lowercase))
                .unwrap_or_default();
            let canonical_host = chapter_host
                .strip_prefix("www.")
                .unwrap_or(&chapter_host)
                .to_owned();
            let is_placeholder = |candidate: &str| {
                let t = candidate.trim();
                let lower = t.to_ascii_lowercase();
                t.is_empty()
                    || t == stored_url
                    || t == chapter_url
                    || lower.starts_with("http://")
                    || lower.starts_with("https://")
                    || (!chapter_host.is_empty()
                        && (lower == chapter_host
                            || lower.starts_with(&format!("{chapter_host}/"))))
                    || (!canonical_host.is_empty()
                        && (lower == canonical_host
                            || lower.starts_with(&format!("{canonical_host}/"))))
            };
            let should_rename = !is_placeholder(chapter_name) && is_placeholder(&stored_name);
            if should_rename {
                sqlx::query(
                    "UPDATE chapter
                     SET read = 1,
                         name = ?,
                         number = COALESCE(number, ?)
                     WHERE manga_id = ? AND url = ?",
                )
                .bind(chapter_name)
                .bind(chapter_number)
                .bind(manga_id)
                .bind(&stored_url)
                .execute(self.pool())
                .await?;
            } else {
                sqlx::query(
                    "UPDATE chapter
                     SET read = 1,
                         number = COALESCE(number, ?)
                     WHERE manga_id = ? AND url = ?",
                )
                .bind(chapter_number)
                .bind(manga_id)
                .bind(&stored_url)
                .execute(self.pool())
                .await?;
            }
        } else {
            let next_idx: i64 = sqlx::query_scalar(
                "SELECT COALESCE(MAX(idx) + 1, 0) FROM chapter WHERE manga_id = ?",
            )
            .bind(manga_id)
            .fetch_one(self.pool())
            .await?;
            sqlx::query(
                "INSERT INTO chapter
                    (manga_id, url, name, number, idx, read, local_dir, download_status, page_count)
                 VALUES (?, ?, ?, ?, ?, 1, ?, 'pending', 0)",
            )
            .bind(manga_id)
            .bind(chapter_url)
            .bind(chapter_name)
            .bind(chapter_number)
            .bind(next_idx)
            .bind(local_dir)
            .execute(self.pool())
            .await?;
        }

        sqlx::query(
            "UPDATE manga
             SET latest_chapter_url = ?,
                 latest_chapter_name = ?,
                 has_new = 0,
                 updated_at = ?
             WHERE id = ?",
        )
        .bind(chapter_url)
        .bind(chapter_name)
        .bind(now)
        .bind(manga_id)
        .execute(self.pool())
        .await?;
        Ok(())
    }

    #[expect(dead_code, reason = "used in tests")]
    pub(crate) async fn clear_has_new(&self, manga_id: i64) -> Result<(), AppError> {
        sqlx::query("UPDATE manga SET has_new = 0 WHERE id = ?")
            .bind(manga_id)
            .execute(self.pool())
            .await?;
        Ok(())
    }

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

    pub(crate) async fn mark_manga_detected_webtoon(&self, manga_id: i64) -> Result<(), AppError> {
        self.set_manga_detected_layout(manga_id, Some("webtoon"))
            .await
    }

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

    pub(crate) async fn set_manga_user_cover(
        &self,
        manga_id: i64,
        cover_url: &str,
    ) -> Result<(), AppError> {
        let now = now_unix_secs();
        sqlx::query(
            "UPDATE manga
             SET cover_url = ?,
                 cover_source = 'user',
                 cover_checked_at = ?,
                 updated_at = ?
             WHERE id = ?",
        )
        .bind(cover_url.trim())
        .bind(now)
        .bind(now)
        .bind(manga_id)
        .execute(self.pool())
        .await?;
        Ok(())
    }

    pub(crate) async fn save_resolved_manga_cover(
        &self,
        manga_id: i64,
        cover_url: &str,
        cover_source: &str,
    ) -> Result<bool, AppError> {
        let now = now_unix_secs();
        let res = sqlx::query(
            "UPDATE manga
             SET cover_url = ?,
                 cover_source = ?,
                 cover_checked_at = ?,
                 updated_at = MAX(updated_at, ?)
             WHERE id = ?
               AND COALESCE(cover_source, '') <> 'user'
               AND COALESCE(cover_url, '') NOT LIKE '%cover_custom_%'
               AND COALESCE(cover_url, '') NOT LIKE '%/cover/custom/%'",
        )
        .bind(cover_url.trim())
        .bind(cover_source.trim())
        .bind(now)
        .bind(now)
        .bind(manga_id)
        .execute(self.pool())
        .await?;
        Ok(res.rows_affected() > 0)
    }

    pub(crate) async fn record_manga_cover_not_found(&self, manga_id: i64) -> Result<(), AppError> {
        let now = now_unix_secs();
        sqlx::query(
            "UPDATE manga
             SET cover_source = 'not_found',
                 cover_checked_at = ?
             WHERE id = ?
               AND COALESCE(cover_source, '') <> 'user'
               AND NULLIF(TRIM(COALESCE(cover_url, '')), '') IS NULL",
        )
        .bind(now)
        .bind(manga_id)
        .execute(self.pool())
        .await?;
        Ok(())
    }

    pub(crate) async fn mark_manga_cover_checked(
        &self,
        manga_id: i64,
        cover_source: &str,
    ) -> Result<(), AppError> {
        let now = now_unix_secs();
        sqlx::query(
            "UPDATE manga
             SET cover_source = ?,
                 cover_checked_at = ?
             WHERE id = ?
               AND COALESCE(cover_source, '') <> 'user'
               AND COALESCE(cover_url, '') NOT LIKE '%cover_custom_%'
               AND COALESCE(cover_url, '') NOT LIKE '%/cover/custom/%'",
        )
        .bind(cover_source.trim())
        .bind(now)
        .bind(manga_id)
        .execute(self.pool())
        .await?;
        Ok(())
    }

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

    pub(crate) async fn list_targets_for_background_updates(
        &self,
        limit: i64,
    ) -> Result<Vec<MangaRow>, AppError> {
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
                COALESCE(m.checked_at, 0) ASC,
                COALESCE(h.read_at, b.created_at, m.updated_at) DESC
             LIMIT ?",
        )
        .bind(limit.max(1))
        .fetch_all(self.pool())
        .await?;
        Ok(rows)
    }

    pub(crate) async fn load_existing_chapter_baseline(
        &self,
        manga_id: i64,
    ) -> Result<(HashSet<String>, Option<f64>, i64), AppError> {
        let rows: Vec<(String, Option<f64>, i64)> =
            sqlx::query_as("SELECT url, number, idx FROM chapter WHERE manga_id = ?")
                .bind(manga_id)
                .fetch_all(self.pool())
                .await?;
        let mut urls = HashSet::with_capacity(rows.len());
        let mut max_num: Option<f64> = None;
        let mut max_idx: i64 = -1;
        for (url, num, idx) in rows {
            urls.insert(url.trim().trim_end_matches('/').to_owned());
            if let Some(n) = num
                && n.is_finite()
            {
                max_num = Some(max_num.map_or(n, |cur| cur.max(n)));
            }
            if idx > max_idx {
                max_idx = idx;
            }
        }
        Ok((urls, max_num, max_idx))
    }

    pub(crate) async fn touch_update_checked_only(
        &self,
        manga_id: i64,
        patch: &UpdateMetaPatch<'_>,
    ) -> Result<(), AppError> {
        let now = now_unix_secs();
        sqlx::query(
            "UPDATE manga
             SET checked_at = ?,
                 update_adapter = COALESCE(?, update_adapter),
                 update_sort_dir = COALESCE(?, update_sort_dir),
                 update_etag = COALESCE(?, update_etag),
                 update_last_modified = COALESCE(?, update_last_modified)
             WHERE id = ?",
        )
        .bind(now)
        .bind(patch.adapter)
        .bind(patch.sort_dir)
        .bind(patch.etag)
        .bind(patch.last_modified)
        .bind(manga_id)
        .execute(self.pool())
        .await?;
        Ok(())
    }

    pub(crate) async fn append_incremental_new_chapters(
        &self,
        manga_id: i64,
        new_chapters: &[ChapterRef],
        start_idx: i64,
        patch: &UpdateMetaPatch<'_>,
    ) -> Result<Vec<ChapterRef>, AppError> {
        if new_chapters.is_empty() {
            self.touch_update_checked_only(manga_id, patch).await?;
            return Ok(Vec::new());
        }
        let now = now_unix_secs();
        let mut tx = self.pool().begin().await?;
        let mut inserted: Vec<ChapterRef> = Vec::with_capacity(new_chapters.len());
        let mut next_idx = start_idx.saturating_add(1);
        for ch in new_chapters {
            let res = sqlx::query(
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
            .bind(ch.scanlation_group.as_deref())
            .bind(ch.wait_free_at.as_deref())
            .execute(&mut *tx)
            .await?;
            if res.rows_affected() > 0 {
                next_idx = next_idx.saturating_add(1);
                inserted.push(ch.clone());
            }
        }
        if let Some(latest) = inserted.last() {
            sqlx::query(
                "UPDATE manga
                 SET has_new = 1,
                     latest_chapter_url = ?,
                     latest_chapter_name = ?,
                     checked_at = ?,
                     last_new_chapter_at = ?,
                     updated_at = ?,
                     update_adapter = COALESCE(?, update_adapter),
                     update_sort_dir = COALESCE(?, update_sort_dir),
                     update_etag = COALESCE(?, update_etag),
                     update_last_modified = COALESCE(?, update_last_modified)
                 WHERE id = ?",
            )
            .bind(latest.url.as_str())
            .bind(&latest.name)
            .bind(now)
            .bind(now)
            .bind(now)
            .bind(patch.adapter)
            .bind(patch.sort_dir)
            .bind(patch.etag)
            .bind(patch.last_modified)
            .bind(manga_id)
            .execute(&mut *tx)
            .await?;
        } else {
            sqlx::query(
                "UPDATE manga
                 SET checked_at = ?,
                     update_adapter = COALESCE(?, update_adapter),
                     update_sort_dir = COALESCE(?, update_sort_dir),
                     update_etag = COALESCE(?, update_etag),
                     update_last_modified = COALESCE(?, update_last_modified)
                 WHERE id = ?",
            )
            .bind(now)
            .bind(patch.adapter)
            .bind(patch.sort_dir)
            .bind(patch.etag)
            .bind(patch.last_modified)
            .bind(manga_id)
            .execute(&mut *tx)
            .await?;
        }
        tx.commit().await?;
        Ok(inserted)
    }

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

    pub(crate) async fn find_manga_by_url(
        &self,
        raw_url: &str,
    ) -> Result<Option<MangaRow>, AppError> {
        let row = sqlx::query_as::<_, MangaRow>(
            "SELECT * FROM manga
             WHERE RTRIM(url, '/') = RTRIM(?, '/')
                OR RTRIM(COALESCE(canonical_url, ''), '/') = RTRIM(?, '/')
             LIMIT 1",
        )
        .bind(raw_url)
        .bind(raw_url)
        .fetch_optional(self.pool())
        .await?;
        if row.is_some() {
            return Ok(row);
        }
        let via_chapter = sqlx::query_as::<_, MangaRow>(
            "SELECT m.* FROM manga m
             INNER JOIN chapter c ON c.manga_id = m.id
             WHERE RTRIM(c.url, '/') = RTRIM(?, '/')
             LIMIT 1",
        )
        .bind(raw_url)
        .fetch_optional(self.pool())
        .await?;
        Ok(via_chapter)
    }

    pub(crate) async fn get_manga_updated_at(&self, manga_id: i64) -> Result<i64, AppError> {
        let val: Option<i64> = sqlx::query_scalar("SELECT updated_at FROM manga WHERE id = ?")
            .bind(manga_id)
            .fetch_optional(self.pool())
            .await?;
        Ok(val.unwrap_or(0))
    }

    #[expect(
        clippy::type_complexity,
        reason = "internal tuple for offline chapter batching"
    )]
    #[expect(
        clippy::too_many_arguments,
        clippy::too_many_lines,
        reason = "transactional offline manga + chapter upsert with trailing-slash dedup and stale pruning"
    )]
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
        let source_cover_url = trimmed_opt(details.source_cover_url);
        let latest_url = chapters.last().map(|(u, _, _, _, _, _)| u.as_str());
        let latest_name = chapters.last().map(|(_, n, _, _, _, _)| n.as_str());
        let mut tx = self.pool().begin().await?;
        let existing_id: Option<i64> = sqlx::query_scalar(
            "SELECT id FROM manga
             WHERE RTRIM(url, '/') = RTRIM(?, '/')
                OR RTRIM(COALESCE(canonical_url, ''), '/') = RTRIM(?, '/')
             LIMIT 1",
        )
        .bind(url)
        .bind(url)
        .fetch_optional(&mut *tx)
        .await?;
        let manga_id = if let Some(id) = existing_id {
            sqlx::query(
                "UPDATE manga
                 SET title = ?,
                     site = COALESCE(NULLIF(TRIM(site), ''), ?),
                     cover_url = CASE
                         WHEN COALESCE(cover_source, '') = 'user'
                              OR COALESCE(cover_url, '') LIKE '%cover_custom_%'
                              OR COALESCE(cover_url, '') LIKE '%/cover/custom/%'
                         THEN cover_url
                         ELSE COALESCE(NULLIF(TRIM(cover_url), ''), ?)
                     END,
                     source_cover_url = COALESCE(?, source_cover_url),
                     tags_json = COALESCE(?, tags_json),
                     alt_titles_json = COALESCE(?, alt_titles_json),
                     description = COALESCE(?, description),
                     external_ratings_json = COALESCE(?, external_ratings_json),
                     latest_chapter_url = COALESCE(?, latest_chapter_url),
                     latest_chapter_name = COALESCE(?, latest_chapter_name),
                     local_dir = COALESCE(local_dir, ?),
                     updated_at = ?
                 WHERE id = ?",
            )
            .bind(title)
            .bind(site)
            .bind(cover_url)
            .bind(source_cover_url)
            .bind(&tags_json)
            .bind(&alt_titles_json)
            .bind(description)
            .bind(ratings_json)
            .bind(latest_url)
            .bind(latest_name)
            .bind(local_dir)
            .bind(now)
            .bind(id)
            .execute(&mut *tx)
            .await?;
            id
        } else {
            let res = sqlx::query(
                "INSERT INTO manga
                    (url, site, title, cover_url, source_cover_url, latest_chapter_url, latest_chapter_name,
                     tags_json, alt_titles_json, description, external_ratings_json,
                     local_dir, download_status, created_at, updated_at)
                 VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?)",
            )
            .bind(url)
            .bind(site)
            .bind(title)
            .bind(cover_url)
            .bind(source_cover_url)
            .bind(latest_url)
            .bind(latest_name)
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

        let stored_rows: Vec<(String, i64, String)> =
            sqlx::query_as("SELECT url, read, download_status FROM chapter WHERE manga_id = ?")
                .bind(manga_id)
                .fetch_all(&mut *tx)
                .await?;
        if !stored_rows.is_empty() {
            let mut by_norm: HashMap<&str, &str> = HashMap::with_capacity(stored_rows.len());
            for (stored, _, _) in &stored_rows {
                by_norm.insert(stored.trim_end_matches('/'), stored.as_str());
            }
            for (ch_url, _, _, _, _, _) in chapters {
                let norm = ch_url.trim_end_matches('/');
                if let Some(&old_exact) = by_norm.get(norm)
                    && old_exact != ch_url.as_str()
                {
                    let _ = sqlx::query(
                        "UPDATE OR IGNORE chapter SET url = ? WHERE manga_id = ? AND url = ?",
                    )
                    .bind(ch_url)
                    .bind(manga_id)
                    .bind(old_exact)
                    .execute(&mut *tx)
                    .await?;
                }
            }
        }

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

        if chapters.len() > 1 {
            let valid_norms: HashSet<&str> = chapters
                .iter()
                .map(|(u, _, _, _, _, _)| u.trim_end_matches('/'))
                .collect();
            let existing_count = stored_rows.len();
            let looks_truncated =
                existing_count >= 30 && chapters.len().saturating_mul(4) < existing_count;
            if !looks_truncated {
                for (stored_url, read_flag, dl_status) in stored_rows {
                    if read_flag == 0
                        && dl_status != "done"
                        && dl_status != "downloading"
                        && !valid_norms.contains(stored_url.trim_end_matches('/'))
                    {
                        sqlx::query("DELETE FROM chapter WHERE manga_id = ? AND url = ?")
                            .bind(manga_id)
                            .bind(&stored_url)
                            .execute(&mut *tx)
                            .await?;
                    }
                }
            }
        }

        tx.commit().await?;
        Ok(manga_id)
    }

    #[expect(
        clippy::too_many_lines,
        reason = "atomic chapter tune sync with full undo snapshot and history preservation"
    )]
    pub(crate) async fn sync_tuned_manga_chapters_with_snapshot(
        &self,
        manga_id: i64,
        chapters: &[mangacore::url_manga::meta::FoundChapter],
    ) -> Result<bool, AppError> {
        let mut deduped: Vec<&mangacore::url_manga::meta::FoundChapter> =
            Vec::with_capacity(chapters.len());
        let mut valid_norms: HashSet<String> = HashSet::with_capacity(chapters.len());
        for ch in chapters {
            let norm = ch.url.trim().trim_end_matches('/').to_ascii_lowercase();
            if norm.is_empty() || !valid_norms.insert(norm) {
                continue;
            }
            deduped.push(ch);
        }
        if deduped.is_empty() {
            return Ok(false);
        }

        let now = now_unix_secs();
        let mut tx = self.pool().begin().await?;
        let existing_chapters = sqlx::query_as::<_, ChapterRow>(
            "SELECT * FROM chapter WHERE manga_id = ? ORDER BY idx ASC",
        )
        .bind(manga_id)
        .fetch_all(&mut *tx)
        .await?;
        let existing_history = sqlx::query_as::<_, HistoryUndoSnapshotRow>(
            "SELECT chapter_url, chapter_name, scroll_ratio, page_index, read_at
             FROM history WHERE manga_id = ? LIMIT 1",
        )
        .bind(manga_id)
        .fetch_optional(&mut *tx)
        .await?;

        let chapters_json =
            serde_json::to_string(&existing_chapters).map_err(|e| AppError::Internal {
                message: format!("failed to serialize chapter undo snapshot: {e}"),
            })?;
        let history_json = existing_history
            .as_ref()
            .and_then(|h| serde_json::to_string(h).ok());
        sqlx::query(
            "INSERT INTO chapter_tune_undo_snapshots (manga_id, chapters_json, history_json, updated_at)
             VALUES (?, ?, ?, ?)
             ON CONFLICT(manga_id) DO UPDATE SET
               chapters_json = excluded.chapters_json,
               history_json = excluded.history_json,
               updated_at = excluded.updated_at",
        )
        .bind(manga_id)
        .bind(&chapters_json)
        .bind(history_json.as_deref())
        .bind(now)
        .execute(&mut *tx)
        .await?;

        let mut by_norm: HashMap<String, String> = HashMap::with_capacity(existing_chapters.len());
        for row in &existing_chapters {
            by_norm.insert(
                row.url.trim_end_matches('/').to_ascii_lowercase(),
                row.url.clone(),
            );
        }
        for ch in &deduped {
            let fresh = ch.url.trim();
            let norm = fresh.trim_end_matches('/').to_ascii_lowercase();
            if let Some(old_exact) = by_norm.get(&norm)
                && old_exact != fresh
            {
                let _ = sqlx::query(
                    "UPDATE OR IGNORE chapter SET url = ? WHERE manga_id = ? AND url = ?",
                )
                .bind(fresh)
                .bind(manga_id)
                .bind(old_exact)
                .execute(&mut *tx)
                .await?;
            }
        }

        for (idx, ch) in deduped.iter().enumerate() {
            let idx_i64 = i64::try_from(idx).unwrap_or(i64::MAX);
            let ch_url = ch.url.trim();
            let display_name = if ch.display_name.trim().is_empty() {
                ch.chapter_num
                    .map_or_else(|| "Chapter".to_owned(), |n| format!("Chapter {n}"))
            } else {
                ch.display_name.trim().to_owned()
            };
            let local_dir = mangacore::url_manga::download::chapter_folder_name(ch_url);
            sqlx::query(
                "INSERT INTO chapter (manga_id, url, name, number, idx, local_dir, download_status, page_count)
                 VALUES (?, ?, ?, ?, ?, ?, 'pending', 0)
                 ON CONFLICT(manga_id, url) DO UPDATE SET
                    name = excluded.name,
                    number = COALESCE(excluded.number, chapter.number),
                    idx = excluded.idx,
                    local_dir = COALESCE(chapter.local_dir, excluded.local_dir)",
            )
            .bind(manga_id)
            .bind(ch_url)
            .bind(&display_name)
            .bind(ch.chapter_num)
            .bind(idx_i64)
            .bind(&local_dir)
            .execute(&mut *tx)
            .await?;
        }

        for row in &existing_chapters {
            let norm = row.url.trim_end_matches('/').to_ascii_lowercase();
            if !valid_norms.contains(&norm) {
                sqlx::query("DELETE FROM chapter WHERE manga_id = ? AND url = ?")
                    .bind(manga_id)
                    .bind(&row.url)
                    .execute(&mut *tx)
                    .await?;
            }
        }

        if let Some(ref hist) = existing_history
            && !valid_norms.contains(&hist.chapter_url.trim_end_matches('/').to_ascii_lowercase())
        {
            sqlx::query("DELETE FROM history WHERE manga_id = ?")
                .bind(manga_id)
                .execute(&mut *tx)
                .await?;
            sqlx::query("DELETE FROM reader_session WHERE id = 1 AND manga_id = ?")
                .bind(manga_id)
                .execute(&mut *tx)
                .await?;
        }

        if let Some(last) = deduped.last() {
            let latest_name = if last.display_name.trim().is_empty() {
                last.chapter_num
                    .map_or_else(|| "Chapter".to_owned(), |n| format!("Chapter {n}"))
            } else {
                last.display_name.trim().to_owned()
            };
            sqlx::query(
                "UPDATE manga
                 SET latest_chapter_url = ?, latest_chapter_name = ?, updated_at = ?
                 WHERE id = ?",
            )
            .bind(last.url.trim())
            .bind(&latest_name)
            .bind(now)
            .bind(manga_id)
            .execute(&mut *tx)
            .await?;
        }

        tx.commit().await?;
        self.refresh_manga_download_status(Some(manga_id)).await?;
        Ok(true)
    }

    async fn restore_undo_history_state(
        tx: &mut sqlx::Transaction<'_, Sqlite>,
        manga_id: i64,
        chapters: &[ChapterRow],
        history_json: Option<String>,
    ) -> Result<(), AppError> {
        if let Some(h_json) = history_json
            && let Ok(h) = serde_json::from_str::<HistoryUndoSnapshotRow>(&h_json)
        {
            sqlx::query(
                "INSERT INTO history (manga_id, chapter_url, chapter_name, scroll_ratio, page_index, read_at)
                 VALUES (?, ?, ?, ?, ?, ?)
                 ON CONFLICT(manga_id) DO UPDATE SET
                   chapter_url = excluded.chapter_url,
                   chapter_name = excluded.chapter_name,
                   scroll_ratio = excluded.scroll_ratio,
                   page_index = excluded.page_index,
                   read_at = excluded.read_at",
            )
            .bind(manga_id)
            .bind(&h.chapter_url)
            .bind(&h.chapter_name)
            .bind(h.scroll_ratio)
            .bind(h.page_index)
            .bind(h.read_at)
            .execute(&mut **tx)
            .await?;
            return Ok(());
        }
        let restored_norms: HashSet<String> = chapters
            .iter()
            .map(|c| c.url.trim_end_matches('/').to_ascii_lowercase())
            .collect();
        let current_hist: Option<(String,)> =
            sqlx::query_as("SELECT chapter_url FROM history WHERE manga_id = ? LIMIT 1")
                .bind(manga_id)
                .fetch_optional(&mut **tx)
                .await?;
        if let Some((cur_url,)) = current_hist
            && !restored_norms.contains(&cur_url.trim_end_matches('/').to_ascii_lowercase())
        {
            sqlx::query("DELETE FROM history WHERE manga_id = ?")
                .bind(manga_id)
                .execute(&mut **tx)
                .await?;
            sqlx::query("DELETE FROM reader_session WHERE id = 1 AND manga_id = ?")
                .bind(manga_id)
                .execute(&mut **tx)
                .await?;
        }
        Ok(())
    }

    pub(crate) async fn restore_chapter_tune_undo_snapshot(
        &self,
        manga_id: i64,
    ) -> Result<bool, AppError> {
        let mut tx = self.pool().begin().await?;
        let snap: Option<(String, Option<String>)> = sqlx::query_as(
            "SELECT chapters_json, history_json FROM chapter_tune_undo_snapshots WHERE manga_id = ? LIMIT 1",
        )
        .bind(manga_id)
        .fetch_optional(&mut *tx)
        .await?;
        let Some((chapters_json, history_json)) = snap else {
            return Ok(false);
        };
        let Ok(chapters) = serde_json::from_str::<Vec<ChapterRow>>(&chapters_json) else {
            return Ok(false);
        };
        if chapters.is_empty() {
            return Ok(false);
        }

        sqlx::query("DELETE FROM chapter WHERE manga_id = ?")
            .bind(manga_id)
            .execute(&mut *tx)
            .await?;
        for row in &chapters {
            sqlx::query(
                "INSERT INTO chapter
                    (manga_id, url, name, number, idx, read, volume, published_at, language,
                     source_id, access_state, scanlation_group, wait_free_at,
                     local_dir, download_status, page_count, download_error)
                 VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?)",
            )
            .bind(manga_id)
            .bind(&row.url)
            .bind(&row.name)
            .bind(row.number)
            .bind(row.idx)
            .bind(row.read)
            .bind(row.volume.as_deref())
            .bind(row.published_at.as_deref())
            .bind(row.language.as_deref())
            .bind(row.source_id.as_deref())
            .bind(&row.access_state)
            .bind(row.scanlation_group.as_deref())
            .bind(row.wait_free_at.as_deref())
            .bind(row.local_dir.as_deref())
            .bind(&row.download_status)
            .bind(row.page_count)
            .bind(row.download_error.as_deref())
            .execute(&mut *tx)
            .await?;
        }

        Self::restore_undo_history_state(&mut tx, manga_id, &chapters, history_json).await?;

        if let Some(last) = chapters.last() {
            sqlx::query(
                "UPDATE manga
                 SET latest_chapter_url = ?, latest_chapter_name = ?, updated_at = ?
                 WHERE id = ?",
            )
            .bind(&last.url)
            .bind(&last.name)
            .bind(now_unix_secs())
            .bind(manga_id)
            .execute(&mut *tx)
            .await?;
        }

        sqlx::query("DELETE FROM chapter_tune_undo_snapshots WHERE manga_id = ?")
            .bind(manga_id)
            .execute(&mut *tx)
            .await?;

        tx.commit().await?;
        self.refresh_manga_download_status(Some(manga_id)).await?;
        Ok(true)
    }

    pub(crate) async fn get_manga_source_cover_url(
        &self,
        manga_id: i64,
    ) -> Result<Option<String>, AppError> {
        let row: Option<(Option<String>,)> =
            sqlx::query_as("SELECT source_cover_url FROM manga WHERE id = ? LIMIT 1")
                .bind(manga_id)
                .fetch_optional(self.pool())
                .await?;
        Ok(row
            .and_then(|(v,)| v)
            .map(|s| s.trim().to_owned())
            .filter(|s| !s.is_empty()))
    }

    pub(crate) async fn update_manga_recovered_cover(
        &self,
        manga_id: i64,
        cover_url: &str,
        source_cover_url: Option<&str>,
    ) -> Result<(), AppError> {
        sqlx::query(
            "UPDATE manga
             SET cover_url = ?,
                 source_cover_url = COALESCE(?, source_cover_url),
                 updated_at = MAX(updated_at, ?)
             WHERE id = ?",
        )
        .bind(cover_url)
        .bind(source_cover_url)
        .bind(now_unix_secs())
        .bind(manga_id)
        .execute(self.pool())
        .await?;
        Ok(())
    }

    pub(crate) async fn set_manga_local_dir(
        &self,
        manga_id: i64,
        local_dir: &str,
    ) -> Result<(), AppError> {
        sqlx::query("UPDATE manga SET local_dir = ? WHERE id = ? AND local_dir IS NULL")
            .bind(local_dir)
            .bind(manga_id)
            .execute(self.pool())
            .await?;
        Ok(())
    }

    pub(crate) async fn update_manga_external_enrichment(
        &self,
        manga_id: i64,
        ratings_json: Option<&str>,
        description: Option<&str>,
        tags: &[String],
    ) -> Result<(), AppError> {
        let tags_json = json_vec_opt(tags);
        let clean_desc = trimmed_opt(description);
        let clean_ratings = trimmed_opt(ratings_json);
        if clean_ratings.is_none() && clean_desc.is_none() && tags_json.is_none() {
            return Ok(());
        }
        sqlx::query(
            "UPDATE manga
             SET external_ratings_json = COALESCE(?, external_ratings_json),
                 description = COALESCE(NULLIF(TRIM(description), ''), ?),
                 tags_json = COALESCE(NULLIF(TRIM(tags_json), ''), ?)
             WHERE id = ?",
        )
        .bind(clean_ratings)
        .bind(clean_desc)
        .bind(tags_json.as_deref())
        .bind(manga_id)
        .execute(self.pool())
        .await?;
        Ok(())
    }

    #[expect(dead_code, reason = "retained for direct status writes and tests")]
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
            "UPDATE chapter
             SET download_status = ?, page_count = ?, download_error = ?
             WHERE manga_id = ? AND (url = ? OR RTRIM(url, '/') = RTRIM(?, '/'))",
        )
        .bind(download_status)
        .bind(page_count)
        .bind(download_error)
        .bind(manga_id)
        .bind(chapter_url)
        .bind(chapter_url)
        .execute(self.pool())
        .await?;
        Ok(())
    }

    pub(crate) async fn set_chapter_local_dir(
        &self,
        manga_id: i64,
        chapter_url: &str,
        local_dir: &str,
    ) -> Result<(), AppError> {
        sqlx::query(
            "UPDATE chapter
             SET local_dir = ?
             WHERE manga_id = ? AND (url = ? OR RTRIM(url, '/') = RTRIM(?, '/')) AND local_dir IS NULL",
        )
        .bind(local_dir)
        .bind(manga_id)
        .bind(chapter_url)
        .bind(chapter_url)
        .execute(self.pool())
        .await?;
        Ok(())
    }

    pub(crate) async fn reset_manga_chapters_cache_state(
        &self,
        manga_id: i64,
    ) -> Result<(), AppError> {
        sqlx::query(
            "UPDATE chapter
             SET download_status = 'pending', page_count = 0, download_error = NULL
             WHERE manga_id = ?",
        )
        .bind(manga_id)
        .execute(self.pool())
        .await?;
        self.refresh_manga_download_status(Some(manga_id)).await
    }

    pub(crate) async fn list_offline_manga_meta(
        &self,
    ) -> Result<Vec<(i64, String, String, String)>, AppError> {
        Ok(sqlx::query_as(
            "SELECT id, title, site, local_dir FROM manga WHERE local_dir IS NOT NULL",
        )
        .fetch_all(self.pool())
        .await?)
    }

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

    pub(crate) async fn reset_stale_downloads(&self) -> Result<(), AppError> {
        sqlx::query(
            "UPDATE chapter SET download_status = 'pending' WHERE download_status = 'downloading'",
        )
        .execute(self.pool())
        .await?;
        Ok(())
    }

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
        let row = sqlx::query_as::<_, ChapterRow>(
            "SELECT * FROM chapter
             WHERE manga_id = ? AND (url = ? OR RTRIM(url, '/') = RTRIM(?, '/'))
             LIMIT 1",
        )
        .bind(manga_id)
        .bind(chapter_url)
        .bind(chapter_url)
        .fetch_optional(self.pool())
        .await?;
        Ok(row)
    }

    #[cfg(test)]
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

    pub(crate) async fn list_hidden_manga(&self) -> Result<Vec<MangaRow>, AppError> {
        let rows = sqlx::query_as::<_, MangaRow>(
            "SELECT * FROM manga WHERE hidden = 1 ORDER BY updated_at DESC",
        )
        .fetch_all(self.pool())
        .await?;
        Ok(rows)
    }

    pub(crate) async fn delete_manga_permanently(&self, manga_id: i64) -> Result<(), AppError> {
        let mut tx = self.pool().begin().await?;
        sqlx::query("DELETE FROM manga WHERE id = ?")
            .bind(manga_id)
            .execute(&mut *tx)
            .await?;
        sqlx::query("DELETE FROM reader_session WHERE id = 1 AND manga_id = ?")
            .bind(manga_id)
            .execute(&mut *tx)
            .await?;
        if let Some((json,)) = sqlx::query_as::<_, (String,)>(
            "SELECT value FROM settings WHERE key = 'last_reading_destination_v1' LIMIT 1",
        )
        .fetch_optional(&mut *tx)
        .await?
            && serde_json::from_str::<serde_json::Value>(&json)
                .ok()
                .and_then(|v| v.get("mangaId").and_then(serde_json::Value::as_i64))
                == Some(manga_id)
        {
            sqlx::query("DELETE FROM settings WHERE key = 'last_reading_destination_v1'")
                .execute(&mut *tx)
                .await?;
        }
        tx.commit().await?;
        Ok(())
    }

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

    #[tokio::test]
    async fn chapter_tune_sync_and_undo_restores_history_and_chapter_count_and_guards_empty() {
        let db = Database::open_in_memory().await.expect("open in-memory db");
        let ch1 = ChapterRef::simple(
            Url::parse("https://example.invalid/manga/demo/chap-1").expect("url"),
            "Chapter 1".to_owned(),
            Some(1.0),
        );
        let ch2 = ChapterRef::simple(
            Url::parse("https://example.invalid/manga/demo/chap-2").expect("url"),
            "Chapter 2".to_owned(),
            Some(2.0),
        );
        let ch3 = ChapterRef::simple(
            Url::parse("https://example.invalid/manga/demo/chap-3").expect("url"),
            "Chapter 3".to_owned(),
            Some(3.0),
        );
        let manga = Manga::minimal(
            Url::parse("https://example.invalid/manga/demo").expect("url"),
            SiteId::generic("example.invalid"),
            "Demo".to_owned(),
            None,
            vec![ch1, ch2, ch3],
        );
        let manga_id = db.upsert_manga(&manga).await.expect("upsert");
        db.toggle_bookmark(manga_id).await.expect("bookmark");
        db.mark_chapter_read(manga_id, "https://example.invalid/manga/demo/chap-2")
            .await
            .expect("mark read");
        db.update_chapter_download_state(
            manga_id,
            "https://example.invalid/manga/demo/chap-2",
            "done",
            14,
            None,
        )
        .await
        .expect("mark downloaded");
        db.save_history(
            manga_id,
            "https://example.invalid/manga/demo/chap-2",
            "Chapter 2",
            0.75,
            9,
        )
        .await
        .expect("save history");

        let empty_applied = db
            .sync_tuned_manga_chapters_with_snapshot(manga_id, &[])
            .await
            .expect("empty guard");
        assert!(
            !empty_applied,
            "empty tuned chapter list must never wipe existing chapters"
        );
        assert_eq!(db.list_chapters(manga_id).await.expect("list").len(), 3);

        let narrowed = vec![mangacore::url_manga::meta::FoundChapter {
            url: "https://example.invalid/manga/demo/chap-1".to_owned(),
            display_name: "Chapter 1".to_owned(),
            chapter_num: Some(1.0),
        }];
        let applied = db
            .sync_tuned_manga_chapters_with_snapshot(manga_id, &narrowed)
            .await
            .expect("narrow");
        assert!(applied);
        assert_eq!(db.list_chapters(manga_id).await.expect("list").len(), 1);
        assert!(
            db.is_bookmarked(manga_id).await.expect("bookmark check"),
            "bookmark must never be deleted by chapter tuning"
        );
        assert!(
            db.get_history_for_manga(manga_id)
                .await
                .expect("hist")
                .is_none(),
            "orphaned history for removed chapter may be cleared until undo"
        );

        let restored = db
            .restore_chapter_tune_undo_snapshot(manga_id)
            .await
            .expect("undo restore");
        assert!(restored);
        let after_undo = db.list_chapters(manga_id).await.expect("list after undo");
        assert_eq!(
            after_undo.len(),
            3,
            "undo must restore exact old chapter count"
        );
        assert_eq!(after_undo[1].read, 1, "undo must restore chapter read flag");
        assert_eq!(after_undo[1].download_status, "done");
        assert_eq!(after_undo[1].page_count, 14);
        let restored_hist = db
            .get_history_for_manga(manga_id)
            .await
            .expect("hist after undo")
            .expect("history must be restored on undo");
        assert_eq!(
            restored_hist.chapter_url,
            "https://example.invalid/manga/demo/chap-2"
        );
        assert_eq!(restored_hist.page_index, 9);

        let second_undo = db
            .restore_chapter_tune_undo_snapshot(manga_id)
            .await
            .expect("second undo");
        assert!(
            !second_undo,
            "undo snapshot is single-use until next confirm"
        );

        db.remove_history(manga_id).await.expect("clear history");
        let expanded = vec![
            mangacore::url_manga::meta::FoundChapter {
                url: "https://example.invalid/manga/demo/chap-1".to_owned(),
                display_name: "Chapter 1".to_owned(),
                chapter_num: Some(1.0),
            },
            mangacore::url_manga::meta::FoundChapter {
                url: "https://example.invalid/manga/demo/chap-4".to_owned(),
                display_name: "Chapter 4".to_owned(),
                chapter_num: Some(4.0),
            },
        ];
        assert!(
            db.sync_tuned_manga_chapters_with_snapshot(manga_id, &expanded)
                .await
                .expect("expand")
        );
        db.save_history(
            manga_id,
            "https://example.invalid/manga/demo/chap-4",
            "Chapter 4",
            0.5,
            3,
        )
        .await
        .expect("read added chap");
        assert!(
            db.restore_chapter_tune_undo_snapshot(manga_id)
                .await
                .expect("undo clears orphaned history")
        );
        assert!(
            db.get_history_for_manga(manga_id)
                .await
                .expect("hist after undo")
                .is_none(),
            "undoing back to pre-history state must drop orphaned history of removed expanded chapter"
        );
    }
}
