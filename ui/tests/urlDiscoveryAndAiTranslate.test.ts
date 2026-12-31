import assert from "node:assert/strict";
import test from "node:test";
import {
  AI_BATCH_PAGE_SIZE,
  AI_OFFLINE_NMT_PACKS,
  AI_PROVIDER_PRESETS,
  AI_RAM_ADVISORY_DELAY_MS,
  assessLocalNmtDeviceFit,
  computeAiBatchPageIndices,
  computeAiPrefetchTargets,
  computeSafeCanvasSize,
  filterUrlSuggestions,
  fitMeasuredBubbleText,
  formatAiTranslateInternalError,
  formatBytesCompact,
  formatLocalNmtPackLabel,
  getAiEngineReadinessIssue,
  hitTestBubbleLayer,
  isAiFatalAccountOrConfigError,
  isAiRateLimitError,
  normalizeLocalNmtPackId,
  projectBubbleLayer,
  shouldBatchTranslatePages,
  shouldCancelStaleAiInFlight,
  shouldPromptAiRamExit,
  sortUrlSuggestions,
} from "../src/lib/aiTranslateHelpers.ts";
import { buildReadingProgressDedupeKey } from "../src/lib/readingNotificationHelpers.ts";
import type { PageRenderJson, UrlSuggestionView } from "../src/lib/types.ts";

function sampleSuggestion(overrides: Partial<UrlSuggestionView>): UrlSuggestionView {
  return {
    url: "https://example.test/series/a",
    canonicalUrl: "https://example.test/series/a",
    title: "Star Chronicles",
    host: "example.test",
    sourceName: "Example",
    coverToken: null,
    chapterCount: 100,
    effectiveChapters: 100,
    chapterCountEstimated: false,
    latestChapterLabel: "Ch. 100",
    canvasStatus: "non_canvas",
    titleScore: 0.95,
    probeState: "verified",
    probeLatencyMs: 50,
    alreadyInLibrary: false,
    libraryMangaId: null,
    ...overrides,
  };
}

test("sortUrlSuggestions prioritizes chapter count before non-canvas tie-breaker", () => {
  const highCanvas = sampleSuggestion({
    canonicalUrl: "https://c.example.test/star",
    effectiveChapters: 180,
    chapterCount: 180,
    canvasStatus: "canvas_confirmed",
  });
  const midDirect = sampleSuggestion({
    canonicalUrl: "https://a.example.test/star",
    effectiveChapters: 120,
    chapterCount: 120,
    canvasStatus: "non_canvas",
  });
  const midCanvas = sampleSuggestion({
    canonicalUrl: "https://b.example.test/star",
    effectiveChapters: 120,
    chapterCount: 120,
    canvasStatus: "canvas_confirmed",
  });

  const ranked = sortUrlSuggestions([midCanvas, midDirect, highCanvas]);
  assert.deepEqual(
    ranked.map((x) => x.canonicalUrl),
    [
      "https://c.example.test/star",
      "https://a.example.test/star",
      "https://b.example.test/star",
    ]
  );

  const nonCanvasOnly = filterUrlSuggestions([midCanvas, midDirect, highCanvas], true);
  assert.deepEqual(
    nonCanvasOnly.map((x) => x.canonicalUrl),
    ["https://a.example.test/star"]
  );
});

