import { untrack } from "svelte";
import {
  AI_BATCH_PAGE_SIZE,
  AI_RATE_LIMIT_COOLDOWN_MS,
  AI_SCROLL_SETTLE_DEBOUNCE_MS,
  computeAiBatchPageIndices,
  computeAiPrefetchTargets,
  formatLocalNmtPackLabel,
  getAiEngineReadinessIssue,
  isAiFatalAccountOrConfigError,
  isAiRateLimitError,
  shouldBatchTranslatePages,
  shouldCancelStaleAiInFlight,
  type AiReadinessIssue,
} from "../aiTranslateHelpers";
import { api, formatAppError } from "../api";
import type {
  AiCapabilitiesView,
  LocalNmtDownloadPhase,
  LocalNmtModelsStatus,
  LocalNmtPackId,
  PageRenderJson,
} from "../types";
import { settingsStore } from "./settings.svelte";
import { toasts } from "./toast.svelte";

export type PageTranslateStatus = "idle" | "loading" | "ready" | "error";

export interface PageTranslateEntry {
  status: PageTranslateStatus;
  render: PageRenderJson | null;
  error: string | null;
}

interface QueuedTranslateBatch {
  mangaId: number;
  chapterUrl: string;
  items: Array<{ pageIndex: number; pageToken: string }>;
  forceRefresh: boolean;
}

const MAX_IN_MEMORY_PAGES = 48;

class AiTranslateStore {
  enabled = $state(false);
  peekOriginal = $state(false);
  pages = $state<Record<string, PageTranslateEntry>>({});
  activeChapterUrl = $state("");
  downloadedNmtPacks = $state<string[] | null>(null);
  downloadingNmtPackId = $state<string | null>(null);
  nmtDownloadPhase = $state<LocalNmtDownloadPhase>("idle");
  nmtDownloadProgress = $state(0);
  nmtDownloadedBytes = $state(0);
  nmtTotalBytes = $state(0);
  nmtDownloadError = $state<string | null>(null);
  deviceTotalRamMb = $state(0);
  availableStorageMb = $state(0);
  downloadedOcrPacks = $state<string[] | null>(null);
  activeOcrEngine = $state<string>("mlkit");
  nerModelReady = $state<boolean | null>(null);
  gmsAvailable = $state<boolean | null>(null);

  private pendingQueue: QueuedTranslateBatch[] = [];
  private activeCount = 0;
  private activeMinPageIndex: number | null = null;
  private activeMaxPageIndex: number | null = null;
  private activeTaskChapterUrl = "";
  private prefetchTimer: ReturnType<typeof setTimeout> | null = null;
  private nmtPollTimer: ReturnType<typeof setTimeout> | null = null;
  private nmtPollInFlight = false;
  private nmtCompletionCallback: ((packId: string) => void) | null = null;
  private pauseUntil = 0;
  private lruKeys: string[] = [];
  private generation = 0;
  private lastErrorToastAt = 0;

  setCapabilities(caps: AiCapabilitiesView) {
    this.gmsAvailable = caps.gmsAvailable;
    this.downloadedNmtPacks = [...caps.downloadedNmtPacks];
    this.downloadingNmtPackId = caps.downloadingNmtPackId;
    this.nmtDownloadPhase = caps.nmtDownloadPhase;
    this.nmtDownloadProgress = caps.nmtDownloadProgress;
    this.nmtDownloadedBytes = caps.nmtDownloadedBytes;
    this.nmtTotalBytes = caps.nmtTotalBytes;
    this.nmtDownloadError = caps.nmtDownloadError;
    this.deviceTotalRamMb = caps.deviceTotalRamMb;
    this.availableStorageMb = caps.availableStorageMb;
    this.downloadedOcrPacks = [...caps.downloadedOcrPacks];
    this.activeOcrEngine = caps.activeOcrEngine;
    this.nerModelReady = caps.nerModelReady;
    if (caps.downloadingNmtPackId) {
      this.ensureNmtDownloadPolling();
    } else {
      this.stopNmtDownloadPolling();
    }
  }

  setNerModelReady(ready: boolean) {
    this.nerModelReady = ready;
  }

