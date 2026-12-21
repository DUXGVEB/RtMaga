import { api } from "../api";
import type { ExtractionJobSummary } from "../types";
import { notificationsStore } from "./notifications.svelte";
import { toasts } from "./toast.svelte";

const ACTIVE_STATES = new Set(["queued", "running", "paused"]);

class ExtractionJobsStore {
  jobs = $state<Record<string, ExtractionJobSummary>>({});
  visibleProgressJobId = $state<string | null>(null);
  dismissedInBackground = $state<Record<string, boolean>>({});
  highWaterPercent = $state<Record<string, number>>({});
  notifPermissionHintDismissed = $state(false);
  notifPermissionMissing = $state(false);

  private initialized = false;
  private permissionChecked = false;

  visibleProgressJob = $derived.by(() => {
    const id = this.visibleProgressJobId;
    if (!id) return null;
    const job = this.jobs[id] ?? null;
    if (!job || !job.isCanvas || job.kind !== "explicit" || !ACTIVE_STATES.has(job.state)) {
      return null;
    }
    return job;
  });

  displayPercent = $derived.by(() => {
    const job = this.visibleProgressJob;
    if (!job || !job.pagesTotal || job.pagesTotal <= 0) return null;
    const raw = Math.min(100, Math.max(0, Math.round((job.pagesSaved / job.pagesTotal) * 100)));
    const prev = this.highWaterPercent[job.jobId] ?? 0;
    return Math.max(prev, raw);
  });

  async init() {
    if (this.initialized) return;
    this.initialized = true;

    try {
      const active = await api.listActiveExtractionJobs();
      const map: Record<string, ExtractionJobSummary> = {};
      for (const job of active) {
        map[job.jobId] = job;
      }
      this.jobs = map;
      const resumable = active.find(
        (j) =>
          j.kind === "explicit" &&
          j.isCanvas &&
          ACTIVE_STATES.has(j.state) &&
          !j.notifyOnDone
      );
      if (resumable && !this.dismissedInBackground[resumable.jobId]) {
        this.visibleProgressJobId = resumable.jobId;
      }
    } catch {
    }

    try {
      await api.onExtractionJobProgress((job) => this.handleProgress(job));
      await api.onExtractionJobDone((job) => this.handleDone(job));
      await api.onExtractionJobFailed((job) => this.handleFailed(job));
    } catch {
    }

    if (typeof window !== "undefined") {
      const handleNav = (detail: { target?: string; jobId?: string } | null | undefined) => {
        if (!detail?.target) return;
        if (detail.target === "notifications") {
          this.visibleProgressJobId = null;
          notificationsStore.openDrawer();
        } else if (detail.target === "progress") {
          const targetId =
            detail.jobId ||
            Object.values(this.jobs).find(
              (j) => j.kind === "explicit" && j.isCanvas && ACTIVE_STATES.has(j.state)
            )?.jobId ||
            null;
          if (targetId) {
            this.dismissedInBackground = { ...this.dismissedInBackground, [targetId]: false };
            this.visibleProgressJobId = targetId;
          }
        }
      };

      window.addEventListener("rtmaga:extraction-nav", (ev: Event) => {
        const detail = (ev as CustomEvent<{ target?: string; jobId?: string }>).detail;
        handleNav(detail);
      });

      window.addEventListener("rtmaga:extraction-cancel-request", (ev: Event) => {
        const detail = (ev as CustomEvent<{ jobId?: string }>).detail;
        const targetId = detail?.jobId || this.visibleProgressJobId;
        if (targetId) {
          void this.cancelJob(targetId);
        }
      });

      const pending = (
        window as unknown as {
          __rtmagaPendingExtractionNav?: { target?: string; jobId?: string } | null;
        }
      ).__rtmagaPendingExtractionNav;
      if (pending) {
        (
          window as unknown as {
            __rtmagaPendingExtractionNav?: { target?: string; jobId?: string } | null;
          }
        ).__rtmagaPendingExtractionNav = null;
        handleNav(pending);
      }
    }
  }

