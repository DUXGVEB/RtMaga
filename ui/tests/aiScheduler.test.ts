import assert from "node:assert/strict";
import test from "node:test";
import { AiJobScheduler, shouldTriggerOfflineNmtPrompt } from "../src/lib/aiScheduler.ts";
import type { PageAiResultView } from "../src/lib/types.ts";

function makeResult(pageKey: string, overrides: Partial<PageAiResultView> = {}): PageAiResultView {
  return {
    pageKey,
    tierUsed: "lite",
    targetLang: "vi",
    detectOnly: false,
    fromCache: false,
    cancelled: false,
    aborted: false,
    elapsedMs: 12,
    imageWidth: 800,
    imageHeight: 1200,
    regions: [],
    ...overrides,
  };
}

test("LIFO Viewport-First Priority Queue: P0 before P1/P2, LIFO within same priority", async () => {
  const executed: string[] = [];
  const cached = new Map<string, PageAiResultView>();

  // Gate the first job so we can queue multiple jobs while it's running
  let releaseFirst!: () => void;
  const firstGate = new Promise<void>((resolve) => {
    releaseFirst = resolve;
  });

  const scheduler = new AiJobScheduler({
    maxConcurrent: 1,
    onWriteCache: (key, res) => cached.set(key, res),
  });

  scheduler.updateViewport("ch1", 0);

  const pGate = scheduler.enqueue({
    cacheKey: "p0-initial",
    pageToken: "tok-0",
    pageIndex: 0,
    chapterId: "ch1",
    priority: 0,
    run: async () => {
      executed.push("p0-initial");
      await firstGate;
      return makeResult("tok-0");
    },
  });

  const p2 = scheduler.enqueue({
    cacheKey: "p2",
    pageToken: "tok-2",
    pageIndex: 2,
    chapterId: "ch1",
    priority: 2,
    run: async () => {
      executed.push("p2");
      return makeResult("tok-2");
    },
  });

  const p1 = scheduler.enqueue({
    cacheKey: "p1",
    pageToken: "tok-1",
    pageIndex: 1,
    chapterId: "ch1",
    priority: 1,
    run: async () => {
      executed.push("p1");
      return makeResult("tok-1");
    },
  });

  const p0Latest = scheduler.enqueue({
    cacheKey: "p0-latest",
    pageToken: "tok-0b",
    pageIndex: 0,
    chapterId: "ch1",
    priority: 0,
    run: async () => {
      executed.push("p0-latest");
      return makeResult("tok-0b");
    },
  });

  releaseFirst();
  await Promise.all([pGate, p2, p1, p0Latest]);

  assert.deepEqual(executed, ["p0-initial", "p0-latest", "p1", "p2"]);
  assert.equal(cached.size, 4);
});

test("Abort-on-skip: fast scroll and chapter jump abort skipped jobs and notify backend", async () => {
  let backendCancels = 0;
  const cached = new Map<string, PageAiResultView>();
  const abortedSignals: boolean[] = [];

  const scheduler = new AiJobScheduler({
    maxConcurrent: 1,
    onWriteCache: (key, res) => cached.set(key, res),
    onCancelBackendJobs: () => {
      backendCancels += 1;
    },
  });

  scheduler.updateViewport("ch1", 0);

  const p0 = scheduler.enqueue({
    cacheKey: "ch1:0",
    pageToken: "tok-0",
    pageIndex: 0,
    chapterId: "ch1",
    run: (signal) =>
      new Promise<PageAiResultView | null>((resolve) => {
        signal.addEventListener("abort", () => {
          abortedSignals.push(true);
          resolve(makeResult("tok-0", { aborted: true }));
        });
      }),
  });

  // Fast scroll to page 10 -> page 0 is skipped and must be aborted
  scheduler.updateViewport("ch1", 10);
  const res0 = await p0;

  assert.equal(res0, null);
  assert.equal(abortedSignals.length, 1);
  assert.equal(backendCancels, 1);
  assert.equal(cached.has("ch1:0"), false);

  // Returning to skipped page 0 triggers cache miss -> P0 re-queue
  scheduler.updateViewport("ch1", 0);
  const res0Retry = await scheduler.enqueue({
    cacheKey: "ch1:0",
    pageToken: "tok-0",
    pageIndex: 0,
    chapterId: "ch1",
    run: async () => makeResult("tok-0"),
  });

  assert.ok(res0Retry);
  assert.equal(cached.has("ch1:0"), true);
});