  applyNmtStatus(status: LocalNmtModelsStatus) {
    const prevDownloading = this.downloadingNmtPackId;
    this.downloadedNmtPacks = [...status.downloadedPacks];
    this.downloadingNmtPackId = status.downloadingPackId;
    this.nmtDownloadPhase = status.phase;
    this.nmtDownloadProgress = status.progressPercent;
    this.nmtDownloadedBytes = status.downloadedBytes;
    this.nmtTotalBytes = status.totalBytes;
    this.nmtDownloadError = status.error;
    this.deviceTotalRamMb = status.deviceTotalRamMb;
    this.availableStorageMb = status.availableStorageMb;

    if (status.downloadingPackId) {
      this.ensureNmtDownloadPolling();
      return;
    }
    this.stopNmtDownloadPolling();
    if (prevDownloading && status.downloadedPacks.includes(prevDownloading)) {
      const cb = this.nmtCompletionCallback;
      this.nmtCompletionCallback = null;
      cb?.(prevDownloading);
    } else if (prevDownloading && status.phase === "error" && status.error) {
      this.nmtCompletionCallback = null;
      toasts.push(
        formatAppError({ kind: "internal", message: status.error }, settingsStore.value.language)
          .detail,
        "error",
        3800
      );
    }
  }

  private stopNmtDownloadPolling() {
    if (this.nmtPollTimer !== null) {
      clearTimeout(this.nmtPollTimer);
      this.nmtPollTimer = null;
    }
  }

  private ensureNmtDownloadPolling() {
    if (this.nmtPollTimer !== null) return;
    this.nmtPollTimer = setTimeout(() => {
      this.nmtPollTimer = null;
      void this.pollNmtDownloadOnce();
    }, 700);
  }

  private async pollNmtDownloadOnce() {
    if (this.nmtPollInFlight) {
      this.ensureNmtDownloadPolling();
      return;
    }
    this.nmtPollInFlight = true;
    try {
      const st = await api.manageLocalNmtModel("list");
      this.applyNmtStatus(st);
    } catch {
      if (this.downloadingNmtPackId) {
        this.ensureNmtDownloadPolling();
      }
    } finally {
      this.nmtPollInFlight = false;
    }
  }

  async startNmtPackDownload(
    packId: LocalNmtPackId,
    onCompleted?: (completedPackId: string) => void
  ): Promise<LocalNmtModelsStatus> {
    this.nmtCompletionCallback = onCompleted ?? null;
    const status = await api.manageLocalNmtModel("download", packId);
    this.applyNmtStatus(status);
    if (!status.downloadingPackId && status.downloadedPacks.includes(packId)) {
      const cb = this.nmtCompletionCallback;
      this.nmtCompletionCallback = null;
      cb?.(packId);
    }
    return status;
  }

  async cancelNmtPackDownload(packId: LocalNmtPackId): Promise<LocalNmtModelsStatus> {
    this.nmtCompletionCallback = null;
    const status = await api.manageLocalNmtModel("cancel", packId);
    this.applyNmtStatus(status);
    return status;
  }

  async deleteNmtPack(packId: LocalNmtPackId): Promise<LocalNmtModelsStatus> {
    const status = await api.manageLocalNmtModel("delete", packId);
    this.applyNmtStatus(status);
    return status;
  }

  setDownloadedOcrPacks(packs: string[], activeEngine: string) {
    this.downloadedOcrPacks = [...packs];
    this.activeOcrEngine = activeEngine;
  }

  async refreshCapabilities(): Promise<AiCapabilitiesView | null> {
    try {
      const caps = await api.getAiTranslationCapabilities();
      this.setCapabilities(caps);
      return caps;
    } catch {
      return null;
    }
  }

  getReadinessIssue(
    overrideSourceLang?: string | null,
    overrideTargetLang?: string | null
  ): AiReadinessIssue | null {
    return getAiEngineReadinessIssue(
      settingsStore.value.aiTranslation,
      settingsStore.value.language,
      this.downloadedNmtPacks,
      overrideSourceLang,
      overrideTargetLang
    );
  }

