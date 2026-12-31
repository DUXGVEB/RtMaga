use std::collections::{HashMap, HashSet};

use crate::pipeline::constants::{PREFETCH_RETRY_MAX, READ_FINISH_RATIO};
use crate::pipeline::jobs::ExtractionJobState;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ChapterSlot {
    pub chapter_key: String,
    pub chapter_url: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub enum ChapterReadiness {
    NotReady,
    Ready,
    WebviewOnly,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub enum ReaderForegroundState {
    Foreground,
    Background,
}

#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub enum PrefetchAction {
    EnqueuePrefetch(ChapterSlot),
    CancelPrefetch(String),
}

#[derive(Debug, Default)]
pub struct PrefetchWindowState {
    active_c0_key: Option<String>,
    c_plus_1: Option<ChapterSlot>,
    c_minus_1: Option<ChapterSlot>,
    window_keys: HashSet<String>,
    c0_finished: bool,
    c_minus_1_triggered: bool,
    foreground: bool,
    active_prefetch_keys: HashSet<String>,
    retries_by_key: HashMap<String, usize>,
    silently_failed_keys: HashSet<String>,
    webview_only_keys: HashSet<String>,
}

impl PrefetchWindowState {
    #[must_use]
    pub fn new() -> Self {
        Self {
            foreground: true,
            ..Self::default()
        }
    }

    pub fn set_foreground(&mut self, state: ReaderForegroundState) {
        self.foreground = state == ReaderForegroundState::Foreground;
    }

    #[must_use]
    pub const fn is_foreground(&self) -> bool {
        self.foreground
    }

    #[must_use]
    pub fn is_webview_only(&self, chapter_key: &str) -> bool {
        self.webview_only_keys.contains(chapter_key)
    }

    #[must_use]
    pub fn window_keys(&self) -> &HashSet<String> {
        &self.window_keys
    }

    pub fn open_chapter(
        &mut self,
        ordered_chapters: &[ChapterSlot],
        c0_url: &str,
        readiness: &HashMap<String, ChapterReadiness>,
    ) -> Vec<PrefetchAction> {
        let norm_target = normalize_chapter_url(c0_url);
        let Some(pos) = ordered_chapters
            .iter()
            .position(|ch| normalize_chapter_url(&ch.chapter_url) == norm_target)
        else {
            return Vec::new();
        };

        let c0 = &ordered_chapters[pos];
        let next_slot = ordered_chapters.get(pos + 1).cloned();
        let prev_slot = pos
            .checked_sub(1)
            .and_then(|i| ordered_chapters.get(i).cloned());

        let mut next_window = HashSet::new();
        next_window.insert(c0.chapter_key.clone());
        if let Some(ref p) = next_slot {
            next_window.insert(p.chapter_key.clone());
        }
        if let Some(ref m) = prev_slot {
            next_window.insert(m.chapter_key.clone());
        }

        let mut actions = Vec::new();
        let to_cancel: Vec<String> = self
            .active_prefetch_keys
            .iter()
            .filter(|k| !next_window.contains(*k))
            .cloned()
            .collect();
        for key in to_cancel {
            self.active_prefetch_keys.remove(&key);
            actions.push(PrefetchAction::CancelPrefetch(key));
        }

        let chapter_changed = self.active_c0_key.as_deref() != Some(c0.chapter_key.as_str());
        if chapter_changed {
            self.active_c0_key = Some(c0.chapter_key.clone());
            self.c0_finished = false;
            self.c_minus_1_triggered = false;
        }
        self.c_plus_1 = next_slot;
        self.c_minus_1 = prev_slot;
        self.window_keys = next_window;

        if !self.foreground {
            return actions;
        }

        let plus_ready_or_absent = match self.c_plus_1.clone() {
            None => true,
            Some(ref slot) => match self.effective_readiness(&slot.chapter_key, readiness) {
                ChapterReadiness::Ready => true,
                ChapterReadiness::WebviewOnly => false,
                ChapterReadiness::NotReady => {
                    if !self.active_prefetch_keys.contains(&slot.chapter_key)
                        && !self.silently_failed_keys.contains(&slot.chapter_key)
                    {
                        self.active_prefetch_keys.insert(slot.chapter_key.clone());
                        actions.push(PrefetchAction::EnqueuePrefetch(slot.clone()));
                    }
                    false
                }
            },
        };

        if plus_ready_or_absent {
            self.maybe_trigger_c_minus_1(readiness, &mut actions);
        }

        actions
    }

    pub fn on_chapter_progress(&mut self, chapter_key: &str, scroll_ratio: f64) {
        if self.active_c0_key.as_deref() == Some(chapter_key)
            && scroll_ratio.is_finite()
            && scroll_ratio >= READ_FINISH_RATIO
        {
            self.c0_finished = true;
        }
    }

    pub fn on_prefetch_finished(
        &mut self,
        chapter_key: &str,
        terminal_state: ExtractionJobState,
        readiness: &HashMap<String, ChapterReadiness>,
    ) -> Vec<PrefetchAction> {
        self.active_prefetch_keys.remove(chapter_key);
        let mut actions = Vec::new();

        match terminal_state {
            ExtractionJobState::Ready => {
                self.retries_by_key.remove(chapter_key);
                self.silently_failed_keys.remove(chapter_key);
                if self
                    .c_plus_1
                    .as_ref()
                    .is_some_and(|s| s.chapter_key == chapter_key)
                    && self.foreground
                {
                    self.maybe_trigger_c_minus_1(readiness, &mut actions);
                }
            }
            ExtractionJobState::WebviewOnly => {
                self.webview_only_keys.insert(chapter_key.to_owned());
                self.retries_by_key.remove(chapter_key);
            }
            ExtractionJobState::Failed | ExtractionJobState::Interrupted => {
                let retries = self
                    .retries_by_key
                    .entry(chapter_key.to_owned())
                    .or_insert(0);
                if *retries < PREFETCH_RETRY_MAX
                    && self.window_keys.contains(chapter_key)
                    && self.foreground
                {
                    *retries += 1;
                    if let Some(slot) = self.slot_for_key(chapter_key) {
                        self.active_prefetch_keys.insert(slot.chapter_key.clone());
                        actions.push(PrefetchAction::EnqueuePrefetch(slot));
                    }
                } else {
                    self.silently_failed_keys.insert(chapter_key.to_owned());
                }
            }
            _ => {}
        }

        actions
    }

    fn slot_for_key(&self, key: &str) -> Option<ChapterSlot> {
        if let Some(ref s) = self.c_plus_1
            && s.chapter_key == key
        {
            return Some(s.clone());
        }
        if let Some(ref s) = self.c_minus_1
            && s.chapter_key == key
        {
            return Some(s.clone());
        }
        None
    }

    fn effective_readiness(
        &self,
        chapter_key: &str,
        readiness: &HashMap<String, ChapterReadiness>,
    ) -> ChapterReadiness {
        if self.webview_only_keys.contains(chapter_key) {
            return ChapterReadiness::WebviewOnly;
        }
        readiness
            .get(chapter_key)
            .copied()
            .unwrap_or(ChapterReadiness::NotReady)
    }

    fn maybe_trigger_c_minus_1(
        &mut self,
        readiness: &HashMap<String, ChapterReadiness>,
        actions: &mut Vec<PrefetchAction>,
    ) {
        if self.c0_finished || self.c_minus_1_triggered || !self.foreground {
            return;
        }
        let Some(ref prev_slot) = self.c_minus_1 else {
            return;
        };
        if self.effective_readiness(&prev_slot.chapter_key, readiness) != ChapterReadiness::NotReady
        {
            return;
        }
        if self.silently_failed_keys.contains(&prev_slot.chapter_key)
            || self.active_prefetch_keys.contains(&prev_slot.chapter_key)
        {
            return;
        }
        self.c_minus_1_triggered = true;
        self.active_prefetch_keys
            .insert(prev_slot.chapter_key.clone());
        actions.push(PrefetchAction::EnqueuePrefetch(prev_slot.clone()));
    }
}

fn normalize_chapter_url(raw: &str) -> &str {
    raw.trim().trim_end_matches('/')
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample_list() -> Vec<ChapterSlot> {
        vec![
            ChapterSlot {
                chapter_key: "1:c0".to_owned(),
                chapter_url: "https://reader.example/ch/10".to_owned(),
            },
            ChapterSlot {
                chapter_key: "1:c1".to_owned(),
                chapter_url: "https://reader.example/ch/2".to_owned(),
            },
            ChapterSlot {
                chapter_key: "1:c2".to_owned(),
                chapter_url: "https://reader.example/ch/99".to_owned(),
            },
            ChapterSlot {
                chapter_key: "1:c3".to_owned(),
                chapter_url: "https://reader.example/ch/4".to_owned(),
            },
            ChapterSlot {
                chapter_key: "1:c4".to_owned(),
                chapter_url: "https://reader.example/ch/5".to_owned(),
            },
        ]
    }

    #[test]
    fn rules_1_2_4_10_11_list_order_c_plus_1_then_c_minus_1_and_finish_ratio() {
        let list = sample_list();
        let mut ready = HashMap::new();
        let mut state = PrefetchWindowState::new();

        let a1 = state.open_chapter(&list, "https://reader.example/ch/2", &ready);
        assert_eq!(
            a1,
            vec![PrefetchAction::EnqueuePrefetch(list[2].clone())],
            "rule 1 & 11: must prefetch C+1 by list index regardless of chapter number"
        );

        ready.insert("1:c2".to_owned(), ChapterReadiness::Ready);
        let a2 = state.on_prefetch_finished("1:c2", ExtractionJobState::Ready, &ready);
        assert_eq!(
            a2,
            vec![PrefetchAction::EnqueuePrefetch(list[0].clone())],
            "rule 2: when C+1 becomes ready and C0 unfinished, trigger C-1 once"
        );

        let a2_repeat = state.on_prefetch_finished("1:c2", ExtractionJobState::Ready, &ready);
        assert!(
            a2_repeat.is_empty(),
            "rule 2: C-1 triggers at most once per C0 session"
        );

        let mut finish_before_plus = PrefetchWindowState::new();
        let empty = HashMap::new();
        let _ = finish_before_plus.open_chapter(&list, "https://reader.example/ch/2", &empty);
        finish_before_plus.on_chapter_progress("1:c1", READ_FINISH_RATIO);
        let after_finish =
            finish_before_plus.on_prefetch_finished("1:c2", ExtractionJobState::Ready, &ready);
        assert!(
            after_finish.is_empty(),
            "rule 4: finishing C0 before C+1 finishes must not trigger C-1"
        );

        let mut last_chap = PrefetchWindowState::new();
        let a_last = last_chap.open_chapter(&list, "https://reader.example/ch/5", &empty);
        assert_eq!(
            a_last,
            vec![PrefetchAction::EnqueuePrefetch(list[3].clone())],
            "rule 10: last chapter with no C+1 triggers C-1 immediately"
        );

        let mut first_chap = PrefetchWindowState::new();
        let mut r_first = HashMap::new();
        r_first.insert("1:c1".to_owned(), ChapterReadiness::Ready);
        let a_first = first_chap.open_chapter(&list, "https://reader.example/ch/10", &r_first);
        assert!(a_first.is_empty(), "rule 10: first chapter has no C-1");
    }

    #[test]
    fn rules_3_5_6_7_9_window_cancel_foreground_retry_and_webview_only() {
        let list = sample_list();
        let empty = HashMap::new();
        let mut state = PrefetchWindowState::new();

        let _ = state.open_chapter(&list, "https://reader.example/ch/10", &empty);
        assert_eq!(state.window_keys().len(), 2);

        let jump = state.open_chapter(&list, "https://reader.example/ch/4", &empty);
        assert!(
            jump.contains(&PrefetchAction::CancelPrefetch("1:c1".to_owned())),
            "rule 3 & 9: far jump must cancel out-of-window prefetch"
        );
        assert!(
            jump.contains(&PrefetchAction::EnqueuePrefetch(list[4].clone())),
            "rule 3 & 9: far jump must enqueue new C+1"
        );

        let retry1 = state.on_prefetch_finished("1:c4", ExtractionJobState::Failed, &empty);
        assert_eq!(
            retry1,
            vec![PrefetchAction::EnqueuePrefetch(list[4].clone())],
            "rule 6: first failure retries once (PREFETCH_RETRY_MAX = 1)"
        );
        let retry2 = state.on_prefetch_finished("1:c4", ExtractionJobState::Failed, &empty);
        assert!(
            retry2.is_empty(),
            "rule 6: second failure stops silently without loop"
        );

        let wv_only = state.on_prefetch_finished("1:c2", ExtractionJobState::WebviewOnly, &empty);
        assert_eq!(wv_only, Vec::<PrefetchAction>::new());
        assert!(
            state.is_webview_only("1:c2"),
            "rule 7: webview_only recorded without retry"
        );

        state.set_foreground(ReaderForegroundState::Background);
        let bg_actions = state.open_chapter(&list, "https://reader.example/ch/2", &empty);
        assert!(
            !bg_actions
                .iter()
                .any(|a| matches!(a, PrefetchAction::EnqueuePrefetch(_))),
            "rule 5: background reader must not start prefetch"
        );
    }
}