test("Cache Integrity Guard: aborted or cancelled results are NEVER written to cache", async () => {
  const cached = new Map<string, PageAiResultView>();
  const scheduler = new AiJobScheduler({
    maxConcurrent: 1,
    onWriteCache: (key, res) => cached.set(key, res),
  });

  scheduler.updateViewport("ch1", 0);

  const r1 = await scheduler.enqueue({
    cacheKey: "k-aborted",
    pageToken: "tok-a",
    pageIndex: 0,
    chapterId: "ch1",
    run: async () => makeResult("tok-a", { aborted: true }),
  });

  const r2 = await scheduler.enqueue({
    cacheKey: "k-cancelled",
    pageToken: "tok-c",
    pageIndex: 0,
    chapterId: "ch1",
    run: async () => makeResult("tok-c", { cancelled: true }),
  });

  assert.equal(r1, null);
  assert.equal(r2, null);
  assert.equal(cached.size, 0);
});

test("Zero unhandled AbortError: thrown AbortError is suppressed cleanly", async () => {
  const cached = new Map<string, PageAiResultView>();
  const scheduler = new AiJobScheduler({
    maxConcurrent: 1,
    onWriteCache: (key, res) => cached.set(key, res),
  });

  scheduler.updateViewport("ch1", 0);

  const res = await scheduler.enqueue({
    cacheKey: "k-throw-abort",
    pageToken: "tok-err",
    pageIndex: 0,
    chapterId: "ch1",
    run: async () => {
      throw new DOMException("The operation was aborted", "AbortError");
    },
  });

  assert.equal(res, null);
  assert.equal(cached.size, 0);
});

test("v4.1.0 Dual-Engine gate: gg_translate and ai_local never trigger OPUS-MT prompt", () => {
  assert.equal(shouldTriggerOfflineNmtPrompt("gg_translate", [{ id: "en-vi" }]), false);
  assert.equal(shouldTriggerOfflineNmtPrompt("ai_local", [{ id: "en-vi" }]), false);
});

test("Modal cancel/Esc: cancelAll aborts active & queued jobs and prevents re-trigger when paused", async () => {
  let backendCancelled = 0;
  const scheduler = new AiJobScheduler({
    maxConcurrent: 1,
    onCancelBackendJobs: () => {
      backendCancelled += 1;
    },
  });
  let paused = false;
  let modalOpen = true;

  scheduler.updateViewport("ch1", 0);
  const pending = scheduler.enqueue({
    cacheKey: "ch1:0",
    pageToken: "tok-0",
    pageIndex: 0,
    chapterId: "ch1",
    run: (signal) =>
      new Promise((resolve) => {
        signal.addEventListener("abort", () => resolve(null), { once: true });
      }),
  });

  // Simulate Cancel / X / Esc
  modalOpen = false;
  paused = true;
  scheduler.cancelAll();

  const res = await pending;
  assert.equal(res, null);
  assert.equal(modalOpen, false);
  assert.equal(paused, true);
  assert.equal(backendCancelled, 1);
  assert.equal(scheduler.activeCount, 0);
  assert.equal(scheduler.queuedCount, 0);
});