  private formatReadinessIssue(issue: AiReadinessIssue): string {
    const t = settingsStore.t;
    if (issue.kind === "missing_api_key") {
      return t.aiMissingApiKeyHint;
    }
    if (issue.kind === "missing_local_nmt") {
      return t.aiMissingLocalPackHint(formatLocalNmtPackLabel(issue.missingPackId));
    }
    return t.aiLocalSlmEndpointLabel;
  }

  private touchLru(key: string) {
    const idx = this.lruKeys.indexOf(key);
    if (idx >= 0) this.lruKeys.splice(idx, 1);
    this.lruKeys.push(key);
    if (this.lruKeys.length > MAX_IN_MEMORY_PAGES) {
      const evicted = this.lruKeys.splice(0, this.lruKeys.length - MAX_IN_MEMORY_PAGES);
      for (const k of evicted) {
        delete this.pages[k];
      }
    }
  }

  getEntry(pageKey: string): PageTranslateEntry | undefined {
    return this.pages[pageKey];
  }

  private clearPendingScheduler() {
    if (this.prefetchTimer !== null) {
      clearTimeout(this.prefetchTimer);
      this.prefetchTimer = null;
    }
    this.pendingQueue = [];
  }

  private resetStaleLoadingEntries(chapterUrl?: string) {
    const prefix = chapterUrl ? `${chapterUrl}:` : null;
    for (const [key, entry] of Object.entries(this.pages)) {
      if (prefix && !key.startsWith(prefix)) continue;
      if (entry.status === "loading") {
        if (entry.render) {
          this.pages[key] = { status: "ready", render: entry.render, error: null };
        } else {
          delete this.pages[key];
        }
      }
    }
  }

  private cancelInFlightChapter(chapterUrl: string) {
    this.generation += 1;
    this.activeCount = 0;
    this.activeMinPageIndex = null;
    this.activeMaxPageIndex = null;
    this.activeTaskChapterUrl = "";
    this.resetStaleLoadingEntries(chapterUrl);
    void api.cancelAiTranslationJobs(chapterUrl).catch(() => {});
  }

  setEnabled(next: boolean, chapterUrl?: string) {
    this.enabled = next;
    this.pauseUntil = 0;
    if (!next) {
      this.peekOriginal = false;
      this.clearPendingScheduler();
      this.cancelInFlightChapter(chapterUrl ?? (this.activeChapterUrl || ""));
    }
  }

  togglePeekOriginal() {
    this.peekOriginal = !this.peekOriginal;
  }

  resetForReaderExit() {
    this.enabled = false;
    this.peekOriginal = false;
    this.activeChapterUrl = "";
    this.clearPendingScheduler();
    this.pauseUntil = 0;
    this.generation += 1;
    this.activeCount = 0;
    this.activeMinPageIndex = null;
    this.activeMaxPageIndex = null;
    this.activeTaskChapterUrl = "";
    this.lruKeys = [];
    this.pages = {};
    void api.cancelAiTranslationJobs(null).catch(() => {});
  }

  invalidateChapterCache(chapterUrl?: string) {
    this.clearPendingScheduler();
    this.pauseUntil = 0;
    this.generation += 1;
    this.activeCount = 0;
    this.activeMinPageIndex = null;
    this.activeMaxPageIndex = null;
    this.activeTaskChapterUrl = "";
    if (!chapterUrl) {
      this.pages = {};
      this.lruKeys = [];
      void api.cancelAiTranslationJobs(null).catch(() => {});
      return;
    }
    const prefix = `${chapterUrl}:`;
    for (const k of Object.keys(this.pages)) {
      if (k.startsWith(prefix)) {
        delete this.pages[k];
      }
    }
    this.lruKeys = this.lruKeys.filter((k) => !k.startsWith(prefix));
    void api.cancelAiTranslationJobs(chapterUrl).catch(() => {});
  }

