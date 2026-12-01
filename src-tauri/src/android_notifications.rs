// Copyright (c) 2025-2026 RtMaga (DUXGVEB). Source-available, not Open Source.
// See LICENSE and COPYRIGHT.md in the repository root for permitted uses and restrictions.

//! Android reading progress notification payload builder, privacy-mode classifier,
//! and native `ReadingProgressPlugin` bridge.

use std::path::PathBuf;

use serde::{Deserialize, Serialize};
use tauri::AppHandle;

use crate::cache::ImageCache;
use crate::error::AppError;
use crate::settings::{
    DEFAULT_READING_NOTIF_TIMEOUT_MINS, READING_NOTIF_TIMEOUT_PRESETS,
    ReadingNotificationPrivacyMode, ReadingNotificationSettings,
};
use crate::state::AppState;

/// Allowed auto-dismiss inactivity timeout presets in minutes (`0` = Off).
pub(crate) const ALLOWED_TIMEOUT_MINUTES: [u16; 5] = READING_NOTIF_TIMEOUT_PRESETS;

/// Default auto-dismiss inactivity timeout in minutes (`30m`).
pub(crate) const DEFAULT_TIMEOUT_MINUTES: u16 = DEFAULT_READING_NOTIF_TIMEOUT_MINS;

/// Chapter reading progress threshold (`> 0.95`, strictly above `95%`) at which the primary
/// notification quick action switches from `Continue Reading` to `Next Chapter`.
pub(crate) const NEXT_CHAPTER_THRESHOLD_RATIO: f64 = 0.95;

/// Exact case-insensitive age ratings that automatically trigger Privacy Mode in `auto` mode.
const SENSITIVE_AGE_RATINGS_EXACT: &[&str] = &[
    "18",
    "18+",
    "+18",
    "r18",
    "r-18",
    "r+",
    "nc-17",
    "nc17",
    "x",
    "rx",
    "m",
    "ao",
    "adult",
    "adults",
    "adults only",
    "mature",
    "nsfw",
    "explicit",
    "erotica",
    "erotic",
    "pornographic",
    "hentai",
    "ecchi",
    "suggestive",
];

/// Case-insensitive tags/genres (whole-tag or whole-word token matches) that trigger Privacy Mode.
const SENSITIVE_TAG_TOKENS: &[&str] = &[
    "18+",
    "+18",
    "r18",
    "r-18",
    "nc-17",
    "nc17",
    "adult",
    "adults only",
    "mature",
    "ecchi",
    "nsfw",
    "hentai",
    "gore",
    "guro",
    "smut",
    "smuts",
    "erotica",
    "erotic",
    "pornographic",
    "explicit",
    "suggestive",
    "sexual violence",
    "sexual content",
    "borderline h",
    "nudity",
];

/// Localized UI strings passed from the active frontend locale so Android notifications honor
/// the user's selected in-app language.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub(crate) struct ReadingNotificationLabels {
    /// Android notification channel name.
    pub channel_name: String,
    /// Android notification channel description.
    pub channel_description: String,
    /// Short chapter prefix (e.g. `"Ch."`).
    pub chapter_prefix: String,
    /// Short page label (e.g. `"Page"`).
    pub page_label: String,
    /// Primary action label when resuming the current chapter.
    pub continue_action: String,
    /// Primary action label when advancing to the next chapter (`> 95%` read).
    pub next_chapter_action: String,
    /// Secondary action label for launching `RtMaga` in an adaptive floating/split pop-up.
    pub open_popup_action: String,
    /// Neutral title displayed when Privacy Mode is active (and on locked screens).
    pub privacy_placeholder_title: String,
    /// Neutral subtitle shown on locked screens or when no chapter number is available in Privacy Mode.
    pub privacy_placeholder_subtitle: String,
}

impl Default for ReadingNotificationLabels {
    fn default() -> Self {
        Self {
            channel_name: "Reading Progress".to_owned(),
            channel_description: "Silent reading progress with quick resume actions".to_owned(),
            chapter_prefix: "Ch.".to_owned(),
            page_label: "Page".to_owned(),
            continue_action: "Continue Reading".to_owned(),
            next_chapter_action: "Next Chapter".to_owned(),
            open_popup_action: "Open Pop-up".to_owned(),
            privacy_placeholder_title: "Reading in progress".to_owned(),
            privacy_placeholder_subtitle: "Tap to resume".to_owned(),
        }
    }
}

