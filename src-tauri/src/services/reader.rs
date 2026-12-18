//! Chapter loading, obsolete-scrape cancellation, neighbor-chapter fallback from SQLite,
//! and image token signing.

use bytes::Bytes;
use mangacore::ChapterAccessState;
use serde::Serialize;
use tauri::{AppHandle, Manager};

use crate::cache::ImageCache;
use crate::cache::image::CacheEntryMeta;
use crate::error::AppError;
use crate::image_proxy::{encode_cover_token, encode_page_token, resolve_image_bytes};
use crate::state::AppState;

/// Bounds background leading-page pre-warming for prefetched next chapters.

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct SavedImageOutcome {
    pub saved_path: String,
    pub file_name: String,
    pub bytes: u64,
}

/// Outcome returned after persisting a reader page as the manga's new cover.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct SetCoverOutcome {
    pub manga_id: i64,
    pub cover_token: String,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct ChapterView {
    pub url: String,
    pub name: String,
    pub images: Vec<String>,
    pub prev: Option<String>,
    pub next: Option<String>,
    pub prev_free: Option<String>,
    pub next_free: Option<String>,
    pub manga_id: Option<i64>,
    pub access_state: ChapterAccessState,
    pub wait_free_at: Option<String>,
    pub scanlation_group: Option<String>,
    pub lock_reason: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct PageImageView {
    pub index: usize,
    pub img_url: String,
    pub headers: std::collections::HashMap<String, String>,
}

/// Returns a chapter's pages for the reader. This is the only path that triggers a
/// chapter download: a cached chapter is served from disk, otherwise it is fetched now
/// (cancelling the manga's previously loading chapter). `cache_only` (reader prefetch)
/// never touches the network.
pub(crate) async fn get_offline_chapter(
    app: &AppHandle,
    state: &std::sync::Arc<AppState>,
    manga_id: i64,
    chapter_url: &str,
    cache_only: bool,
) -> Result<ChapterView, AppError> {
    if crate::services::comics::is_local_comic_url(chapter_url) {
        let local_url = url::Url::parse(chapter_url).map_err(|e| AppError::Internal {
            message: format!("invalid local chapter url: {e}"),
        })?;
        let (local_ch, _) = crate::services::comics::load_local_chapter(state, &local_url).await?;
        let images = local_ch
            .images
            .iter()
            .map(|img| encode_page_token(img, None, None, None, &state.proxy_key))
            .collect();
        let chapters = state.db.list_chapters(manga_id).await?;
        let pos = chapters.iter().position(|c| c.url == chapter_url);
        let prev = pos
            .and_then(|i| i.checked_sub(1))
            .map(|i| chapters[i].url.clone());
        let next = pos.and_then(|i| chapters.get(i + 1)).map(|c| c.url.clone());
        let name = pos.map_or_else(|| "Chapter".to_owned(), |i| chapters[i].name.clone());
        return Ok(ChapterView {
            url: chapter_url.to_owned(),
            name,
            images,
            prev: prev.clone(),
            next: next.clone(),
            prev_free: prev,
            next_free: next,
            manga_id: Some(manga_id),
            access_state: ChapterAccessState::Free,
            wait_free_at: None,
            scanlation_group: None,
            lock_reason: None,
        });
    }

    crate::services::url_manga::ensure_chapter(app, state, manga_id, chapter_url, cache_only)
        .await?;

    let manga = state
        .db
        .get_manga_by_id(manga_id)
        .await?
        .ok_or_else(|| AppError::NotFound {
            message: format!("manga {manga_id} not found"),
        })?;
    let chapter = state
        .db
        .get_chapter_by_url(manga_id, chapter_url)
        .await?
        .ok_or_else(|| AppError::NotFound {
            message: "chapter not found".to_owned(),
        })?;

    if chapter.download_status != "done" {
        return Err(AppError::Internal {
            message: "CHAPTER_NOT_DOWNLOADED".to_owned(),
        });
    }

    let manga_dir = manga.local_dir.ok_or_else(|| AppError::Internal {
        message: "CHAPTER_NOT_DOWNLOADED".to_owned(),
    })?;
    let chapter_dir = chapter.local_dir.ok_or_else(|| AppError::Internal {
        message: "CHAPTER_NOT_DOWNLOADED".to_owned(),
    })?;

    let pages = crate::services::url_manga::list_offline_chapter_pages(
        state,
        &manga_dir,
        &chapter_dir,
    )?;
    let images = pages.into_iter().map(|p| p.img_url).collect();

    let chapters = state.db.list_chapters(manga_id).await?;
    let pos = chapters.iter().position(|c| c.url == chapter_url);
    let prev = pos
        .and_then(|i| i.checked_sub(1))
        .map(|i| chapters[i].url.clone());
    let next = pos.and_then(|i| chapters.get(i + 1)).map(|c| c.url.clone());

    Ok(ChapterView {
        url: chapter_url.to_owned(),
        name: chapter.name,
        images,
        prev: prev.clone(),
        next: next.clone(),
        prev_free: prev,
        next_free: next,
        manga_id: Some(manga_id),
        access_state: ChapterAccessState::Free,
        wait_free_at: None,
        scanlation_group: chapter.scanlation_group,
        lock_reason: None,
    })
}

/// Local database metadata and free-chapter navigation neighbors for a target chapter URL.
fn infer_image_ext_and_mime(bytes: &[u8], declared_mime: &str) -> (&'static str, &'static str) {
    if let Ok(info) = mangacore::inspect_image_bytes(bytes) {
        return match info.format.mime_type() {
            "image/png" => ("png", "image/png"),
            "image/webp" => ("webp", "image/webp"),
            "image/gif" => ("gif", "image/gif"),
            "image/avif" => ("avif", "image/avif"),
            "image/bmp" => ("bmp", "image/bmp"),
            _ => ("jpg", "image/jpeg"),
        };
    }
    if let Some(kind) = infer::get(bytes) {
        return match kind.mime_type() {
            "image/png" => ("png", "image/png"),
            "image/webp" => ("webp", "image/webp"),
            "image/gif" => ("gif", "image/gif"),
            "image/avif" => ("avif", "image/avif"),
            "image/bmp" => ("bmp", "image/bmp"),
            "image/jpeg" => ("jpg", "image/jpeg"),
            _ => ("bin", "application/octet-stream"),
        };
    }
    let lower = declared_mime.to_ascii_lowercase();
    if lower.contains("png") {
        ("png", "image/png")
    } else if lower.contains("webp") {
        ("webp", "image/webp")
    } else if lower.contains("gif") {
        ("gif", "image/gif")
    } else if lower.contains("avif") {
        ("avif", "image/avif")
    } else {
        ("jpg", "image/jpeg")
    }
}

fn sanitize_slug(raw: &str) -> String {
    let mut out = String::with_capacity(raw.len().min(40));
    let mut prev_sep = false;
    for ch in raw.chars() {
        if ch.is_ascii_alphanumeric() {
            out.push(ch.to_ascii_lowercase());
            prev_sep = false;
        } else if !prev_sep && !out.is_empty() {
            out.push('_');
            prev_sep = true;
        }
        if out.len() >= 40 {
            break;
        }
    }
    let trimmed = out.trim_matches('_');
    if trimmed.is_empty() {
        "rtmaga".to_owned()
    } else {
        trimmed.to_owned()
    }
}

/// Saves a reader page image (reusing the cached disk copy without re-fetching when available)
/// directly to Android `MediaStore` Gallery or Windows Pictures/Downloads.
///
/// # Errors
///
/// Returns [`AppError`] if the image token is invalid, fetching fails, or saving to storage fails.
pub(crate) async fn download_reader_image(
    app: &AppHandle,
    state: &AppState,
    token: &str,
    manga_title: Option<&str>,
    page_index: Option<u32>,
) -> Result<SavedImageOutcome, AppError> {
    let (bytes, declared_mime, _verified) = resolve_image_bytes(state, token).await?;
    let (ext, mime) = infer_image_ext_and_mime(&bytes, &declared_mime);
    let slug = sanitize_slug(manga_title.unwrap_or("rtmaga"));
    let page_num = page_index.map_or(1, |idx| idx.saturating_add(1));
    let ts = crate::repo::now_unix_secs();
    let file_name = format!("{slug}_p{page_num:03}_{ts}.{ext}");
    let byte_len = u64::try_from(bytes.len()).unwrap_or(0);

    let cache_dir = app
        .path()
        .app_cache_dir()
        .unwrap_or_else(|_| state.data_dir.join("tmp"));
    let nonce: u64 = rand::random();
    let tmp_path = cache_dir.join(format!("rtmaga_img_{nonce:016x}.{ext}"));
    let tmp_for_write = tmp_path.clone();
    tokio::task::spawn_blocking(move || -> Result<(), AppError> {
        if let Some(parent) = tmp_for_write.parent() {
            std::fs::create_dir_all(parent).map_err(|e| AppError::Internal {
                message: format!("failed to prepare image cache dir: {e}"),
            })?;
        }
        std::fs::write(&tmp_for_write, &bytes).map_err(|e| AppError::Internal {
            message: format!("failed to stage image for gallery: {e}"),
        })
    })
    .await
    .map_err(|e| AppError::Internal {
        message: format!("image stage worker failed: {e}"),
    })??;

    let app_handle = app.clone();
    let tmp_for_save = tmp_path.clone();
    let file_name_for_save = file_name.clone();
    let res = tokio::task::spawn_blocking(move || {
        crate::android_env::save_image_to_gallery(
            &app_handle,
            &tmp_for_save,
            &file_name_for_save,
            mime,
        )
    })
    .await
    .map_err(|e| AppError::Internal {
        message: format!("gallery save worker failed: {e}"),
    })?;
    let _ = tokio::fs::remove_file(&tmp_path).await;
    let reply = res?;
    Ok(SavedImageOutcome {
        saved_path: reply.saved_path,
        file_name,
        bytes: byte_len,
    })
}

/// Persists a reader page image as the cover for `manga_id`, caching it persistently in the
/// `covers/` bucket so it survives transient chapter page purges, and returns a fresh signed
/// `cover_token` for immediate reactive UI updates.
///
/// # Errors
///
/// Returns [`AppError`] if the manga does not exist, the image token is invalid, or DB update fails.
pub(crate) async fn set_manga_cover_from_page(
    state: &AppState,
    manga_id: i64,
    token: &str,
) -> Result<SetCoverOutcome, AppError> {
    let row = state
        .db
        .get_manga_by_id(manga_id)
        .await?
        .ok_or_else(|| AppError::NotFound {
            message: format!("manga {manga_id} not found"),
        })?;

    let (bytes, declared_mime, verified) = resolve_image_bytes(state, token).await?;
    let (_ext, mime) = infer_image_ext_and_mime(&bytes, &declared_mime);
    let raw_bytes = Bytes::from(bytes);

    let cover_url = if crate::services::comics::is_local_comic_url(&verified.url) {
        let ts = crate::repo::now_unix_secs();
        format!("http://local.comic/cover/custom/{manga_id}/{ts}")
    } else {
        verified.url.clone()
    };

    let cover_key = ImageCache::key_for_url(&cover_url);
    let _ = state
        .images
        .put_cover(
            &cover_key,
            &raw_bytes,
            mime,
            CacheEntryMeta {
                site: Some(&row.site),
                manga_id: Some(manga_id),
                is_cover: true,
                chapter_url: None,
            },
        )
        .await;

    state.db.set_manga_cover_url(manga_id, &cover_url).await?;

    let cover_token = encode_cover_token(
        &cover_url,
        &row.url,
        Some(manga_id),
        Some(&row.site),
        &state.proxy_key,
    );

    Ok(SetCoverOutcome {
        manga_id,
        cover_token,
    })
}

#[cfg(test)]
mod tests {
    use mangacore::{
        ChapterAccessState, ScrapeError, SourceDiagnosticReport, SourceErrorCode, UrlKind,
    };
    use url::Url;

    use super::{
        StoredChapterContext, build_locked_chapter_view, find_neighbor_free_urls,
        is_paywall_or_locked_failure, wait_until_seq_superseded,
    };
    use crate::repo::manga::ChapterRow;

    fn mk_row(url: &str, name: &str, idx: i64, access_state: &str) -> ChapterRow {
        ChapterRow {
            url: url.to_owned(),
            name: name.to_owned(),
            number: None,
            idx,
            read: 0,
            volume: None,
            published_at: None,
            language: None,
            source_id: None,
            access_state: access_state.to_owned(),
            scanlation_group: None,
            wait_free_at: None,
        }
    }

    #[test]
    fn finds_nearest_previous_and_next_free_chapters() {
        let rows = vec![
            mk_row("https://example.com/ch-1", "Ch 1", 0, "free"),
            mk_row("https://example.com/ch-2", "Ch 2", 1, "wait_free"),
            mk_row("https://example.com/ch-3", "Ch 3", 2, "locked"),
            mk_row("https://example.com/ch-4", "Ch 4", 3, "locked"),
            mk_row("https://example.com/ch-5", "Ch 5", 4, "free"),
        ];

        let (prev_free, next_free) = find_neighbor_free_urls(&rows, 2);
        assert_eq!(
            prev_free.as_deref(),
            Some("https://example.com/ch-1"),
            "must skip wait_free and resolve nearest previous free chapter"
        );
        assert_eq!(
            next_free.as_deref(),
            Some("https://example.com/ch-5"),
            "must skip locked and resolve nearest next free chapter"
        );

        let (first_prev, first_next) = find_neighbor_free_urls(&rows, 0);
        assert_eq!(
            first_prev, None,
            "first chapter has no previous free chapter"
        );
        assert_eq!(
            first_next.as_deref(),
            Some("https://example.com/ch-5"),
            "first chapter next_free skips intermediate restricted chapters"
        );
    }

    #[test]
    fn classifies_paywall_and_wait_free_failures_as_locked_state() {
        let url = Url::parse("https://example.com/ch-9").expect("valid test url");
        let missing_err = ScrapeError::MissingImages { url: url.clone() };

        let paywall_report = SourceDiagnosticReport::start(
            url.as_str(),
            UrlKind::PaywallPage,
            Some("example.com".to_owned()),
        );
        assert!(
            is_paywall_or_locked_failure(&missing_err, &paywall_report, ChapterAccessState::Free),
            "PaywallPage diagnostic must produce structured locked state"
        );

        let mut code_report = SourceDiagnosticReport::start(
            url.as_str(),
            UrlKind::ChapterPage,
            Some("example.com".to_owned()),
        );
        code_report.error_code = Some(SourceErrorCode::PaywallOrSubscriptionRequired);
        assert!(
            is_paywall_or_locked_failure(&missing_err, &code_report, ChapterAccessState::Free),
            "PaywallOrSubscriptionRequired error code must produce structured locked state"
        );

        let generic_report = SourceDiagnosticReport::start(
            url.as_str(),
            UrlKind::ChapterPage,
            Some("example.com".to_owned()),
        );
        assert!(
            !is_paywall_or_locked_failure(&missing_err, &generic_report, ChapterAccessState::Free),
            "generic missing-images failure on a free chapter must stay an error"
        );
        assert!(
            is_paywall_or_locked_failure(
                &missing_err,
                &generic_report,
                ChapterAccessState::WaitFree
            ),
            "missing images on a stored wait_free chapter must resolve to structured wait_free lock state"
        );
    }

    #[test]
    fn locked_chapter_view_preserves_navigation_and_metadata() {
        let ctx = StoredChapterContext {
            manga_id: Some(42),
            site_for_cache: Some("example.com".to_owned()),
            display_name: Some("Chapter 10".to_owned()),
            prev: Some("https://example.com/ch-9".to_owned()),
            next: Some("https://example.com/ch-11".to_owned()),
            prev_free: Some("https://example.com/ch-8".to_owned()),
            next_free: Some("https://example.com/ch-12".to_owned()),
            access_state: ChapterAccessState::WaitFree,
            wait_free_at: Some("23h".to_owned()),
            scanlation_group: Some("Official".to_owned()),
        };

        let view = build_locked_chapter_view(
            "https://example.com/ch-10",
            None,
            None,
            None,
            &ctx,
            ChapterAccessState::WaitFree,
            Some("Requires daily wait-free ticket".to_owned()),
        );
        assert!(
            view.images.is_empty(),
            "locked chapter view must contain zero broken image tokens"
        );
        assert_eq!(
            view.access_state,
            ChapterAccessState::WaitFree,
            "access_state must match WaitFree"
        );
        assert_eq!(
            view.prev_free.as_deref(),
            Some("https://example.com/ch-8"),
            "prev_free must be preserved"
        );
        assert_eq!(
            view.next_free.as_deref(),
            Some("https://example.com/ch-12"),
            "next_free must be preserved"
        );
        assert_eq!(
            view.wait_free_at.as_deref(),
            Some("23h"),
            "wait_free_at must be preserved"
        );
        assert_eq!(
            view.lock_reason.as_deref(),
            Some("Requires daily wait-free ticket"),
            "lock_reason must be preserved"
        );
    }

    #[test]
    fn encodes_page_headers_into_signed_chapter_tokens() {
        use mangacore::{Chapter, PageImage};

        use super::encode_chapter_page_tokens;
        use crate::image_proxy::verify_image_token;

        let key = [17_u8; 32];
        let ep_url = Url::parse("https://viewer.example.invalid/viewer/stories/900001")
            .expect("valid synthetic story url");
        let mut page = PageImage::simple(
            Url::parse("https://cdn.example.invalid/demo/p01.jpg").expect("valid synthetic image"),
            Vec::new(),
            ep_url.clone(),
        );
        page.headers
            .insert("X-Requested-With".to_owned(), "viewer-demo".to_owned());

        let chapter = Chapter {
            url: ep_url,
            name: "Episode 1".to_owned(),
            images: vec![page.clone()],
            prev: None,
            next: None,
            manga_url: None,
            is_partial: false,
            has_signed_urls: false,
        };
        let ctx = StoredChapterContext {
            manga_id: Some(77),
            site_for_cache: Some("viewer.example.invalid".to_owned()),
            ..StoredChapterContext::default()
        };

        let tokens = encode_chapter_page_tokens(&chapter, &ctx, &key);
        assert_eq!(tokens.len(), 1, "must produce one signed token per page");
        let verified = verify_image_token(&tokens[0], &key).expect("chapter page token verifies");
        assert_eq!(
            verified.headers, page.headers,
            "reader token registration must forward per-page headers"
        );
        assert_eq!(
            verified.referer,
            page.referer.as_str(),
            "reader token registration must forward page.referer"
        );
    }

    #[tokio::test]
    async fn superseded_chapter_generation_cancels_stale_prefetch_waiters_immediately() {
        let (tx, mut rx) = tokio::sync::watch::channel(1_u64);
        let waiter = tokio::spawn(async move {
            wait_until_seq_superseded(&mut rx, 1).await;
        });

        let _ = tx.send(2);
        tokio::time::timeout(std::time::Duration::from_millis(500), waiter)
            .await
            .expect("stale chapter prefetch watcher must cancel promptly when newer chapter opens")
            .expect("watcher task must not panic");
    }
}
