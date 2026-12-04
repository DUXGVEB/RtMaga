import type { PageAiResultView, TranslationEngine } from "./types";

export function shouldTriggerOfflineNmtPrompt(
  _engine: TranslationEngine,
  _missingPacks: unknown[] | null | undefined
): boolean {
  // v4.1.0 Dual-Engine (gg_translate & ai_local) NEVER requires legacy OPUS-MT language packs.
  return false;
}

export type AiJobPriority = 0 | 1 | 2;

export interface AiScheduledJob {
  cacheKey: string;
  pageToken: string;
  pageIndex: number;
  chapterId: string;
  priority: AiJobPriority;
  generation: number;
  seq: number;
  controller: AbortController;
  aborted: boolean;
  waiters: Array<(result: PageAiResultView | null) => void>;
  run: (signal: AbortSignal) => Promise<PageAiResultView | null>;
}

export interface AiSchedulerOptions {
  maxConcurrent?: number;
  onWriteCache?: (cacheKey: string, result: PageAiResultView) => void;
  onCancelBackendJobs?: () => Promise<unknown> | void;
  onJobError?: (
    error: unknown,
    job: { cacheKey: string; pageToken: string; pageIndex: number; chapterId: string }
  ) => void;
}

export function isAbortError(err: unknown): boolean {
  if (!err) return false;
  if (err instanceof DOMException && err.name === "AbortError") return true;
  if (err instanceof Error && err.name === "AbortError") return true;
  if (typeof err === "object" && "name" in err && (err as { name?: unknown }).name === "AbortError") {
    return true;
  }
  const msg = err instanceof Error ? err.message : String(err);
  return /\babort(ed)?\b/i.test(msg);
}

/**
 * LIFO Viewport-First Priority Queue for AI page translation & detection.
 *
 * Priority levels:
 * - P0: current_page
 * - P1: current_page + 1
 * - P2: current_page + 2 (bounded prefetch)
 *
 * Within the same priority, jobs are dequeued in LIFO order so the most recent
 * viewport request wins immediately.
 */
export class AiJobScheduler {
  private readonly maxConcurrent: number;
  private readonly onWriteCache?: (cacheKey: string, result: PageAiResultView) => void;
  private readonly onCancelBackendJobs?: () => Promise<unknown> | void;
  private readonly onJobError?: AiSchedulerOptions["onJobError"];

  private queue: AiScheduledJob[] = [];
  private active = new Map<string, AiScheduledJob>();
  private generation = 0;
  private seqCounter = 0;
  private currentChapterId: string | null = null;
  private currentPageIndex = 0;

  constructor(options: AiSchedulerOptions = {}) {
    this.maxConcurrent = Math.max(1, options.maxConcurrent ?? 1);
    this.onWriteCache = options.onWriteCache;
    this.onCancelBackendJobs = options.onCancelBackendJobs;
    this.onJobError = options.onJobError;
  }

  get currentGeneration(): number {
    return this.generation;
  }

  get activeCount(): number {
    return this.active.size;
  }

  get queuedCount(): number {
    return this.queue.length;
  }

  /**
   * Updates the active viewport `(chapterId, pageIndex)` and immediately aborts
   * any queued or in-flight jobs that were skipped (outside `[pageIndex, pageIndex + 2]`
   * or belonging to a different chapter).
   */
  updateViewport(chapterId: string, pageIndex: number): void {
    const chapterChanged = this.currentChapterId !== null && this.currentChapterId !== chapterId;
    const pageJumped = Math.abs(pageIndex - this.currentPageIndex) > 1;
    this.currentChapterId = chapterId;
    this.currentPageIndex = pageIndex;

    let cancelledQueued = false;
    let cancelledActive = false;

    // Abort and remove out-of-window queued jobs; re-compute priority for remaining ones.
    const nextQueue: AiScheduledJob[] = [];
    for (const job of this.queue) {
      const priority = this.computePriority(job.chapterId, job.pageIndex);
      if (priority === null) {
        this.abortJob(job);
        cancelledQueued = true;
      } else {
        job.priority = priority;
        nextQueue.push(job);
      }
    }
    this.queue = nextQueue;

    // Abort out-of-window in-flight jobs.
    for (const job of this.active.values()) {
      const priority = this.computePriority(job.chapterId, job.pageIndex);
      if (priority === null) {
        this.abortJob(job);
        cancelledActive = true;
      } else {
        job.priority = priority;
      }
    }

    if (cancelledQueued || cancelledActive || chapterChanged || pageJumped) {
      this.generation += 1;
      // Only cancel global backend jobs when an actual in-flight backend job was evicted;
      // evicting queued prefetch entries must NOT abort an active in-window P0 job.
      if (cancelledActive && this.onCancelBackendJobs) {
        Promise.resolve(this.onCancelBackendJobs()).catch(() => {});
      }
    }

    this.pump();
  }