/// Snapshot emitted by the Svelte reader to update or post-exit finalize the Android notification.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct ReadingProgressInput {
    /// Local SQLite manga identifier.
    pub manga_id: i64,
    /// Manga display title.
    pub manga_title: String,
    /// Optional signed `img://` cover token used to locate a cached local cover thumbnail.
    #[serde(default)]
    pub cover_token: Option<String>,
    /// Optional age rating metadata reported by the source (e.g. `"18+"`, `"Mature"`).
    #[serde(default)]
    pub age_rating: Option<String>,
    /// Series tags used for automatic Privacy Mode detection.
    #[serde(default)]
    pub tags: Vec<String>,
    /// Series genres used for automatic Privacy Mode detection.
    #[serde(default)]
    pub genres: Vec<String>,
    /// Active chapter URL.
    pub chapter_url: String,
    /// Active chapter display name.
    pub chapter_name: String,
    /// Optional numeric chapter number (e.g. `42.0` or `42.5`).
    #[serde(default)]
    pub chapter_number: Option<f64>,
    /// Optional 1-based index of the active chapter in the manga's chapter list.
    #[serde(default)]
    pub chapter_index: Option<u32>,
    /// Optional total chapter count for the manga.
    #[serde(default)]
    pub total_chapters: Option<u32>,
    /// Zero-based current page index.
    #[serde(default)]
    pub page_index: u32,
    /// Total pages in the active chapter.
    #[serde(default)]
    pub total_pages: u32,
    /// Reading progress within the active chapter (`0.0..=1.0`).
    #[serde(default)]
    pub progress_ratio: f64,
    /// Next chapter URL if available.
    #[serde(default)]
    pub next_chapter_url: Option<String>,
    /// `true` while the reader is open in the foreground; `false` after exiting or backgrounding.
    #[serde(default)]
    pub is_active_reading: bool,
    /// Localized labels matching the user's chosen app language.
    #[serde(default)]
    pub labels: ReadingNotificationLabels,
}

/// Effective privacy masking state evaluated for a notification payload.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub(crate) enum NotificationPrivacy {
    /// Display full manga title and cached cover thumbnail.
    Public,
    /// Mask title/chapter text with neutral placeholders and omit cover thumbnail.
    Masked,
}

impl NotificationPrivacy {
    /// Returns `true` when privacy masking is active.
    pub(crate) const fn is_masked(self) -> bool {
        matches!(self, Self::Masked)
    }
}

/// Primary quick-action target embedded in the reading progress notification.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
#[non_exhaustive]
pub(crate) enum PrimaryActionKind {
    /// Resume the exact current manga, chapter, scroll ratio, and page.
    #[default]
    Continue,
    /// Jump straight to the next chapter (`> 95%` complete and next chapter exists).
    NextChapter,
}

/// Fully formatted, privacy-evaluated notification payload passed to Android `ReadingProgressPlugin`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct ReadingNotificationPayload {
    /// Notification channel display name.
    pub channel_name: String,
    /// Notification channel description.
    pub channel_description: String,
    /// Manga identifier for deep-link navigation.
    pub manga_id: i64,
    /// Safe display title (neutral placeholder when `privacy_active` is `true`).
    pub title: String,
    /// Primary body progress line (e.g. `"Ch. 42/120 · Page 14/28"`).
    pub progress_line: String,
    /// Compact capsule/pill text for OEM live islands and Android Live Updates (e.g. `"Ch. 42 · 68%"`).
    pub compact_pill_text: String,
    /// Normalized integer percentage (`0..=100`).
    pub progress_percent: u8,
    /// Local filesystem path to cached cover thumbnail (`None` when `privacy_active` is `true`).
    pub cover_path: Option<String>,
    /// Whether Privacy Mode is currently masking sensitive metadata/cover.
    pub privacy_active: bool,
    /// Neutral title for lock-screen `VISIBILITY_PRIVATE` public version.
    pub public_title: String,
    /// Neutral subtitle for lock-screen `VISIBILITY_PRIVATE` public version.
    pub public_subtitle: String,
    /// Primary action kind (`continue` or `next_chapter`).
    pub primary_action_kind: PrimaryActionKind,
    /// Localized label for Action 1 (`Continue Reading` or `Next Chapter`).
    pub primary_action_label: String,
    /// Target chapter URL opened by tapping the notification or Action 1.
    pub target_chapter_url: String,
    /// Target zero-based page index (`0` when jumping to `Next Chapter`).
    pub target_page_index: u32,
    /// Target scroll ratio (`0.0` when jumping to `Next Chapter`).
    pub target_scroll_ratio: f64,
    /// Localized label for Action 2 (`Open Pop-up`).
    pub open_popup_label: String,
    /// Auto-dismiss inactivity timeout in milliseconds (`0` = disabled).
    pub timeout_ms: u64,
    /// `true` while actively reading in foreground; `false` post-exit.
    pub is_active_reading: bool,
}

/// Result reported by the native Android plugin after attempting to show/update the notification.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub(crate) struct ReadingNotificationShowResult {
    /// Whether the notification was posted to the OS.
    pub shown: bool,
    /// Whether the OS-adaptive `Open Pop-up` action was attached (omitted when OS blocks multi-window).
    pub popup_action_included: bool,
    /// Selected OEM/OS pop-up launch strategy identifier (e.g. `"hyperos_freeform"`, `"aosp_split_screen"`, `"unsupported"`).
    pub strategy: String,
}

