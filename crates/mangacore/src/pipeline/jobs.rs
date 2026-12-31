use std::collections::{HashMap, VecDeque};

use serde::{Deserialize, Serialize};

use crate::pipeline::constants::{MAX_QUEUED_EXPLICIT_JOBS, MIN_FREE_STORAGE_MB};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
#[non_exhaustive]
pub enum ExtractionJobKind {
    Explicit,
    Prefetch,
}

impl ExtractionJobKind {
    #[must_use]
    pub const fn as_db_str(self) -> &'static str {
        match self {
            Self::Explicit => "explicit",
            Self::Prefetch => "prefetch",
        }
    }

    #[must_use]
    pub fn from_db_str(raw: &str) -> Self {
        if raw.trim().eq_ignore_ascii_case("prefetch") {
            Self::Prefetch
        } else {
            Self::Explicit
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
#[non_exhaustive]
pub enum ExtractionJobState {
    Queued,
    Running,
    Paused,
    Ready,
    WebviewOnly,
    Failed,
    Interrupted,
    Cancelled,
}

impl ExtractionJobState {
    #[must_use]
    pub const fn as_db_str(self) -> &'static str {
        match self {
            Self::Queued => "queued",
            Self::Running => "running",
            Self::Paused => "paused",
            Self::Ready => "ready",
            Self::WebviewOnly => "webview_only",
            Self::Failed => "failed",
            Self::Interrupted => "interrupted",
            Self::Cancelled => "cancelled",
        }
    }

    #[must_use]
    pub fn from_db_str(raw: &str) -> Self {
        match raw.trim().to_ascii_lowercase().as_str() {
            "queued" => Self::Queued,
            "running" => Self::Running,
            "paused" => Self::Paused,
            "ready" => Self::Ready,
            "webview_only" => Self::WebviewOnly,
            "interrupted" => Self::Interrupted,
            "cancelled" => Self::Cancelled,
            _ => Self::Failed,
        }
    }

    #[must_use]
    pub const fn is_active(self) -> bool {
        matches!(self, Self::Queued | Self::Running | Self::Paused)
    }

    #[must_use]
    pub const fn is_terminal(self) -> bool {
        !self.is_active()
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ExtractionJobSummary {
    pub job_id: String,
    pub chapter_key: String,
    pub manga_id: i64,
    pub manga_title: String,
    pub chapter_name: String,
    pub kind: ExtractionJobKind,
    pub state: ExtractionJobState,
    pub is_canvas: bool,
    pub pages_saved: u32,
    pub pages_total: Option<u32>,
    pub notify_on_done: bool,
    pub error_code: Option<String>,
    pub status_hint: Option<String>,
    pub created_at: i64,
    pub updated_at: i64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub enum EnqueueOutcome {
    EnqueuedNew {
        job_id: String,
        preempt_running_prefetch: bool,
    },
    JoinedExisting {
        job_id: String,
        promoted_to_explicit: bool,
        preempt_running_prefetch: bool,
    },
}

#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[non_exhaustive]
pub enum JobQueueError {
    #[error("maximum {limit} chapter extractions can be queued at once")]
    ExplicitQueueFull { limit: usize },
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct QueuedJobMeta {
    job_id: String,
    chapter_key: String,
    kind: ExtractionJobKind,
    state: ExtractionJobState,
}

#[derive(Debug, Default)]
pub struct ExtractionQueuePlanner {
    running_job_id: Option<String>,
    explicit_queue: VecDeque<String>,
    prefetch_queue: VecDeque<String>,
    jobs: HashMap<String, QueuedJobMeta>,
    active_by_chapter: HashMap<String, String>,
    preempt_requested: bool,
}

impl ExtractionQueuePlanner {
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    pub fn enqueue(
        &mut self,
        job_id: String,
        chapter_key: String,
        kind: ExtractionJobKind,
    ) -> Result<EnqueueOutcome, JobQueueError> {
        if let Some(existing_id) = self.active_by_chapter.get(&chapter_key).cloned()
            && let Some(meta) = self.jobs.get_mut(&existing_id)
            && meta.state.is_active()
        {
            let mut promoted = false;
            if kind == ExtractionJobKind::Explicit && meta.kind == ExtractionJobKind::Prefetch {
                meta.kind = ExtractionJobKind::Explicit;
                promoted = true;
                if meta.state == ExtractionJobState::Queued {
                    self.prefetch_queue.retain(|id| id != &existing_id);
                    if !self.explicit_queue.contains(&existing_id) {
                        self.explicit_queue.push_back(existing_id.clone());
                    }
                }
            }
            let preempt = promoted && self.should_preempt_running_prefetch();
            if preempt {
                self.preempt_requested = true;
            }
            return Ok(EnqueueOutcome::JoinedExisting {
                job_id: existing_id,
                promoted_to_explicit: promoted,
                preempt_running_prefetch: preempt,
            });
        }

        if kind == ExtractionJobKind::Explicit
            && self.explicit_queue.len() >= MAX_QUEUED_EXPLICIT_JOBS
        {
            return Err(JobQueueError::ExplicitQueueFull {
                limit: MAX_QUEUED_EXPLICIT_JOBS,
            });
        }

        self.active_by_chapter
            .insert(chapter_key.clone(), job_id.clone());
        self.jobs.insert(
            job_id.clone(),
            QueuedJobMeta {
                job_id: job_id.clone(),
                chapter_key,
                kind,
                state: ExtractionJobState::Queued,
            },
        );
        match kind {
            ExtractionJobKind::Explicit => self.explicit_queue.push_back(job_id.clone()),
            ExtractionJobKind::Prefetch => self.prefetch_queue.push_back(job_id.clone()),
        }
        let preempt = kind == ExtractionJobKind::Explicit && self.should_preempt_running_prefetch();
        if preempt {
            self.preempt_requested = true;
        }
        Ok(EnqueueOutcome::EnqueuedNew {
            job_id,
            preempt_running_prefetch: preempt,
        })
    }

    pub fn pop_next_to_run(&mut self) -> Option<String> {
        if self.running_job_id.is_some() {
            return None;
        }
        let next = self
            .explicit_queue
            .pop_front()
            .or_else(|| self.prefetch_queue.pop_front())?;
        if let Some(meta) = self.jobs.get_mut(&next) {
            meta.state = ExtractionJobState::Running;
            self.running_job_id = Some(next.clone());
            self.preempt_requested = false;
            return Some(next);
        }
        None
    }

    #[must_use]
    pub fn should_preempt_running_prefetch(&self) -> bool {
        if let Some(ref running_id) = self.running_job_id
            && let Some(meta) = self.jobs.get(running_id)
        {
            return meta.kind == ExtractionJobKind::Prefetch && !self.explicit_queue.is_empty();
        }
        false
    }

    #[must_use]
    pub const fn is_preempt_requested(&self) -> bool {
        self.preempt_requested
    }

    pub fn yield_running_prefetch_to_queue(&mut self) -> Option<String> {
        let running_id = self.running_job_id.take()?;
        self.preempt_requested = false;
        if let Some(meta) = self.jobs.get_mut(&running_id) {
            meta.state = ExtractionJobState::Queued;
            match meta.kind {
                ExtractionJobKind::Explicit => self.explicit_queue.push_front(running_id.clone()),
                ExtractionJobKind::Prefetch => self.prefetch_queue.push_back(running_id.clone()),
            }
            return Some(running_id);
        }
        None
    }

    pub fn finish_job(&mut self, job_id: &str, terminal_state: ExtractionJobState) {
        if self.running_job_id.as_deref() == Some(job_id) {
            self.running_job_id = None;
            self.preempt_requested = false;
        }
        self.explicit_queue.retain(|id| id != job_id);
        self.prefetch_queue.retain(|id| id != job_id);
        if let Some(meta) = self.jobs.get_mut(job_id) {
            meta.state = terminal_state;
            if self
                .active_by_chapter
                .get(&meta.chapter_key)
                .map(String::as_str)
                == Some(job_id)
            {
                self.active_by_chapter.remove(&meta.chapter_key);
            }
        }
    }

    pub fn cancel_prefetch_for_chapter(&mut self, chapter_key: &str) -> Option<String> {
        let job_id = self.active_by_chapter.get(chapter_key)?.clone();
        let meta = self.jobs.get(&job_id)?;
        if meta.kind != ExtractionJobKind::Prefetch {
            return None;
        }
        self.finish_job(&job_id, ExtractionJobState::Cancelled);
        Some(job_id)
    }

    pub fn cancel_all_prefetches_for_prefix(&mut self, prefix: &str) -> Vec<String> {
        let targets: Vec<String> = self
            .active_by_chapter
            .iter()
            .filter_map(|(ch_key, job_id)| {
                if !ch_key.starts_with(prefix) {
                    return None;
                }
                let meta = self.jobs.get(job_id)?;
                if meta.kind == ExtractionJobKind::Prefetch && meta.state.is_active() {
                    Some(job_id.clone())
                } else {
                    None
                }
            })
            .collect();
        for job_id in &targets {
            self.finish_job(job_id, ExtractionJobState::Cancelled);
        }
        targets
    }

    #[must_use]
    pub fn job_kind(&self, job_id: &str) -> Option<ExtractionJobKind> {
        self.jobs.get(job_id).map(|m| m.kind)
    }

    #[must_use]
    pub fn active_job_for_chapter(&self, chapter_key: &str) -> Option<&str> {
        self.active_by_chapter.get(chapter_key).map(String::as_str)
    }

    #[must_use]
    pub fn queued_explicit_count(&self) -> usize {
        self.explicit_queue.len()
    }

    #[must_use]
    pub fn has_pending_work(&self) -> bool {
        !self.explicit_queue.is_empty() || !self.prefetch_queue.is_empty()
    }
}

#[must_use]
pub fn apply_monotonic_progress(
    current_saved: u32,
    current_total: Option<u32>,
    incoming_saved: u32,
    incoming_total: Option<u32>,
) -> (u32, Option<u32>) {
    let next_saved = current_saved.max(incoming_saved);
    let next_total = match (current_total, incoming_total) {
        (Some(old_t), Some(new_t)) => Some(old_t.max(new_t).max(next_saved)),
        (Some(old_t), None) => Some(old_t.max(next_saved)),
        (None, Some(new_t)) => Some(new_t.max(next_saved)),
        (None, None) => None,
    };
    (next_saved, next_total)
}

#[must_use]
pub const fn has_sufficient_free_storage(available_bytes: u64) -> bool {
    available_bytes >= MIN_FREE_STORAGE_MB * 1024 * 1024
}

#[must_use]
pub fn make_chapter_key(manga_id: i64, local_dir_or_hash: &str) -> String {
    let clean = local_dir_or_hash.trim();
    format!("{manga_id}:{clean}")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn planner_dedups_promotes_prefetch_preempts_and_caps_explicit_queue() {
        let mut q = ExtractionQueuePlanner::new();
        let pf = q
            .enqueue(
                "j1".to_owned(),
                "1:c_01".to_owned(),
                ExtractionJobKind::Prefetch,
            )
            .expect("prefetch enqueue");
        assert!(matches!(
            pf,
            EnqueueOutcome::EnqueuedNew {
                preempt_running_prefetch: false,
                ..
            }
        ));
        assert_eq!(q.pop_next_to_run().as_deref(), Some("j1"));

        let ex = q
            .enqueue(
                "j2".to_owned(),
                "1:c_02".to_owned(),
                ExtractionJobKind::Explicit,
            )
            .expect("explicit enqueue");
        assert!(matches!(
            ex,
            EnqueueOutcome::EnqueuedNew {
                preempt_running_prefetch: true,
                ..
            }
        ));
        assert!(q.is_preempt_requested());
        assert_eq!(q.yield_running_prefetch_to_queue().as_deref(), Some("j1"));
        assert_eq!(q.pop_next_to_run().as_deref(), Some("j2"));

        let promoted = q
            .enqueue(
                "j3".to_owned(),
                "1:c_01".to_owned(),
                ExtractionJobKind::Explicit,
            )
            .expect("promote queued prefetch");
        assert_eq!(
            promoted,
            EnqueueOutcome::JoinedExisting {
                job_id: "j1".to_owned(),
                promoted_to_explicit: true,
                preempt_running_prefetch: false,
            }
        );
        assert_eq!(q.job_kind("j1"), Some(ExtractionJobKind::Explicit));

        let dup = q
            .enqueue(
                "j4".to_owned(),
                "1:c_02".to_owned(),
                ExtractionJobKind::Explicit,
            )
            .expect("dedup active explicit");
        assert_eq!(
            dup,
            EnqueueOutcome::JoinedExisting {
                job_id: "j2".to_owned(),
                promoted_to_explicit: false,
                preempt_running_prefetch: false,
            }
        );

        for k in 3..=6 {
            let _ = q
                .enqueue(
                    format!("je{k}"),
                    format!("1:c_0{k}"),
                    ExtractionJobKind::Explicit,
                )
                .expect("under queue cap");
        }
        assert_eq!(q.queued_explicit_count(), MAX_QUEUED_EXPLICIT_JOBS);
        let overflow = q.enqueue(
            "j_over".to_owned(),
            "1:c_99".to_owned(),
            ExtractionJobKind::Explicit,
        );
        assert!(matches!(
            overflow,
            Err(JobQueueError::ExplicitQueueFull {
                limit: MAX_QUEUED_EXPLICIT_JOBS
            })
        ));

        assert!(
            q.cancel_prefetch_for_chapter("1:c_02").is_none(),
            "explicit job must never be cancelled by prefetch cancel"
        );
    }

    #[test]
    fn monotonic_progress_and_storage_guard_work() {
        assert_eq!(apply_monotonic_progress(5, None, 3, None), (5, None));
        assert_eq!(
            apply_monotonic_progress(5, Some(10), 7, Some(8)),
            (7, Some(10))
        );
        assert_eq!(
            apply_monotonic_progress(8, Some(10), 12, Some(15)),
            (12, Some(15))
        );
        assert!(!has_sufficient_free_storage(199 * 1024 * 1024));
        assert!(has_sufficient_free_storage(200 * 1024 * 1024));
    }

    #[test]
    fn cancel_all_prefetches_for_prefix_cancels_only_matching_prefetches() {
        let mut q = ExtractionQueuePlanner::new();
        let _ = q
            .enqueue(
                "pf_1".to_owned(),
                "10:c_01".to_owned(),
                ExtractionJobKind::Prefetch,
            )
            .expect("enqueue pf_1");
        let _ = q
            .enqueue(
                "pf_2".to_owned(),
                "10:c_02".to_owned(),
                ExtractionJobKind::Prefetch,
            )
            .expect("enqueue pf_2");
        let _ = q
            .enqueue(
                "exp_1".to_owned(),
                "10:c_03".to_owned(),
                ExtractionJobKind::Explicit,
            )
            .expect("enqueue exp_1");
        let _ = q
            .enqueue(
                "other_pf".to_owned(),
                "20:c_01".to_owned(),
                ExtractionJobKind::Prefetch,
            )
            .expect("enqueue other_pf");

        let mut cancelled = q.cancel_all_prefetches_for_prefix("10:");
        cancelled.sort();
        assert_eq!(cancelled, vec!["pf_1".to_owned(), "pf_2".to_owned()]);
        assert!(q.active_job_for_chapter("10:c_01").is_none());
        assert!(q.active_job_for_chapter("10:c_02").is_none());
        assert_eq!(q.active_job_for_chapter("10:c_03"), Some("exp_1"));
        assert_eq!(q.active_job_for_chapter("20:c_01"), Some("other_pf"));
    }
}
