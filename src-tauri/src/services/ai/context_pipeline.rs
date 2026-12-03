//! 3-Stream Context pipeline for extracting and locking series-level AI translation context.
//!
//! - **Stream 1**: Strip boilerplate from `manga.description` (`<= 3000` chars).
//! - **Stream 2**: Lightweight, cancellable 1-pass chapter OCR summary (noise & SFX `< 2` chars stripped).
//! - **Stream 3**: Manual user input (empty by default; editable via Settings/Reader).

use tokio::sync::watch;

use crate::error::AppError;
use crate::repo::Database;
use crate::services::ai::SeriesContextView;
use crate::services::ai::clustering::{ClusteredBubble, filter_context_scan_text};
use crate::services::ai::protocol::strip_synopsis_boilerplate;

/// Maximum character length for `main_context` stored in `series_ai_context` (~500+ words).
pub(crate) const MAX_MAIN_CONTEXT_CHARS: usize = 3000;

/// Truncates `text` to at most `max_chars` Unicode scalar values.
pub(crate) fn truncate_chars(text: &str, max_chars: usize) -> String {
    let trimmed = text.trim();
    if trimmed.chars().count() <= max_chars {
        return trimmed.to_owned();
    }
    trimmed
        .chars()
        .take(max_chars)
        .collect::<String>()
        .trim_end()
        .to_owned()
}

/// Stream 1: strips boilerplate from `manga.description` and caps at 280 characters.
pub(crate) fn stream1_extract_from_synopsis(raw_desc: &str) -> String {
    let cleaned = strip_synopsis_boilerplate(raw_desc);
    truncate_chars(&cleaned, MAX_MAIN_CONTEXT_CHARS)
}

/// Stream 2: lightweight 1-pass chapter OCR filter (noise & SFX `< 2` chars removed).
/// Returns `None` if cancelled before completion.
pub(crate) fn stream2_summarize_chapter_ocr(
    bubbles: &[ClusteredBubble],
    cancel_rx: &watch::Receiver<u64>,
    expected_gen: u64,
) -> Option<String> {
    if *cancel_rx.borrow() != expected_gen {
        return None;
    }
    let filtered = filter_context_scan_text(bubbles);
    if filtered.trim().is_empty() {
        return Some(String::new());
    }
    if *cancel_rx.borrow() != expected_gen {
        return None;
    }
    Some(truncate_chars(&filtered, MAX_MAIN_CONTEXT_CHARS))
}

/// Runs the 3-Stream Context pipeline and persists the result with `context_locked = true`.
///
/// # Errors
///
/// Returns [`AppError::Db`] if saving to SQLite fails.
pub(crate) async fn run_three_stream_context(
    db: &Database,
    series_id: i64,
    raw_desc: Option<&str>,
    chapter_bubbles: &[ClusteredBubble],
    cancel_rx: &watch::Receiver<u64>,
    expected_gen: u64,
) -> Result<SeriesContextView, AppError> {
    let s1 = raw_desc
        .map(stream1_extract_from_synopsis)
        .unwrap_or_default();

    let s2 =
        stream2_summarize_chapter_ocr(chapter_bubbles, cancel_rx, expected_gen).unwrap_or_default();

    // Stream 3 is empty by default for manual user input.
    let combined = match (s1.is_empty(), s2.is_empty()) {
        (false, false) => truncate_chars(&format!("{s1} | {s2}"), MAX_MAIN_CONTEXT_CHARS),
        (false, true) => s1,
        (true, false) => s2,
        (true, true) => String::new(),
    };

    db.upsert_series_ai_context(series_id, &combined, true)
        .await
}
