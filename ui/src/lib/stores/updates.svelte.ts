import { api } from "../api";
import type { FoundUpdate, UpdateProgress } from "../types";
import { appReleaseStore } from "./appRelease.svelte";
import { settingsStore } from "./settings.svelte";
import { toasts } from "./toast.svelte";

class UpdatesStore {
  newCount = $state(0);
  checking = $state(false);
  progress = $state<UpdateProgress | null>(null);
  lastFound = $state<FoundUpdate[]>([]);
  private initialized = false;
  private checkGen = 0;
  private cancelled = false;

  async init() {
    if (this.initialized) return;
    this.initialized = true;
    try {
      await api.onUpdatesProgress((p) => {
        if (p.total === 0) {
          this.progress = null;
          this.checking = false;
          return;
        }
        if (this.cancelled) return;
        this.progress = p;
        this.checking = p.done < p.total;
      });
      await api.onUpdatesFound((found) => {
        if (this.cancelled) return;
        this.lastFound = found;
        this.newCount += found.length;
        const t = settingsStore.t;
        if (found.length === 1) {
          toasts.push(t.toastFoundOne(found[0].title, found[0].latest), "success", 5000);
        } else if (found.length > 1) {
          toasts.push(t.toastFoundMany(found.length), "success", 5000);
        }
      });
    } catch {
    }
  }

  setNewCountFromHistory(count: number) {
    this.newCount = count;
  }

  cancelCheck() {
    this.checkGen += 1;
    this.cancelled = true;
    this.checking = false;
    this.progress = null;
    appReleaseStore.cancelCheck();
    void api.cancelUpdatesCheck().catch(() => {});
  }

  toggleCheck() {
    if (this.checking || appReleaseStore.checking) {
      this.cancelCheck();
      return;
    }
    void this.checkNow();
  }

  toggleChapterCheck() {
    if (this.checking) {
      this.cancelCheck();
      return;
    }
    void this.checkChaptersNow();
  }

  async checkChaptersNow() {
    if (this.checking) return;
    const gen = ++this.checkGen;
    this.cancelled = false;
    this.checking = true;
    const t = settingsStore.t;
    try {
      const summary = await api.checkUpdatesNow();
      if (gen !== this.checkGen || this.cancelled || summary.cancelled) return;
      if (summary.found.length === 0) {
        const msg =
          summary.checked === 0
            ? t.toastNoHistoryToCheck
            : t.toastNoNewChapters(summary.checked);
        toasts.push(msg, "info", 3000);
      }
    } catch {
      if (gen === this.checkGen && !this.cancelled) {
        toasts.push(t.toastCheckFailed, "error");
      }
    } finally {
      if (gen === this.checkGen) {
        this.checking = false;
        this.progress = null;
      }
    }
  }

  async checkNow() {
    if (this.checking || appReleaseStore.checking) return;
    const gen = ++this.checkGen;
    this.cancelled = false;
    this.checking = true;
    const t = settingsStore.t;
    try {
      const [chapterResult, releaseStatus] = await Promise.allSettled([
        api.checkUpdatesNow(),
        appReleaseStore.checkNow({ showToast: true }),
      ]);

      if (gen !== this.checkGen || this.cancelled) return;

      if (chapterResult.status === "fulfilled") {
        const summary = chapterResult.value;
        if (summary.cancelled) return;
        if (summary.found.length === 0) {
          const msg =
            summary.checked === 0
              ? t.toastNoHistoryToCheck
              : t.toastNoNewChapters(summary.checked);
          toasts.push(msg, "info", 3000);
        }
      } else if (releaseStatus.status === "rejected") {
        toasts.push(t.toastCheckFailed, "error");
      } else {
        toasts.push(t.toastCheckFailed, "error");
      }
    } finally {
      if (gen === this.checkGen) {
        this.checking = false;
        this.progress = null;
      }
    }
  }
}

export const updatesStore = new UpdatesStore();