/// Deep-link action payload delivered when the user taps a reading progress notification or action button.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct ReadingNotificationDeepLink {
    /// Unique event token preventing duplicate navigation across push event and cold-start poll.
    pub nonce: String,
    /// Target manga identifier.
    pub manga_id: i64,
    /// Target chapter URL to open in Reader.
    pub chapter_url: String,
    /// Target zero-based page index.
    pub page_index: u32,
    /// Target normalized scroll ratio (`0.0..=1.0`).
    pub scroll_ratio: f64,
    /// Whether this action resumes the current chapter or opens the next chapter.
    pub action_kind: PrimaryActionKind,
    /// `true` when triggered via the `Open Pop-up` quick action.
    pub opened_in_popup: bool,
}

/// Validates an auto-dismiss timeout against the allowed presets (`0 | 15 | 30 | 60 | 120` minutes),
/// falling back to [`DEFAULT_TIMEOUT_MINUTES`] (`30`) for any unrecognized value.
pub(crate) fn validate_timeout_minutes(minutes: u16) -> u16 {
    if ALLOWED_TIMEOUT_MINUTES.contains(&minutes) {
        minutes
    } else {
        DEFAULT_TIMEOUT_MINUTES
    }
}

/// Converts a validated auto-dismiss timeout preset (minutes) into milliseconds (`0` = disabled).
pub(crate) fn timeout_millis(minutes: u16) -> u64 {
    u64::from(validate_timeout_minutes(minutes)) * 60_000
}

/// Returns `true` when the chapter reading progress is strictly above `95%` AND a non-empty next
/// chapter URL is available.
pub(crate) fn should_switch_to_next_chapter(
    progress_ratio: f64,
    next_chapter_url: Option<&str>,
) -> bool {
    if !progress_ratio.is_finite() || progress_ratio <= NEXT_CHAPTER_THRESHOLD_RATIO {
        return false;
    }
    next_chapter_url.is_some_and(|u| !u.trim().is_empty())
}

/// Converts a normalized progress ratio (`0.0..=1.0`) into an integer percentage (`0..=100`)
/// without lossy primitive casts.
pub(crate) fn ratio_to_percent(ratio: f64) -> u8 {
    if !ratio.is_finite() || ratio <= 0.0 {
        return 0;
    }
    if ratio >= 1.0 {
        return 100;
    }
    let scaled = ratio * 100.0;
    for pct in 0_u8..=100_u8 {
        if f64::from(pct) + 0.5 > scaled {
            return pct;
        }
    }
    100
}

/// Normalizes a whitespace-separated lowercase token string for sensitive metadata matching.
fn normalize_token(raw: &str) -> String {
    raw.trim()
        .to_ascii_lowercase()
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
}

/// Checks whether a normalized tag/genre matches a sensitive keyword by whole string or
/// delimiter-bounded segment (avoiding false positives on benign tags like `"Mystery"`).
fn matches_sensitive_tag(raw: &str) -> bool {
    let norm = normalize_token(raw);
    if norm.is_empty() {
        return false;
    }
    if SENSITIVE_TAG_TOKENS.contains(&norm.as_str()) {
        return true;
    }
    // Check individual delimiter-separated words/phrases (e.g. "Doujinshi (18+)" or "Action / Gore").
    let segments: Vec<&str> = norm
        .split(['/', '|', ',', ';', '(', ')', '[', ']', ':'])
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .collect();
    for seg in segments {
        if SENSITIVE_TAG_TOKENS.contains(&seg) {
            return true;
        }
        for word in seg.split_whitespace() {
            if SENSITIVE_TAG_TOKENS.contains(&word) {
                return true;
            }
        }
    }
    false
}

/// Returns `true` when the manga carries an age-restricted rating or sensitive tags/genres
/// (`18+`, `adult`, `mature`, `ecchi`, `nsfw`, `hentai`, `gore`, `smut`/`smuts`, `erotica`, etc.).
pub(crate) fn is_sensitive_manga(
    age_rating: Option<&str>,
    tags: &[String],
    genres: &[String],
) -> bool {
    if let Some(rating) = age_rating {
        let norm = normalize_token(rating);
        if !norm.is_empty()
            && (SENSITIVE_AGE_RATINGS_EXACT.contains(&norm.as_str())
                || matches_sensitive_tag(&norm))
        {
            return true;
        }
    }
    tags.iter().any(|tag| matches_sensitive_tag(tag))
        || genres.iter().any(|genre| matches_sensitive_tag(genre))
}

/// Evaluates whether Privacy Mode must be enforced for the given setting and manga metadata.
pub(crate) fn is_privacy_active(
    mode: ReadingNotificationPrivacyMode,
    age_rating: Option<&str>,
    tags: &[String],
    genres: &[String],
) -> bool {
    match mode {
        ReadingNotificationPrivacyMode::Always => true,
        ReadingNotificationPrivacyMode::Off => false,
        ReadingNotificationPrivacyMode::Auto => is_sensitive_manga(age_rating, tags, genres),
    }
}