  private async executeBatchJob(job: QueuedTranslateBatch): Promise<void> {
    if (job.items.length === 0) return;
    const readinessIssue = this.getReadinessIssue();
    if (readinessIssue) {
      const msg = this.formatReadinessIssue(readinessIssue);
      const now = Date.now();
      if (now - this.lastErrorToastAt > 3000) {
        this.lastErrorToastAt = now;
        toasts.push(msg, "error", 3200);
      }
      for (const item of job.items) {
        const key = `${job.chapterUrl}:${item.pageIndex}`;
        this.pages[key] = { status: "error", render: null, error: msg };
      }
      return;
    }

    const gen = this.generation;
    this.activeChapterUrl = job.chapterUrl;
    for (const item of job.items) {
      const key = `${job.chapterUrl}:${item.pageIndex}`;
      const existing = untrack(() => this.pages[key]);
      this.pages[key] = {
        status: "loading",
        render: existing?.render ?? null,
        error: null,
      };
    }

    try {
      const renders =
        job.items.length === 1
          ? [
              await api.translateMangaPage(
                job.mangaId,
                job.chapterUrl,
                job.items[0].pageToken,
                job.forceRefresh
              ),
            ]
          : await api.translateMangaPagesBatch(
              job.mangaId,
              job.chapterUrl,
              job.items.map((it) => it.pageToken),
              job.forceRefresh
            );
      if (gen !== this.generation || !this.enabled) return;
      for (let i = 0; i < job.items.length; i += 1) {
        const item = job.items[i];
        const res = renders[i] ?? null;
        const key = `${job.chapterUrl}:${item.pageIndex}`;
        if (res) {
          this.pages[key] = { status: "ready", render: res, error: null };
          this.touchLru(key);
        } else {
          delete this.pages[key];
        }
      }
    } catch (err) {
      if (gen !== this.generation || !this.enabled) return;
      if (isAiRateLimitError(err) || isAiFatalAccountOrConfigError(err)) {
        this.pauseUntil = Date.now() + AI_RATE_LIMIT_COOLDOWN_MS;
        this.clearPendingScheduler();
      }
      const msg = formatAppError(err, settingsStore.value.language).detail;
      const now = Date.now();
      if (
        !msg.includes("SAME_SOURCE_TARGET") &&
        !msg.includes("CANCELLED") &&
        now - this.lastErrorToastAt > 3000
      ) {
        this.lastErrorToastAt = now;
        toasts.push(msg, "error", 3200);
      }
      for (const item of job.items) {
        const key = `${job.chapterUrl}:${item.pageIndex}`;
        this.pages[key] = { status: "error", render: null, error: msg };
      }
    }
  }

  private pumpQueue() {
    if (!this.enabled || this.activeCount >= 1) return;
    if (Date.now() < this.pauseUntil) {
      this.pendingQueue = [];
      return;
    }
    while (this.pendingQueue.length > 0 && this.activeCount < 1) {
      const next = this.pendingQueue.shift();
      if (!next) break;
      const filteredItems = next.forceRefresh
        ? next.items
        : next.items.filter((it) => {
            const key = `${next.chapterUrl}:${it.pageIndex}`;
            const entry = untrack(() => this.pages[key]);
            return entry?.status !== "ready" && entry?.status !== "loading";
          });
      if (filteredItems.length === 0) continue;

      const gen = this.generation;
      this.activeCount = 1;
      this.activeMinPageIndex = filteredItems[0].pageIndex;
      this.activeMaxPageIndex = filteredItems[filteredItems.length - 1].pageIndex;
      this.activeTaskChapterUrl = next.chapterUrl;
      void this.executeBatchJob({ ...next, items: filteredItems }).finally(() => {
        if (gen === this.generation) {
          this.activeCount = 0;
          this.activeMinPageIndex = null;
          this.activeMaxPageIndex = null;
          this.activeTaskChapterUrl = "";
          this.pumpQueue();
        }
      });
    }
  }