  private mergeMonotonic(incoming: ExtractionJobSummary): ExtractionJobSummary {
    const existing = this.jobs[incoming.jobId];
    if (!existing) return incoming;
    const saved = Math.max(existing.pagesSaved, incoming.pagesSaved);
    let total = incoming.pagesTotal;
    if (existing.pagesTotal !== null && total !== null) {
      total = Math.max(existing.pagesTotal, total, saved);
    } else if (existing.pagesTotal !== null) {
      total = Math.max(existing.pagesTotal, saved);
    } else if (total !== null) {
      total = Math.max(total, saved);
    }
    return {
      ...incoming,
      isCanvas: existing.isCanvas || incoming.isCanvas,
      pagesSaved: saved,
      pagesTotal: total,
    };
  }

  private async checkNotifPermissionOnce() {
    if (this.permissionChecked) return;
    this.permissionChecked = true;
    try {
      const res = await api.checkNotificationPermission();
      this.notifPermissionMissing = !res.granted && res.canRequest;
    } catch {
      this.notifPermissionMissing = false;
    }
  }

  async requestNotificationPermission() {
    try {
      const res = await api.requestNotificationPermission();
      if (res.granted) {
        this.notifPermissionMissing = false;
      }
      this.notifPermissionHintDismissed = true;
    } catch {
      this.notifPermissionHintDismissed = true;
    }
  }

  dismissPermissionHint() {
    this.notifPermissionHintDismissed = true;
  }

  private handleProgress(raw: ExtractionJobSummary) {
    const job = this.mergeMonotonic(raw);
    this.jobs = { ...this.jobs, [job.jobId]: job };
    if (job.pagesTotal && job.pagesTotal > 0) {
      const pct = Math.min(100, Math.max(0, Math.round((job.pagesSaved / job.pagesTotal) * 100)));
      const prev = this.highWaterPercent[job.jobId] ?? 0;
      if (pct > prev) {
        this.highWaterPercent = { ...this.highWaterPercent, [job.jobId]: pct };
      }
    }
    if (
      job.kind === "explicit" &&
      job.isCanvas &&
      ACTIVE_STATES.has(job.state) &&
      !this.dismissedInBackground[job.jobId]
    ) {
      this.visibleProgressJobId = job.jobId;
      void this.checkNotifPermissionOnce();
    }
  }

  private handleDone(raw: ExtractionJobSummary) {
    const job = this.mergeMonotonic(raw);
    const wasOnProgressScreen = this.visibleProgressJobId === job.jobId;
    this.jobs = { ...this.jobs, [job.jobId]: job };
    if (wasOnProgressScreen) {
      this.visibleProgressJobId = null;
    }
    void notificationsStore.refresh();

    if (job.state === "webview_only") {
      toasts.push("WebView, no offline", "info", 3200);
      return;
    }
    if (job.kind === "explicit" && job.state === "ready" && wasOnProgressScreen) {
      notificationsStore.openDrawer();
    }
  }

  private handleFailed(raw: ExtractionJobSummary) {
    const job = this.mergeMonotonic(raw);
    this.jobs = { ...this.jobs, [job.jobId]: job };
    if (this.visibleProgressJobId === job.jobId) {
      this.visibleProgressJobId = null;
    }
    void notificationsStore.refresh();
  }

  async startExplicit(mangaId: number, chapterUrl: string): Promise<ExtractionJobSummary | null> {
    try {
      const job = await api.startChapterExtraction(mangaId, chapterUrl);
      this.jobs = { ...this.jobs, [job.jobId]: job };
      this.dismissedInBackground = { ...this.dismissedInBackground, [job.jobId]: false };
      if (job.isCanvas && ACTIVE_STATES.has(job.state)) {
        this.visibleProgressJobId = job.jobId;
        void this.checkNotifPermissionOnce();
      }
      return job;
    } catch (err) {
      toasts.push(String(err), "error", 3600);
      return null;
    }
  }

  async finishInBackground(jobId: string) {
    this.dismissedInBackground = { ...this.dismissedInBackground, [jobId]: true };
    if (this.visibleProgressJobId === jobId) {
      this.visibleProgressJobId = null;
    }
    try {
      const updated = await api.setExtractionNotifyOnDone(jobId, true);
      if (updated) {
        this.jobs = { ...this.jobs, [updated.jobId]: updated };
      }
    } catch {
    }
  }

  async cancelJob(jobId: string) {
    if (this.visibleProgressJobId === jobId) {
      this.visibleProgressJobId = null;
    }
    try {
      await api.cancelChapterExtraction(jobId);
    } catch {
    }
  }
}

export const extractionJobsStore = new ExtractionJobsStore();