/// Formats a numeric chapter value cleanly (`42.0` -> `"42"`, `42.5` -> `"42.5"`).
pub(crate) fn format_chapter_number(num: f64) -> Option<String> {
    if !num.is_finite() || num < 0.0 {
        return None;
    }
    let rounded = (num * 100.0).round() / 100.0;
    let formatted = format!("{rounded:.2}");
    let trimmed = formatted.trim_end_matches('0').trim_end_matches('.');
    if trimmed.is_empty() {
        Some("0".to_owned())
    } else {
        Some(trimmed.to_owned())
    }
}

/// Resolves the numeric/short chapter identifier (e.g. `"42"` or `"42.5"`), falling back to the
/// 1-based chapter index when an explicit chapter number is unavailable.
fn resolve_chapter_token(input: &ReadingProgressInput) -> Option<String> {
    input
        .chapter_number
        .and_then(format_chapter_number)
        .or_else(|| {
            input
                .chapter_index
                .filter(|&i| i > 0)
                .map(|i| i.to_string())
        })
}

/// Formats the localized full notification progress line (e.g. `"Ch. 42/120 · Page 14/28"`).
pub(crate) fn format_progress_line(
    input: &ReadingProgressInput,
    privacy: NotificationPrivacy,
) -> String {
    let chapter_prefix = input.labels.chapter_prefix.trim();
    let chapter_prefix = if chapter_prefix.is_empty() {
        "Ch."
    } else {
        chapter_prefix
    };
    let page_label = input.labels.page_label.trim();
    let page_label = if page_label.is_empty() {
        "Page"
    } else {
        page_label
    };

    let chapter_segment = if let Some(ch_tok) = resolve_chapter_token(input) {
        if let Some(total) = input.total_chapters.filter(|&t| t > 0) {
            format!("{chapter_prefix} {ch_tok}/{total}")
        } else {
            format!("{chapter_prefix} {ch_tok}")
        }
    } else if !privacy.is_masked() {
        let trimmed_name = input.chapter_name.trim();
        if trimmed_name.is_empty() {
            String::new()
        } else {
            trimmed_name.to_owned()
        }
    } else {
        String::new()
    };

    let page_segment = if input.total_pages > 0 {
        let current_page = input
            .page_index
            .saturating_add(1)
            .clamp(1, input.total_pages);
        format!("{page_label} {current_page}/{}", input.total_pages)
    } else {
        String::new()
    };

    match (chapter_segment.is_empty(), page_segment.is_empty()) {
        (false, false) => format!("{chapter_segment} · {page_segment}"),
        (false, true) => chapter_segment,
        (true, false) => page_segment,
        (true, true) => input.labels.privacy_placeholder_subtitle.clone(),
    }
}

/// Formats the compact live pill / OEM island text (e.g. `"Ch. 42 · 68%"`, or `"RtMaga · 68%"`
/// when Privacy Mode is active).
pub(crate) fn format_compact_pill(
    input: &ReadingProgressInput,
    progress_percent: u8,
    privacy: NotificationPrivacy,
) -> String {
    if privacy.is_masked() {
        return format!("RtMaga · {progress_percent}%");
    }
    let chapter_prefix = input.labels.chapter_prefix.trim();
    let chapter_prefix = if chapter_prefix.is_empty() {
        "Ch."
    } else {
        chapter_prefix
    };
    if let Some(ch_tok) = resolve_chapter_token(input) {
        format!("{chapter_prefix} {ch_tok} · {progress_percent}%")
    } else {
        format!("RtMaga · {progress_percent}%")
    }
}

/// Builds the privacy-evaluated, localized [`ReadingNotificationPayload`] from reader state and
/// user notification preferences.
pub(crate) fn build_notification_payload(
    input: &ReadingProgressInput,
    prefs: &ReadingNotificationSettings,
    resolved_cover_path: Option<String>,
) -> ReadingNotificationPayload {
    let privacy_active = is_privacy_active(
        prefs.privacy_mode,
        input.age_rating.as_deref(),
        &input.tags,
        &input.genres,
    );
    let privacy = if privacy_active {
        NotificationPrivacy::Masked
    } else {
        NotificationPrivacy::Public
    };

    let clamped_ratio = if input.progress_ratio.is_finite() {
        input.progress_ratio.clamp(0.0, 1.0)
    } else {
        0.0
    };
    let next_ready =
        should_switch_to_next_chapter(clamped_ratio, input.next_chapter_url.as_deref());
    let mut progress_percent = ratio_to_percent(clamped_ratio);
    if next_ready && progress_percent <= 95 {
        progress_percent = 96;
    }

    let (
        primary_action_kind,
        primary_action_label,
        target_chapter_url,
        target_page_index,
        target_scroll_ratio,
    ) = if next_ready {
        let next_url = input
            .next_chapter_url
            .as_deref()
            .map_or("", str::trim)
            .to_owned();
        (
            PrimaryActionKind::NextChapter,
            input.labels.next_chapter_action.clone(),
            next_url,
            0,
            0.0,
        )
    } else {
        (
            PrimaryActionKind::Continue,
            input.labels.continue_action.clone(),
            input.chapter_url.trim().to_owned(),
            input.page_index,
            clamped_ratio,
        )
    };

    let safe_title = if privacy_active {
        input.labels.privacy_placeholder_title.clone()
    } else {
        let trimmed = input.manga_title.trim();
        if trimmed.is_empty() {
            input.labels.privacy_placeholder_title.clone()
        } else {
            trimmed.to_owned()
        }
    };

    // Never expose an unblurred cover path when Privacy Mode is active.
    let safe_cover_path = if privacy_active {
        None
    } else {
        resolved_cover_path.filter(|p| !p.trim().is_empty())
    };

    let progress_line = format_progress_line(input, privacy);
    let compact_pill_text = format_compact_pill(input, progress_percent, privacy);

    ReadingNotificationPayload {
        channel_name: input.labels.channel_name.clone(),
        channel_description: input.labels.channel_description.clone(),
        manga_id: input.manga_id,
        title: safe_title,
        progress_line,
        compact_pill_text,
        progress_percent,
        cover_path: safe_cover_path,
        privacy_active,
        public_title: input.labels.privacy_placeholder_title.clone(),
        public_subtitle: input.labels.privacy_placeholder_subtitle.clone(),
        primary_action_kind,
        primary_action_label,
        target_chapter_url,
        target_page_index,
        target_scroll_ratio,
        open_popup_label: input.labels.open_popup_action.clone(),
        timeout_ms: timeout_millis(prefs.auto_dismiss_minutes),
        is_active_reading: input.is_active_reading,
    }
}