  /**
   * Enqueues a page job at P0/P1/P2 based on current viewport (or explicit priority).
   * If an identical `cacheKey` is already queued or active (and not aborted), returns
   * a promise that resolves to `null` or deduplicates cleanly.
   */
  enqueue(params: {
    cacheKey: string;
    pageToken: string;
    pageIndex: number;
    chapterId: string;
    priority?: AiJobPriority;
    run: (signal: AbortSignal) => Promise<PageAiResultView | null>;
  }): Promise<PageAiResultView | null> {
    const priority =
      params.priority ?? this.computePriority(params.chapterId, params.pageIndex) ?? 0;

    // Coalesce with an already-active non-aborted job for the exact same cacheKey.
    const activeJob = this.active.get(params.cacheKey);
    if (activeJob && !activeJob.aborted && !activeJob.controller.signal.aborted) {
      activeJob.priority = Math.min(activeJob.priority, priority) as AiJobPriority;
      return new Promise<PageAiResultView | null>((resolve) => {
        activeJob.waiters.push(resolve);
      });
    }

    // Coalesce with an already-queued non-aborted job: bump priority & LIFO seq without duplicating.
    const existingIdx = this.queue.findIndex((j) => j.cacheKey === params.cacheKey && !j.aborted);
    if (existingIdx !== -1) {
      const existing = this.queue[existingIdx];
      existing.priority = Math.min(existing.priority, priority) as AiJobPriority;
      existing.seq = ++this.seqCounter;
      existing.run = params.run;
      return new Promise<PageAiResultView | null>((resolve) => {
        existing.waiters.push(resolve);
        this.pump();
      });
    }

    return new Promise<PageAiResultView | null>((resolve) => {
      const job: AiScheduledJob = {
        cacheKey: params.cacheKey,
        pageToken: params.pageToken,
        pageIndex: params.pageIndex,
        chapterId: params.chapterId,
        priority,
        generation: this.generation,
        seq: ++this.seqCounter,
        controller: new AbortController(),
        aborted: false,
        waiters: [resolve],
        run: params.run,
      };
      this.queue.push(job);
      this.pump();
    });
  }

  /**
   * Immediately aborts all queued and in-flight jobs and notifies backend.
   */
  cancelAll(): void {
    this.generation += 1;
    for (const job of this.queue) {
      this.abortJob(job);
    }
    this.queue = [];
    for (const job of this.active.values()) {
      this.abortJob(job);
    }
    this.active.clear();
    if (this.onCancelBackendJobs) {
      Promise.resolve(this.onCancelBackendJobs()).catch(() => {});
    }
  }

  private computePriority(chapterId: string, pageIndex: number): AiJobPriority | null {
    if (this.currentChapterId !== null && chapterId !== this.currentChapterId) {
      return null;
    }
    const delta = pageIndex - this.currentPageIndex;
    if (delta === 0) return 0;
    if (delta === 1) return 1;
    if (delta === 2) return 2;
    return null;
  }

  private settleJob(job: AiScheduledJob, result: PageAiResultView | null): void {
    const waiters = job.waiters.splice(0, job.waiters.length);
    for (const resolve of waiters) {
      resolve(result);
    }
  }

  private abortJob(job: AiScheduledJob): void {
    if (job.aborted) return;
    job.aborted = true;
    try {
      job.controller.abort();
    } catch {
      // Ignore abort errors
    }
    this.settleJob(job, null);
  }

  private pickNextJob(): AiScheduledJob | undefined {
    if (this.queue.length === 0) return undefined;
    // Sort by priority ASC (P0 < P1 < P2), then seq DESC (LIFO within same priority).
    let bestIdx = 0;
    for (let i = 1; i < this.queue.length; i++) {
      const candidate = this.queue[i];
      const best = this.queue[bestIdx];
      if (
        candidate.priority < best.priority ||
        (candidate.priority === best.priority && candidate.seq > best.seq)
      ) {
        bestIdx = i;
      }
    }
    return this.queue.splice(bestIdx, 1)[0];
  }

  private pump(): void {
    while (this.active.size < this.maxConcurrent && this.queue.length > 0) {
      const job = this.pickNextJob();
      if (!job) break;
      if (job.aborted || job.controller.signal.aborted) {
        this.settleJob(job, null);
        continue;
      }
      this.active.set(job.cacheKey, job);
      void this.executeJob(job);
    }
  }

  private async executeJob(job: AiScheduledJob): Promise<void> {
    try {
      const result = await job.run(job.controller.signal);

      // Strict Cache Integrity Guard:
      // Any aborted/cancelled job MUST NEVER be written to frontend/Tier-3 cache.
      if (
        job.aborted ||
        job.controller.signal.aborted ||
        !result ||
        result.aborted ||
        result.cancelled
      ) {
        job.aborted = true;
        this.settleJob(job, null);
        return;
      }

      if (this.onWriteCache) {
        this.onWriteCache(job.cacheKey, result);
      }
      this.settleJob(job, result);
    } catch (err) {
      if (job.aborted || job.controller.signal.aborted || isAbortError(err)) {
        job.aborted = true;
        this.settleJob(job, null);
        return;
      }
      if (this.onJobError) {
        this.onJobError(err, {
          cacheKey: job.cacheKey,
          pageToken: job.pageToken,
          pageIndex: job.pageIndex,
          chapterId: job.chapterId,
        });
      }
      const message = err instanceof Error ? err.message : String(err);
      this.settleJob(job, {
        pageKey: job.pageToken,
        tierUsed: "lite",
        targetLang: "",
        detectOnly: false,
        fromCache: false,
        cancelled: false,
        aborted: false,
        elapsedMs: 0,
        imageWidth: 0,
        imageHeight: 0,
        regions: [],
        error: message || "AI job failed",
      });
    } finally {
      const current = this.active.get(job.cacheKey);
      if (current === job) {
        this.active.delete(job.cacheKey);
      }
      this.pump();
    }
  }
}