  requestTranslateNow(
    mangaId: number,
    chapterUrl: string,
    images: string[],
    focusedIdx: number,
    forceRefresh = false
  ) {
    if (!this.enabled || images.length === 0) return;
    if (this.getReadinessIssue()) {
      const tok = images[focusedIdx];
      if (tok) {
        void this.executeBatchJob({
          mangaId,
          chapterUrl,
          items: [{ pageIndex: focusedIdx, pageToken: tok }],
          forceRefresh,
        });
      }
      return;
    }
    untrack(() => {
      this.pauseUntil = 0;
      this.clearPendingScheduler();
      if (this.activeCount > 0) {
        this.cancelInFlightChapter(chapterUrl);
      }
      const engine = settingsStore.value.aiTranslation.engine;
      if (forceRefresh) {
        const tok = images[focusedIdx];
        if (!tok) return;
        this.pendingQueue.push({
          mangaId,
          chapterUrl,
          items: [{ pageIndex: focusedIdx, pageToken: tok }],
          forceRefresh: true,
        });
        this.pumpQueue();
        return;
      }
      this.enqueueForWindow(mangaId, chapterUrl, images, focusedIdx, engine);
    });
  }

  private enqueueForWindow(
    mangaId: number,
    chapterUrl: string,
    images: string[],
    focusedIdx: number,
    engine = settingsStore.value.aiTranslation.engine
  ) {
    if (!this.enabled || images.length === 0) return;
    if (this.getReadinessIssue()) return;
    if (Date.now() < this.pauseUntil) return;
    untrack(() => {
      const isDoneOrBusy = (idx: number) => {
        const key = `${chapterUrl}:${idx}`;
        const entry = this.pages[key];
        return entry?.status === "ready" || entry?.status === "loading";
      };

      if (shouldBatchTranslatePages(engine)) {
        const batchIndices = computeAiBatchPageIndices(
          focusedIdx,
          images.length,
          AI_BATCH_PAGE_SIZE,
          isDoneOrBusy
        );
        const batchItems = batchIndices
          .map((idx) => ({ pageIndex: idx, pageToken: images[idx] ?? "" }))
          .filter((it) => Boolean(it.pageToken));
        this.pendingQueue = [];
        if (batchItems.length > 0) {
          this.pendingQueue.push({
            mangaId,
            chapterUrl,
            items: batchItems,
            forceRefresh: false,
          });
        }
        this.pumpQueue();
        return;
      }

      const targets = computeAiPrefetchTargets(focusedIdx, images.length, 1);
      this.pendingQueue = [];
      for (const idx of targets) {
        if (isDoneOrBusy(idx)) continue;
        const tok = images[idx];
        if (!tok) continue;
        this.pendingQueue.push({
          mangaId,
          chapterUrl,
          items: [{ pageIndex: idx, pageToken: tok }],
          forceRefresh: false,
        });
      }
      this.pumpQueue();
    });
  }

  prefetchWindow(
    mangaId: number,
    chapterUrl: string,
    images: string[],
    focusedIdx: number,
    immediate = false
  ) {
    if (!this.enabled || images.length === 0) return;
    if (this.getReadinessIssue()) return;
    untrack(() => {
      if (this.prefetchTimer !== null) {
        clearTimeout(this.prefetchTimer);
        this.prefetchTimer = null;
      }
      const engine = settingsStore.value.aiTranslation.engine;
      const maxDist = shouldBatchTranslatePages(engine) ? AI_BATCH_PAGE_SIZE : 1;
      const inActiveSpan =
        this.activeMinPageIndex !== null &&
        this.activeMaxPageIndex !== null &&
        focusedIdx >= this.activeMinPageIndex &&
        focusedIdx <= this.activeMaxPageIndex;
      if (
        this.activeCount > 0 &&
        this.activeTaskChapterUrl === chapterUrl &&
        !inActiveSpan &&
        shouldCancelStaleAiInFlight(this.activeMinPageIndex, focusedIdx, maxDist)
      ) {
        this.cancelInFlightChapter(chapterUrl);
      }
      if (immediate) {
        this.enqueueForWindow(mangaId, chapterUrl, images, focusedIdx, engine);
        return;
      }
      this.prefetchTimer = setTimeout(() => {
        this.prefetchTimer = null;
        this.enqueueForWindow(mangaId, chapterUrl, images, focusedIdx, engine);
      }, AI_SCROLL_SETTLE_DEBOUNCE_MS);
    });
  }
}

export const aiTranslateStore = new AiTranslateStore();