/// Resolves a signed cover token to a local cached cover file path without network I/O.
fn resolve_cached_cover_path(state: &AppState, cover_token: Option<&str>) -> Option<String> {
    let token = cover_token.map(str::trim).filter(|s| !s.is_empty())?;
    let verified = crate::image_proxy::verify_image_token(token, &state.proxy_key)?;
    let key = ImageCache::key_for_url(&verified.url);
    let shard = key.get(..2)?;

    let primary: PathBuf = state.data_dir.join("covers").join(shard).join(&key);
    if primary.is_file() {
        return Some(primary.to_string_lossy().into_owned());
    }
    let legacy: PathBuf = state
        .data_dir
        .join("cache")
        .join("img")
        .join("covers")
        .join(shard)
        .join(&key);
    if legacy.is_file() {
        return Some(legacy.to_string_lossy().into_owned());
    }
    None
}

/// Handles the `update_reading_progress_notification` IPC command.
///
/// Respects the persisted `reading_notification` settings, resolves local cached covers only when
/// Privacy Mode is inactive, and dispatches the formatted payload to Android `ReadingProgressPlugin`.
///
/// # Errors
///
/// Returns [`AppError::Internal`] if the native Android plugin bridge call fails.
pub(crate) async fn handle_update_reading_progress_notification(
    app: &AppHandle,
    state: &AppState,
    input: ReadingProgressInput,
) -> Result<ReadingNotificationShowResult, AppError> {
    let prefs = state.current_settings().await.reading_notification;
    if !prefs.enabled {
        let _ = dismiss_reading_progress(app);
        return Ok(ReadingNotificationShowResult {
            shown: false,
            popup_action_included: false,
            strategy: "disabled".to_owned(),
        });
    }

    let privacy_active = is_privacy_active(
        prefs.privacy_mode,
        input.age_rating.as_deref(),
        &input.tags,
        &input.genres,
    );
    let cover_path = if privacy_active {
        None
    } else {
        resolve_cached_cover_path(state, input.cover_token.as_deref())
    };

    let payload = build_notification_payload(&input, &prefs, cover_path);
    show_reading_progress(app, &payload)
}

/// Handles the `dismiss_reading_progress_notification` IPC command.
///
/// # Errors
///
/// Returns [`AppError::Internal`] if the native Android plugin bridge call fails.
pub(crate) fn handle_dismiss_reading_progress_notification(
    app: &AppHandle,
) -> Result<(), AppError> {
    dismiss_reading_progress(app)
}

/// Handles the `take_pending_reading_notification_action` IPC command, draining any buffered
/// cold-start or background notification tap deep-link.
///
/// # Errors
///
/// Returns [`AppError::Internal`] if the native Android plugin bridge call fails.
pub(crate) fn handle_take_pending_reading_notification_action(
    app: &AppHandle,
) -> Result<Option<ReadingNotificationDeepLink>, AppError> {
    take_pending_deep_link(app)
}

#[cfg(target_os = "android")]
mod imp {
    use serde::Deserialize;
    use tauri::plugin::{Builder as PluginBuilder, PluginHandle, TauriPlugin};
    use tauri::{AppHandle, Manager, Runtime};

    use super::{
        ReadingNotificationDeepLink, ReadingNotificationPayload, ReadingNotificationShowResult,
    };
    use crate::error::AppError;

    struct ReadingProgressState<R: Runtime>(PluginHandle<R>);