test("projectBubbleLayer and hitTestBubbleLayer project and hit-test bubble rectangles accurately", () => {
  const render: PageRenderJson = {
    v: 1,
    pageHash: "abc123",
    engine: "google_translate",
    srcLang: "ja",
    targetLang: "vi",
    w: 1000,
    h: 1400,
    partial: false,
    fallbackUsed: false,
    layers: [
      {
        id: 1,
        mask: { x: 0.1, y: 0.2, w: 0.3, h: 0.2, rx: 0.02, fill: "#FFFFFF", feather: 2 },
        textBox: { x: 0.12, y: 0.22, w: 0.26, h: 0.16 },
        lines: ["Này!", "Đợi đã!"],
        fontPx: 20,
        lineHeight: 1.2,
        align: "center",
        color: "#111111",
        stroke: "#FFFFFF",
        strokePx: 2,
        original: "おい！待てよ！",
        translated: "Này! Đợi đã!",
      },
    ],
  };

  const proj = projectBubbleLayer(render.layers[0], render, 500, 700);
  assert.equal(proj.maskX, 50);
  assert.equal(proj.maskY, 140);
  assert.equal(proj.maskW, 150);
  assert.equal(proj.maskH, 140);
  assert.equal(proj.fontPx, 10);

  const lowResRender = { ...render, w: 720, h: 1024 };
  const projLowRes = projectBubbleLayer(render.layers[0], lowResRender, 500, 711);
  assert.equal(projLowRes.fontPx, 10);

  assert.equal(hitTestBubbleLayer(render, 0.2, 0.3)?.id, 1);
  assert.equal(hitTestBubbleLayer(render, 0.9, 0.9), null);
});

test("fitMeasuredBubbleText shrinks font to prevent overflow and avoids mid-word splits", () => {
  const measure = (txt: string, px: number) => txt.length * px * 0.62;
  const fitted = fitMeasuredBubbleText(
    ["Mùa xuân là mùa của tình yêu đích thực"],
    "Mùa xuân là mùa của tình yêu đích thực",
    90,
    70,
    22,
    1.22,
    measure
  );
  assert.ok(fitted.lines.length >= 2, "long line must wrap cleanly");
  for (const line of fitted.lines) {
    assert.ok(
      measure(line, fitted.fontPx) <= 90 * 0.97,
      `line "${line}" overflows box width at ${fitted.fontPx}px`
    );
  }
  assert.ok(
    fitted.lines.length * fitted.lineHeightPx <= 70 * 0.97,
    "wrapped lines must stay inside box height"
  );
  assert.ok(
    fitted.lines.join(" ") === "Mùa xuân là mùa của tình yêu đích thực",
    "words must remain intact without mid-word breaks"
  );
});

test("getAiEngineReadinessIssue blocks empty cloud keys, missing local NMT packs, and empty local SLM", () => {
  const base = {
    engine: "gemini" as const,
    sourceLang: "ja",
    targetLang: "vi",
    geminiApiKey: null,
    groqApiKey: "   ",
    openrouterApiKey: "or-valid-key",
    localSlmEndpoint: null,
  };

  assert.deepEqual(getAiEngineReadinessIssue(base, "vi", []), {
    kind: "missing_api_key",
    engine: "gemini",
  });
  assert.deepEqual(getAiEngineReadinessIssue({ ...base, engine: "groq" }, "vi", []), {
    kind: "missing_api_key",
    engine: "groq",
  });
  assert.equal(getAiEngineReadinessIssue({ ...base, engine: "openrouter" }, "vi", []), null);
  assert.equal(getAiEngineReadinessIssue({ ...base, engine: "google_translate" }, "vi", []), null);
  assert.deepEqual(getAiEngineReadinessIssue({ ...base, engine: "local_slm" }, "vi", []), {
    kind: "missing_local_slm",
  });
  assert.deepEqual(getAiEngineReadinessIssue({ ...base, engine: "local_nmt" }, "vi", []), {
    kind: "missing_local_nmt",
    missingPackId: "mlkit_fast",
  });
  assert.deepEqual(
    getAiEngineReadinessIssue(
      { ...base, engine: "local_nmt", localNmtModel: "hymt3_18b" },
      "vi",
      ["mlkit_fast"]
    ),
    {
      kind: "missing_local_nmt",
      missingPackId: "hymt3_18b",
    }
  );
  assert.equal(
    getAiEngineReadinessIssue(
      { ...base, engine: "local_nmt", localNmtModel: "qwen3_06b" },
      "vi",
      ["qwen3_06b"]
    ),
    null
  );
  assert.equal(
    getAiEngineReadinessIssue(
      { ...base, engine: "local_nmt", localNmtModel: "hymt3_18b", sourceLang: "zh-TW", targetLang: "" },
      "vi",
      ["hymt3_18b"]
    ),
    null
  );
});

