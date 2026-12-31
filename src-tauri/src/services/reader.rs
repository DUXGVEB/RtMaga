use bytes::Bytes;
use mangacore::ChapterAccessState;
use serde::Serialize;
use tauri::{AppHandle, Manager};

use crate::cache::ImageCache;
use crate::cache::image::CacheEntryMeta;
use crate::error::AppError;
use crate::image_proxy::{encode_cover_token, encode_page_token, resolve_image_bytes};
use crate::state::AppState;

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct SavedImageOutcome {
    pub saved_path: String,
    pub file_name: String,
    pub bytes: u64,
}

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

pub(crate) async fn get_offline_chapter(
    app: &AppHandle,
    state: &std::sync::Arc<AppState>,
    manga_id: i64,
    chapter_url: &str,
    load_policy: crate::services::url_manga::ChapterLoadPolicy,
    request_seq: Option<u64>,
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

    crate::services::url_manga::load_chapter_for_reader(
        app,
        state,
        manga_id,
        chapter_url,
        load_policy,
        request_seq,
    )
    .await
}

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
    let (ext, mime) = infer_image_ext_and_mime(&bytes, &declared_mime);
    let raw_bytes = Bytes::from(bytes);

    let cover_url = if crate::services::comics::is_local_comic_url(&verified.url) {
        let ts = crate::repo::now_unix_secs();
        format!("http://local.comic/cover/custom/{manga_id}/{ts}")
    } else if row.local_dir.is_some()
        || crate::services::url_manga::is_offline_manga_url(&verified.url)
    {
        crate::services::url_manga::save_custom_cover(state, &row, &raw_bytes, ext).await?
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

    state.db.set_manga_user_cover(manga_id, &cover_url).await?;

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