    #[derive(Debug, Deserialize)]
    #[serde(rename_all = "camelCase")]
    struct PendingDeepLinkReply {
        action: Option<ReadingNotificationDeepLink>,
    }

    /// Registers the native `ReadingProgressPlugin` Kotlin class on Android.
    pub(crate) fn init_plugin<R: Runtime>() -> TauriPlugin<R> {
        PluginBuilder::new("reading_progress")
            .setup(|app, api| {
                let handle =
                    api.register_android_plugin("com.rtmaga.reader", "ReadingProgressPlugin")?;
                app.manage(ReadingProgressState(handle));
                Ok(())
            })
            .build()
    }

    pub(crate) fn show_reading_progress(
        app: &AppHandle,
        payload: &ReadingNotificationPayload,
    ) -> Result<ReadingNotificationShowResult, AppError> {
        let Some(state) = app.try_state::<ReadingProgressState<tauri::Wry>>() else {
            return Ok(ReadingNotificationShowResult::default());
        };
        state
            .0
            .run_mobile_plugin("showReadingProgress", payload)
            .map_err(|e| AppError::Internal {
                message: format!("failed to show Android reading progress notification: {e}"),
            })
    }

    pub(crate) fn dismiss_reading_progress(app: &AppHandle) -> Result<(), AppError> {
        let Some(state) = app.try_state::<ReadingProgressState<tauri::Wry>>() else {
            return Ok(());
        };
        let _: serde_json::Value = state
            .0
            .run_mobile_plugin("dismissReadingProgress", serde_json::json!({}))
            .map_err(|e| AppError::Internal {
                message: format!("failed to dismiss Android reading progress notification: {e}"),
            })?;
        Ok(())
    }

    pub(crate) fn take_pending_deep_link(
        app: &AppHandle,
    ) -> Result<Option<ReadingNotificationDeepLink>, AppError> {
        let Some(state) = app.try_state::<ReadingProgressState<tauri::Wry>>() else {
            return Ok(None);
        };
        let reply: PendingDeepLinkReply = state
            .0
            .run_mobile_plugin("takePendingDeepLink", serde_json::json!({}))
            .map_err(|e| AppError::Internal {
                message: format!("failed to read pending reading notification deep-link: {e}"),
            })?;
        Ok(reply.action)
    }
}

#[cfg(target_os = "android")]
pub(crate) use imp::{
    dismiss_reading_progress, init_plugin, show_reading_progress, take_pending_deep_link,
};

#[cfg(not(target_os = "android"))]
#[expect(
    clippy::unnecessary_wraps,
    reason = "matches fallible Android plugin bridge signature"
)]
pub(crate) fn show_reading_progress(
    _app: &AppHandle,
    _payload: &ReadingNotificationPayload,
) -> Result<ReadingNotificationShowResult, AppError> {
    Ok(ReadingNotificationShowResult {
        shown: false,
        popup_action_included: false,
        strategy: "desktop_noop".to_owned(),
    })
}

#[cfg(not(target_os = "android"))]
#[expect(
    clippy::unnecessary_wraps,
    reason = "matches fallible Android plugin bridge signature"
)]
pub(crate) fn dismiss_reading_progress(_app: &AppHandle) -> Result<(), AppError> {
    Ok(())
}

#[cfg(not(target_os = "android"))]
#[expect(
    clippy::unnecessary_wraps,
    reason = "matches fallible Android plugin bridge signature"
)]
pub(crate) fn take_pending_deep_link(
    _app: &AppHandle,
) -> Result<Option<ReadingNotificationDeepLink>, AppError> {
    Ok(None)
}

#[cfg(test)]
mod tests {
    use super::{
        ALLOWED_TIMEOUT_MINUTES, DEFAULT_TIMEOUT_MINUTES, NotificationPrivacy, PrimaryActionKind,
        ReadingNotificationLabels, ReadingProgressInput, build_notification_payload,
        format_compact_pill, format_progress_line, is_privacy_active, is_sensitive_manga,
        ratio_to_percent, should_switch_to_next_chapter, timeout_millis, validate_timeout_minutes,
    };
    use crate::settings::{ReadingNotificationPrivacyMode, ReadingNotificationSettings};

    fn sample_input() -> ReadingProgressInput {
        ReadingProgressInput {
            manga_id: 77,
            manga_title: "Frieren: Beyond Journey's End".to_owned(),
            cover_token: Some("tok_cover".to_owned()),
            age_rating: None,
            tags: vec!["Adventure".to_owned(), "Fantasy".to_owned()],
            genres: vec!["Drama".to_owned()],
            chapter_url: "https://example.invalid/manga/frieren/ch-42".to_owned(),
            chapter_name: "Chapter 42".to_owned(),
            chapter_number: Some(42.0),
            chapter_index: Some(42),
            total_chapters: Some(120),
            page_index: 13,
            total_pages: 28,
            progress_ratio: 0.68,
            next_chapter_url: Some("https://example.invalid/manga/frieren/ch-43".to_owned()),
            is_active_reading: false,
            labels: ReadingNotificationLabels::default(),
        }
    }