test("AI_OFFLINE_NMT_PACKS exposes NMT Fast, Qwen3-0.6B, and Hy-MT3-1.8B with recommended device fit checks", () => {
  assert.deepEqual(
    AI_OFFLINE_NMT_PACKS.map((p) => p.id),
    ["mlkit_fast", "qwen3_06b", "hymt3_18b"]
  );
  const [packFast, pack06b, pack18b] = AI_OFFLINE_NMT_PACKS;
  assert.equal(packFast.recommendedRamGb, 3);
  assert.equal(pack06b.recommendedRamGb, 4);
  assert.equal(pack18b.recommendedRamGb, 6);
  assert.equal(normalizeLocalNmtPackId("mlkit_fast"), "mlkit_fast");
  assert.equal(normalizeLocalNmtPackId("Qwen3-0.6B"), "qwen3_06b");
  assert.equal(normalizeLocalNmtPackId("qwen35_08b"), "qwen3_06b");
  assert.equal(normalizeLocalNmtPackId("Hy-MT3-1.8B"), "hymt3_18b");
  assert.equal(normalizeLocalNmtPackId("qwen35_2b"), "hymt3_18b");
  assert.equal(normalizeLocalNmtPackId("unknown"), "mlkit_fast");
  assert.equal(formatLocalNmtPackLabel("mlkit_fast"), "NMT Fast");
  assert.equal(formatLocalNmtPackLabel("qwen3_06b"), "Qwen3-0.6B");
  assert.equal(formatLocalNmtPackLabel("hymt3_18b"), "Hy-MT3-1.8B");

  assert.equal(assessLocalNmtDeviceFit(packFast, 3072, 1000, false), "good");
  assert.equal(assessLocalNmtDeviceFit(packFast, 1536, 1000, false), "low_ram");
  assert.equal(assessLocalNmtDeviceFit(packFast, 3072, 200, false), "low_storage");
  assert.equal(assessLocalNmtDeviceFit(pack06b, 0, 0, false), "unknown");
  assert.equal(assessLocalNmtDeviceFit(pack06b, 3072, 2000, false), "low_ram");
  assert.equal(assessLocalNmtDeviceFit(pack06b, 4096, 500, false), "low_storage");
  assert.equal(assessLocalNmtDeviceFit(pack06b, 4096, 500, true), "good");
  assert.equal(assessLocalNmtDeviceFit(pack18b, 4096, 10000, false), "low_ram");
  assert.equal(assessLocalNmtDeviceFit(pack18b, 6144, 10000, false), "good");
  assert.equal(formatBytesCompact(0), "0 MB");
  assert.equal(formatBytesCompact(512_000_000), "512 MB");
  assert.equal(formatBytesCompact(2_119_843_840), "2.12 GB");
});

test("computeSafeCanvasSize caps edge length and pixel budget on high-DPR tall strips", () => {
  const normal = computeSafeCanvasSize(400, 600, 2);
  assert.equal(normal.width, 800);
  assert.equal(normal.height, 1200);

  const tallStrip = computeSafeCanvasSize(1080, 6000, 3);
  assert.ok(tallStrip.height <= 2048, `height ${tallStrip.height} exceeds 2048 cap`);
  assert.ok(
    tallStrip.width * tallStrip.height <= 4_000_000,
    "pixel budget must stay <= 4M pixels"
  );
});

test("AI_PROVIDER_PRESETS uses active OpenRouter Qwen model instead of retired qwen-2.5-7b-instruct", () => {
  const ids = AI_PROVIDER_PRESETS.openrouter.map((p) => p.id);
  assert.ok(!ids.includes("qwen/qwen-2.5-7b-instruct"));
  assert.ok(ids.includes("qwen/qwen3-32b"));
});