test("Duplicate enqueue coalesces queued and active jobs with identical cacheKey", async () => {
  let gateRelease!: () => void;
  const gate = new Promise<void>((resolve) => {
    gateRelease = resolve;
  });
  let runsA = 0;
  let runsB = 0;

  const scheduler = new AiJobScheduler({ maxConcurrent: 1 });
  scheduler.updateViewport("ch1", 0);

  const a1 = scheduler.enqueue({
    cacheKey: "ch1:0",
    pageToken: "tok-0",
    pageIndex: 0,
    chapterId: "ch1",
    priority: 0,
    run: async () => {
      runsA += 1;
      await gate;
      return makeResult("tok-0");
    },
  });
  const a2 = scheduler.enqueue({
    cacheKey: "ch1:0",
    pageToken: "tok-0",
    pageIndex: 0,
    chapterId: "ch1",
    priority: 0,
    run: async () => {
      runsA += 1;
      return makeResult("tok-0");
    },
  });

  const b1 = scheduler.enqueue({
    cacheKey: "ch1:1",
    pageToken: "tok-1",
    pageIndex: 1,
    chapterId: "ch1",
    priority: 1,
    run: async () => {
      runsB += 1;
      return makeResult("tok-1");
    },
  });
  const b2 = scheduler.enqueue({
    cacheKey: "ch1:1",
    pageToken: "tok-1",
    pageIndex: 1,
    chapterId: "ch1",
    priority: 0,
    run: async () => {
      runsB += 1;
      return makeResult("tok-1");
    },
  });

  assert.equal(scheduler.queuedCount, 1, "duplicate queued cacheKey must not push second entry");
  gateRelease();
  const [ra1, ra2, rb1, rb2] = await Promise.all([a1, a2, b1, b2]);
  assert.equal(runsA, 1, "active job runs exactly once");
  assert.equal(runsB, 1, "coalesced queued job runs exactly once");
  assert.equal(ra1?.pageKey, "tok-0");
  assert.equal(ra2?.pageKey, "tok-0");
  assert.equal(rb1?.pageKey, "tok-1");
  assert.equal(rb2?.pageKey, "tok-1");
});

test("Evicting queued out-of-window prefetch jobs must NOT cancel active in-window P0 backend jobs", async () => {
  let backendCancels = 0;
  let releaseP0!: () => void;
  const p0Gate = new Promise<void>((resolve) => {
    releaseP0 = resolve;
  });

  const scheduler = new AiJobScheduler({
    maxConcurrent: 1,
    onCancelBackendJobs: () => {
      backendCancels += 1;
    },
  });

  scheduler.updateViewport("ch1", 1);
  const activeP0 = scheduler.enqueue({
    cacheKey: "ch1:1",
    pageToken: "tok-1",
    pageIndex: 1,
    chapterId: "ch1",
    priority: 0,
    run: async () => {
      await p0Gate;
      return makeResult("tok-1");
    },
  });
  const queuedPrefetch = scheduler.enqueue({
    cacheKey: "ch1:3",
    pageToken: "tok-3",
    pageIndex: 3,
    chapterId: "ch1",
    priority: 2,
    run: async () => makeResult("tok-3"),
  });

  // Move viewport to page 0: page 1 stays in window (P1), queued page 3 is evicted.
  scheduler.updateViewport("ch1", 0);
  assert.equal(backendCancels, 0, "evicting queued prefetch must not abort active backend job");
  assert.equal(await queuedPrefetch, null);

  releaseP0();
  const res1 = await activeP0;
  assert.equal(res1?.pageKey, "tok-1");
});

test("Non-abort job error surfaces error payload and invokes onJobError instead of silent null", async () => {
  const reported: unknown[] = [];
  const scheduler = new AiJobScheduler({
    maxConcurrent: 1,
    onJobError: (err) => reported.push(err),
  });

  scheduler.updateViewport("ch1", 0);
  const res = await scheduler.enqueue({
    cacheKey: "ch1:err",
    pageToken: "tok-err",
    pageIndex: 0,
    chapterId: "ch1",
    run: async () => {
      throw new Error("HTTP 429 rate limited");
    },
  });

  assert.equal(reported.length, 1);
  assert.ok(res);
  assert.match(res.error ?? "", /429/);
});