    #[test]
    fn formats_progress_line_with_chapters_pages_and_localization() {
        let input = sample_input();
        assert_eq!(
            format_progress_line(&input, NotificationPrivacy::Public),
            "Ch. 42/120 · Page 14/28",
            "standard chapter/total and 1-based page formatting must match spec"
        );

        let mut vi_input = sample_input();
        vi_input.labels.chapter_prefix = "Chương".to_owned();
        vi_input.labels.page_label = "Trang".to_owned();
        vi_input.chapter_number = Some(42.5);
        assert_eq!(
            format_progress_line(&vi_input, NotificationPrivacy::Public),
            "Chương 42.5/120 · Trang 14/28",
            "localized labels and decimal chapter numbers must format cleanly"
        );

        let mut no_totals = sample_input();
        no_totals.total_chapters = None;
        no_totals.total_pages = 0;
        assert_eq!(
            format_progress_line(&no_totals, NotificationPrivacy::Public),
            "Ch. 42",
            "missing chapter total and zero pages must omit empty segments"
        );

        let mut out_of_range = sample_input();
        out_of_range.page_index = 999;
        assert_eq!(
            format_progress_line(&out_of_range, NotificationPrivacy::Public),
            "Ch. 42/120 · Page 28/28",
            "page display must clamp cleanly to total_pages"
        );
    }

    #[test]
    fn formats_compact_pill_text_and_respects_privacy() {
        let input = sample_input();
        let pct = ratio_to_percent(input.progress_ratio);
        assert_eq!(pct, 68, "0.68 ratio must convert to 68%");
        assert_eq!(
            format_compact_pill(&input, pct, NotificationPrivacy::Public),
            "Ch. 42 · 68%",
            "compact live pill must format as 'Ch. 42 · 68%'"
        );
        assert_eq!(
            format_compact_pill(&input, pct, NotificationPrivacy::Masked),
            "RtMaga · 68%",
            "privacy-mode compact pill must omit chapter/title metadata"
        );
    }

    #[test]
    fn next_chapter_threshold_switches_strictly_above_95_percent() {
        let next = Some("https://example.invalid/ch-43");
        assert!(
            !should_switch_to_next_chapter(0.95, next),
            "exact 95% boundary must stay Continue Reading"
        );
        assert!(
            should_switch_to_next_chapter(0.951, next),
            "95.1% (> 95%) with next chapter must switch to Next Chapter"
        );
        assert!(
            should_switch_to_next_chapter(1.0, next),
            "100% with next chapter must switch to Next Chapter"
        );
        assert!(
            !should_switch_to_next_chapter(0.99, None),
            "missing next chapter URL must fall back to Continue Reading"
        );
        assert!(
            !should_switch_to_next_chapter(0.99, Some("   ")),
            "whitespace-only next chapter URL must fall back to Continue Reading"
        );
        assert!(
            !should_switch_to_next_chapter(f64::NAN, next),
            "NaN progress ratio must never switch to Next Chapter"
        );

        let prefs = ReadingNotificationSettings::default();
        let mut at_boundary = sample_input();
        at_boundary.progress_ratio = 0.95;
        let payload_95 = build_notification_payload(&at_boundary, &prefs, None);
        assert_eq!(
            payload_95.primary_action_kind,
            PrimaryActionKind::Continue,
            "95% payload must keep Continue action"
        );
        assert_eq!(
            payload_95.primary_action_label, "Continue Reading",
            "95% payload must keep Continue Reading label"
        );
        assert_eq!(
            payload_95.target_chapter_url, at_boundary.chapter_url,
            "95% payload must resume current chapter"
        );
        assert_eq!(
            payload_95.target_page_index, 13,
            "95% payload must preserve current page index"
        );

        let mut above_boundary = sample_input();
        above_boundary.progress_ratio = 0.96;
        let payload_96 = build_notification_payload(&above_boundary, &prefs, None);
        assert_eq!(
            payload_96.primary_action_kind,
            PrimaryActionKind::NextChapter,
            "96% payload with next chapter must switch to NextChapter"
        );
        assert_eq!(
            payload_96.primary_action_label, "Next Chapter",
            "96% payload must use Next Chapter label"
        );
        assert_eq!(
            payload_96.target_chapter_url, "https://example.invalid/manga/frieren/ch-43",
            "96% payload must target next chapter URL"
        );
        assert_eq!(
            payload_96.target_page_index, 0,
            "Next Chapter deep-link must start at page 0"
        );
        assert!(
            payload_96.target_scroll_ratio.abs() < f64::EPSILON,
            "Next Chapter deep-link must start at scroll ratio 0.0"
        );

        let mut no_next = above_boundary;
        no_next.next_chapter_url = None;
        let payload_fallback = build_notification_payload(&no_next, &prefs, None);
        assert_eq!(
            payload_fallback.primary_action_kind,
            PrimaryActionKind::Continue,
            "missing next chapter must fall back to Continue Reading even at 96%"
        );
    }