test("formatAiTranslateInternalError separates empty key, 401 rejected key, 402 credits, 403 forbidden, 404 model, and network", () => {
  const labels = {
    apiKeyTitle: "API Key",
    translateTitle: "AI Translate",
    missingApiKey: "Missing key (not sent)",
    invalidApiKey: "Invalid key",
    providerForbidden: "Forbidden by provider",
    insufficientCredits: "Out of credits",
    modelNotFound: "Model unavailable",
    rateLimited: "Rate limited",
    networkError: "Translation network error",
  };

  const empty = formatAiTranslateInternalError("INVALID_API_KEY: api key is empty", labels);
  assert.equal(empty?.detail, "Missing key (not sent)");

  const auth401 = formatAiTranslateInternalError("INVALID_API_KEY: http 401: User not found", labels);
  assert.ok(auth401?.detail.includes("Invalid key"));
  assert.ok(auth401?.detail.includes("User not found"));
  assert.ok(!auth401?.detail.includes("not sent"));

  const forbidden = formatAiTranslateInternalError(
    "PROVIDER_FORBIDDEN: Region blocked for this model",
    labels
  );
  assert.ok(forbidden?.detail.includes("Forbidden by provider"));
  assert.ok(forbidden?.detail.includes("Region blocked"));

  const credits = formatAiTranslateInternalError(
    "INSUFFICIENT_CREDITS: Insufficient credits",
    labels
  );
  assert.ok(credits?.detail.includes("Out of credits"));

  const missingModel = formatAiTranslateInternalError(
    "MODEL_NOT_FOUND: Model retired on provider",
    labels
  );
  assert.ok(missingModel?.detail.includes("Model unavailable"));
  assert.ok(missingModel?.detail.includes("Model retired"));

  const net = formatAiTranslateInternalError("NETWORK_ERROR: connection closed", labels);
  assert.ok(net?.detail.includes("Translation network error"));
  assert.ok(!net?.detail.includes("https://"));
});

test("computeAiBatchPageIndices groups 3 uncached pages and sends remainder 1-2 pages at chapter end", () => {
  assert.equal(AI_BATCH_PAGE_SIZE, 3);
  assert.equal(AI_RAM_ADVISORY_DELAY_MS, 60_000);
  assert.equal(shouldBatchTranslatePages("openrouter"), true);
  assert.equal(shouldBatchTranslatePages("gemini"), true);
  assert.equal(shouldBatchTranslatePages("google_translate"), true);
  assert.equal(shouldBatchTranslatePages("local_nmt"), true);

  assert.deepEqual(computeAiBatchPageIndices(0, 10), [0, 1, 2]);
  assert.deepEqual(computeAiBatchPageIndices(8, 10), [8, 9]);
  assert.deepEqual(computeAiBatchPageIndices(9, 10), [9]);
  const done = new Set([1]);
  assert.deepEqual(
    computeAiBatchPageIndices(0, 10, 3, (i) => done.has(i)),
    [0, 2, 3]
  );
  assert.equal(isAiFatalAccountOrConfigError("INSUFFICIENT_CREDITS: need more"), true);
  assert.equal(isAiFatalAccountOrConfigError("MODEL_NOT_FOUND: batch"), true);
  assert.equal(isAiFatalAccountOrConfigError("LOCAL_NMT_OOM: insufficient memory"), true);
  assert.equal(isAiFatalAccountOrConfigError("LOCAL_NMT_UNSUPPORTED_ABI: x86_64"), true);
  assert.equal(isAiFatalAccountOrConfigError("NETWORK_ERROR: timeout"), false);
});