    #[test]
    fn timeout_validation_enforces_allowed_presets() {
        for preset in ALLOWED_TIMEOUT_MINUTES {
            assert_eq!(
                validate_timeout_minutes(preset),
                preset,
                "allowed preset {preset} must validate unchanged"
            );
        }
        assert_eq!(
            validate_timeout_minutes(5),
            DEFAULT_TIMEOUT_MINUTES,
            "unsupported 5m timeout must fall back to 30m default"
        );
        assert_eq!(
            validate_timeout_minutes(45),
            DEFAULT_TIMEOUT_MINUTES,
            "unsupported 45m timeout must fall back to 30m default"
        );
        assert_eq!(
            validate_timeout_minutes(999),
            DEFAULT_TIMEOUT_MINUTES,
            "out-of-range timeout must fall back to 30m default"
        );
        assert_eq!(
            timeout_millis(0),
            0,
            "Off (0m) preset must yield 0ms timeout"
        );
        assert_eq!(
            timeout_millis(30),
            1_800_000,
            "30m preset must convert to 1,800,000ms"
        );
        assert_eq!(
            timeout_millis(120),
            7_200_000,
            "2h preset must convert to 7,200,000ms"
        );
    }

    #[test]
    fn privacy_mode_detects_sensitive_metadata_without_false_positives() {
        let benign_tags = vec![
            "Action".to_owned(),
            "Mystery".to_owned(),
            "Slice of Life".to_owned(),
            "Seinen".to_owned(),
            "Shonen".to_owned(),
        ];
        assert!(
            !is_sensitive_manga(Some("Teen"), &benign_tags, &[]),
            "benign tags like Mystery and Seinen must never false-positive"
        );
        assert!(
            is_sensitive_manga(Some("18+"), &benign_tags, &[]),
            "18+ age rating must trigger sensitive detection"
        );
        assert!(
            is_sensitive_manga(Some("Mature"), &[], &[]),
            "Mature age rating must trigger sensitive detection"
        );
        for sensitive in [
            "18+", "Adult", "MATURE", "ecchi", "NSFW", "Hentai", "Gore", "Smuts", "R18", "Erotica",
        ] {
            let tags = vec![sensitive.to_owned()];
            assert!(
                is_sensitive_manga(None, &tags, &[]),
                "sensitive tag '{sensitive}' must trigger Privacy Mode"
            );
        }

        // Verify Privacy Mode policy matrix (Auto / Always / Off).
        let nsfw_tags = vec!["Ecchi".to_owned()];
        assert!(
            is_privacy_active(ReadingNotificationPrivacyMode::Auto, None, &nsfw_tags, &[]),
            "Auto mode must activate privacy for sensitive tags"
        );
        assert!(
            !is_privacy_active(
                ReadingNotificationPrivacyMode::Auto,
                None,
                &benign_tags,
                &[]
            ),
            "Auto mode must stay public for non-sensitive series"
        );
        assert!(
            is_privacy_active(
                ReadingNotificationPrivacyMode::Always,
                None,
                &benign_tags,
                &[]
            ),
            "Always mode must mask even benign series"
        );
        assert!(
            !is_privacy_active(
                ReadingNotificationPrivacyMode::Off,
                Some("18+"),
                &nsfw_tags,
                &[]
            ),
            "Off mode must respect explicit opt-out"
        );
    }

    #[test]
    fn privacy_mode_payload_omits_cover_and_replaces_title() {
        let mut input = sample_input();
        input.age_rating = Some("18+".to_owned());
        input.labels.privacy_placeholder_title = "Đang đọc truyện".to_owned();
        let prefs = ReadingNotificationSettings {
            enabled: true,
            auto_dismiss_minutes: 60,
            privacy_mode: ReadingNotificationPrivacyMode::Auto,
        };

        let private_payload = build_notification_payload(
            &input,
            &prefs,
            Some("/data/covers/ab/cover.jpg".to_owned()),
        );
        assert!(
            private_payload.privacy_active,
            "18+ rating in Auto mode must enable privacy_active"
        );
        assert_eq!(
            private_payload.title, "Đang đọc truyện",
            "private notification must replace manga title with localized neutral placeholder"
        );
        assert_eq!(
            private_payload.cover_path, None,
            "private notification must omit unblurred cover thumbnail path"
        );
        assert_eq!(
            private_payload.timeout_ms, 3_600_000,
            "60m timeout must map to 3,600,000ms"
        );

        // Clean manga in Auto mode preserves real title and cover thumbnail path.
        let clean = sample_input();
        let public_payload = build_notification_payload(
            &clean,
            &prefs,
            Some("/data/covers/ab/cover.jpg".to_owned()),
        );
        assert!(
            !public_payload.privacy_active,
            "clean series in Auto mode must not activate privacy"
        );
        assert_eq!(
            public_payload.title, clean.manga_title,
            "non-private notification must display real manga title"
        );
        assert_eq!(
            public_payload.cover_path.as_deref(),
            Some("/data/covers/ab/cover.jpg"),
            "non-private notification must retain cached cover path"
        );
    }
}