test("computeAiPrefetchTargets bounds lookahead and prioritizes focused page first", () => {
  assert.deepEqual(computeAiPrefetchTargets(0, 10), [0, 1]);
  assert.deepEqual(computeAiPrefetchTargets(9, 10), [9]);
  assert.deepEqual(computeAiPrefetchTargets(4, 10, 0), [4]);
  assert.deepEqual(computeAiPrefetchTargets(-1, 10), []);
  assert.deepEqual(computeAiPrefetchTargets(0, 0), []);
});

test("shouldCancelStaleAiInFlight cancels off-screen in-flight page after fast scroll", () => {
  assert.equal(shouldCancelStaleAiInFlight(null, 5), false);
  assert.equal(shouldCancelStaleAiInFlight(5, 5), false);
  assert.equal(shouldCancelStaleAiInFlight(5, 6), false);
  assert.equal(shouldCancelStaleAiInFlight(4, 5), false);
  assert.equal(shouldCancelStaleAiInFlight(2, 5), true);
  assert.equal(shouldCancelStaleAiInFlight(8, 5), true);
});

test("isAiRateLimitError detects provider 429 and RATE_LIMITED codes", () => {
  assert.equal(isAiRateLimitError("RATE_LIMITED: too many requests"), true);
  assert.equal(isAiRateLimitError(new Error("http 429: quota exceeded")), true);
  assert.equal(isAiRateLimitError("NETWORK_ERROR: timeout"), false);
});

test("shouldPromptAiRamExit advises exit only when AI enabled and transitioning to new undismissed chapter", () => {
  const dismissed = new Set<string>(["https://reader.example/series/1/ch-2"]);
  assert.equal(
    shouldPromptAiRamExit({
      aiEnabled: false,
      currentChapterUrl: "https://reader.example/series/1/ch-1",
      targetChapterUrl: "https://reader.example/series/1/ch-3",
      dismissedTargetUrls: dismissed,
    }),
    false
  );
  assert.equal(
    shouldPromptAiRamExit({
      aiEnabled: true,
      currentChapterUrl: "https://reader.example/series/1/ch-1/",
      targetChapterUrl: "https://reader.example/series/1/ch-1",
      dismissedTargetUrls: dismissed,
    }),
    false
  );
  assert.equal(
    shouldPromptAiRamExit({
      aiEnabled: true,
      currentChapterUrl: "https://reader.example/series/1/ch-1",
      targetChapterUrl: "https://reader.example/series/1/ch-2/",
      dismissedTargetUrls: dismissed,
    }),
    false
  );
  assert.equal(
    shouldPromptAiRamExit({
      aiEnabled: true,
      currentChapterUrl: "https://reader.example/series/1/ch-1",
      targetChapterUrl: "https://reader.example/series/1/ch-3",
      dismissedTargetUrls: dismissed,
    }),
    true
  );
});

test("buildReadingProgressDedupeKey deduplicates identical snapshots and distinguishes meaningful changes", () => {
  const base = {
    mangaId: 10,
    mangaTitle: "Demo",
    coverToken: null,
    ageRating: null,
    tags: [],
    genres: [],
    chapterUrl: "https://reader.example/ch-1",
    chapterName: "Ch. 1",
    chapterNumber: 1,
    chapterIndex: 0,
    totalChapters: 48,
    pageIndex: 3,
    totalPages: 20,
    progressRatio: 0.15,
    isActiveReading: true,
    nextChapterUrl: "https://reader.example/ch-2",
  };
  const k1 = buildReadingProgressDedupeKey(base, "vi", "auto");
  const k2 = buildReadingProgressDedupeKey({ ...base, progressRatio: 0.152 }, "vi", "auto");
  const k3 = buildReadingProgressDedupeKey({ ...base, pageIndex: 4 }, "vi", "auto");
  const k4 = buildReadingProgressDedupeKey(base, "vi", "always");
  const k5 = buildReadingProgressDedupeKey(base, "en", "auto");
  assert.equal(k1, k2);
  assert.notEqual(k1, k3);
  assert.notEqual(k1, k4);
  assert.notEqual(k1, k5);
});
